//! Channels surface: the dedicated left panel
//! behind the rail's Channels entry, the channel
//! conversation's follower bar, the channel info dock, and
//! the channel poll composer.
//!
//! The panel follows the owner's left-panel rule: channels
//! are a list surface, and the conversation stays on the
//! right. Rows are the roster's channel chats rendered with
//! the shared chat row; everything the roster cannot say
//! (role, follower count, verified flag, invite code) comes
//! from the backend's channel metadata in the live session.
//! Discovery (find by invite link) rides the panel's
//! search: a non-empty query offers the invite lookup
//! under the rows and opens the Find page on its answer,
//! while the header always carries the plus; creation is
//! a dedicated page in the panel that replaces the list
//! while it is open. The
//! forms are pure local state and open without a session;
//! only their submission rides the backend, and in demo
//! mode a channel submit creates the channel locally,
//! the way demo community creation lands at once.
//!
//! A channel conversation is one-way for followers: the
//! composer is replaced by a bar that says so (with the
//! follow action for a channel the user has not joined),
//! while admins and owners keep the normal composer.

use crate::state::{App, Notice, UiConfirm};
use crate::theme::{rgb, SP_1, SP_2, SP_3, SP_4, SP_6};
use crate::tokens;
use backend::BackendCommand;
use core::model::{Chat, ChatKind};
use core::theme::Tokens;
use eframe::egui::{self, Align2, Margin, Pos2, RichText, Sense, Stroke, Vec2};

/// The follower count in words: the locale's singular form
/// for exactly one, the counted form otherwise, with the
/// house count formatting (12.5K style) above the raw range.
pub(crate) fn followers_text(count: u64) -> String {
    if count == 1 {
        crate::i18n::t("channels.followers_one")
    } else {
        crate::i18n::tf("channels.followers", "count", &core::filter::format_count(count))
    }
}

/// The emoji popup behind a create field's emoji button:
/// the picker's own emoji table in a scrollable grid,
/// grouped as the picker groups it. Returns the picked
/// emoji; the popup closes on the pick.
fn channel_emoji_pick(t: Tokens, anchor: &egui::Response, ctx: &egui::Context) -> Option<String> {
    let mut picked: Option<String> = None;
    egui::Popup::menu(anchor).frame(crate::theme::popup_frame(t)).width(272.0).show(|ui| {
        egui::ScrollArea::vertical().max_height(264.0).auto_shrink([false, false]).show(ui, |ui| {
            for group in crate::rich_ui::emoji::GROUPS {
                ui.label(
                    RichText::new(crate::i18n::t(group.label_key))
                        .size(tokens::TEXT_MICRO)
                        .strong()
                        .color(rgb(t.text_secondary)),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                    for (emoji, _) in group.emoji {
                        let cell = ui.add(
                            egui::Button::new(
                                egui::RichText::new(*emoji).size(tokens::channels::EMOJI_SIZE),
                            )
                            .frame(false)
                            .min_size(Vec2::splat(33.0)),
                        );
                        if cell.clicked() {
                            picked = Some((*emoji).to_owned());
                        }
                    }
                });
                ui.add_space(SP_2);
            }
        });
        if picked.is_some() {
            ui.close();
        }
    });
    crate::anim::stock_popup_enter(
        ctx,
        egui::Popup::default_response_id(anchor),
        anchor.rect.center(),
    );
    picked
}

/// Picks the new channel's picture: a blocking OS file
/// dialog, then the own-profile preparation (square 640
/// JPEG). A file that cannot be read or is not an image is
/// an honest error before anything is stored, in the
/// preparation's own words. The bytes ride the pending
/// create and are sent as the channel's picture once the
/// creation lands; the dialog previews the decoded pick.
/// The community create's picker, same preparation.
fn pick_channel_create_picture(app: &mut App, ctx: &egui::Context) {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp"])
        .set_title(crate::i18n::t("channels.add_photo"))
        .pick_file()
    else {
        return;
    };
    let prepared = std::fs::read(&path)
        .map_err(|e| format!("Could not read that file: {e}"))
        .and_then(|bytes| crate::profile::prepare_profile_jpeg(&bytes));
    match prepared {
        Ok(jpeg) => match image::load_from_memory(&jpeg) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let tex = ctx.load_texture(
                    "channel_create_photo",
                    egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()),
                    egui::TextureOptions::default(),
                );
                app.panels.channel_create_picture = Some((jpeg, tex));
            }
            Err(e) => {
                app.shell.notice = Some(Notice::error(format!("That image cannot be used: {e}")));
            }
        },
        Err(e) => {
            app.shell.notice = Some(Notice::error(e));
        }
    }
}

impl App {
    /// This chat's channel metadata, when the live session
    /// has it (the roster alone cannot say the role).
    pub(crate) fn channel_meta_for(&self, chat_id: u64) -> Option<backend::LiveChannel> {
        let session = self.session.live.as_ref()?;
        let jid = session.jids.get(&chat_id)?;
        session.channel_meta.get(jid).cloned()
    }

    /// Sends the unfollow for a channel chat (the confirmed
    /// destructive action): the backend's event pair settles
    /// it, and its failure is a banner, never silence.
    pub(crate) fn unfollow_channel(&mut self, chat_id: u64) {
        if let Some(jid) = self.live_jid(chat_id) {
            self.send_backend(BackendCommand::UnfollowChannel { jid });
        }
    }

    /// Opens the channel info surface for a chat: the right
    /// dock, the same info surface family as the contact and
    /// group docks (the native construction; the old centered
    /// dialog is gone). The dock follows the selected chat, so
    /// a channel that is not open yet is selected first. The
    /// dock opens at once with what is on hand, and the
    /// backend's info fetch fills the rest (admin count,
    /// follower sample) when it lands.
    pub(crate) fn open_channel_info(&mut self, chat_id: u64) {
        if self.chatlist.selected_chat != chat_id {
            self.select_chat_now(chat_id);
        }
        self.open_profile_dock();
        if let Some(jid) = self.live_jid(chat_id) {
            self.send_backend(BackendCommand::FetchChannelInfo { jid });
        }
    }

    /// The Channels left panel: header with the panel's
    /// actions, the search pill, and the channel rows. The
    /// pill sits directly below the header, the native S12
    /// construction, and filters the followed rows by
    /// title; while its text is non-empty the matching
    /// directory suggestions show under the rows. The
    /// panel carries no discovery block: the native panel
    /// is rows only, and the WA Web block that used to sit
    /// under them is gone (the portrait Updates section
    /// keeps its own block). A non-empty search still
    /// offers the invite lookup under the suggestions, so
    /// a channel absent from the cached directory stays
    /// reachable by link or code from the desktop panel:
    /// the lookup opens the Find page seeded with the
    /// query, where the found card paints. While the
    /// create page is open it replaces the list wholesale
    /// (see
    /// [`App::draw_channel_create_page`]).
    pub(crate) fn draw_channels_panel(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        self.channels_request_list();
        // The create flow is a dedicated page in the panel,
        // the native construction: while it is open it
        // replaces the list instead of expanding inside it.
        if self.panels.channel_create_open {
            self.draw_channel_create_page(root);
            return;
        }
        // The Find channels page likewise replaces the list
        // while it is open (the native discovery page the
        // portrait section's Explore more button and the
        // panel search's invite lookup open).
        if self.panels.channel_find_page_open {
            self.draw_channel_find_page(root);
            return;
        }
        let live = self.session.live_mode;
        let panel = self
            .list_panel(root)
            .frame(
                egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 8)),
            )
            .show(root, |ui| {
                // Header: the shared panel treatment, the destination's title
                // at semibold 22 and the outline plus circle that opens the
                // create page, the reference panel's construction (the
                // plus is the header's only action; discovery rides
                // the search below, not a block in this panel).
                // Navigation between destinations is the rail's
                // job, so no back chevron rides here.
                ui.horizontal(|ui| {
                    crate::widgets::panel_title(ui, t, &crate::i18n::t("nav.channels"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::widgets::outline_plus_circle(
                            ui,
                            t,
                            "channels_header_plus",
                            &crate::i18n::t("channels.create"),
                        ) {
                            self.panels.channel_create_open = !self.panels.channel_create_open;
                        }
                    });
                });
                ui.add_space(SP_2);
                // Search owns its own row below the title: the
                // field sizes from the full row width now that the
                // title row no longer shares it. The pill itself
                // is the shared list-panel search component, the
                // native pill directly below the header.
                crate::widgets::search_pill(
                    ui,
                    t,
                    egui::Id::unique("channel_panel_search"),
                    &crate::i18n::t("channels.search_hint"),
                    &mut self.panels.channel_panel_query,
                );
                ui.add_space(SP_2);
                // Rows: the roster's channel chats, newest
                // first like the chat list, filtered by the
                // pill's text. While the text is non-empty
                // the matching directory suggestions show
                // under the rows, the portrait section's
                // search behavior; with no text the panel
                // is rows only, the native S12 shape.
                let query = self.panels.channel_panel_query.trim().to_lowercase();
                let rows: Vec<Chat> = self
                    .chatlist
                    .chats
                    .iter()
                    .filter(|c| c.kind == ChatKind::Channel && !c.archived)
                    .filter(|c| query.is_empty() || c.title.to_lowercase().contains(&query))
                    .cloned()
                    .collect();
                let mut clicked: Option<u64> = None;
                let mut row_pick: Option<(u64, ChannelPick)> = None;
                let mut follow_jid: Option<String> = None;
                let mut lookup = false;
                crate::widgets::show_scroll_area_at_panel_edge(
                    ui,
                    "channels_list",
                    egui::ScrollArea::vertical().auto_shrink([false, false]),
                    |ui| {
                        (clicked, row_pick) = self.channels_row_list(ui, &rows);
                        if !query.is_empty() {
                            follow_jid = self.channels_search_suggestions(ui, &query);
                            // The invite lookup stays on
                            // the desktop panel without the
                            // discovery block: the query can
                            // be a link or code for a channel
                            // the cached directory does not
                            // carry, and a name match among
                            // the suggestions resolves
                            // neither. Same action and label
                            // as the Find page's own lookup.
                            ui.add_space(SP_2);
                            if crate::widgets::button(
                                ui,
                                t,
                                &crate::i18n::t("channels.find_action"),
                                crate::widgets::Btn::Secondary,
                            )
                            .clicked()
                            {
                                lookup = true;
                            }
                        }
                    },
                );
                if let Some(jid) = follow_jid {
                    self.follow_channel(jid);
                }
                if lookup {
                    // Seed the Find page with the panel
                    // query as typed, open it so the found
                    // card has its surface, and submit at
                    // once: the lookup is the wait now, so
                    // the directory skeleton does not mask
                    // its answer.
                    let code = self.panels.channel_panel_query.trim().to_owned();
                    self.panels.channel_find_query = code.clone();
                    self.open_channel_find_page();
                    self.panels.channel_find_loading = false;
                    self.submit_channel_lookup(code);
                }
                self.apply_channel_row_pick(clicked, row_pick);
            });
        crate::widgets::soft_right_edge(root, panel.response.rect, t);
    }

    /// The subscribed-list ask both surfaces share: the
    /// first show in live mode asks for the list once; the
    /// answer fills the metadata the rows and the
    /// conversation read.
    pub(crate) fn channels_request_list(&mut self) {
        if self.session.live_mode {
            let ask = self.session.live.as_ref().is_some_and(|s| !s.channels_list_requested);
            if ask && self.send_backend_outcome(BackendCommand::FetchChannels) {
                if let Some(session) = &mut self.session.live {
                    session.channels_list_requested = true;
                }
            }
        }
        self.channels_request_directory();
    }

    /// The directory ask the discovery surfaces share:
    /// while no directory answer is in flight, ask for the
    /// recommended feed; the answer (or its failure) clears
    /// the latch, so a later show may ask again and the
    /// first show never asks twice.
    pub(crate) fn channels_request_directory(&mut self) {
        if self.session.live_mode {
            let ask = self.session.live.as_ref().is_some_and(|s| !s.channel_directory_requested);
            if ask && self.send_backend_outcome(BackendCommand::FetchChannelDirectory) {
                if let Some(session) = &mut self.session.live {
                    session.channel_directory_requested = true;
                }
            }
        }
    }

    /// The portrait Updates surface's Channels section: the
    /// section title, then the panel's rows and discovery
    /// block rendered inline in the combined surface's
    /// scroll (see `draw_updates_portrait`), without the
    /// panel's own scaffolding or scroll area. `query` is
    /// the surface's one search text: it filters the
    /// followed rows by title, and while it is non-empty
    /// the discovery block gives way to the matching
    /// suggestions (the directory data the client carries),
    /// so the one field searches the whole section.
    pub(crate) fn channels_section(&mut self, ui: &mut egui::Ui, query: &str) {
        let t = self.tokens();
        ui.label(
            RichText::new(crate::i18n::t("nav.channels"))
                .font(crate::theme::semibold(tokens::channels::HEADING_SIZE))
                .color(rgb(t.text_primary)),
        );
        ui.add_space(SP_2);
        let query = query.trim().to_lowercase();
        let rows: Vec<Chat> = self
            .chatlist
            .chats
            .iter()
            .filter(|c| c.kind == ChatKind::Channel && !c.archived)
            .filter(|c| query.is_empty() || c.title.to_lowercase().contains(&query))
            .cloned()
            .collect();
        let (clicked, row_pick) = self.channels_row_list(ui, &rows);
        self.apply_channel_row_pick(clicked, row_pick);
        if query.is_empty() {
            let (follow_jid, explore_more, create_new) = self.channels_discovery_block(ui, t);
            self.apply_channel_discovery_outcome(follow_jid, explore_more, create_new);
        } else if let Some(jid) = self.channels_search_suggestions(ui, &query) {
            self.send_backend(BackendCommand::FollowChannel { jid });
        }
    }

    /// The portrait search's channel results beyond the
    /// followed rows: the session's known suggestions
    /// whose name matches the query, drawn with the
    /// discovery block's own suggestion row. Returns the
    /// JID whose Follow was clicked.
    fn channels_search_suggestions(&mut self, ui: &mut egui::Ui, query: &str) -> Option<String> {
        let t = self.tokens();
        let suggestions: Vec<backend::LiveChannel> = self
            .channel_suggestions()
            .into_iter()
            .filter(|s| s.name.to_lowercase().contains(query))
            .collect();
        let mut follow = None;
        for suggestion in &suggestions {
            if self.draw_channel_suggestion_row(ui, t, suggestion) {
                follow = Some(suggestion.jid.clone());
            }
        }
        follow
    }

    /// The followed rows themselves: the shared chat row
    /// with the channel context menu, returning the row
    /// click and the menu pick for the caller to apply.
    fn channels_row_list(
        &mut self,
        ui: &mut egui::Ui,
        rows: &[Chat],
    ) -> (Option<u64>, Option<(u64, ChannelPick)>) {
        let t = self.tokens();
        let live = self.session.live_mode;
        let mut clicked: Option<u64> = None;
        let mut row_pick: Option<(u64, ChannelPick)> = None;
        for chat in rows {
            let state = self.row_state_for(chat);
            let photo = if live { self.channel_row_photo(ui.ctx(), chat.id) } else { None };
            let resp = crate::chat_list::chat_row(
                ui,
                chat,
                &chat.title,
                chat.id == self.chatlist.selected_chat,
                t,
                state,
                None,
                photo,
                false,
                &[],
                true,
                None,
            );
            if resp.clicked() {
                clicked = Some(chat.id);
            }
            let meta = self.channel_meta_for(chat.id);
            resp.context_menu(|ui| {
                if let Some(pick) = channel_row_menu(ui, t, live, meta.as_ref()) {
                    row_pick = Some((chat.id, pick));
                }
            });
        }
        (clicked, row_pick)
    }
}

/// A followed channel row's context menu (Open, Channel
/// info, and in live mode the mute toggle and unfollow),
/// shared by the panel and the portrait section through
/// `App::channels_row_list`. Returns the pick, if any.
fn channel_row_menu(
    ui: &mut egui::Ui,
    t: Tokens,
    live: bool,
    meta: Option<&backend::LiveChannel>,
) -> Option<ChannelPick> {
    ui.set_min_width(200.0);
    let mut pick = None;
    if crate::widgets::menu_item_icon(
        ui,
        t,
        Some(crate::icons::Icon::Chat),
        &crate::i18n::t("channels.open"),
        None,
    )
    .clicked()
    {
        pick = Some(ChannelPick::Open);
        ui.close();
    }
    if crate::widgets::menu_item_icon(
        ui,
        t,
        Some(crate::icons::Icon::Info),
        &crate::i18n::t("channels.info"),
        None,
    )
    .clicked()
    {
        pick = Some(ChannelPick::Info);
        ui.close();
    }
    if live {
        let muted = meta.is_some_and(|m| m.muted);
        let mute_label =
            if muted { crate::i18n::t("channels.unmute") } else { crate::i18n::t("channels.mute") };
        if crate::widgets::menu_item_icon(
            ui,
            t,
            Some(if muted { crate::icons::Icon::Bell } else { crate::icons::Icon::BellOff }),
            &mute_label,
            None,
        )
        .clicked()
        {
            pick = Some(ChannelPick::Mute(!muted));
            ui.close();
        }
        // The owner cannot unfollow their own channel;
        // everyone else confirms first (section 24).
        let role = meta.map(|m| m.role);
        if role != Some(backend::LiveChannelRole::Owner)
            && role.is_some()
            && crate::widgets::menu_item_danger(
                ui,
                t,
                crate::icons::Icon::Delete,
                &crate::i18n::t("channels.unfollow"),
            )
            .clicked()
        {
            pick = Some(ChannelPick::Unfollow);
            ui.close();
        }
    }
    pick
}

impl App {
    /// Applies a followed row's click and context-menu pick:
    /// the selection, the info dock, the mute toggle and
    /// the unfollow confirmation, shared by the panel and
    /// the portrait section.
    fn apply_channel_row_pick(
        &mut self,
        clicked: Option<u64>,
        row_pick: Option<(u64, ChannelPick)>,
    ) {
        if let Some(id) = clicked {
            self.select_chat_now(id);
            self.leave_updates_for_the_open_conversation();
        }
        match row_pick {
            Some((id, ChannelPick::Open)) => {
                self.select_chat_now(id);
                self.leave_updates_for_the_open_conversation();
            }
            Some((id, ChannelPick::Info)) => self.open_channel_info(id),
            Some((id, ChannelPick::Mute(muted))) => {
                if let Some(jid) = self.live_jid(id) {
                    self.send_backend(BackendCommand::SetChannelMuted { jid, muted });
                }
            }
            Some((id, ChannelPick::Unfollow)) => {
                let name = self
                    .chatlist
                    .chats
                    .iter()
                    .find(|c| c.id == id)
                    .map(|c| c.title.clone())
                    .unwrap_or_default();
                self.shell.ui_confirm = Some(UiConfirm::UnfollowChannel { chat_id: id, name });
            }
            None => {}
        }
    }

    /// Leaves Updates for the list screen when a channel
    /// opens from there: selecting a chat only sets
    /// `conversation_open`, and the shell draws the open
    /// conversation only on a list screen, while the
    /// Updates branch draws nothing but the Updates
    /// surface, so without the switch the channel never
    /// appears. The list screen is the conversation's
    /// home; the rail returns to Updates from there.
    fn leave_updates_for_the_open_conversation(&mut self) {
        if self.shell.screen == crate::state::Screen::Updates {
            self.shell.screen = crate::state::Screen::Chats;
        }
    }

    /// The discovery block the portrait Updates section
    /// renders under its rows: headline, sub-line, the
    /// suggested rows for channels the session knows but
    /// does not follow, and the Explore more and Create
    /// channel outline buttons. The desktop panel no longer
    /// draws it: the native S12 panel is rows only, and
    /// this block is the WA Web pattern. Returns what the
    /// block asked for (a follow, the find page, the create
    /// page) for the caller to apply.
    fn channels_discovery_block(
        &mut self,
        ui: &mut egui::Ui,
        t: Tokens,
    ) -> (Option<String>, bool, bool) {
        let suggestions = self.channel_suggestions();
        let mut follow_jid: Option<String> = None;
        let mut explore_more = false;
        let mut create_new = false;
        ui.add_space(SP_6);
        ui.label(
            RichText::new(crate::i18n::t("channels.discover_title"))
                .font(crate::theme::semibold(tokens::channels::HEADING_SIZE))
                .color(rgb(t.text_primary)),
        );
        ui.add_space(SP_1);
        ui.label(
            RichText::new(crate::i18n::t("channels.discover_sub"))
                .size(tokens::channels::DISCOVER_SUB_SIZE)
                .color(rgb(t.text_secondary)),
        );
        if !suggestions.is_empty() {
            ui.add_space(SP_3);
            for channel in &suggestions {
                if self.draw_channel_suggestion_row(ui, t, channel) {
                    follow_jid = Some(channel.jid.clone());
                }
            }
        }
        ui.add_space(SP_4);
        if Self::channel_outline_button(
            ui,
            t,
            crate::icons::Icon::GridView,
            &crate::i18n::t("channels.explore_more"),
        ) {
            explore_more = true;
        }
        ui.add_space(SP_2);
        if Self::channel_outline_button(
            ui,
            t,
            crate::icons::Icon::Plus,
            &crate::i18n::t("channels.create_action"),
        ) {
            create_new = true;
        }
        (follow_jid, explore_more, create_new)
    }

    /// Applies the discovery block's outcomes: the follow
    /// command, the find page, the create page.
    fn apply_channel_discovery_outcome(
        &mut self,
        follow_jid: Option<String>,
        explore_more: bool,
        create_new: bool,
    ) {
        if let Some(jid) = follow_jid {
            self.follow_channel(jid);
        }
        if explore_more {
            self.open_channel_find_page();
        }
        if create_new {
            self.panels.channel_create_open = true;
        }
    }

    /// The channels the discovery surfaces offer: the
    /// directory the backend reported (the recommended
    /// feed) merged with the Guest-role metadata the
    /// session holds (invite lookups land there), minus
    /// every channel the account already follows: a
    /// non-Guest role in the metadata is the follow state
    /// of record, and a followed channel never shows as a
    /// suggestion with a Follow pill. Only metadata the
    /// backend actually reported counts; nothing is
    /// invented. Ordered by follower count, the ranking
    /// signal the metadata carries.
    pub(crate) fn channel_suggestions(&self) -> Vec<backend::LiveChannel> {
        let Some(session) = &self.session.live else {
            return Vec::new();
        };
        let mut out: Vec<backend::LiveChannel> = Vec::new();
        for channel in session.channel_directory.iter().chain(session.channel_meta.values()) {
            let followed = session
                .channel_meta
                .get(&channel.jid)
                .is_some_and(|meta| meta.role != backend::LiveChannelRole::Guest);
            if followed || out.iter().any(|seen| seen.jid == channel.jid) {
                continue;
            }
            out.push(channel.clone());
        }
        out.sort_by_key(|c| std::cmp::Reverse(c.followers));
        out
    }

    /// Sends a channel follow, at most one in flight per
    /// channel: until the follow outcome lands, the metadata
    /// still shows the channel as a Guest, so a repeat from
    /// any follow surface would send a duplicate join
    /// request. The outcome events clear the pending marks.
    fn follow_channel(&mut self, jid: String) {
        if !self.panels.channel_follow_pending.insert(jid.clone()) {
            return;
        }
        self.send_backend(BackendCommand::FollowChannel { jid });
    }

    /// Opens the Find channels page: in live mode it asks
    /// for the directory (a fresh ask whenever no answer is
    /// in flight) and the page shows its skeleton rows until
    /// the answer lands (the timeout fallback covers a
    /// backend that never answers); in demo mode there is
    /// nothing to load.
    fn open_channel_find_page(&mut self) {
        self.panels.channel_find_page_open = true;
        self.panels.channel_find_opened_at = Some(std::time::Instant::now());
        if self.session.live_mode {
            self.panels.channel_find_loading = true;
            self.channels_request_directory();
        } else {
            self.panels.channel_find_loading = false;
        }
    }

    /// One suggested channel row: the avatar (the channel's
    /// photo when the avatar pipeline has one for its JID,
    /// else the alt disc with the channel glyph, the native
    /// photo-less channel avatar), the name with the
    /// verified badge where the metadata carries one (the
    /// fallback label where it carries no name at all),
    /// the follower-count line, and the Follow pill at the
    /// right (the native pill: the search surface fill with
    /// primary text). Returns true when Follow was clicked.
    fn draw_channel_suggestion_row(
        &mut self,
        ui: &mut egui::Ui,
        t: Tokens,
        channel: &backend::LiveChannel,
    ) -> bool {
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 68.0), Sense::click());
        crate::widgets::paint_list_row_wash(
            ui,
            t,
            rect,
            &resp,
            ("channel_suggestion", channel.jid.as_str()),
            false,
        );
        let avatar = egui::Rect::from_min_size(
            Pos2::new(rect.left() + 4.0, rect.center().y - 24.0),
            Vec2::splat(48.0),
        );
        self.ensure_avatar(ui.ctx(), &channel.jid);
        match self.live_avatar(&channel.jid) {
            Some(tex) => {
                ui.painter().image(
                    tex.id(),
                    avatar,
                    egui::Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
            None => {
                ui.painter().circle_filled(avatar.center(), 24.0, rgb(t.bg_panel_alt));
                crate::icons::draw(
                    ui.painter(),
                    crate::icons::Icon::Channel,
                    avatar.center(),
                    24.0,
                    rgb(t.text_secondary),
                    rgb(t.bg_panel_alt),
                );
            }
        }
        let text_x = avatar.right() + 12.0;
        // The Follow pill's geometry first: the name's bound
        // is measured against it.
        let follow_label = crate::i18n::t("channels.follow");
        let follow_galley = ui.painter().layout_no_wrap(
            follow_label,
            crate::theme::medium(tokens::channels::FOLLOW_LABEL_SIZE),
            rgb(t.text_primary),
        );
        let pill = egui::Rect::from_min_size(
            Pos2::new(rect.right() - follow_galley.size().x - 32.0, rect.center().y - 16.0),
            Vec2::new(follow_galley.size().x + 28.0, 32.0),
        );
        // The name is a truncating galley bounded by the
        // space before the pill, minus the verified badge's
        // reserve: an unbounded no-wrap layout lets a long
        // server name paint under the pill and push the
        // badge off the row (the found card bounds its name
        // the same way). A channel the directory carries
        // without a name shows the fallback label, never a
        // blank row.
        let badge_reserve = if channel.verified { 25.0 } else { 0.0 };
        let name_max = (pill.left() - 8.0 - badge_reserve - text_x).max(0.0);
        let name = if channel.name.trim().is_empty() {
            crate::i18n::t("channels.unnamed")
        } else {
            channel.name.clone()
        };
        let mut name_job = egui::text::LayoutJob::single_section(
            name,
            egui::TextFormat {
                font_id: crate::theme::medium(tokens::channels::NAME_SIZE),
                color: rgb(t.text_primary),
                ..Default::default()
            },
        );
        name_job.wrap = egui::text::TextWrapping::from_wrap_mode_and_width(
            egui::TextWrapMode::Truncate,
            name_max,
        );
        let name_galley = ui.painter().layout_job(name_job);
        ui.painter().galley(
            Pos2::new(text_x, rect.center().y - 17.0),
            name_galley.clone(),
            rgb(t.text_primary),
        );
        if channel.verified {
            let badge_center =
                Pos2::new(text_x + name_galley.size().x + 10.0, rect.center().y - 9.0);
            crate::widgets::verified_badge(ui.painter(), badge_center, 7.5, t);
        }
        ui.painter().text(
            Pos2::new(text_x, rect.center().y + 8.0),
            egui::Align2::LEFT_TOP,
            followers_text(channel.followers),
            egui::FontId::proportional(tokens::channels::FOLLOWERS_SIZE),
            rgb(t.text_secondary),
        );
        // The Follow pill at the row's right edge. While a
        // follow for this channel is still unanswered, the
        // pill rests dimmed and inert: the channel stays a
        // Guest in the metadata until the refresh lands, so
        // an actionable pill would send a duplicate join.
        let pending = self.panels.channel_follow_pending.contains(&channel.jid);
        let pill_resp = ui.interact(
            pill,
            egui::Id::unique(("channel_follow", channel.jid.as_str())),
            if pending { Sense::hover() } else { Sense::click() },
        );
        ui.painter().rect_filled(
            pill,
            egui::CornerRadius::same((pill.height() / 2.0) as u8),
            rgb(t.bg_search),
        );
        let label_color = if pending { rgb(t.text_faint) } else { rgb(t.text_primary) };
        ui.painter().galley(
            Pos2::new(
                pill.center().x - follow_galley.size().x / 2.0,
                pill.center().y - follow_galley.size().y / 2.0,
            ),
            follow_galley,
            label_color,
        );
        !pending && pill_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    /// A full-width outline button with an icon, the native
    /// discovery block's button construction: a hairline
    /// ring in a quiet mid tone, the icon and label in the
    /// accent, centred as a group. Returns true on click.
    fn channel_outline_button(
        ui: &mut egui::Ui,
        t: Tokens,
        icon: crate::icons::Icon,
        label: &str,
    ) -> bool {
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.0), Sense::click());
        let ring = core::theme::mix(t.border, t.text_faint, 0.5);
        if resp.hovered() {
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(tokens::channels::FOLLOW_PILL_RADIUS),
                rgb(t.bg_panel_alt),
            );
        }
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(tokens::channels::FOLLOW_PILL_RADIUS),
            egui::Stroke::new(1.0, rgb(ring)),
            egui::StrokeKind::Inside,
        );
        let galley = ui.painter().layout_no_wrap(
            label.to_owned(),
            crate::theme::medium(tokens::channels::SEARCH_PILL_LABEL_SIZE),
            rgb(t.accent),
        );
        let group_w = 22.0 + 8.0 + galley.size().x;
        let mut x = rect.center().x - group_w / 2.0;
        crate::icons::draw(
            ui.painter(),
            icon,
            Pos2::new(x + 11.0, rect.center().y),
            20.0,
            rgb(t.accent),
            rgb(t.bg_panel),
        );
        x += 22.0 + 8.0;
        ui.painter().galley(
            Pos2::new(x, rect.center().y - galley.size().y / 2.0),
            galley,
            rgb(t.accent),
        );
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    /// The Find channels page: the native discovery page in
    /// the left panel. A back chevron and the page title,
    /// the filter icon at the right (its menu carries WA
    /// Web's directory filter set with the native labels),
    /// the search pill, and the results. While the directory
    /// answer the page asked for on open is outstanding it
    /// shows the native skeleton rows; afterwards it shows
    /// the found card when an invite lookup has landed one,
    /// and the suggested rows, filtered by the search text
    /// and ordered by the active filter. Any non-empty
    /// search text also offers the invite lookup for that
    /// text below the rows, for channels the directory does
    /// not carry.
    pub(crate) fn draw_channel_find_page(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        if self.panels.channel_find_loading {
            let stale = self
                .panels
                .channel_find_opened_at
                .is_some_and(|at| at.elapsed() > std::time::Duration::from_secs(3));
            if stale {
                self.panels.channel_find_loading = false;
            } else {
                root.ctx().request_repaint_after(std::time::Duration::from_millis(120));
            }
        }
        let mut back = false;
        let mut follow_jid: Option<String> = None;
        let mut lookup_code: Option<String> = None;
        let panel = self
            .list_panel(root)
            .frame(
                egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 8)),
            )
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    if crate::widgets::icon_button(
                        ui,
                        t,
                        crate::icons::Icon::ArrowBack,
                        32.0,
                        &crate::i18n::t("channels.find_title"),
                        None,
                    )
                    .clicked()
                    {
                        back = true;
                    }
                    crate::widgets::panel_title(ui, t, &crate::i18n::t("channels.find_title"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let filter_resp = crate::widgets::icon_button(
                            ui,
                            t,
                            crate::icons::Icon::FilterList,
                            28.0,
                            &crate::i18n::t(self.panels.channel_find_filter.label_key()),
                            None,
                        );
                        let mut picked: Option<crate::state::ChannelFindFilter> = None;
                        egui::Popup::menu(&filter_resp).frame(crate::theme::popup_frame(t)).show(
                            |ui| {
                                ui.set_min_width(180.0);
                                for filter in crate::state::ChannelFindFilter::ALL {
                                    let active = filter == self.panels.channel_find_filter;
                                    let icon =
                                        if active { Some(crate::icons::Icon::Check) } else { None };
                                    // A filter the channel
                                    // metadata cannot honour
                                    // (see ChannelFindFilter::
                                    // supported) renders
                                    // disabled: present in the
                                    // native menu's shape, but
                                    // not a selection that
                                    // changes nothing.
                                    let resp = ui
                                        .add_enabled_ui(filter.supported(), |ui| {
                                            crate::widgets::menu_item_icon(
                                                ui,
                                                t,
                                                icon,
                                                &crate::i18n::t(filter.label_key()),
                                                None,
                                            )
                                        })
                                        .inner;
                                    if resp.clicked() {
                                        picked = Some(filter);
                                        ui.close();
                                    }
                                }
                            },
                        );
                        if let Some(filter) = picked {
                            self.panels.channel_find_filter = filter;
                        }
                    });
                });
                ui.add_space(SP_3);
                crate::widgets::search_pill(
                    ui,
                    t,
                    egui::Id::unique("channel_find_search"),
                    &crate::i18n::t("channels.search_hint"),
                    &mut self.panels.channel_find_query,
                );
                ui.add_space(SP_2);
                crate::widgets::show_scroll_area(
                    ui,
                    "channel_find_list",
                    egui::ScrollArea::vertical().auto_shrink([false, false]),
                    |ui| {
                        if self.panels.channel_find_loading {
                            Self::draw_channel_find_skeleton(ui, t);
                            return;
                        }
                        // The found card answers one query:
                        // it paints only while the search text
                        // still reads that query, so editing
                        // the text hides the stale answer.
                        let found_matches_query = self.panels.channel_found_query.as_deref()
                            == Some(self.panels.channel_find_query.trim());
                        if found_matches_query {
                            if let Some(found) = self.panels.channel_found.clone() {
                                self.draw_channel_found_card(ui, t, &found);
                                ui.add_space(SP_3);
                            }
                        }
                        let query = self.panels.channel_find_query.trim().to_lowercase();
                        let mut results: Vec<backend::LiveChannel> = self
                            .channel_suggestions()
                            .into_iter()
                            .filter(|c| query.is_empty() || c.name.to_lowercase().contains(&query))
                            .collect();
                        // The active filter orders the
                        // results: Explore and Popular keep
                        // the suggestions' follower order (the
                        // only ranking the metadata carries),
                        // New puts the most recently created
                        // first (an unknown creation time, 0,
                        // sorts last). The remaining native
                        // filters are not selectable (see
                        // ChannelFindFilter::supported).
                        if self.panels.channel_find_filter == crate::state::ChannelFindFilter::New {
                            results.sort_by_key(|c| std::cmp::Reverse(c.created_at));
                        }
                        for channel in &results {
                            if self.draw_channel_suggestion_row(ui, t, channel) {
                                follow_jid = Some(channel.jid.clone());
                            }
                        }
                        // The invite lookup is offered for
                        // every non-empty query, not only when
                        // no name matches: a query can be an
                        // invite code, or a name the user wants
                        // resolved exactly, and a cached name
                        // match resolves neither.
                        if !query.is_empty() {
                            ui.add_space(SP_2);
                            if crate::widgets::button(
                                ui,
                                t,
                                &crate::i18n::t("channels.find_action"),
                                crate::widgets::Btn::Secondary,
                            )
                            .clicked()
                            {
                                lookup_code =
                                    Some(self.panels.channel_find_query.trim().to_owned());
                            }
                        }
                    },
                );
            });
        crate::widgets::soft_right_edge(root, panel.response.rect, t);
        if back {
            self.panels.channel_find_page_open = false;
        }
        if let Some(jid) = follow_jid {
            self.follow_channel(jid);
        }
        if let Some(code) = lookup_code {
            self.submit_channel_lookup(code);
        }
    }

    /// Submits an invite lookup for a link or code: a new
    /// lookup supersedes the previous answer at once, so
    /// the old card's Follow button must not stay live
    /// while the new query is still unanswered. Shared by
    /// the Find page and the desktop panel's search.
    fn submit_channel_lookup(&mut self, code: String) {
        if code.is_empty() {
            return;
        }
        self.panels.channel_lookup_submitted = Some(code.clone());
        self.panels.channel_found = None;
        self.panels.channel_found_query = None;
        self.send_backend(BackendCommand::LookupChannel { code });
    }

    /// The Find channels page's loading state, the native
    /// skeleton: a section bar, three channel rows (a disc
    /// and two bars each), a second section bar, two more
    /// rows, all in the panel's alt surface tone.
    fn draw_channel_find_skeleton(ui: &mut egui::Ui, t: Tokens) {
        let bar = rgb(t.bg_panel_alt);
        let w = ui.available_width();
        let section = |ui: &mut egui::Ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 14.0), Sense::hover());
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(tokens::channels::SKELETON_SECTION_RADIUS),
                bar,
            );
            ui.add_space(10.0);
        };
        let row = |ui: &mut egui::Ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 64.0), Sense::hover());
            ui.painter().circle_filled(Pos2::new(rect.left() + 28.0, rect.center().y), 24.0, bar);
            let bar1 = egui::Rect::from_min_size(
                Pos2::new(rect.left() + 68.0, rect.center().y - 14.0),
                Vec2::new((w - 68.0) * 0.62, 12.0),
            );
            ui.painter().rect_filled(
                bar1,
                egui::CornerRadius::same(tokens::channels::SKELETON_ROW_RADIUS),
                bar,
            );
            let bar2 = egui::Rect::from_min_size(
                Pos2::new(rect.left() + 68.0, rect.center().y + 4.0),
                Vec2::new((w - 68.0) * 0.38, 12.0),
            );
            ui.painter().rect_filled(
                bar2,
                egui::CornerRadius::same(tokens::channels::SKELETON_ROW_RADIUS),
                bar,
            );
        };
        section(ui);
        for _ in 0..3 {
            row(ui);
        }
        ui.add_space(6.0);
        section(ui);
        for _ in 0..2 {
            row(ui);
        }
    }

    /// The create channel page: a dedicated page in the
    /// left panel, the native construction. The header is a
    /// back chevron and the page title; the photo picker is
    /// a large centred disc carrying the camera glyph, and
    /// the whole disc is the picker: a click opens the file
    /// dialog and the picked picture previews in the disc.
    /// The name is a borderless field over a full-width
    /// underline, the accent while it has focus, with the
    /// emoji button at its right end; the description is a
    /// boxed multiline field with its label inside the box;
    /// and the create action is pinned to the panel's
    /// bottom, live once a name is present and no create
    /// is already in flight. Submission is
    /// unchanged from the panel form this replaces: the same
    /// backend command, the same required-name rule, and the
    /// backend's failure answered in place (with the report
    /// actions when it is reportable). The picked picture
    /// rides the creation: the create command carries no
    /// photo, so the bytes wait in
    /// `pending_channel_create_picture` and are sent as a
    /// SetChannelPicture once the ChannelCreated event
    /// lands with the new channel's JID (the community
    /// create's pending-picture pattern). In demo mode
    /// there is no backend to set the picture on, so the
    /// pick is dropped when the local channel lands.
    pub(crate) fn draw_channel_create_page(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        let nav_inset = self.nav_scroll_inset();
        let mut back = false;
        let mut create = false;
        let mut pick_photo = false;
        let panel = self
            .list_panel(root)
            .frame(
                egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 8)),
            )
            .show(root, |ui| {
                let avail = ui.available_rect_before_wrap();
                ui.horizontal(|ui| {
                    if crate::widgets::icon_button(
                        ui,
                        t,
                        crate::icons::Icon::ArrowBack,
                        32.0,
                        &crate::i18n::t("channels.create"),
                        None,
                    )
                    .clicked()
                    {
                        back = true;
                    }
                    crate::widgets::panel_title(ui, t, &crate::i18n::t("channels.create"));
                });
                ui.add_space(SP_6);
                ui.vertical_centered(|ui| {
                    let d = 120.0;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(d), Sense::click());
                    match &self.panels.channel_create_picture {
                        Some((_, tex)) => {
                            crate::widgets::paint_photo_avatar(
                                ui.painter(),
                                rect.center(),
                                d * 0.5,
                                tex.id(),
                            );
                        }
                        None => {
                            ui.painter().circle_filled(rect.center(), d * 0.5, rgb(t.bg_panel_alt));
                            crate::icons::draw(
                                ui.painter(),
                                crate::icons::Icon::PhotoCamera,
                                rect.center(),
                                44.0,
                                rgb(t.text_secondary),
                                rgb(t.bg_panel_alt),
                            );
                            crate::icons::draw(
                                ui.painter(),
                                crate::icons::Icon::Plus,
                                rect.center() + Vec2::new(16.0, -16.0),
                                16.0,
                                rgb(t.text_secondary),
                                rgb(t.bg_panel_alt),
                            );
                        }
                    }
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        pick_photo = true;
                    }
                });
                ui.add_space(SP_6);
                self.draw_channel_create_name_field(ui, t);
                ui.add_space(SP_4);
                self.draw_channel_create_desc_field(ui, t);
                if let Some(error) = self.panels.channel_create_error.clone() {
                    ui.add_space(SP_3);
                    ui.label(
                        RichText::new(error.clone()).size(tokens::TEXT_LABEL).color(rgb(t.danger)),
                    );
                    if self.panels.channel_create_error_reportable {
                        self.draw_error_actions(ui, &error, None, "channels: create channel");
                    }
                }
                // The create action is pinned to the panel's
                // foot: space down to the bottom strip (the
                // shared button is 40 tall) and centre the
                // action in what remains.
                let bottom_pad = 12.0 + nav_inset;
                let gap = (avail.bottom() - bottom_pad - 40.0 - ui.cursor().top()).max(0.0);
                ui.add_space(gap);
                ui.vertical_centered(|ui| {
                    // One create in flight at a time: while
                    // the outcome event is outstanding the
                    // action rests disabled, so a second
                    // submit cannot overwrite the pending
                    // picture or claim the first result.
                    let ready = !self.panels.channel_create_name.trim().is_empty()
                        && !self.panels.channel_create_pending;
                    if crate::widgets::button_enabled(
                        ui,
                        t,
                        &crate::i18n::t("channels.create_action"),
                        crate::widgets::Btn::Primary,
                        ready,
                    )
                    .clicked()
                    {
                        create = true;
                    }
                });
            });
        crate::widgets::soft_right_edge(root, panel.response.rect, t);
        if pick_photo {
            pick_channel_create_picture(self, root.ctx());
        }
        if back {
            self.panels.channel_create_open = false;
            self.panels.channel_create_error = None;
            // Leaving mid-flight abandons the picture send:
            // the pending bytes must not ride a later
            // channel. The preview itself stays, a draft
            // like the name and description, and the
            // in-flight mark stays too: only the outcome
            // event clears it, so reopening the page cannot
            // submit a second create over the first.
            self.panels.pending_channel_create_picture = None;
        }
        if create {
            let name = self.panels.channel_create_name.trim().to_owned();
            if name.is_empty() {
                self.panels.channel_create_error = Some(crate::i18n::t("channels.name_required"));
                self.panels.channel_create_error_reportable = false;
            } else if self.panels.channel_create_pending {
                // The disabled action already rests here;
                // the guard keeps a stray submit from
                // overwriting the pending picture while the
                // first create's outcome is outstanding.
            } else if self.session.live.is_some() {
                self.panels.channel_create_error = None;
                self.panels.channel_create_error_reportable = false;
                // The picked picture waits for the created
                // event: the preview stays for a retry after
                // a failure, so the bytes are cloned into
                // the pending slot rather than taken.
                self.panels.pending_channel_create_picture =
                    self.panels.channel_create_picture.as_ref().map(|(bytes, _)| bytes.clone());
                let dispatched = self.send_backend_outcome(BackendCommand::CreateChannel {
                    name,
                    description: self.panels.channel_create_desc.trim().to_owned(),
                });
                if dispatched {
                    self.panels.channel_create_pending = true;
                } else {
                    // The command never left: no outcome
                    // event is coming, so neither the
                    // in-flight mark nor the pending
                    // picture may wait for one. The
                    // dispatch failure already raised its
                    // notice; the draft stays for a retry.
                    self.panels.pending_channel_create_picture = None;
                }
            } else {
                // Demo mode creates the channel locally, the
                // way demo community creation lands at once:
                // the roster gains the channel row, the page
                // closes and clears like the live created
                // event lands it, and the new channel opens.
                // The silent no-op this replaces left the
                // submit looking accepted while nothing was
                // created anywhere. The picked picture is
                // dropped with the form: demo rows carry no
                // per-chat photo store to set it on.
                self.panels.channel_create_error = None;
                self.panels.channel_create_error_reportable = false;
                self.panels.channel_create_picture = None;
                let id = self.chatlist.chats.iter().map(|c| c.id).max().unwrap_or(0) + 1;
                let mut chat = core::model::Chat {
                    id,
                    kind: ChatKind::Channel,
                    title: name,
                    subtitle: String::new(),
                    preview: String::new(),
                    preview_sender: None,
                    preview_mine: false,
                    preview_delivery: None,
                    preview_media: None,
                    time: String::new(),
                    unread: 0,
                    mentions: 0,
                    pinned: false,
                    muted: true,
                    mute_until: 0,
                    favorite: false,
                    avatar_seed: (id * 71 % 251) as u8,
                    verified: false,
                    meta_ai: false,
                    community: None,
                    archived: false,
                    locked: false,
                    ephemeral_secs: 0,
                    messages: Vec::new(),
                };
                chat.sync_preview_from_last();
                self.chatlist.chats.push(chat);
                self.panels.channel_create_open = false;
                self.panels.channel_create_name.clear();
                self.panels.channel_create_desc.clear();
                self.select_chat_now(id);
            }
        }
    }

    /// The create page's name field: a borderless editor
    /// over a full-width underline (the border tone at rest,
    /// the accent while the field has focus) with the emoji
    /// button at its right end, the native construction. A
    /// pick from the emoji popup appends to the name.
    fn draw_channel_create_name_field(&mut self, ui: &mut egui::Ui, t: Tokens) {
        let mut picked: Option<String> = None;
        let row = ui.horizontal(|ui| {
            let field_w = (ui.available_width() - 40.0).max(80.0);
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.panels.channel_create_name)
                    .frame(egui::Frame::NONE)
                    .hint_text(crate::i18n::t("channels.name_placeholder"))
                    .desired_width(field_w)
                    .font(egui::FontId::proportional(tokens::TEXT_BODY))
                    .margin(Margin::symmetric(0, 6)),
            );
            let smile = crate::widgets::icon_button(
                ui,
                t,
                crate::icons::Icon::Smile,
                28.0,
                &crate::i18n::t("emoji.tab"),
                None,
            );
            picked = channel_emoji_pick(t, &smile, ui.ctx());
            resp.has_focus()
        });
        let rect = row.response.rect;
        let color = if row.inner { rgb(t.accent) } else { rgb(t.border) };
        ui.painter().line_segment(
            [
                Pos2::new(rect.left(), rect.bottom() - 1.0),
                Pos2::new(rect.right(), rect.bottom() - 1.0),
            ],
            Stroke::new(1.5, color),
        );
        if let Some(emoji) = picked {
            self.panels.channel_create_name.push_str(&emoji);
        }
    }

    /// The create page's description field: a filled box
    /// with its label inside at the top left and the emoji
    /// button at the top right, over a borderless multiline
    /// editor, the native construction. A pick from the
    /// emoji popup appends to the description.
    fn draw_channel_create_desc_field(&mut self, ui: &mut egui::Ui, t: Tokens) {
        let mut picked: Option<String> = None;
        egui::Frame::new()
            .fill(crate::widgets::field_fill(t))
            .corner_radius(egui::CornerRadius::same(crate::theme::RADIUS_SMALL))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(crate::i18n::t("channels.desc_label"))
                            .size(tokens::TEXT_LABEL)
                            .color(rgb(t.text_secondary)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let smile = crate::widgets::icon_button(
                            ui,
                            t,
                            crate::icons::Icon::Smile,
                            24.0,
                            &crate::i18n::t("emoji.tab"),
                            None,
                        );
                        picked = channel_emoji_pick(t, &smile, ui.ctx());
                    });
                });
                ui.add_space(SP_1);
                ui.add(
                    egui::TextEdit::multiline(&mut self.panels.channel_create_desc)
                        .frame(egui::Frame::NONE)
                        .hint_text(crate::i18n::t("channels.desc_hint"))
                        .desired_width(ui.available_width())
                        .desired_rows(4)
                        .font(egui::FontId::proportional(tokens::TEXT_BODY2)),
                );
            });
        if let Some(emoji) = picked {
            self.panels.channel_create_desc.push_str(&emoji);
        }
    }

    /// The found channel's preview card: identity, follower
    /// count, description, and the follow state. Following
    /// files the channel's chat row (the backend emits it
    /// ahead of the follow event), so a followed card offers
    /// the way in.
    fn draw_channel_found_card(
        &mut self,
        ui: &mut egui::Ui,
        t: Tokens,
        found: &backend::LiveChannel,
    ) {
        let mut follow = false;
        let mut open = false;
        egui::Frame::new()
            .fill(rgb(t.bg_panel_alt))
            .corner_radius(egui::CornerRadius::same(tokens::RADIUS_SMALL))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // The name is a truncating galley bounded
                    // by the card's width minus the verified
                    // badge's reserve: a raw unbounded label
                    // lets a long server name paint past the
                    // card and push the badge offscreen.
                    let spacing = ui.spacing().item_spacing.x;
                    let badge_w = if found.verified { spacing + 16.0 } else { 0.0 };
                    let name_max = (ui.available_width() - badge_w).max(0.0);
                    let mut job = egui::text::LayoutJob::single_section(
                        found.name.clone(),
                        egui::TextFormat {
                            font_id: crate::theme::semibold(tokens::channels::FOUND_NAME_SIZE),
                            color: rgb(t.text_primary),
                            ..Default::default()
                        },
                    );
                    job.wrap = egui::text::TextWrapping::from_wrap_mode_and_width(
                        egui::TextWrapMode::Truncate,
                        name_max,
                    );
                    let galley = ui.painter().layout_job(job);
                    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
                    ui.painter().galley(rect.min, galley, rgb(t.text_primary));
                    if found.verified {
                        let (r, _) =
                            ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                        crate::widgets::verified_badge(ui.painter(), r.center(), 7.5, t);
                    }
                });
                ui.label(
                    RichText::new(followers_text(found.followers))
                        .size(tokens::TEXT_LABEL)
                        .color(rgb(t.text_secondary)),
                );
                if !found.description.is_empty() {
                    ui.add_space(SP_1);
                    ui.label(
                        RichText::new(&found.description)
                            .size(tokens::TEXT_LABEL)
                            .color(rgb(t.text_secondary)),
                    );
                }
                ui.add_space(SP_2);
                if found.role == backend::LiveChannelRole::Guest {
                    if crate::widgets::button(
                        ui,
                        t,
                        &crate::i18n::t("channels.follow"),
                        crate::widgets::Btn::Primary,
                    )
                    .clicked()
                    {
                        follow = true;
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(crate::i18n::t("channels.following"))
                                .size(tokens::TEXT_LABEL)
                                .color(rgb(t.accent)),
                        );
                        ui.add_space(SP_2);
                        if crate::widgets::button(
                            ui,
                            t,
                            &crate::i18n::t("channels.open"),
                            crate::widgets::Btn::Secondary,
                        )
                        .clicked()
                        {
                            open = true;
                        }
                    });
                }
            });
        if follow {
            self.follow_channel(found.jid.clone());
        }
        if open {
            let chat_id = crate::live::jid_id(&found.jid);
            if self.chatlist.chats.iter().any(|c| c.id == chat_id) {
                self.panels.channel_found = None;
                self.panels.channel_find_page_open = false;
                self.select_chat_now(chat_id);
            }
        }
    }
}

/// Resolves the admin target field into the JID the
/// backend commands carry: an address typed with its
/// domain passes as it is, a bare phone number (the form
/// the group participant ops accept) gains the WhatsApp
/// user domain, and anything else is not an address.
pub(crate) fn channel_admin_jid(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.contains('@') {
        let (local, domain) = trimmed.split_once('@')?;
        if local.is_empty() || domain.is_empty() {
            return None;
        }
        return Some(trimmed.to_owned());
    }
    let digits: String = trimmed.chars().filter(char::is_ascii_digit).collect();
    if (7..=15).contains(&digits.len()) {
        Some(format!("{digits}@s.whatsapp.net"))
    } else {
        None
    }
}

/// Whether the guest notice must stack instead of sitting
/// on one row: text plus gap plus the follow button measure
/// 328 px in the widest locale, so below 344 the centered
/// row would clip at the pane's edges (the window's minimum
/// width is 320).
fn guest_notice_stacks(pane_width: f32) -> bool {
    pane_width < 344.0
}

impl crate::state::App {
    /// The profile picture for one channel row, resolved
    /// exactly like a chat-list row: ensure the pipeline
    /// has asked for the channel's picture, then hand back
    /// the decoded texture to paint. No session, no JID or
    /// no picture yet resolves to None and the row paints
    /// its default avatar.
    pub(crate) fn channel_row_photo(
        &mut self,
        ctx: &egui::Context,
        chat_id: u64,
    ) -> Option<egui::TextureId> {
        let jid = self.session.live.as_ref().and_then(|s| s.jids.get(&chat_id)).cloned()?;
        self.ensure_avatar(ctx, &jid);
        self.live_avatar(&jid).map(|tex| tex.id())
    }

    /// Whether the open conversation is a channel whose role
    /// keeps the composer: admins and owners post, followers
    /// and guests get the bar, and a channel whose metadata
    /// has not landed yet gets the bar too (channels are
    /// one-way until the role proves otherwise). With no live
    /// session no metadata can land at all: the roster
    /// presents its channels as ones the user follows, so
    /// the follower bar stands there too.
    pub(crate) fn channel_composer_blocked(&self, chat: &Chat) -> Option<backend::LiveChannelRole> {
        if chat.kind != ChatKind::Channel {
            return None;
        }
        if !self.session.live_mode {
            return Some(backend::LiveChannelRole::Follower);
        }
        let role = self
            .channel_meta_for(chat.id)
            .map(|m| m.role)
            .unwrap_or(backend::LiveChannelRole::Guest);
        if role.can_post() {
            None
        } else {
            Some(role)
        }
    }

    /// The follower notice that replaces the composer in a
    /// channel the user cannot post to: the reason, and for
    /// a guest the follow action itself. It sits in the
    /// composer's zone, anchored to the panel's bottom the
    /// same way the composer floats: drawn as a layout child
    /// after the stream it would land below the visible
    /// rect, because the stream takes the full height. The
    /// notice itself is plain centered text, no container:
    /// WhatsApp prints it as system text, not as a bubble
    /// floating in the message flow.
    pub(crate) fn draw_channel_follower_bar(
        &mut self,
        ui: &mut egui::Ui,
        full_rect: egui::Rect,
        chat: &Chat,
        role: backend::LiveChannelRole,
    ) {
        let t = self.tokens();
        let mut follow = false;
        // The notice sizes to its content and the area
        // centers that box on the panel: no width is forced,
        // so there is nothing for the text to left-align in.
        egui::Area::new(egui::Id::unique("channel_follower_float"))
            .fixed_pos(egui::Pos2::new(
                full_rect.center().x,
                full_rect.bottom() - crate::conversation::COMPOSER_LIFT,
            ))
            .pivot(egui::Align2::CENTER_BOTTOM)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                ui.set_min_height(40.0);
                let guest = role == backend::LiveChannelRole::Guest;
                let text = if guest {
                    crate::i18n::t("channels.bar_guest")
                } else {
                    crate::i18n::t("channels.bar_follower")
                };
                if guest && guest_notice_stacks(full_rect.width()) {
                    // Too narrow for the row: the text and
                    // the button stack, both centered, so
                    // neither clips at the window's edge.
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(text)
                                .size(tokens::TEXT_LABEL)
                                .color(rgb(t.text_secondary)),
                        );
                        ui.add_space(SP_2);
                        if crate::widgets::button(
                            ui,
                            t,
                            &crate::i18n::t("channels.bar_follow_action"),
                            crate::widgets::Btn::Primary,
                        )
                        .clicked()
                        {
                            follow = true;
                        }
                    });
                    return;
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(text).size(tokens::TEXT_LABEL).color(rgb(t.text_secondary)),
                    );
                    if guest {
                        ui.add_space(SP_3);
                        if crate::widgets::button(
                            ui,
                            t,
                            &crate::i18n::t("channels.bar_follow_action"),
                            crate::widgets::Btn::Primary,
                        )
                        .clicked()
                        {
                            follow = true;
                        }
                    }
                });
            });
        if follow {
            if let Some(jid) = self.live_jid(chat.id) {
                self.follow_channel(jid);
            }
        }
    }

    /// The channel poll composer: question, options, the
    /// multiple-answers toggle, and the post action. Posting
    /// goes through CreateChannelPoll; the poll itself lands
    /// in the stream from the backend's history, and its
    /// failure is a banner.
    pub(crate) fn draw_channel_poll_composer(&mut self, ctx: &egui::Context) {
        let Some(chat_id) = self.panels.channel_poll_for else {
            return;
        };
        let t = self.tokens();
        let mut send = false;
        let mut cancel = false;
        cancel |= crate::widgets::dialog_dismissed(ctx, "channel_poll", t);
        egui::Window::new(crate::i18n::t("channels.poll_title"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(crate::widgets::dialog_frame(t))
            .show(ctx, |ui| {
                ui.set_width(crate::widgets::dialog_content_width(ctx));
                crate::widgets::dialog_title(ui, &crate::i18n::t("channels.poll_title"));
                ui.add_space(SP_2);
                let field_w = ui.available_width().max(120.0);
                crate::widgets::text_field(
                    ui,
                    t,
                    &mut self.panels.channel_poll_question,
                    &crate::i18n::t("channels.poll_question"),
                    field_w,
                );
                // The options list scrolls between the pinned
                // question field above and the pinned toggle
                // and Cancel / Send row below: at 12 options
                // the unscrolled content totals about 620 px
                // centred on the 480 height, which pushed the
                // action row below the bottom edge.
                // The cap follows the same derivation: the
                // screen height minus the dialog frame, the
                // title row, the question field, the add row,
                // the toggle and the action row (about 350 px
                // of chrome at the 480 minimum height, the
                // dialog shell's taller frame and title
                // included).
                let options_max = (ui.ctx().content_rect().height() - 272.0).max(120.0);
                egui::ScrollArea::vertical().max_height(options_max).show(ui, |ui| {
                    for (i, opt) in self.panels.channel_poll_options.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("{}.", i + 1));
                            crate::widgets::text_field(
                                ui,
                                t,
                                opt,
                                &crate::i18n::tf("channels.poll_option", "n", &(i + 1).to_string()),
                                ui.available_width().max(80.0),
                            );
                        });
                    }
                });
                let mut add_option = false;
                if self.panels.channel_poll_options.len() < 12
                    && crate::widgets::button(
                        ui,
                        t,
                        &crate::i18n::t("channels.poll_add_option"),
                        crate::widgets::Btn::Secondary,
                    )
                    .clicked()
                {
                    add_option = true;
                }
                if add_option {
                    self.panels.channel_poll_options.push(String::new());
                }
                ui.checkbox(
                    &mut self.panels.channel_poll_multiple,
                    crate::i18n::t("channels.poll_multiple"),
                );
                let (c, s) = crate::widgets::dialog_actions(
                    ui,
                    t,
                    &crate::i18n::t("common.cancel"),
                    &crate::i18n::t("channels.poll_send"),
                    crate::widgets::Btn::Primary,
                );
                cancel |= c;
                send |= s;
            });
        if cancel {
            self.panels.channel_poll_for = None;
        }
        if send {
            let options: Vec<String> = self
                .panels
                .channel_poll_options
                .iter()
                .map(|o| o.trim().to_owned())
                .filter(|o| !o.is_empty())
                .collect();
            if self.panels.channel_poll_question.trim().is_empty() || options.len() < 2 {
                self.shell.notice = Some(Notice::info(crate::i18n::t("channels.poll_needs")));
            } else if let Some(jid) = self.live_jid(chat_id) {
                let dispatched = self.send_backend_outcome(BackendCommand::CreateChannelPoll {
                    jid,
                    question: self.panels.channel_poll_question.trim().to_owned(),
                    options,
                    multiple: self.panels.channel_poll_multiple,
                });
                if dispatched {
                    // The form is consumed only once the
                    // command has left; on a dispatch
                    // failure the draft stays for a retry.
                    self.panels.channel_poll_for = None;
                    self.panels.channel_poll_question.clear();
                    self.panels.channel_poll_options = vec![String::new(), String::new()];
                    self.panels.channel_poll_multiple = false;
                }
            }
        }
    }
}

/// A Channels row context-menu pick, applied after the
/// panel renders (the menu borrows the panel's state).
#[derive(Debug, Clone, Copy)]
enum ChannelPick {
    Open,
    Info,
    Mute(bool),
    Unfollow,
}

#[cfg(test)]
mod tests {
    use super::{channel_admin_jid, guest_notice_stacks};

    #[test]
    fn admin_targets_resolve_from_numbers_and_addresses() {
        assert_eq!(
            channel_admin_jid("+1 (555) 123-4567").as_deref(),
            Some("15551234567@s.whatsapp.net")
        );
        assert_eq!(channel_admin_jid("15551234567@lid").as_deref(), Some("15551234567@lid"));
        assert_eq!(channel_admin_jid("not an address"), None);
        assert_eq!(channel_admin_jid("123"), None);
        assert_eq!(channel_admin_jid("@s.whatsapp.net"), None);
        assert_eq!(channel_admin_jid(""), None);
    }

    /// One headless frame of the channel create page at a
    /// fixed screen size.
    fn run_create_page(
        app: &mut crate::state::App,
        ctx: &egui::Context,
        frame: &mut u32,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        *frame += 1;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(500.0, 800.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(*frame) * 0.05),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("channel_create_test_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_channel_create_page(&mut root);
        });
        out.textures_delta.clear();
        out
    }

    fn painted_rect(out: &egui::FullOutput, needle: &str) -> Option<egui::Rect> {
        out.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text.contains(needle) => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
    }

    /// One headless frame of the Find channels page at a
    /// fixed screen size.
    fn run_find_page(
        app: &mut crate::state::App,
        ctx: &egui::Context,
        frame: &mut u32,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        *frame += 1;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(500.0, 800.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(*frame) * 0.05),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("channel_find_test_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_channel_find_page(&mut root);
        });
        out.textures_delta.clear();
        out
    }

    fn painted_texts(out: &egui::FullOutput) -> Vec<String> {
        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(shape) => Some(shape.galley.job.text.clone()),
                _ => None,
            })
            .collect()
    }

    /// The found card paints only while the search text
    /// still reads the query it answers: editing the
    /// query hides the stale card, so its Follow button
    /// cannot be reached for a query the user no longer
    /// asks about.
    #[test]
    fn found_card_hides_when_the_query_changes() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = crate::state::App::new(crate::state::Args::for_test(), &ctx);
        assert!(app.session.live.is_none(), "the test constructor starts no live session");
        app.session.live = None;
        app.session.live_mode = false;
        app.panels.channel_find_page_open = true;
        app.panels.channel_find_loading = false;
        app.panels.channel_found = Some(backend::LiveChannel {
            jid: "123@newsletter".to_owned(),
            name: "Found Channel Zed".to_owned(),
            description: String::new(),
            followers: 42,
            verified: false,
            role: backend::LiveChannelRole::Guest,
            muted: false,
            follower_muted: false,
            invite_code: None,
            created_at: 0,
        });
        app.panels.channel_found_query = Some("invite-a".to_owned());
        app.panels.channel_find_query = "invite-a".to_owned();
        let mut frame = 0;
        let out = run_find_page(&mut app, &ctx, &mut frame, Vec::new());
        let painted = painted_texts(&out);
        assert!(
            painted.iter().any(|text| text.contains("Found Channel Zed")),
            "the card paints for its own query: {painted:?}"
        );
        app.panels.channel_find_query = "invite-b".to_owned();
        let out = run_find_page(&mut app, &ctx, &mut frame, Vec::new());
        let painted = painted_texts(&out);
        assert!(
            painted.iter().all(|text| !text.contains("Found Channel Zed")),
            "editing the query hides the stale card: {painted:?}"
        );
    }

    /// Opening a followed channel from portrait Updates
    /// leaves Updates for the list screen: selecting the
    /// chat alone never showed the conversation, because
    /// the shell draws it only on a list screen while
    /// the Updates branch draws just the Updates surface.
    #[test]
    fn opening_a_followed_channel_leaves_updates() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = crate::state::App::new(crate::state::Args::for_test(), &ctx);
        assert!(app.session.live.is_none(), "the test constructor starts no live session");
        app.session.live = None;
        app.session.live_mode = false;
        let mut chats = core::model::demo_chats();
        for chat in &mut chats {
            chat.messages = core::model::demo_messages_for(chat.id);
            chat.sync_preview_from_last();
        }
        app.chatlist.chats = chats;
        app.shell.screen = crate::state::Screen::Updates;
        let channel = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.kind == core::model::ChatKind::Channel)
            .expect("the demo roster follows a channel")
            .id;
        app.apply_channel_row_pick(Some(channel), None);
        assert_eq!(
            app.shell.screen,
            crate::state::Screen::Chats,
            "the open channel leaves Updates for the list screen"
        );
        assert_eq!(app.chatlist.selected_chat, channel, "the channel is the open chat");
        assert!(app.shell.conversation_open, "the conversation opens over the list");
    }

    /// A demo-mode channel submit creates the channel
    /// locally: the regression test for the submit that
    /// rode a backend with no session behind it and
    /// silently went nowhere.
    #[test]
    fn demo_channel_create_lands_a_local_channel() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = crate::state::App::new(crate::state::Args::for_test(), &ctx);
        assert!(
            app.session.live.is_none(),
            "the offline constructor must not start a live session"
        );
        app.session.live_mode = false;
        app.panels.channel_create_open = true;
        app.panels.channel_create_name = "Weekend Builds".to_owned();
        let mut frame = 0;
        let mut out = run_create_page(&mut app, &ctx, &mut frame, Vec::new());
        for _ in 0..3 {
            out = run_create_page(&mut app, &ctx, &mut frame, Vec::new());
        }
        let action = painted_rect(&out, "Create channel").expect("the create action paints");
        let at = action.center();
        run_create_page(&mut app, &ctx, &mut frame, vec![egui::Event::PointerMoved(at)]);
        let event = |pressed: bool| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run_create_page(&mut app, &ctx, &mut frame, vec![event(true)]);
        run_create_page(&mut app, &ctx, &mut frame, vec![event(false)]);
        run_create_page(&mut app, &ctx, &mut frame, Vec::new());
        let created = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.title == "Weekend Builds")
            .expect("the channel exists in the roster");
        assert_eq!(created.kind, core::model::ChatKind::Channel);
        assert!(!app.panels.channel_create_open, "the create page closes");
        assert!(app.panels.channel_create_name.is_empty(), "the form clears");
        assert_eq!(app.chatlist.selected_chat, created.id, "the new channel opens");
    }

    #[test]
    fn the_guest_notice_stacks_only_below_the_row_width() {
        // The window's minimum width: the 328 px row
        // cannot fit, so it stacks.
        assert!(guest_notice_stacks(320.0));
        assert!(guest_notice_stacks(343.0));
        // At and above the threshold the row fits whole.
        assert!(!guest_notice_stacks(344.0));
        assert!(!guest_notice_stacks(550.0));
        assert!(!guest_notice_stacks(1440.0));
    }

    /// One headless frame of the Channels panel at a
    /// fixed screen size.
    fn run_channels_panel(
        app: &mut crate::state::App,
        ctx: &egui::Context,
        frame: &mut u32,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        *frame += 1;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(500.0, 800.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(*frame) * 0.05),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("channels_panel_test_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_channels_panel(&mut root);
        });
        out.textures_delta.clear();
        out
    }

    fn seed_demo_chats(app: &mut crate::state::App) {
        let mut chats = core::model::demo_chats();
        for chat in &mut chats {
            chat.messages = core::model::demo_messages_for(chat.id);
            chat.sync_preview_from_last();
        }
        app.chatlist.chats = chats;
    }

    /// The panel's search pill filters the followed rows
    /// by title: a query matching one demo channel hides
    /// the other, the native S12 pill's job.
    #[test]
    fn panel_search_filters_the_followed_rows() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = crate::state::App::new(crate::state::Args::for_test(), &ctx);
        assert!(app.session.live.is_none(), "the test constructor starts no live session");
        app.session.live = None;
        app.session.live_mode = false;
        seed_demo_chats(&mut app);
        let mut frame = 0;
        let out = run_channels_panel(&mut app, &ctx, &mut frame, Vec::new());
        let painted = painted_texts(&out);
        assert!(
            painted.iter().any(|text| text.contains("City News Daily")),
            "control: City News Daily paints with no query: {painted:?}"
        );
        assert!(
            painted.iter().any(|text| text.contains("Rust Weekly")),
            "control: Rust Weekly paints with no query: {painted:?}"
        );
        app.panels.channel_panel_query = "rust".to_owned();
        let out = run_channels_panel(&mut app, &ctx, &mut frame, Vec::new());
        let painted = painted_texts(&out);
        assert!(
            painted.iter().any(|text| text.contains("Rust Weekly")),
            "the matching channel paints: {painted:?}"
        );
        assert!(
            painted.iter().all(|text| !text.contains("City News Daily")),
            "the other channel is filtered out: {painted:?}"
        );
    }

    /// The desktop panel carries no discovery block: the
    /// WA Web headline, sub-line and Explore more button
    /// are gone, and the search pill paints under the
    /// header instead.
    #[test]
    fn panel_has_no_discovery_block() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = crate::state::App::new(crate::state::Args::for_test(), &ctx);
        assert!(app.session.live.is_none(), "the test constructor starts no live session");
        app.session.live = None;
        app.session.live_mode = false;
        seed_demo_chats(&mut app);
        let mut frame = 0;
        let out = run_channels_panel(&mut app, &ctx, &mut frame, Vec::new());
        let painted = painted_texts(&out);
        for banned in [
            "Stay updated on your favorite topics",
            "Find channels to follow below",
            "Explore more",
        ] {
            assert!(
                painted.iter().all(|text| !text.contains(banned)),
                "the discovery block is gone from the panel: {painted:?}"
            );
        }
        assert!(
            painted.iter().any(|text| text.contains("Search")),
            "the search pill paints under the header: {painted:?}"
        );
    }

    /// A suggestion whose directory entry carries no name
    /// shows the fallback label instead of a blank row.
    #[test]
    fn suggestion_row_falls_back_when_the_name_is_empty() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = crate::state::App::new(crate::state::Args::for_test(), &ctx);
        assert!(app.session.live.is_none(), "the test constructor starts no live session");
        app.session.live = None;
        app.session.live_mode = false;
        let channel = backend::LiveChannel {
            jid: "123@newsletter".to_owned(),
            name: String::new(),
            description: String::new(),
            followers: 42,
            verified: false,
            role: backend::LiveChannelRole::Guest,
            muted: false,
            follower_muted: false,
            invite_code: None,
            created_at: 0,
        };
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(500.0, 800.0));
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("channel_suggestion_test_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            let t = app.tokens();
            app.draw_channel_suggestion_row(&mut root, t, &channel);
        });
        out.textures_delta.clear();
        let painted = painted_texts(&out);
        assert!(
            painted.iter().any(|text| text == "Channel"),
            "a nameless suggestion shows the fallback label: {painted:?}"
        );
        assert!(
            painted.iter().any(|text| text.contains("Follow")),
            "the Follow pill still paints: {painted:?}"
        );
    }

    /// A demo-mode channel submit drops the picked picture
    /// with the form: demo rows carry no per-chat photo
    /// store to set it on. The channel itself still lands.
    #[test]
    fn demo_create_drops_the_picked_picture() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = crate::state::App::new(crate::state::Args::for_test(), &ctx);
        assert!(
            app.session.live.is_none(),
            "the offline constructor must not start a live session"
        );
        app.session.live_mode = false;
        app.panels.channel_create_open = true;
        app.panels.channel_create_name = "Weekend Builds".to_owned();
        let tex = ctx.load_texture(
            "test_channel_photo",
            egui::ColorImage::filled([2, 2], egui::Color32::RED),
            egui::TextureOptions::default(),
        );
        app.panels.channel_create_picture = Some((vec![1, 2, 3], tex));
        let mut frame = 0;
        let mut out = run_create_page(&mut app, &ctx, &mut frame, Vec::new());
        for _ in 0..3 {
            out = run_create_page(&mut app, &ctx, &mut frame, Vec::new());
        }
        let action = painted_rect(&out, "Create channel").expect("the create action paints");
        let at = action.center();
        run_create_page(&mut app, &ctx, &mut frame, vec![egui::Event::PointerMoved(at)]);
        let event = |pressed: bool| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run_create_page(&mut app, &ctx, &mut frame, vec![event(true)]);
        run_create_page(&mut app, &ctx, &mut frame, vec![event(false)]);
        run_create_page(&mut app, &ctx, &mut frame, Vec::new());
        let created = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.title == "Weekend Builds")
            .expect("the channel exists in the roster");
        assert_eq!(created.kind, core::model::ChatKind::Channel);
        assert!(
            app.panels.channel_create_picture.is_none(),
            "the demo create drops the picked picture"
        );
    }

    /// The desktop panel search keeps the invite lookup
    /// reachable without the discovery block: a query
    /// matching no followed row still offers Find
    /// channel, and clicking it opens the Find page
    /// seeded with the query and submits the lookup, so
    /// a channel absent from the cached directory can be
    /// resolved by link or code from the desktop panel.
    #[test]
    fn panel_search_offers_the_invite_lookup() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = crate::state::App::new(crate::state::Args::for_test(), &ctx);
        assert!(app.session.live.is_none(), "the test constructor starts no live session");
        app.session.live = None;
        app.session.live_mode = false;
        seed_demo_chats(&mut app);
        app.panels.channel_panel_query = "invite-code-xyz".to_owned();
        let mut frame = 0;
        let mut out = run_channels_panel(&mut app, &ctx, &mut frame, Vec::new());
        for _ in 0..3 {
            out = run_channels_panel(&mut app, &ctx, &mut frame, Vec::new());
        }
        let action = painted_rect(&out, "Find channel")
            .expect("the invite lookup action paints under the search results");
        let at = action.center();
        run_channels_panel(&mut app, &ctx, &mut frame, vec![egui::Event::PointerMoved(at)]);
        let event = |pressed: bool| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run_channels_panel(&mut app, &ctx, &mut frame, vec![event(true)]);
        run_channels_panel(&mut app, &ctx, &mut frame, vec![event(false)]);
        run_channels_panel(&mut app, &ctx, &mut frame, Vec::new());
        assert!(app.panels.channel_find_page_open, "the lookup opens the Find page");
        assert_eq!(
            app.panels.channel_find_query, "invite-code-xyz",
            "the Find page is seeded with the panel query"
        );
        assert_eq!(
            app.panels.channel_lookup_submitted.as_deref(),
            Some("invite-code-xyz"),
            "the lookup is submitted for the entered code"
        );
    }

    /// While a channel create is in flight the Create
    /// action rests disabled: a second submit cannot land
    /// a second channel over the first, so the pending
    /// picture and the outcome event stay mapped to the
    /// one create that was dispatched.
    #[test]
    fn a_pending_create_blocks_a_second_submit() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = crate::state::App::new(crate::state::Args::for_test(), &ctx);
        assert!(
            app.session.live.is_none(),
            "the offline constructor must not start a live session"
        );
        app.session.live_mode = false;
        app.panels.channel_create_open = true;
        app.panels.channel_create_name = "Weekend Builds".to_owned();
        app.panels.channel_create_pending = true;
        let mut frame = 0;
        let mut out = run_create_page(&mut app, &ctx, &mut frame, Vec::new());
        for _ in 0..3 {
            out = run_create_page(&mut app, &ctx, &mut frame, Vec::new());
        }
        let action = painted_rect(&out, "Create channel").expect("the create action paints");
        let at = action.center();
        run_create_page(&mut app, &ctx, &mut frame, vec![egui::Event::PointerMoved(at)]);
        let event = |pressed: bool| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run_create_page(&mut app, &ctx, &mut frame, vec![event(true)]);
        run_create_page(&mut app, &ctx, &mut frame, vec![event(false)]);
        run_create_page(&mut app, &ctx, &mut frame, Vec::new());
        assert!(
            app.chatlist.chats.iter().all(|c| c.title != "Weekend Builds"),
            "no second channel lands while a create is pending"
        );
        assert!(app.panels.channel_create_open, "the create page stays open");
        assert!(app.panels.channel_create_pending, "the in-flight mark waits for its outcome");
    }
}

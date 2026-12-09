//! Channels surface: the dedicated left panel
//! behind the rail's Channels entry, the channel
//! conversation's follower bar, and the channel info dock.
//!
//! The panel follows the owner's left-panel rule: channels
//! are a list surface, and the conversation stays on the
//! right. Rows are the roster's channel chats rendered with
//! the shared chat row; everything the roster cannot say
//! (role, follower count, verified flag, invite code) comes
//! from the backend's channel metadata in the live session.
//! The list is the account's own channels only: the ones
//! it follows and the ones it owns or admins. There is no
//! channel directory or discovery surface. The header
//! always carries the plus; creation is a dedicated page
//! in the panel that replaces the list while it is open. The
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
use eframe::egui::{self, Margin, Pos2, RichText, Sense, Stroke, Vec2};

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

/// The emoji popup behind the create name field's emoji button:
/// the picker's own emoji table in a scrollable grid,
/// grouped as the picker groups it. Returns the picked
/// emoji; the popup closes on the pick.
fn channel_emoji_pick(t: Tokens, anchor: &egui::Response) -> Option<String> {
    let mut picked: Option<String> = None;
    crate::widgets::stock_menu_popup(
        anchor,
        t,
        Some(272.0),
        crate::widgets::StockMenuFrame::Padded,
        |ui| {
            egui::ScrollArea::vertical().max_height(264.0).auto_shrink([false, false]).show(
                ui,
                |ui| {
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
                                        egui::RichText::new(*emoji)
                                            .size(tokens::channels::EMOJI_SIZE),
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
                },
            );
            if picked.is_some() {
                ui.close();
            }
        },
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
        .map_err(|e| crate::i18n::tf("channels.photo_read_error", "error", &e.to_string()))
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
                app.shell.notice = Some(Notice::error(crate::i18n::tf(
                    "channels.photo_unusable",
                    "error",
                    &e.to_string(),
                )));
            }
        },
        Err(e) => {
            app.shell.notice = Some(Notice::error(e));
        }
    }
}

/// The channels panel's empty answer: the composed
/// empty state when the account has no channels, and
/// the plain no-results line when a search matches
/// none of its own. Never a directory suggestion.
fn channels_panel_empty(ui: &mut egui::Ui, t: Tokens, query_empty: bool) {
    if query_empty {
        crate::empty_states::composed(
            ui,
            t,
            crate::icons::Icon::Channel,
            "channels.empty_title",
            "channels.empty_caption",
        );
    } else {
        // A search that matches none of the
        // account's own channels says so plainly:
        // the blank panel this replaces read as a
        // loading or broken list, and the answer
        // is never a directory suggestion.
        crate::empty_states::inline(
            ui,
            t,
            crate::empty_states::Pictogram::Search,
            &crate::i18n::t("search.no_results"),
        );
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
    /// construction, and filters the account's own channel
    /// rows (followed, owned and admined alike) by title.
    /// The panel carries no discovery block and no
    /// directory suggestions: the rows are the whole
    /// surface. While the create page is open it replaces
    /// the list wholesale (see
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
        let _live = self.session.live_mode;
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
                // plus is the header's only action).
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
                    &crate::i18n::t("search.clear"),
                    &mut self.panels.channel_panel_query,
                );
                ui.add_space(SP_2);
                // Rows: the roster's channel chats, newest
                // first like the chat list, filtered by the
                // pill's text. Rows only, the native S12
                // shape: followed and owned channels alike,
                // nothing the account does not have.
                let query = self.panels.channel_panel_query.trim().to_lowercase();
                let rows: Vec<Chat> = self
                    .chatlist
                    .chats
                    .iter()
                    .filter(|c| c.kind == ChatKind::Channel && !c.archived)
                    .filter(|c| query.is_empty() || c.title.to_lowercase().contains(&query))
                    // Identity clones like the portrait
                    // section: a full clone copies every
                    // channel's message history per frame.
                    .map(Chat::identity_clone)
                    .collect();
                if rows.is_empty() {
                    channels_panel_empty(ui, t, query.is_empty());
                }
                let mut clicked: Option<u64> = None;
                let mut row_pick: Option<(u64, ChannelPick)> = None;
                crate::widgets::show_scroll_area_at_panel_edge(
                    ui,
                    "channels_list",
                    egui::ScrollArea::vertical().auto_shrink([false, false]),
                    |ui| {
                        (clicked, row_pick) = self.channels_row_list(ui, &rows);
                    },
                );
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
    }

    /// The portrait Updates surface's Channels section: the
    /// section title, then the account's own channel rows
    /// rendered inline in the combined surface's scroll
    /// (see `draw_updates_portrait`), without the panel's
    /// own scaffolding or scroll area, and the create
    /// action under them. `query` is the surface's one
    /// search text: it filters the rows by title. No
    /// discovery block and no directory suggestions: the
    /// section lists only channels the account has.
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
            .map(Chat::identity_clone)
            .collect();
        let (clicked, row_pick) = self.channels_row_list(ui, &rows);
        self.apply_channel_row_pick(clicked, row_pick);
        if rows.is_empty() && !query.is_empty() {
            // The section search matched none of the
            // account's own channels: say so instead of
            // leaving a bare heading over nothing.
            crate::empty_states::inline(
                ui,
                t,
                crate::empty_states::Pictogram::Search,
                &crate::i18n::t("search.no_results"),
            );
        }
        if query.is_empty() {
            ui.add_space(SP_4);
            if Self::channel_outline_button(
                ui,
                t,
                crate::icons::Icon::Plus,
                &crate::i18n::t("channels.create_action"),
            ) {
                self.panels.channel_create_open = true;
            }
        }
    }

    /// The account's own channel rows: the shared chat row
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
            let photo = if live {
                self.channel_row_photo(ui.ctx(), chat.id)
            } else {
                crate::widgets::AvatarPhoto::Absent
            };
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

/// A followed channel row's context menu (Channel info,
/// and in live mode the mute toggle and unfollow; no
/// Open row, the row click itself opens the channel),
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
        // everyone else confirms first (section 24), and
        // the confirmation carries the danger treatment,
        // so this row stays a plain menu row.
        let role = meta.map(|m| m.role);
        if role != Some(backend::LiveChannelRole::Owner)
            && role.is_some()
            && crate::widgets::menu_item_icon(
                ui,
                t,
                Some(crate::icons::Icon::Delete),
                &crate::i18n::t("channels.unfollow"),
                None,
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

    /// A full-width outline button with an icon, the native
    /// portrait section's button construction: a hairline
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
                egui::CornerRadius::same(tokens::channels::OUTLINE_BUTTON_RADIUS),
                rgb(t.bg_panel_alt),
            );
        }
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(tokens::channels::OUTLINE_BUTTON_RADIUS),
            egui::Stroke::new(1.0, rgb(ring)),
            egui::StrokeKind::Inside,
        );
        let galley = ui.painter().layout_no_wrap(
            label.to_owned(),
            crate::theme::medium(tokens::channels::OUTLINE_BUTTON_LABEL_SIZE),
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
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.to_owned()));
        if resp.has_focus() {
            ui.painter().rect_stroke(
                rect.shrink(0.75),
                egui::CornerRadius::same(tokens::channels::OUTLINE_BUTTON_RADIUS),
                egui::Stroke::new(1.5, rgb(t.accent)),
                egui::StrokeKind::Inside,
            );
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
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
                        &crate::i18n::t("common.back"),
                        None,
                    )
                    .clicked()
                    {
                        back = true;
                    }
                    crate::widgets::panel_title(ui, t, &crate::i18n::t("channels.create"));
                });
                ui.add_space(SP_6);
                if self.channel_create_photo_disc(ui, t) {
                    pick_photo = true;
                }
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

    /// The create page's photo disc: the picked picture
    /// previewed, or the camera glyph with its plus badge.
    /// The whole disc is the picker; returns the click.
    fn channel_create_photo_disc(&self, ui: &mut egui::Ui, t: Tokens) -> bool {
        let mut pick = false;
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
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    true,
                    crate::i18n::t("channels.add_photo"),
                )
            });
            if resp.has_focus() {
                ui.painter().circle_stroke(
                    rect.center(),
                    d * 0.5 - 0.75,
                    egui::Stroke::new(1.5, rgb(t.accent)),
                );
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                pick = true;
            }
        });
        pick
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
            picked = channel_emoji_pick(t, &smile);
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
    /// with its label inside at the top left, over a
    /// borderless multiline editor. Only the name field
    /// carries the native emoji button; the description
    /// box carries none.
    fn draw_channel_create_desc_field(&mut self, ui: &mut egui::Ui, t: Tokens) {
        egui::Frame::new()
            .fill(crate::widgets::field_fill(t))
            .corner_radius(egui::CornerRadius::same(t.radius.small))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(crate::i18n::t("channels.desc_label"))
                        .size(tokens::TEXT_LABEL)
                        .color(rgb(t.text_secondary)),
                );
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
    }
}

/// Resolves the admin target field into the JID the
/// backend commands carry: a user address typed with its
/// domain (phone or LID) passes normalized, a bare phone
/// number (the form the group participant ops accept)
/// gains the WhatsApp user domain, and anything else is
/// not an admin address.
pub(crate) fn channel_admin_jid(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.contains('@') {
        // Only a user address can hold a channel role: a
        // channel, group or arbitrary domain typed here is
        // not an admin, and sending it would park a demote
        // or transfer confirmation on an address the
        // backend can only refuse. A device suffix names
        // one of the user's devices, not the user, so it
        // is stripped to the bare address.
        let (local, domain) = trimmed.split_once('@')?;
        let (user, device) = match local.split_once(':') {
            Some((user, device)) => (user, Some(device)),
            None => (local, None),
        };
        if device.is_some_and(|d| d.is_empty() || !d.bytes().all(|b| b.is_ascii_digit())) {
            return None;
        }
        let digits = (7..=15).contains(&user.len())
            && user.bytes().all(|b| b.is_ascii_digit());
        let lid = (7..=20).contains(&user.len()) && user.bytes().all(|b| b.is_ascii_digit());
        return match domain {
            "s.whatsapp.net" if digits => Some(format!("{user}@s.whatsapp.net")),
            "lid" if lid => Some(format!("{user}@lid")),
            _ => None,
        };
    }
    // A bare number may carry the usual phone punctuation,
    // but letters anywhere in it mean it is not a number:
    // harvesting the digits out of prose would invent an
    // address the user never typed.
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '(' | ')' | '.'))
    {
        return None;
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
    ) -> crate::widgets::AvatarPhoto {
        let Some(jid) = self.session.live.as_ref().and_then(|s| s.jids.get(&chat_id)).cloned()
        else {
            return crate::widgets::AvatarPhoto::Loading;
        };
        self.ensure_avatar(ctx, &jid);
        self.avatar_state(&jid)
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
}

/// A Channels row context-menu pick, applied after the
/// panel renders (the menu borrows the panel's state).
#[derive(Debug, Clone, Copy)]
enum ChannelPick {
    Info,
    Mute(bool),
    Unfollow,
}

#[cfg(test)]
mod tests {
    use super::{channel_admin_jid, channel_row_menu, guest_notice_stacks};

    #[test]
    fn admin_targets_resolve_from_numbers_and_addresses() {
        assert_eq!(
            channel_admin_jid("+1 (555) 123-4567").as_deref(),
            Some("15551234567@s.whatsapp.net")
        );
        assert_eq!(channel_admin_jid("15551234567@lid").as_deref(), Some("15551234567@lid"));
        assert_eq!(
            channel_admin_jid("15551234567:2@s.whatsapp.net").as_deref(),
            Some("15551234567@s.whatsapp.net"),
            "a device suffix resolves to the bare user"
        );
        assert_eq!(channel_admin_jid("not an address"), None);
        assert_eq!(channel_admin_jid("123"), None);
        assert_eq!(channel_admin_jid("@s.whatsapp.net"), None);
        assert_eq!(channel_admin_jid(""), None);
        // Only a user can hold a channel role: the channel
        // itself, a group and an arbitrary domain are not
        // admin targets, and neither is a name carrying
        // digits the field could harvest into a number.
        assert_eq!(channel_admin_jid("10000000008@newsletter"), None);
        assert_eq!(channel_admin_jid("120207000000000000@g.us"), None);
        assert_eq!(channel_admin_jid("15551234567@example.com"), None);
        assert_eq!(channel_admin_jid("admin15551234567"), None);
        assert_eq!(channel_admin_jid("15551234567@lid@lid"), None);
        assert_eq!(channel_admin_jid("15551234567:x@s.whatsapp.net"), None);
    }

    /// The row context menu carries no Open row (the row
    /// click itself opens the channel) and keeps Channel
    /// info, the mute toggle and Unfollow in live mode.
    #[test]
    fn row_menu_has_no_duplicate_open_row() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let app = crate::state::App::new(crate::state::Args::for_test(), &ctx);
        let meta = backend::LiveChannel {
            jid: "123456789@newsletter".to_owned(),
            name: "Weekend Builds".to_owned(),
            description: String::new(),
            followers: 0,
            verified: false,
            role: backend::LiveChannelRole::Follower,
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
                egui::Id::unique("channel_row_menu_test_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            let _ = channel_row_menu(&mut root, app.tokens(), true, Some(&meta));
        });
        out.textures_delta.clear();
        let painted = painted_texts(&out);
        assert!(painted.iter().all(|text| text != "Open"), "no duplicate Open row: {painted:?}");
        for row in ["Channel info", "Mute notifications", "Unfollow"] {
            assert!(
                painted.iter().any(|text| text.contains(row)),
                "the {row} row paints: {painted:?}"
            );
        }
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

    fn painted_texts(out: &egui::FullOutput) -> Vec<String> {
        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(shape) => Some(shape.galley.job.text.clone()),
                _ => None,
            })
            .collect()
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

    /// The desktop panel shows only the account's own
    /// channels: no discovery headline, no Explore more,
    /// no Find channels entry, and the search pill paints
    /// under the header instead.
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
            "Find channels",
        ] {
            assert!(
                painted.iter().all(|text| !text.contains(banned)),
                "no discovery surface paints in the panel: {painted:?}"
            );
        }
        assert!(
            painted.iter().any(|text| text.contains("Search")),
            "the search pill paints under the header: {painted:?}"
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

    /// The desktop panel search filters the account's own
    /// rows and nothing else: a query matching no row
    /// offers no directory, no invite lookup and no Find
    /// entry, only the empty result.
    #[test]
    fn panel_search_offers_no_directory() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = crate::state::App::new(crate::state::Args::for_test(), &ctx);
        assert!(app.session.live.is_none(), "the test constructor starts no live session");
        app.session.live = None;
        app.session.live_mode = false;
        seed_demo_chats(&mut app);
        app.panels.channel_panel_query = "invite-code-xyz".to_owned();
        let mut frame = 0;
        let out = run_channels_panel(&mut app, &ctx, &mut frame, Vec::new());
        let painted = painted_texts(&out);
        for banned in ["Find channel", "Find channels", "Explore more", "City News Daily"] {
            assert!(
                painted.iter().all(|text| !text.contains(banned)),
                "a no-match search offers no directory surface: {painted:?}"
            );
        }
        assert!(
            painted.iter().any(|text| text.contains("No results")),
            "a no-match search says so instead of leaving a blank panel: {painted:?}"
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

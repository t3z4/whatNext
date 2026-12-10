use crate::state::App;
use crate::theme::rgb;
use crate::tokens;
use crate::widgets::{stock_menu_popup, stock_menu_popup_forced, StockMenuFrame};
use core::filter::{filter_chats, ChatFilter};
use core::model::{Chat, ChatKind};
use core::theme::Tokens;
use eframe::egui;

/// The chat row's preview line: in a group the sender's name
/// prefixes the preview ("Sender: text"); everywhere else the
/// preview stands alone. Shared by the chat row and the
/// community home's other-group rows.
/// The filter chip's label key in the locale system. Chip
/// labels are interface vocabulary, so they live with the other
/// interface strings rather than in the data model. The
/// one-to-one filter's arm stays for exhaustiveness even
/// though its Personal chip is retired: the native chip row
/// carries no Personal chip.
pub(super) fn filter_label_key(f: ChatFilter) -> &'static str {
    match f {
        ChatFilter::All => "chats.filter_all",
        ChatFilter::Unread => "chats.filter_unread",
        ChatFilter::Private => "chats.filter_personal",
        ChatFilter::Favorites => "chats.filter_favorites",
        ChatFilter::Groups => "chats.filter_groups",
        ChatFilter::Channels => "chats.filter_channels",
        ChatFilter::Archived => "chats.filter_archived",
        ChatFilter::Locked => "nav.locked",
    }
}

/// The name a filter empty state prints in its sentence
/// ("No chats in {name}"): the active label's own name when a
/// label filter narrows the list, else the active chip or
/// destination filter's localized label. `None` when the list
/// carries no nameable filter (the plain All list): that state
/// keeps its legacy label, which names no filter.
pub(super) fn filter_empty_name(filter: ChatFilter, label_name: Option<&str>) -> Option<String> {
    if let Some(name) = label_name {
        return Some(name.to_owned());
    }
    match filter {
        ChatFilter::All => None,
        f => Some(crate::i18n::t(filter_label_key(f))),
    }
}

/// Every roster count the list header paints, from ONE pass
/// over the chats: the filter chips (unread, favorites,
/// groups), the archived entry row (archived), and the locked
/// folder's entry row (locked). These were five separate
/// full-roster passes per frame, each re-walking the roster
/// with its own filter closure. Each count is the size of
/// the list it labels, decided by that list's own filter:
/// a channel with unread posts or a favorite flag belongs
/// to the Channels list, so it never inflates the Unread or
/// Favourites chip, and a chat that is both archived and
/// locked belongs to the locked folder, so the Archived
/// entry row does not count it either.
#[derive(Clone, Copy, Default)]
pub(crate) struct RosterCounts {
    pub(super) unread: usize,
    pub(super) favorites: usize,
    pub(super) groups: usize,
    pub(super) archived: usize,
    pub(super) locked: usize,
}

/// The chat list's verified-badge memo: the DM
/// roster's JIDs and the set of chats already badged, built
/// under one key of the live session. The work it caches ran
/// on every frame before: a cloned JID list for every DM, a
/// rebuilt hash set, and a full roster scan, all producing the
/// same answer until the roster actually changes. The memo is
/// kept in egui's temp data behind an `Arc`, the way the
/// filter chip row keeps its drag state, and is rebuilt only
/// when its key moves: temp data clones what it hands out,
/// so a plain struct deep-cloned the whole JID list on every
/// frame the memo hit.
#[derive(Default)]
pub(super) struct VerifiedBadgeMemo {
    /// The session's roster generation, verified-name count,
    /// and asserted-tier fold when the memo was built. The
    /// name count rides along because a verified name can land
    /// for a roster that did not change, and its badge must
    /// not wait for the next roster change to appear. The
    /// tier fold rides along because an assertion can change
    /// for an identity the roster and the name book already
    /// hold, and a downgrade must retract its badge without
    /// waiting either. `None` while there is no
    /// live session.
    pub(super) key: Option<(u64, usize, u64)>,
    pub(super) dm_jids: Vec<String>,
    pub(super) applied: std::collections::HashSet<u64>,
}

#[cfg(test)]
pub(crate) fn roster_counts(chats: &[Chat]) -> RosterCounts {
    roster_counts_and_unread(chats).0
}

/// The roster counts and the badge unread total from one
/// pass: the rail, the bottom bar, the tray and the chat
/// list header each asked for one of the two every frame,
/// and each ask walked the whole roster.
fn roster_counts_and_unread(chats: &[Chat]) -> (RosterCounts, u32) {
    let mut counts = RosterCounts::default();
    let mut total_unread = 0u32;
    for c in chats {
        if ChatFilter::Archived.matches(c) {
            counts.archived += 1;
        }
        if ChatFilter::Locked.matches(c) {
            counts.locked += 1;
        }
        if !c.locked && c.kind != ChatKind::Channel {
            total_unread = total_unread.saturating_add(c.unread);
        }
        if ChatFilter::Unread.matches(c) {
            counts.unread += 1;
        }
        if ChatFilter::Favorites.matches(c) {
            counts.favorites += 1;
        }
        if ChatFilter::Groups.matches(c) {
            counts.groups += 1;
        }
    }
    (counts, total_unread)
}

/// The memoized roster counts and unread total, keyed on
/// the live session's roster generation and the roster
/// length. Every field either answer reads (unread,
/// archived, locked, favorite, kind) is a filter input, so
/// a standing generation proves both answers still stand,
/// the same witness the filter memo keys on. Demo mode has
/// no generation and its rosters are small: it computes
/// directly and stores nothing.
#[derive(Clone, Copy)]
pub(crate) struct CountsMemo {
    key: (u64, usize),
    counts: RosterCounts,
    total_unread: u32,
}

impl App {
    fn counts_memo(&self) -> (RosterCounts, u32) {
        let Some(session) = &self.session.live else {
            return roster_counts_and_unread(&self.chatlist.chats);
        };
        let key = (session.roster_generation, self.chatlist.chats.len());
        if let Some(memo) = self.chatlist.filter_memo.borrow().counts {
            if memo.key == key {
                return (memo.counts, memo.total_unread);
            }
        }
        let (counts, total_unread) = roster_counts_and_unread(&self.chatlist.chats);
        self.chatlist.filter_memo.borrow_mut().counts =
            Some(CountsMemo { key, counts, total_unread });
        (counts, total_unread)
    }

    /// The header and chip counts, memoized (see
    /// [`CountsMemo`]).
    pub(crate) fn roster_counts_cached(&self) -> RosterCounts {
        self.counts_memo().0
    }

    /// The badge unread total, memoized (see
    /// [`CountsMemo`]).
    pub(crate) fn total_unread_cached(&self) -> u32 {
        self.counts_memo().1
    }
}

/// What the filter row's labels button produced this
/// frame: nothing, a label to filter the list by, or the
/// door into the label editor to create a new one. The
/// pick is returned, not applied, so the caller owns the
/// state writes (the chat list's draw, like the Labels
/// panel's row clicks below its own draw).
pub(super) enum FilterLabelPick {
    None,
    Filter(String),
    Create,
}

/// The per-label tagged-chat counts the labels dropdown
/// paints beside each name: one pass over the
/// chat-to-label map, the same source the Labels panel
/// counts from, so the two surfaces can never disagree.
fn label_chat_counts(
    chat_labels: &std::collections::HashMap<String, std::collections::HashSet<String>>,
) -> std::collections::HashMap<String, usize> {
    let mut map: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for set in chat_labels.values() {
        for id in set {
            *map.entry(id.clone()).or_default() += 1;
        }
    }
    map
}

/// The popup menu hairline: a painted 1 px line inset to
/// the panel inset at soft alpha, the members panel's
/// split form (design standard, hairline discipline).
fn menu_hairline(ui: &mut egui::Ui, t: Tokens) {
    crate::widgets::menu_separator(ui, t);
}

/// The dropdown row's icon for one label, chosen by the
/// list kind the sync carried (the protocol's ListType
/// wire values, see `backend::LiveLabel::list_type`): the
/// built-in lists get their own glyphs (unread the mail,
/// groups the people, favorites the star, community the
/// communities glyph, channels the channel glyph, archived
/// the box, locked the lock), and everything else (custom
/// lists, predefined business labels, labels whose kind
/// never arrived) gets the tag, the glyph the Lists
/// surfaces already draw for a list. The label model
/// carries no per-list icon or emoji of its own, so the
/// kind is the only honest signal to choose by; the name
/// is never matched (built-in lists can be renamed, and
/// names arrive in the account's locale).
fn label_icon(label: &backend::LiveLabel) -> crate::icons::Icon {
    match label.list_type {
        Some(1) => crate::icons::Icon::Mail,
        Some(2) => crate::icons::Icon::Group,
        Some(3) => crate::icons::Icon::Star,
        Some(6) => crate::icons::Icon::Communities,
        Some(10) => crate::icons::Icon::Channel,
        Some(12) => crate::icons::Icon::Archive,
        Some(13) => crate::icons::Icon::Lock,
        _ => crate::icons::Icon::Label,
    }
}

/// Whether one synced label is a custom list: the
/// protocol's own classification (whatsapp-rust
/// `ChatLabel::is_custom`): a modern custom list carries
/// `ListType` 5, a legacy one omits the kind and has no
/// predefined id, and every other kind is a built-in or
/// predefined business label, never a list the user made.
pub(super) fn is_custom_list(label: &backend::LiveLabel) -> bool {
    match label.list_type {
        Some(5) => true,
        None | Some(0) => label.predefined_id.is_none(),
        Some(_) => false,
    }
}

/// The filter row's chevron button and the labels
/// dropdown it opens: one row per label (its list-kind
/// icon, the name, its tagged-chat count in the hint
/// slot), a hairline, and the new-label door wired to the
/// real editor. The
/// button is the row's fixed right end, outside the chip
/// strip, so it is always on screen and pressable. The
/// construction it replaces kept the button inside the
/// scrolling strip, where it scrolled away with the
/// chips, and its click only stepped the strip sideways:
/// invisible whenever the chips already fit, which read
/// as a dead button (the owner's report). The native
/// button opens this dropdown instead. `force_open` is
/// the screenshot rig's hook (--labels-menu): the popup
/// is held open so a capture can record it.
pub(super) fn filter_labels_button(
    ui: &mut egui::Ui,
    t: Tokens,
    business: &crate::state::BusinessState,
    force_open: bool,
) -> FilterLabelPick {
    let (rect, resp) = ui.allocate_exact_size(egui::Vec2::splat(28.0), egui::Sense::click());
    let hov = crate::anim::hover_factor(ui, "filter_labels_button", resp.hovered());
    let press =
        crate::anim::press_factor(ui, "filter_labels_button", resp.is_pointer_button_down_on());
    let disc = if press > 0.001 {
        core::theme::mix(t.bg_panel_alt, core::theme::pressed_step(t.bg_panel_alt), press)
    } else {
        core::theme::mix(t.bg_panel_alt, core::theme::hover_step(t.bg_panel_alt), hov)
    };
    ui.painter().circle_filled(rect.center(), 14.0, rgb(disc));
    if resp.has_focus() {
        ui.painter().circle_stroke(rect.center(), 13.25, egui::Stroke::new(1.5_f32, rgb(t.accent)));
    }
    crate::icons::draw(
        ui.painter(),
        crate::icons::Icon::ChevronDown,
        rect.center(),
        crate::icons::SIZE_ROW,
        rgb(t.text_secondary),
        rgb(disc),
    );
    let label = crate::i18n::t("lists.filter_by_list");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
    if resp.has_focus() {
        ui.painter().circle_stroke(rect.center(), 13.25, egui::Stroke::new(1.5_f32, rgb(t.accent)));
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label);
    // The dropdown is the Lists door: custom lists only.
    // Built-in kinds already have their chips in the row,
    // and predefined business labels belong to the Labels
    // panel, not mixed into this menu.
    let mut labels: Vec<&backend::LiveLabel> =
        business.labels.iter().filter(|label| is_custom_list(label)).collect();
    labels.sort_by(|a, b| {
        a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.name.cmp(&b.name))
    });
    let counts = label_chat_counts(&business.chat_labels);
    let mut pick = FilterLabelPick::None;
    stock_menu_popup_forced(&resp, t, Some(220.0), StockMenuFrame::Menu, force_open, |ui| {
        for label in &labels {
            let count = counts.get(&label.id).copied().unwrap_or(0);
            let hint = core::filter::format_count(count as u64);
            if crate::widgets::menu_item_icon(
                ui,
                t,
                Some(label_icon(label)),
                &label.name,
                Some(&hint),
            )
            .clicked()
            {
                pick = FilterLabelPick::Filter(label.id.clone());
                ui.close();
            }
        }
        if !labels.is_empty() {
            menu_hairline(ui, t);
        }
        if crate::widgets::menu_item_icon(
            ui,
            t,
            Some(crate::icons::Icon::Plus),
            &crate::i18n::t("lists.new_entry"),
            None,
        )
        .clicked()
        {
            pick = FilterLabelPick::Create;
            ui.close();
        }
    });
    pick
}

/// The emoji popup behind the list name field's emoji
/// button: the channel create field's construction (the
/// picker's own emoji table in a scrollable grid). Returns
/// the picked emoji; the popup closes on the pick.
fn lists_emoji_pick(t: Tokens, anchor: &egui::Response) -> Option<String> {
    let mut picked: Option<String> = None;
    stock_menu_popup(anchor, t, Some(272.0), StockMenuFrame::Padded, |ui| {
        egui::ScrollArea::vertical().max_height(264.0).auto_shrink([false, false]).show(ui, |ui| {
            for group in crate::rich_ui::emoji::GROUPS {
                ui.label(
                    egui::RichText::new(crate::i18n::t(group.label_key))
                        .size(tokens::TEXT_MICRO)
                        .strong()
                        .color(rgb(t.text_secondary)),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::splat(2.0);
                    for (emoji, _) in group.emoji {
                        let cell = crate::widgets::emoji_cell(
                            ui,
                            t,
                            emoji,
                            tokens::chatlist::EMOJI_SIZE,
                            33.0,
                            ("list_emoji", group.label_key, *emoji),
                        );
                        if cell.clicked() {
                            picked = Some((*emoji).to_owned());
                        }
                    }
                });
                ui.add_space(crate::theme::SP_2);
            }
        });
        if picked.is_some() {
            ui.close();
        }
    });
    picked
}

impl App {
    /// The filter dropdown's new-list door (native WA
    /// Lists): while no lists exist yet, the intro dialog
    /// opens first; with lists already present, the door
    /// goes straight to the create page.
    pub(crate) fn open_lists_create(&mut self) {
        if !self.panels.business.labels.iter().any(is_custom_list) {
            self.panels.business.lists_intro_open = true;
        } else {
            self.panels.business.lists_create = Some(crate::state::ListsCreateDraft {
                name: String::new(),
                picked: Vec::new(),
                picker_open: false,
                picker_search: String::new(),
            });
        }
    }

    /// The intro dialog's Continue: the dialog closes and
    /// the create page opens.
    fn lists_intro_continue(&mut self) {
        self.panels.business.lists_intro_open = false;
        self.panels.business.lists_create = Some(crate::state::ListsCreateDraft {
            name: String::new(),
            picked: Vec::new(),
            picker_open: false,
            picker_search: String::new(),
        });
    }

    /// Creates the list from the draft through the label
    /// store's own save path (the label editor's submit,
    /// driven headlessly): the label lands in the store at
    /// once (and so in the filter dropdown), the picked
    /// chats are tagged through the same toggle the label
    /// picker uses, and the flow closes. A refused dispatch
    /// keeps the page open; the dispatch notice says why.
    fn submit_lists_create(&mut self) {
        let Some(draft) = self.panels.business.lists_create.take() else { return };
        let name = draft.name.trim().to_owned();
        if name.is_empty() {
            self.panels.business.lists_create = Some(draft);
            return;
        }
        self.panels.business.label_editor =
            Some(crate::state::LabelForm { id: None, name, color: 5 });
        self.panels.business.label_editor_error = None;
        self.submit_label_editor();
        let created = self.panels.business.label_editor.as_ref().and_then(|form| form.id.clone());
        self.panels.business.label_editor = None;
        // The created entry is a custom list, and says so
        // locally at once: the wire save carries no kind
        // (the library's label upsert omits it, the legacy
        // shape other clients read as custom), so without
        // the stamp the new list would sit in the store
        // kindless until a sync echo classified it.
        if let Some(id) = &created {
            if let Some(slot) = self.panels.business.labels.iter_mut().find(|l| &l.id == id) {
                slot.list_type = Some(5);
            }
        }
        let Some(id) = created else {
            self.panels.business.lists_create = Some(draft);
            return;
        };
        for chat_id in &draft.picked {
            self.set_chat_label(&id, *chat_id, true);
        }
    }
}

/// The lists-create roster: the people and groups the
/// create page and its member picker offer, in roster
/// order. Locked chats are excluded like archived ones:
/// the picker paints titles (and avatars) with no
/// folder-code check, so a locked chat must never reach
/// it. Channels are not list members either.
pub(crate) fn lists_create_roster(chats: &[Chat]) -> Vec<(u64, String, bool)> {
    chats
        .iter()
        .filter(|c| !c.archived && !c.locked && matches!(c.kind, ChatKind::Dm | ChatKind::Group))
        .map(|c| (c.id, c.title.clone(), c.kind == ChatKind::Group))
        .collect()
}

/// The member picker's rows: avatar, ellipsized name and the
/// check disc, on the shared list-row wash. Returns the chat
/// a click toggled.
fn draw_lists_picker_rows(
    ui: &mut egui::Ui,
    t: Tokens,
    roster: &[(u64, String, bool)],
    roster_photos: &std::collections::HashMap<u64, crate::widgets::AvatarPhoto>,
    needle: &str,
    picked: &[u64],
) -> Option<u64> {
    let mut toggle = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for (id, title, group) in roster {
            if !needle.is_empty() && !title.to_lowercase().contains(needle) {
                continue;
            }
            let is_in = picked.contains(id);
            let (rect, resp) = ui
                .allocate_exact_size(egui::vec2(ui.available_width(), 56.0), egui::Sense::click());
            crate::widgets::paint_list_row_wash(
                ui,
                t,
                rect,
                &resp,
                ("lists_picker_row", *id),
                false,
            );
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::CheckBox, true, is_in, title.clone())
            });
            if resp.has_focus() {
                crate::widgets::paint_row_focus_ring(ui, t, rect);
            }
            let center = egui::Pos2::new(rect.left() + 24.0, rect.center().y);
            crate::widgets::paint_avatar_state(
                ui.painter(),
                center,
                20.0,
                title,
                *group,
                (*id % 251) as u8,
                roster_photos.get(id).copied().unwrap_or_default(),
            );
            let title_text = core::bidi::display(&crate::widgets::ellipsize(
                ui,
                title,
                egui::FontId::proportional(tokens::chatlist::ROW_SIZE),
                (rect.width() - 56.0 - 40.0).max(0.0),
            ));
            ui.painter().text(
                egui::Pos2::new(rect.left() + 56.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                title_text,
                egui::FontId::proportional(tokens::chatlist::ROW_SIZE),
                rgb(t.text_primary),
            );
            let c = egui::Pos2::new(rect.right() - 16.0, rect.center().y);
            if is_in {
                ui.painter().circle_filled(c, 11.0, rgb(t.accent));
                crate::icons::draw(
                    ui.painter(),
                    crate::icons::Icon::Check,
                    c,
                    14.0,
                    egui::Color32::WHITE,
                    rgb(t.accent),
                );
            } else {
                ui.painter().circle_stroke(c, 11.0, egui::Stroke::new(1.5, rgb(t.text_secondary)));
            }
            if resp.clicked() {
                toggle = Some(*id);
            }
        }
    });
    toggle
}

/// The create page's picked-member rows: avatar, ellipsized
/// name and the remove button. Returns the chat a remove
/// click named.
fn draw_lists_picked_rows(
    ui: &mut egui::Ui,
    t: Tokens,
    roster: &[(u64, String, bool)],
    roster_photos: &std::collections::HashMap<u64, crate::widgets::AvatarPhoto>,
    picked: &[u64],
) -> Option<u64> {
    let mut remove = None;
    for id in picked {
        let Some((_, title, group)) = roster.iter().find(|(rid, _, _)| rid == id) else {
            continue;
        };
        ui.horizontal(|ui| {
            let (arect, _) = ui.allocate_exact_size(egui::Vec2::splat(40.0), egui::Sense::hover());
            crate::widgets::paint_avatar_state(
                ui.painter(),
                arect.center(),
                20.0,
                title,
                *group,
                (*id % 251) as u8,
                roster_photos.get(id).copied().unwrap_or_default(),
            );
            // The picked name ellipsizes before
            // the remove seat instead of pushing
            // it off the panel edge.
            let title_w = (ui.available_width() - 36.0).max(0.0);
            let (trect, _) =
                ui.allocate_exact_size(egui::Vec2::new(title_w, 40.0), egui::Sense::hover());
            let title_text = core::bidi::display(&crate::widgets::ellipsize(
                ui,
                title,
                egui::FontId::proportional(tokens::chatlist::ROW_SIZE),
                title_w,
            ));
            ui.painter().text(
                egui::Pos2::new(trect.left(), trect.center().y),
                egui::Align2::LEFT_CENTER,
                title_text,
                egui::FontId::proportional(tokens::chatlist::ROW_SIZE),
                rgb(t.text_primary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (xrect, xresp) =
                    ui.allocate_exact_size(egui::Vec2::splat(28.0), egui::Sense::click());
                let x_hov =
                    crate::anim::hover_factor(ui, ("lists_picked_remove", *id), xresp.hovered());
                if x_hov > 0.001 {
                    ui.painter().circle_filled(
                        xrect.center(),
                        14.0,
                        rgb(core::theme::mix(t.bg_panel, t.bg_panel_alt, x_hov)),
                    );
                }
                if xresp.has_focus() {
                    ui.painter().circle_stroke(
                        xrect.center(),
                        13.25,
                        egui::Stroke::new(1.5_f32, rgb(t.accent)),
                    );
                }
                crate::icons::draw(
                    ui.painter(),
                    crate::icons::Icon::X,
                    xrect.center(),
                    crate::icons::SIZE_ROW,
                    rgb(t.text_secondary),
                    rgb(t.bg_panel),
                );
                let remove_label = format!("{}, {}", crate::i18n::t("common.remove"), title);
                xresp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, remove_label.clone())
                });
                if xresp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(crate::i18n::t("common.remove"))
                    .clicked()
                {
                    remove = Some(*id);
                }
            });
        });
    }
    remove
}

impl App {
    /// The lists create page (and the member picker over
    /// it): replaces the chat list while the draft is open,
    /// the channel create page's construction (own panel
    /// frame, back header, foot-pinned action). State
    /// writes are deferred past the panel closure.
    fn lists_roster_photos(
        &mut self,
        ctx: &egui::Context,
        roster: &[(u64, String, bool)],
    ) -> std::collections::HashMap<u64, crate::widgets::AvatarPhoto> {
        roster
            .iter()
            .map(|(id, title, group)| {
                let kind =
                    if *group { core::model::ChatKind::Group } else { core::model::ChatKind::Dm };
                (*id, self.chat_avatar_state_for(ctx, *id, kind, title))
            })
            .collect()
    }

    pub(super) fn draw_lists_create_page(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        let nav_inset = self.nav_scroll_inset();
        let (mut back, mut create, mut open_picker) = (false, false, false);
        let mut toggle: Option<u64> = None;
        let mut remove: Option<u64> = None;
        let roster = lists_create_roster(&self.chatlist.chats);
        let roster_photos = self.lists_roster_photos(root.ctx(), &roster);
        let panel = self
            .list_panel(root)
            .frame(
                egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(egui::Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 8)),
            )
            .show(root, |ui| {
                let avail = ui.available_rect_before_wrap();
                let picker_open =
                    self.panels.business.lists_create.as_ref().is_some_and(|d| d.picker_open);
                let title_key = if picker_open { "lists.add_people" } else { "lists.create_title" };
                ui.horizontal(|ui| {
                    if crate::widgets::icon_button(
                        ui,
                        t,
                        crate::icons::Icon::ArrowBack,
                        32.0,
                        &crate::i18n::t(title_key),
                        None,
                    )
                    .clicked()
                    {
                        back = true;
                    }
                    crate::widgets::panel_title(ui, t, &crate::i18n::t(title_key));
                });
                if picker_open {
                    ui.add_space(crate::theme::SP_3);
                    if let Some(draft) = &mut self.panels.business.lists_create {
                        let resp = crate::widgets::search_pill(
                            ui,
                            t,
                            egui::Id::unique("lists_picker_search"),
                            &crate::i18n::t("chats.search_hint"),
                            &crate::i18n::t("search.clear"),
                            &mut draft.picker_search,
                        );
                        // Escape clears the picker query first,
                        // then steps back to the create page.
                        if resp.has_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Escape))
                        {
                            if draft.picker_search.is_empty() {
                                back = true;
                            } else {
                                draft.picker_search.clear();
                            }
                        }
                    }
                    ui.add_space(crate::theme::SP_2);
                    let needle = self
                        .panels
                        .business
                        .lists_create
                        .as_ref()
                        .map_or_else(String::new, |d| d.picker_search.trim().to_lowercase());
                    let picked: Vec<u64> = self
                        .panels
                        .business
                        .lists_create
                        .as_ref()
                        .map_or_else(Vec::new, |d| d.picked.clone());
                    let any_visible = roster.iter().any(|(_, title, _)| {
                        needle.is_empty() || title.to_lowercase().contains(&needle)
                    });
                    if !any_visible {
                        crate::empty_states::composed_icon(
                            ui,
                            t,
                            crate::icons::Icon::Search,
                            &crate::i18n::t("chats.no_match"),
                            &crate::i18n::t("chats.no_match_caption"),
                        );
                    }
                    toggle =
                        draw_lists_picker_rows(ui, t, &roster, &roster_photos, &needle, &picked);
                } else {
                    ui.add_space(crate::theme::SP_4);
                    ui.label(
                        egui::RichText::new(crate::i18n::t("lists.name_label"))
                            .size(tokens::TEXT_LABEL)
                            .color(rgb(t.text_secondary)),
                    );
                    self.draw_lists_name_field(ui, t);
                    ui.add_space(crate::theme::SP_6);
                    ui.label(
                        egui::RichText::new(crate::i18n::t("lists.includes"))
                            .size(tokens::chatlist::META_SIZE)
                            .strong()
                            .color(rgb(t.text_secondary)),
                    );
                    ui.add_space(crate::theme::SP_2);
                    let (rect, resp) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 48.0),
                        egui::Sense::click(),
                    );
                    crate::widgets::paint_list_row_wash(
                        ui,
                        t,
                        rect,
                        &resp,
                        "lists_add_people_row",
                        false,
                    );
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::Button,
                            true,
                            crate::i18n::t("lists.add_people"),
                        )
                    });
                    let c = egui::Pos2::new(rect.left() + 20.0, rect.center().y);
                    ui.painter().circle_filled(c, 20.0, rgb(t.accent));
                    crate::icons::draw(
                        ui.painter(),
                        crate::icons::Icon::Plus,
                        c,
                        20.0,
                        egui::Color32::WHITE,
                        rgb(t.accent),
                    );
                    ui.painter().text(
                        egui::Pos2::new(rect.left() + 52.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        crate::i18n::t("lists.add_people"),
                        egui::FontId::proportional(tokens::chatlist::ROW_SIZE),
                        rgb(t.text_primary),
                    );
                    if resp.has_focus() {
                        crate::widgets::paint_row_focus_ring(ui, t, rect);
                    }
                    if resp.clicked() {
                        open_picker = true;
                    }
                    let picked: Vec<u64> = self
                        .panels
                        .business
                        .lists_create
                        .as_ref()
                        .map_or_else(Vec::new, |d| d.picked.clone());
                    remove = draw_lists_picked_rows(ui, t, &roster, &roster_photos, &picked);
                    // The create action is pinned to the
                    // panel's foot, the channel create
                    // page's construction.
                    let bottom_pad = 12.0 + nav_inset;
                    let gap = (avail.bottom() - bottom_pad - 40.0 - ui.cursor().top()).max(0.0);
                    ui.add_space(gap);
                    ui.vertical_centered(|ui| {
                        let ready = self
                            .panels
                            .business
                            .lists_create
                            .as_ref()
                            .is_some_and(|d| !d.name.trim().is_empty());
                        if crate::widgets::button_enabled(
                            ui,
                            t,
                            &crate::i18n::t("lists.create_action"),
                            crate::widgets::Btn::Primary,
                            ready,
                        )
                        .clicked()
                        {
                            create = true;
                        }
                    });
                }
            });
        crate::widgets::soft_right_edge(root, panel.response.rect, t);
        if back {
            let picker_open =
                self.panels.business.lists_create.as_ref().is_some_and(|d| d.picker_open);
            if picker_open {
                if let Some(draft) = &mut self.panels.business.lists_create {
                    draft.picker_open = false;
                }
            } else {
                self.panels.business.lists_create = None;
            }
        }
        if open_picker {
            if let Some(draft) = &mut self.panels.business.lists_create {
                draft.picker_open = true;
            }
        }
        if let Some(id) = toggle {
            if let Some(draft) = &mut self.panels.business.lists_create {
                if draft.picked.contains(&id) {
                    draft.picked.retain(|p| *p != id);
                } else {
                    draft.picked.push(id);
                }
            }
        }
        if let Some(id) = remove {
            if let Some(draft) = &mut self.panels.business.lists_create {
                draft.picked.retain(|p| *p != id);
            }
        }
        if create {
            self.submit_lists_create();
        }
    }

    /// The create page's name field: a borderless editor
    /// over a full-width underline (the border tone at rest,
    /// the accent while focused) with the emoji button at
    /// its right end, the channel create field's
    /// construction. A pick from the emoji popup appends to
    /// the name.
    fn draw_lists_name_field(&mut self, ui: &mut egui::Ui, t: Tokens) {
        let mut picked: Option<String> = None;
        let row = ui.horizontal(|ui| {
            let field_w = (ui.available_width() - 40.0).max(80.0);
            let Some(draft) = &mut self.panels.business.lists_create else {
                return false;
            };
            let resp = ui.add(
                egui::TextEdit::singleline(&mut draft.name)
                    .frame(egui::Frame::NONE)
                    .hint_text(crate::i18n::t("lists.name_label"))
                    .desired_width(field_w)
                    .font(egui::FontId::proportional(tokens::TEXT_BODY))
                    .margin(egui::Margin::symmetric(0, 6)),
            );
            let smile = crate::widgets::icon_button(
                ui,
                t,
                crate::icons::Icon::Smile,
                28.0,
                &crate::i18n::t("emoji.tab"),
                None,
            );
            picked = lists_emoji_pick(t, &smile);
            resp.has_focus()
        });
        let rect = row.response.rect;
        let color = if row.inner { rgb(t.accent) } else { rgb(t.border) };
        ui.painter().line_segment(
            [
                egui::Pos2::new(rect.left(), rect.bottom() - 1.0),
                egui::Pos2::new(rect.right(), rect.bottom() - 1.0),
            ],
            egui::Stroke::new(1.5, color),
        );
        if let Some(emoji) = picked {
            if let Some(draft) = &mut self.panels.business.lists_create {
                draft.name.push_str(&emoji);
            }
        }
    }

    /// The Lists intro header: the contact-filters
    /// illustration centred over the centred title
    /// (WAWebListsIntroPopup).
    fn draw_lists_intro_header(ui: &mut egui::Ui, t: Tokens) {
        // WAWebListsIntroPopup: the contact-filters
        // illustration centred over a centred title,
        // then the three icon rows and Continue.
        let ill = crate::empty_states::Pictogram::ListsIntro.display_size();
        ui.horizontal(|ui| {
            let pad = ((ui.available_width() - ill.x) / 2.0).max(0.0);
            ui.add_space(pad);
            let (irect, _) = ui.allocate_exact_size(ill, egui::Sense::hover());
            crate::empty_states::paint_pictogram(
                ui,
                crate::empty_states::Pictogram::ListsIntro,
                irect,
            );
        });
        ui.add_space(crate::theme::SP_4);
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new(crate::i18n::t("lists.intro_title"))
                    .size(tokens::chatlist::INTRO_TITLE_SIZE)
                    .strong()
                    .color(rgb(t.text_primary)),
            );
        });
    }

    /// The lists intro dialog (WAWebListsIntroPopup): the
    /// contact-filters illustration centred over the title,
    /// the three icon rows (switch-account, lock-person,
    /// settings), and the Continue pill at the bottom right,
    /// centred over a dim. A backdrop click or Escape
    /// dismisses without opening the create page.
    pub(crate) fn draw_lists_intro(&mut self, ctx: &egui::Context) {
        if !self.panels.business.lists_intro_open {
            return;
        }
        let t = self.tokens();
        let mut close = false;
        let mut proceed = false;
        if crate::widgets::dialog_backdrop_below_phase(ctx, "lists_intro", t, 1.0) {
            close = true;
        }
        egui::Area::new(egui::Id::unique("lists_intro"))
            .pivot(egui::Align2::CENTER_CENTER)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                crate::theme::popup_frame(t).show(ui, |ui| {
                    ui.set_width(crate::widgets::dialog_content_width_for(
                        ui.ctx().content_rect().width(),
                        400.0,
                    ));
                    ui.add_space(crate::theme::SP_4);
                    Self::draw_lists_intro_header(ui, t);
                    ui.add_space(crate::theme::SP_6);
                    for (icon, key) in [
                        (crate::icons::Icon::SwitchAccount, "lists.intro_filters"),
                        (crate::icons::Icon::LockPerson, "lists.intro_private"),
                        (crate::icons::Icon::Settings, "lists.intro_edit"),
                    ] {
                        ui.horizontal(|ui| {
                            let (irect, _) = ui
                                .allocate_exact_size(egui::Vec2::splat(28.0), egui::Sense::hover());
                            // The native row icon width is 24
                            // (WAWebListsIntroPopup).
                            crate::icons::draw(
                                ui.painter(),
                                icon,
                                irect.center(),
                                24.0,
                                rgb(t.text_secondary),
                                rgb(t.bg_panel),
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(crate::i18n::t(key))
                                        .size(tokens::TEXT_BODY2)
                                        .color(rgb(t.text_primary)),
                                )
                                .wrap(),
                            );
                        });
                        ui.add_space(crate::theme::SP_3);
                    }
                    ui.add_space(crate::theme::SP_4);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::widgets::button(
                            ui,
                            t,
                            &crate::i18n::t("lists.continue"),
                            crate::widgets::Btn::Primary,
                        )
                        .clicked()
                        {
                            proceed = true;
                        }
                    });
                });
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if proceed {
            self.lists_intro_continue();
        } else if close {
            self.panels.business.lists_intro_open = false;
        }
    }
}

/// The FNV-1a fold of the set of chat JIDs carrying
/// `label_id`: the member JIDs sorted, their bytes folded
/// with a 0xff separator byte between JIDs so a different
/// split of the same concatenated bytes cannot alias to
/// the same set. A membership fold, not a count, because a
/// tag/untag swap preserves the count while changing which
/// chats the label filter must show.
fn label_members_fold(
    chat_labels: &std::collections::HashMap<String, std::collections::HashSet<String>>,
    label_id: &str,
) -> u64 {
    let mut members: Vec<&str> = chat_labels
        .iter()
        .filter(|(_, set)| set.contains(label_id))
        .map(|(jid, _)| jid.as_str())
        .collect();
    members.sort_unstable();
    let mut fp: u64 = 0xcbf2_9ce4_8422_2325;
    for (index, jid) in members.iter().enumerate() {
        if index > 0 {
            fp ^= u64::from(0xff_u8);
            fp = fp.wrapping_mul(0x0100_0000_01b3);
        }
        for b in jid.as_bytes() {
            fp ^= u64::from(*b);
            fp = fp.wrapping_mul(0x0100_0000_01b3);
        }
    }
    fp
}

/// The memo key of [`App::visible_chats`]: the
/// live session's roster generation, the active filter, the
/// search query and the label selection. While a live
/// session stands, its roster generation is the roster's
/// version: every mutation path bumps it when a field
/// `filter_chats` reads changes on any row (title, preview,
/// preview sender, unread, archived, locked, pinned,
/// favorite, kind) or when a chat's activity timestamp
/// moves the list order, so a matching key proves the
/// filtered ordering is still the answer and neither the
/// text fold the old memo keyed on nor the filter itself
/// runs again. The label selection rides in the key as the
/// label ID plus a fold of its member set, so any
/// membership change re-runs the filter even when no
/// roster generation bump accompanies it. In demo mode
/// there is no session and no generation, so the key falls
/// back to the roster fingerprint fold (`demo_fingerprint`),
/// which is sound there because demo rosters are small and
/// mutate outside any session bookkeeping.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct VisibleChatsKey {
    roster_generation: Option<u64>,
    demo_fingerprint: u64,
    filter: u8,
    search: String,
    label: Option<String>,
    label_members: u64,
    chats_len: usize,
}

/// The chat list's filter memo: the key the visible ordering
/// was computed under, and the ordering itself as indices
/// into `App::chats`, with the per-row heights beside it.
/// Indices, not references, so the memo can live inside the
/// app it indexes; both vectors ride in `Arc`s so the row
/// strip can hold them across its mutable borrow of the app
/// without cloning two roster-sized vectors every frame.
/// `parent_fold` is the fold of the visible rows'
/// parent-line flags the heights were built from: the
/// community tag behind that flag is not a filter input, so
/// it can move without the key moving, and the fold is what
/// catches it.
/// The chat list's memo cell: the filter ordering memo and
/// the roster counts memo share the one state field, each
/// keyed on the roster generation it answers for.
#[derive(Default)]
pub(crate) struct ChatListMemos {
    pub(crate) filter: Option<FilterMemo>,
    pub(crate) counts: Option<CountsMemo>,
}

#[derive(Clone)]
pub(crate) struct FilterMemo {
    key: VisibleChatsKey,
    pub(crate) indices: std::sync::Arc<Vec<usize>>,
    heights: std::sync::Arc<Vec<f32>>,
    parent_fold: u64,
}

impl App {
    /// The visible chats for the current filter and query, as
    /// indices into `chats`, memoized on [`VisibleChatsKey`]:
    /// on a
    /// key hit the cached ordering is returned shared, with
    /// no fold over the roster's text and no fresh Vec;
    /// the full filter (with its per-chat lowercase
    /// allocations) runs only when the key moves. The label
    /// selection rides in the key as the filtered label's ID
    /// plus a fold of its member set: any membership change
    /// re-runs the filter, definition-only changes do not need
    /// to.
    pub(crate) fn visible_chats(&self) -> std::sync::Arc<Vec<usize>> {
        self.visible_memo().0
    }

    /// The visible ordering with its per-row heights, for
    /// the row strip: both shared from the memo, so a frame
    /// whose key and parent-line fold stand allocates
    /// neither vector.
    pub(crate) fn visible_rows(&self) -> (std::sync::Arc<Vec<usize>>, std::sync::Arc<Vec<f32>>) {
        let (indices, heights) = self.visible_memo();
        let fold = self.parent_line_fold(&indices);
        let memo = self.chatlist.filter_memo.borrow();
        if memo
            .filter
            .as_ref()
            .is_some_and(|memo| memo.parent_fold == fold && memo.heights.len() == indices.len())
        {
            return (indices, heights);
        }
        drop(memo);
        let heights: Vec<f32> = indices
            .iter()
            .map(|&i| {
                if self.chatlist.chats.get(i).is_some_and(super::rows::chat_has_parent_line) {
                    super::PARENT_ROW_H
                } else {
                    super::ROW_H
                }
            })
            .collect();
        let heights = std::sync::Arc::new(heights);
        if let Some(memo) = self.chatlist.filter_memo.borrow_mut().filter.as_mut() {
            memo.heights = heights.clone();
            memo.parent_fold = fold;
        }
        (indices, heights)
    }

    /// The fold of the visible rows' parent-line flags, in
    /// row order. Allocation-free; the community tag trim
    /// inside `chat_has_parent_line` is the same check the
    /// height table itself makes.
    fn parent_line_fold(&self, indices: &[usize]) -> u64 {
        let mut fp: u64 = 0xcbf2_9ce4_8422_2325;
        for &i in indices {
            let parent = self.chatlist.chats.get(i).is_some_and(super::rows::chat_has_parent_line);
            fp ^= u64::from(parent);
            fp = fp.wrapping_mul(0x0100_0000_01b3);
        }
        fp
    }

    /// The memo's shared ordering and heights, rebuilding
    /// the ordering when the key moved. The hit check
    /// compares the key's fields in place: building the key
    /// first cloned the search query and the label ID on
    /// every call, hit or miss.
    fn visible_memo(&self) -> (std::sync::Arc<Vec<usize>>, std::sync::Arc<Vec<f32>>) {
        let label_members =
            self.panels.business.label_filter.as_ref().map_or(0, |label_id| {
                label_members_fold(&self.panels.business.chat_labels, label_id)
            });
        let (roster_generation, demo_fingerprint) = match &self.session.live {
            Some(session) => (Some(session.roster_generation), 0),
            None => (None, self.roster_fingerprint()),
        };
        {
            let memo = self.chatlist.filter_memo.borrow();
            if let Some(memo) = memo.filter.as_ref() {
                let key = &memo.key;
                if key.roster_generation == roster_generation
                    && key.demo_fingerprint == demo_fingerprint
                    && key.filter == self.chatlist.filter as u8
                    && key.search == self.chatlist.search
                    && key.label.as_deref() == self.panels.business.label_filter.as_deref()
                    && key.label_members == label_members
                    && key.chats_len == self.chatlist.chats.len()
                {
                    return (memo.indices.clone(), memo.heights.clone());
                }
            }
        }
        let key = VisibleChatsKey {
            roster_generation,
            demo_fingerprint,
            filter: self.chatlist.filter as u8,
            search: self.chatlist.search.clone(),
            label: self.panels.business.label_filter.clone(),
            label_members,
            chats_len: self.chatlist.chats.len(),
        };
        let mut filtered =
            filter_chats(&self.chatlist.chats, self.chatlist.filter, &self.chatlist.search);
        if let Some(label_id) = &self.panels.business.label_filter {
            // The label filter narrows the list to the chats
            // carrying the label, resolved through the live
            // session's JID book.
            let tagged_jids: std::collections::HashSet<&str> = self
                .panels
                .business
                .chat_labels
                .iter()
                .filter(|(_, set)| set.contains(label_id))
                .map(|(jid, _)| jid.as_str())
                .collect();
            let jids: std::collections::HashMap<u64, &str> = self
                .session
                .live
                .as_ref()
                .map(|session| session.jids.iter().map(|(id, jid)| (*id, jid.as_str())).collect())
                .unwrap_or_default();
            filtered.retain(|c| jids.get(&c.id).is_some_and(|jid| tagged_jids.contains(jid)));
        }
        let base = self.chatlist.chats.as_ptr() as usize;
        let indices: Vec<usize> = filtered
            .iter()
            .map(|c| ((*c as *const Chat) as usize - base) / std::mem::size_of::<Chat>())
            .collect();
        let indices = std::sync::Arc::new(indices);
        // Heights start empty; `visible_rows` fills them on
        // its first call (the length check there refuses the
        // empty table) and the fold check keeps them honest
        // from there.
        let heights = std::sync::Arc::new(Vec::new());
        self.chatlist.filter_memo.borrow_mut().filter = Some(FilterMemo {
            key,
            indices: indices.clone(),
            heights: heights.clone(),
            parent_fold: u64::MAX,
        });
        (indices, heights)
    }
}

impl App {
    /// The roster fingerprint: an FNV fold over
    /// everything the filter reads (ids, titles, previews,
    /// senders, unread, kind, the pin/archive/favorite/lock
    /// state `ChatFilter::matches` decides on, timestamps).
    /// Byte folding is O(text) with no allocation. Demo mode
    /// only: live mode keys on the roster generation instead.
    pub(super) fn roster_fingerprint(&self) -> u64 {
        let mut fp: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |bytes: &[u8]| {
            for b in bytes {
                fp ^= u64::from(*b);
                fp = fp.wrapping_mul(0x0100_0000_01b3);
            }
        };
        mix(self.chatlist.search.as_bytes());
        mix(&[self.chatlist.filter as u8]);
        if let Some(label_id) = &self.panels.business.label_filter {
            mix(label_id.as_bytes());
            mix(&label_members_fold(&self.panels.business.chat_labels, label_id).to_le_bytes());
        }
        mix(&self.chatlist.chats.len().to_le_bytes());
        for c in &self.chatlist.chats {
            mix(&c.id.to_le_bytes());
            mix(c.title.as_bytes());
            mix(c.preview.as_bytes());
            if let Some(s) = &c.preview_sender {
                mix(s.as_bytes());
            }
            mix(c.time.as_bytes());
            mix(&c.unread.to_le_bytes());
            mix(&[
                c.kind as u8,
                u8::from(c.pinned),
                u8::from(c.archived),
                u8::from(c.favorite),
                u8::from(c.locked),
            ]);
        }
        fp
    }
}

#[cfg(test)]
#[path = "filter_row_tests.rs"]
mod filter_row_tests;

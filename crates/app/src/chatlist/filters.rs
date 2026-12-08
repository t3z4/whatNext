use crate::state::App;
use crate::theme::rgb;
use crate::tokens;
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
/// with its own filter closure. The counted chip filters
/// exclude archived and locked chats, like the lists they
/// label do; the archived and locked counts cover every chat
/// in their state, matching the entry rows that carry them.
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
/// kept in egui's temp data, the way the filter chip row keeps
/// its drag state, and is rebuilt only when its key moves.
#[derive(Clone, Default)]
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

pub(crate) fn roster_counts(chats: &[Chat]) -> RosterCounts {
    let mut counts = RosterCounts::default();
    for c in chats {
        if c.archived {
            counts.archived += 1;
        }
        if c.locked {
            counts.locked += 1;
        }
        if !c.archived && !c.locked {
            if c.unread > 0 {
                counts.unread += 1;
            }
            if c.favorite {
                counts.favorites += 1;
            }
            if c.kind == ChatKind::Group {
                counts.groups += 1;
            }
        }
    }
    counts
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
    ui.add_space(crate::theme::SP_1);
    let (line, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    let inset = crate::theme::LIST_PANEL_INSET_X as f32;
    let c = rgb(t.border);
    ui.painter().hline(
        (line.left() + inset)..=(line.right() - inset),
        line.center().y,
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 100)),
    );
    ui.add_space(crate::theme::SP_1);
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
    ui.painter().circle_filled(rect.center(), 14.0, rgb(t.bg_panel_alt));
    crate::icons::draw(
        ui.painter(),
        crate::icons::Icon::ChevronDown,
        rect.center(),
        crate::icons::SIZE_ROW,
        rgb(t.text_secondary),
        rgb(t.bg_panel_alt),
    );
    // The dropdown is the Lists door: custom lists only.
    // Built-in kinds already have their chips in the row,
    // and predefined business labels belong to the Labels
    // panel, not mixed into this menu.
    let mut labels: Vec<&backend::LiveLabel> =
        business.labels.iter().filter(|label| is_custom_list(label)).collect();
    labels.sort_by(|a, b| a.name.cmp(&b.name));
    let counts = label_chat_counts(&business.chat_labels);
    let mut pick = FilterLabelPick::None;
    let popup = egui::Popup::menu(&resp)
        .frame(crate::theme::glass_panel_frame(t, crate::theme::RADIUS_PANEL))
        .width(220.0);
    let popup = if force_open { popup.open(true) } else { popup };
    popup.show(|ui| {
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
    crate::anim::stock_popup_enter(
        ui.ctx(),
        egui::Popup::default_response_id(&resp),
        resp.rect.center(),
    );
    pick
}

/// The emoji popup behind the list name field's emoji
/// button: the channel create field's construction (the
/// picker's own emoji table in a scrollable grid). Returns
/// the picked emoji; the popup closes on the pick.
fn lists_emoji_pick(t: Tokens, anchor: &egui::Response) -> Option<String> {
    let mut picked: Option<String> = None;
    egui::Popup::menu(anchor).frame(crate::theme::popup_frame(t)).width(272.0).show(|ui| {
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
                        let cell = ui.add(
                            egui::Button::new(
                                egui::RichText::new(*emoji).size(tokens::chatlist::EMOJI_SIZE),
                            )
                            .frame(false)
                            .min_size(egui::Vec2::splat(33.0)),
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

impl App {
    /// The lists create page (and the member picker over
    /// it): replaces the chat list while the draft is open,
    /// the channel create page's construction (own panel
    /// frame, back header, foot-pinned action). State
    /// writes are deferred past the panel closure.
    pub(super) fn draw_lists_create_page(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        let nav_inset = self.nav_scroll_inset();
        let mut back = false;
        let mut create = false;
        let mut open_picker = false;
        let mut toggle: Option<u64> = None;
        let mut remove: Option<u64> = None;
        // The roster rows both bodies paint (see
        // [`lists_create_roster`]).
        let roster: Vec<(u64, String, bool)> = lists_create_roster(&self.chatlist.chats);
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
                        crate::widgets::search_pill(
                            ui,
                            t,
                            egui::Id::unique("lists_picker_search"),
                            &crate::i18n::t("chats.search_hint"),
                            &mut draft.picker_search,
                        );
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
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        for (id, title, group) in &roster {
                            if !needle.is_empty() && !title.to_lowercase().contains(&needle) {
                                continue;
                            }
                            let is_in = picked.contains(id);
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 56.0),
                                egui::Sense::click(),
                            );
                            let center = egui::Pos2::new(rect.left() + 24.0, rect.center().y);
                            crate::widgets::paint_avatar(
                                ui.painter(),
                                center,
                                20.0,
                                title,
                                *group,
                                (*id % 251) as u8,
                            );
                            ui.painter().text(
                                egui::Pos2::new(rect.left() + 56.0, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                title,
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
                                ui.painter().circle_stroke(
                                    c,
                                    11.0,
                                    egui::Stroke::new(1.5, rgb(t.text_secondary)),
                                );
                            }
                            if resp.clicked() {
                                toggle = Some(*id);
                            }
                        }
                    });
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
                    if resp.clicked() {
                        open_picker = true;
                    }
                    let picked: Vec<u64> = self
                        .panels
                        .business
                        .lists_create
                        .as_ref()
                        .map_or_else(Vec::new, |d| d.picked.clone());
                    for id in &picked {
                        let Some((_, title, group)) = roster.iter().find(|(rid, _, _)| rid == id)
                        else {
                            continue;
                        };
                        ui.horizontal(|ui| {
                            let (arect, _) = ui
                                .allocate_exact_size(egui::Vec2::splat(40.0), egui::Sense::hover());
                            crate::widgets::paint_avatar(
                                ui.painter(),
                                arect.center(),
                                20.0,
                                title,
                                *group,
                                (*id % 251) as u8,
                            );
                            ui.label(
                                egui::RichText::new(title)
                                    .size(tokens::chatlist::ROW_SIZE)
                                    .color(rgb(t.text_primary)),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let (xrect, xresp) = ui.allocate_exact_size(
                                        egui::Vec2::splat(28.0),
                                        egui::Sense::click(),
                                    );
                                    crate::icons::draw(
                                        ui.painter(),
                                        crate::icons::Icon::X,
                                        xrect.center(),
                                        crate::icons::SIZE_ROW,
                                        rgb(t.text_secondary),
                                        rgb(t.bg_panel),
                                    );
                                    if xresp.clicked() {
                                        remove = Some(*id);
                                    }
                                },
                            );
                        });
                    }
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

    /// The lists intro dialog (native WA Lists
    /// onboarding): the heading, the three icon rows, and
    /// the Continue pill at the bottom right, centered over
    /// a dim. The native illustration is not in the
    /// vendored WA asset set, so the dialog ships without
    /// one rather than with an invented substitute (named
    /// gap in the audit report). A backdrop click or
    /// Escape dismisses without opening the create page.
    pub(crate) fn draw_lists_intro(&mut self, ctx: &egui::Context) {
        if !self.panels.business.lists_intro_open {
            return;
        }
        let t = self.tokens();
        let mut close = false;
        let mut proceed = false;
        egui::Area::new(egui::Id::unique("lists_intro_dim"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::Pos2::ZERO)
            .show(ctx, |ui| {
                let screen = ui.ctx().content_rect();
                let resp = ui.allocate_rect(screen, egui::Sense::click());
                ui.painter().rect_filled(screen, 0.0, crate::theme::modal_dim(1.0));
                if resp.clicked() {
                    close = true;
                }
            });
        egui::Area::new(egui::Id::unique("lists_intro"))
            .pivot(egui::Align2::CENTER_CENTER)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                crate::theme::popup_frame(t).show(ui, |ui| {
                    ui.set_width(400.0);
                    ui.add_space(crate::theme::SP_4);
                    ui.label(
                        egui::RichText::new(crate::i18n::t("lists.intro_title"))
                            .size(tokens::chatlist::INTRO_TITLE_SIZE)
                            .strong()
                            .color(rgb(t.text_primary)),
                    );
                    ui.add_space(crate::theme::SP_6);
                    for (icon, key) in [
                        (crate::icons::Icon::Label, "lists.intro_filters"),
                        (crate::icons::Icon::Lock, "lists.intro_private"),
                        (crate::icons::Icon::Settings, "lists.intro_edit"),
                    ] {
                        ui.horizontal(|ui| {
                            let (irect, _) = ui
                                .allocate_exact_size(egui::Vec2::splat(28.0), egui::Sense::hover());
                            crate::icons::draw(
                                ui.painter(),
                                icon,
                                irect.center(),
                                crate::icons::SIZE_ROW,
                                rgb(t.text_secondary),
                                rgb(t.bg_panel),
                            );
                            ui.label(
                                egui::RichText::new(crate::i18n::t(key))
                                    .size(tokens::TEXT_BODY2)
                                    .color(rgb(t.text_primary)),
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
/// into `App::chats`. Indices, not references, so the memo
/// can live inside the app it indexes.
#[derive(Clone)]
pub(crate) struct FilterMemo {
    key: VisibleChatsKey,
    pub(crate) indices: Vec<usize>,
}

impl App {
    /// The visible chats for the current filter and query, as
    /// indices into `chats`, memoized on [`VisibleChatsKey`]:
    /// on a
    /// key hit the cached ordering is returned by reference,
    /// with no fold over the roster's text and no fresh Vec;
    /// the full filter (with its per-chat lowercase
    /// allocations) runs only when the key moves. The label
    /// selection rides in the key as the filtered label's ID
    /// plus a fold of its member set: any membership change
    /// re-runs the filter, definition-only changes do not need
    /// to.
    pub(crate) fn visible_chats(&self) -> std::cell::Ref<'_, Vec<usize>> {
        let key = self.visible_chats_key();
        if self.chatlist.filter_memo.borrow().as_ref().is_some_and(|memo| memo.key == key) {
            return std::cell::Ref::map(self.chatlist.filter_memo.borrow(), |memo| {
                &memo.as_ref().expect("the memo was just checked").indices
            });
        }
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
        *self.chatlist.filter_memo.borrow_mut() = Some(FilterMemo { key, indices });
        std::cell::Ref::map(self.chatlist.filter_memo.borrow(), |memo| {
            &memo.as_ref().expect("the memo was just stored").indices
        })
    }
}

impl App {
    /// The current [`VisibleChatsKey`]: the roster generation
    /// in live mode, the fingerprint fold in demo mode (see
    /// the key's doc comment for why the two modes differ).
    fn visible_chats_key(&self) -> VisibleChatsKey {
        let label_members =
            self.panels.business.label_filter.as_ref().map_or(0, |label_id| {
                label_members_fold(&self.panels.business.chat_labels, label_id)
            });
        let (roster_generation, demo_fingerprint) = match &self.session.live {
            Some(session) => (Some(session.roster_generation), 0),
            None => (None, self.roster_fingerprint()),
        };
        VisibleChatsKey {
            roster_generation,
            demo_fingerprint,
            filter: self.chatlist.filter as u8,
            search: self.chatlist.search.clone(),
            label: self.panels.business.label_filter.clone(),
            label_members,
            chats_len: self.chatlist.chats.len(),
        }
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
mod filter_row_tests {
    use super::{label_chat_counts, ChatFilter};
    use crate::state::App;
    use eframe::egui;

    /// The demo dataset in the state a `--demo` launch
    /// builds (the starred panel tests' construction), with
    /// two labels synced in and tagged chats counted for
    /// both: "ITK" on one chat, "developer suko" on three.
    fn demo_app(ctx: &egui::Context) -> App {
        crate::theme::install_fonts(ctx);
        let mut app = App::new(crate::state::Args::from_env(), ctx);
        app.session.live = None;
        app.session.live_mode = false;
        app.shell.notice = None;
        let mut chats = core::model::demo_chats();
        for chat in &mut chats {
            chat.messages = core::model::demo_messages_for(chat.id);
            chat.sync_preview_from_last();
        }
        app.chatlist.chats = chats;
        app.panels.business.labels = vec![
            backend::LiveLabel {
                id: "l1".into(),
                name: "ITK".into(),
                color: 3,
                predefined_id: None,
                list_type: Some(5),
            },
            backend::LiveLabel {
                id: "l2".into(),
                name: "developer suko".into(),
                color: 5,
                predefined_id: None,
                list_type: Some(5),
            },
        ];
        let tag = |app: &mut App, jid: &str, label: &str| {
            app.panels
                .business
                .chat_labels
                .entry(jid.to_owned())
                .or_default()
                .insert(label.to_owned());
        };
        tag(&mut app, "62001@s.whatsapp.net", "l1");
        tag(&mut app, "62002@s.whatsapp.net", "l2");
        tag(&mut app, "62003@s.whatsapp.net", "l2");
        tag(&mut app, "62004@s.whatsapp.net", "l2");
        app
    }

    fn run(
        app: &mut App,
        ctx: &egui::Context,
        frame: &mut u32,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        *frame += 1;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1180.0, 760.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(*frame) * 0.05),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("filter_row_test_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_chat_list(&mut root);
        });
        out.textures_delta.clear();
        out
    }

    /// Runs `n` frames and returns the last output: the
    /// settle pass for surfaces that need a layout frame
    /// or two before their real content paints.
    fn settle(app: &mut App, ctx: &egui::Context, frame: &mut u32, n: usize) -> egui::FullOutput {
        let mut out = run(app, ctx, frame, Vec::new());
        for _ in 1..n {
            out = run(app, ctx, frame, Vec::new());
        }
        out
    }

    fn texts(out: &egui::FullOutput) -> Vec<String> {
        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(galley) => Some(galley.galley.job.text.clone()),
                _ => None,
            })
            .collect()
    }

    fn text_rect(out: &egui::FullOutput, needle: &str) -> Option<egui::Rect> {
        out.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(galley) if galley.galley.job.text.contains(needle) => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
    }

    fn click(app: &mut App, ctx: &egui::Context, frame: &mut u32, pos: egui::Pos2) {
        run(app, ctx, frame, vec![egui::Event::PointerMoved(pos)]);
        let button = |pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run(app, ctx, frame, vec![button(true)]);
        run(app, ctx, frame, vec![button(false)]);
    }

    #[test]
    fn label_chat_counts_fold_the_tag_map() {
        let mut map: std::collections::HashMap<String, std::collections::HashSet<String>> =
            std::collections::HashMap::new();
        map.entry("a@x".into()).or_default().insert("l1".into());
        map.entry("b@x".into()).or_default().insert("l1".into());
        map.entry("b@x".into()).or_default().insert("l2".into());
        let counts = label_chat_counts(&map);
        assert_eq!(counts.get("l1"), Some(&2));
        assert_eq!(counts.get("l2"), Some(&1));
        assert_eq!(counts.get("l3"), None);
    }

    #[test]
    fn filter_empty_name_names_the_active_filter() {
        use core::filter::ChatFilter;
        assert_eq!(
            super::filter_empty_name(ChatFilter::Favorites, None).as_deref(),
            Some("Favourites")
        );
        assert_eq!(super::filter_empty_name(ChatFilter::Unread, None).as_deref(), Some("Unread"));
        assert_eq!(super::filter_empty_name(ChatFilter::Groups, None).as_deref(), Some("Groups"));
        assert_eq!(
            super::filter_empty_name(ChatFilter::Archived, None).as_deref(),
            Some("Archived")
        );
        assert_eq!(
            super::filter_empty_name(ChatFilter::Locked, None).as_deref(),
            Some("Locked chats")
        );
        // A label filter prints the label's own name, not the
        // All base it narrows: the owner's "Orderan baru" case.
        assert_eq!(
            super::filter_empty_name(ChatFilter::All, Some("Orderan baru")).as_deref(),
            Some("Orderan baru")
        );
        // The plain All list names no filter, so the caller
        // keeps the legacy label instead of a sentence.
        assert_eq!(super::filter_empty_name(ChatFilter::All, None), None);
    }

    /// The dropdown's icon choice follows the list kind
    /// the sync carried, never the (renamable, localized)
    /// name: the built-in lists wear their own glyphs and
    /// everything else the tag.
    #[test]
    fn label_icon_follows_the_list_kind() {
        let icon = |list_type: Option<i32>| {
            super::label_icon(&backend::LiveLabel {
                id: "x".into(),
                name: "x".into(),
                color: 0,
                predefined_id: None,
                list_type,
            })
        };
        use crate::icons::Icon;
        assert_eq!(icon(Some(1)), Icon::Mail, "unread wears the mail");
        assert_eq!(icon(Some(2)), Icon::Group, "groups wear the people");
        assert_eq!(icon(Some(3)), Icon::Star, "favorites wear the star");
        assert_eq!(icon(Some(6)), Icon::Communities, "community wears its glyph");
        assert_eq!(icon(Some(10)), Icon::Channel, "channels wear the channel glyph");
        assert_eq!(icon(Some(12)), Icon::Archive, "archived wears the box");
        assert_eq!(icon(Some(13)), Icon::Lock, "locked wears the lock");
        assert_eq!(icon(Some(5)), Icon::Label, "custom lists wear the tag");
        assert_eq!(icon(Some(4)), Icon::Label, "predefined labels wear the tag");
        assert_eq!(icon(Some(7)), Icon::Label, "unnamed server kinds wear the tag");
        assert_eq!(icon(None), Icon::Label, "a kind that never arrived wears the tag");
    }

    /// The dropdown is the Lists door: custom lists only.
    /// Built-in kinds (their chips already sit in the row)
    /// and predefined business labels (the Labels panel's
    /// own surface) never mix into this menu.
    #[test]
    fn dropdown_lists_custom_lists_only() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        for (id, name, list_type, predefined_id) in [
            ("b1", "BuiltinUnread", Some(1), None),
            ("b2", "BuiltinGroups", Some(2), None),
            ("b3", "PredefinedLead", Some(4), Some(11)),
            ("b4", "LegacyList", None, None),
        ] {
            app.panels.business.labels.push(backend::LiveLabel {
                id: id.into(),
                name: name.into(),
                color: 0,
                predefined_id,
                list_type,
            });
        }
        let mut frame = 0;
        let closed = settle(&mut app, &ctx, &mut frame, 4);
        let chevron = text_rect(&closed, "\u{e5cf}").expect("the chevron glyph paints");
        click(&mut app, &ctx, &mut frame, chevron.center());
        let open = settle(&mut app, &ctx, &mut frame, 2);
        let painted = texts(&open);
        let has = |needle: &str| painted.iter().any(|text| text.contains(needle));
        assert!(has("ITK"), "custom lists list: {painted:?}");
        assert!(has("LegacyList"), "legacy kindless lists list: {painted:?}");
        assert!(!has("BuiltinUnread"), "built-in kinds stay out: {painted:?}");
        assert!(!has("BuiltinGroups"), "built-in kinds stay out: {painted:?}");
        assert!(!has("PredefinedLead"), "predefined labels stay out: {painted:?}");
    }

    /// The custom-list classification is the protocol's:
    /// kind 5 and the legacy kindless shape are lists,
    /// every other kind is not.
    #[test]
    fn custom_list_classification_follows_the_protocol() {
        let label = |list_type: Option<i32>, predefined_id: Option<i32>| backend::LiveLabel {
            id: "x".into(),
            name: "x".into(),
            color: 0,
            predefined_id,
            list_type,
        };
        assert!(super::is_custom_list(&label(Some(5), None)));
        assert!(super::is_custom_list(&label(None, None)));
        assert!(super::is_custom_list(&label(Some(0), None)));
        assert!(!super::is_custom_list(&label(None, Some(11))));
        assert!(!super::is_custom_list(&label(Some(4), Some(11))));
        assert!(!super::is_custom_list(&label(Some(1), None)));
        assert!(!super::is_custom_list(&label(Some(13), None)));
    }

    /// Every counted chip paints its live count, Favorites
    /// included: the regression test for the row the owner
    /// flagged, where Favorites painted bare while the
    /// native row counts it.
    #[test]
    fn chips_paint_their_live_counts_including_favorites() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        let counts = super::roster_counts(&app.chatlist.chats);
        assert!(counts.unread > 0 && counts.favorites > 0 && counts.groups > 0);
        let mut frame = 0;
        let out = settle(&mut app, &ctx, &mut frame, 4);
        let painted = texts(&out);
        let has = |needle: &str| painted.iter().any(|text| text.contains(needle));
        for (key, count) in [
            ("chats.filter_unread", counts.unread),
            ("chats.filter_favorites", counts.favorites),
            ("chats.filter_groups", counts.groups),
        ] {
            let expected =
                format!("{} {}", crate::i18n::t(key), core::filter::format_count(count as u64));
            assert!(has(&expected), "the chip paints {expected:?}: {painted:?}");
        }
        assert!(has("All"), "the All chip paints: {painted:?}");
    }

    /// The chevron is pressable and its dropdown is real:
    /// it opens with the synced labels and their counts, a
    /// label pick lands in the label filter, and the
    /// new-list door opens the lists create page (lists
    /// already exist here, so no intro dialog).
    #[test]
    fn chevron_opens_the_labels_dropdown_and_the_picks_land() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        let mut frame = 0;
        let out = settle(&mut app, &ctx, &mut frame, 4);
        let chevron = text_rect(&out, "\u{e5cf}").expect("the chevron glyph paints");
        click(&mut app, &ctx, &mut frame, chevron.center());
        let out = settle(&mut app, &ctx, &mut frame, 2);
        let painted = texts(&out);
        let has = |needle: &str| painted.iter().any(|text| text.contains(needle));
        assert!(has("ITK"), "the dropdown lists ITK: {painted:?}");
        assert!(has("developer suko"), "the dropdown lists developer suko: {painted:?}");
        assert!(has("New list"), "the dropdown carries the new-list door: {painted:?}");

        let itk = text_rect(&out, "ITK").expect("the ITK row paints");
        click(&mut app, &ctx, &mut frame, itk.center());
        run(&mut app, &ctx, &mut frame, Vec::new());
        assert_eq!(app.panels.business.label_filter.as_deref(), Some("l1"));
        assert_eq!(app.chatlist.filter, ChatFilter::All);

        let out = settle(&mut app, &ctx, &mut frame, 2);
        let chevron = text_rect(&out, "\u{e5cf}").expect("the chevron still paints");
        click(&mut app, &ctx, &mut frame, chevron.center());
        let out = settle(&mut app, &ctx, &mut frame, 2);
        let new_list = text_rect(&out, "New list").expect("the new-list row paints");
        click(&mut app, &ctx, &mut frame, new_list.center());
        run(&mut app, &ctx, &mut frame, Vec::new());
        assert!(app.panels.business.lists_create.is_some(), "the create page opens over the list");
        assert!(!app.panels.business.lists_intro_open, "no intro while lists exist");
        assert!(app.panels.business.label_editor.is_none(), "the editor stays shut");
    }

    /// With no lists at all, the new-list door opens the
    /// intro dialog first; Continue lands on the create
    /// page.
    #[test]
    fn new_list_door_opens_the_intro_until_a_list_exists() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        app.panels.business.labels.clear();
        app.panels.business.chat_labels.clear();
        let mut frame = 0;
        let out = settle(&mut app, &ctx, &mut frame, 4);
        let chevron = text_rect(&out, "\u{e5cf}").expect("the chevron glyph paints");
        click(&mut app, &ctx, &mut frame, chevron.center());
        let out = settle(&mut app, &ctx, &mut frame, 2);
        let new_list = text_rect(&out, "New list").expect("the new-list row paints");
        click(&mut app, &ctx, &mut frame, new_list.center());
        run(&mut app, &ctx, &mut frame, Vec::new());
        assert!(app.panels.business.lists_intro_open, "the intro dialog opens");
        assert!(app.panels.business.lists_create.is_none(), "no draft behind the intro");

        let out = settle(&mut app, &ctx, &mut frame, 2);
        let painted = texts(&out);
        let has = |needle: &str| painted.iter().any(|text| text.contains(needle));
        assert!(has("Manage your chats with Lists"), "the intro heading paints: {painted:?}");
        let cont = text_rect(&out, "Continue").expect("the Continue pill paints");
        click(&mut app, &ctx, &mut frame, cont.center());
        run(&mut app, &ctx, &mut frame, Vec::new());
        assert!(!app.panels.business.lists_intro_open, "the intro closes");
        assert!(app.panels.business.lists_create.is_some(), "the create page opens");
    }

    /// Creating a list lands it in the real label store
    /// through the editor's own save path, closes the
    /// flow, and the new list then paints in the filter
    /// dropdown. The create pill is inert while the name
    /// is empty.
    #[test]
    fn creating_a_list_lands_it_in_the_store_and_the_dropdown() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        app.open_lists_create();
        assert!(app.panels.business.lists_create.is_some());
        let mut frame = 0;
        // Inert without a name: clicking the pill's text
        // creates nothing and keeps the page open.
        let out = settle(&mut app, &ctx, &mut frame, 3);
        let pill = text_rect(&out, "Create list").expect("the create pill paints");
        click(&mut app, &ctx, &mut frame, pill.center());
        run(&mut app, &ctx, &mut frame, Vec::new());
        assert_eq!(app.panels.business.labels.len(), 2, "no list is created nameless");
        assert!(app.panels.business.lists_create.is_some(), "the page stays open");

        if let Some(draft) = &mut app.panels.business.lists_create {
            draft.name = "Keluarga".to_owned();
            let first = app.chatlist.chats.first().map(|c| c.id);
            draft.picked = first.into_iter().collect();
        }
        let out = settle(&mut app, &ctx, &mut frame, 2);
        let pill = text_rect(&out, "Create list").expect("the create pill still paints");
        click(&mut app, &ctx, &mut frame, pill.center());
        run(&mut app, &ctx, &mut frame, Vec::new());
        assert!(app.panels.business.lists_create.is_none(), "the flow closes");
        assert!(app.panels.business.label_editor.is_none(), "the borrowed editor is put away");
        let created = app
            .panels
            .business
            .labels
            .iter()
            .find(|l| l.name == "Keluarga")
            .expect("the list is in the store");
        assert!(!created.id.is_empty(), "the save path minted a real id");

        // And the dropdown now lists it.
        let out = settle(&mut app, &ctx, &mut frame, 3);
        let chevron = text_rect(&out, "\u{e5cf}").expect("the chevron glyph paints");
        click(&mut app, &ctx, &mut frame, chevron.center());
        let out = settle(&mut app, &ctx, &mut frame, 2);
        let painted = texts(&out);
        assert!(
            painted.iter().any(|text| text.contains("Keluarga")),
            "the dropdown lists the new list: {painted:?}"
        );
    }

    /// A locked chat never reaches the lists-create
    /// roster: the picker paints titles with no
    /// folder-code check, so locking must hide the row
    /// even when the chat is not archived.
    #[test]
    fn lists_create_roster_excludes_locked_chats() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        for chat in &mut app.chatlist.chats {
            match chat.id {
                // A locked DM and a locked group: both stay
                // out even though neither is archived.
                2 | 6 => chat.locked = true,
                // An archived group stays out as before.
                3 => chat.archived = true,
                _ => {}
            }
        }
        let roster = super::lists_create_roster(&app.chatlist.chats);
        let ids: Vec<u64> = roster.iter().map(|(id, _, _)| *id).collect();
        assert!(!ids.contains(&2), "a locked DM stays out of the picker: {ids:?}");
        assert!(!ids.contains(&6), "a locked group stays out of the picker: {ids:?}");
        assert!(!ids.contains(&3), "an archived group stays out of the picker: {ids:?}");
        assert!(!ids.contains(&5), "a channel is never a list member: {ids:?}");
        assert!(ids.contains(&13), "an unlocked DM still offers itself: {ids:?}");
        assert!(ids.contains(&1), "an unlocked group still offers itself: {ids:?}");
        assert!(
            roster.iter().find(|(id, _, _)| *id == 1).is_some_and(|(_, _, group)| *group),
            "the group flag rides the roster row: {roster:?}"
        );
    }

    /// The whole filter row paints on ONE axis: every
    /// chip shares its top and bottom with the labels
    /// disc at the row's right end, so the chevron rides
    /// the chips' center line (the owner's report: the
    /// arrow sat above the labels). The regression shape:
    /// the inner chip row once sized itself to the 20 pt
    /// interact height and centered that shorter row
    /// inside the 28 pt strip, which dropped the chips
    /// 4 pt under the disc (chips y 112..140 against the
    /// disc's 108..136 in this harness).
    #[test]
    fn chip_row_paints_on_the_disc_axis() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        let mut frame = 0;
        let out = settle(&mut app, &ctx, &mut frame, 4);
        let all = text_rect(&out, "All").expect("the All chip paints");
        let cy = all.center().y;
        let mut chips: Vec<egui::Rect> = Vec::new();
        let mut disc: Option<egui::Rect> = None;
        for clipped in &out.shapes {
            let r = clipped.shape.visual_bounding_rect();
            if (r.center().y - cy).abs() >= 20.0 || r.left() >= 460.0 {
                continue;
            }
            match &clipped.shape {
                egui::Shape::Rect(_) if (r.height() - 28.0).abs() < 0.51 && r.width() > 30.0 => {
                    chips.push(r)
                }
                egui::Shape::Circle(_) => disc = Some(r),
                _ => {}
            }
        }
        let disc = disc.expect("the labels disc paints");
        assert_eq!(chips.len(), 4, "four filter chips paint: {chips:?}");
        for chip in &chips {
            assert!(
                (chip.top() - disc.top()).abs() < 0.51,
                "chip {chip:?} shares the disc's top edge {disc:?}"
            );
            assert!(
                (chip.bottom() - disc.bottom()).abs() < 0.51,
                "chip {chip:?} shares the disc's bottom edge {disc:?}"
            );
        }
        let glyph = text_rect(&out, "\u{e5cf}").expect("the chevron glyph paints");
        assert!(
            (glyph.center().x - disc.center().x).abs() < 0.51,
            "the chevron centers horizontally in the disc: {glyph:?} vs {disc:?}"
        );
        assert!(
            (glyph.center().y - disc.center().y).abs() <= 1.0,
            "the chevron ink rides the disc axis: {glyph:?} vs {disc:?}"
        );
    }
}

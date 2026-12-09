//! The status composer's sheets: the emoji picker (search
//! plus category tabs), the Status privacy sheet the
//! audience pill opens (radio audiences plus the Instagram
//! story toggle), and that sheet's contact picker (selected
//! chips, checkbox rows, footer with the green confirm
//! FAB). Split from `status_composer.rs`, which holds the
//! stage itself; every write here goes through the same
//! setters the panel privacy page uses.

use crate::state::App;
use crate::theme::rgb;
use crate::tokens;
use eframe::egui::{self, Align2, CornerRadius, FontId, Pos2, RichText, Sense, Vec2};

impl App {
    /// The emoji picker sheet: a bottom panel with the
    /// search field, the category tabs and the grid. A pick
    /// appends to the draft (text or caption) and joins the
    /// shared recents.
    pub(crate) fn composer_emoji_sheet(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        crate::emoji_font::poll_lazy_install(ui.ctx());
        let t = self.tokens();
        let height = 340.0_f32.min(screen.height() * 0.55);
        let sheet = egui::Rect::from_min_max(
            Pos2::new(screen.left(), screen.bottom() - height),
            screen.max,
        );
        ui.painter().rect_filled(
            sheet,
            CornerRadius { nw: 16, ne: 16, sw: 0, se: 0 },
            rgb(t.bg_panel),
        );
        let mut picked: Option<String> = None;
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(sheet.shrink2(Vec2::new(16.0, 12.0)))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        crate::widgets::search_pill(
            &mut child,
            t,
            egui::Id::unique("status_composer_emoji_search"),
            &crate::i18n::t("emoji.search_hint"),
            &mut self.panels.updates.composer_emoji_query,
        );
        child.add_space(8.0);
        self.composer_emoji_tabs(&mut child, t);
        child.add_space(4.0);
        let query = self.panels.updates.composer_emoji_query.trim().to_lowercase();
        let recents = self.conversation.picker.emoji_recents.clone();
        crate::widgets::show_scroll_area(
            &mut child,
            "status_composer_emoji_grid",
            egui::ScrollArea::vertical().auto_shrink([false, false]),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                    if query.is_empty() && tab == 0 {
                        for emoji in recents.iter().take(crate::rich_ui::emoji::RECENT_CAP) {
                            if emoji_cell(ui, emoji) {
                                picked = Some(emoji.clone());
                            }
                        }
                    }
                    for (idx, group) in crate::rich_ui::emoji::GROUPS.iter().enumerate() {
                        if query.is_empty() && idx != tab {
                            continue;
                        }
                        for entry in group.emoji {
                            if !query.is_empty() && !crate::rich_ui::emoji::matches(entry, &query) {
                                continue;
                            }
                            if emoji_cell(ui, entry.0) {
                                picked = Some(entry.0.to_owned());
                            }
                        }
                    }
                });
            },
        );
        if let Some(emoji) = picked {
            crate::rich_ui::emoji::note_used(&mut self.conversation.picker.emoji_recents, &emoji);
            self.panels.updates.draft.push_str(&emoji);
        }
    }

    /// The Status privacy sheet over the composer: the radio
    /// audiences (contacts, except, only share with, close
    /// friends) with their Edit sublines, then the
    /// cross-post section with the Instagram story toggle.
    /// Writes go through the same setters as the panel page.
    pub(crate) fn composer_privacy_sheet(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let t = self.tokens();
        // The dim behind the sheet; a click on it closes.
        let dim =
            ui.interact(screen, egui::Id::unique("status_composer_privacy_dim"), Sense::click());
        ui.painter().rect_filled(screen, 0.0, egui::Color32::from_black_alpha(120));
        if dim.clicked() {
            self.panels.updates.composer_privacy_open = false;
            return;
        }
        let width = (screen.width() - 32.0).clamp(280.0, 460.0);
        let sheet = egui::Rect::from_center_size(screen.center(), Vec2::new(width, 520.0));
        ui.painter().rect_filled(sheet, CornerRadius::same(16), rgb(t.bg_panel));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(sheet.shrink2(Vec2::new(20.0, 16.0)))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.horizontal(|ui| {
            ui.label(
                RichText::new(crate::i18n::t("updates.status_privacy"))
                    .font(crate::theme::semibold(19.0))
                    .color(rgb(t.text_primary)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::widgets::icon_button(
                    ui,
                    t,
                    crate::icons::Icon::X,
                    32.0,
                    &crate::i18n::t("common.close"),
                    None,
                )
                .clicked()
                {
                    self.panels.updates.composer_privacy_open = false;
                }
            });
        });
        child.add_space(6.0);
        child.label(
            RichText::new(crate::i18n::t("privacy.status_privacy_caption"))
                .size(tokens::TEXT_BODY2)
                .color(rgb(t.text_secondary)),
        );
        child.add_space(8.0);
        self.composer_privacy_rows(&mut child, t);
        child.add_space(10.0);
        child.label(
            RichText::new(crate::i18n::t("privacy.status_cross_post_caption"))
                .size(tokens::TEXT_BODY2)
                .color(rgb(t.text_secondary)),
        );
        self.composer_instagram_row(&mut child, t);
        child.add_space(8.0);
        child.label(
            RichText::new(crate::i18n::t("privacy.status_privacy_footnote"))
                .size(tokens::TEXT_BODY2)
                .color(rgb(t.text_secondary)),
        );
    }

    /// The exclusion / inclusion contact picker over the
    /// composer: title, search, the selected chips, the
    /// checkbox rows with avatars, and the footer with the
    /// selected count and the green confirm FAB. Confirm
    /// writes the audience; back discards the draft.
    pub(crate) fn composer_contact_picker(&mut self, ui: &mut egui::Ui, screen: egui::Rect, mode: &str) {
        let t = self.tokens();
        ui.painter().rect_filled(screen, 0.0, rgb(t.bg_panel));
        let title = match mode {
            "except" => crate::i18n::t("privacy.status_except"),
            "share_with" => crate::i18n::t("privacy.status_share_with"),
            _ => crate::i18n::t("privacy.status_close_friends"),
        };
        let contacts = self.privacy_contact_options();
        let mut back = false;
        let mut done = false;
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(screen.shrink2(Vec2::new(20.0, 16.0)))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.horizontal(|ui| {
            if crate::widgets::icon_button(
                ui,
                t,
                crate::icons::Icon::ChevronLeft,
                32.0,
                &crate::i18n::t("common.back"),
                None,
            )
            .clicked()
            {
                back = true;
            }
            ui.label(
                RichText::new(title).font(crate::theme::semibold(19.0)).color(rgb(t.text_primary)),
            );
        });
        child.add_space(10.0);
        crate::widgets::search_pill(
            &mut child,
            t,
            egui::Id::unique("status_composer_picker_search"),
            &crate::i18n::t("updates.picker_search"),
            &mut self.panels.updates.composer_picker_query,
        );
        self.composer_picker_chips(&mut child, t, &contacts);
        let query = self.panels.updates.composer_picker_query.trim().to_lowercase();
        let footer_h = 84.0;
        let list_h = (child.available_height() - footer_h).max(80.0);
        if contacts.is_empty() {
            child.label(
                RichText::new(crate::i18n::t("updates.privacy_none")).color(rgb(t.text_secondary)),
            );
        } else {
            crate::widgets::show_scroll_area(
                &mut child,
                "status_composer_picker_list",
                egui::ScrollArea::vertical().max_height(list_h).auto_shrink([false, false]),
                |ui| {
                    for (jid, name) in &contacts {
                        if !query.is_empty() && !name.to_lowercase().contains(&query) {
                            continue;
                        }
                        let checked = self.panels.updates.privacy_picker_draft.contains(jid);
                        if picker_contact_row(self, ui, t, jid, name, checked) {
                            if checked {
                                self.panels.updates.privacy_picker_draft.retain(|j| j != jid);
                            } else {
                                self.panels.updates.privacy_picker_draft.push(jid.clone());
                            }
                        }
                    }
                },
            );
        }
        if self.composer_picker_footer(ui, screen, t, footer_h) {
            done = true;
        }
        if back {
            self.panels.updates.composer_picker = None;
            self.panels.updates.privacy_picker_draft.clear();
        }
        if done {
            let draft = std::mem::take(&mut self.panels.updates.privacy_picker_draft);
            self.panels.updates.composer_picker = None;
            self.set_status_privacy(mode, draft);
        }
    }
    /// The emoji category tabs: one per group, the
    /// group first emoji as its glyph, the selected tab
    /// underlined in the accent.
    fn composer_emoji_tabs(&mut self, child: &mut egui::Ui, t: core::theme::Tokens) {
        // The category tabs: one per group, the group's first
        // emoji as its glyph, the selected tab underlined in
        // the accent.
        let tab = self.panels.updates.composer_emoji_tab;
        child.horizontal(|ui| {
            for (idx, group) in crate::rich_ui::emoji::GROUPS.iter().enumerate() {
                let glyph = group.emoji.first().map(|e| e.0).unwrap_or("");
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(44.0, 36.0), Sense::click());
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    glyph,
                    FontId::proportional(19.0),
                    rgb(t.text_primary),
                );
                if idx == tab {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(
                            Pos2::new(rect.left() + 6.0, rect.bottom() - 3.0),
                            Vec2::new(rect.width() - 12.0, 3.0),
                        ),
                        CornerRadius::same(2),
                        rgb(t.accent),
                    );
                }
                resp.on_hover_text(crate::i18n::t(group.label_key));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.panels.updates.composer_emoji_tab = idx;
                }
            }
        });
    }

    /// The radio audience rows of the privacy sheet,
    /// with their Edit sublines opening the picker.
    fn composer_privacy_rows(&mut self, child: &mut egui::Ui, t: core::theme::Tokens) {
        let current_mode = self.panels.updates.status_privacy_mode.clone();
        let current_list = self.panels.updates.status_privacy_list.clone();
        let mut change: Option<(String, Vec<String>)> = None;
        let mut open_picker: Option<String> = None;
        let excluded = self.panels.updates.status_privacy_list.len();
        for (value, key, icon, check_badge, glyph, subline) in
            crate::updates::status_audience_rows(excluded, self.status_audience_label())
        {
            let label = crate::i18n::t(key);
            match crate::updates::status_audience_row(
                child,
                t,
                icon,
                check_badge,
                glyph,
                &label,
                subline.as_deref(),
                current_mode == value,
            ) {
                crate::updates::AudienceRowAction::Select => {
                    change = Some((value.to_owned(), current_list.clone()));
                }
                crate::updates::AudienceRowAction::OpenPicker => {
                    open_picker = Some(value.to_owned());
                }
                crate::updates::AudienceRowAction::None => {}
            }
        }
        if let Some((mode, jids)) = change {
            self.set_status_privacy(&mode, jids);
        }
        if let Some(mode) = open_picker {
            self.panels.updates.privacy_picker_draft =
                self.panels.updates.status_privacy_list.clone();
            self.panels.updates.composer_picker_query.clear();
            self.panels.updates.composer_picker = Some(mode);
        }
    }

    /// The Instagram story toggle row.
    fn composer_instagram_row(&mut self, child: &mut egui::Ui, t: core::theme::Tokens) {
        // The Instagram story toggle, the WA Web row.
        let on = self.panels.updates.status_share_ig;
        let (rect, resp) =
            child.allocate_exact_size(Vec2::new(child.available_width(), 52.0), Sense::click());
        child.painter().text(
            Pos2::new(rect.left() + 56.0, rect.center().y),
            Align2::LEFT_CENTER,
            crate::i18n::t("updates.instagram_story"),
            FontId::proportional(tokens::TEXT_BODY),
            rgb(t.text_primary),
        );
        let switch_rect = egui::Rect::from_center_size(
            Pos2::new(rect.right() - 32.0, rect.center().y),
            Vec2::new(44.0, 26.0),
        );
        crate::widgets::switch_hosted(
            child,
            switch_rect,
            t,
            on,
            resp.id,
            resp.hovered(),
            resp.is_pointer_button_down_on(),
            resp.has_focus(),
        );
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.set_status_cross_post(None, Some(!on));
        }
    }

    /// The selected chips: avatar, name, remove cross.
    fn composer_picker_chips(
        &mut self,
        child: &mut egui::Ui,
        t: core::theme::Tokens,
        contacts: &[(String, String)],
    ) {
        // The selected chips: avatar, name, remove cross.
        let draft = self.panels.updates.privacy_picker_draft.clone();
        if !draft.is_empty() {
            child.add_space(10.0);
            let mut remove: Option<String> = None;
            child.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                for jid in &draft {
                    let name = contacts
                        .iter()
                        .find(|(j, _)| j == jid)
                        .map(|(_, n)| n.clone())
                        .unwrap_or_else(|| crate::live::masked_identifier(jid));
                    let galley = ui.painter().layout_no_wrap(
                        name.clone(),
                        FontId::proportional(13.0),
                        rgb(t.text_primary),
                    );
                    let (rect, resp) = ui.allocate_exact_size(
                        Vec2::new(galley.size().x + 62.0, 34.0),
                        Sense::click(),
                    );
                    ui.painter().rect_filled(rect, CornerRadius::same(17), rgb(t.bg_search));
                    let photo = self.member_avatar_state(ui.ctx(), jid, &name);
                    crate::widgets::paint_person_avatar_state(
                        ui.painter(),
                        Pos2::new(rect.left() + 17.0, rect.center().y),
                        13.0,
                        &name,
                        (crate::live::jid_id(jid) & 0xff) as u8,
                        photo,
                    );
                    ui.painter().galley(
                        Pos2::new(rect.left() + 36.0, rect.center().y - galley.size().y / 2.0),
                        galley,
                        rgb(t.text_primary),
                    );
                    crate::icons::draw(
                        ui.painter(),
                        crate::icons::Icon::X,
                        Pos2::new(rect.right() - 14.0, rect.center().y),
                        12.0,
                        rgb(t.text_secondary),
                        rgb(t.bg_search),
                    );
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        remove = Some(jid.clone());
                    }
                }
            });
            if let Some(jid) = remove {
                self.panels.updates.privacy_picker_draft.retain(|j| j != &jid);
            }
        }
        child.add_space(10.0);
    }

    /// The picker footer: the selected count at the
    /// left, the green confirm FAB at the right.
    /// Returns the confirm click.
    fn composer_picker_footer(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        t: core::theme::Tokens,
        footer_h: f32,
    ) -> bool {
        let mut done = false;
        // The footer: the selected count at the left, the
        // green confirm FAB at the right.
        let footer = egui::Rect::from_min_max(
            Pos2::new(screen.left() + 20.0, screen.bottom() - footer_h),
            Pos2::new(screen.right() - 20.0, screen.bottom() - 16.0),
        );
        ui.painter().text(
            Pos2::new(footer.left(), footer.center().y),
            Align2::LEFT_CENTER,
            crate::i18n::tf(
                "updates.selected_count",
                "count",
                &self.panels.updates.privacy_picker_draft.len().to_string(),
            ),
            FontId::proportional(14.0),
            rgb(t.text_secondary),
        );
        let center = Pos2::new(footer.right() - 28.0, footer.center().y);
        let rect = egui::Rect::from_center_size(center, Vec2::splat(56.0));
        let resp =
            ui.interact(rect, egui::Id::unique("status_composer_picker_done"), Sense::click());
        ui.painter().circle_filled(center, 28.0, rgb(t.accent));
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Check,
            center,
            crate::icons::SIZE_CONTROL,
            egui::Color32::WHITE,
            rgb(t.accent),
        );
        resp.on_hover_text(crate::i18n::t("common.done"));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            done = true;
        }
        done
    }
}

/// One emoji grid cell.
fn emoji_cell(ui: &mut egui::Ui, emoji: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(8),
            egui::Color32::from_rgba_unmultiplied(128, 128, 128, 40),
        );
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        emoji,
        FontId::proportional(24.0),
        egui::Color32::WHITE,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// One picker contact row: avatar, name, and the checkbox
/// at the right edge (the WA picker anatomy). Returns the
/// click.
fn picker_contact_row(
    app: &mut App,
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    jid: &str,
    name: &str,
    checked: bool,
) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(8), rgb(t.bg_panel_alt));
    }
    let photo = app.member_avatar_state(ui.ctx(), jid, name);
    crate::widgets::paint_person_avatar_state(
        ui.painter(),
        Pos2::new(rect.left() + 24.0, rect.center().y),
        20.0,
        name,
        (crate::live::jid_id(jid) & 0xff) as u8,
        photo,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 56.0, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(15.0),
        rgb(t.text_primary),
    );
    let bx = egui::Rect::from_center_size(
        Pos2::new(rect.right() - 20.0, rect.center().y),
        Vec2::splat(20.0),
    );
    if checked {
        ui.painter().rect_filled(bx, CornerRadius::same(4), rgb(t.accent));
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Check,
            bx.center(),
            13.0,
            egui::Color32::WHITE,
            rgb(t.accent),
        );
    } else {
        ui.painter().rect_stroke(
            bx,
            CornerRadius::same(4),
            egui::Stroke::new(1.5, rgb(t.text_faint)),
            egui::StrokeKind::Inside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

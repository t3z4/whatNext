//! Labels panel and label widgets:
//! the synced label set as a LEFT panel (the owner's
//! left-panel rule), the label editor, the checklist popup
//! the chat and message menus open, and the tag chips the
//! chat rows and message bubbles wear.
//!
//! Labels are account data synced through the backend; this
//! module only draws state and records intents. Every action
//! lands in `live::business` (optimistic apply with rollback
//! for saves and toggles, ack-gated deletes).

use crate::state::{App, LabelPickerTarget, Screen};
use crate::theme::{rgb, SP_1, SP_2, SP_2_5, SP_3};
use core::theme::Tokens;
use eframe::egui::{self, CornerRadius, FontId, Margin, Pos2, RichText, Sense, Vec2};

/// One label tag as the chat row paints it: the name and its
/// palette color.
#[derive(Clone)]
pub(crate) struct ChatTag {
    /// Label name.
    pub(crate) name: String,
    /// Palette color for the label's color index.
    pub(crate) color: core::theme::Rgb,
}

/// What one Labels panel row asked for this frame.
enum LabelRowAction {
    /// Filter the chat list by this label.
    Filter,
    /// Open the editor on this label.
    Edit,
    /// Ask to delete this label.
    Delete,
}

/// One Labels panel row: color dot, name, tagged-chat count,
/// and the kebab menu carrying Edit and Delete. The filter
/// click takes the row body left of the kebab rect, so
/// opening the menu never filters.
fn draw_label_row(
    ui: &mut egui::Ui,
    t: Tokens,
    label: &backend::LiveLabel,
    count: usize,
) -> Option<LabelRowAction> {
    let mut action = None;
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::hover());
    // The shared opaque step wash (this
    // row's color-dot geometry is its own;
    // its state wash is not).
    crate::widgets::paint_list_row_wash(
        ui,
        t,
        rect,
        &resp,
        ("label_row", label.id.as_str()),
        false,
    );
    let color = crate::live::label_color(label.color);
    ui.painter().circle_filled(Pos2::new(rect.left() + 14.0, rect.center().y), 7.0, rgb(color));
    ui.painter().text(
        Pos2::new(rect.left() + 32.0, rect.center().y - 9.0),
        egui::Align2::LEFT_CENTER,
        &label.name,
        crate::theme::medium(15.0),
        rgb(t.text_primary),
    );

    let count_text = if count == 1 { "1 chat".to_owned() } else { format!("{count} chats") };
    ui.painter().text(
        Pos2::new(rect.left() + 32.0, rect.center().y + 10.0),
        egui::Align2::LEFT_CENTER,
        count_text,
        FontId::proportional(12.0),
        rgb(t.text_faint),
    );
    // The row's kebab is a real button
    // carrying Edit and Delete (Delete in
    // danger color), the managed-group
    // row's construction: the filter click
    // takes the row body left of the kebab
    // rect, so opening the menu never
    // filters. A painted glyph with the
    // menu hidden on right-click was a
    // false affordance.
    let kebab_rect = egui::Rect::from_center_size(
        Pos2::new(rect.right() - 20.0, rect.center().y),
        Vec2::splat(36.0),
    );
    let kebab = ui
        .interact(
            kebab_rect,
            egui::Id::unique(("label_row_kebab", label.id.as_str())),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(crate::i18n::t("conversation.more_options"));
    crate::icons::draw(
        ui.painter(),
        crate::icons::Icon::MoreVert,
        kebab_rect.center(),
        crate::icons::SIZE_ROW,
        rgb(t.text_secondary),
        rgb(t.bg_panel),
    );
    egui::Popup::menu(&kebab)
        .frame(crate::theme::glass_panel_frame(t, crate::theme::RADIUS_PANEL))
        .width(208.0)
        .show(|ui| {
            if crate::widgets::menu_item_icon(
                ui,
                t,
                Some(crate::icons::Icon::Edit),
                &crate::i18n::t("labels.edit"),
                None,
            )
            .clicked()
            {
                action = Some(LabelRowAction::Edit);
                ui.close();
            }
            if crate::widgets::menu_item_danger(
                ui,
                t,
                crate::icons::Icon::Delete,
                &crate::i18n::t("common.delete"),
            )
            .clicked()
            {
                action = Some(LabelRowAction::Delete);
                ui.close();
            }
        });
    crate::anim::stock_popup_enter(
        ui.ctx(),
        egui::Popup::default_response_id(&kebab),
        kebab.rect.center(),
    );
    let body_rect = egui::Rect::from_min_max(rect.min, Pos2::new(kebab_rect.left(), rect.bottom()));
    if ui
        .interact(
            body_rect,
            egui::Id::unique(("label_row_body", label.id.as_str())),
            Sense::click(),
        )
        .clicked()
    {
        action = Some(LabelRowAction::Filter);
    }
    action
}

impl App {
    /// The tags for one chat, resolved through its JID: up to
    /// two, in label-name order, for the chat row's snippet
    /// line.
    pub(crate) fn chat_tags(&self, chat_id: u64) -> Vec<ChatTag> {
        let Some(jid) = self.live_jid(chat_id) else { return Vec::new() };
        let Some(ids) = self.panels.business.chat_labels.get(&jid) else { return Vec::new() };
        let mut tags: Vec<ChatTag> = self
            .panels
            .business
            .labels
            .iter()
            .filter(|l| ids.contains(&l.id))
            .map(|l| ChatTag { name: l.name.clone(), color: crate::live::label_color(l.color) })
            .collect();
        tags.sort_by(|a, b| a.name.cmp(&b.name));
        tags.truncate(2);
        tags
    }

    /// The tags for one message, resolved through its chat
    /// JID and protocol id, in label-name order, for the
    /// bubble's strip line.
    pub(crate) fn message_tags(&self, chat_id: u64, msg_id: u64) -> Vec<ChatTag> {
        let (Some(jid), Some(proto)) =
            (self.live_jid(chat_id), self.session.protocol_ids.get(&msg_id))
        else {
            return Vec::new();
        };
        let Some(ids) = self.panels.business.message_labels.get(&(jid, proto.clone())) else {
            return Vec::new();
        };
        let mut tags: Vec<ChatTag> = self
            .panels
            .business
            .labels
            .iter()
            .filter(|l| ids.contains(&l.id))
            .map(|l| ChatTag { name: l.name.clone(), color: crate::live::label_color(l.color) })
            .collect();
        tags.sort_by(|a, b| a.name.cmp(&b.name));
        tags
    }

    /// The Labels panel: header, the editor when open, and
    /// one row per label (color dot, name, tagged-chat count,
    /// kebab with Edit and Delete). A row click filters the
    /// chat list by that label.
    pub(crate) fn draw_labels_panel(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        let mut back = false;
        let mut new_label = false;
        let mut filter_by: Option<String> = None;
        let mut edit: Option<String> = None;
        let mut delete: Option<String> = None;
        let labels: Vec<backend::LiveLabel> = {
            let mut sorted = self.panels.business.labels.clone();
            sorted.sort_by(|a, b| a.name.cmp(&b.name));
            sorted
        };
        let counts: std::collections::HashMap<String, usize> = {
            let mut map: std::collections::HashMap<String, usize> =
                std::collections::HashMap::new();
            for set in self.panels.business.chat_labels.values() {
                for id in set {
                    *map.entry(id.clone()).or_default() += 1;
                }
            }
            map
        };
        let panel = self
            .list_panel(root)
            .frame(
                egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 8)),
            )
            .show(root, |ui| {
                // Header: the shared panel treatment, the destination title
                // at semibold 22, and the outline plus circle for a new
                // label. No panel kebab: its only row was that same New
                // label door, duplicating the plus beside it (A1-12). The
                // back chevron stays: Labels is a sub-page off the chat
                // list (in portrait a full-screen page with no bottom
                // bar), so its return door is real.
                ui.horizontal(|ui| {
                    if crate::widgets::icon_button(
                        ui,
                        t,
                        crate::icons::Icon::ChevronLeft,
                        28.0,
                        &crate::i18n::t("common.back"),
                        None,
                    )
                    .clicked()
                    {
                        back = true;
                    }
                    crate::widgets::panel_title(ui, t, &crate::i18n::t("labels.title"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::widgets::outline_plus_circle(
                            ui,
                            t,
                            "labels_header_plus",
                            &crate::i18n::t("labels.new"),
                        ) {
                            new_label = true;
                        }
                    });
                });
                ui.add_space(SP_2_5);
                if labels.is_empty() && self.panels.business.label_editor.is_none() {
                    crate::widgets::empty_state_composed(
                        ui,
                        t,
                        crate::icons::Icon::Label,
                        &crate::i18n::t("labels.empty"),
                        &crate::i18n::t("labels.empty_caption"),
                    );
                }
                if !labels.is_empty() || self.panels.business.label_editor.is_some() {
                    crate::widgets::show_scroll_area_at_panel_edge(
                        ui,
                        "labels_list",
                        egui::ScrollArea::vertical().auto_shrink([false, false]),
                        |ui| {
                            // The editor leads the scroll content, not the panel flow
                            // above the area: laid out above the area, its controls
                            // below the name field took clicks one row higher than
                            // their paint (measured at 26 px), while rows inside the
                            // area hit exactly. Inside the area the editor shares
                            // the rows' layout pass.
                            if self.panels.business.label_editor.is_some() {
                                self.draw_label_editor(ui, t);
                                ui.add_space(SP_3);
                            }
                            for label in &labels {
                                let count = counts.get(&label.id).copied().unwrap_or(0);
                                match draw_label_row(ui, t, label, count) {
                                    Some(LabelRowAction::Filter) => {
                                        filter_by = Some(label.id.clone())
                                    }
                                    Some(LabelRowAction::Edit) => edit = Some(label.id.clone()),
                                    Some(LabelRowAction::Delete) => delete = Some(label.id.clone()),
                                    None => {}
                                }
                            }
                        },
                    );
                }
            });
        crate::widgets::soft_right_edge(root, panel.response.rect, t);
        if back {
            self.shell.screen = Screen::Chats;
        }
        if new_label {
            self.panels.business.label_editor =
                Some(crate::state::LabelForm { id: None, name: String::new(), color: 5 });
            self.panels.business.label_editor_error = None;
        }
        if let Some(id) = edit {
            if let Some(label) = self.panels.business.labels.iter().find(|l| l.id == id) {
                self.panels.business.label_editor = Some(crate::state::LabelForm {
                    id: Some(label.id.clone()),
                    name: label.name.clone(),
                    color: label.color,
                });
                self.panels.business.label_editor_error = None;
            }
        }
        if let Some(id) = delete {
            self.request_delete_label(&id);
        }
        if let Some(id) = filter_by {
            self.panels.business.label_filter = Some(id);
            self.shell.screen = Screen::Chats;
            self.chatlist.filter = core::filter::ChatFilter::All;
        }
    }

    /// The label editor: name field, the twenty palette
    /// swatches, the inline failure, and Save/Cancel. One
    /// primary action (Save), per the design standard.
    fn draw_label_editor(&mut self, ui: &mut egui::Ui, t: Tokens) {
        let mut save = false;
        let mut cancel = false;
        egui::Frame::new()
            .fill(rgb(t.bg_panel_alt))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                let title =
                    if self.panels.business.label_editor.as_ref().is_some_and(|f| f.id.is_some()) {
                        crate::i18n::t("labels.edit")
                    } else {
                        crate::i18n::t("labels.new")
                    };
                ui.label(
                    RichText::new(title)
                        .font(crate::theme::medium(15.0))
                        .color(rgb(t.text_primary)),
                );
                ui.add_space(SP_2);
                if let Some(form) = &mut self.panels.business.label_editor {
                    // The field takes the frame's inner width
                    // as its total: the
                    // frame's margins are already outside
                    // available_width, so subtracting them
                    // again underfilled the field by 24.
                    crate::widgets::text_field(
                        ui,
                        t,
                        &mut form.name,
                        &crate::i18n::t("labels.name"),
                        ui.available_width(),
                    );
                    // Native caps the name at 100 characters
                    // (WAWeb `LABEL_NAME_MAX_LENGTH`, the
                    // editor field's maxLength).
                    if form.name.chars().count() > 100 {
                        form.name = form.name.chars().take(100).collect();
                    }
                }
                ui.add_space(SP_2);
                ui.label(
                    RichText::new(crate::i18n::t("labels.color"))
                        .size(12.0)
                        .color(rgb(t.text_secondary)),
                );
                ui.add_space(SP_1);
                let current = self.panels.business.label_editor.as_ref().map(|f| f.color);
                if let (Some(index), Some(form)) =
                    (draw_label_color_grid(ui, current), &mut self.panels.business.label_editor)
                {
                    form.color = index;
                }
                if let Some(error) = self.panels.business.label_editor_error.clone() {
                    ui.add_space(SP_1);
                    ui.label(RichText::new(&error).size(12.0).color(rgb(t.danger)));
                    if self.panels.business.label_editor_error_reportable {
                        self.draw_error_actions(ui, &error, None, "labels: label editor");
                    }
                }
                ui.add_space(SP_2);
                ui.horizontal(|ui| {
                    if crate::widgets::button(
                        ui,
                        t,
                        &crate::i18n::t("common.save"),
                        crate::widgets::Btn::Primary,
                    )
                    .clicked()
                    {
                        save = true;
                    }
                    if crate::widgets::button(
                        ui,
                        t,
                        &crate::i18n::t("common.cancel"),
                        crate::widgets::Btn::Secondary,
                    )
                    .clicked()
                    {
                        cancel = true;
                    }
                });
            });
        if save {
            self.submit_label_editor();
        }
        if cancel {
            self.panels.business.label_editor = None;
            self.panels.business.label_editor_error = None;
        }
    }

    /// The label checklist popup: one checkable row per
    /// label for the picker's target (a chat or a message).
    /// Toggles apply at once through the optimistic path;
    /// the popup stays open until closed.
    pub(crate) fn draw_label_picker(&mut self, ctx: &egui::Context) {
        let Some(target) = self.panels.business.label_picker else { return };
        let t = self.tokens();
        let (title_key, active_ids): (&str, std::collections::HashSet<String>) = match target {
            LabelPickerTarget::Chat(chat_id) => (
                "labels.on_chat",
                self.live_jid(chat_id)
                    .and_then(|jid| self.panels.business.chat_labels.get(&jid).cloned())
                    .unwrap_or_default(),
            ),
            LabelPickerTarget::Message(chat_id, msg_id) => (
                "labels.on_message",
                (|| {
                    let jid = self.live_jid(chat_id)?;
                    let proto = self.session.protocol_ids.get(&msg_id)?;
                    self.panels.business.message_labels.get(&(jid, proto.clone())).cloned()
                })()
                .unwrap_or_default(),
            ),
        };
        let labels: Vec<backend::LiveLabel> = {
            let mut sorted = self.panels.business.labels.clone();
            sorted.sort_by(|a, b| a.name.cmp(&b.name));
            sorted
        };
        // Dismissal is the menu pattern: a click on the dim
        // or Escape. There is no explicit Close button; the
        // toggles already applied, so nothing needs a
        // confirming exit.
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut toggles: Vec<(String, bool)> = Vec::new();
        egui::Area::new(egui::Id::unique("label_picker_dim"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::ZERO)
            .show(ctx, |ui| {
                let screen = ui.ctx().content_rect();
                let resp = ui.allocate_rect(screen, Sense::click());
                ui.painter().rect_filled(screen, 0.0, crate::theme::modal_dim(1.0));
                if resp.clicked() {
                    close = true;
                }
            });
        egui::Area::new(egui::Id::unique("label_picker"))
            .pivot(egui::Align2::CENTER_CENTER)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                crate::theme::popup_frame(t).show(ui, |ui| {
                    ui.set_width(260.0);
                    ui.label(
                        RichText::new(crate::i18n::t(title_key))
                            .font(crate::theme::medium(15.0))
                            .color(rgb(t.text_primary)),
                    );
                    ui.add_space(SP_2);
                    if labels.is_empty() {
                        ui.label(
                            RichText::new(crate::i18n::t("labels.empty"))
                                .size(12.0)
                                .color(rgb(t.text_secondary)),
                        );
                    }
                    for label in &labels {
                        let on = active_ids.contains(&label.id);
                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 34.0),
                            Sense::click(),
                        );
                        let hov = crate::anim::hover_factor(
                            ui,
                            ("label_picker_row", label.id.as_str()),
                            resp.hovered(),
                        );
                        if hov > 0.001 {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(crate::theme::RADIUS_MICRO),
                                crate::theme::glass_wash(t, t.bg_panel_alt, (hov * 115.0) as u8),
                            );
                        }
                        let press = crate::anim::press_factor(
                            ui,
                            ("label_picker_row", label.id.as_str()),
                            resp.is_pointer_button_down_on(),
                        );
                        if press > 0.001 {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(crate::theme::RADIUS_MICRO),
                                crate::theme::glass_wash(t, t.bg_panel_alt, (press * 170.0) as u8),
                            );
                        }
                        let color = crate::live::label_color(label.color);
                        ui.painter().circle_filled(
                            Pos2::new(rect.left() + 10.0, rect.center().y),
                            6.0,
                            rgb(color),
                        );
                        ui.painter().text(
                            Pos2::new(rect.left() + 26.0, rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            &label.name,
                            crate::theme::medium(15.0),
                            rgb(t.text_primary),
                        );
                        if on {
                            crate::icons::draw(
                                ui.painter(),
                                crate::icons::Icon::Check,
                                Pos2::new(rect.right() - 12.0, rect.center().y),
                                crate::icons::SIZE_ROW,
                                rgb(t.accent),
                                rgb(t.bg_panel),
                            );
                        }
                        if resp.clicked() {
                            toggles.push((label.id.clone(), !on));
                        }
                    }
                });
            });
        for (label_id, labeled) in toggles {
            match target {
                LabelPickerTarget::Chat(chat_id) => {
                    self.set_chat_label(&label_id, chat_id, labeled);
                }
                LabelPickerTarget::Message(chat_id, msg_id) => {
                    self.set_message_label(&label_id, chat_id, msg_id, labeled);
                }
            }
        }
        if close {
            self.panels.business.label_picker = None;
        }
    }
}

/// Paints one label tag chip at `x` on the line centred at
/// `line_y` and returns the x just past it, at the pill
/// family's Chip size: a soft fill stepped from the label
/// color over the row's panel, the color dot, and the name.
/// The label's identity color stays the tag's functional
/// difference from a count badge, but the dot and the name
/// paint in the contrast-stepped form of that color
/// (`core::theme::label_tag_color`), never the raw palette
/// color, whose contrast on the fill is unpinned. Shared by
/// the chat row and the bubble strip so tags read
/// identically everywhere.
pub(crate) fn paint_label_tag(
    painter: &egui::Painter,
    ui: &egui::Ui,
    x: f32,
    line_y: f32,
    tag: &ChatTag,
    t: Tokens,
) -> f32 {
    // Tag geometry: an inline tag is not the interactive
    // filter chip (32 px, 14 px text); it is a 20 px pill
    // with 12 px text that sits on a snippet line, so it
    // carries its own metrics: the padding per side, the
    // identity dot, a gap, and the name.
    const DOT_D: f32 = 8.0;
    const DOT_GAP: f32 = 6.0;
    const TAG_H: f32 = 20.0;
    const TAG_FONT: f32 = 12.0;
    const TAG_PAD_X: f32 = 8.0;
    let stepped = core::theme::label_tag_color(tag.color, t.bg_panel, t.text_primary);
    let font = FontId::proportional(TAG_FONT);
    let text_w = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(tag.name.clone(), font.clone(), rgb(stepped)).size().x);
    let w = TAG_PAD_X + DOT_D + DOT_GAP + text_w + TAG_PAD_X;
    let h = TAG_H;
    let rect = egui::Rect::from_min_size(Pos2::new(x, line_y - h / 2.0), Vec2::new(w, h));
    let fill = core::theme::mix(t.bg_panel, tag.color, 0.22);
    painter.rect_filled(rect, CornerRadius::same((rect.height() / 2.0).round() as u8), rgb(fill));
    painter.circle_filled(
        Pos2::new(x + TAG_PAD_X + DOT_D / 2.0, line_y),
        DOT_D / 2.0,
        rgb(stepped),
    );
    painter.text(
        Pos2::new(x + TAG_PAD_X + DOT_D + DOT_GAP, line_y),
        egui::Align2::LEFT_CENTER,
        &tag.name,
        font,
        rgb(stepped),
    );
    x + w
}

/// The editor's color grid in native geometry (WAWeb
/// `WAWebLabelColorPanel`): the twenty colors chunked five
/// to a row, each a 35 pt circle with 10 pt side margins
/// and 9 pt between rows; the chosen one wears a ring in
/// its own color. Returns the picked index.
fn draw_label_color_grid(ui: &mut egui::Ui, current: Option<i32>) -> Option<i32> {
    let mut picked = None;
    for row in 0..4 {
        ui.horizontal(|ui| {
            for col in 0..5 {
                let index = row * 5 + col;
                let color = crate::live::label_color(index);
                ui.add_space(10.0);
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(35.0), Sense::click());
                ui.painter().circle_filled(rect.center(), 17.5, rgb(color));
                if current == Some(index) {
                    ui.painter().circle_stroke(
                        rect.center(),
                        19.5,
                        egui::Stroke::new(2.0, rgb(color)),
                    );
                }
                ui.add_space(10.0);
                if resp.clicked() {
                    picked = Some(index);
                }
            }
        });
        ui.add_space(9.0);
    }
    picked
}

/// Native label-name validation (WAWeb
/// `WAWebLabelEditInput`): an empty name and a name another
/// label already carries (case-insensitive, the label's own
/// name excluded) are refused before any save leaves.
/// Returns the locale key for the inline error.
pub(crate) fn label_name_error(
    labels: &[backend::LiveLabel],
    draft_id: Option<&str>,
    name: &str,
) -> Option<&'static str> {
    if name.is_empty() {
        return Some("labels.name_required");
    }
    let duplicate = labels
        .iter()
        .any(|l| Some(l.id.as_str()) != draft_id && l.name.trim().eq_ignore_ascii_case(name));
    duplicate.then_some("labels.name_in_use")
}

#[cfg(test)]
mod tests {
    use super::label_name_error;

    fn a_label(id: &str, name: &str) -> backend::LiveLabel {
        backend::LiveLabel {
            id: id.into(),
            name: name.into(),
            color: 3,
            predefined_id: None,
            list_type: None,
        }
    }

    #[test]
    fn a_duplicate_label_name_is_refused_before_save() {
        let labels = [a_label("l1", "One")];
        assert_eq!(label_name_error(&labels, None, "one"), Some("labels.name_in_use"));
        assert_eq!(label_name_error(&labels, Some("l1"), "ONE"), None, "own name allowed");
        assert_eq!(label_name_error(&labels, None, ""), Some("labels.name_required"));
        assert_eq!(label_name_error(&labels, None, "Two"), None);
    }
}

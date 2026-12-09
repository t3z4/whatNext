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

use crate::empty_states::composed as empty;
use crate::icons::Icon;
use crate::state::{App, LabelPickerTarget, Screen};
use crate::theme::{rgb, SP_1, SP_2, SP_2_5};
use crate::tokens;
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

/// Labels in name order, case-folded: a list named in
/// lowercase sits with its letter, not after every
/// capitalized name. The raw name breaks fold ties so the
/// order stays stable across frames.
pub(crate) fn sort_labels_by_name(labels: &mut [backend::LiveLabel]) {
    labels.sort_by(|a, b| {
        a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.name.cmp(&b.name))
    });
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
    // The shared list-row anatomy (ROW_H with the title and
    // snippet lines at their shared offsets), not a bespoke
    // 52 pt row: every other two-line left-panel row stands
    // on this geometry.
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), crate::widgets::ROW_H),
        Sense::hover(),
    );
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
    // The dot wears its own tinted seat, the tag chip's fill
    // derivation, so the label's colour reads as its identity
    // at panel scale instead of a lone bead on the row.
    ui.painter().circle_filled(
        Pos2::new(rect.left() + crate::widgets::AVATAR_CX, rect.center().y),
        14.0,
        rgb(core::theme::mix(t.bg_panel, color, 0.22)),
    );
    ui.painter().circle_filled(
        Pos2::new(rect.left() + crate::widgets::AVATAR_CX, rect.center().y),
        7.0,
        rgb(color),
    );
    // The name ellipsizes before the kebab slot: a long
    // label name otherwise paints under the kebab.
    let name_budget = (rect.right() - 44.0 - (rect.left() + crate::widgets::TEXT_X)).max(0.0);
    let shown_name = crate::widgets::ellipsize(
        ui,
        &label.name,
        crate::theme::medium(tokens::rows::TITLE_SIZE),
        name_budget,
    );
    ui.painter().text(
        Pos2::new(rect.left() + crate::widgets::TEXT_X, rect.top() + crate::widgets::TITLE_DY),
        egui::Align2::LEFT_CENTER,
        core::bidi::display(&shown_name),
        crate::theme::medium(tokens::rows::TITLE_SIZE),
        rgb(t.text_primary),
    );

    let count_text = if count == 1 {
        crate::i18n::t("labels.chat_count_one")
    } else {
        crate::i18n::tf("labels.chat_count_many", "count", &count.to_string())
    };
    ui.painter().text(
        Pos2::new(rect.left() + crate::widgets::TEXT_X, rect.top() + crate::widgets::SNIPPET_DY),
        egui::Align2::LEFT_CENTER,
        count_text.clone(),
        FontId::proportional(tokens::TEXT_CAPTION),
        rgb(t.text_secondary),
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
    let kebab_label = format!("{}, {}", crate::i18n::t("conversation.more_options"), label.name);
    kebab.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, kebab_label.clone()));
    // The kebab answers the pointer like the shared icon
    // button (hover wash disc, press step, focus ring); a
    // painted glyph with no wash read as decoration.
    let kebab_hov =
        crate::anim::hover_factor(ui, ("label_row_kebab", label.id.as_str()), kebab.hovered());
    let kebab_press = crate::anim::press_factor(
        ui,
        ("label_row_kebab", label.id.as_str()),
        kebab.is_pointer_button_down_on(),
    );
    if kebab_press > 0.001 {
        ui.painter().circle_filled(
            kebab_rect.center(),
            18.0,
            rgb(core::theme::mix(
                t.bg_panel_alt,
                core::theme::pressed_step(t.bg_panel_alt),
                kebab_press,
            )),
        );
    } else if kebab_hov > 0.001 {
        ui.painter().circle_filled(
            kebab_rect.center(),
            18.0,
            rgb(core::theme::mix(t.bg_panel, t.bg_panel_alt, kebab_hov)),
        );
    }
    if kebab.has_focus() {
        ui.painter().circle_stroke(
            kebab_rect.center(),
            17.25,
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
        );
    }
    crate::icons::draw(
        ui.painter(),
        crate::icons::Icon::MoreVert,
        kebab_rect.center(),
        crate::icons::SIZE_ROW,
        rgb(t.text_secondary),
        rgb(t.bg_panel),
    );
    crate::widgets::stock_menu_popup(
        &kebab,
        t,
        Some(208.0),
        crate::widgets::StockMenuFrame::Menu,
        |ui| {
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
        },
    );
    let body_rect = egui::Rect::from_min_max(rect.min, Pos2::new(kebab_rect.left(), rect.bottom()));
    let body = ui.interact(
        body_rect,
        egui::Id::unique(("label_row_body", label.id.as_str())),
        Sense::click(),
    );
    let body_label = format!("{}, {}", label.name, count_text);
    body.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, body_label.clone()));
    let body = if shown_name != label.name { body.on_hover_text(&label.name) } else { body };
    if shown_name != label.name && body.has_focus() {
        egui::Tooltip::for_widget(&body).show(|ui| {
            ui.label(&label.name);
        });
    }
    if body.has_focus() {
        crate::widgets::paint_row_focus_ring(ui, t, body_rect);
    }
    if body.clicked() {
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
        tags.sort_by(|a, b| {
            a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.name.cmp(&b.name))
        });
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
        tags.sort_by(|a, b| {
            a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.name.cmp(&b.name))
        });
        tags
    }

    /// The Labels panel: header and one row per label (color
    /// dot, name, tagged-chat count, kebab with Edit and
    /// Delete). A row click filters the chat list by that
    /// label, the native tap-a-label-to-filter door. The
    /// editor is its own page drilled into this panel (the
    /// WAWeb label-edit drawer), never an inline card above
    /// the rows.
    pub(crate) fn draw_labels_panel(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        let mut back = false;
        let mut new_label = false;
        let mut filter_by: Option<String> = None;
        let mut edit: Option<String> = None;
        let mut delete: Option<String> = None;
        let labels: Vec<backend::LiveLabel> = {
            let mut sorted = self.panels.business.labels.clone();
            sort_labels_by_name(&mut sorted);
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
                // bar), so its return door is real. With the editor open
                // the panel is the editor page: its title is New/Edit
                // label, back closes the editor, and there is no plus.
                let editor_open = self.panels.business.label_editor.is_some();
                let editor_title =
                    if self.panels.business.label_editor.as_ref().is_some_and(|f| f.id.is_some()) {
                        "labels.edit"
                    } else {
                        "labels.new"
                    };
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
                    let title_key = if editor_open { editor_title } else { "labels.title" };
                    crate::widgets::panel_title(ui, t, &crate::i18n::t(title_key));
                    if !editor_open {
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
                    }
                });
                ui.add_space(SP_2_5);
                if editor_open {
                    crate::widgets::show_scroll_area_at_panel_edge(
                        ui,
                        "label_editor_page",
                        egui::ScrollArea::vertical().auto_shrink([false, false]),
                        |ui| {
                            self.draw_label_editor(ui, t);
                        },
                    );
                } else if labels.is_empty() {
                    empty(ui, t, Icon::Label, "labels.empty", "labels.empty_caption");
                } else {
                    crate::widgets::show_scroll_area_at_panel_edge(
                        ui,
                        "labels_list",
                        egui::ScrollArea::vertical().auto_shrink([false, false]),
                        |ui| {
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
            if self.panels.business.label_editor.is_some() {
                self.panels.business.label_editor = None;
                self.panels.business.label_editor_error = None;
            } else {
                self.shell.screen = Screen::Chats;
            }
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
        // The editor page body: no card frame and no repeated
        // title, the panel header above carries New/Edit label
        // and the back door. The twenty swatches are the
        // native palette itself (WAWeb `WAWebLabelColorPanel`),
        // not a house palette.
        let mut save = false;
        let mut cancel = false;
        if let Some(form) = &mut self.panels.business.label_editor {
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
                .size(tokens::TEXT_CAPTION)
                .color(rgb(t.text_secondary)),
        );
        ui.add_space(SP_1);
        let current = self.panels.business.label_editor.as_ref().map(|f| f.color);
        if let (Some(index), Some(form)) =
            (draw_label_color_grid(ui, t, current), &mut self.panels.business.label_editor)
        {
            form.color = index;
        }
        if let Some(error) = self.panels.business.label_editor_error.clone() {
            ui.add_space(SP_1);
            ui.label(RichText::new(&error).size(tokens::TEXT_CAPTION).color(rgb(t.danger)));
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
        if save {
            self.submit_label_editor();
        }
        if cancel {
            self.panels.business.label_editor = None;
            self.panels.business.label_editor_error = None;
        }
    }

    /// The label checklist menu: one checkable row per
    /// label for the picker's target (a chat or a message),
    /// hanging from the menu row that opened it through the
    /// shared menu shell. No centered modal, no dim, no
    /// invented title: the WAWeb label dropdown is a menu.
    /// Toggles apply at once through the optimistic path;
    /// the menu stays open until an outside click or Escape
    /// dismisses it, so nothing needs a confirming exit.
    pub(crate) fn draw_label_picker(&mut self, ctx: &egui::Context) {
        let Some(target) = self.panels.business.label_picker else {
            self.panels.business.label_picker_anchor = None;
            // Reset the entrance phase while closed, so the
            // next open morphs in instead of inheriting the
            // settled run of the last one.
            let _ = crate::anim::popup_phase(ctx, "label_picker", false);
            return;
        };
        let t = self.tokens();
        let active_ids: std::collections::HashSet<String> = match target {
            LabelPickerTarget::Chat(chat_id) => self
                .live_jid(chat_id)
                .and_then(|jid| self.panels.business.chat_labels.get(&jid).cloned())
                .unwrap_or_default(),
            LabelPickerTarget::Message(chat_id, msg_id) => (|| {
                let jid = self.live_jid(chat_id)?;
                let proto = self.session.protocol_ids.get(&msg_id)?;
                self.panels.business.message_labels.get(&(jid, proto.clone())).cloned()
            })()
            .unwrap_or_default(),
        };
        let labels: Vec<backend::LiveLabel> = {
            let mut sorted = self.panels.business.labels.clone();
            sort_labels_by_name(&mut sorted);
            sorted
        };
        // The anchor is the pointer position on the first
        // frame: the click on the Labels menu row that opened
        // this menu. A programmatic open with no pointer
        // falls back to the screen centre for that frame.
        let anchor = *self.panels.business.label_picker_anchor.get_or_insert_with(|| {
            let pos = ctx
                .input(|i| i.pointer.interact_pos().or_else(|| i.pointer.latest_pos()))
                .unwrap_or_else(|| ctx.content_rect().center());
            (pos.x, pos.y)
        });
        let Some(phase) = crate::anim::popup_phase(ctx, "label_picker", true) else {
            return;
        };
        // Clamp the menu inside the screen: width in the
        // native menu range, height from the shared menu row.
        let screen = ctx.content_rect();
        // Both dimensions yield to the window: a raised
        // render scale can leave fewer points than the
        // 240 pt menu or a long label list needs, and the
        // rows scroll inside the capped height instead of
        // running off the bottom edge.
        let menu_w = 240.0_f32.min((screen.width() - 40.0).max(0.0));
        let menu_h = (if labels.is_empty() {
            200.0
        } else {
            labels.len() as f32 * crate::widgets::MENU_DISC_ROW_H + 20.0
        })
        .min((screen.height() - 16.0).max(0.0));
        let pos = Pos2::new(
            anchor.0.min(screen.right() - menu_w - 32.0).max(screen.left() + 8.0),
            anchor.1.min(screen.bottom() - menu_h - 8.0).max(screen.top() + 8.0),
        );
        let mut toggles: Vec<(String, bool)> = Vec::new();
        let ((), shown) = crate::widgets::menu_popup(
            ctx,
            t,
            "label_picker",
            phase,
            false,
            crate::widgets::MenuAnchor::At(pos),
            pos,
            crate::widgets::MenuDismiss::Catcher,
            |ui| {
                ui.set_width(menu_w);
                crate::widgets::show_scroll_area(
                    ui,
                    "label_picker_rows",
                    egui::ScrollArea::vertical()
                        .max_height((menu_h - 20.0).max(0.0))
                        .auto_shrink([false, true]),
                    |ui| {
                        if labels.is_empty() {
                            crate::empty_states::inline(
                                ui,
                                t,
                                crate::empty_states::Pictogram::Label,
                                &crate::i18n::t("labels.empty"),
                            );
                        }
                        for label in &labels {
                            if label_picker_row(ui, t, label, &active_ids) {
                                toggles.push((label.id.clone(), !active_ids.contains(&label.id)));
                            }
                        }
                    },
                );
            },
        );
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
        if shown.dismissed {
            self.panels.business.label_picker = None;
            self.panels.business.label_picker_anchor = None;
        }
    }
}

/// One label picker row; returns whether it was clicked.
/// The context menu's 41 pt row: dot seat at the icon centre,
/// name at the label inset in regular 14 pt, check at the
/// right edge. The old 32 pt row squeezed a medium 15 pt name
/// beside a 6 pt dot and let long names paint under the
/// check.
fn label_picker_row(
    ui: &mut egui::Ui,
    t: Tokens,
    label: &backend::LiveLabel,
    active_ids: &std::collections::HashSet<String>,
) -> bool {
    let on = active_ids.contains(&label.id);
    // The context menu's 41 pt row: dot seat at
    // the icon centre, name at the label inset
    // in regular 14 pt, check at the right
    // edge. The old 32 pt row squeezed a
    // medium 15 pt name beside a 6 pt dot and
    // let long names paint under the check.
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), crate::widgets::MENU_DISC_ROW_H),
        Sense::click(),
    );
    let hov =
        crate::anim::hover_factor(ui, ("label_picker_row", label.id.as_str()), resp.hovered());
    let press = crate::anim::press_factor(
        ui,
        ("label_picker_row", label.id.as_str()),
        resp.is_pointer_button_down_on(),
    );
    if hov > 0.001 || press > 0.001 {
        let fill = crate::widgets::wash_fill(
            t.bg_panel,
            t.bg_panel_alt,
            core::theme::pressed_step(t.bg_panel_alt),
            hov,
            press,
        );
        ui.painter().rect_filled(rect, CornerRadius::same(t.radius.micro), rgb(fill));
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(0.75),
            CornerRadius::same(t.radius.micro),
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    let color = crate::live::label_color(label.color);
    let dot = Pos2::new(rect.left() + 18.0, rect.center().y);
    ui.painter().circle_filled(dot, 12.0, rgb(core::theme::mix(t.bg_panel, color, 0.22)));
    ui.painter().circle_filled(dot, 6.0, rgb(color));
    // Truncating galley: the name ends before
    // the check's seat, never under it.
    let mut job = egui::text::LayoutJob::single_section(
        label.name.clone(),
        egui::TextFormat {
            font_id: FontId::proportional(tokens::TEXT_BODY2),
            color: rgb(t.text_primary),
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::from_wrap_mode_and_width(
        egui::TextWrapMode::Truncate,
        (rect.width() - 40.0 - 32.0).max(0.0),
    );
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        Pos2::new(rect.left() + 40.0, rect.center().y - galley.size().y / 2.0),
        galley,
        rgb(t.text_primary),
    );
    // The check springs in and out on toggle
    // (the switch spring), so the state change
    // the click just made is the thing that
    // moves, instead of a glyph popping.
    let check_p = crate::anim::switch_factor(ui, ("label_picker_check", label.id.as_str()), on);
    if check_p > 0.001 {
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Check,
            Pos2::new(rect.right() - 16.0, rect.center().y),
            crate::icons::SIZE_ROW * (0.6 + 0.4 * check_p),
            rgb(t.accent),
            rgb(t.bg_panel),
        );
    }
    let row_label = label.name.clone();
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, row_label.clone())
    });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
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
fn draw_label_color_grid(ui: &mut egui::Ui, t: Tokens, current: Option<i32>) -> Option<i32> {
    let mut picked = None;
    for row in 0..4 {
        ui.horizontal(|ui| {
            for col in 0..5 {
                let index = row * 5 + col;
                let color = crate::live::label_color(index);
                ui.add_space(10.0);
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(35.0), Sense::click());
                // The swatch answers the pointer: a hover ring
                // in its own colour, a press dip, and the
                // chosen ring springs in with a check at the
                // centre, so the pick reads at a glance and
                // not only as a thin outline. The bare circles
                // gave no sign they were controls.
                let hov = crate::anim::hover_factor(ui, ("label_swatch", index), resp.hovered());
                let press = crate::anim::press_scale_factor(
                    ui,
                    ("label_swatch", index),
                    resp.is_pointer_button_down_on(),
                );
                let chosen = crate::anim::selection_factor(
                    ui,
                    ("label_swatch_chosen", index),
                    current == Some(index),
                );
                if hov > 0.001 && current != Some(index) {
                    ui.painter().circle_stroke(
                        rect.center(),
                        19.5,
                        egui::Stroke::new(
                            2.0,
                            egui::Color32::from_rgba_unmultiplied(
                                color.0,
                                color.1,
                                color.2,
                                (160.0 * hov) as u8,
                            ),
                        ),
                    );
                }
                ui.painter().circle_filled(rect.center(), 17.5 * (1.0 - 0.08 * press), rgb(color));
                if chosen > 0.001 {
                    ui.painter().circle_stroke(
                        rect.center(),
                        17.5 + 2.0 * chosen.clamp(0.0, 1.0),
                        egui::Stroke::new(2.0, rgb(color)),
                    );
                    crate::icons::draw(
                        ui.painter(),
                        crate::icons::Icon::Check,
                        rect.center(),
                        16.0 * chosen.clamp(0.0, 1.0),
                        egui::Color32::WHITE,
                        rgb(color),
                    );
                }
                if resp.has_focus() {
                    ui.painter().circle_stroke(
                        rect.center(),
                        20.25,
                        egui::Stroke::new(1.5_f32, rgb(t.accent)),
                    );
                }
                ui.add_space(10.0);
                let label =
                    crate::i18n::tf("labels.color_number", "number", &(index + 1).to_string());
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::RadioButton,
                        true,
                        current == Some(index),
                        label.clone(),
                    )
                });
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(label)
                    .clicked()
                {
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
    if name.trim().is_empty() {
        return Some("labels.name_required");
    }
    let folded = name.trim().to_lowercase();
    let duplicate = labels
        .iter()
        .any(|l| Some(l.id.as_str()) != draft_id && l.name.trim().to_lowercase() == folded);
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
        assert_eq!(label_name_error(&labels, None, "   "), Some("labels.name_required"));
        let accented = [a_label("l2", "École")];
        assert_eq!(
            label_name_error(&accented, None, "école"),
            Some("labels.name_in_use"),
            "the duplicate fold is Unicode, not ASCII only"
        );
    }
}

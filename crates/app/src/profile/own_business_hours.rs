//! The own business opening-hours editor, split from
//! `own_business` under the module fences: one row per
//! day with the native mode picker and the shared time
//! fields.

use super::own_business::{day_label, mode_label, DAY_MODES, INPUT_H};
use crate::icons::Icon;
use crate::state::OwnBusinessForm;
use crate::theme::{rgb, SP_1, SP_2};
use crate::tokens::TEXT_BODY2;
use core::theme::Tokens;
use eframe::egui::{self, RichText};

/// The hours editor: one row per day (Sunday first),
/// sized to the panel column it sits in: the day name
/// and the mode picker share the first line inside the
/// available width, and a specific-hours day puts its
/// open and close boxes on the line under it, split
/// across the same width. Nothing is fixed wider than
/// the column, so the close box never clips. Returns
/// whether the field should save in place now: a mode
/// settled on anything but specific hours, or a time
/// box losing focus to outside the row.
pub(super) fn hours_editor(ui: &mut egui::Ui, t: Tokens, form: &mut OwnBusinessForm) -> bool {
    let mut commit = false;
    let mut order: Vec<usize> = (0..form.days.len()).collect();
    order.sort_by_key(|&i| match form.days[i].day.as_str() {
        "sun" => 0,
        "mon" => 1,
        "tue" => 2,
        "wed" => 3,
        "thu" => 4,
        "fri" => 5,
        "sat" => 6,
        _ => 7,
    });
    for index in order {
        let day = &mut form.days[index];
        let avail = ui.available_width();
        let day_w = (avail * 0.34).clamp(64.0, 92.0);
        let mode_w = (avail - day_w - SP_2).clamp(96.0, 168.0);
        ui.horizontal(|ui| {
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(day_w, INPUT_H), egui::Sense::hover());
            ui.painter().text(
                egui::pos2(rect.left(), rect.center().y),
                egui::Align2::LEFT_CENTER,
                day_label(&day.day),
                egui::FontId::proportional(TEXT_BODY2),
                rgb(t.text_primary),
            );
            commit |= day_mode_picker(ui, t, &day.day.clone(), &mut day.mode, mode_w);
        });
        if day.mode == "specific_hours" {
            ui.add_space(SP_1);
            let time_w = ((avail - SP_2 - 14.0) / 2.0).clamp(56.0, 120.0);
            let mut focus_left = false;
            let mut focus_held = false;
            ui.horizontal(|ui| {
                // The shared recessed field, the same box
                // every other editor in this panel wears; a
                // bare TextEdit kept the stock outline.
                let open = crate::widgets::text_field(ui, t, &mut day.open, "09:00", time_w);
                ui.label(RichText::new("-").size(TEXT_BODY2).color(rgb(t.text_secondary)));
                let close = crate::widgets::text_field(ui, t, &mut day.close, "17:00", time_w);
                focus_left = open.lost_focus() || close.lost_focus();
                focus_held = open.has_focus() || close.has_focus();
            });
            if focus_left && !focus_held {
                commit = true;
            }
        }
        ui.add_space(SP_1);
    }
    commit
}

/// The native mode picker for one day: a recessed field
/// with the mode label and a chevron, opening the shared
/// menu whose rows carry the check on the standing mode.
/// The stock egui combo box wore the toolkit frame and
/// its own popup rows. Returns whether the settled mode
/// should save in place now.
fn day_mode_picker(
    ui: &mut egui::Ui,
    t: Tokens,
    day_key: &str,
    mode: &mut String,
    mode_w: f32,
) -> bool {
    // The native mode picker: a recessed field with
    // the mode label and a chevron, opening the
    // shared menu whose rows carry the check on the
    // standing mode. The stock egui combo box wore
    // the toolkit frame and its own popup rows.
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(mode_w, INPUT_H), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, mode_label(mode)));
    let hov = crate::anim::hover_factor(
        ui,
        ("own_business_day_mode", day_key.to_owned()),
        resp.hovered(),
    );
    ui.painter().rect_filled(
        rect,
        egui::CornerRadius::same(t.radius.small),
        rgb(core::theme::mix(t.bg_search, t.bg_panel_alt, hov)),
    );
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(t.radius.small),
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().text(
        egui::pos2(rect.left() + SP_2, rect.center().y),
        egui::Align2::LEFT_CENTER,
        mode_label(mode),
        egui::FontId::proportional(TEXT_BODY2),
        rgb(t.text_primary),
    );
    crate::icons::draw(
        ui.painter(),
        Icon::ChevronDown,
        egui::pos2(rect.right() - 16.0, rect.center().y),
        16.0,
        rgb(t.text_secondary),
        rgb(t.bg_search),
    );
    let mut picked_mode: Option<String> = None;
    crate::widgets::stock_menu_popup(
        &resp,
        t,
        Some(mode_w),
        crate::widgets::StockMenuFrame::Menu,
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for mode_name in DAY_MODES {
                let selected = mode.as_str() == mode_name;
                if crate::widgets::menu_item_icon(
                    ui,
                    t,
                    selected.then_some(Icon::Check),
                    &mode_label(mode_name),
                    None,
                )
                .clicked()
                {
                    picked_mode = Some((*mode_name).to_owned());
                    ui.close();
                }
            }
            if !DAY_MODES.contains(&mode.as_str()) {
                let current = mode.clone();
                if crate::widgets::menu_item_icon(ui, t, Some(Icon::Check), &current, None)
                    .clicked()
                {
                    picked_mode = Some(current);
                    ui.close();
                }
            }
        },
    );
    let mut commit = false;
    if let Some(picked) = picked_mode {
        *mode = picked;
        if mode.as_str() != "specific_hours" {
            commit = true;
        }
    }
    commit
}

//! The settings panel's menu row, split from the settings
//! module so that file stays under its fence ceiling.

use super::SettingsPanelRow;
use crate::theme::rgb;
use eframe::egui::{self, CornerRadius, FontId, Pos2, Sense, Vec2};

/// One row of the settings panel: its icon, its title and
/// subtitle on the native two-line rhythm, and the update
/// dot on the Help row while an update waits. Selected is
/// the steady panel-alt fill; hover and press are the eased
/// washes, so the row under the pointer never reads as the
/// selected one.
pub(super) fn settings_panel_row(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    row: &SettingsPanelRow,
    selected: bool,
    update_dot: bool,
) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::click());
    crate::widgets::list_nav_register(ui, &response);
    if response.has_focus() {
        // Keyboard focus reads apart from the selected
        // row's fill: the shared accent ring inside the row.
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(t.radius.small),
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    if selected {
        // The search rung, not panel-alt: panel-alt is
        // white on the white light panel, so the selected
        // row vanished in light. bg_search is the raised
        // rung in both schemes.
        ui.painter().rect_filled(rect, CornerRadius::same(t.radius.small), rgb(t.bg_search));
    } else {
        let hov = crate::anim::hover_factor(ui, ("settings_panel_row", row.id), response.hovered());
        if hov > 0.001 {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(t.radius.small),
                crate::theme::glass_wash(t, t.bg_search, (hov * 115.0) as u8),
            );
        }
        let press = crate::anim::press_factor(
            ui,
            ("settings_panel_row", row.id),
            response.is_pointer_button_down_on(),
        );
        if press > 0.001 {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(t.radius.small),
                crate::theme::glass_wash(t, t.bg_search, (press * 170.0) as u8),
            );
        }
    }
    crate::icons::draw(
        ui.painter(),
        row.icon,
        Pos2::new(rect.left() + 22.0, rect.center().y),
        crate::icons::SIZE_MENU,
        rgb(t.text_secondary),
        rgb(t.bg_panel),
    );
    let text_x = rect.left() + 52.0;
    let budget = (rect.right() - text_x - 8.0).max(0.0);
    let title = crate::widgets::ellipsize(
        ui,
        &crate::i18n::t(row.title_key),
        FontId::proportional(16.0),
        budget,
    );
    ui.painter().text(
        Pos2::new(text_x, rect.center().y - 11.0),
        egui::Align2::LEFT_CENTER,
        title,
        FontId::proportional(16.0),
        rgb(t.text_primary),
    );
    let sub = crate::widgets::ellipsize(
        ui,
        &crate::i18n::t(row.sub_key),
        FontId::proportional(13.0),
        budget,
    );
    ui.painter().text(
        Pos2::new(text_x, rect.center().y + 12.0),
        egui::Align2::LEFT_CENTER,
        sub,
        FontId::proportional(13.0),
        rgb(t.text_secondary),
    );
    let label = format!("{}, {}", crate::i18n::t(row.title_key), crate::i18n::t(row.sub_key));
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, selected, label.clone())
    });
    if update_dot {
        ui.painter().circle_filled(
            Pos2::new(rect.right() - 14.0, rect.center().y),
            4.0,
            rgb(t.accent),
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}


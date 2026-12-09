//! The status composer sheets' free helpers; the sheet
//! methods live on `App` in `panels/status.rs`. The emoji picker (search
//! plus category tabs), the Status privacy sheet the
//! audience pill opens (radio audiences plus the Instagram
//! story toggle), and that sheet's contact picker (selected
//! chips, checkbox rows, footer with the green confirm
//! FAB). Split from `status_composer.rs`, which holds the
//! stage itself; every write here goes through the same
//! setters the panel privacy page uses.

use crate::state::App;
use crate::theme::rgb;
use eframe::egui::{self, Align2, CornerRadius, FontId, Pos2, Sense, Vec2};

/// One emoji grid cell.
pub(crate) fn emoji_cell(ui: &mut egui::Ui, t: core::theme::Tokens, emoji: &str) -> bool {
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
        rgb(t.text_primary),
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, emoji.to_owned())
    });
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(0.75),
            CornerRadius::same(8),
            egui::Stroke::new(1.5, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    resp.widget_info(|| {
        let mut info =
            egui::WidgetInfo::labeled(egui::Role::CheckBox, true, name.to_owned());
        info.selected = Some(checked);
        info
    });
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(0.75),
            CornerRadius::same(8),
            egui::Stroke::new(1.5, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// One picker contact row: avatar, name, and the checkbox
/// at the right edge (the WA picker anatomy). Returns the
/// click.
pub(crate) fn picker_contact_row(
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
        crate::widgets::ellipsize(
            ui,
            name,
            FontId::proportional(15.0),
            (rect.right() - 44.0 - (rect.left() + 56.0)).max(0.0),
        ),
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
    resp.widget_info(|| {
        let mut info =
            egui::WidgetInfo::labeled(egui::Role::CheckBox, true, name.to_owned());
        info.selected = Some(checked);
        info
    });
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(0.75),
            CornerRadius::same(8),
            egui::Stroke::new(1.5, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

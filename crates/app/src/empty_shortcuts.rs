//! Empty-state shortcut controls: the Chats/Status circles
//! and the Calls tiles. Split out of `empty_states` under
//! the module fences.

use crate::theme::rgb;
use crate::tokens::empty::TILE_RADIUS;
use core::theme::{Rgb, Tokens};
use eframe::egui::{self, Align2, FontId, Pos2, Sense, Vec2};

/// One shortcut circle: a filled disc on the top ladder rung
/// (`bg_search`) with its glyph, and its label centred under it.
/// Returns true on click.
pub(crate) fn shortcut_circle(
    ui: &mut egui::Ui,
    t: Tokens,
    id: &str,
    icon: crate::icons::Icon,
    label: &str,
    center_x: f32,
    top: f32,
) -> bool {
    const D: f32 = 56.0;
    let rect = egui::Rect::from_min_size(Pos2::new(center_x - D / 2.0, top), Vec2::splat(D));
    let resp = ui.interact(rect, egui::Id::unique(("empty_circle", id)), Sense::click());
    let hov = crate::anim::hover_factor(ui, ("empty_circle_hov", id), resp.hovered());
    let fill = rgb(core::theme::mix(t.bg_search, t.text_primary, 0.07 * hov));
    ui.painter().circle_filled(rect.center(), D / 2.0, fill);
    crate::icons::draw(ui.painter(), icon, rect.center(), 24.0, rgb(t.text_primary), fill);
    ui.painter().text(
        Pos2::new(center_x, top + D + 14.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.5),
        rgb(t.text_primary),
    );
    let circle_label = label.to_owned();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, circle_label.clone()));
    if resp.has_focus() {
        ui.painter().circle_stroke(
            rect.center(),
            D / 2.0 - 0.75,
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// One Calls tile: a large square on a tile rung, its glyph
/// centred inside, and its label outside and below it in
/// secondary grey, the native construction (S10). The first
/// tile rests on `bg_tile` (#262828); the second and third
/// rest one step higher on `bg_tile_alt` (#343636), the two
/// fills S10 measures. Returns true on click.
/// What one Calls tile shows and the rung it rests on.
pub(crate) struct TileSpec<'a> {
    pub(crate) id: &'a str,
    pub(crate) icon: crate::icons::Icon,
    pub(crate) label: &'a str,
    pub(crate) rung: Rgb,
}

pub(crate) fn shortcut_tile(
    ui: &mut egui::Ui,
    t: Tokens,
    spec: TileSpec<'_>,
    left: f32,
    top: f32,
) -> bool {
    const W: f32 = 120.0;
    const H: f32 = 120.0;
    let rect = egui::Rect::from_min_size(Pos2::new(left, top), Vec2::new(W, H));
    let resp = ui.interact(rect, egui::Id::unique(("empty_tile", spec.id)), Sense::click());
    let hov = crate::anim::hover_factor(ui, ("empty_tile_hov", spec.id), resp.hovered());
    let fill = rgb(core::theme::mix(spec.rung, t.text_primary, 0.07 * hov));
    ui.painter().rect_filled(rect, egui::CornerRadius::same(TILE_RADIUS), fill);
    crate::icons::draw(ui.painter(), spec.icon, rect.center(), 26.0, rgb(t.text_primary), fill);
    ui.painter().text(
        Pos2::new(rect.center().x, top + H + 25.0),
        Align2::CENTER_CENTER,
        spec.label,
        FontId::proportional(12.5),
        rgb(t.text_secondary),
    );
    let tile_label = spec.label.to_owned();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tile_label.clone()));
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(TILE_RADIUS),
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

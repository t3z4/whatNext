//! Shared popup helpers for the rich-message surfaces,
//! split from rich_ui/mod.rs.

use super::*;

/// Runs a picker tile add with per-state fills: a resting
/// panel-alt fill, one hover step and one pressed step, the
/// same derivation the shared chip uses. The stock tile
/// buttons otherwise gave no pointer feedback at all.
/// Every state also carries a readable edge at the tile's
/// own 12 pt radius: the resting hairline is the border
/// rung stepped toward the faint ink (the plain border
/// vanishes against the panel-alt fill, so a pale sticker
/// read as borderless), and hover, press and keyboard
/// focus (egui styles a focused button with the hovered
/// visuals) take the accent ring.
///
/// The fills are set on the caller's own Ui and restored
/// afterwards, never in a child scope: a scope is a child
/// Ui, and a wrapping row's placer cannot know a child
/// Ui's size before placing it, so its wrap check never
/// fires for one. Through a scope every tile landed on a
/// single row, the row's minimum width grew to the whole
/// unwrapped line, and the picker panel (whose scroll
/// area follows its content) stretched to fit it, clean
/// across the window on a long sticker row. Setting the
/// fills on the row's own Ui for the duration of the add
/// keeps each tile a direct, pre-sized child of the row,
/// so wrapping works and the panel keeps its bounds.
pub(super) fn tile_add<R>(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let saved = ui.visuals().widgets.clone();
    {
        let v = ui.visuals_mut();
        let edge = rgb(core::theme::mix(t.border, t.text_faint, 0.45));
        v.widgets.inactive.bg_fill = rgb(t.bg_panel_alt);
        v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, edge);
        v.widgets.inactive.corner_radius = CornerRadius::same(12);
        v.widgets.hovered.bg_fill = rgb(core::theme::hover_step(t.bg_panel_alt));
        v.widgets.hovered.bg_stroke = egui::Stroke::new(1.5_f32, rgb(t.accent));
        v.widgets.hovered.corner_radius = CornerRadius::same(12);
        v.widgets.active.bg_fill = rgb(core::theme::pressed_step(t.bg_panel_alt));
        v.widgets.active.bg_stroke = egui::Stroke::new(1.5_f32, rgb(t.accent));
        v.widgets.active.corner_radius = CornerRadius::same(12);
    }
    let out = add(ui);
    ui.visuals_mut().widgets = saved;
    out
}

/// Shows a popup frame and paints its glass specular edge once the
/// frame's rect is known. A free function, not a method, so the
/// caller can pass `self.popup_frame()` (whose borrow of self ends
/// as soon as the frame is built) alongside a closure that borrows
/// self mutably.
pub(super) fn show_popup<R>(
    frame: egui::Frame,
    _t: core::theme::Tokens,
    ui: &mut egui::Ui,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let inner = frame.show(ui, add);
    inner.inner
}

//! The info dock's narrow-window overlay placement (owner
//! ruling, 1 Dec 2026, threshold corrected 4 Dec 2026): only
//! when the zone beside the chat list cannot hold even the
//! conversation at its minimum does the dock stop taking
//! layout space and dock over the conversation area at the
//! zone's right edge instead; at desktop widths it is a real
//! third column and the conversation shrinks to fit. Split
//! out of `super::mod`'s conversation draw so that file
//! keeps its legacy size.

use crate::state::App;
use crate::theme::{drawer_frame, rgb, DRAWER_INSET_X, DRAWER_INSET_Y};
use core::theme::Tokens;
use eframe::egui::{self, Stroke};

/// The dock's placement decision for one frame: whether the
/// dock overlays the conversation zone, and the width its
/// glide scalar targets. The dock takes the whole zone width
/// only in single-pane (it is the only thing on screen). In
/// the two-pane bands its width is capped at the dock's full
/// width and at just over half the zone beside the chat list:
/// inline as a third column the conversation shrinks around,
/// and only in the genuinely narrow band (the zone under the
/// conversation minimum) the same width docked at the zone's
/// right edge over the conversation, which keeps its full
/// width underneath instead of being squeezed to a sliver.
pub(super) fn dock_layout(zone_width: f32, single_pane: bool, profile_open: bool) -> (bool, f32) {
    let overlay = !single_pane && crate::state::dock_overlays(zone_width);
    let target = if profile_open {
        if single_pane {
            zone_width
        } else {
            (zone_width * 0.55).min(crate::state::DOCK_WIDTH)
        }
    } else {
        0.0
    };
    (overlay, target)
}

/// Paints the overlay dock: an area docked to the
/// conversation zone's right edge, over the central panel the
/// conversation just rendered into, so the conversation stays
/// laid out underneath and reappears untouched when the dock
/// closes. Its width glides with the caller's scalar: the
/// panel slides in from the right edge as it grows.
pub(super) fn paint_overlay_dock(
    app: &mut App,
    root: &mut egui::Ui,
    t: Tokens,
    zone_rect: egui::Rect,
    dock_w: f32,
    exiting: bool,
) {
    let dock_rect = egui::Rect::from_min_max(
        egui::pos2(zone_rect.right() - dock_w, zone_rect.top()),
        zone_rect.right_bottom(),
    );
    let seam = rgb(t.border);
    root.painter().rect_filled(dock_rect, egui::CornerRadius::ZERO, rgb(t.bg_panel));
    root.painter().vline(
        dock_rect.left() + 0.5,
        dock_rect.y_range(),
        Stroke::new(
            1.0_f32,
            egui::Color32::from_rgba_unmultiplied(seam.r(), seam.g(), seam.b(), 100),
        ),
    );
    let mut dock_ui = root.new_child(
        egui::UiBuilder::new()
            .max_rect(
                dock_rect.shrink2(egui::vec2(f32::from(DRAWER_INSET_X), f32::from(DRAWER_INSET_Y))),
            )
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    app.draw_dock_content(&mut dock_ui, exiting);
}

/// Single-pane: the dock is the only screen, at the zone's
/// full width. Painting it as a right panel beside a central
/// conversation left a sliver of the conversation and its
/// floating composer bleeding past the dock's left edge at
/// phone width; the phone anatomy is a screen swap, so the
/// conversation is not drawn under it at all. Returns true
/// when it painted, so the caller draws nothing else.
pub(super) fn single_pane_dock(
    app: &mut App,
    root: &mut egui::Ui,
    t: Tokens,
    zone_rect: egui::Rect,
    dock_w: f32,
    exiting: bool,
) -> bool {
    if !app.shell.single_pane || dock_w <= 0.5 {
        return false;
    }
    paint_overlay_dock(app, root, t, zone_rect, zone_rect.width(), exiting);
    true
}

/// The inline dock column at desktop widths: a real third
/// column the conversation shrinks around, with the seam
/// separating it from the conversation column it narrows at
/// the standard soft alpha like every panel seam.
pub(super) fn paint_dock_column(
    app: &mut App,
    root: &mut egui::Ui,
    t: Tokens,
    dock_w: f32,
    exiting: bool,
) {
    let panel = egui::Panel::right("profile_dock")
        .exact_size(dock_w)
        .resizable(false)
        .frame(drawer_frame(t))
        .show(root, |ui| {
            app.draw_dock_content(ui, exiting);
        });
    let seam = rgb(t.border);
    root.painter().vline(
        panel.response.rect.left() + 0.5,
        panel.response.rect.y_range(),
        Stroke::new(
            1.0_f32,
            egui::Color32::from_rgba_unmultiplied(seam.r(), seam.g(), seam.b(), 100),
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::dock_layout;
    use crate::state::DOCK_WIDTH;

    #[test]
    fn dock_layout_column_and_overlay_bands() {
        // Zone 656 (a desktop window beside the list): the
        // dock is a column at the capped dock width and the
        // conversation shrinks to fit, never covered.
        let (overlay, target) = dock_layout(656.0, false, true);
        assert!(!overlay);
        assert_eq!(target, (656.0_f32 * 0.55).min(DOCK_WIDTH));
        assert!(target < 656.0);
        // Genuinely narrow band (zone under the conversation
        // minimum): the dock overlays at the same capped
        // width, never the zone.
        let (overlay, target) = dock_layout(500.0, false, true);
        assert!(overlay);
        assert_eq!(target, (500.0_f32 * 0.55).min(DOCK_WIDTH));
        assert!(target < 500.0);
        // Wide band: inline, same width rule.
        let (overlay, target) = dock_layout(1_200.0, false, true);
        assert!(!overlay);
        assert_eq!(target, DOCK_WIDTH);
        // Single-pane: the dock is the only thing on screen.
        let (overlay, target) = dock_layout(656.0, true, true);
        assert!(!overlay);
        assert_eq!(target, 656.0);
        // Closed: no width in any band.
        assert_eq!(dock_layout(656.0, false, false).1, 0.0);
    }
}

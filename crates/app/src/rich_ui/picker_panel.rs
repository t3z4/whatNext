//! The media picker's panel geometry: where the emoji and
//! sticker picker panel sits and how large it is at a given
//! window size, split out of `pickers.rs` so that file stays
//! inside its size fence.

use eframe::egui::{self, Vec2};

/// The media picker's panel geometry for a window: the
/// outer rect the popup frame paints and the content size
/// inside its margins. The panel prefers its desktop shape
/// (340 pt of content in the popup frame) anchored at the
/// composer's left edge, with its bottom held clear of the
/// composer. On a narrow or short window the panel yields
/// instead of running off the edge: the content shrinks,
/// the left edge clamps inside an 8 pt window margin, and
/// the height gives up room before the top edge would
/// leave the window. Pure geometry, pinned by tests.
pub(super) fn picker_panel(screen: egui::Rect, anchor_left: f32) -> (egui::Rect, Vec2) {
    const MARGIN: f32 = 8.0;
    const BOTTOM_RESERVE: f32 = 110.0;
    let outer_w = 364.0_f32.min((screen.width() - 2.0 * MARGIN).max(0.0));
    let outer_h = 360.0_f32.min((screen.height() - BOTTOM_RESERVE - MARGIN).max(0.0));
    let left = anchor_left.clamp(
        screen.left() + MARGIN,
        (screen.right() - MARGIN - outer_w).max(screen.left() + MARGIN),
    );
    let top = (screen.bottom() - BOTTOM_RESERVE - outer_h).max(screen.top() + MARGIN);
    let outer = egui::Rect::from_min_size(egui::Pos2::new(left, top), Vec2::new(outer_w, outer_h));
    let content = Vec2::new((outer_w - 24.0).max(0.0), (outer_h - 20.0).max(0.0));
    (outer, content)
}


#[cfg(test)]
mod tests {
    use super::picker_panel;

    #[test]
    fn picker_panel_keeps_desktop_shape_and_clamps_narrow() {
        let desktop = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
        let (panel, content) = picker_panel(desktop, 504.0);
        assert_eq!(panel.min, egui::pos2(504.0, 430.0));
        assert_eq!(panel.size(), egui::vec2(364.0, 360.0));
        assert_eq!(content, egui::vec2(340.0, 340.0));
        // The minimum window: the panel stays inside the
        // 8 pt margin on both sides and above the composer.
        let narrow = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 480.0));
        let (panel, content) = picker_panel(narrow, 0.0);
        assert_eq!(panel.left(), 8.0);
        assert_eq!(panel.right(), 312.0);
        assert_eq!(content.x, 280.0);
        assert!(panel.top() >= 8.0 && panel.bottom() <= 370.0);
        // A short window gives up panel height before the
        // top edge leaves the window.
        let short = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0));
        let (panel, content) = picker_panel(short, 64.0);
        assert_eq!(panel.top(), 8.0);
        assert_eq!(panel.bottom(), 290.0);
        assert_eq!(content.y, 262.0);
    }
}

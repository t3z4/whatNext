use crate::connect_shell::account_popup_rect;
use eframe::egui::{Pos2, Rect, Vec2};

fn screen() -> Rect {
    Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, 760.0))
}

/// Anchored: the popup's left edge sits just right of the
/// 64-point rail and its bottom edge on the avatar's bottom
/// edge (the avatar centre plus its 20-point half-height).
#[test]
fn anchored_popup_opens_right_and_up_from_the_avatar() {
    let size = Vec2::new(320.0, 321.0);
    let rect = account_popup_rect(Some(Pos2::new(32.0, 700.0)), size, screen());
    assert_eq!(rect.min, Pos2::new(68.0, 399.0));
    assert_eq!(rect.max, Pos2::new(388.0, 720.0));
}

/// No anchor (portrait): the centred fallback the modal
/// always used.
#[test]
fn anchorless_popup_falls_back_to_the_centred_placement() {
    let size = Vec2::new(320.0, 321.0);
    let rect = account_popup_rect(None, size, screen());
    assert_eq!(rect.min, Pos2::new(430.0, 96.0));
}

/// A short window pushes the anchored popup down only as
/// far as the 8-point screen margin allows.
#[test]
fn anchored_popup_clamps_inside_a_short_window() {
    let size = Vec2::new(320.0, 321.0);
    let short = Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, 340.0));
    let rect = account_popup_rect(Some(Pos2::new(32.0, 300.0)), size, short);
    assert_eq!(rect.min.y, 8.0);
    assert_eq!(rect.max.y, 329.0);
}

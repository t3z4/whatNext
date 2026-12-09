//! Tests for the button widgets (split from buttons.rs).
use super::super::rail::{rail_badge_center, rail_dot_center};
use super::*;

/// Mirror of the app shell's rail width (`state::RAIL_WIDTH` in
/// the app crate): the badge geometry takes the width as a
/// parameter, and this test pins the fit against the production
/// rail. Kept as a literal so ui-kit never reaches into app state.
const RAIL_WIDTH: f32 = 64.0;
use std::cell::RefCell;

/// The rail geometry the badge math is stated against: a
/// 40 px button centred in the 64 px rail, so its rect
/// starts 12 px in from the rail's left edge.
fn rail_button_rect() -> egui::Rect {
    egui::Rect::from_min_size(Pos2::new(12.0, 14.0), Vec2::splat(40.0))
}

/// A long button or chip label in a narrow row clamps
/// its pill to the row and truncates inside it.
#[test]
fn button_and_chip_labels_stay_inside_a_narrow_row() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let t = Tokens::dark();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
        ..Default::default()
    };
    let mut out = ctx.run_pass(input, |ctx| {
        let rect = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(160.0, 120.0));
        let mut row_ui = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("button-chip-narrow"),
            egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)),
        );
        button(&mut row_ui, t, "A very long localized action label", Btn::Primary);
        chip_bounded(&mut row_ui, "A very long localized filter name", true, t);
    });
    out.textures_delta.clear();
    for clipped in &out.shapes {
        let bounds = clipped.shape.visual_bounding_rect();
        assert!(
            bounds.right() <= 160.5,
            "shape ends at {:.1}, past the row edge (160)",
            bounds.right()
        );
    }
}

#[test]
fn rail_badge_center_hangs_the_pill_off_the_corner() {
    // The pill's edges sit 6 px past the button's top and
    // right edges: a 20 px pill on the 40 px button at
    // (12, 14) ends at x 58 and starts at y 8.
    let center = rail_badge_center(rail_button_rect(), Vec2::new(20.0, 20.0), 64.0);
    assert_eq!(center, Pos2::new(48.0, 18.0));
    // The presence dot sits flush with the corner instead.
    let dot = rail_dot_center(rail_button_rect(), Vec2::splat(10.0));
    assert_eq!(dot, Pos2::new(47.0, 19.0));
}

#[test]
fn rail_badge_center_grows_a_wide_pill_leftward() {
    for width in [25.0, 33.0, 40.0, 52.0] {
        let size = Vec2::new(width, BADGE_HEIGHT);
        let center = rail_badge_center(rail_button_rect(), size, 64.0);
        assert!(
            (center.x + size.x / 2.0 - 58.0).abs() < f32::EPSILON,
            "a {width} px pill ends at {}, not on the 6 px offset",
            center.x + size.x / 2.0
        );
    }
    // Against a rail too narrow for the offset, the clamp
    // stops the right edge 2 px short of the rail's edge.
    let center = rail_badge_center(rail_button_rect(), Vec2::new(33.0, BADGE_HEIGHT), 56.0);
    assert!((center.x + 33.0 / 2.0 - 54.0).abs() < f32::EPSILON);
}

/// With the production fonts installed, the widest
/// realistic badge labels must end inside the rail, and
/// the one-digit control must sit exactly on the
/// corner offsets (the clamp is a no-op for it).
#[test]
fn rail_badge_fits_the_rail_at_real_font_metrics() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let measured: RefCell<Vec<(String, Vec2, Pos2)>> = RefCell::new(Vec::new());
    let mut frame_out = ctx.run_ui(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let rect = rail_button_rect();
            for label in ["9", "19", "99+", "999", "2K+", "12K+"] {
                let size = badge_size(ui, label, 1.0);
                let center = rail_badge_center(rect, size, RAIL_WIDTH);
                measured.borrow_mut().push((label.to_owned(), size, center));
            }
        });
    });
    // No renderer will ever apply this frame's texture
    // deltas; clear them so dropping the output is quiet.
    frame_out.textures_delta.clear();
    let measured = measured.borrow();
    assert_eq!(measured.len(), 6);
    for (label, size, center) in measured.iter() {
        println!("rail badge {label}: size {size:?}, center {center:?}");
        assert!(
            center.x + size.x / 2.0 <= RAIL_WIDTH - 2.0 + 0.01,
            "badge {label} ends at {} with the rail edge at {}",
            center.x + size.x / 2.0,
            RAIL_WIDTH
        );
    }
    // The one-digit control sits on the corner offsets.
    let (_, _, center) = &measured[0];
    assert_eq!(*center, Pos2::new(48.0, 18.0));
}

/// The quiet outline rests on the dialog surface and
/// the secondary on a rung that separates from it, in
/// both schemes: before, the quiet pill painted the
/// dark panel rung as an inset on dark dialogs and the
/// secondary painted white on white in the light
/// scheme, an orphan label with no pill around it.
#[test]
fn quiet_and_secondary_pills_read_in_both_schemes() {
    for t in [Tokens::dark(), Tokens::light()] {
        let popup = if t.is_light() { t.bg_panel } else { t.bg_app };
        let (quiet_fill, _, _, quiet_stroke, _, _) = button_palette(t, Btn::Quiet);
        assert_eq!(quiet_fill, popup, "quiet rests on the dialog surface");
        assert_ne!(quiet_stroke, Stroke::NONE, "the hairline carries the quiet shape");
        let (secondary_fill, hover, pressed, _, _, _) = button_palette(t, Btn::Secondary);
        assert_ne!(secondary_fill, popup, "secondary separates from the dialog");
        assert_ne!(secondary_fill, t.bg_panel, "secondary separates from the panel");
        assert_ne!(hover, secondary_fill);
        assert_ne!(pressed, secondary_fill);
    }
}

/// Two chips with the same label are separate controls:
/// hovering the first must not wash the second. The atom
/// keyed its hover and press springs by label, so every
/// same-labelled control on a surface (two Cancel
/// buttons, two identical filter chips) animated in
/// lockstep; the springs now key by response id, the
/// per-instance identity anim.rs requires.
#[test]
fn same_label_chips_hover_independently() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    crate::motion::set_enabled(&ctx, false);
    let t = core::theme::Tokens::dark();
    // Pointer parked over where the first chip lands
    // (top-left of the panel, inside its 28 pt height).
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
        events: vec![egui::Event::PointerMoved(Pos2::new(30.0, 22.0))],
        ..Default::default()
    };
    let mut fills = Vec::new();
    for _ in 0..2 {
        let mut out = ctx.run_ui(input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                chip(ui, "All", false, t);
                chip(ui, "All", false, t);
            });
        });
        out.textures_delta.clear();
        fills = out
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect)
                    if (rect.rect.height() - CHIP_HEIGHT).abs() < 0.5
                        && rect.fill != egui::Color32::TRANSPARENT =>
                {
                    Some(rect.fill)
                }
                _ => None,
            })
            .collect();
    }
    assert_eq!(fills.len(), 2, "both chips paint a pill: {fills:?}");
    assert_ne!(fills[0], fills[1], "hovering one same-label chip washed both");
    assert_eq!(fills[1], rgb(t.bg_panel), "the unhovered chip rests on its fill");
}

/// The button label sits at the native 14 pt with 16 pt
/// of padding per side, and `button_width` measures the
/// same geometry the button allocates, so rows that
/// budget with it never under-measure.
#[test]
fn button_width_matches_the_allocated_geometry() {
    assert_eq!(BUTTON_HEIGHT, 40.0);
    assert_eq!(BUTTON_FONT, 14.0);
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let measured: RefCell<(f32, f32)> = RefCell::new((0.0, 0.0));
    let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let w = button_width(ui, "Log out");
            let resp = button(ui, core::theme::Tokens::dark(), "Log out", Btn::Primary);
            *measured.borrow_mut() = (w, resp.rect.width());
            assert_eq!(resp.rect.height(), BUTTON_HEIGHT);
        });
    });
    out.textures_delta.clear();
    let (w, allocated) = *measured.borrow();
    assert!((w - allocated).abs() < 0.5, "button_width {w} vs allocated {allocated}");
}

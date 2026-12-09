//! Geometry tests for the profile dock builders in
//! `super::dock`: title margin, row truncation and the
//! info row value reserve.

use super::{
    dock_info_row, dock_member_row, dock_row, profile_title_block, title_scrolls,
    DOCK_TITLE_MARGIN,
};
use crate::icons::Icon;

#[test]
fn dock_title_scrolls_only_when_it_overflows_the_margin_box() {
    // The dock is 360 wide; the margin box is 328.
    let row = 360.0;
    let box_w = row - 2.0 * DOCK_TITLE_MARGIN;
    assert!(!title_scrolls(row, 120.0), "a short name centres");
    assert!(!title_scrolls(row, box_w), "a name exactly filling the margin box still centres");
    assert!(title_scrolls(row, box_w + 1.0), "one point over the margin box scrolls");
    assert!(title_scrolls(row, 900.0), "a very long name scrolls");
    // The margins take room on both sides: title text
    // can never reach the container's edge in either
    // layout.
    assert!(box_w < row, "the margin box is narrower than the row");
}

/// dock_row paints its label
/// unbounded, so an ordinary sibling-group title overruns
/// the chevron at the minimum window's 288-wide dock row
/// (x 16 to 304 in window coordinates). The chevron glyph
/// is centred at row right - 14, so the label must end by
/// 280.5 to stay clear of it.
#[test]
fn dock_row_truncates_a_long_label_before_its_chevron() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let t = core::theme::Tokens::dark();
    let input = eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::Vec2::new(800.0, 600.0),
        )),
        ..Default::default()
    };
    let mut out = ctx.run_pass(input, |ctx| {
        let rect = eframe::egui::Rect::from_min_max(
            eframe::egui::pos2(16.0, 0.0),
            eframe::egui::pos2(304.0, 42.0),
        );
        let mut row_ui = eframe::egui::Ui::new(
            ctx.clone(),
            eframe::egui::Id::unique("adj19-dock-row"),
            eframe::egui::UiBuilder::new()
                .max_rect(rect)
                .layout(eframe::egui::Layout::top_down(eframe::egui::Align::Min)),
        );
        dock_row(
            &mut row_ui,
            t,
            Some((Icon::Group, t.text_secondary)),
            "Keluarga Besar Wijaya Kusuma 2026",
            t.text_primary,
            true,
        );
    });
    out.textures_delta.clear();
    let label = out
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            eframe::egui::Shape::Text(text)
                if text.galley.job.text == "Keluarga Besar Wijaya Kusuma 2026" =>
            {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("the label paints");
    assert!(
        label.right() <= 280.5,
        "the label ends at {:.1}, past the chevron's left edge (280.5)",
        label.right()
    );
}

/// The member row paints its name as
/// an unbounded label in a non-wrapping horizontal row,
/// so an ordinary 33-char name ends past the dock's right
/// edge (304) and over the kebab zone at the minimum
/// window's 288-wide dock row (x 16 to 304).
#[test]
fn dock_member_row_truncates_a_long_name_before_the_kebab() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let t = core::theme::Tokens::dark();
    let input = eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::Vec2::new(800.0, 600.0),
        )),
        ..Default::default()
    };
    let mut kebab_rect = None;
    let mut out = ctx.run_pass(input, |ctx| {
        let rect = eframe::egui::Rect::from_min_max(
            eframe::egui::pos2(16.0, 0.0),
            eframe::egui::pos2(304.0, 42.0),
        );
        let mut row_ui = eframe::egui::Ui::new(
            ctx.clone(),
            eframe::egui::Id::unique("adj20-member-row"),
            eframe::egui::UiBuilder::new()
                .max_rect(rect)
                .layout(eframe::egui::Layout::top_down(eframe::egui::Align::Min)),
        );
        let kebab = dock_member_row(
            &mut row_ui,
            t,
            "Keluarga Besar Wijaya Kusuma 2026",
            None,
            true,
            true,
            crate::widgets::AvatarPhoto::Absent,
        );
        kebab_rect = kebab.map(|resp| resp.rect);
    });
    out.textures_delta.clear();
    let kebab_rect = kebab_rect.expect("the kebab paints");
    // The kebab's position is not a control. On the defective
    // tree the unbounded name pushes the kebab off the row
    // (302.5..330.5), so its placement is a second
    // discriminating assert below, after the name asserts.
    let name = out
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            eframe::egui::Shape::Text(text)
                if text.galley.job.text == "Keluarga Besar Wijaya Kusuma 2026" =>
            {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("the member name paints");
    assert!(
        name.right() <= 268.0,
        "the member name ends at {:.1}, past the kebab's reserve (268)",
        name.right()
    );
    assert!(
        name.right() <= 304.5,
        "the member name ends at {:.1}, past the dock's right edge (304)",
        name.right()
    );
    assert!(
        kebab_rect.right() <= 304.5,
        "the kebab ends at {:.1}, past the dock's right edge (304)",
        kebab_rect.right()
    );
}

/// A long media count reserves its measured width: the
/// label truncates before the value instead of painting
/// under it at the narrow dock width.
#[test]
fn dock_info_row_label_stays_clear_of_a_long_value() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let t = core::theme::Tokens::dark();
    let input = eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::Vec2::new(800.0, 600.0),
        )),
        ..Default::default()
    };
    let mut out = ctx.run_pass(input, |ctx| {
        let rect = eframe::egui::Rect::from_min_max(
            eframe::egui::pos2(16.0, 0.0),
            eframe::egui::pos2(304.0, 42.0),
        );
        let mut row_ui = eframe::egui::Ui::new(
            ctx.clone(),
            eframe::egui::Id::unique("profile-info-row-value"),
            eframe::egui::UiBuilder::new()
                .max_rect(rect)
                .layout(eframe::egui::Layout::top_down(eframe::egui::Align::Min)),
        );
        dock_info_row(
            &mut row_ui,
            t,
            None,
            "Media, links and documents shared in this chat",
            None,
            Some("123456"),
            t.text_primary,
        );
    });
    out.textures_delta.clear();
    let bounds = |needle: &str| {
        out.shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                eframe::egui::Shape::Text(text) if text.galley.job.text == needle => {
                    Some(clipped.shape.visual_bounding_rect())
                }
                _ => None,
            })
            .expect("the text paints")
    };
    let label = bounds("Media, links and documents shared in this chat");
    let value = bounds("123456");
    assert!(
        label.right() <= value.left(),
        "label ends at {:.1}, value starts at {:.1}",
        label.right(),
        value.left()
    );
}

/// The header subtitle truncates inside the title margin
/// instead of painting past the dock edges.
#[test]
fn dock_subtitle_stays_inside_the_title_margin() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let t = core::theme::Tokens::dark();
    let chat = core::model::demo_chats().into_iter().next().expect("a demo chat");
    let subtitle = "last seen recently at a very long and detailed presence line";
    let input = eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::Vec2::new(800.0, 600.0),
        )),
        ..Default::default()
    };
    let mut out = ctx.run_pass(input, |ctx| {
        let rect = eframe::egui::Rect::from_min_max(
            eframe::egui::pos2(16.0, 0.0),
            eframe::egui::pos2(304.0, 80.0),
        );
        let mut row_ui = eframe::egui::Ui::new(
            ctx.clone(),
            eframe::egui::Id::unique("profile-subtitle-bound"),
            eframe::egui::UiBuilder::new()
                .max_rect(rect)
                .layout(eframe::egui::Layout::top_down(eframe::egui::Align::Min)),
        );
        profile_title_block(&mut row_ui, t, &chat, "Sarah", subtitle);
    });
    out.textures_delta.clear();
    let painted = out
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            eframe::egui::Shape::Text(text) if text.galley.job.text == subtitle => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("the subtitle paints");
    assert!(painted.left() >= 31.5, "subtitle starts at {:.1}", painted.left());
    assert!(painted.right() <= 288.5, "subtitle ends at {:.1}", painted.right());
}

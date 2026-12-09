//! Editor geometry, undo and text-placement tests, split
//! out of `editor.rs` so the editor surface file stays
//! under its module fence ceiling.

use super::{
    add_text_element, clamped_crop, editor_is_noop, editor_preview_size, editor_snapshot,
    push_editor_undo, quarter_turns, reframed_crop, rotated_crop, EDITOR_UNDO_LIMIT,
};
use crate::state;

#[test]
fn editor_preview_fills_the_stage_on_the_binding_axis() {
    use eframe::egui::Vec2;
    // Landscape photo on a wide stage: height binds.
    let disp = editor_preview_size(Vec2::new(1024.0, 576.0), Vec2::new(1408.0, 760.0));
    assert!((disp.y - 760.0).abs() < 0.01, "height fills the stage: {disp:?}");
    assert!((disp.x / disp.y - 1024.0 / 576.0).abs() < 0.001, "aspect kept: {disp:?}");
    // Portrait photo: height binds, width follows.
    let disp = editor_preview_size(Vec2::new(576.0, 1024.0), Vec2::new(1408.0, 760.0));
    assert!((disp.y - 760.0).abs() < 0.01, "portrait fills height: {disp:?}");
    assert!(disp.x < 1408.0, "portrait stays inside the stage: {disp:?}");
    // A small photo scales up to the stage, like native.
    let disp = editor_preview_size(Vec2::new(320.0, 240.0), Vec2::new(800.0, 800.0));
    assert_eq!(disp, Vec2::new(800.0, 600.0));
    // Degenerate inputs paint nothing.
    assert_eq!(editor_preview_size(Vec2::ZERO, Vec2::new(800.0, 800.0)), Vec2::ZERO);
    assert_eq!(editor_preview_size(Vec2::new(320.0, 240.0), Vec2::ZERO), Vec2::ZERO);
}

/// Undo/redo restore turns the image by the clockwise
/// difference, wrapping past a full turn.
#[test]
fn quarter_turns_wrap_clockwise() {
    assert_eq!(quarter_turns(0, 0), 0);
    assert_eq!(quarter_turns(0, 1), 1);
    assert_eq!(quarter_turns(1, 0), 3);
    assert_eq!(quarter_turns(3, 1), 2);
}

/// A crop turns with the image: four quarter turns land
/// back on the original rectangle, and one turn maps a
/// top-left crop to the top-right of the turned frame.
#[test]
fn crop_turns_with_the_image() {
    let crop = [0.1, 0.2, 0.6, 0.9];
    let once = rotated_crop(crop);
    for (got, want) in once.iter().zip([0.1, 0.1, 0.8, 0.6]) {
        assert!((got - want).abs() < 1e-6, "{once:?}");
    }
    let mut turned = crop;
    for _ in 0..4 {
        turned = rotated_crop(turned);
    }
    for (got, want) in turned.iter().zip(crop) {
        assert!((got - want).abs() < 1e-6, "{turned:?} vs {crop:?}");
    }
    assert_eq!(rotated_crop([0.0, 0.0, 1.0, 1.0]), [0.0, 0.0, 1.0, 1.0]);
}

#[test]
fn crop_geometry_reframes_and_clamps() {
    // A 2000x1000 frame squared: full height, centred width.
    let crop = reframed_crop(2000, 1000, 1.0);
    assert_eq!(crop, [0.25, 0.0, 0.75, 1.0]);
    // A portrait frame at 16:9: full width, centred height.
    let crop = reframed_crop(1000, 2000, 16.0 / 9.0);
    assert!((crop[0]).abs() < 1e-6 && (crop[2] - 1.0).abs() < 1e-6);
    assert!((crop[3] - crop[1] - 0.28125).abs() < 1e-4, "{crop:?}");
    // Clamping pulls an out-of-frame rectangle back in.
    let crop = clamped_crop([-0.5, 0.2, 1.4, 0.9]);
    assert_eq!(crop[0], 0.0);
    assert_eq!(crop[2], 1.0);
    // And enforces the minimum size.
    let crop = clamped_crop([0.5, 0.5, 0.51, 0.9]);
    assert!(crop[2] - crop[0] >= 0.05 - 1e-6, "{crop:?}");
}
fn bare_editor() -> state::PhotoEditor {
    state::PhotoEditor {
        staged_index: 0,
        chat_id: 0,
        image: image::DynamicImage::new_rgb8(8, 8),
        texture: None,
        crop: [0.0, 0.0, 1.0, 1.0],
        aspect: state::CropAspect::Free,
        rotations: 0,
        undo: Vec::new(),
        redo: Vec::new(),
        tool: state::EditorTool::Crop,
        elements: Vec::new(),
        selected: None,
        color: [255, 0, 0],
        pen_width: 0.012,
        text_draft: String::new(),
        text_size: 0.08,
        sticker_files: Vec::new(),
        sticker_textures: Vec::new(),
    }
}

/// Apply with no pixel edit is a no-op (the staged file
/// is kept as is); any crop, element or net rotation
/// makes it a real edit.
#[test]
fn untouched_editor_applies_as_noop() {
    let mut editor = bare_editor();
    assert!(editor_is_noop(&editor));
    editor.aspect = state::CropAspect::Square;
    assert!(editor_is_noop(&editor), "a preset alone edits no pixels");
    editor.crop = [0.1, 0.0, 1.0, 1.0];
    assert!(!editor_is_noop(&editor), "a crop is an edit");
    editor.crop = [0.0, 0.0, 1.0, 1.0];
    editor.rotations = 1;
    assert!(!editor_is_noop(&editor), "a quarter turn is an edit");
    editor.rotations = 4;
    assert!(editor_is_noop(&editor), "a full turn is back to the original");
    editor.elements.push(state::OverlayElement::Stroke {
        points: vec![[0.5, 0.5]],
        color: [255, 0, 0],
        width: 0.012,
    });
    assert!(!editor_is_noop(&editor), "an element is an edit");
}
/// Placing text clears the draft, so Add or Enter again
/// cannot stamp a duplicate; a blank draft is refused
/// without an undo snapshot.
#[test]
fn placing_text_clears_the_draft() {
    let mut editor = bare_editor();
    editor.text_draft = "  hello  ".to_owned();
    assert!(add_text_element(&mut editor));
    assert_eq!(editor.elements.len(), 1);
    assert!(editor.text_draft.is_empty(), "draft cleared after placing");
    assert_eq!(editor.selected, Some(0));
    assert_eq!(editor.undo.len(), 1, "one snapshot for the placement");
    assert!(!add_text_element(&mut editor), "blank draft places nothing");
    assert_eq!(editor.elements.len(), 1, "no duplicate stamp");
    assert_eq!(editor.undo.len(), 1, "no snapshot for a refused add");
    editor.text_draft = "   ".to_owned();
    assert!(!add_text_element(&mut editor), "whitespace-only is blank");
}
/// The undo history is bounded: past the limit the
/// oldest snapshot falls off, and a fresh edit still
/// invalidates redo.
#[test]
fn undo_history_stays_bounded() {
    let mut editor = bare_editor();
    for turn in 0..EDITOR_UNDO_LIMIT + 10 {
        editor.crop = [turn as f32 / 1000.0, 0.0, 1.0, 1.0];
        push_editor_undo(&mut editor);
    }
    assert_eq!(editor.undo.len(), EDITOR_UNDO_LIMIT);
    let oldest = editor.undo.first().expect("history kept");
    assert!(
        (oldest.crop[0] - 0.010).abs() < 1e-6,
        "the ten oldest snapshots fell off: {:?}",
        oldest.crop
    );
    editor.redo.push(editor_snapshot(&editor));
    push_editor_undo(&mut editor);
    assert!(editor.redo.is_empty(), "a fresh edit invalidates redo");
}

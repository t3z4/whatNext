//! Tests for the conversation composer (split from composer.rs).
use super::*;

// The line height the shipped theme produces for the
// Body font (14 px Inter): the value the layout probe
// measured in the running app, where a one-line field is
// 29 px tall including its 12 px of frame margins.
const LINE_H: f32 = 17.0;

#[test]
fn empty_draft_is_the_one_line_pill() {
    assert_eq!(composer_field_height(1, LINE_H), 29.0);
    // The row is floored at the 36 px icon buttons, so a
    // one-line (or degenerate zero-row) draft yields
    // exactly the one-line row the shipped pill has.
    assert_eq!(composer_row_height(1, LINE_H), 36.0);
    assert_eq!(composer_row_height(0, LINE_H), 36.0);
}

#[test]
fn multiline_draft_grows_one_line_at_a_time() {
    assert_eq!(composer_field_height(2, LINE_H), 46.0);
    assert_eq!(composer_row_height(2, LINE_H), 46.0);
    assert_eq!(composer_row_height(3, LINE_H), 63.0);
}

#[test]
fn growth_is_capped_at_the_max_rows() {
    assert_eq!(composer_row_height(12, LINE_H), composer_row_height(COMPOSER_MAX_ROWS, LINE_H));
    assert_eq!(composer_field_height(12, LINE_H), 97.0);
}

#[test]
fn autofocus_fires_only_on_an_unblocked_open_transition() {
    // The open frame itself, nothing in the way: focus.
    assert!(composer_autofocus(true, None));
    // Any later repaint of the same open chat: never.
    assert!(!composer_autofocus(false, None));
    // A blocked open is refused outright; the transition is
    // consumed by the caller either way, so a block can
    // never become a delayed steal once it lifts.
    for block in
        [ComposerFocusBlock::Modal, ComposerFocusBlock::Surface, ComposerFocusBlock::OtherField]
    {
        assert!(!composer_autofocus(true, Some(block)), "{block:?} must block");
        assert!(!composer_autofocus(false, Some(block)));
    }
}

#[test]
fn open_transition_is_a_switch_or_a_reappearance() {
    // First draw ever: the pane opens.
    assert!(composer_open_transition(None, 7, 100));
    // Same chat, consecutive frame: a repaint, no transition.
    assert!(!composer_open_transition(Some((7, 99)), 7, 100));
    // A different chat on the next frame: the switch.
    assert!(composer_open_transition(Some((7, 99)), 8, 100));
    // Same chat after a gap (the pane was not drawn in
    // between): the pane appearing again is an open.
    assert!(composer_open_transition(Some((7, 90)), 7, 100));
}

#[test]
fn caret_prefix_bounds_the_quick_reply_fragment() {
    // No known caret: the whole draft is the prefix.
    assert_eq!(draft_prefix_at_caret("hi /h", None), "hi /h");
    // The caret ends the prefix, counting characters.
    assert_eq!(draft_prefix_at_caret("hi /h there", Some(5)), "hi /h");
    assert_eq!(draft_prefix_at_caret("héllo /h", Some(8)), "héllo /h");
    // A caret past the end clamps to the whole draft.
    assert_eq!(draft_prefix_at_caret("hi", Some(99)), "hi");
    assert_eq!(draft_prefix_at_caret("hi", Some(0)), "");
}

#[test]
fn emoticons_convert_as_whole_tokens() {
    assert_eq!(replace_emoticons("hello :)"), "hello 🙂");
    assert_eq!(replace_emoticons(":-) :-( :D ;)"), "🙂 🙁 😀 😉");
    assert_eq!(replace_emoticons("<3"), "❤️");
    assert_eq!(replace_emoticons("great :P!"), "great 😛!");
    // Sentence punctuation stays behind the emoji.
    assert_eq!(replace_emoticons("ok :)."), "ok 🙂.");
    // Fused spellings never convert: not inside a word,
    // a path, a URL or a time.
    assert_eq!(replace_emoticons("a:)b"), "a:)b");
    assert_eq!(replace_emoticons("see http://x.id/a:) now"), "see http://x.id/a:) now");
    assert_eq!(replace_emoticons("jam 12:30 :)"), "jam 12:30 🙂");
    // Plain text and real emoji pass through untouched.
    assert_eq!(replace_emoticons("no faces here"), "no faces here");
    assert_eq!(replace_emoticons("already 🙂 done"), "already 🙂 done");
}

#[test]
fn cleared_draft_returns_to_one_line() {
    // The height functions are stateless: whatever the
    // draft grew to while typing, one visual row always
    // maps back to the one-line height, so clearing the
    // draft (or sending it) shrinks the pill on the same
    // frame.
    assert_eq!(composer_row_height(5, LINE_H), 97.0);
    assert_eq!(composer_row_height(1, LINE_H), 36.0);
}

#[test]
fn text_bottom_line_is_centred_on_the_icons_at_every_row_count() {
    // The invariant pins: the bottom text line's
    // centre sits on the icon buttons' centre (the row's
    // bottom 18 px) for a one-line draft and for every
    // multi-line draft. egui's `Margin` stores `i8`, so
    // the split rounds down and the line lands at most
    // 0.5 px above exact centre. The old symmetric 6/6
    // split missed it by 3.5 px in opposite directions:
    // 3.5 above for one line (the scroll area anchors the
    // short field at the row top), 3.5 below once the
    // field fills the row.
    for rows in 1..=COMPOSER_MAX_ROWS {
        let (top, bottom) = composer_field_margins(rows, LINE_H);
        assert_eq!(top + bottom, COMPOSER_FIELD_MARGIN_Y);
        let row_h = composer_row_height(rows, LINE_H);
        let bottom_line_centre = top + (rows - 1) as f32 * LINE_H + LINE_H / 2.0;
        let icon_centre = row_h - COMPOSER_ROW_MIN_H / 2.0;
        assert!(
            (bottom_line_centre - icon_centre).abs() <= 0.5,
            "rows={rows}: bottom line centre {bottom_line_centre} vs icons {icon_centre}"
        );
    }
}

#[test]
fn field_margin_split_follows_the_row_count() {
    // One line at the shipped size: the field is 29 px in
    // a 36 px row, so the text block moves to the field's
    // bottom (9 top, 3 bottom) to meet the icons' centre.
    assert_eq!(composer_field_margins(1, LINE_H), (9.0, 3.0));
    // Once the field fills the row the split flips: 2 top,
    // 10 bottom, so the bottom line meets the icons.
    assert_eq!(composer_field_margins(2, LINE_H), (2.0, 10.0));
    assert_eq!(composer_field_margins(5, LINE_H), (2.0, 10.0));
    // At a line height that fills the row exactly the
    // split is symmetric again.
    assert_eq!(composer_field_margins(1, 24.0), (6.0, 6.0));
}

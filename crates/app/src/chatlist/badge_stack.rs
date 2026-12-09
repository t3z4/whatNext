//! The chat row's badge stack layout: where the unread
//! count pill and the mention circle stand at the row's
//! right edge, and which line they sit on. Split out of
//! rows.rs so that file stays under its size ceiling; the
//! row painter reads this one layout for painting, text
//! reserves and the pin step.

use super::{PARENT_TITLE_DY, SNIPPET_DY};

/// The y offset of the line the unread and mention badges
/// sit on: the title line on a parent-line row (the native
/// three-line arrangement), the snippet line otherwise.
pub(crate) fn badge_line_dy(has_parent: bool) -> f32 {
    if has_parent {
        PARENT_TITLE_DY
    } else {
        SNIPPET_DY
    }
}

/// The badge stack at a row's right edge: the unread count
/// pill anchored 6 pt in from the edge, the mention circle
/// stepped left past it by one 6 pt gap. Anchoring the
/// mention circle at a fixed offset instead let a wide count
/// pill (a capped "99+" and wider) paint over it, and left a
/// stray gap when no count stood beside it. Every reserve
/// the row makes for the stack (title budget, snippet limit,
/// pin step) reads this one layout, so the painted badges
/// and the space kept for them cannot disagree.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct BadgeStack {
    /// Total width the stack claims, right inset excluded:
    /// the count pill, the gap and the mention circle,
    /// whichever of them stand.
    pub(crate) width: f32,
    /// The mention circle's centre, as an offset left from
    /// the row's right edge, when a mention stands.
    pub(crate) mention_center_from_right: Option<f32>,
}

/// The gap between the count pill and the mention circle,
/// and between the stack and the text or pin beside it.
pub(crate) const BADGE_GAP: f32 = 6.0;
/// The stack's inset from the row's right edge.
pub(crate) const BADGE_RIGHT_INSET: f32 = 6.0;

pub(crate) fn badge_stack(unread_w: f32, mentions: bool) -> BadgeStack {
    let mention_d = crate::widgets::BADGE_HEIGHT;
    let width = unread_w
        + if mentions { mention_d + if unread_w > 0.0 { BADGE_GAP } else { 0.0 } } else { 0.0 };
    let mention_center_from_right = mentions.then(|| {
        BADGE_RIGHT_INSET
            + unread_w
            + if unread_w > 0.0 { BADGE_GAP } else { 0.0 }
            + mention_d / 2.0
    });
    BadgeStack { width, mention_center_from_right }
}

#[cfg(test)]
mod badge_line_tests {
    use super::{badge_line_dy, badge_stack, BADGE_GAP, BADGE_RIGHT_INSET};
    use crate::widgets::{BADGE_HEIGHT, PARENT_TITLE_DY, SNIPPET_DY};

    #[test]
    fn badge_line_rises_to_title_on_parent_rows() {
        assert_eq!(badge_line_dy(true), PARENT_TITLE_DY);
        assert_eq!(badge_line_dy(false), SNIPPET_DY);
    }

    #[test]
    fn mention_circle_steps_past_a_wide_count_pill() {
        // A capped count pill wider than one badge diameter:
        // the mention circle's right edge must clear the
        // pill's left edge by the shared gap, never paint
        // under it the way the old fixed offset did.
        let unread_w = 34.0;
        let stack = badge_stack(unread_w, true);
        let center = stack.mention_center_from_right.expect("mention stands");
        let mention_right_from_edge = center - BADGE_HEIGHT / 2.0;
        assert_eq!(mention_right_from_edge, BADGE_RIGHT_INSET + unread_w + BADGE_GAP);
        assert_eq!(stack.width, unread_w + BADGE_GAP + BADGE_HEIGHT);
    }

    #[test]
    fn mention_circle_takes_the_right_edge_without_a_count() {
        let stack = badge_stack(0.0, true);
        let center = stack.mention_center_from_right.expect("mention stands");
        assert_eq!(center - BADGE_HEIGHT / 2.0, BADGE_RIGHT_INSET);
        assert_eq!(stack.width, BADGE_HEIGHT);
    }

    #[test]
    fn empty_stack_claims_no_width() {
        let stack = badge_stack(0.0, false);
        assert_eq!(stack.width, 0.0);
        assert_eq!(stack.mention_center_from_right, None);
        let count_only = badge_stack(20.0, false);
        assert_eq!(count_only.width, 20.0);
        assert_eq!(count_only.mention_center_from_right, None);
    }
}


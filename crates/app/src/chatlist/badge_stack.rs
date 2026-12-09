//! The chat row's badge stack geometry: the unread count
//! badge and the mention badge as one stack anchored to
//! the row's right edge, split out of `rows` so the layout
//! and its tests sit beside the row that paints them.

/// The badge stack's right inset and the gap between its
/// badges (and between the stack and the text or pin that
/// steps left of it): the row's standing 6 px meta rhythm.
pub(crate) const BADGE_STACK_INSET: f32 = 6.0;
pub(crate) const BADGE_STACK_GAP: f32 = 6.0;

/// One row's badge stack, laid out from the row's right
/// edge: the unread count badge anchored at the inset, the
/// mention badge beside it across one gap, each centre as
/// an offset left from the right edge. `reserve` is the
/// whole stack's width measured from that edge, inset
/// included, so the title, snippet and pin budgets all
/// step left of the same number the paint pass uses.
///
/// The mention badge used to sit at a fixed offset from
/// the edge whatever the count badge measured: alone it
/// floated a badge-width short of the edge, and beside a
/// wide count ("99+") it painted over the count's left
/// half. Anchoring it to the count's actual width keeps
/// the pair one stack at every count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BadgeStack {
    pub(crate) reserve: f32,
    pub(crate) unread_center_dx: Option<f32>,
    pub(crate) mention_center_dx: Option<f32>,
}

pub(crate) fn badge_stack_layout(unread_w: Option<f32>, mention: bool) -> BadgeStack {
    let mention_d = crate::widgets::BADGE_HEIGHT;
    let mut cursor = BADGE_STACK_INSET;
    let unread_center_dx = unread_w.map(|w| {
        let center = cursor + w / 2.0;
        cursor += w;
        center
    });
    let mention_center_dx = mention.then(|| {
        if unread_w.is_some() {
            cursor += BADGE_STACK_GAP;
        }
        let center = cursor + mention_d / 2.0;
        cursor += mention_d;
        center
    });
    BadgeStack {
        reserve: if unread_w.is_some() || mention { cursor } else { 0.0 },
        unread_center_dx,
        mention_center_dx,
    }
}

#[cfg(test)]
mod tests {
    use super::badge_stack_layout;

    #[test]
    fn badge_stack_anchors_mention_to_the_count_width() {
        // No badges: no reserve, nothing paints.
        let empty = badge_stack_layout(None, false);
        assert_eq!(empty.reserve, 0.0);
        assert_eq!(empty.unread_center_dx, None);
        assert_eq!(empty.mention_center_dx, None);
        // Mention alone sits at the right inset, not a
        // badge-width short of the edge.
        let mention = badge_stack_layout(None, true);
        assert_eq!(mention.mention_center_dx, Some(16.0));
        assert_eq!(mention.reserve, 26.0);
        // A one-digit count alone: the historical anchor.
        let count = badge_stack_layout(Some(20.0), false);
        assert_eq!(count.unread_center_dx, Some(16.0));
        assert_eq!(count.reserve, 26.0);
        // A wide count ("99+", about 34 px) plus mention:
        // the mention clears the count's left edge by the
        // stack gap instead of painting over it.
        let both = badge_stack_layout(Some(34.0), true);
        assert_eq!(both.unread_center_dx, Some(23.0));
        assert_eq!(both.mention_center_dx, Some(56.0));
        assert_eq!(both.reserve, 66.0);
        let count_left_dx = 6.0 + 34.0;
        let mention_right_dx = both.mention_center_dx.unwrap() - 10.0;
        assert_eq!(mention_right_dx - count_left_dx, 6.0);
    }
}

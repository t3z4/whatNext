//! Poll bubble geometry and option marks.

/// One poll option row's height for a label laid out to
/// `label_h`: the label, a 5 px gap, the 4 px vote bar and
/// the breathing room under it, floored at the 36 px the
/// one-line row has always taken. Measure and paint share
/// this so the bar can never land on a wrapped second line.
pub(super) fn poll_option_row_h(label_h: f32) -> f32 {
    (label_h + 16.0).max(36.0)
}

/// The native subtitle under a poll question: how many
/// options the viewer may pick, driven by the poll's own
/// multiple flag so a single-choice poll never invites a
/// second pick it would then replace.
pub(super) fn poll_select_hint(multiple: bool) -> String {
    crate::i18n::t(if multiple { "poll.select_multiple" } else { "poll.select_one" })
}

/// Gap between the poll question and its select subtitle,
/// and between the subtitle and the first option row.
pub(super) const POLL_HINT_GAP_TOP: f32 = 2.0;
pub(super) const POLL_HINT_GAP_BOTTOM: f32 = 8.0;

/// The View votes row under a poll's options: a hairline over
/// a 30 px row, the native affordance on a poll that has votes.
pub(super) const POLL_VOTES_ROW_H: f32 = 30.0;
/// One expanded voter row under the View votes row.
pub(super) const POLL_VOTER_ROW_H: f32 = 26.0;

/// The poll block's tail height beyond its options: the View
/// votes row (only when the poll has any votes at all) plus,
/// while expanded, one row per voter the backend exposed.
pub(super) fn poll_votes_block_h(total_votes: u64, voters: usize, open: bool) -> f32 {
    if total_votes == 0 {
        return 0.0;
    }
    POLL_VOTES_ROW_H + if open { voters as f32 * POLL_VOTER_ROW_H } else { 0.0 }
}

/// Whether a quiz's correct answer is revealed to this
/// viewer: the creator always sees it, everyone else only
/// after voting, matching the official client's quiz
/// behavior. A plain poll (no correct answer) never reveals.
pub(super) fn quiz_reveal(correct: Option<usize>, mine: bool, my_votes: &[usize]) -> bool {
    correct.is_some() && (mine || !my_votes.is_empty())
}

/// Paints the mark inside one poll option's box at `pos`:
/// the vote check for an option the viewer picked, and on a
/// revealed quiz the correct option's check (in place of a
/// vote mark when the viewer did not pick it) or a wrong
/// pick's cross instead.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_poll_option_mark(
    painter: &eframe::egui::Painter,
    t: core::theme::Tokens,
    pos: eframe::egui::Pos2,
    reveal: bool,
    correct: Option<usize>,
    opt_idx: usize,
    my_votes: &[usize],
    bubble_color: eframe::egui::Color32,
) {
    // An option the user voted for carries the icon font's
    // check inside its box, the same mark the rest of the
    // app uses.
    if my_votes.contains(&opt_idx) && !(reveal && correct != Some(opt_idx)) {
        crate::icons::draw(
            painter,
            crate::icons::Icon::Check,
            pos,
            crate::icons::SIZE_BADGE,
            crate::theme::rgb(t.accent),
            bubble_color,
        );
    }
    if reveal && correct == Some(opt_idx) && !my_votes.contains(&opt_idx) {
        crate::icons::draw(
            painter,
            crate::icons::Icon::Check,
            pos,
            crate::icons::SIZE_BADGE,
            crate::theme::rgb(t.accent),
            bubble_color,
        );
    } else if reveal && correct != Some(opt_idx) && my_votes.contains(&opt_idx) {
        crate::icons::draw(
            painter,
            crate::icons::Icon::X,
            pos,
            crate::icons::SIZE_BADGE,
            crate::theme::rgb(t.danger),
            bubble_color,
        );
    }
}

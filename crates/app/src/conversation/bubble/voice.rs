//! Voice note bubble geometry: the play pill, the waveform
//! lane, the download slot and the playback speeds.

use eframe::egui::{Pos2, Rect, Vec2};

/// Playback snapshot for one voice message: how far through it the
/// player is, whether it is audibly playing right now, and the rate
/// chosen on the speed pill.
#[derive(Clone, Copy)]
pub(crate) struct VoiceSnap {
    /// Progress through the message, 0.0 to 1.0.
    pub(crate) progress: f32,
    /// True while playing; false while paused mid-message.
    pub(crate) playing: bool,
    /// Playback rate shown on the speed pill (1.0, 1.5 or 2.0).
    pub(crate) speed: f32,
    /// Seconds of the note the output has actually consumed,
    /// read from the playback engine (not derived from the
    /// declared duration).
    pub(crate) elapsed_secs: f32,
}

/// Playback rates the speed pill cycles through, in order.
pub(super) const VOICE_SPEEDS: [f32; 3] = [1.0, 1.5, 2.0];

/// The pill step after `current` (1x to 1.5x to 2x, then back
/// to 1x). Pure: the per-message rates themselves live in the
/// app's playback state (see `App::voice_speed`), this module
/// only owns the pill's geometry and labels.
pub(crate) fn next_voice_speed(current: f32) -> f32 {
    VOICE_SPEEDS.iter().copied().find(|s| *s > current + 0.01).unwrap_or(VOICE_SPEEDS[0])
}

/// The pill step below `current` (2x to 1.5x to 1x, clamped
/// at 1x). Pure, like [`next_voice_speed`].
pub(crate) fn prev_voice_speed(current: f32) -> f32 {
    VOICE_SPEEDS.iter().copied().rev().find(|s| *s < current - 0.01).unwrap_or(VOICE_SPEEDS[0])
}

/// The speed pill's label for a rate: "1x", "1.5x" or "2x".
pub(super) fn speed_label(speed: f32) -> &'static str {
    if (speed - 1.5).abs() < 0.01 {
        "1.5x"
    } else if (speed - 2.0).abs() < 0.01 {
        "2x"
    } else {
        "1x"
    }
}

/// Voice note geometry, shared by the measure, paint and hit-test
/// passes so the speed pill's click target is exactly what is drawn.
/// The kind area is 48 px tall: play disc on the left, waveform and
/// speed pill on the upper row, duration under the waveform.
pub(super) const VOICE_H: f32 = 48.0;
pub(super) const VOICE_PILL_W: f32 = 42.0;
pub(super) const VOICE_PILL_H: f32 = 22.0;

/// The lane the hover chevron owns at the bubble's top-right
/// corner, reserved out of the voice row's right side: the
/// chevron's zone starts 30 px left of the bubble's right edge
/// and the content ends 9 px short of it, so the row's own
/// controls (the speed pill, the download chip) stop 24 px
/// short of the content's right edge, which puts their right
/// edge 3 px clear of the zone, and never sit under the
/// chevron, whose click would otherwise steal theirs.
pub(super) const CHEVRON_LANE: f32 = 24.0;

/// The speed pill's rect for a voice bubble whose content origin is
/// `(x, y)` with inner width `inner_w`.
pub(super) fn voice_pill_rect(x: f32, y: f32, inner_w: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(x + inner_w - CHEVRON_LANE - VOICE_PILL_W, y + 5.0),
        Vec2::new(VOICE_PILL_W, VOICE_PILL_H),
    )
}

/// The waveform strip's rect for a voice bubble whose content
/// origin is `(x, y)` with inner width `inner_w`: the bars start
/// right of the play disc and stop short of the speed pill while a
/// session is active, and short of the download chip while a
/// received note has no session, so the bars never run under
/// either control and read as clipped by the bubble's right edge.
/// Shared by the paint and hit-test passes so
/// seeking lands exactly on the bars the user sees. Vertically it
/// covers the bars (centred on `y + 16`) with a little slack.
pub(super) fn voice_wave_rect(
    x: f32,
    y: f32,
    inner_w: f32,
    session: bool,
    download: bool,
    avatar: bool,
) -> Rect {
    let reserve = if session {
        VOICE_PILL_W + 8.0 + CHEVRON_LANE
    } else if download {
        VOICE_DL + 8.0 + CHEVRON_LANE
    } else {
        0.0
    };
    // The right edge never crosses the left: on a bubble too
    // narrow for the play disc plus the reserve, the strip is
    // empty rather than inverted (an inverted rect panics the
    // playhead clamp in the paint pass).
    let x0 = x + if avatar { 94.0 } else { 52.0 };
    let x1 = (x + inner_w - reserve).max(x0);
    Rect::from_min_max(Pos2::new(x0, y + 4.0), Pos2::new(x1, y + 28.0))
}

/// Whether a voice note counts as played for paint: the
/// persisted played record says so, or a playback session is
/// active for it right now (playback starting records the
/// note at the same dispatch point, so the session leg only
/// covers the frame between the tap and that record landing).
/// Pure, so the dot and fill derivation is testable without a
/// frame.
pub(crate) fn voice_is_played(recorded: bool, has_session: bool) -> bool {
    recorded || has_session
}

/// The waveform progress a voice note paints: the live
/// session's own progress while one is active, the full heard
/// fill for a note the played record names (its session is
/// gone, but it was heard to the end of its last play), and
/// zero for a note nobody has played. Pure, like
/// [`voice_is_played`].
pub(crate) fn voice_paint_progress(recorded: bool, session_progress: Option<f32>) -> f32 {
    match session_progress {
        // The engine's position is bounded by construction,
        // but the paint derivation does not trust it: an
        // out-of-range or non-finite progress paints as the
        // nearest end instead of a waveform filled past its
        // lane or not at all.
        Some(progress) if progress.is_finite() => progress.clamp(0.0, 1.0),
        Some(_) => 0.0,
        None if recorded => 1.0,
        None => 0.0,
    }
}

/// The elapsed seconds a playing note states: the engine's
/// consumed position rounded, never past the note's own
/// stated duration, so the last frame of a 0:09 note does
/// not read 0:10. A note with no stated duration states
/// the position as it is.
pub(super) fn voice_shown_secs(elapsed_secs: f32, total_secs: u32) -> u32 {
    let shown = if elapsed_secs.is_finite() && elapsed_secs > 0.0 {
        elapsed_secs.round() as u32
    } else {
        0
    };
    if total_secs > 0 {
        shown.min(total_secs)
    } else {
        shown
    }
}

/// Whether an incoming voice note wears the unplayed dot:
/// only a note that is not mine and does not count as played
/// (see [`voice_is_played`]) carries it. Pure, like the rest
/// of this derivation.
pub(crate) fn voice_show_unplayed_dot(mine: bool, recorded: bool, has_session: bool) -> bool {
    !mine && !voice_is_played(recorded, has_session)
}

/// The seek fraction for a pointer x inside the waveform strip.
pub(super) fn voice_seek_fraction(wave: Rect, px: f32) -> f32 {
    if wave.width() <= 0.0 {
        return 0.0;
    }
    ((px - wave.left()) / wave.width()).clamp(0.0, 1.0)
}

/// The download chip's rect for an incoming voice note's top-right
/// corner. Hidden while a playback session parks the speed pill
/// there; see the paint and hit-test passes.
pub(super) const VOICE_DL: f32 = 26.0;

pub(super) fn voice_dl_rect(x: f32, y: f32, inner_w: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(x + inner_w - CHEVRON_LANE - VOICE_DL - 2.0, y + 2.0),
        Vec2::splat(VOICE_DL),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_waveform_reserves_the_download_and_speed_slots() {
        let plain = voice_wave_rect(0.0, 0.0, 264.0, false, false, false);
        assert_eq!(plain.right(), 264.0);
        let with_dl = voice_wave_rect(0.0, 0.0, 264.0, false, true, false);
        assert_eq!(with_dl.right(), 264.0 - VOICE_DL - 8.0 - CHEVRON_LANE);
        let with_pill = voice_wave_rect(0.0, 0.0, 264.0, true, false, false);
        assert_eq!(with_pill.right(), 264.0 - VOICE_PILL_W - 8.0 - CHEVRON_LANE);
        let with_avatar = voice_wave_rect(0.0, 0.0, 264.0, false, false, true);
        assert_eq!(with_avatar.left(), 94.0, "the avatar head shifts the waveform lane");
    }

    #[test]
    fn played_state_derives_from_the_record_not_the_session() {
        // No record and no session: unplayed, no fill, dot on.
        assert!(!voice_is_played(false, false));
        assert_eq!(voice_paint_progress(false, None), 0.0);
        assert!(voice_show_unplayed_dot(false, false, false));
        // A live session: played, its own progress, dot off.
        assert!(voice_is_played(false, true));
        assert_eq!(voice_paint_progress(false, Some(0.4)), 0.4);
        assert!(!voice_show_unplayed_dot(false, false, true));
        // The session ended (or another note took it, or the
        // app restarted): the record alone keeps the note
        // played, its heard fill full, and the dot off.
        assert!(voice_is_played(true, false));
        assert_eq!(voice_paint_progress(true, None), 1.0);
        assert!(!voice_show_unplayed_dot(false, true, false));
        // A new session on a recorded note follows the engine.
        assert_eq!(voice_paint_progress(true, Some(0.25)), 0.25);
        // Own notes never wear the dot, played or not.
        assert!(!voice_show_unplayed_dot(true, false, false));
        // Out-of-range session progress paints at the
        // nearest end, never past the lane.
        assert_eq!(voice_paint_progress(false, Some(1.4)), 1.0);
        assert_eq!(voice_paint_progress(false, Some(-0.2)), 0.0);
        assert_eq!(voice_paint_progress(false, Some(f32::NAN)), 0.0);
    }

    #[test]
    fn elapsed_display_never_passes_the_stated_duration() {
        assert_eq!(voice_shown_secs(3.4, 9), 3);
        assert_eq!(voice_shown_secs(3.6, 9), 4);
        assert_eq!(voice_shown_secs(9.6, 9), 9, "the last frame stays at the duration");
        assert_eq!(voice_shown_secs(9.6, 0), 10, "no stated duration, no clamp");
        assert_eq!(voice_shown_secs(f32::NAN, 9), 0);
        assert_eq!(voice_shown_secs(-1.0, 9), 0);
    }

    #[test]
    fn voice_waveform_never_inverts_on_a_narrow_bubble() {
        // Inner width below the play disc plus the download
        // reserve: the strip collapses to empty at its left
        // edge instead of inverting (the paint pass clamps the
        // playhead into this rect, and an inverted clamp
        // panics).
        let wave = voice_wave_rect(10.0, 0.0, 40.0, false, true, false);
        assert_eq!(wave.left(), 62.0);
        assert_eq!(wave.right(), wave.left());
        assert_eq!(wave.width(), 0.0);
        // The clamp the paint pass performs is panic-free on it.
        let _ = 20.0_f32.clamp(wave.left(), wave.right());
    }
}

//! Central motion system: one place owns how every surface
//! moves, so the whole app has one motion feel.
//!
//! Philosophy: motion explains spatial relationship. A surface
//! morphs from the thing that opened it (its anchor, its row,
//! its previous geometry) toward its resting geometry, and it
//! travels on a damped spring, never on a linear ramp and
//! never as a fade in place. Springs are interruptible: closing
//! a surface mid-entrance, or retargeting a width mid-glide,
//! keeps the current value and velocity, so direction changes
//! never jump or restart from a dead stop. The spring is
//! evaluated in closed form from its start state, so the value
//! at a time is exact at any frame rate and costs one
//! exponential and at most one sine/cosine pair per surface
//! per frame. The duration tokens below stay as the WA-sourced
//! spans the presets are tuned to land near; they no longer
//! cut a run off at a hard deadline, which is what made the
//! old fixed-duration tweens land stiffly.
//!
//! The Advanced Animations switch is published into the egui
//! context once per frame ([`set_enabled`]); every helper in
//! `anim` and every run here reads it, so off means every
//! surface lands in its end state on the same frame, app-wide.
//!
//! Repaint discipline: an animation requests the next repaint
//! (the display's own cadence, via `request_repaint`) only
//! while it runs. A timed `request_repaint_after` would cap
//! the run below the refresh rate and step it visibly, so no
//! run here uses one. When nothing is animating, nothing asks
//! for repaints and egui idles as usual; the tests at the
//! bottom of this file prove a run reaches a terminal
//! no-repaint state.

/// Standard durations in milliseconds. Everything animated in the
/// app picks one of these; surfaces do not invent their own. The
/// menu, modal, panel and wash spans are sourced from WA Web's
/// own stylesheet (the vendored build audited in
/// whatNext-scratch/slicing-motion-audit/REPORT.md): the signature
/// easing cubic-bezier(.1,.82,.25,1) runs its transform and
/// opacity transitions at .3s, the small-surface duration token
/// is .2s, and the exit span is the .15s duration class. Spans
/// with no WA source yet (theme blend, badge pop) keep
/// their earlier values and are marked as such where defined.
/// Exits run shorter than entrances so closing feels decisive
/// instead of lagging behind the pointer.
pub mod dur {
    /// Menu and popup entrances: WA Web's .2s small-surface
    /// duration token (--x1f8z2tz in the vendored stylesheet).
    pub const FADE: f64 = 200.0;
    /// Popup and menu exits: shorter than the entrance, on WA
    /// Web's .15s duration class.
    pub const EXIT: f64 = 150.0;
    /// The shared confirmation modal: WA Web's modal family runs
    /// at .3s (the backdrop declaration is visibility and opacity
    /// at .3s on the signature easing).
    pub const MODAL: f64 = 300.0;
    /// Left-panel page drills: WA Web's panel family transitions
    /// transform at .3s on the signature easing.
    pub const PANEL: f64 = 300.0;
    /// The right dock's width glide. (The media picker's
    /// entrance no longer spends this span: its invented
    /// 12 px rise over 180 ms had no WA source, so
    /// the picker fades on the sourced FADE token instead.)
    pub const SLIDE: f64 = 180.0;
    /// Panel drills and the switch thumb slide. (The chat-switch
    /// fade that also spent this span is removed,
    /// switching chats cuts instantly, like native.)
    pub const SWITCH: f64 = 180.0;
    /// Hover washes on rows and chips: WA Web's background-color
    /// transitions run at .15s ease.
    pub const HOVER: f64 = 150.0;
    /// Pressed washes and the press scale: WA Web's WDS press
    /// motion runs transform at .12s (the pressTransformDuration
    /// token).
    pub const PRESS: f64 = 120.0;
    /// The scroll-to-bottom button fading in or out.
    pub const REVEAL: f64 = 180.0;
    /// The segmented control's seat glide between detents.
    /// No WA source yet; the value the control already used,
    /// named here so the call site invents no span.
    pub const SEAT: f64 = 280.0;
}

/// Scale and distance tokens. Durations live in `dur` above;
/// these are the dimensionless or pixel values the same
/// treatments need, so call sites never invent them.
/// Press dip for the shared button: WA Web's WDS press scale
/// for medium elements is 0.96 (pressTransformScaleMedium).
pub const PRESS_SCALE: f32 = 0.96;
/// Menu entrance: WA Web's menu keyframe (xk3v6an-B in the
/// vendored stylesheet) fades in while rising 8 px and scaling
/// from 0.96 to 1.
pub const MENU_SLIDE_PX: f32 = 8.0;
/// Menu entrance start scale (see MENU_SLIDE_PX).
pub const MENU_SCALE: f32 = 0.96;
/// Generic popup entrance start scale: WA Web's popover
/// keyframe (x1k48ry3-B) fades in while scaling from 0.95 to 1,
/// with no rise.
pub const POPUP_SCALE: f32 = 0.95;
/// Modal panel entrance rise: WA Web's modal keyframes
/// (x1k870oc-B, x1n29qb0-B) fade in while rising 20 px to rest.
pub const MODAL_RISE_PX: f32 = 20.0;

/// Pulse rates for the continuous sine pulses: the multiplier on
/// the egui clock (seconds) inside `sin`, so a larger value
/// breathes faster. They live here like every other motion
/// parameter, so a surface never invents its own tempo.
/// The recording bar's live dot: a soft two-beat breathing pace
/// that reads as recording without a hard blink.
pub const RECORDING_PULSE_RATE: f64 = 2.4;
/// The recording bar's repaint cadence while it is mounted:
/// the pulse, the running timer and the level waveform all
/// read live state, so the bar wakes on this pace instead of
/// freezing after its entrance (or spinning at display
/// rate). Animations off rests the pulse; the timer and
/// levels still wake on the same cadence.
pub const RECORDING_REPAINT_MS: u64 = 50;
/// The ringing call's accept-disc ring: one breathing cycle
/// on this span, repainted on the spinner's cadence rather
/// than every display frame.
pub const CALL_RING_CYCLE_SECS: f64 = 1.6;
/// The shared spinner's turn period and repaint cadence: a
/// 50 ms wake keeps the arc turning smoothly at a fifth of
/// the frame cost of an immediate repaint.
pub const SPINNER_PERIOD_SECS: f64 = 0.9;
pub const SPINNER_REPAINT_MS: u64 = 50;
/// Typing-indicator wave rate (radians per second) and its
/// repaint cadence: a pulse rate is a motion parameter
/// (design standard section 14), so draw code carries no
/// local tempo literals.
pub const TYPING_WAVE_RATE: f64 = 3.2;
pub const TYPING_REPAINT_MS: u64 = 33;
/// The status viewer's progress segment repaint cadence: a
/// segment a few hundred points wide over a five-second item
/// grows about a point per wake at this pace, so the fill
/// reads as continuous without repainting at display rate
/// for the item's whole span.
pub const STATUS_PROGRESS_REPAINT_MS: u64 = 50;

/// The locate highlight (search and starred jumps): an accent
/// wash over the target message that fades across this span,
/// long enough to survive the scroll travel to it. With
/// animation off the wash rests at a steady alpha for the
/// same span instead of fading, and the caller wakes once
/// for its end rather than repainting every frame.
pub const LOCATE_HIGHLIGHT_SECS: f64 = 1.8;

/// The wash alpha for a locate highlight `elapsed` seconds
/// in, or `None` once the span is over.
#[must_use]
pub fn locate_highlight_alpha(elapsed: f64, animated: bool) -> Option<u8> {
    if !(0.0..LOCATE_HIGHLIGHT_SECS).contains(&elapsed) {
        return None;
    }
    if animated {
        Some(((1.0 - elapsed / LOCATE_HIGHLIGHT_SECS) * 70.0) as u8)
    } else {
        Some(40)
    }
}

/// The scroll travel for a locate jump and the
/// scroll-to-bottom request: one speed and duration clamp
/// for both, so every programmed scroll in the stream moves
/// alike. `None` with animation off: the caller cuts
/// straight to the target, the end state the travel would
/// have landed on.
#[must_use]
pub fn scroll_animation(ctx: &egui::Context) -> Option<egui::style::ScrollAnimation> {
    enabled(ctx)
        .then(|| egui::style::ScrollAnimation::new(2600.0, egui::emath::Rangef::new(0.18, 0.22)))
}

/// The shared easing input rule: `t` clamps to [0, 1], and a
/// non-finite `t` (a clock that has not produced a real frame
/// time yet) reads as the start of the run, never as NaN
/// geometry downstream.
fn clamp_t(t: f64) -> f64 {
    if t.is_nan() {
        0.0
    } else {
        t.clamp(0.0, 1.0)
    }
}

/// Ease-out cubic: fast start, gentle landing. `t` is clamped to
/// [0, 1]; the endpoints are exact.
#[must_use]
pub fn ease_out_cubic(t: f64) -> f64 {
    let t = clamp_t(t);
    1.0 - (1.0 - t).powi(3)
}

/// Ease-out circ: a very fast attack and a long soft tail. The
/// house curve for menus and popovers, which should feel like
/// they spring from their trigger and settle, never drift.
#[must_use]
pub fn ease_out_circ(t: f64) -> f64 {
    let t = clamp_t(t);
    (1.0 - (t - 1.0).powi(2)).sqrt()
}

/// Evaluates a CSS cubic-bezier(x1, y1, x2, y2) easing at `t`:
/// solves the curve's x parameter for `t` (Newton iterations
/// with a bisection fallback) and returns the y value. `t` is
/// clamped to [0, 1] and the endpoints are exact, like every
/// easing in this module.
#[must_use]
pub fn cubic_bezier_ease(x1: f64, y1: f64, x2: f64, y2: f64, t: f64) -> f64 {
    let t = clamp_t(t);
    if ![x1, y1, x2, y2].iter().all(|v| v.is_finite()) {
        // A curve with a non-finite control point has no
        // shape to solve; linear progress is the honest
        // fallback and keeps the endpoints exact.
        return t;
    }
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    // One axis of the curve with control points 0, p1, p2, 1.
    let axis = |u: f64, p1: f64, p2: f64| {
        let v = 1.0 - u;
        3.0 * v * v * u * p1 + 3.0 * v * u * u * p2 + u * u * u
    };
    let slope = |u: f64, p1: f64, p2: f64| {
        let v = 1.0 - u;
        3.0 * v * v * p1 + 6.0 * v * u * (p2 - p1) + 3.0 * u * u * (1.0 - p2)
    };
    let mut u = t;
    for _ in 0..8 {
        let err = axis(u, x1, x2) - t;
        if err.abs() < 1e-6 {
            break;
        }
        let d = slope(u, x1, x2);
        if d.abs() < 1e-6 {
            break;
        }
        u = (u - err / d).clamp(0.0, 1.0);
    }
    if (axis(u, x1, x2) - t).abs() > 1e-4 {
        // Newton did not settle (near-flat slope): bisect, which
        // always converges on a monotonic x axis.
        let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
        for _ in 0..32 {
            u = (lo + hi) / 2.0;
            if axis(u, x1, x2) < t {
                lo = u;
            } else {
                hi = u;
            }
        }
    }
    axis(u, y1, y2)
}

/// WA Web's signature easing, the --xi237gd token in the
/// vendored stylesheet: cubic-bezier(.1,.82,.25,1). It is the
/// curve WA runs its panel slides, drawer transitions and modal
/// backdrop fades on, and now the curve our menus, popups,
/// modals and panel drills run on.
#[must_use]
pub fn ease_wa_signature(t: f64) -> f64 {
    cubic_bezier_ease(0.1, 0.82, 0.25, 1.0, t)
}

/// WA Web's WDS press easing, the pressTransformTimingFunction
/// token: cubic-bezier(.2,0,0,1). Runs the press scale.
#[must_use]
pub fn ease_wa_press(t: f64) -> f64 {
    cubic_bezier_ease(0.2, 0.0, 0.0, 1.0, t)
}

/// Whether interface animation is on, published by the app
/// once per frame from the Advanced Animations switch. Stored
/// in egui temp data so the free-function helpers in `anim`
/// (which have no App access) read the same truth as the
/// surfaces that hold an [`Anim`] slot. Defaults to on, so a
/// surface drawn before the first publish still animates.
pub fn set_enabled(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("motion_enabled"), on));
}

/// The published Animations switch; see [`set_enabled`].
#[must_use]
pub fn enabled(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::unique("motion_enabled"))).unwrap_or(true)
}

/// One damped-spring tuning: stiffness `k` (the square of the
/// natural frequency) and damping ratio `zeta` (1 is critically
/// damped, below 1 overshoots). Presets are tuned so a 0 to 1
/// run reads as settled near the WA duration token of its
/// surface family, with the long soft tail a spring lands on
/// instead of a tween's hard stop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    pub stiffness: f64,
    pub zeta: f64,
}

impl Spring {
    /// Menus, popups, hover and press washes: fast attack, a
    /// whisper of overshoot, settled around the FADE span.
    pub const SNAPPY: Spring = Spring { stiffness: 520.0, zeta: 0.92 };
    /// Modals, panel drills and the dock glide: the MODAL and
    /// PANEL span, critically damped so a large surface never
    /// bounces past its seat.
    pub const GENTLE: Spring = Spring { stiffness: 300.0, zeta: 1.0 };
    /// Selection discs and pills morphing between seats: a
    /// small visible overshoot (about 2 percent) so the disc
    /// reads as one object travelling, not two discs swapping.
    pub const SUBTLE_BOUNCE: Spring = Spring { stiffness: 420.0, zeta: 0.78 };
    /// Exits: stiffer than any entrance, so closing feels
    /// decisive and never lags behind the pointer.
    pub const EXIT: Spring = Spring { stiffness: 760.0, zeta: 1.0 };
    /// Hover washes: settled near the HOVER span.
    pub const HOVER: Spring = Spring { stiffness: 900.0, zeta: 1.0 };
    /// Press washes and the press scale: settled near PRESS.
    pub const PRESS: Spring = Spring { stiffness: 1400.0, zeta: 1.0 };

    /// The spring whose settle lands near `duration_ms`, for
    /// the duration-token call sites ([`Anim::start`]): the
    /// natural frequency is chosen so the run is about 99
    /// percent home at the token, clamped to the range the
    /// presets occupy so no token invents a new feel.
    #[must_use]
    pub fn for_duration_ms(duration_ms: f64) -> Spring {
        let secs = (duration_ms / 1000.0).max(0.001);
        let omega = (6.0 / secs).clamp(14.0, 38.0);
        Spring { stiffness: omega * omega, zeta: 0.96 }
    }
}

/// A geometry morph between two seats: position, size, corner
/// radius and opacity travel together on one spring progress,
/// so a surface reads as the same object changing shape (the
/// snackbar card resizing between notices, a selection pill
/// moving between tabs) instead of one shape vanishing and
/// another appearing. `p` may overshoot slightly on a
/// [`Spring::SUBTLE_BOUNCE`] run; opacity and radius clamp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Morph {
    pub rect: egui::Rect,
    pub radius: f32,
    pub opacity: f32,
}

impl Morph {
    #[must_use]
    pub fn new(rect: egui::Rect, radius: f32, opacity: f32) -> Self {
        Self { rect, radius, opacity }
    }

    /// This morph travelled `p` of the way toward `to`.
    #[must_use]
    pub fn toward(self, to: Morph, p: f32) -> Morph {
        let p = if p.is_nan() { 0.0 } else { p };
        let lerp = |a: f32, b: f32| a + (b - a) * p;
        Morph {
            rect: egui::Rect::from_min_max(
                egui::pos2(
                    lerp(self.rect.min.x, to.rect.min.x),
                    lerp(self.rect.min.y, to.rect.min.y),
                ),
                egui::pos2(
                    lerp(self.rect.max.x, to.rect.max.x),
                    lerp(self.rect.max.y, to.rect.max.y),
                ),
            ),
            radius: lerp(self.radius, to.radius).max(0.0),
            opacity: {
                let opacity = lerp(self.opacity, to.opacity);
                if opacity.is_nan() {
                    0.0
                } else {
                    opacity.clamp(0.0, 1.0)
                }
            },
        }
    }
}

/// One running animation: a damped spring from a start value
/// and velocity toward a target, evaluated in closed form at
/// absolute time (seconds, from the egui input clock), so it
/// is frame-rate independent and exact after a dropped frame.
/// Retargeting ([`Anim::retarget`]) starts a new run from the
/// current value and velocity, which is what makes every
/// surface interruptible mid-flight with no jump and no dead
/// stop. A zero-duration or disabled run rests at its target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anim {
    start: f64,
    from: f64,
    velocity: f64,
    target: f64,
    spring: Spring,
    instant: bool,
}

impl Anim {
    /// Starts a 0 to 1 run at `now` on the spring tuned to the
    /// `duration_ms` token (see [`Spring::for_duration_ms`]).
    /// A zero duration rests at 1 immediately.
    #[must_use]
    pub fn start(now: f64, duration_ms: f64) -> Self {
        Self {
            start: now,
            from: 0.0,
            velocity: 0.0,
            target: 1.0,
            spring: Spring::for_duration_ms(duration_ms),
            instant: duration_ms <= 0.0,
        }
    }

    /// Starts a run from `from` with `velocity` toward
    /// `target` on `spring`. The general form behind every
    /// retarget and every scalar glide.
    #[must_use]
    pub fn spring_to(now: f64, from: f64, velocity: f64, target: f64, spring: Spring) -> Self {
        // A run built from non-finite inputs (a geometry read
        // before first layout, a clock that has not started)
        // must still settle somewhere real instead of painting
        // NaN forever: the target falls back to the start
        // value, the start and velocity to rest at the target,
        // and the spring to the snappy preset's shape.
        let target = if target.is_finite() {
            target
        } else if from.is_finite() {
            from
        } else {
            0.0
        };
        let from = if from.is_finite() { from } else { target };
        let velocity = if velocity.is_finite() { velocity } else { 0.0 };
        let spring = Spring {
            stiffness: if spring.stiffness.is_finite() && spring.stiffness > 0.0 {
                spring.stiffness
            } else {
                Spring::SNAPPY.stiffness
            },
            zeta: if spring.zeta.is_finite() {
                spring.zeta.clamp(0.5, 2.0)
            } else {
                Spring::SNAPPY.zeta
            },
        };
        Self { start: now, from, velocity, target, spring, instant: false }
    }

    /// A run already at rest on `value`.
    #[must_use]
    pub fn resting(value: f64) -> Self {
        Self {
            start: 0.0,
            from: value,
            velocity: 0.0,
            target: value,
            spring: Spring::SNAPPY,
            instant: true,
        }
    }

    /// The spring's value and velocity at `now`, in closed
    /// form. Before the start time the start state holds.
    #[must_use]
    pub fn state_at(&self, now: f64) -> (f64, f64) {
        if self.instant {
            return (self.target, 0.0);
        }
        let t = (now - self.start).max(0.0);
        if t >= 30.0 {
            // Long past any settle (and the only finite answer
            // for an infinite clock): the closed form would
            // multiply an underflowed exponential by an
            // unbounded polynomial and return NaN.
            return (self.target, 0.0);
        }
        let omega = self.spring.stiffness.sqrt();
        let zeta = self.spring.zeta;
        let a = self.from - self.target;
        if (zeta - 1.0).abs() < 1e-9 {
            // Critically damped: x = target + e^-wt (A + B t).
            let b = self.velocity + omega * a;
            let e = (-omega * t).exp();
            (self.target + e * (a + b * t), e * (b - omega * (a + b * t)))
        } else if zeta < 1.0 {
            // Underdamped: decaying oscillation around target.
            let wd = omega * (1.0 - zeta * zeta).sqrt();
            let b = (self.velocity + zeta * omega * a) / wd;
            let e = (-zeta * omega * t).exp();
            let (sin, cos) = (wd * t).sin_cos();
            let x = self.target + e * (a * cos + b * sin);
            let v = e * ((b * wd - zeta * omega * a) * cos - (a * wd + zeta * omega * b) * sin);
            (x, v)
        } else {
            // Overdamped: two real roots, no oscillation.
            let disc = omega * (zeta * zeta - 1.0).sqrt();
            let (r1, r2) = (-zeta * omega + disc, -zeta * omega - disc);
            let c1 = (self.velocity - r2 * a) / (r1 - r2);
            let c2 = a - c1;
            let (e1, e2) = ((r1 * t).exp(), (r2 * t).exp());
            (self.target + c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
        }
    }

    /// A new run toward `target` on `spring`, starting from
    /// this run's value and velocity at `now`: the interrupt
    /// and retarget primitive. Direction flips keep their
    /// momentum instead of restarting from rest.
    #[must_use]
    pub fn retarget(&self, now: f64, target: f64, spring: Spring) -> Self {
        let (value, velocity) = self.state_at(now);
        Self::spring_to(now, value, velocity, target, spring)
    }

    /// The run's target value.
    #[must_use]
    pub fn target(&self) -> f64 {
        self.target
    }

    /// Eased progress at `now`. The spring value itself, not
    /// clamped: a subtle-bounce run overshoots a little past
    /// its target, which geometry callers want and opacity
    /// callers clamp (see [`Morph::toward`]). Callers that
    /// need a strict 0..1 factor clamp at their paint site.
    #[must_use]
    pub fn progress(&self, now: f64) -> f32 {
        self.state_at(now).0 as f32
    }

    /// Whether the spring has settled at `now`: close enough
    /// to the target and slow enough that the remaining travel
    /// is invisible, with a hard cap so a pathological run
    /// still terminates. The thresholds scale with the run's
    /// travel: a tenth of a percent of the span (and two
    /// percent of the span per second of remaining velocity),
    /// floored at the 0..1 values. A fixed absolute threshold
    /// kept a 440 pt dock glide requesting repaints long after
    /// its remaining travel dropped under half a point, which
    /// is repaint work nobody can see.
    #[must_use]
    pub fn done(&self, now: f64) -> bool {
        if self.instant {
            return true;
        }
        if now - self.start > 2.0 {
            return true;
        }
        let span = (self.from - self.target).abs();
        let (value, velocity) = self.state_at(now);
        (value - self.target).abs() < (span * 0.001).max(0.001)
            && velocity.abs() < (span * 0.02).max(0.02)
    }

    /// Whether the animation still needs repaints at `now`. This
    /// is the repaint-discipline invariant: false forever after
    /// settling.
    #[must_use]
    pub fn needs_repaint(&self, now: f64) -> bool {
        !self.done(now)
    }

    /// Approximate remaining time in milliseconds, for callers
    /// scheduling around a run. The drive path itself requests
    /// the next display frame, never a timed wake.
    #[must_use]
    pub fn remaining_ms(&self, now: f64) -> u64 {
        if self.done(now) {
            return 0;
        }
        let omega = self.spring.stiffness.sqrt().max(1.0);
        let settle = self.start + 7.0 / omega;
        ((settle - now) * 1000.0).clamp(0.0, 2000.0).ceil() as u64
    }

    /// Progress on a caller-chosen easing curve. Kept for the
    /// panel-family call sites that named the WA signature
    /// curve: the spring supersedes the curve (its velocity
    /// profile is the signature curve's fast attack and long
    /// tail, with interruptibility the curve cannot offer), so
    /// the curve argument no longer shapes the run.
    #[must_use]
    pub fn progress_with(&self, now: f64, _ease: fn(f64) -> f64) -> f32 {
        self.progress(now)
    }

    /// [`Self::drive`] for the panel-family call sites; see
    /// [`Self::progress_with`] for why the curve is inert.
    pub fn drive_with(
        slot: &mut Option<Anim>,
        ctx: &egui::Context,
        now: f64,
        _ease: fn(f64) -> f64,
    ) -> f32 {
        Self::drive(slot, ctx, now)
    }

    /// Drives one animation slot for this frame: returns the
    /// progress to render with, requests the next display frame
    /// while running (never a timed wake, which would cap the
    /// run below the refresh rate and step it), and clears the
    /// slot once settled so an idle app never keeps repainting
    /// for a dead animation. With animation disabled the slot
    /// lands on its target and clears.
    pub fn drive(slot: &mut Option<Anim>, ctx: &egui::Context, now: f64) -> f32 {
        let Some(anim) = *slot else {
            return 1.0;
        };
        if !enabled(ctx) {
            *slot = None;
            return anim.target as f32;
        }
        let p = anim.progress(now);
        if anim.needs_repaint(now) {
            ctx.request_repaint();
        } else {
            *slot = None;
            return anim.target as f32;
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_endpoints_are_exact_and_monotonic() {
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert_eq!(ease_out_cubic(-2.0), 0.0, "clamped below");
        assert_eq!(ease_out_cubic(2.0), 1.0, "clamped above");
        let mut prev = 0.0;
        for i in 0..=20 {
            let v = ease_out_cubic(f64::from(i) / 20.0);
            assert!(v >= prev, "monotonic at step {i}");
            prev = v;
        }
    }

    #[test]
    fn circ_endpoints_are_exact_and_it_outruns_cubic_early() {
        assert_eq!(ease_out_circ(0.0), 0.0);
        assert_eq!(ease_out_circ(1.0), 1.0);
        assert_eq!(ease_out_circ(-2.0), 0.0, "clamped below");
        assert_eq!(ease_out_circ(2.0), 1.0, "clamped above");
        // The circ attack is faster than cubic in the first half.
        assert!(ease_out_circ(0.25) > ease_out_cubic(0.25));
        let mut prev = 0.0;
        for i in 0..=20 {
            let v = ease_out_circ(f64::from(i) / 20.0);
            assert!(v >= prev, "monotonic at step {i}");
            prev = v;
        }
    }

    #[test]
    fn wa_curves_have_exact_endpoints_and_are_monotonic() {
        for curve in [ease_wa_signature, ease_wa_press] {
            assert_eq!(curve(0.0), 0.0);
            assert_eq!(curve(1.0), 1.0);
            assert_eq!(curve(-1.0), 0.0, "clamped below");
            assert_eq!(curve(2.0), 1.0, "clamped above");
            let mut prev = 0.0;
            for i in 0..=40 {
                let v = curve(f64::from(i) / 40.0);
                assert!(v >= prev - 1e-9, "monotonic at step {i}: {v} after {prev}");
                assert!((0.0..=1.0).contains(&v), "in range at step {i}");
                prev = v;
            }
        }
        // The signature curve attacks fast: past halfway by the
        // quarter mark, the long tail WA's panels settle on.
        assert!(ease_wa_signature(0.25) > 0.5);
        // The linear bezier (0,0,1,1) is the identity.
        for i in 0..=10 {
            let t = f64::from(i) / 10.0;
            assert!((cubic_bezier_ease(0.0, 0.0, 1.0, 1.0, t) - t).abs() < 1e-4);
        }
    }

    #[test]
    fn animation_completes_and_stops_requesting_repaints() {
        let anim = Anim::start(10.0, 200.0);
        assert_eq!(anim.progress(10.0), 0.0);
        assert!(anim.progress(10.1) > 0.0 && anim.progress(10.1) < 1.0);
        assert!(anim.needs_repaint(10.1), "still running mid-way");
        assert!(anim.done(10.6), "settled well inside the cap");
        assert!(!anim.needs_repaint(10.6), "terminal: no repaint at completion");
        assert!(!anim.needs_repaint(99.0), "and never again after");
        assert!((anim.progress(99.0) - 1.0).abs() < 1e-6);
        // A zero-duration run is complete from the first frame.
        let instant = Anim::start(3.0, 0.0);
        assert!(instant.done(3.0));
        assert!(!instant.needs_repaint(3.0));
        assert_eq!(instant.progress(3.0), 1.0);
    }

    #[test]
    fn spring_presets_settle_near_their_wa_spans() {
        // Each preset is most of the way home inside its WA
        // span and settled (the done threshold) shortly after,
        // with the soft tail instead of a hard stop.
        for (spring, span) in [
            (Spring::SNAPPY, 0.20),
            (Spring::GENTLE, 0.30),
            (Spring::EXIT, 0.15),
            (Spring::HOVER, 0.15),
            (Spring::PRESS, 0.12),
        ] {
            let run = Anim::spring_to(0.0, 0.0, 0.0, 1.0, spring);
            assert!(run.progress(span) > 0.85, "{spring:?} at its span: {}", run.progress(span));
            assert!(run.done(span * 2.5), "{spring:?} settled by 2.5 spans");
        }
        // The subtle bounce overshoots a little, never a lot.
        let bounce = Anim::spring_to(0.0, 0.0, 0.0, 1.0, Spring::SUBTLE_BOUNCE);
        let peak = (0..=100).map(|i| bounce.progress(f64::from(i) / 200.0)).fold(0.0_f32, f32::max);
        assert!(peak > 1.005 && peak < 1.05, "subtle overshoot, got {peak}");
        // Critically damped presets never overshoot.
        let gentle = Anim::spring_to(0.0, 0.0, 0.0, 1.0, Spring::GENTLE);
        assert!((0..=100).all(|i| gentle.progress(f64::from(i) / 200.0) <= 1.0));
    }

    #[test]
    fn retargeting_keeps_value_and_velocity() {
        // Closing a popup mid-entrance: the exit run starts
        // exactly where the entrance had reached, still moving
        // outward, so it decelerates and returns instead of
        // jumping or restarting from a dead stop.
        let enter = Anim::spring_to(0.0, 0.0, 0.0, 1.0, Spring::SNAPPY);
        let (value, velocity) = enter.state_at(0.08);
        assert!(value > 0.3 && velocity > 1.0, "mid-flight: {value}, {velocity}");
        let exit = enter.retarget(0.08, 0.0, Spring::EXIT);
        let (exit_value, exit_velocity) = exit.state_at(0.08);
        assert!((exit_value - value).abs() < 1e-9, "no value jump");
        assert!((exit_velocity - velocity).abs() < 1e-9, "no velocity jump");
        assert!(exit.progress(0.10) > exit.progress(0.08), "momentum carries it out first");
        assert!(exit.done(0.6), "and it still settles home");
        // A width glide retargeted mid-flight behaves the same
        // at pixel scale.
        let dock = Anim::spring_to(0.0, 0.0, 0.0, 440.0, Spring::GENTLE);
        let turned = dock.retarget(0.1, 0.0, Spring::EXIT);
        assert!((turned.state_at(0.1).0 - dock.state_at(0.1).0).abs() < 1e-9);
        assert!(turned.done(1.0));
    }

    #[test]
    fn pixel_scale_runs_settle_without_invisible_repaint_tail() {
        // A dock-width glide: still travelling at a third of a
        // second, settled once the remaining travel is under
        // half a point, instead of repainting until the error
        // reaches a thousandth of a point.
        let dock = Anim::spring_to(0.0, 0.0, 0.0, 440.0, Spring::GENTLE);
        assert!(!dock.done(0.35), "mid-glide at {}", dock.progress(0.35));
        assert!(dock.done(0.6), "settled at {}", dock.progress(0.6));
        assert!((dock.progress(0.6) - 440.0).abs() < 0.5, "snap is sub-point");
        assert!(!dock.needs_repaint(0.6));
        // The 0..1 thresholds are unchanged by the scaling.
        let fade = Anim::spring_to(0.0, 0.0, 0.0, 1.0, Spring::SNAPPY);
        assert!(!fade.done(0.1));
        assert!(fade.done(0.6));
    }

    #[test]
    fn locate_highlight_rests_steady_with_animation_off() {
        assert_eq!(locate_highlight_alpha(0.0, true), Some(70));
        assert_eq!(locate_highlight_alpha(0.9, true), Some(35));
        assert_eq!(locate_highlight_alpha(0.0, false), Some(40));
        assert_eq!(locate_highlight_alpha(1.7, false), Some(40), "steady, not fading");
        assert_eq!(locate_highlight_alpha(1.8, true), None);
        assert_eq!(locate_highlight_alpha(1.8, false), None);
        assert_eq!(locate_highlight_alpha(-0.1, true), None);
        // The programmed scroll exists only with animation on.
        let ctx = egui::Context::default();
        assert!(scroll_animation(&ctx).is_some());
        set_enabled(&ctx, false);
        assert!(scroll_animation(&ctx).is_none());
        set_enabled(&ctx, true);
    }

    #[test]
    fn morph_travels_geometry_radius_and_opacity_together() {
        let from = Morph::new(
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(40.0, 40.0)),
            20.0,
            0.0,
        );
        let to = Morph::new(
            egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(320.0, 200.0)),
            16.0,
            1.0,
        );
        let mid = from.toward(to, 0.5);
        assert_eq!(mid.rect.min, egui::pos2(50.0, 25.0));
        assert_eq!(mid.rect.max, egui::pos2(230.0, 145.0));
        assert_eq!(mid.radius, 18.0);
        assert_eq!(mid.opacity, 0.5);
        // Overshoot moves geometry past the seat but opacity
        // and radius stay in range.
        let over = from.toward(to, 1.02);
        assert!(over.rect.min.x > 100.0);
        assert_eq!(over.opacity, 1.0);
        assert!(over.radius >= 0.0);
    }

    #[test]
    fn non_finite_inputs_settle_instead_of_painting_nan() {
        // Easing inputs: NaN reads as the start, infinities
        // clamp to the endpoints, and a bezier with a
        // non-finite control point falls back to linear.
        assert_eq!(ease_out_cubic(f64::NAN), 0.0);
        assert_eq!(ease_out_circ(f64::NAN), 0.0);
        assert_eq!(ease_wa_signature(f64::NAN), 0.0);
        assert_eq!(ease_out_cubic(f64::INFINITY), 1.0);
        assert_eq!(ease_out_cubic(f64::NEG_INFINITY), 0.0);
        assert_eq!(cubic_bezier_ease(f64::NAN, 0.0, 1.0, 1.0, 0.25), 0.25);
        assert_eq!(cubic_bezier_ease(0.0, f64::INFINITY, 1.0, 1.0, 0.75), 0.75);

        // A spring run built from non-finite values still
        // settles on a real number and stops repainting.
        let run = Anim::spring_to(0.0, f64::NAN, f64::INFINITY, 1.0, Spring::SNAPPY);
        assert!(run.progress(0.1).is_finite());
        assert!(run.done(1.0));
        let targetless = Anim::spring_to(0.0, 5.0, 0.0, f64::NAN, Spring::SNAPPY);
        assert_eq!(targetless.target(), 5.0);
        assert!(targetless.done(0.0), "already home");
        let shapeless =
            Anim::spring_to(0.0, 0.0, 0.0, 1.0, Spring { stiffness: f64::NAN, zeta: -3.0 });
        assert!(shapeless.progress(0.1).is_finite());
        assert!(shapeless.done(1.0));

        // An infinite or far-future clock reads as settled,
        // not as NaN from an underflowed exponential.
        let run = Anim::spring_to(0.0, 0.0, 0.0, 440.0, Spring::GENTLE);
        assert_eq!(run.state_at(f64::INFINITY), (440.0, 0.0));
        assert_eq!(run.state_at(1e9), (440.0, 0.0));
        assert!(run.done(f64::INFINITY));
        assert_eq!(run.remaining_ms(f64::INFINITY), 0);
        // A clock before the start holds the start state.
        assert_eq!(run.state_at(-5.0), (0.0, 0.0));

        // Duration tokens at the extremes stay in the preset
        // stiffness range.
        for duration in [f64::NAN, f64::INFINITY, -50.0, 0.0, 1e9] {
            let spring = Spring::for_duration_ms(duration);
            assert!(spring.stiffness.is_finite(), "{duration}");
            assert!((196.0..=1444.0).contains(&spring.stiffness), "{duration}");
        }
        assert!(Anim::start(0.0, f64::NAN).progress(0.1).is_finite());
    }

    #[test]
    fn morph_with_a_nan_progress_rests_at_the_start_seat() {
        let from = Morph::new(
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(40.0, 40.0)),
            20.0,
            0.25,
        );
        let to = Morph::new(
            egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(320.0, 200.0)),
            16.0,
            1.0,
        );
        let rested = from.toward(to, f32::NAN);
        assert_eq!(rested.rect, from.rect);
        assert_eq!(rested.opacity, 0.25);
        // Negative progress extrapolates geometry but opacity
        // and radius stay in range.
        let under = from.toward(to, -1.0);
        assert!(under.rect.min.x < 0.0);
        assert_eq!(under.opacity, 0.0);
        assert!(under.radius >= 0.0);
    }

    /// Frame-cost probe, run on demand on a worker box:
    /// `cargo test -p ui-kit motion_cost -- --ignored --nocapture`.
    /// Prints the per-evaluation cost of the spring against the
    /// bezier curve it replaces, so the frame budget claim is a
    /// measurement, not an assertion.
    #[test]
    #[ignore = "timing probe, run explicitly on a worker box"]
    fn motion_cost_probe() {
        let run = Anim::spring_to(0.0, 0.0, 0.0, 1.0, Spring::SNAPPY);
        let n = 200_000_u32;
        let bench = |label: &str, mut f: Box<dyn FnMut(f64) -> f64>| {
            let start = std::time::Instant::now();
            let mut acc = 0.0;
            for i in 0..n {
                acc += f(f64::from(i % 300) / 1000.0);
            }
            let per = start.elapsed().as_nanos() as f64 / f64::from(n);
            println!("{label}: {per:.1} ns/eval (acc {acc:.2})");
        };
        bench("spring state_at", Box::new(move |t| run.state_at(t).0));
        bench("wa signature bezier", Box::new(|t| ease_wa_signature(t / 0.3)));
        bench("ease_out_cubic", Box::new(|t| ease_out_cubic(t / 0.3)));
    }

    #[test]
    fn locate_highlight_alpha_span_edges() {
        assert_eq!(locate_highlight_alpha(0.0, true), Some(70));
        assert_eq!(locate_highlight_alpha(0.0, false), Some(40));
        assert_eq!(locate_highlight_alpha(LOCATE_HIGHLIGHT_SECS / 2.0, true), Some(35));
        assert_eq!(locate_highlight_alpha(LOCATE_HIGHLIGHT_SECS, true), None);
        assert_eq!(locate_highlight_alpha(-0.1, true), None);
        assert_eq!(locate_highlight_alpha(f64::NAN, true), None);
        assert_eq!(locate_highlight_alpha(f64::INFINITY, false), None);
    }

    #[test]
    fn spring_duration_token_clamps() {
        // Degenerate tokens land on the preset range ends
        // instead of inventing a new feel or NaN geometry.
        let fast = Spring::for_duration_ms(0.0);
        assert_eq!(fast, Spring::for_duration_ms(-50.0));
        assert_eq!(fast, Spring::for_duration_ms(f64::NAN));
        assert!((fast.stiffness - 38.0 * 38.0).abs() < 1e-9);
        let slow = Spring::for_duration_ms(f64::INFINITY);
        assert!((slow.stiffness - 14.0 * 14.0).abs() < 1e-9);
        let mid = Spring::for_duration_ms(300.0);
        assert!(mid.stiffness > slow.stiffness && mid.stiffness < fast.stiffness);
        assert_eq!(mid.zeta, 0.96);
    }
}

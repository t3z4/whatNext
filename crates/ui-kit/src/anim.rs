//! Animation helpers for the living UI: small reusable building
//! blocks on the spring runs in [`crate::motion`], so surfaces
//! stop hand-rolling one-off tweens. Every helper is a spring
//! toward a target: flipping the target mid-flight retargets
//! from the current value and velocity, so hover, press,
//! selection, popup and width motion all interrupt cleanly
//! instead of restarting a fixed-duration tween from a dead
//! stop (the stiffness the old egui animate functions landed
//! with). Every helper also reads the published Animations
//! switch ([`crate::motion::enabled`]): off lands every factor
//! on its target the same frame.
//!
//! Repaint discipline: a helper requests the next display
//! frame only while its spring is still moving, so an idle app
//! never spins for a dead animation. The one exception is the
//! typing indicator, which repaints on a slow timer for
//! exactly as long as it is mounted (that is, while somebody
//! is actually typing).
//!
//! Usage patterns:
//! - Hover and press washes: [`hover_factor`] / [`press_factor`]
//!   return a 0..1 factor; mix the resting fill toward the hover
//!   or pressed fill with `core::theme::mix` and paint with the
//!   result. Keys must be unique per widget instance, e.g.
//!   `("chat_row", chat.id)`.
//! - Removed inventions: the message entrance, the badge
//!   pop and the activation pop
//!   are gone; [`message_entrance`], [`pop_scale`] and
//!   [`activation_pop`] remain as resting-value stubs so call
//!   sites keep their shape while nothing animates.
//! - Free-form scalars: [`scalar`] eases any f32 toward a target.

use egui::{self, Color32, Id, Pos2, Sense, Vec2};
use std::time::Duration;

/// Standard durations in seconds, derived from the single
/// millisecond table in `motion::dur` so the two modules can
/// never drift apart: motion owns the numbers, this module only
/// re-expresses them in the seconds the egui animate functions
/// take.
pub mod dur {
    /// Hover washes on rows and chips.
    pub const HOVER: f32 = (crate::motion::dur::HOVER / 1000.0) as f32;
    /// Pressed washes (snappier than hover).
    pub const PRESS: f32 = (crate::motion::dur::PRESS / 1000.0) as f32;
    /// A switch thumb sliding between its two resting states.
    pub const SWITCH: f32 = (crate::motion::dur::SWITCH / 1000.0) as f32;
}

/// One spring-backed factor kept in egui temp data: the run
/// plus the target it is travelling toward, so a target flip
/// is detected and retargeted with velocity continuity.
#[derive(Debug, Clone, Copy, PartialEq)]
struct FactorState {
    run: crate::motion::Anim,
    target: f64,
}

/// Drives one spring factor toward `target` on `spring`,
/// returning its current value. First sight seeds at rest on
/// the target (a surface that mounts hovered, selected or at
/// its resting width does not animate in from nowhere); later
/// target changes glide. With animation disabled the value is
/// the target, immediately, and no repaint is requested.
fn spring_factor(ui: &egui::Ui, id: Id, target: f64, spring: crate::motion::Spring) -> f32 {
    let ctx = ui.ctx();
    if !crate::motion::enabled(ctx) {
        // Land on the target, writing only when the stored
        // state is not already resting there: this runs for
        // every hover and press factor on every frame, and a
        // temp-data insert per factor per frame is pure churn
        // when nothing is moving.
        let resting = FactorState { run: crate::motion::Anim::resting(target), target };
        if ctx.data(|d| d.get_temp::<FactorState>(id)) != Some(resting) {
            ctx.data_mut(|d| d.insert_temp(id, resting));
        }
        return target as f32;
    }
    let now = ctx.input(|i| i.time);
    let state = ctx.data_mut(|d| {
        *d.get_temp_mut_or_insert_with::<FactorState>(id, || FactorState {
            run: crate::motion::Anim::resting(target),
            target,
        })
    });
    let flipped = (state.target - target).abs() > f64::EPSILON;
    let run = if flipped { state.run.retarget(now, target, spring) } else { state.run };
    if run.done(now) {
        if state.run != run || state.target != target {
            ctx.data_mut(|d| {
                d.insert_temp(id, FactorState { run: crate::motion::Anim::resting(target), target })
            });
        }
        return target as f32;
    }
    // The stored run only changes on a retarget; progress is
    // a function of absolute time, so re-storing the same run
    // every frame while it travels is wasted work.
    if flipped {
        ctx.data_mut(|d| d.insert_temp(id, FactorState { run, target }));
    }
    ctx.request_repaint();
    run.progress(now)
}

/// Eased hover factor for the widget identified by `key`:
/// 0 at rest, 1 fully hovered. Mix fills with it.
pub fn hover_factor(
    ui: &egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    hovered: bool,
) -> f32 {
    spring_factor(
        ui,
        Id::unique(("anim_hover", key)),
        if hovered { 1.0 } else { 0.0 },
        crate::motion::Spring::HOVER,
    )
}

/// Pressed factor, the companion to [`hover_factor`] on a
/// stiffer spring so presses feel responsive.
pub fn press_factor(
    ui: &egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    pressed: bool,
) -> f32 {
    spring_factor(
        ui,
        Id::unique(("anim_press", key)),
        if pressed { 1.0 } else { 0.0 },
        crate::motion::Spring::PRESS,
    )
}

/// The pressed factor for the press SCALE specifically: the
/// same stiff spring as the wash, kept as its own run so the
/// scale and the wash can settle independently.
pub fn press_scale_factor(
    ui: &egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    pressed: bool,
) -> f32 {
    spring_factor(
        ui,
        Id::unique(("anim_press_scale", key)),
        if pressed { 1.0 } else { 0.0 },
        crate::motion::Spring::PRESS,
    )
}

/// Factor for a switch thumb's slide between its on and off
/// resting states, on the snappy spring.
pub fn switch_factor(ui: &egui::Ui, key: impl std::hash::Hash + std::fmt::Debug, on: bool) -> f32 {
    spring_factor(
        ui,
        Id::unique(("anim_switch", key)),
        if on { 1.0 } else { 0.0 },
        crate::motion::Spring::SNAPPY,
    )
}

/// Factor for a two-state morph (the composer's microphone
/// becoming the send button is the user): 0 rests at the off
/// state, 1 at the on state, on the snappy spring.
pub fn swap_factor(ui: &egui::Ui, key: impl std::hash::Hash + std::fmt::Debug, on: bool) -> f32 {
    spring_factor(
        ui,
        Id::unique(("anim_swap", key)),
        if on { 1.0 } else { 0.0 },
        crate::motion::Spring::SNAPPY,
    )
}

/// Factor for a selection seat (the rail disc, the bottom-bar
/// pill): the subtle-bounce spring, so the seat morphs in
/// with a small overshoot and the previous seat morphs out on
/// the same run shape, reading as one object travelling
/// between icons instead of two seats swapping instantly.
/// The factor may overshoot 1 slightly; geometry callers use
/// it directly, opacity callers clamp.
pub fn selection_factor(
    ui: &egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    selected: bool,
) -> f32 {
    spring_factor(
        ui,
        Id::unique(("anim_selection", key)),
        if selected { 1.0 } else { 0.0 },
        crate::motion::Spring::SUBTLE_BOUNCE,
    )
}

/// Glides a scalar toward `target` on the spring tuned to
/// `secs` (the dock width, the composer stack height, the
/// scroll-to-bottom reveal). Retargeting mid-glide keeps the
/// velocity, so a dock reversed halfway closes with its
/// momentum instead of stopping dead and restarting.
pub fn scalar(
    ui: &egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    target: f32,
    secs: f32,
) -> f32 {
    spring_factor(
        ui,
        Id::unique(("anim_scalar", key)),
        f64::from(target),
        crate::motion::Spring::for_duration_ms(f64::from(secs) * 1000.0),
    )
}

/// Stream bracket kept for call-site shape: the message
/// entrance animation is removed, so the
/// brackets no longer track anything and messages paint at
/// rest on the frame they arrive, like native.
pub fn begin_message_stream(_ui: &egui::Ui, _chat_id: u64) {}

/// See [`begin_message_stream`].
pub fn end_message_stream(_ui: &egui::Ui, _chat_id: u64) {}

/// The entrance for one bubble: always the resting
/// `(1.0, 0.0)`. Native shows a new message directly, with no
/// fade and no rise; the invented 180 ms fade plus 10 px rise
/// was removed in wave 0.6.0 . The signature stays so
/// the stream's call sites keep their shape.
pub fn message_entrance(
    _ui: &egui::Ui,
    _chat_id: u64,
    _msg_id: u64,
    _near_end: bool,
    _enabled: bool,
) -> (f32, f32) {
    (1.0, 0.0)
}

/// Scale for a count badge: always exactly 1.0. The badge pop
/// was removed in wave 0.6.0 ; a count change swaps
/// the digits directly, like native.
pub fn pop_scale(_ui: &egui::Ui, _key: impl std::hash::Hash + std::fmt::Debug, _value: u32) -> f32 {
    1.0
}

/// Scale for an element on activation: always exactly 1.0.
/// The activation pop (TAB_POP) was removed in wave 0.6.0
/// ; selecting a tab changes its state directly.
pub fn activation_pop(
    _ui: &egui::Ui,
    _key: impl std::hash::Hash + std::fmt::Debug,
    _active: bool,
    _fired: bool,
) -> f32 {
    1.0
}

/// One popup's visibility run, kept in egui temp data: the
/// spring travelling toward 1 (open) or 0 (closed) and the
/// direction it was last retargeted in, so a flip mid-flight
/// retargets from the current value and velocity.
#[derive(Debug, Clone, Copy, PartialEq)]
struct PopupAnim {
    run: crate::motion::Anim,
    open: bool,
}

/// The visibility of one popup, as a progress in 0..1, or
/// `None` when the popup should not be drawn at all. Call this
/// every frame with the popup's open flag:
///
/// - closed and never opened (or fully exited): `None`, draw
///   nothing;
/// - opening: the snappy spring travels 0 to 1, morphing the
///   popup out of its anchor (pair with [`popup_transform`]
///   or [`menu_transform`]);
/// - open: `Some(1.0)`;
/// - closing: the exit spring retargets from wherever the
///   entrance had reached, momentum included, back to 0,
///   then `None`.
///
/// Because the caller keeps drawing while the exit runs, menus
/// and panels morph out instead of vanishing the frame their
/// state flips. Callers pass `exiting = progress.is_some()
/// && !open` and ignore interactions while exiting. With
/// animation disabled the popup is simply open or gone.
pub fn popup_phase(
    ctx: &egui::Context,
    key: impl std::hash::Hash + std::fmt::Debug,
    open: bool,
) -> Option<f32> {
    phase_run(ctx, ("anim_popup_phase", key), open, crate::motion::Spring::SNAPPY)
}

/// The modal phase machine: the same run as [`popup_phase`]
/// on the gentle spring, for the shared confirmation modal
/// family. Its state lives under its own id namespace, so a
/// modal never shares a run with a popup that happens to use
/// the same key.
pub fn modal_phase(
    ctx: &egui::Context,
    key: impl std::hash::Hash + std::fmt::Debug,
    open: bool,
) -> Option<f32> {
    phase_run(ctx, ("anim_modal_phase", key), open, crate::motion::Spring::GENTLE)
}

/// The shared phase machine behind [`popup_phase`] and
/// [`modal_phase`]: `enter` is the entrance spring; exits
/// always travel on the stiffer exit spring.
fn phase_run(
    ctx: &egui::Context,
    key: impl std::hash::Hash + std::fmt::Debug,
    open: bool,
    enter: crate::motion::Spring,
) -> Option<f32> {
    let id = Id::unique(key);
    let state = ctx.data_mut(|d| *d.get_temp_mut_or_default::<Option<PopupAnim>>(id));
    if !crate::motion::enabled(ctx) {
        if state.is_some() {
            ctx.data_mut(|d| d.insert_temp(id, Option::<PopupAnim>::None));
        }
        return if open { Some(1.0) } else { None };
    }
    let now = ctx.input(|i| i.time);
    let next = match (open, state) {
        (true, None) => Some(PopupAnim {
            run: crate::motion::Anim::spring_to(now, 0.0, 0.0, 1.0, enter),
            open: true,
        }),
        (true, Some(a)) if !a.open => {
            Some(PopupAnim { run: a.run.retarget(now, 1.0, enter), open: true })
        }
        (true, Some(a)) => Some(a),
        (false, None) => None,
        (false, Some(a)) if a.open => Some(PopupAnim {
            run: a.run.retarget(now, 0.0, crate::motion::Spring::EXIT),
            open: false,
        }),
        (false, Some(a)) => Some(a),
    };
    let Some(current) = next else {
        if state.is_some() {
            ctx.data_mut(|d| d.insert_temp(id, Option::<PopupAnim>::None));
        }
        return None;
    };
    if current.run.done(now) {
        if current.open {
            // Settled open: keep the resting run so a later
            // close retargets from rest, and stop repainting.
            let resting = PopupAnim { run: crate::motion::Anim::resting(1.0), open: true };
            if state != Some(resting) {
                ctx.data_mut(|d| d.insert_temp(id, Some(resting)));
            }
            return Some(1.0);
        }
        ctx.data_mut(|d| d.insert_temp(id, Option::<PopupAnim>::None));
        return None;
    }
    if next != state {
        ctx.data_mut(|d| d.insert_temp(id, next));
    }
    // The next display frame, never a timed wake: a 16 ms
    // timer steps the run below the refresh rate on a
    // high-refresh display and drifts against vsync on any
    // display, which reads as stiffness.
    ctx.request_repaint();
    Some(current.run.progress(now).clamp(0.0, 1.0))
}

/// Applies the scale half of a popup entrance to an Area drawn
/// this frame: its layer is scaled from POPUP_SCALE (0.95, WA
/// Web's popover keyframe) to 1.0 around `anchor` (the trigger
/// the popup belongs to), so the popup reads as growing out of
/// what opened it. Opacity is the caller's half (`ui.set_opacity`
/// inside the Area). A finished run (p = 1) touches nothing.
pub fn popup_transform(ctx: &egui::Context, area_id: Id, anchor: Pos2, p: f32) {
    let p = p.clamp(0.0, 1.0);
    if p >= 0.999 {
        return;
    }
    let s = crate::motion::POPUP_SCALE + (1.0 - crate::motion::POPUP_SCALE) * p;
    let layer = egui::LayerId::new(egui::Order::Foreground, area_id);
    ctx.transform_layer_shapes(
        layer,
        egui::emath::TSTransform {
            translation: Vec2::new(anchor.x * (1.0 - s), anchor.y * (1.0 - s)),
            scaling: s,
        },
    );
}

/// Applies the rise half of a modal entrance to an Area drawn
/// this frame: its layer is translated down by MODAL_RISE_PX
/// (20 px) at p = 0 and rises to rest at p = 1, WA Web's modal
/// keyframe treatment (fade plus a 20 px rise, no scale). The
/// caller's opacity half (`ui.set_opacity` inside the Area)
/// runs on the same progress, and the backdrop dim follows it
/// too, so card and dim move as one family. Pair with
/// [`modal_phase`]; a finished run (p = 1) touches nothing. The
/// `anchor` argument is kept for signature parity with the
/// other transforms; a pure translation does not need it.
pub fn modal_transform(ctx: &egui::Context, area_id: Id, _anchor: Pos2, p: f32) {
    let p = p.clamp(0.0, 1.0);
    if p >= 0.999 {
        return;
    }
    let layer = egui::LayerId::new(egui::Order::Foreground, area_id);
    ctx.transform_layer_shapes(
        layer,
        egui::emath::TSTransform {
            translation: Vec2::new(0.0, (1.0 - p) * crate::motion::MODAL_RISE_PX),
            scaling: 1.0,
        },
    );
}

/// Applies the menu entrance: WA Web's menu keyframe treatment
/// (fade, rise 8 px, scale from MENU_SCALE 0.96 to 1) over the
/// popup FADE span. Pair with [`popup_phase`]; a finished run
/// (p = 1) touches nothing.
pub fn menu_transform(ctx: &egui::Context, area_id: Id, anchor: Pos2, p: f32) {
    let p = p.clamp(0.0, 1.0);
    if p >= 0.999 {
        return;
    }
    let s = crate::motion::MENU_SCALE + (1.0 - crate::motion::MENU_SCALE) * p;
    let layer = egui::LayerId::new(egui::Order::Foreground, area_id);
    ctx.transform_layer_shapes(
        layer,
        egui::emath::TSTransform {
            translation: Vec2::new(
                anchor.x * (1.0 - s),
                anchor.y * (1.0 - s) + (1.0 - p) * crate::motion::MENU_SLIDE_PX,
            ),
            scaling: s,
        },
    );
}

/// The enter half of the popup treatment for egui's stock
/// popups (the kebab buttons' `Popup::menu`, the ComboBox
/// dropdowns). egui paints those popups itself inside an Area
/// whose id the call site can derive, so the shared phase
/// machine and the layer transform apply to them exactly like
/// the hand-built menus: while the popup is open, its layer
/// scales in from the anchor on the FADE run. The other two
/// halves of the treatment are honestly out of reach without
/// forking egui: the popup's frame is painted before its
/// content closure runs, so an opacity set inside the closure
/// cannot fade the frame, and the popup stops being drawn the
/// same frame egui decides it closed, so no exit frame ever
/// reaches the app. The phase machine still runs on the real
/// open state every frame, which keeps its bookkeeping current
/// for the next open. Call this right after the popup's show
/// call, with the popup's Area id and the trigger's anchor
/// point.
pub fn stock_popup_enter(ctx: &egui::Context, popup_id: Id, anchor: Pos2) {
    let open = egui::Popup::is_id_open(ctx, popup_id);
    if let Some(p) = popup_phase(ctx, ("stock_popup", popup_id), open) {
        if open {
            // Stock popups are menus (kebab menus, ComboBox
            // dropdowns), so they take the menu slide.
            menu_transform(ctx, popup_id, anchor, p);
        }
    }
}

/// The typing indicator: three dots that bounce and fade in a
/// staggered wave. Paints into a small strip the caller allocates
/// inline (for example next to the header's "typing" label).
/// Unlike the other helpers this one repaints on a 33 ms timer
/// for as long as it is mounted and animation is on (50 ms visibly stepped the
/// bounce); mount it only while a typing state is actually
/// showing. The wave runs a full cycle in about two seconds,
/// with each dot a fifth of a cycle behind the last, which is
/// the tempo mainstream chat indicators settle at: quick enough
/// to read as alive, slow enough to never feel frantic.
pub fn typing_dots(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(30.0, 12.0), Sense::hover());
    // Reduced motion (Animations off): the dots rest level at a
    // steady alpha and ask for no repaint, like the spinner.
    // The typing label beside them still carries the state.
    let animated = crate::motion::enabled(ui.ctx());
    let time = ui.input(|i| i.time);
    let painter = ui.painter();
    for i in 0..3 {
        let lift = if animated {
            let wave =
                (time * crate::motion::TYPING_WAVE_RATE + f64::from(i) * 0.65).sin() * 0.5 + 0.5;
            (wave as f32).powf(1.5)
        } else {
            0.5
        };
        let center = Pos2::new(rect.left() + 4.0 + i as f32 * 10.0, rect.center().y - 2.2 * lift);
        let alpha = (110.0 + 130.0 * lift) as u8;
        painter.circle_filled(
            center,
            2.6,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
        );
    }
    if animated {
        ui.ctx().request_repaint_after(Duration::from_millis(crate::motion::TYPING_REPAINT_MS));
    }
}

#[cfg(test)]
mod tests {
    use crate::motion::ease_out_cubic;

    #[test]
    fn ease_out_endpoints_are_exact() {
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert_eq!(ease_out_cubic(-1.0), 0.0, "clamped below");
        assert_eq!(ease_out_cubic(2.0), 1.0, "clamped above");
    }

    #[test]
    fn popup_phase_interrupts_and_honors_the_animations_switch() {
        let ctx = egui::Context::default();
        let frame = |ctx: &egui::Context, time: f64, open: bool| {
            let input = egui::RawInput { time: Some(time), ..Default::default() };
            let mut seen = None;
            let out = ctx.run_pass(input, |ctx| {
                seen = super::popup_phase(ctx, "probe_popup", open);
            });
            out.drop_without_applying_deltas();
            seen
        };
        assert_eq!(frame(&ctx, 0.0, false), None, "never opened, not drawn");
        assert_eq!(frame(&ctx, 0.0, true), Some(0.0), "entrance starts at the anchor");
        let mid = frame(&ctx, 0.08, true).expect("entering");
        assert!(mid > 0.3 && mid < 1.0, "mid-entrance: {mid}");
        // Closing mid-entrance keeps drawing while the exit
        // spring carries it home, then stops.
        let exiting = frame(&ctx, 0.08, false).expect("exit still drawn");
        assert!((exiting - mid).abs() < 0.01, "no jump on interrupt: {exiting} vs {mid}");
        assert!(frame(&ctx, 0.20, false).is_some(), "still exiting");
        assert_eq!(frame(&ctx, 0.60, false), None, "exit settled, not drawn");
        // Reopening settles at exactly 1 and stays.
        frame(&ctx, 1.0, true);
        assert_eq!(frame(&ctx, 1.6, true), Some(1.0));
        assert_eq!(frame(&ctx, 2.0, true), Some(1.0));
        // Animations off: open is 1 and closed is gone, the
        // same frame, with no exit tail.
        crate::motion::set_enabled(&ctx, false);
        assert_eq!(frame(&ctx, 2.1, false), None);
        assert_eq!(frame(&ctx, 2.1, true), Some(1.0));
        crate::motion::set_enabled(&ctx, true);
    }

    #[test]
    fn factors_rest_on_target_the_same_frame_animations_turn_off() {
        // Reduced motion: every spring factor lands on its
        // target immediately, even mid-flight, and flips back
        // just as directly. No factor may keep travelling
        // after the switch turns off.
        let ctx = egui::Context::default();
        let frame = |ctx: &egui::Context, time: f64, on: bool| {
            let input = egui::RawInput { time: Some(time), ..Default::default() };
            let mut seen = [0.0f32; 7];
            let out = ctx.run_pass(input, |ctx| {
                let ui = egui::Ui::new(
                    ctx.clone(),
                    egui::Id::unique("reduced_motion_root"),
                    egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::Vec2::new(800.0, 600.0),
                    )),
                );
                seen = [
                    super::hover_factor(&ui, "probe", on),
                    super::press_factor(&ui, "probe", on),
                    super::press_scale_factor(&ui, "probe", on),
                    super::switch_factor(&ui, "probe", on),
                    super::swap_factor(&ui, "probe", on),
                    super::selection_factor(&ui, "probe", on),
                    super::scalar(&ui, "probe", if on { 320.0 } else { 64.0 }, 0.25),
                ];
            });
            out.drop_without_applying_deltas();
            seen
        };
        // Seed every factor at rest on the off state, then
        // flip with animation on: the springs are mid-flight,
        // not yet on target.
        assert_eq!(frame(&ctx, 0.0, false), [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 64.0]);
        frame(&ctx, 0.0, true);
        let mid = frame(&ctx, 0.05, true);
        assert!(mid[0] > 0.0 && mid[0] < 1.0, "hover mid-flight: {}", mid[0]);
        assert!(mid[6] > 64.0 && mid[6] < 320.0, "scalar mid-flight: {}", mid[6]);
        // Animations off at the same instant: every factor is
        // exactly on target this frame, scalar included.
        crate::motion::set_enabled(&ctx, false);
        assert_eq!(frame(&ctx, 0.05, true), [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 320.0]);
        // Flipping back rests just as directly, with no exit
        // travel in either direction.
        assert_eq!(frame(&ctx, 0.06, false), [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 64.0]);
        crate::motion::set_enabled(&ctx, true);
    }

    #[test]
    fn modal_phase_rests_open_or_gone_when_animations_are_off() {
        let ctx = egui::Context::default();
        let frame = |ctx: &egui::Context, time: f64, open: bool| {
            let input = egui::RawInput { time: Some(time), ..Default::default() };
            let mut seen = None;
            let out = ctx.run_pass(input, |ctx| {
                seen = super::modal_phase(ctx, "probe_modal", open);
            });
            out.drop_without_applying_deltas();
            seen
        };
        crate::motion::set_enabled(&ctx, false);
        assert_eq!(frame(&ctx, 0.0, false), None, "closed modal is not drawn");
        assert_eq!(frame(&ctx, 0.0, true), Some(1.0), "open modal rests at full phase");
        assert_eq!(frame(&ctx, 0.01, false), None, "no exit tail when animations are off");
        crate::motion::set_enabled(&ctx, true);
    }

    #[test]
    fn removed_inventions_rest_at_identity() {
        // Wave 0.6.0 locks: no message entrance, no
        // badge pop and no activation pop . The stubs
        // return the resting values on any input.
        let ctx = egui::Context::default();
        let out = ctx.run_pass(egui::RawInput::default(), |ctx| {
            let ui = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("flat_test_root"),
                egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(800.0, 600.0),
                )),
            );
            assert_eq!(super::message_entrance(&ui, 7, 42, true, true), (1.0, 0.0));
            assert_eq!(super::pop_scale(&ui, "badge", 3), 1.0);
            assert_eq!(super::activation_pop(&ui, "tab", true, true), 1.0);
        });
        out.drop_without_applying_deltas();
    }
}

//! Animation helpers for the living UI: small reusable building
//! blocks on top of egui's built-in animation functions
//! (`animate_bool_with_time_and_easing` and
//! `animate_value_with_time`), so surfaces stop hand-rolling
//! one-off tweens.
//!
//! Repaint discipline: egui's animate functions request repaints
//! only while a value is still moving, and every helper here
//! follows the same rule, so an idle app never spins for a dead
//! animation. The one exception is the typing indicator, which
//! repaints on a slow timer for exactly as long as it is mounted
//! (that is, while somebody is actually typing).
//!
//! Usage patterns:
//! - Hover and press washes: [`hover_factor`] / [`press_factor`]
//!   return a 0..1 factor; mix the resting fill toward the hover
//!   or pressed fill with `core::theme::mix` and paint with the
//!   result. Keys must be unique per widget instance, e.g.
//!   `("chat_row", chat.id)`.
//! - Removed inventions (wave 0.6.0): the message entrance
//!   (RIF-154), the badge pop and the activation pop (RIF-164)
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

/// Ease-out cubic shaped for egui's easing slot; the curve itself
/// lives in `motion`, the single source of truth for easing.
fn ease_out(t: f32) -> f32 {
    crate::motion::ease_out_cubic(f64::from(t)) as f32
}

/// WA Web's signature easing shaped for the phase machines
/// below (see `motion::ease_wa_signature`): the curve WA runs
/// its menus, popovers, modals and panel transitions on.
fn ease_wa(t: f32) -> f32 {
    crate::motion::ease_wa_signature(f64::from(t)) as f32
}

/// WDS's press easing shaped for egui's easing slot (see
/// `motion::ease_wa_press`): the curve WDS runs a pressed
/// control's transform on.
fn ease_wa_press(t: f32) -> f32 {
    crate::motion::ease_wa_press(f64::from(t)) as f32
}

/// Smooth 0..1 factor for a boolean state (hovered, pressed,
/// selected) using egui's animation manager: it eases over `secs`
/// and egui repaints only while the value is still moving.
fn bool_factor(ui: &egui::Ui, id: Id, on: bool, secs: f32) -> f32 {
    if secs <= 0.0 {
        return if on { 1.0 } else { 0.0 };
    }
    ui.ctx().animate_bool_with_time_and_easing(id, on, secs, ease_out)
}

/// Eased hover factor for the widget identified by `key`:
/// 0 at rest, 1 fully hovered. Mix fills with it.
pub fn hover_factor(
    ui: &egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    hovered: bool,
) -> f32 {
    bool_factor(ui, Id::unique(("anim_hover", key)), hovered, dur::HOVER)
}

/// Eased pressed factor, the companion to [`hover_factor`] with a
/// shorter duration so presses feel responsive.
pub fn press_factor(
    ui: &egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    pressed: bool,
) -> f32 {
    bool_factor(ui, Id::unique(("anim_press", key)), pressed, dur::PRESS)
}

/// The pressed factor on WDS's own press motion: the PRESS span
/// eased on the WDS press curve cubic-bezier(.2, 0, 0, 1)
/// instead of the shared ease-out. For the press SCALE
/// specifically (the wash keeps press_factor): WDS animates a
/// pressed control's transform on this curve toward its press
/// scale token.
pub fn press_scale_factor(
    ui: &egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    pressed: bool,
) -> f32 {
    let id = Id::unique(("anim_press_scale", key));
    ui.ctx().animate_bool_with_time_and_easing(id, pressed, dur::PRESS, ease_wa_press)
}

/// Eased factor for a switch thumb's slide between its on and
/// off resting states, on the motion system's SWITCH duration.
pub fn switch_factor(ui: &egui::Ui, key: impl std::hash::Hash + std::fmt::Debug, on: bool) -> f32 {
    bool_factor(ui, Id::unique(("anim_switch", key)), on, dur::SWITCH)
}

/// Eased 0..1 factor for a two-state morph (the composer's
/// microphone becoming the send button is the user): 0 rests at
/// the off state, 1 at the on state, and the run between them
/// takes the popup FADE duration. Unlike the entrance helpers
/// this needs no seeding: a toggle's first frame is its resting
/// state by definition.
pub fn swap_factor(
    ui: &egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    on: bool,
) -> f32 {
    let secs = (crate::motion::dur::FADE / 1000.0) as f32;
    ui.ctx().animate_bool_with_time_and_easing(Id::unique(("anim_swap", key)), on, secs, ease_out)
}

/// Eases a scalar toward `target` over `secs`
/// (`animate_value_with_time` under the hood). Good for sizes and
/// offsets that should glide instead of snapping.
pub fn scalar(
    ui: &egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    target: f32,
    secs: f32,
) -> f32 {
    ui.ctx().animate_value_with_time(Id::unique(("anim_scalar", key)), target, secs)
}

/// Stream bracket kept for call-site shape: the message
/// entrance animation is removed (RIF-154, wave 0.6.0), so the
/// brackets no longer track anything and messages paint at
/// rest on the frame they arrive, like native.
pub fn begin_message_stream(_ui: &egui::Ui, _chat_id: u64) {}

/// See [`begin_message_stream`].
pub fn end_message_stream(_ui: &egui::Ui, _chat_id: u64) {}

/// The entrance for one bubble: always the resting
/// `(1.0, 0.0)`. Native shows a new message directly, with no
/// fade and no rise; the invented 180 ms fade plus 10 px rise
/// was removed in wave 0.6.0 (RIF-154). The signature stays so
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
/// was removed in wave 0.6.0 (RIF-164); a count change swaps
/// the digits directly, like native.
pub fn pop_scale(
    _ui: &egui::Ui,
    _key: impl std::hash::Hash + std::fmt::Debug,
    _value: u32,
) -> f32 {
    1.0
}

/// Scale for an element on activation: always exactly 1.0.
/// The activation pop (TAB_POP) was removed in wave 0.6.0
/// (RIF-164); selecting a tab changes its state directly.
pub fn activation_pop(
    _ui: &egui::Ui,
    _key: impl std::hash::Hash + std::fmt::Debug,
    _active: bool,
    _fired: bool,
) -> f32 {
    1.0
}

/// Which way a popup's visibility animation is travelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PopupPhase {
    Entering,
    Open,
    Exiting,
}

/// One popup's visibility animation state, kept in egui temp
/// data. `from` is the progress the current run started at, so
/// reversing direction mid-flight never jumps.
#[derive(Debug, Clone, Copy, PartialEq)]
struct PopupAnim {
    phase: PopupPhase,
    start: f64,
    from: f32,
}

/// The visibility of one popup, as an eased progress in 0..1, or
/// `None` when the popup should not be drawn at all. Call this
/// every frame with the popup's open flag:
///
/// - closed and never opened (or fully exited): `None`, draw
///   nothing;
/// - opening: progress runs 0 to 1 over the popup fade duration
///   on WA Web's signature easing;
/// - open: `Some(1.0)`;
/// - closing: progress runs from wherever it was back to 0 over
///   the shorter exit duration, then `None`.
///
/// Because the caller keeps drawing while the exit runs, menus
/// and panels fade and shrink out instead of vanishing the frame
/// their state flips. Callers pass `exiting = progress.is_some()
/// && !open` and ignore interactions while exiting. The Motion
/// Pair the progress with
/// [`popup_transform`] for the scale half.
pub fn popup_phase(
    ctx: &egui::Context,
    key: impl std::hash::Hash + std::fmt::Debug,
    open: bool,
) -> Option<f32> {
    phase_run(
        ctx,
        ("anim_popup_phase", key),
        open,
        crate::motion::dur::FADE,
        crate::motion::dur::EXIT,
    )
}

/// The modal phase machine: the same run as [`popup_phase`]
/// but on the canonical modal span (MODAL 260 ms in, EXIT
/// 100 ms out), for the shared confirmation modal. Its state
/// lives under its own id namespace, so a modal never shares
/// a run with a popup that happens to use the same key.
pub fn modal_phase(
    ctx: &egui::Context,
    key: impl std::hash::Hash + std::fmt::Debug,
    open: bool,
) -> Option<f32> {
    phase_run(
        ctx,
        ("anim_modal_phase", key),
        open,
        crate::motion::dur::MODAL,
        crate::motion::dur::EXIT,
    )
}

/// The shared phase machine behind [`popup_phase`] and
/// [`modal_phase`]: `enter_ms`/`exit_ms` are the two spans in
/// milliseconds.
fn phase_run(
    ctx: &egui::Context,
    key: impl std::hash::Hash + std::fmt::Debug,
    open: bool,
    enter_ms: f64,
    exit_ms: f64,
) -> Option<f32> {
    let enter = enter_ms / 1000.0;
    let exit = exit_ms / 1000.0;
    if enter <= 0.0 || exit <= 0.0 {
        return if open { Some(1.0) } else { None };
    }
    // The key already carries its namespace (popup or modal),
    // as handed in by the wrapper above.
    let id = Id::unique(key);
    let now = ctx.input(|i| i.time);
    let state = ctx.data_mut(|d| *d.get_temp_mut_or_default::<Option<PopupAnim>>(id));
    // The progress the stored run has reached right now, used
    // when the direction flips mid-flight.
    let current = |a: PopupAnim| -> f32 {
        match a.phase {
            PopupPhase::Open => 1.0,
            PopupPhase::Entering => {
                let x = ((now - a.start) / enter).clamp(0.0, 1.0) as f32;
                a.from + (1.0 - a.from) * ease_wa(x)
            }
            PopupPhase::Exiting => {
                let x = ((now - a.start) / exit).clamp(0.0, 1.0) as f32;
                a.from * (1.0 - ease_wa(x))
            }
        }
    };
    let (next, progress) = match (open, state) {
        (true, None) => {
            // A transition starting schedules its next frame
            // like a transition already in flight does: without
            // it the popup can sit at progress 0 until some
            // unrelated repaint happens.
            ctx.request_repaint_after(Duration::from_millis(16));
            (Some(PopupAnim { phase: PopupPhase::Entering, start: now, from: 0.0 }), 0.0)
        }
        (true, Some(a)) if a.phase == PopupPhase::Exiting => {
            let p = current(a);
            ctx.request_repaint_after(Duration::from_millis(16));
            (Some(PopupAnim { phase: PopupPhase::Entering, start: now, from: p }), p)
        }
        (true, Some(a)) => {
            let p = current(a);
            if a.phase == PopupPhase::Open {
                (Some(a), 1.0)
            } else if now - a.start >= enter {
                (Some(PopupAnim { phase: PopupPhase::Open, start: now, from: 1.0 }), 1.0)
            } else {
                ctx.request_repaint_after(Duration::from_millis(16));
                (Some(a), p)
            }
        }
        (false, None) => (None, 0.0),
        (false, Some(a)) if a.phase != PopupPhase::Exiting => {
            // A transition starting schedules its next frame
            // like a transition already in flight does: without
            // it the popup can sit at full opacity until some
            // unrelated repaint happens.
            ctx.request_repaint_after(Duration::from_millis(16));
            let p = current(a);
            (Some(PopupAnim { phase: PopupPhase::Exiting, start: now, from: p }), p)
        }
        (false, Some(a)) => {
            let p = current(a);
            if now - a.start >= exit {
                (None, 0.0)
            } else {
                ctx.request_repaint_after(Duration::from_millis(16));
                (Some(a), p)
            }
        }
    };
    if next != state {
        ctx.data_mut(|d| d.insert_temp(id, next));
    }
    if next.is_none() {
        None
    } else {
        Some(progress)
    }
}

/// Applies the scale half of a popup entrance to an Area drawn
/// this frame: its layer is scaled from POPUP_SCALE (0.95, WA
/// Web's popover keyframe) to 1.0 around `anchor` (the trigger
/// the popup belongs to), so the popup reads as growing out of
/// what opened it. Opacity is the caller's half (`ui.set_opacity`
/// inside the Area). A finished run (p = 1) touches nothing.
pub fn popup_transform(ctx: &egui::Context, area_id: Id, anchor: Pos2, p: f32) {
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
/// for as long as it is mounted (50 ms visibly stepped the
/// bounce); mount it only while a typing state is actually
/// showing. The wave runs a full cycle in about two seconds,
/// with each dot a fifth of a cycle behind the last, which is
/// the tempo mainstream chat indicators settle at: quick enough
/// to read as alive, slow enough to never feel frantic.
pub fn typing_dots(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(30.0, 12.0), Sense::hover());
    let time = ui.input(|i| i.time);
    let painter = ui.painter();
    for i in 0..3 {
        let wave = (time * crate::motion::TYPING_WAVE_RATE + f64::from(i) * 0.65).sin() * 0.5 + 0.5;
        let lift = (wave as f32).powf(1.5);
        let center = Pos2::new(rect.left() + 4.0 + i as f32 * 10.0, rect.center().y - 2.2 * lift);
        let alpha = (110.0 + 130.0 * lift) as u8;
        painter.circle_filled(
            center,
            2.6,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
        );
    }
    ui.ctx().request_repaint_after(Duration::from_millis(crate::motion::TYPING_REPAINT_MS));
}

#[cfg(test)]
mod tests {
    use super::ease_out;

    #[test]
    fn ease_out_endpoints_are_exact() {
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert_eq!(ease_out(-1.0), 0.0, "clamped below");
        assert_eq!(ease_out(2.0), 1.0, "clamped above");
    }

    #[test]
    fn removed_inventions_rest_at_identity() {
        // Wave 0.6.0 locks: no message entrance (RIF-154), no
        // badge pop and no activation pop (RIF-164). The stubs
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

//! App-side facade for the motion primitives, which live in the
//! `ui-kit` crate (modularization step 4). The one piece that
//! cannot move is the `App` method below: it reads the app's own
//! settings and shell state, so it stays here, on top of the
//! re-exported ui-kit types.

pub(crate) use ui_kit::motion::*;

impl crate::state::App {
    /// Starts a fresh animation for a surface, honoring the Motion
    /// setting (Off produces an instantly-complete animation).
    pub(crate) fn fresh_anim(&mut self, base_ms: f64, ctx: &eframe::egui::Context) -> Anim {
        self.shell.anim.started += 1;
        let now = ctx.input(|i| i.time);
        // Advanced animations off: every run completes
        // instantly, so surfaces land in their end state.
        Anim::start(now, if self.settings.advanced_animations { base_ms } else { 0.0 })
    }

    /// Arms a 0 to 1 surface run for a page change: a run
    /// still in flight retargets from its current value and
    /// velocity (rapid drills and tab switches keep their
    /// momentum instead of jumping back to the start), and
    /// an empty slot starts fresh. Animations off lands on
    /// the target in `Anim::drive` either way.
    pub(crate) fn retarget_or_fresh(
        &mut self,
        slot: Option<Anim>,
        base_ms: f64,
        ctx: &eframe::egui::Context,
    ) -> Anim {
        match slot {
            Some(run) => {
                self.shell.anim.started += 1;
                let now = ctx.input(|i| i.time);
                run.retarget(now, 1.0, Spring::for_duration_ms(base_ms))
            }
            None => self.fresh_anim(base_ms, ctx),
        }
    }
}

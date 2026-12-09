//! Shared drawing widgets: rail buttons, chips, avatars, name colors.
//!
//! The component library, grouped by family into submodules:
//! atoms, buttons, menus, inputs, avatars, indicators and brand. Everything is
//! re-exported here, so callers keep using `crate::widgets::button`
//! style paths.

mod atoms;
mod avatars;
mod brand;
mod buttons;
mod dialog;
mod dialpad;
mod image;
mod indicators;
mod inputs;
mod list_nav;
mod list_row;
mod menus;
mod rail;
mod scroll;
mod search;

pub use atoms::*;
pub use avatars::*;
pub use brand::*;
pub use buttons::*;
pub use dialog::*;
pub use dialpad::*;
pub use image::*;
pub use indicators::*;
pub use inputs::*;
pub use list_nav::*;
pub use list_row::*;
pub use menus::*;
pub use rail::*;
pub use scroll::*;
pub use search::*;

/// One control's wash fill at the current hover and press
/// factors: rest crossfades to the hover fill, and that
/// result crossfades to the pressed fill. Chaining the two
/// mixes (instead of branching on which factor is active)
/// keeps the fill continuous on every path through the
/// states: releasing a press while still hovered, and
/// dragging off a held control, where the press factor
/// decays after the hover factor has already left. The
/// branched form rested the decaying press on the hover
/// fill and then snapped a full step to rest when the
/// factor ran out.
pub fn wash_fill(
    rest: core::theme::Rgb,
    hover: core::theme::Rgb,
    pressed: core::theme::Rgb,
    hov: f32,
    press: f32,
) -> core::theme::Rgb {
    core::theme::mix(core::theme::mix(rest, hover, hov), pressed, press)
}

#[cfg(test)]
mod wash_tests {
    use super::wash_fill;
    use core::theme::Rgb;

    const REST: Rgb = Rgb(20, 20, 20);
    const HOVER: Rgb = Rgb(40, 40, 40);
    const PRESSED: Rgb = Rgb(10, 10, 10);

    #[test]
    fn wash_endpoints_match_the_state_fills() {
        assert_eq!(wash_fill(REST, HOVER, PRESSED, 0.0, 0.0), REST);
        assert_eq!(wash_fill(REST, HOVER, PRESSED, 1.0, 0.0), HOVER);
        assert_eq!(wash_fill(REST, HOVER, PRESSED, 1.0, 1.0), PRESSED);
        // A press that outlives the hover (dragging off a
        // held control) still lands on the pressed fill,
        // not on a hover fill the pointer already left.
        assert_eq!(wash_fill(REST, HOVER, PRESSED, 0.0, 1.0), PRESSED);
    }

    #[test]
    fn wash_release_and_drag_off_paths_have_no_step() {
        // Sample both decay paths finely: no adjacent pair
        // may jump by more than the rounding of one mix
        // step, which the branched wash violated at the
        // moment its press factor crossed the paint gate.
        for hov in [0.0_f32, 1.0] {
            let mut prev = wash_fill(REST, HOVER, PRESSED, hov, 1.0);
            for i in 1..=100 {
                let press = 1.0 - i as f32 / 100.0;
                let fill = wash_fill(REST, HOVER, PRESSED, hov, press);
                assert!(
                    prev.0.abs_diff(fill.0) <= 1,
                    "hov {hov} press {press}: {prev:?} -> {fill:?}"
                );
                prev = fill;
            }
            assert_eq!(prev, if hov == 1.0 { HOVER } else { REST });
        }
    }
}

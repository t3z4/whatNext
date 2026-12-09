//! Design tokens: the single entry point for every UI structure
//! value in the app (wave 0.5.0, T1 / ).
//!
//! The values already lived in three settled homes; this module
//! unifies them behind one import instead of duplicating them:
//!
//! * palette: [`core::theme::Tokens`] and its derivations
//!   (`mix`, `hover_step`, `pressed_step`, `elevated_step`,
//!   `on_color`), the native dark table (pixel-measured) and the
//!   WDS light table (PR #168), in `crates/core/src/theme.rs`;
//! * structure: radii, the spacing ladder, the WDS type ladder
//!   and line-heights, fills, shadows, scrollbar metrics, in
//!   [`crate::theme`];
//! * motion: durations and scales in [`crate::motion`];
//! * icon sizes: the size grid in [`crate::icons`].
//!
//! New values land here too, never as literals at call sites:
//! [`RADIUS_HAIRLINE`] and [`TEXT_MICRO`] below. Surface-specific
//! shipped values (viewer stage, status stage, connect shell,
//! channels, community, chat list) live in the app-side facade
//! (`crates/app/src/tokens.rs`), grouped per surface with their
//! provenance; this crate cannot host them (it knows nothing
//! about app surfaces, per the module fences).
//!
//! Rule: a token pins the exact shipped value. Off-ladder sizes
//! (see [`TEXT_MICRO`]) are named as shipped and never silently
//! ladder-adjusted; changing a value is a parity decision, not a
//! refactor step.

pub use crate::icons::{
    SIZE_BADGE, SIZE_CONTROL, SIZE_DISPLAY, SIZE_LARGE, SIZE_MENU, SIZE_ROW, SIZE_TAB,
};
pub use crate::motion::*;
pub use crate::theme::*;
pub use core::theme::{
    contrast_stepped, elevated_step, hover_step, label_tag_color, mix, on_color, pressed_step,
    raised_edge, AccentChoice, ContrastWarning, CustomTheme, EmbossStrength, Gradient, HexError,
    RadiusTokens, Rgb, ThemeId, Tokens, Treatment, Warmth, LABEL_PALETTE,
};

/// The shipped micro-caption size (10 pt): demo notes, tiny
/// captions, emoji-button labels. Off the WDS type ladder
/// (P7 T1: the ladder has no 10), named as shipped, parity
/// UNVERIFIED. Do not use for new text; prefer [`TEXT_CAPTION`].
pub const TEXT_MICRO: f32 = 10.0;

/// Whether the visuals `apply_visuals` would write for
/// these tokens already stand. The shell calls it every
/// frame, but the visuals and global style are a pure
/// function of the tokens: while they stand, rebuilding
/// the widget table and re-inserting the text styles is
/// the same answer paid for again. The last applied tokens
/// ride in temp data beside the egui theme they were
/// applied under (an operating-system dark/light flip
/// swaps egui's style slot under unchanged tokens); a
/// token or theme change records the new pair and reports
/// stale, so the caller re-applies in full that frame.
pub(crate) fn visuals_current(ctx: &egui::Context, t: core::theme::Tokens) -> bool {
    let applied_id = egui::Id::unique("apply_visuals_tokens");
    let applied = (t, ctx.theme());
    if ctx.data(|d| d.get_temp::<(core::theme::Tokens, egui::Theme)>(applied_id)) == Some(applied) {
        return true;
    }
    ctx.data_mut(|d| d.insert_temp(applied_id, applied));
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_tokens_pin_their_shipped_values() {
        assert_eq!(RADIUS_HAIRLINE, 2);
        assert_eq!(TEXT_MICRO, 10.0);
    }

    #[test]
    fn re_exported_tokens_are_the_settled_values() {
        assert_eq!(RADIUS_PANEL, 16, "WDS card radius ");
        assert_eq!(RADIUS_DIALOG, 32, "WDS dialog radius");
        assert_eq!(RADIUS_SMALL, 12);
        assert_eq!(RADIUS_MICRO, 8);
        assert_eq!(SP_1, 4.0);
        assert_eq!(TEXT_BODY, 16.0);
        assert_eq!(TEXT_TITLE, 28.0);
        assert_eq!(dur::FADE, 200.0);
        assert_eq!(dur::MODAL, 300.0);
        assert_eq!(SIZE_TAB, 20.0);
        assert_eq!(SIZE_DISPLAY, 40.0);
        assert_eq!(Tokens::dark().bg_panel, Rgb(0x16, 0x17, 0x17));
        assert_eq!(Tokens::light().bg_panel, Rgb(0xFF, 0xFF, 0xFF));
    }

    /// The floating hairline separates from every surface
    /// it outlines, and the popup frame wears it at the
    /// WDS panel radius: the raw border rung sat within a
    /// few steps of the dark popup fill and the white
    /// light card, so menus and dialogs read as borderless
    /// against a same-tone ground.
    #[test]
    fn floating_hairline_reads_in_both_schemes() {
        fn distance(a: Rgb, b: Rgb) -> i32 {
            (i32::from(a.0) - i32::from(b.0)).abs()
                + (i32::from(a.1) - i32::from(b.1)).abs()
                + (i32::from(a.2) - i32::from(b.2)).abs()
        }
        for t in [Tokens::dark(), Tokens::light()] {
            let line = hairline_rgb(t);
            let popup = if t.is_light() { t.bg_panel } else { t.bg_app };
            assert!(distance(line, popup) >= 40, "hairline {line:?} on popup {popup:?}");
            assert!(distance(line, context_menu_fill_rgb(t)) >= 40);
            assert!(distance(line, t.bg_panel) >= 40);
            let frame = popup_frame(t);
            assert_eq!(frame.corner_radius, egui::CornerRadius::same(RADIUS_PANEL));
            assert_eq!(frame.stroke, egui::Stroke::new(1.0, hairline(t)));
        }
    }
}

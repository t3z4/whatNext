//! Tests for theme tokens (split from theme.rs).
use super::*;

#[test]
fn auto_resolves_by_os_preference() {
    assert_eq!(ThemeId::Auto.resolve(true), ThemeId::Dark);
    assert_eq!(ThemeId::Auto.resolve(false), ThemeId::Light);
    assert_eq!(ThemeId::Dark.resolve(false), ThemeId::Dark);
    assert_eq!(ThemeId::Light.resolve(true), ThemeId::Light);
}

#[test]
fn parse_theme_names() {
    assert_eq!(ThemeId::parse("dark"), Some(ThemeId::Dark));
    assert_eq!(ThemeId::parse("SYSTEM"), Some(ThemeId::Auto));
    assert_eq!(ThemeId::parse("sepia"), None);
}

#[test]
fn schemes_report_light_correctly() {
    assert!(Tokens::light().is_light());
    assert!(!Tokens::dark().is_light());
}

#[test]
fn shipped_danger_colors_are_the_wds_danger_values() {
    // WDS --danger-rgb: dark 241,92,109 (#F15C6D), light
    // 234,0,56 (#EA0038). The old house red #EA5A5A was
    // neither scheme's native value.
    assert_eq!(Tokens::dark().danger, Rgb(0xF1, 0x5C, 0x6D));
    assert_eq!(Tokens::light().danger, Rgb(0xEA, 0x00, 0x38));
}

#[test]
fn shipped_badge_colors_are_the_native_greens() {
    // The shipped schemes pin the native badge greens: the
    // dark scheme's badge is the native accent itself, the
    // light scheme's is the family's bright badge green.
    assert_eq!(Tokens::dark().badge_bg, Rgb(0x21, 0xC0, 0x63));
    assert_eq!(Tokens::light().badge_bg, Rgb(0x25, 0xD3, 0x66));
}

#[test]
fn builtin_schemes_are_the_native_tables() {
    assert_eq!(Tokens::dark(), Tokens::native_dark());
    assert_eq!(Tokens::light(), Tokens::native_light());
    assert_eq!(ThemeId::Dark.tokens(), Tokens::dark());
    assert_eq!(ThemeId::Light.tokens(), Tokens::light());
    assert_eq!(ThemeId::Auto.tokens(), Tokens::dark(), "Auto falls back to Dark");
}

/// The native dark ladder is the measured one, and it is not
/// the generated ladder's shape: the panel and the chat
/// ground share the darkest tone, the app ground (rail and
/// right side) sits above them, and the pill rung tops the
/// resting surfaces. This test pins the table so a future
/// palette edit cannot quietly re-tint it.
#[test]
fn native_dark_table_is_the_measured_one() {
    let t = Tokens::native_dark();
    assert_eq!(t.bg_panel, Rgb(0x16, 0x17, 0x17));
    assert_eq!(t.bg_chat, t.bg_panel, "panel and chat share the darkest tone");
    assert_eq!(t.bg_app, Rgb(0x1D, 0x1F, 0x1F));
    assert_eq!(t.bg_panel_alt, Rgb(0x24, 0x26, 0x26));
    assert_eq!(t.accent, Rgb(0x21, 0xC0, 0x63));
    assert_eq!(t.bubble_out, Rgb(0x14, 0x4D, 0x37));
    // The incoming fill pins the WDS dark block's
    // --WDS-systems-bubble-surface-incoming value
    // exactly, not merely the pill rung it shares.
    assert_eq!(t.bubble_in, Rgb(0x24, 0x26, 0x26));
    assert_eq!(t.bubble_in, t.bg_panel_alt);
    // The notice-card surfaces are the WDS system-bubble
    // surfaces: on the dark scheme all three rest on the
    // app ground (#1D1F1F) and differ by content tone.
    assert_eq!(t.system_chip, Rgb(0x1D, 0x1F, 0x1F));
    assert_eq!(t.notice_business, t.system_chip);
    assert_eq!(t.notice_system, t.system_chip);
    assert_eq!(t.system_text, Rgb(0xFF, 0xD2, 0x79));
    assert_eq!(t.notice_business_text, Rgb(0x06, 0xCF, 0x9C));
    // The top rung and the selected chip, measured from the
    // owner's native screenshots (independent critique pass
    // 1): the search pill, the selected row and the round
    // buttons rest at #2E2F2F; the active filter chip rests
    // at the fixed #103529, never a formula mix.
    assert_eq!(t.bg_search, Rgb(0x2E, 0x2F, 0x2F));
    // The Calls tile rungs, measured from the same Calls
    // screenshot: the first tile rests at #262828, one step
    // above the app ground and below the card rung, and
    // the second and third tiles rest at #343636.
    assert_eq!(t.bg_tile, Rgb(0x26, 0x28, 0x28));
    assert_eq!(t.bg_tile_alt, Rgb(0x34, 0x36, 0x36));
    assert_eq!(t.chip_active, Rgb(0x10, 0x35, 0x29));
    // The phone bar's own surface and its selected glyph,
    // sampled from the owner's native mobile reference:
    // the bar rests at #0B1014, below the panel ground,
    // and the selected glyph wears the pale green.
    assert_eq!(t.bg_nav_bar, Rgb(0x0B, 0x10, 0x14));
    assert_eq!(t.nav_selected_glyph, Rgb(0xD9, 0xFD, 0xD3));
    let (panel, app, alt) = (
        relative_luminance(t.bg_panel),
        relative_luminance(t.bg_app),
        relative_luminance(t.bg_panel_alt),
    );
    assert!(panel < app && app < alt, "native ladder order: {panel:.4} {app:.4} {alt:.4}");
    assert!(app >= panel * 1.4, "the app step must read over the panel");
    // The measured ladder is near-neutral, not the generated
    // ladder's cool tint: on every resting surface green and
    // blue sit equal, one or two steps above red.
    for c in [t.bg_chat, t.bg_app, t.bg_panel, t.bg_panel_alt] {
        assert_eq!(c.1, c.2, "native surfaces keep green and blue equal: {c:?}");
        assert!(
            (1..=2).contains(&(i32::from(c.2) - i32::from(c.0))),
            "native surface tint delta must stay within two steps: {c:?}"
        );
    }
}

/// The native light table: the WDS light block of the
/// served WhatsApp Web stylesheet, pinned the same way
/// (see the constructor's provenance note).
#[test]
fn native_light_table_is_the_wds_palette() {
    let t = Tokens::native_light();
    assert_eq!(t.bg_panel, Rgb(0xFF, 0xFF, 0xFF));
    assert_eq!(t.bg_app, Rgb(0xF7, 0xF5, 0xF3));
    assert_eq!(t.bg_panel_alt, Rgb(0xFF, 0xFF, 0xFF));
    assert_eq!(t.bg_chat, Rgb(0xF5, 0xF1, 0xEB));
    assert_eq!(t.text_primary, Rgb(0x0A, 0x0A, 0x0A));
    assert_eq!(t.text_secondary, Rgb(0x66, 0x66, 0x66));
    // The accent is the WDS light accent stepped to AA
    // depth for small text (see the constructor note);
    // faint text is the family secondary grey-blue.
    assert_eq!(t.accent, Rgb(0x16, 0x81, 0x4A));
    assert_eq!(t.text_faint, Rgb(0x66, 0x77, 0x81));
    assert_eq!(t.chip_active, Rgb(0xD9, 0xFD, 0xD3));
    assert_eq!(t.bubble_out, Rgb(0xD9, 0xFD, 0xD3));
    assert_eq!(t.bubble_in, t.bg_panel);
    assert_eq!(t.border, Rgb(0xE6, 0xE6, 0xE6));
    assert_eq!(t.system_chip, Rgb(0xFF, 0xF0, 0xD4));
    assert_eq!(t.tick_read, Rgb(0x00, 0x7B, 0xFC));
    // The phone bar in light is the family's white, and
    // its selected glyph pins today's computed on-tint
    // tone (the accent mixed 0.3 toward the ink).
    assert_eq!(t.bg_nav_bar, Rgb(0xFF, 0xFF, 0xFF));
    assert_eq!(t.nav_selected_glyph, Rgb(0x05, 0x7E, 0x66));
    // The WDS system-bubble surfaces on the light scheme:
    // the pale yellow e2e card, the mint business card and
    // the white system card.
    assert_eq!(t.notice_business, Rgb(0xD5, 0xFD, 0xED));
    assert_eq!(t.notice_system, Rgb(0xFF, 0xFF, 0xFF));
}

#[test]
fn legacy_theme_names_deserialize_to_dark() {
    // Settings files written by older versions carry the retired
    // palette names; every one must load as Dark, not error.
    for name in ["Nord", "Monokai", "Catppuccin", "TokyoNight", "Gruvbox"] {
        let stored = format!("\"{name}\"");
        assert_eq!(
            serde_json::from_str::<ThemeId>(&stored).unwrap(),
            ThemeId::Dark,
            "{name} must degrade to Dark"
        );
    }
}

#[test]
fn theme_id_serialization_round_trips() {
    for (id, stored) in
        [(ThemeId::Dark, "\"Dark\""), (ThemeId::Light, "\"Light\""), (ThemeId::Auto, "\"Auto\"")]
    {
        assert_eq!(serde_json::to_string(&id).unwrap(), stored);
        assert_eq!(serde_json::from_str::<ThemeId>(stored).unwrap(), id);
    }
}

/// Every token set the app can actually ship with: the two
/// built-in native schemes. The contrast and state-step
/// invariants run against this list; the ladder shape itself
/// is pinned directly by the native table tests.
fn all_shipped_tokens() -> Vec<(String, Tokens)> {
    vec![
        ("Native dark".to_owned(), ThemeId::Dark.tokens()),
        ("Native light".to_owned(), ThemeId::Light.tokens()),
    ]
}

#[test]
fn retired_theme_names_degrade_to_dark() {
    for name in ["nord", "monokai", "Catppuccin", "tokyo-night", "tokyonight", "tokyo", "gruvbox"] {
        assert_eq!(ThemeId::parse(name), Some(ThemeId::Dark), "{name} must degrade");
    }
    assert_eq!(ThemeId::ALL.len(), 3);
    assert_eq!(ThemeId::ALL, [ThemeId::Dark, ThemeId::Light, ThemeId::Auto]);
}

/// Contrast floors for every shipped theme. This is not a
/// blanket WCAG AA pass: primary and secondary text hold
/// ≥ 4.5:1 (AA for small text) on every surface they paint
/// on (app, panel, chat, search, tiles, chip and both
/// bubbles), badge and system-chip text hold ≥ 4.5:1,
/// faint text holds ≥ 4.5:1 on the panel and incoming
/// bubble, and the accent holds ≥ 4.5:1 on the panel, app
/// ground and incoming bubble. The exceptions, pinned
/// below AA rather than hidden by the test name, are faint
/// text on the remaining tinted surfaces at a ≥ 3:1 floor
/// and the accent on the chat ground, search, chip and
/// outgoing bubble at a ≥ 4:1 floor; the accent on-color
/// holds ≥ 4.5:1.
#[test]
fn shipped_themes_meet_contrast_floors() {
    for (name, t) in all_shipped_tokens() {
        let name = &name;
        let t = &t;
        for (label, fg, bg, min) in [
            ("text_primary on bg_app", t.text_primary, t.bg_app, 4.5),
            ("text_primary on bg_panel", t.text_primary, t.bg_panel, 4.5),
            ("text_primary on bg_chat", t.text_primary, t.bg_chat, 4.5),
            ("text_primary on bg_search", t.text_primary, t.bg_search, 4.5),
            ("text_primary on chip_active", t.text_primary, t.chip_active, 4.5),
            ("text_primary on bubble_in", t.text_primary, t.bubble_in, 4.5),
            ("text_primary on bubble_out", t.text_primary, t.bubble_out, 4.5),
            ("text_secondary on bg_panel", t.text_secondary, t.bg_panel, 4.5),
            ("text_secondary on bg_app", t.text_secondary, t.bg_app, 4.5),
            ("text_secondary on bg_chat", t.text_secondary, t.bg_chat, 4.5),
            ("text_secondary on bg_panel_alt", t.text_secondary, t.bg_panel_alt, 4.5),
            ("text_secondary on bg_search", t.text_secondary, t.bg_search, 4.5),
            ("text_secondary on bg_tile", t.text_secondary, t.bg_tile, 4.5),
            ("text_secondary on bg_tile_alt", t.text_secondary, t.bg_tile_alt, 4.5),
            ("text_secondary on chip_active", t.text_secondary, t.chip_active, 4.5),
            ("text_secondary on bubble_in", t.text_secondary, t.bubble_in, 4.5),
            ("text_secondary on bubble_out", t.text_secondary, t.bubble_out, 4.5),
            ("text_faint on bg_panel", t.text_faint, t.bg_panel, 4.5),
            ("text_faint on bubble_in", t.text_faint, t.bubble_in, 4.5),
            ("text_faint on bg_app", t.text_faint, t.bg_app, 3.0),
            ("text_faint on bg_chat", t.text_faint, t.bg_chat, 3.0),
            ("text_faint on bg_panel_alt", t.text_faint, t.bg_panel_alt, 3.0),
            ("text_faint on bg_search", t.text_faint, t.bg_search, 3.0),
            ("text_faint on bg_tile", t.text_faint, t.bg_tile, 3.0),
            ("text_faint on bg_tile_alt", t.text_faint, t.bg_tile_alt, 3.0),
            ("text_faint on chip_active", t.text_faint, t.chip_active, 3.0),
            ("text_faint on bubble_out", t.text_faint, t.bubble_out, 3.0),
            ("badge_text on badge_bg", t.badge_text, t.badge_bg, 4.5),
            ("system_text on system_chip", t.system_text, t.system_chip, 4.5),
            (
                "notice_business_text on notice_business",
                t.notice_business_text,
                t.notice_business,
                4.5,
            ),
            ("notice_system_text on notice_system", t.notice_system_text, t.notice_system, 4.5),
            ("accent on bg_panel", t.accent, t.bg_panel, 4.5),
            ("accent on bg_app", t.accent, t.bg_app, 4.5),
            ("accent on bubble_in", t.accent, t.bubble_in, 4.5),
            ("accent on bg_chat", t.accent, t.bg_chat, 4.0),
            ("accent on bg_search", t.accent, t.bg_search, 4.0),
            ("accent on chip_active", t.accent, t.chip_active, 4.0),
            ("accent on bubble_out", t.accent, t.bubble_out, 4.0),
            // Measured 9 Dec 2026 (dark / light): danger
            // on panel 5.55 / 4.61; the selected nav glyph
            // on its chip pill 12.12 / 4.53. The read tick
            // is a UI glyph, held to the 3:1 floor:
            // 4.59 / 3.62 on the outgoing bubble.
            ("danger on bg_panel", t.danger, t.bg_panel, 4.5),
            ("on_accent on accent", t.on_accent(), t.accent, 4.5),
            ("on_danger on danger", t.on_danger(), t.danger, 4.5),
            ("nav_selected_glyph on chip_active", t.nav_selected_glyph, t.chip_active, 4.5),
            ("tick_read on bubble_out", t.tick_read, t.bubble_out, 3.0),
            ("focus_ring on bg_panel", t.focus_ring(), t.bg_panel, 3.5),
            ("focus_ring on bg_app", t.focus_ring(), t.bg_app, 3.5),
            ("focus_ring on bg_search", t.focus_ring(), t.bg_search, 3.5),
            ("focus_ring on chip_active", t.focus_ring(), t.chip_active, 3.5),
        ] {
            let ratio = contrast_ratio(fg, bg);
            assert!(ratio >= min, "{name}: {label} is {ratio:.2}:1, needs {min}:1");
        }
    }
}

/// Label tag pairs: for every palette color on every
/// shipped theme, the stepped tag text/dot color from
/// [`label_tag_color`] must reach the same 4.5:1 floor as
/// the token pairs above, measured against the tag fill
/// (the palette color mixed 0.22 over the panel). This is
/// the pin that keeps a raw palette color from painting
/// label text at whatever contrast it happens to have.
#[test]
fn label_tag_pairs_meet_wcag_aa_for_all_shipped() {
    for (name, t) in all_shipped_tokens() {
        for (index, color) in LABEL_PALETTE.iter().enumerate() {
            let fill = mix(t.bg_panel, *color, 0.22);
            let fg = label_tag_color(*color, t.bg_panel, t.text_primary);
            let ratio = contrast_ratio(fg, fill);
            assert!(
                ratio >= 4.5,
                "{name}: label {index} tag text on its fill is {ratio:.2}:1, needs 4.5:1"
            );
        }
    }
}

/// The state steps and the raised edge must actually read:
/// hover and pressed move every surface fill, differ from
/// each other, and the raised edge moves a surface toward
/// the light (up in luminance) in both schemes.
#[test]
fn state_steps_and_raised_edge_move_visibly() {
    for (name, t) in all_shipped_tokens() {
        for fill in [t.accent, t.bg_panel_alt, t.bubble_in, t.bubble_out] {
            assert_ne!(hover_step(fill), fill, "{name}: hover must move {fill:?}");
            if fill == WHITE {
                // Pure white is the derivations' boundary:
                // the pressed step moves toward white and
                // the raised edge anchors on white, so
                // neither can move a white fill (the native
                // light scheme's incoming bubble is pure
                // white). Hover, which steps toward black,
                // still moves it, as asserted above.
                continue;
            }
            assert_ne!(pressed_step(fill), fill, "{name}: pressed must move {fill:?}");
            assert_ne!(
                hover_step(fill),
                pressed_step(fill),
                "{name}: hover and pressed must differ on {fill:?}"
            );
            let edge = raised_edge(fill, t.text_primary);
            assert_ne!(edge, fill, "{name}: raised edge must move {fill:?}");
            assert!(
                relative_luminance(edge) > relative_luminance(fill),
                "{name}: raised edge must lighten {fill:?}"
            );
        }
    }
}

/// The active surface wash composites to the measured native
/// values on the shipped schemes: the dark rail disc and the
/// dark selected row, and the light wash over the white panel
/// and the warm rail rung.
#[test]
fn active_surface_step_lands_on_the_native_values() {
    let dark = Tokens::dark();
    assert_eq!(
        active_surface_step(dark.bg_app, dark.text_primary),
        Rgb(0x34, 0x35, 0x35),
        "dark rail disc over the rail rung"
    );
    assert_eq!(
        active_surface_step(dark.bg_panel, dark.text_primary),
        Rgb(0x2D, 0x2E, 0x2E),
        "dark selected row over the panel"
    );
    let light = Tokens::light();
    assert_eq!(
        active_surface_step(light.bg_panel, light.text_primary),
        Rgb(0xF6, 0xF5, 0xF4),
        "light selected row over the white panel"
    );
    assert_eq!(
        active_surface_step(light.bg_app, light.text_primary),
        Rgb(0xEF, 0xED, 0xEA),
        "light rail disc over the warm rail rung"
    );
}

#[test]
fn adjust_is_identity_at_defaults() {
    let t = Tokens::dark();
    assert_eq!(t.adjust(1.0, 1.0), t);
}

#[test]
fn adjust_ignores_nan_control_values() {
    let t = Tokens::dark();
    assert_eq!(t.adjust(f32::NAN, f32::NAN), t);
    assert_eq!(mix(Rgb(10, 20, 30), Rgb(200, 210, 220), f32::NAN), Rgb(10, 20, 30));
}

#[test]
fn adjust_saturation_zero_greys_everything() {
    let t = Tokens::dark().adjust(0.0, 1.0);
    for c in [t.accent, t.bubble_out, t.danger, t.bg_panel] {
        assert_eq!(c.0, c.1, "saturation 0 must equalise channels: {c:?}");
        assert_eq!(c.1, c.2, "saturation 0 must equalise channels: {c:?}");
    }
}

#[test]
fn adjust_saturation_is_monotonic() {
    let spread = |c: Rgb| i32::from(c.0.max(c.1).max(c.2)) - i32::from(c.0.min(c.1).min(c.2));
    let base = Tokens::dark();
    let low = base.adjust(0.5, 1.0).accent;
    let mid = base.adjust(1.0, 1.0).accent;
    let high = base.adjust(1.5, 1.0).accent;
    assert!(spread(low) < spread(mid), "less saturation, less spread");
    assert!(spread(mid) <= spread(high), "more saturation, more spread");
}

#[test]
fn adjust_contrast_pushes_away_from_anchor() {
    let t = Tokens::dark();
    let up = t.adjust(1.0, 1.2);
    // The near-white text gets no darker; the dark background gets
    // no lighter, contrast scales distance from the anchor.
    assert!(relative_luminance(up.text_primary) >= relative_luminance(t.text_primary) - 0.01);
    assert!(relative_luminance(up.bg_app) <= relative_luminance(t.bg_app) + 0.001);
    let down = t.adjust(1.0, 0.8);
    assert!(relative_luminance(down.text_primary) <= relative_luminance(t.text_primary) + 0.001);
}

#[test]
fn adjust_clamps_out_of_range_inputs() {
    let t = Tokens::light();
    // Must not panic and must equal the clamped transform.
    assert_eq!(t.adjust(99.0, 99.0), t.adjust(1.5, 1.2));
    assert_eq!(t.adjust(-1.0, 0.0), t.adjust(0.0, 0.8));
}

#[test]
fn glow_defaults_on_and_survives_adjust() {
    let t = Tokens::dark();
    assert!(t.glow);
    assert!(!t.with_glow(false).glow);
    assert!(t.adjust(1.2, 1.1).glow);
    assert!(!t.with_glow(false).adjust(1.2, 1.1).glow);
}

/// Every resolved token set carries the flat treatment
/// no hairline, no shadow, ladder separation
/// 1.0 and neutral warmth, in both schemes. WA Web is
/// purely flat; surfaces separate by the color ladder
/// alone.
#[test]
fn flat_treatment_is_stamped_on_shipped_tokens() {
    for dark in [true, false] {
        let t = if dark { Tokens::dark() } else { Tokens::light() };
        assert_eq!(t.treatment, Treatment::for_scheme(dark));
        assert_eq!(t.treatment.highlight_alpha, 0, "no top-edge hairline");
        assert_eq!(t.treatment.shadow_alpha, 0, "no under-shadow");
        assert_eq!(t.treatment.shadow_blur, 0);
        assert_eq!(t.treatment.shadow_offset_y, 0);
        assert_eq!(t.treatment.ladder_separation_x100, 100, "ladder never widened");
        assert_eq!(t.treatment.warmth, Warmth::Neutral, "no warmth tint");
    }
    // Every strength step resolves flat, so the QA override
    // cannot re-raise a surface.
    for strength in
        [EmbossStrength::Off, EmbossStrength::Subtle, EmbossStrength::Light, EmbossStrength::Medium]
    {
        for dark in [true, false] {
            assert_eq!(Treatment::from_strength(strength, dark), Treatment::for_scheme(dark));
        }
    }
}

/// The built-in dark ladder stands on the native Windows
/// app's floor: the chat background and the panel share
/// #161717 (lightness 0.088), a soft neutral gray, not the
/// retired near-black 0.04 floor and not the old WA Web
/// #0B141A step. The app sheet and the alt step rise from
/// the floor.
#[test]
fn dark_floor_is_a_soft_gray() {
    let t = Tokens::dark();
    assert_eq!(t.bg_chat, Rgb(0x16, 0x17, 0x17));
    assert_eq!(t.bg_panel, t.bg_chat);
    let (_, _, chat_l) = rgb_to_hsl(t.bg_chat);
    assert!(
        (0.08..=0.095).contains(&chat_l),
        "dark chat floor must be the native step, lightness {chat_l}"
    );
    let (_, _, app_l) = rgb_to_hsl(t.bg_app);
    let (_, _, panel_l) = rgb_to_hsl(t.bg_panel);
    let (_, _, alt_l) = rgb_to_hsl(t.bg_panel_alt);
    assert!(
        chat_l == panel_l && panel_l < app_l && app_l < alt_l,
        "dark stops must rise from the floor: {chat_l} {app_l} {panel_l} {alt_l}"
    );
    // The floor is a deliberate color, not near-black: its
    // luminance stays above the retired 0.04 floor's.
    assert!(
        relative_luminance(t.bg_chat) > 0.0031,
        "dark chat floor luminance too close to black: {}",
        relative_luminance(t.bg_chat)
    );
}

/// The shipped schemes' text pairs clear their floors in
/// both schemes: primary and secondary text and the danger
/// tone at the AA 4.5:1 floor on every resting surface,
/// the on-fill inks at 4.5:1 on their fills, and the
/// deemphasized family (faint text, the accent as a glyph
/// tone, the read tick on the outgoing bubble) at the
/// 3:1 floor native itself paints them at. A palette edit
/// that drops any pair under its floor fails here instead
/// of shipping an illegible scheme.
#[test]
fn shipped_text_pairs_clear_their_contrast_floors() {
    for t in [Tokens::dark(), Tokens::light()] {
        for surface in [t.bg_panel, t.bg_app, t.bg_chat, t.bg_panel_alt] {
            for ink in [t.text_primary, t.text_secondary] {
                assert!(
                    contrast_ratio(ink, surface) >= 4.5,
                    "ink {ink:?} on {surface:?}: {:.2}",
                    contrast_ratio(ink, surface)
                );
            }
        }
        assert!(contrast_ratio(t.danger, t.bg_panel) >= 4.5);
        assert!(contrast_ratio(t.on_accent(), t.accent) >= 4.5);
        assert!(contrast_ratio(t.on_danger(), t.danger) >= 4.5);
        assert!(contrast_ratio(t.badge_text, t.badge_bg) >= 4.5);
        assert!(contrast_ratio(t.text_faint, t.bg_panel) >= 3.0);
        assert!(contrast_ratio(t.accent, t.bg_panel) >= 3.0);
        assert!(contrast_ratio(t.tick_read, t.bubble_out) >= 3.0);
        // The tinted severity inks clear AA on their tints
        // in both schemes once stepped.
        for (tone, share) in [(t.warning, 0.28), (t.danger, 0.24)] {
            let fill = mix(t.bg_panel_alt, tone, share);
            let ink = contrast_stepped(tone, fill, t.text_primary);
            assert!(
                contrast_ratio(ink, fill) >= 4.5,
                "stepped {tone:?} on {fill:?}: {:.2}",
                contrast_ratio(ink, fill)
            );
        }
    }
}

#[test]
fn dark_on_accent_is_the_wds_content_on_accent_tone() {
    // --WDS-content-on-accent on the dark scheme is #0A1014,
    // not pure black; the badge wears the accent, so its text
    // carries the same tone.
    let dark = Tokens::native_dark();
    assert_eq!(dark.on_accent(), Rgb(0x0A, 0x10, 0x14));
    assert_eq!(dark.badge_text, Rgb(0x0A, 0x10, 0x14));
    // A custom accent keeps the computed on-color.
    let mut custom = dark;
    custom.accent = Rgb(0x53, 0xBD, 0xEB);
    assert_eq!(custom.on_accent(), on_color(custom.accent));
}

#[test]
fn blend_endpoints_are_exact_and_the_midpoint_switches() {
    let dark = Tokens::dark();
    let light = Tokens::light();
    assert_eq!(dark.blend(&light, 0.0), dark);
    assert_eq!(dark.blend(&light, 1.0), light);
    // Out-of-range progress clamps to the endpoints.
    assert_eq!(dark.blend(&light, -3.0), dark);
    assert_eq!(dark.blend(&light, 7.0), light);
    // Blending a scheme with itself is the identity at any
    // progress, and the non-color fields switch halfway.
    assert_eq!(dark.blend(&dark, 0.37), dark);
    let dark_glow = dark.with_glow(true);
    let light_no_glow = light.with_glow(false);
    assert!(dark_glow.blend(&light_no_glow, 0.49).glow);
    assert!(!dark_glow.blend(&light_no_glow, 0.5).glow);
}

#[test]
fn non_finite_theme_inputs_rest_at_the_start_scheme() {
    let dark = Tokens::dark();
    let light = Tokens::light();
    assert_eq!(mix(dark.accent, light.accent, f32::NAN), dark.accent);
    assert_eq!(mix(dark.accent, light.accent, f32::INFINITY), light.accent);
    assert_eq!(mix(dark.accent, light.accent, f32::NEG_INFINITY), dark.accent);
    assert_eq!(dark.blend(&light, f32::NAN), dark);
    assert_eq!(dark.adjust(f32::NAN, f32::NAN), dark);
    assert_eq!(dark.adjust(f32::NAN, 1.0), dark);
    assert_eq!(dark.adjust(1.0, f32::NAN), dark);
    // Infinite factors clamp like any out-of-range factor.
    assert_eq!(dark.adjust(f32::INFINITY, f32::INFINITY), dark.adjust(1.5, 1.2));
    assert_eq!(dark.adjust(f32::NEG_INFINITY, f32::NEG_INFINITY), dark.adjust(0.0, 0.8));
}

#[test]
fn mix_is_monotonic_and_symmetric() {
    let a = Rgb(10, 200, 30);
    let b = Rgb(250, 20, 90);
    let mut prev = mix(a, b, 0.0);
    for step in 1..=20 {
        let t = step as f32 / 20.0;
        let current = mix(a, b, t);
        // Each channel moves toward its target, never past
        // it and never backwards.
        assert!(prev.0 <= current.0 && current.0 <= b.0, "red at {t}");
        assert!(prev.1 >= current.1 && current.1 >= b.1, "green at {t}");
        assert!(prev.2 <= current.2 && current.2 <= b.2, "blue at {t}");
        assert_eq!(mix(a, b, t), mix(b, a, 1.0 - t), "symmetry at {t}");
        prev = current;
    }
    assert_eq!(prev, b);
}

#[test]
fn on_color_always_clears_aa_against_any_fill() {
    // The documented guarantee: the better of black and
    // white clears 4.5:1 against every possible fill.
    for r in (0..=255).step_by(17) {
        for g in (0..=255).step_by(17) {
            for b in (0..=255).step_by(17) {
                let fill = Rgb(r, g, b);
                let ratio = contrast_ratio(on_color(fill), fill);
                assert!(ratio >= 4.5, "{fill:?} ratio {ratio}");
            }
        }
    }
}

#[test]
fn mix_clamps_and_tolerates_non_finite_proportions() {
    let a = Rgb(10, 20, 30);
    let b = Rgb(110, 120, 130);
    assert_eq!(mix(a, b, 0.0), a);
    assert_eq!(mix(a, b, 1.0), b);
    assert_eq!(mix(a, b, 0.5), Rgb(60, 70, 80));
    assert_eq!(mix(a, b, -1.0), a, "below range clamps to the start");
    assert_eq!(mix(a, b, 2.0), b, "above range clamps to the end");
    assert_eq!(mix(a, b, f32::NAN), a, "NaN is no movement, not black");
    assert_eq!(mix(a, b, f32::INFINITY), b);
    assert_eq!(mix(a, b, f32::NEG_INFINITY), a);
}

#[test]
fn blend_endpoints_and_midpoint_switch() {
    let dark = Tokens::dark();
    let light = Tokens::light();
    assert_eq!(dark.blend(&light, 0.0).bg_app, dark.bg_app);
    assert_eq!(dark.blend(&light, 1.0).bg_app, light.bg_app);
    assert_eq!(dark.blend(&light, f32::NAN).bg_app, dark.bg_app);
    // The non-color fields switch at the midpoint.
    let mut a = Tokens::dark();
    a.glow = false;
    let mut b = Tokens::dark();
    b.glow = true;
    assert!(!a.blend(&b, 0.49).glow);
    assert!(a.blend(&b, 0.5).glow);
}

/// The dark accent already clears every ring surface, so
/// the focus ring is the accent itself there; the light
/// ring rests at its accent or steps darker toward the
/// ink, never toward the paper (the contrast table above
/// pins the 3.5:1 floor itself).
#[test]
fn focus_ring_keeps_the_dark_accent_and_never_lightens_the_light_one() {
    let dark = Tokens::dark();
    assert_eq!(dark.focus_ring(), dark.accent);
    let light = Tokens::light();
    assert!(
        relative_luminance(light.focus_ring()) <= relative_luminance(light.accent),
        "the light ring must not step toward the paper"
    );
}

//! Tests for theme tokens (split from theme.rs).
use super::*;

/// The emphasis families are built by replacement, so
/// their chains must name an emoji face explicitly: a
/// chain of Latin faces alone has no glyph for any emoji
/// and egui paints the replacement character (the bug
/// behind a community name rendering with a trailing
/// replacement character where the name ends in an emoji).
/// Every name a chain carries must also have registered
/// data: epaint panics at layout time on a dangling name.
/// Which emoji faces are registered depends on the build
/// graph (epaint's bundled faces need its default-fonts
/// feature), so the invariant is conditional: whatever
/// emoji data exists, every emphasis chain carries it.
#[test]
fn emphasis_families_carry_an_emoji_fallback() {
    let defs = font_definitions(None);
    let emoji_faces: Vec<&str> = ["NotoEmoji-Regular", "emoji-icon-font"]
        .into_iter()
        .filter(|name| defs.font_data.contains_key(*name))
        .collect();
    for name in ["medium", "semibold", "bold", "oblique"] {
        let chain = &defs.families[&egui::FontFamily::Name(name.into())];
        for face in chain {
            assert!(
                defs.font_data.contains_key(face),
                "{name} chain names {face}, which has no registered font data"
            );
        }
        for face in &emoji_faces {
            assert!(
                chain.iter().any(|f| f == face),
                "{name} chain lacks the registered emoji fallback {face}: {chain:?}"
            );
        }
    }
}

/// The semibold family leads with the bundled Roboto
/// SemiBold face (600), not Medium (500): native
/// emphasis is the variable weight 545, and 600 brackets
/// it from above. Medium stays second in the chain as the
/// same-coverage safety net for any glyph the SemiBold
/// subset lacks, ahead of the Inter SemiBold fallback.
#[test]
fn semibold_family_leads_with_roboto_semibold() {
    let defs = font_definitions(None);
    assert!(
        defs.font_data.contains_key("roboto-semibold"),
        "roboto-semibold face is not registered"
    );
    let chain = &defs.families[&egui::FontFamily::Name("semibold".into())];
    assert_eq!(
        chain.first().map(String::as_str),
        Some("roboto-semibold"),
        "semibold chain must lead with the bundled Roboto SemiBold 600 face: {chain:?}"
    );
    assert!(
        chain.iter().any(|f| f == "roboto-medium"),
        "semibold chain lost its Medium safety net: {chain:?}"
    );
}

/// End to end through the installed font set: an emoji in
/// emphasis text (names and headings paint in medium and
/// semibold) resolves to a real glyph, not the
/// replacement. Only meaningful in a build graph where an
/// emoji face is registered (the app's graph; a bare ui-kit
/// graph has no emoji data at all, in any family).
#[test]
fn emoji_resolves_in_emphasis_families() {
    let defs = font_definitions(None);
    if !defs.font_data.contains_key("NotoEmoji-Regular")
        && !defs.font_data.contains_key(crate::emoji_font::FONT_NAME)
    {
        return;
    }
    let ctx = egui::Context::default();
    install_fonts(&ctx);
    // Fonts only exist once the context has run a frame.
    let mut warm = ctx.run_ui(egui::RawInput::default(), |_| {});
    warm.textures_delta.clear();
    ctx.fonts_mut(|fonts| {
        for font_id in [semibold(15.0), medium(17.0)] {
            assert!(
                fonts.has_glyph(&font_id, '\u{1f525}'),
                "fire emoji has no glyph in {font_id:?}"
            );
        }
    });
}

#[test]
fn modal_backdrop_is_the_tinted_wds_family_per_scheme() {
    // Both schemes: the #111B21 tint, dark deeper than
    // light, and the light step still a real dim over a
    // near-white app. Color32
    // stores premultiplied channels, so the assertions
    // read the unmultiplied form back.
    // (Channels are asserted within one step: the
    // premultiplied storage rounds the smallest channel.)
    let dark = modal_backdrop(Tokens::dark(), 1.0).to_srgba_unmultiplied();
    for (got, want) in dark[..3].iter().zip([0x11, 0x1B, 0x21]) {
        assert!((*got as i16 - want as i16).abs() <= 1, "dark channel {got} vs {want}");
    }
    assert!(dark[3] > 140, "the tinted dark scrim is deeper than the old dim");
    let light = modal_backdrop(Tokens::light(), 1.0).to_srgba_unmultiplied();
    for (got, want) in light[..3].iter().zip([0x11, 0x1B, 0x21]) {
        assert!((*got as i16 - want as i16).abs() <= 1, "light channel {got} vs {want}");
    }
    assert!(light[3] >= 110, "the light scrim actually dims");
    assert!(light[3] < dark[3], "light stays a step under dark");
    // The phase scales the alpha, so the scrim fades with
    // the modal it belongs to.
    assert_eq!(modal_backdrop(Tokens::dark(), 0.0).a(), 0);
}

#[test]
fn radius_and_spacing_ladders_are_the_wds_steps() {
    // WDS shape ladder: 4 / 8 / 12 / 16 / 24 / 32, plus the
    // button steps 18 / 22. No 20 step exists in WDS shape.
    assert_eq!(
        [RADIUS_TINY, RADIUS_MICRO, RADIUS_SMALL, RADIUS_PANEL, RADIUS_SHEET, RADIUS_DIALOG],
        [4, 8, 12, 16, 24, 32]
    );
    assert_eq!(RADIUS_BUTTON, 22);
    assert_eq!(RADIUS_BUTTON_MEDIUM, 18);
    assert_eq!(RADIUS_HAIRLINE, 2);
    // Spacing: the 4 px ladder with its half steps, complete
    // from SP_HALF to SP_6 with no missing rung.
    assert_eq!(
        [SP_HALF, SP_1, SP_1_5, SP_2, SP_2_5, SP_3, SP_3_5, SP_4, SP_4_5, SP_5, SP_6],
        [2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0]
    );
    assert_eq!(SP_SECTION, SP_4, "section gap aliases the 16 rung");
}

#[test]
fn shadow_tiers_wear_the_wa_shadow_tint() {
    // --shadow-rgb: 11, 20, 26 in both schemes, every tier,
    // at the tier's shipped alpha. Compared as Color32
    // values: premultiplied storage quantizes the tint at
    // low alpha, so a channel read-back is not exact.
    for t in [Tokens::dark(), Tokens::light()] {
        // Dropdown and modal alphas are the native layers
        // (26 and 20 percent), the same in both schemes;
        // the bubble alpha keeps its scheme step.
        let (overlay_a, bubble_a, modal_a) = if t.is_light() { (66, 33, 51) } else { (66, 72, 51) };
        for (shadow, alpha) in [
            (overlay_shadow(t), overlay_a),
            (bubble_shadow(t), bubble_a),
            (modal_shadow(t), modal_a),
        ] {
            assert_eq!(shadow.color, Color32::from_rgba_unmultiplied(11, 20, 26, alpha));
            assert_eq!(shadow.spread, 0);
        }
        assert_eq!(card_shadow(t), egui::Shadow::default(), "resting cards stay flat");
    }
    let dark = Tokens::dark();
    assert_eq!((overlay_shadow(dark).offset, overlay_shadow(dark).blur), ([0, 2], 10));
    assert_eq!((bubble_shadow(dark).offset, bubble_shadow(dark).blur), ([0, 1], 1));
    assert_eq!((modal_shadow(dark).offset, modal_shadow(dark).blur), ([0, 12], 28));
}

#[test]
fn dialog_radius_is_the_wds_dialog_step() {
    assert_eq!(RADIUS_DIALOG, 32);
    assert_eq!(RADIUS_PANEL, 16, "menus and popovers keep the WDS card radius ");
    assert_eq!(RADIUS_BOTTOM_SHEET, 24);
    assert_eq!(POPOVER_PADDING, 16);
    assert_eq!(MENU_PAD_Y, 8);
}

#[test]
fn type_scale_is_the_wds_ladder() {
    // + sizes and line-heights on the WDS
    // ladder only; the off-ladder steps are gone.
    assert_eq!(TEXT_CAPTION, 12.0);
    assert_eq!(TEXT_BODY2, 14.0);
    assert_eq!(TEXT_BODY, 16.0);
    assert_eq!(TEXT_HEADING, 22.0);
    assert_eq!(TEXT_HEADLINE1, 24.0);
    assert_eq!(TEXT_TITLE, 28.0);
    assert_eq!(TEXT_DIALOG_TITLE, 20.0);
    assert_eq!(TEXT_DIALOG_BODY, 15.0);
    assert_eq!(TEXT_LARGE_TITLE, 32.0);
    assert_eq!(LEADING_BODY1, 24.0);
    assert_eq!(LEADING_BODY2, 20.0);
    assert_eq!(LEADING_BODY3, 16.0);
    assert_eq!(LEADING_TITLE, 32.0);
}

#[test]
fn floating_frames_carry_the_native_geometry() {
    for t in [Tokens::dark(), Tokens::light()] {
        let menu = menu_frame(t);
        assert_eq!(menu.corner_radius, egui::CornerRadius::same(RADIUS_PANEL));
        assert_eq!(menu.inner_margin, egui::Margin::symmetric(0, MENU_PAD_Y));
        assert_eq!(menu.shadow, overlay_shadow(t));
        let popup = popup_frame(t);
        assert_eq!(popup.inner_margin, egui::Margin::symmetric(POPOVER_PADDING, POPOVER_PADDING));
        let dialog = dialog_frame(t);
        assert_eq!(dialog.corner_radius, egui::CornerRadius::same(RADIUS_DIALOG));
        assert_eq!(dialog.shadow, modal_shadow(t));
        let sheet = bottom_sheet_frame(t);
        assert_eq!(sheet.corner_radius, egui::CornerRadius::same(RADIUS_BOTTOM_SHEET));
        assert_eq!(sheet.shadow, modal_shadow(t));
        let drawer = drawer_frame(t);
        assert_eq!(drawer.corner_radius, egui::CornerRadius::ZERO);
        assert_eq!(drawer.shadow, egui::Shadow::default());
        assert_eq!(drawer.stroke, egui::Stroke::NONE);
        assert_eq!(drawer.inner_margin, egui::Margin::symmetric(DRAWER_INSET_X, DRAWER_INSET_Y));
    }
    // The native shadow geometry, pinned: dropdown
    // 0 2px 10px at 26 percent, modal 0 12px 28px at
    // 20 percent, identical in both schemes.
    assert_eq!(overlay_shadow(Tokens::dark()), overlay_shadow(Tokens::light()));
    assert_eq!(overlay_shadow(Tokens::dark()).offset, [0, 2]);
    assert_eq!(overlay_shadow(Tokens::dark()).blur, 10);
    assert_eq!(modal_shadow(Tokens::dark()), modal_shadow(Tokens::light()));
    assert_eq!(modal_shadow(Tokens::dark()).offset, [0, 12]);
    assert_eq!(modal_shadow(Tokens::dark()).blur, 28);
}

#[test]
fn apply_visuals_pins_the_interaction_contract() {
    let ctx = egui::Context::default();
    apply_visuals(&ctx, Tokens::dark());
    let style = ctx.global_style();
    let interaction = &style.interaction;
    assert!(!interaction.selectable_labels);
    assert!(interaction.show_tooltips_only_when_still);
    assert_eq!(interaction.tooltip_delay, 0.5);
    assert_eq!(interaction.tooltip_grace_time, 0.2);
    assert_eq!(ctx.global_style().visuals.interact_cursor, Some(egui::CursorIcon::PointingHand));
}

#[test]
fn ground_step_fill_separates_from_the_ground_in_both_schemes() {
    // The empty-state discs and tiles rest on the app
    // ground. In the light scheme the search rung and the
    // ground share a luminance, so a disc in that rung
    // vanished; the ground step must separate by a visible
    // margin in both schemes, and the dark steps must stay
    // on the measured rungs they replace.
    for t in [Tokens::dark(), Tokens::light()] {
        for step in [0.045, 0.08, 0.10] {
            let fill = ground_step_fill(t, step, 0.0);
            let ground = rgb(t.bg_app);
            let gap = (i32::from(fill.r()) - i32::from(ground.r())).abs()
                + (i32::from(fill.g()) - i32::from(ground.g())).abs()
                + (i32::from(fill.b()) - i32::from(ground.b())).abs();
            assert!(gap >= 24, "step {step} fill {fill:?} on ground {ground:?}");
        }
    }
    let dark = Tokens::dark();
    assert_eq!(ground_step_fill(dark, 0.045, 0.0), rgb(dark.bg_tile));
    let disc = ground_step_fill(dark, 0.08, 0.0);
    assert!((i32::from(disc.r()) - i32::from(dark.bg_search.0)).abs() <= 1);
    assert!((i32::from(disc.g()) - i32::from(dark.bg_search.1)).abs() <= 1);
    // Hover steps further from the ground, never back.
    let light = Tokens::light();
    assert!(ground_step_fill(light, 0.08, 1.0).r() < ground_step_fill(light, 0.08, 0.0).r());
    assert!(ground_step_fill(dark, 0.08, 1.0).r() > ground_step_fill(dark, 0.08, 0.0).r());
}

#[test]
fn panel_step_fill_separates_from_the_panel_in_both_schemes() {
    // Discs, placeholder tiles and hover discs rest on the
    // panel. In the light scheme the alt rung equals the
    // panel, so those shapes vanished; the panel step must
    // separate by a visible margin in both schemes while the
    // dark step stays on the measured alt rung.
    for t in [Tokens::dark(), Tokens::light()] {
        let fill = panel_step_fill(t);
        let panel = rgb(t.bg_panel);
        let gap = (i32::from(fill.r()) - i32::from(panel.r())).abs()
            + (i32::from(fill.g()) - i32::from(panel.g())).abs()
            + (i32::from(fill.b()) - i32::from(panel.b())).abs();
        assert!(gap >= 24, "fill {fill:?} on panel {panel:?}");
    }
    let dark = Tokens::dark();
    let fill = panel_step_fill(dark);
    assert!((i32::from(fill.r()) - i32::from(dark.bg_panel_alt.0)).abs() <= 1);
    assert!((i32::from(fill.g()) - i32::from(dark.bg_panel_alt.1)).abs() <= 1);
    assert!((i32::from(fill.b()) - i32::from(dark.bg_panel_alt.2)).abs() <= 1);
}

/// The bundled Roboto digits share one advance, so clocks,
/// counts and timers keep their width as the digits change
/// (tabular figures by construction, no layout shift in
/// the meta row or the badge). Pin it through the real
/// layout path: every digit, and same-length clock strings
/// with different digits, measure the same width.
#[test]
fn roboto_digits_are_tabular() {
    let ctx = egui::Context::default();
    install_fonts(&ctx);
    // Fonts exist only after the first pass.
    let mut warm = ctx.run_pass(egui::RawInput::default(), |_| {});
    warm.textures_delta.clear();
    let width = |text: &str| {
        ctx.fonts_mut(|f| {
            f.layout_no_wrap(
                text.to_owned(),
                egui::FontId::proportional(TEXT_LABEL),
                egui::Color32::WHITE,
            )
            .size()
            .x
        })
    };
    let digit = width("0");
    for d in "123456789".chars() {
        assert!(
            (width(&d.to_string()) - digit).abs() < 0.01,
            "digit {d} width {} vs 0 width {digit}",
            width(&d.to_string())
        );
    }
    assert!((width("11:11") - width("08:59")).abs() < 0.01);
    assert!((width("111") - width("888")).abs() < 0.01);
}

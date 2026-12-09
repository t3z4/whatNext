//! The opt-in Custom Theme model: a directed, user-chosen
//! recoloring layered over the native token tables.
//!
//! The default is off, and off is the identity: the native
//! dark and light tables paint exactly as measured. Turning
//! it on is a whatNext settings choice only; it changes no
//! layout, wording, protocol, account state, or branding,
//! and Reset returns to the native tables. The choices are
//! directed rather than free-form: five main accent colors,
//! an optional two-stop gradient from hex codes, a radius
//! scale over the native radius ladder, and advanced hex
//! overrides for a small named set of surfaces. Every
//! derivation (badge, chip, outgoing bubble, on-colors) is
//! computed here from the chosen colors, with WCAG contrast
//! warnings for the pairs the user can break.

use serde::{Deserialize, Serialize};

use super::{contrast_ratio, mix, on_color, Rgb, Tokens};

/// Why a hex code did not parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HexError {
    /// Not 3 or 6 hex digits (with an optional leading `#`).
    BadLength,
    /// A character that is not a hex digit.
    BadDigit,
}

impl Rgb {
    /// Parses `#RRGGBB`, `RRGGBB`, `#RGB`, or `RGB`.
    pub fn parse_hex(text: &str) -> Result<Self, HexError> {
        let digits = text.trim().strip_prefix('#').unwrap_or_else(|| text.trim());
        let nibble = |c: u8| -> Result<u8, HexError> {
            match c {
                b'0'..=b'9' => Ok(c - b'0'),
                b'a'..=b'f' => Ok(c - b'a' + 10),
                b'A'..=b'F' => Ok(c - b'A' + 10),
                _ => Err(HexError::BadDigit),
            }
        };
        let bytes = digits.as_bytes();
        match bytes.len() {
            3 => Ok(Self(nibble(bytes[0])? * 17, nibble(bytes[1])? * 17, nibble(bytes[2])? * 17)),
            6 => {
                let pair = |i: usize| -> Result<u8, HexError> {
                    Ok(nibble(bytes[i])? * 16 + nibble(bytes[i + 1])?)
                };
                Ok(Self(pair(0)?, pair(2)?, pair(4)?))
            }
            _ => Err(HexError::BadLength),
        }
    }
}

/// The runtime corner-radius ladder. The native values are
/// the WDS steps the constants in ui-kit pin; a custom
/// radius scale multiplies the whole ladder so every
/// surface that reads `Tokens::radius` moves together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RadiusTokens {
    /// Panels, cards, menus, popovers (native 16).
    pub panel: u8,
    /// Centered dialogs (native 32).
    pub dialog: u8,
    /// Small surfaces and controls (native 12).
    pub small: u8,
    /// Micro surfaces and rows (native 8).
    pub micro: u8,
    /// Message bubbles (native 12).
    pub bubble: u8,
}

impl Default for RadiusTokens {
    fn default() -> Self {
        Self::native()
    }
}

impl RadiusTokens {
    /// The native ladder, identical to the ui-kit constants.
    #[must_use]
    pub const fn native() -> Self {
        Self { panel: 16, dialog: 32, small: 12, micro: 8, bubble: 12 }
    }

    /// The ladder at a scale (1.0 is native), clamped to
    /// 0.0..=2.0 and rounded per step. Dialog keeps at
    /// least the panel step so dialogs never read sharper
    /// than the menus under them.
    #[must_use]
    pub fn scaled(scale: f32) -> Self {
        let scale = scale.clamp(0.0, 2.0);
        let step = |base: u8| (f32::from(base) * scale).round().clamp(0.0, 64.0) as u8;
        let native = Self::native();
        let panel = step(native.panel);
        Self {
            panel,
            dialog: step(native.dialog).max(panel),
            small: step(native.small),
            micro: step(native.micro),
            bubble: step(native.bubble),
        }
    }
}

/// A two-stop gradient for accent surfaces, from the user's
/// hex codes. Painted where the accent fills a shape the
/// preview and composer own; token colors stay the flat
/// midpoint so every other surface keeps one accent value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gradient {
    /// The first stop.
    pub from: Rgb,
    /// The second stop.
    pub to: Rgb,
}

impl Gradient {
    /// The flat accent value the rest of the token set uses.
    #[must_use]
    pub fn midpoint(self) -> Rgb {
        mix(self.from, self.to, 0.5)
    }
}

/// The five main accent colors. Green is the native accent
/// family; the other four are directed alternatives in the
/// same register (saturated, mid-lightness), not arbitrary
/// picks. The exact value resolves per scheme so each color
/// keeps its contrast footing on dark and light surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AccentChoice {
    /// The native WhatsApp green.
    #[default]
    Green,
    /// Blue.
    Blue,
    /// Purple.
    Purple,
    /// Orange.
    Orange,
    /// Pink.
    Pink,
}

impl AccentChoice {
    /// All five, in settings order.
    pub const ALL: [Self; 5] = [Self::Green, Self::Blue, Self::Purple, Self::Orange, Self::Pink];

    /// The accent value for a scheme. Green returns the
    /// scheme's own native accent untouched.
    #[must_use]
    pub fn rgb(self, base: &Tokens) -> Rgb {
        let dark = !base.is_light();
        match (self, dark) {
            (Self::Green, _) => base.accent,
            (Self::Blue, true) => Rgb(0x3D, 0x9B, 0xF5),
            (Self::Blue, false) => Rgb(0x0B, 0x6E, 0xC9),
            (Self::Purple, true) => Rgb(0xA8, 0x7E, 0xF0),
            (Self::Purple, false) => Rgb(0x6D, 0x3F, 0xC9),
            (Self::Orange, true) => Rgb(0xF5, 0x8C, 0x3D),
            (Self::Orange, false) => Rgb(0xC9, 0x5A, 0x0B),
            (Self::Pink, true) => Rgb(0xF0, 0x5E, 0x9E),
            (Self::Pink, false) => Rgb(0xC2, 0x18, 0x5B),
        }
    }
}

/// One contrast pair the custom colors leave below the
/// WCAG AA floor for body text (4.5:1). The theme still
/// applies; the settings page names the pair so the user
/// can fix it, and on-colors are always auto-computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContrastWarning {
    /// The pair, as a stable id the UI localizes.
    pub pair: &'static str,
    /// The measured ratio times 100.
    pub ratio_x100: u16,
}

/// The persisted Custom Theme choice. Every field defaults,
/// so a settings document written before the feature loads
/// as the disabled native theme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CustomTheme {
    /// Opt-in switch. Off paints the native tables exactly.
    pub enabled: bool,
    /// The main accent color.
    pub accent: AccentChoice,
    /// Whether the gradient replaces the flat accent.
    pub gradient_enabled: bool,
    /// Gradient first stop, as typed (`#RRGGBB`).
    pub gradient_from: String,
    /// Gradient second stop, as typed.
    pub gradient_to: String,
    /// Radius scale times 100 (100 is native, 0..=200).
    pub radius_scale_x100: u16,
    /// Advanced override: panel and chat surfaces, hex.
    pub surface: Option<String>,
    /// Advanced override: incoming bubble, hex.
    pub bubble_in: Option<String>,
    /// Advanced override: outgoing bubble, hex.
    pub bubble_out: Option<String>,
    /// Advanced override: primary text, hex.
    pub text_primary: Option<String>,
}

impl CustomTheme {
    /// The radius scale as a multiplier. A stored 0 means
    /// the field was never written (serde default), which
    /// reads as native; the slider's own floor is 25.
    #[must_use]
    pub fn radius_scale(&self) -> f32 {
        if self.radius_scale_x100 == 0 {
            1.0
        } else {
            f32::from(self.radius_scale_x100.min(200)) / 100.0
        }
    }

    /// The parsed gradient, when enabled and both stops
    /// parse. Invalid hex paints no gradient; the settings
    /// page shows the error state instead.
    #[must_use]
    pub fn gradient(&self) -> Option<Gradient> {
        if !self.gradient_enabled {
            return None;
        }
        Some(Gradient {
            from: Rgb::parse_hex(&self.gradient_from).ok()?,
            to: Rgb::parse_hex(&self.gradient_to).ok()?,
        })
    }

    /// Applies the choice over a native token set. Disabled
    /// is the identity, byte for byte. Enabled derives the
    /// badge, chip, selected glyph, and outgoing bubble
    /// from the accent (or gradient midpoint), applies the
    /// advanced overrides that parse, stamps the radius
    /// ladder, and reports the contrast pairs below AA.
    #[must_use]
    pub fn apply(&self, base: Tokens) -> (Tokens, Vec<ContrastWarning>) {
        if !self.enabled {
            return (base, Vec::new());
        }
        let mut t = base;
        let dark = !base.is_light();
        let gradient = self.gradient();
        let accent = gradient.map_or_else(|| self.accent.rgb(&base), Gradient::midpoint);
        let native_accent = accent == base.accent && gradient.is_none();
        t.accent = accent;
        t.gradient = gradient;
        if !native_accent {
            // The badge derives from the accent only for
            // a directed choice: the native badge is not
            // the accent on the light table (#25D366
            // against #1DAA61), so stamping it for the
            // green choice recolored every badge while
            // the page promised the native theme.
            t.badge_bg = accent;
            t.badge_text = on_color(accent);
            // The chip and outgoing bubble are the accent
            // stepped into the panel ground, the same
            // relationship the native green pair carries:
            // deep on dark, pale on light, so primary text
            // keeps its footing on both.
            let chip_mix = if dark { 0.30 } else { 0.22 };
            let bubble_mix = if dark { 0.42 } else { 0.24 };
            t.chip_active = mix(base.bg_panel, accent, chip_mix);
            t.bubble_out = mix(base.bg_panel, accent, bubble_mix);
            t.nav_selected_glyph = mix(accent, base.text_primary, 0.35);
        }
        if let Some(surface) = self.surface.as_deref().and_then(|s| Rgb::parse_hex(s).ok()) {
            t.bg_panel = surface;
            t.bg_chat = surface;
            t.bg_app = mix(surface, base.text_primary, 0.04);
            t.bg_panel_alt = mix(surface, base.text_primary, 0.07);
            t.bg_search = mix(surface, base.text_primary, 0.11);
            t.border = mix(surface, base.text_primary, 0.14);
        }
        if let Some(c) = self.bubble_in.as_deref().and_then(|s| Rgb::parse_hex(s).ok()) {
            t.bubble_in = c;
        }
        if let Some(c) = self.bubble_out.as_deref().and_then(|s| Rgb::parse_hex(s).ok()) {
            t.bubble_out = c;
        }
        if let Some(c) = self.text_primary.as_deref().and_then(|s| Rgb::parse_hex(s).ok()) {
            t.text_primary = c;
            t.text_secondary = mix(c, t.bg_panel, 0.38);
            t.text_faint = mix(c, t.bg_panel, 0.58);
        }
        t.radius = RadiusTokens::scaled(self.radius_scale());
        (t, contrast_warnings(&t))
    }
}

/// The AA check over the pairs a custom theme can break.
/// Secondary text rides the same surfaces as primary text
/// (previews, subtitles), and primary text rides the
/// selected chip, so both pairs warn too. A gradient paints
/// the outgoing bubble and the composer disc from its two
/// stops, not from the flat midpoint the token pairs above
/// measure, so each stop is checked against the text that
/// sits on it: a gradient whose midpoint clears AA can
/// still leave one end unreadable.
fn contrast_warnings(t: &Tokens) -> Vec<ContrastWarning> {
    let mut pairs: Vec<(&'static str, Rgb, Rgb)> = vec![
        ("text_on_surface", t.text_primary, t.bg_panel),
        ("secondary_on_surface", t.text_secondary, t.bg_panel),
        ("text_on_chip", t.text_primary, t.chip_active),
        ("text_on_bubble_in", t.text_primary, t.bubble_in),
        ("text_on_bubble_out", t.text_primary, t.bubble_out),
        ("badge", t.badge_text, t.badge_bg),
        ("on_accent", t.on_accent(), t.accent),
    ];
    if let Some(gradient) = t.gradient {
        pairs.push(("text_on_gradient_from", t.text_primary, gradient.from));
        pairs.push(("text_on_gradient_to", t.text_primary, gradient.to));
    }
    pairs
        .into_iter()
        .filter_map(|(pair, fg, bg)| {
            let ratio = contrast_ratio(fg, bg);
            (ratio < 4.5)
                .then_some(ContrastWarning { pair, ratio_x100: (ratio * 100.0).round() as u16 })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parses_long_short_and_bare_forms() {
        assert_eq!(Rgb::parse_hex("#21C063"), Ok(Rgb(0x21, 0xC0, 0x63)));
        assert_eq!(Rgb::parse_hex("21c063"), Ok(Rgb(0x21, 0xC0, 0x63)));
        assert_eq!(Rgb::parse_hex("#2C6"), Ok(Rgb(0x22, 0xCC, 0x66)));
        assert_eq!(Rgb::parse_hex("  #FFFFFF "), Ok(Rgb(255, 255, 255)));
    }

    #[test]
    fn hex_rejects_bad_length_and_digits() {
        assert_eq!(Rgb::parse_hex("#12345"), Err(HexError::BadLength));
        assert_eq!(Rgb::parse_hex(""), Err(HexError::BadLength));
        assert_eq!(Rgb::parse_hex("#GGGGGG"), Err(HexError::BadDigit));
        assert_eq!(Rgb::parse_hex("#12Z456"), Err(HexError::BadDigit));
    }

    #[test]
    fn disabled_custom_theme_is_the_native_identity() {
        for base in [Tokens::native_dark(), Tokens::native_light()] {
            let (out, warnings) = CustomTheme::default().apply(base);
            assert_eq!(out, base);
            assert!(warnings.is_empty());
            // Even a fully configured theme paints native
            // while the opt-in switch is off.
            let configured = CustomTheme {
                accent: AccentChoice::Pink,
                radius_scale_x100: 200,
                surface: Some("#101010".to_owned()),
                ..CustomTheme::default()
            };
            assert_eq!(configured.apply(base).0, base);
        }
    }

    #[test]
    fn native_green_keeps_the_native_derivations() {
        // Enabled with every other choice at its default
        // is the native table byte for byte on both
        // schemes, badge included: the light badge is
        // not the light accent, so a derivation stamped
        // for green shows there first.
        for base in [Tokens::native_dark(), Tokens::native_light()] {
            let theme = CustomTheme { enabled: true, ..CustomTheme::default() };
            let (out, _) = theme.apply(base);
            assert_eq!(out, base);
        }
    }

    #[test]
    fn accent_choice_derives_badge_chip_and_bubble() {
        let base = Tokens::native_dark();
        let theme =
            CustomTheme { enabled: true, accent: AccentChoice::Blue, ..CustomTheme::default() };
        let (out, warnings) = theme.apply(base);
        assert_eq!(out.accent, AccentChoice::Blue.rgb(&base));
        assert_eq!(out.badge_bg, out.accent);
        assert_eq!(out.badge_text, on_color(out.accent));
        assert_ne!(out.chip_active, base.chip_active);
        assert_ne!(out.bubble_out, base.bubble_out);
        assert!(warnings.iter().all(|w| w.pair != "badge"), "auto on-color clears AA");
    }

    #[test]
    fn gradient_midpoint_becomes_the_flat_accent() {
        let theme = CustomTheme {
            enabled: true,
            gradient_enabled: true,
            gradient_from: "#000000".to_owned(),
            gradient_to: "#FFFFFF".to_owned(),
            ..CustomTheme::default()
        };
        let (out, _) = theme.apply(Tokens::native_dark());
        assert_eq!(out.gradient.map(Gradient::midpoint), Some(Rgb(128, 128, 128)));
        assert_eq!(out.accent, Rgb(128, 128, 128));
        // Invalid hex paints no gradient and keeps the accent.
        let bad = CustomTheme { gradient_from: "#XYZ".to_owned(), ..theme };
        let (out, _) = bad.apply(Tokens::native_dark());
        assert_eq!(out.gradient, None);
        assert_eq!(out.accent, Tokens::native_dark().accent);
    }

    #[test]
    fn advanced_overrides_apply_and_bad_hex_is_ignored() {
        let theme = CustomTheme {
            enabled: true,
            surface: Some("#20242E".to_owned()),
            bubble_in: Some("not-a-color".to_owned()),
            text_primary: Some("#FFFFFF".to_owned()),
            ..CustomTheme::default()
        };
        let base = Tokens::native_dark();
        let (out, _) = theme.apply(base);
        assert_eq!(out.bg_panel, Rgb(0x20, 0x24, 0x2E));
        assert_eq!(out.bg_chat, Rgb(0x20, 0x24, 0x2E));
        assert_eq!(out.bubble_in, base.bubble_in, "bad hex leaves the native bubble");
        assert_eq!(out.text_primary, Rgb(255, 255, 255));
    }

    #[test]
    fn contrast_guard_names_the_broken_pair() {
        // White text forced onto a white surface.
        let theme = CustomTheme {
            enabled: true,
            surface: Some("#FFFFFF".to_owned()),
            text_primary: Some("#FFFFFF".to_owned()),
            ..CustomTheme::default()
        };
        let (_, warnings) = theme.apply(Tokens::native_light());
        assert!(warnings.iter().any(|w| w.pair == "text_on_surface" && w.ratio_x100 < 450));
    }

    #[test]
    fn directed_accents_raise_no_contrast_warnings() {
        // Every directed accent, on both schemes, keeps
        // every checked pair at or above the AA floor, so
        // the warning list stays empty until the user
        // actually breaks a pair with hex overrides.
        for base in [Tokens::native_dark(), Tokens::native_light()] {
            for accent in AccentChoice::ALL {
                let theme = CustomTheme { enabled: true, accent, ..CustomTheme::default() };
                let (_, warnings) = theme.apply(base);
                assert!(warnings.is_empty(), "{accent:?} on {base:?}: {warnings:?}");
            }
        }
    }

    #[test]
    fn gradient_stops_warn_beyond_the_flat_pairs() {
        // The shipped gradient example: the flat pairs
        // measure the derived bubble mix, never the stops
        // themselves, and the pink stop leaves primary
        // text at about 3.9:1 on dark.
        let theme = CustomTheme {
            enabled: true,
            gradient_enabled: true,
            gradient_from: "#7C3AED".to_owned(),
            gradient_to: "#DB2777".to_owned(),
            ..CustomTheme::default()
        };
        let (_, warnings) = theme.apply(Tokens::native_dark());
        assert!(
            warnings.iter().any(|w| w.pair == "text_on_gradient_to" && w.ratio_x100 < 450),
            "pink stop warns: {warnings:?}"
        );
        assert!(
            warnings.iter().all(|w| w.pair != "text_on_gradient_from"),
            "purple stop clears on dark: {warnings:?}"
        );
        // On light the purple stop is the unreadable end.
        let (_, warnings) = theme.apply(Tokens::native_light());
        assert!(
            warnings.iter().any(|w| w.pair == "text_on_gradient_from" && w.ratio_x100 < 450),
            "purple stop warns on light: {warnings:?}"
        );
    }

    #[test]
    fn secondary_text_and_chip_pairs_warn_when_broken() {
        // A mid-grey surface under the dark scheme leaves
        // secondary text below AA while primary text still
        // clears it, so only the secondary pair may warn
        // for the surface.
        let theme = CustomTheme {
            enabled: true,
            surface: Some("#5A5A5A".to_owned()),
            ..CustomTheme::default()
        };
        let (_, warnings) = theme.apply(Tokens::native_dark());
        assert!(
            warnings.iter().any(|w| w.pair == "secondary_on_surface"),
            "secondary pair warns: {warnings:?}"
        );
    }

    #[test]
    fn radius_ladder_scales_from_native() {
        assert_eq!(RadiusTokens::scaled(1.0), RadiusTokens::native());
        assert_eq!(
            RadiusTokens::scaled(0.5),
            RadiusTokens { panel: 8, dialog: 16, small: 6, micro: 4, bubble: 6 }
        );
        assert_eq!(RadiusTokens::scaled(2.0).panel, 32);
        assert_eq!(RadiusTokens::scaled(9.0), RadiusTokens::scaled(2.0), "clamped");
        assert_eq!(CustomTheme::default().radius_scale(), 1.0, "unwritten reads native");
    }

    #[test]
    fn persistence_roundtrip_and_old_document_defaults() {
        let theme = CustomTheme {
            enabled: true,
            accent: AccentChoice::Purple,
            gradient_enabled: true,
            gradient_from: "#7C3AED".to_owned(),
            gradient_to: "#DB2777".to_owned(),
            radius_scale_x100: 150,
            bubble_out: Some("#312E81".to_owned()),
            ..CustomTheme::default()
        };
        let json = serde_json::to_string(&theme).expect("serialize");
        let back: CustomTheme = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, theme);
        // A document from before the feature: no fields at all.
        let old: CustomTheme = serde_json::from_str("{}").expect("old document");
        assert_eq!(old, CustomTheme::default());
        assert!(!old.enabled);
    }
}

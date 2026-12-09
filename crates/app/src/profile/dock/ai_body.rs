//! The AI profile dock body (split from dock.rs).

use super::*;

/// The AI profile body, in the style of Meta AI's profile: a short
/// capability description under the header, then suggestion chips
/// that drop a starter prompt into the composer. Flat fills only,
/// no gradients: the sparkle avatar in the header carries the AI
/// identity. `description` and `suggestions` are resolved by the
/// caller (the description differs between demo and live data).
pub(crate) fn profile_ai_body(
    ui: &mut egui::Ui,
    t: Tokens,
    description: &str,
    suggestions: &[String],
    intents: &mut ProfileIntents,
) {
    ui.add_space(SP_2);
    ui.label(RichText::new(description).size(CAPTION).color(rgb(t.text_secondary)));
    ui.add_space(SP_3);
    ui.label(
        RichText::new(crate::i18n::t("profile.ai_suggest_label"))
            .size(CAPTION)
            .strong()
            .color(rgb(t.text_primary)),
    );
    ui.add_space(SP_1);
    ui.horizontal_wrapped(|ui| {
        for s in suggestions {
            if chip(ui, s, false, t).clicked() {
                intents.suggestion = Some(s.clone());
            }
        }
    });
}

//! The location dialog's footer: place name, muted
//! coordinates, the move-the-pin hint and the actions.
//! Split from `location_map` (the map surface) so each
//! file stays under the module ceiling.

use crate::tokens;
use eframe::egui::{self, FontId, RichText, Stroke};

use crate::theme::{rgb, SP_1, SP_2, SP_3};

use super::location_map::layer_stroke;

/// The location dialog's footer, the same anatomy at
/// every width so nothing reorders between themes or
/// window sizes: the place name label with the pin
/// coordinates demoted to small muted text on the same
/// baseline, the place name field full width with a
/// visible fill and hairline, then the move-the-pin hint
/// on the left and Cancel / Send location on the right,
/// primary rightmost. Returns (cancel, send).
pub(crate) fn location_footer(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    draft: &mut crate::state::LocationDraft,
    content_w: f32,
) -> (bool, bool) {
    let mut cancel = false;
    let mut send = false;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(crate::i18n::t("attach.location_name"))
                .font(crate::theme::medium(tokens::rich::BODY_SIZE))
                .color(rgb(t.text_primary)),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{:.5}, {:.5}", draft.pin_latitude, draft.pin_longitude))
                    .size(tokens::rich::LOCATION_CAPTION_SIZE)
                    .color(rgb(t.text_faint)),
            );
        });
    });
    ui.add_space(SP_1);
    place_name_field(ui, t, draft, content_w);
    ui.add_space(SP_3);
    // On a narrow dialog the hint cannot share the row
    // with Cancel and Send location without squeezing the
    // actions past the card edge: it stacks above them,
    // and the actions keep their right-aligned anatomy.
    if location_footer_stacked(content_w) {
        ui.label(
            RichText::new(crate::i18n::t("attach.location_map_hint"))
                .size(tokens::rich::LOCATION_LABEL_SIZE)
                .color(rgb(t.text_secondary)),
        );
        ui.add_space(SP_2);
    }
    ui.horizontal(|ui| {
        if !location_footer_stacked(content_w) {
            ui.label(
                RichText::new(crate::i18n::t("attach.location_map_hint"))
                    .size(tokens::rich::LOCATION_LABEL_SIZE)
                    .color(rgb(t.text_secondary)),
            );
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Right-to-left: Send is added first so it
            // lands rightmost, Cancel to its left, in
            // every theme and at every width.
            if crate::widgets::button(
                ui,
                t,
                &crate::i18n::t("attach.location_send"),
                crate::widgets::Btn::Primary,
            )
            .clicked()
            {
                send = true;
            }
            ui.add_space(SP_2);
            if crate::widgets::button(
                ui,
                t,
                &crate::i18n::t("common.cancel"),
                crate::widgets::Btn::Quiet,
            )
            .clicked()
            {
                cancel = true;
            }
        });
    });
    (cancel, send)
}

/// The place name field: a full-width recessed field with
/// a visible tile-rung fill and hairline in both schemes
/// (the shared field fill all but vanishes on the dialog
/// surface), an accent ring while focused, and the hint
/// naming what belongs in it.
fn place_name_field(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    draft: &mut crate::state::LocationDraft,
    width: f32,
) {
    let fill = if t.is_light() { t.bg_tile } else { t.bg_panel_alt };
    let frame = egui::Frame::new()
        .fill(rgb(fill))
        .corner_radius(egui::CornerRadius::same(t.radius.small))
        .stroke(Stroke::new(1.0_f32, layer_stroke(t)))
        .inner_margin(egui::Margin::symmetric(14, 11));
    let shown = frame.show(ui, |ui| {
        ui.add(
            egui::TextEdit::singleline(&mut draft.name)
                .hint_text(crate::i18n::t("attach.location_name_hint"))
                .font(FontId::proportional(tokens::rich::LOCATION_BODY_SIZE))
                .frame(egui::Frame::NONE)
                .desired_width((width - 28.0).max(60.0)),
        )
    });
    if shown.inner.has_focus() {
        ui.painter().rect_stroke(
            shown.response.rect,
            egui::CornerRadius::same(t.radius.small),
            Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
}

/// Whether the footer stacks its hint above the actions:
/// below this width the hint plus Cancel and Send location
/// no longer fit one row inside the card.
fn location_footer_stacked(content_w: f32) -> bool {
    content_w < 520.0
}

#[cfg(test)]
mod tests {
    use super::location_footer_stacked;

    #[test]
    fn narrow_footers_stack_the_hint_above_the_actions() {
        assert!(location_footer_stacked(280.0), "the narrowest dialog stacks");
        assert!(location_footer_stacked(384.0));
        assert!(!location_footer_stacked(832.0), "the wide dialog keeps one row");
    }
}

//! The phone-number dialpad body: the one construction both
//! number-entry surfaces share (the new-chat dialpad step and
//! the Calls panel's call-a-number dialog). Pure drawing over
//! plain view data, like the rest of ui-kit: the caller owns
//! the number, the lookup state and what confirming means.

use crate::theme::{rgb, SP_1, SP_2};
use crate::tokens::{widgets, TEXT_CAPTION, TEXT_HEADLINE1};
use core::theme::Tokens;
use egui::{self, Align2, CornerRadius, FontId, RichText, Sense, Stroke, Vec2};

/// The dialpad's words, resolved by the caller (ui-kit carries
/// no locale table).
pub struct DialpadLabels<'a> {
    /// The number field's hint.
    pub hint: &'a str,
    /// The centred line under the field.
    pub subtitle: &'a str,
    /// The checking row's label, while a lookup is in flight.
    pub checking: &'a str,
    /// The not-on-WhatsApp line, already formatted, when the
    /// lookup answered that way.
    pub not_found: Option<&'a str>,
    /// The lookup failure line, when it failed.
    pub error: Option<&'a str>,
}

/// What one dialpad frame asked for: Enter was pressed (the
/// caller decides whether the number may submit) and the
/// keypad key clicked, if any (the caller applies it to the
/// number).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DialpadAction {
    pub enter: bool,
    pub pressed: Option<&'static str>,
}

/// The dialpad body: a number input with the accent outline,
/// the subtitle, the lookup's inline state, and the full
/// on-screen keypad (digits with their letter groups, '+', 0,
/// backspace). The step does not scroll, as in the native
/// frame: the keypad rows shrink to the height the surface
/// offers instead of sliding under it, and the lookup state
/// paints in a reserved slot so checking, not-found and
/// error lines never shift the keys. `id_salt` separates the
/// two surfaces' input identities and their hover keys.
pub fn dialpad_body(
    ui: &mut egui::Ui,
    t: Tokens,
    id_salt: &'static str,
    phone: &mut String,
    checking: bool,
    labels: &DialpadLabels<'_>,
) -> DialpadAction {
    let mut action = DialpadAction::default();
    // The number input: a rounded field with the green
    // outline, the native dialpad construction.
    let width = ui.available_width();
    let frame = egui::Frame::new()
        .stroke(Stroke::new(1.5, rgb(t.accent)))
        .corner_radius(CornerRadius::same(widgets::DIALPAD_FIELD_RADIUS))
        .inner_margin(egui::Margin::symmetric(12, 10));
    frame.show(ui, |ui| {
        ui.add(
            egui::TextEdit::singleline(phone)
                .id(egui::Id::unique((id_salt, "input")))
                .hint_text(labels.hint)
                .font(FontId::proportional(widgets::BODY_SIZE))
                .frame(egui::Frame::NONE)
                .desired_width((width - 24.0).max(0.0)),
        )
    });
    // Enter confirms, on its own: the dialpad has no other
    // Enter consumer, so the key press submits directly.
    if ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
        action.enter = true;
    }
    ui.add_space(SP_2);
    ui.vertical_centered(|ui| {
        ui.add(
            egui::Label::new(
                RichText::new(labels.subtitle)
                    .size(widgets::DIALPAD_SUBTITLE_SIZE)
                    .color(rgb(t.text_secondary)),
            )
            .wrap(),
        );
    });
    // The lookup state's reserved slot: one line tall whether
    // or not a state is showing, so the keypad below holds
    // its place when a state arrives or clears.
    ui.add_space(SP_1);
    let slot_h = dialpad_slot_height(ui.available_width(), labels);
    let (slot, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), slot_h), Sense::hover());
    ui.scope_builder(egui::UiBuilder::new().max_rect(slot), |ui| {
        if checking {
            super::loading_row(ui, labels.checking, 14.0, t.text_secondary);
        } else if let Some(text) = labels.not_found {
            ui.add(
                egui::Label::new(
                    RichText::new(text).size(TEXT_CAPTION).color(rgb(t.text_secondary)),
                )
                .wrap(),
            );
        } else if let Some(error) = labels.error {
            ui.add(
                egui::Label::new(RichText::new(error).size(TEXT_CAPTION).color(rgb(t.danger)))
                    .wrap(),
            );
        }
    });
    ui.add_space(SP_2);
    action.pressed = dialpad_keypad(ui, t, id_salt);
    action
}

/// The lookup slot's height: one line while the state
/// line fits the surface, two when a long not-found or
/// error line must wrap inside a narrow dialog instead of
/// painting past its edge or under the keys. Estimated
/// from the caption size so the slot is reserved before
/// the state paints, keeping the keys still.
fn dialpad_slot_height(available_width: f32, _labels: &DialpadLabels<'_>) -> f32 {
    // The height follows the surface width alone, never
    // the lookup result: a not-found line carrying a long
    // number wraps inside the narrow dialog, and reserving
    // the second line only once it arrives would move the
    // keys under the user's finger.
    if available_width > 0.0 && available_width < 320.0 {
        36.0
    } else {
        20.0
    }
}

/// The keypad: three columns, digits carrying their letter
/// groups, then '+', 0 and backspace. Returns the clicked key.
fn dialpad_keypad(ui: &mut egui::Ui, t: Tokens, id_salt: &'static str) -> Option<&'static str> {
    const KEYS: [(&str, &str); 12] = [
        ("1", ""),
        ("2", "ABC"),
        ("3", "DEF"),
        ("4", "GHI"),
        ("5", "JKL"),
        ("6", "MNO"),
        ("7", "PQRS"),
        ("8", "TUV"),
        ("9", "WXYZ"),
        ("+", ""),
        ("0", ""),
        ("<", ""),
    ];
    // Rows take the native 64 pt when the surface offers it
    // and shrink on a short surface, so the whole keypad
    // always fits without scrolling: the old 44 pt floor
    // pushed the last row under a short dialog instead.
    let row_h = (ui.available_height() / 4.0).clamp(0.0, 64.0);
    let mut pressed: Option<&str> = None;
    for row in KEYS.chunks(3) {
        ui.columns(3, |cols| {
            for (col, (main, sub)) in cols.iter_mut().zip(row.iter()) {
                let (rect, resp) = col
                    .allocate_exact_size(Vec2::new(col.available_width(), row_h), Sense::click());
                let hov = crate::anim::hover_factor(col, (id_salt, "key", *main), resp.hovered());
                let press = crate::anim::press_factor(
                    col,
                    (id_salt, "key", *main),
                    resp.is_pointer_button_down_on(),
                );
                let wash = hov.max(press);
                if wash > 0.001 {
                    col.painter().rect_filled(
                        rect,
                        CornerRadius::same(t.radius.micro),
                        crate::theme::glass_wash(
                            t,
                            t.bg_panel_alt,
                            ((hov * 115.0).max(press * 160.0)) as u8,
                        ),
                    );
                }
                if resp.has_focus() {
                    col.painter().rect_stroke(
                        rect.shrink(0.75),
                        CornerRadius::same(t.radius.micro),
                        Stroke::new(1.5_f32, rgb(t.accent)),
                        egui::StrokeKind::Inside,
                    );
                }
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, (*main).to_owned())
                });
                let center = rect.center();
                if *main == "<" {
                    crate::icons::draw(
                        col.painter(),
                        crate::icons::Icon::Backspace,
                        center,
                        26.0,
                        rgb(t.text_primary),
                        rgb(t.bg_panel),
                    );
                } else {
                    col.painter().text(
                        egui::pos2(center.x, center.y - 6.0),
                        Align2::CENTER_CENTER,
                        main,
                        FontId::proportional(TEXT_HEADLINE1),
                        rgb(t.text_primary),
                    );
                    if !sub.is_empty() {
                        col.painter().text(
                            egui::pos2(center.x, center.y + 14.0),
                            Align2::CENTER_CENTER,
                            sub,
                            FontId::proportional(widgets::KEY_SUB_SIZE),
                            rgb(t.text_secondary),
                        );
                    }
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    pressed = Some(main);
                }
            }
        });
    }
    pressed
}

#[cfg(test)]
mod tests {
    use super::{dialpad_slot_height, DialpadLabels};

    fn labels<'a>(not_found: Option<&'a str>, error: Option<&'a str>) -> DialpadLabels<'a> {
        DialpadLabels { hint: "", subtitle: "", checking: "", not_found, error }
    }

    #[test]
    fn lookup_slot_height_follows_the_surface_not_the_result() {
        assert_eq!(dialpad_slot_height(400.0, &labels(None, None)), 20.0);
        assert_eq!(dialpad_slot_height(400.0, &labels(Some("Not on WhatsApp"), None)), 20.0);
        // The narrow dialog reserves the wrapped height
        // before any result arrives, so checking and
        // not-found hold the keys in the same place.
        assert_eq!(dialpad_slot_height(272.0, &labels(None, None)), 36.0);
        assert_eq!(
            dialpad_slot_height(
                272.0,
                &labels(Some("The number +628123456789012 is not on WhatsApp"), None)
            ),
            36.0
        );
    }
}

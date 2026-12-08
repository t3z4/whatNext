//! The phone-number dialpad body: the one construction both
//! number-entry surfaces share (the new-chat dialpad step and
//! the Calls panel's call-a-number dialog). Pure drawing over
//! plain view data, like the rest of ui-kit: the caller owns
//! the number, the lookup state and what confirming means.

use crate::theme::{rgb, SP_1, SP_2};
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
/// backspace). The whole body scrolls: input, subtitle and
/// the four keypad rows together are taller than the minimum
/// window height, so without a scroll area the last row is
/// painted past the surface and no pointer can reach it.
/// `id_salt` separates the two surfaces' scroll and input
/// identities and their hover keys.
pub fn dialpad_body(
    ui: &mut egui::Ui,
    t: Tokens,
    id_salt: &'static str,
    phone: &mut String,
    checking: bool,
    labels: &DialpadLabels<'_>,
) -> DialpadAction {
    let mut action = DialpadAction::default();
    egui::ScrollArea::vertical().id_salt(id_salt).show(ui, |ui| {
        // The number input: a rounded field with the green
        // outline, the native dialpad construction.
        let width = ui.available_width();
        let frame = egui::Frame::new()
            .stroke(Stroke::new(1.5, rgb(t.accent)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(12, 10));
        frame.show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(phone)
                    .id(egui::Id::unique((id_salt, "input")))
                    .hint_text(labels.hint)
                    .font(FontId::proportional(15.0))
                    .frame(egui::Frame::NONE)
                    .desired_width(width - 24.0),
            )
        });
        // Enter confirms, on its own: the dialpad has no other
        // Enter consumer, so the key press submits directly.
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
            action.enter = true;
        }
        ui.add_space(SP_2);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(labels.subtitle).size(13.0).color(rgb(t.text_secondary)));
        });
        if checking {
            ui.add_space(SP_1);
            super::loading_row(ui, labels.checking, 14.0, t.text_secondary);
        }
        if let Some(text) = labels.not_found {
            ui.add_space(SP_1);
            ui.label(RichText::new(text).size(12.0).color(rgb(t.text_secondary)));
        }
        if let Some(error) = labels.error {
            ui.add_space(SP_1);
            ui.label(RichText::new(error).size(12.0).color(rgb(t.danger)));
        }
        ui.add_space(SP_2);
        action.pressed = dialpad_keypad(ui, t, id_salt);
    });
    action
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
    let mut pressed: Option<&str> = None;
    for row in KEYS.chunks(3) {
        ui.columns(3, |cols| {
            for (col, (main, sub)) in cols.iter_mut().zip(row.iter()) {
                let (rect, resp) = col.allocate_exact_size(
                    Vec2::new(col.available_width(), 64.0),
                    Sense::click(),
                );
                let hov =
                    crate::anim::hover_factor(col, (id_salt, "key", *main), resp.hovered());
                if hov > 0.001 {
                    col.painter().rect_filled(
                        rect,
                        CornerRadius::same(8),
                        crate::theme::glass_wash(t, t.bg_panel_alt, (hov * 115.0) as u8),
                    );
                }
                let center = rect.center();
                if *main == "<" {
                    paint_dialpad_backspace(col.painter(), center, rgb(t.text_primary));
                } else {
                    col.painter().text(
                        egui::pos2(center.x, center.y - 6.0),
                        Align2::CENTER_CENTER,
                        main,
                        FontId::proportional(24.0),
                        rgb(t.text_primary),
                    );
                    if !sub.is_empty() {
                        col.painter().text(
                            egui::pos2(center.x, center.y + 14.0),
                            Align2::CENTER_CENTER,
                            sub,
                            FontId::proportional(11.0),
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

/// The keypad's backspace key: a tag outline with an X,
/// painted (no glyph in the icon subset).
fn paint_dialpad_backspace(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
    let outline = egui::Rect::from_center_size(center, Vec2::new(26.0, 18.0));
    let stroke = Stroke::new(1.5, color);
    let tip = egui::pos2(outline.left() - 6.0, center.y);
    painter.line_segment([egui::pos2(outline.left(), outline.top()), tip], stroke);
    painter.line_segment([tip, egui::pos2(outline.left(), outline.bottom())], stroke);
    painter.rect_stroke(
        egui::Rect::from_min_max(egui::pos2(outline.left(), outline.top()), outline.max),
        CornerRadius::same(3),
        stroke,
        egui::StrokeKind::Outside,
    );
    let x = 4.5;
    painter.line_segment(
        [
            egui::pos2(center.x - x + 3.0, center.y - x),
            egui::pos2(center.x + x + 3.0, center.y + x),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(center.x - x + 3.0, center.y + x),
            egui::pos2(center.x + x + 3.0, center.y - x),
        ],
        stroke,
    );
}

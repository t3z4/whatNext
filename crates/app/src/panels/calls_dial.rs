//! The call-a-number dialog: the dial tile's own surface, a
//! centered dialog like the new-call picker beside it. Split
//! out of the parent Calls module so that file stays within
//! its size fence; the panel calls the dialog's entry point
//! directly.
//!
//! The body follows the new-chat dialpad's anatomy: the
//! green-outline number field, the subtitle, the lookup's
//! inline state, and the 3x4 keypad with its letter groups
//! and painted backspace. That painter is private to the rich
//! UI module, so the keypad is duplicated, not shared. The
//! extraction belongs to a code-quality lane.

use crate::theme::{rgb, SP_1, SP_1_5, SP_2};
use eframe::egui::{self, RichText, Vec2};

/// The call-a-number dialog's entry point: the centered
/// dialog shell over `call_dial_body`. Enter confirms through
/// the body; the X and Escape close it.
pub(super) fn draw_call_dial(app: &mut crate::state::App, ctx: &egui::Context) {
    let t = app.shell.tokens;
    if !app.calls.dial.open {
        return;
    }
    let mut close = false;
    let mut start = false;
    close |= crate::widgets::dialog_dismissed(ctx, "call_dial", t);
    egui::Window::new(crate::i18n::t("empty.calls_dial"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(crate::widgets::dialog_content_width(ctx) + 48.0, 428.0))
        .frame(crate::widgets::dialog_frame(t))
        .show(ctx, |ui| {
            ui.set_width(crate::widgets::dialog_content_width(ctx));
            // Title row: the dialog title step, shared
            // icon close at the right edge.
            ui.horizontal(|ui| {
                crate::widgets::dialog_title(ui, &crate::i18n::t("empty.calls_dial"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::widgets::icon_button(
                        ui,
                        t,
                        crate::icons::Icon::X,
                        28.0,
                        &crate::i18n::t("common.close"),
                        None,
                    )
                    .clicked()
                    {
                        close = true;
                    }
                });
            });
            ui.add_space(SP_1_5);
            call_dial_body(app, ui, t, &mut start);
        });
    if start {
        app.start_call_dial_lookup();
    }
    if close {
        app.close_call_dial();
    }
}

/// The dial dialog's body, on the new-chat dialpad's
/// anatomy: the green-outline number field, the subtitle,
/// and the lookup's inline state, then the keypad. Enter
/// confirms, on its own: the dialog has no other Enter
/// consumer. The whole step scrolls, like the new-chat
/// dialpad's, so the last keypad row stays reachable at the
/// minimum window height. Reported through `start`.
fn call_dial_body(
    app: &mut crate::state::App,
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    start: &mut bool,
) {
    egui::ScrollArea::vertical().id_salt("call_dialpad").show(ui, |ui| {
        // The number input: a rounded field with the green
        // outline, the native dialpad construction.
        let width = ui.available_width();
        let frame = egui::Frame::new()
            .stroke(egui::Stroke::new(1.5, rgb(t.accent)))
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(12, 10));
        frame.show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.calls.dial.number)
                    .id(egui::Id::unique("call_dial_input"))
                    .hint_text(crate::i18n::t("chats.phone_number"))
                    .font(egui::FontId::proportional(15.0))
                    .frame(egui::Frame::NONE)
                    .desired_width(width - 24.0),
            )
        });
        // Enter confirms, on its own: the dialpad step has
        // no other Enter consumer, so the key press submits
        // a valid number directly.
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Enter))
            && crate::live::dialpad_can_submit(&app.calls.dial.number)
        {
            *start = true;
        }
        ui.add_space(SP_2);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(crate::i18n::t("chats.enter_phone_start"))
                    .size(13.0)
                    .color(rgb(t.text_secondary)),
            );
        });
        if app.calls.dial.checking.is_some() {
            ui.add_space(SP_1);
            crate::widgets::loading_row(
                ui,
                &crate::i18n::t("chats.checking_number"),
                14.0,
                t.text_secondary,
            );
        }
        if let Some(phone) = &app.calls.dial.not_found {
            ui.add_space(SP_1);
            ui.label(
                RichText::new(crate::i18n::tf("chats.not_on_whatsapp", "phone", phone))
                    .size(12.0)
                    .color(rgb(t.text_secondary)),
            );
        }
        if let Some(error) = &app.calls.dial.error {
            ui.add_space(SP_1);
            ui.label(RichText::new(error.clone()).size(12.0).color(rgb(t.danger)));
        }
        ui.add_space(SP_2);
        call_dial_keypad(app, ui, t);
    });
}

/// The dialpad's keypad: three columns, digits carrying
/// their letter groups, then '+', 0 and backspace.
fn call_dial_keypad(app: &mut crate::state::App, ui: &mut egui::Ui, t: core::theme::Tokens) {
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
                    egui::Sense::click(),
                );
                let hov =
                    crate::anim::hover_factor(col, ("call_dialpad_key", *main), resp.hovered());
                if hov > 0.001 {
                    col.painter().rect_filled(
                        rect,
                        egui::CornerRadius::same(8),
                        crate::theme::glass_wash(t, t.bg_panel_alt, (hov * 115.0) as u8),
                    );
                }
                let center = rect.center();
                if *main == "<" {
                    paint_dialpad_backspace(col.painter(), center, rgb(t.text_primary));
                } else {
                    col.painter().text(
                        egui::pos2(center.x, center.y - 6.0),
                        egui::Align2::CENTER_CENTER,
                        main,
                        egui::FontId::proportional(24.0),
                        rgb(t.text_primary),
                    );
                    if !sub.is_empty() {
                        col.painter().text(
                            egui::pos2(center.x, center.y + 14.0),
                            egui::Align2::CENTER_CENTER,
                            sub,
                            egui::FontId::proportional(11.0),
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
    if let Some(key) = pressed {
        crate::live::dialpad_press(&mut app.calls.dial.number, key);
    }
}

/// The keypad's backspace key: a tag outline with an X,
/// painted (no glyph in the icon subset).
fn paint_dialpad_backspace(
    painter: &egui::Painter,
    center: egui::Pos2,
    color: egui::Color32,
) {
    let outline = egui::Rect::from_center_size(center, Vec2::new(26.0, 18.0));
    let stroke = egui::Stroke::new(1.5, color);
    let tip = egui::pos2(outline.left() - 6.0, center.y);
    painter.line_segment([egui::pos2(outline.left(), outline.top()), tip], stroke);
    painter.line_segment([tip, egui::pos2(outline.left(), outline.bottom())], stroke);
    painter.rect_stroke(
        egui::Rect::from_min_max(egui::pos2(outline.left(), outline.top()), outline.max),
        egui::CornerRadius::same(3),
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

//! The call-a-number dialog: the dial tile's own surface, a
//! centered dialog like the new-call picker beside it. Split
//! out of the parent Calls module so that file stays within
//! its size fence; the panel calls the dialog's entry point
//! directly.
//!
//! The body is the shared dialpad construction (ui-kit),
//! the same one the new-chat dialpad step paints: one
//! surface anatomy for entering a number, whichever task
//! the number is for.

use crate::theme::SP_1_5;
use eframe::egui::{self, Vec2};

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
        .fixed_size(Vec2::new(
                crate::widgets::dialog_content_width(ctx) + 48.0,
                crate::widgets::dialog_height_for(ctx.content_rect().height(), 428.0),
            ))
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

/// The dial dialog's body: the shared dialpad body over the
/// sheet's number and lookup state. Enter confirms a valid
/// number; keypad keys append to it. Reported through
/// `start`.
fn call_dial_body(
    app: &mut crate::state::App,
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    start: &mut bool,
) {
    let not_found = app
        .calls
        .dial
        .not_found
        .as_ref()
        .map(|phone| crate::i18n::tf("chats.not_on_whatsapp", "phone", phone));
    let action = crate::widgets::dialpad_body(
        ui,
        t,
        "call_dialpad",
        &mut app.calls.dial.number,
        app.calls.dial.checking.is_some(),
        &crate::widgets::DialpadLabels {
            hint: &crate::i18n::t("chats.phone_number"),
            subtitle: &crate::i18n::t("chats.enter_phone_start"),
            checking: &crate::i18n::t("chats.checking_number"),
            not_found: not_found.as_deref(),
            error: app.calls.dial.error.as_deref(),
        },
    );
    if let Some(key) = action.pressed {
        crate::live::dialpad_press(&mut app.calls.dial.number, key);
    }
    if action.enter && crate::live::dialpad_can_submit(&app.calls.dial.number) {
        *start = true;
    }
}

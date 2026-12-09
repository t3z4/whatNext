//! The one centered-dialog shell: the native WA dialog anatomy
//! every centered modal in the app wears, so the family cannot
//! drift back into per-surface dialects (flat black dims, the
//! panel-radius card, filled grey Cancel pills, missing Esc).
//!
//! The anatomy is the one the confirmation modal established
//! (the F1 confirm-chrome fix, from the WDS dialog tokens):
//! the tinted `--modal-backdrop-solid` scrim behind the card,
//! the dialog frame (radius 32, 24 pt padding), a 20 pt title,
//! a 15 pt body, and the action row with the safe action first
//! as the quiet outline and the confirming action last,
//! right-aligned, in the accent (or the danger treatment only
//! when the action itself is destructive).

use core::theme::Tokens;

use crate::theme::{
    dialog_frame as theme_dialog_frame, modal_backdrop, modal_shadow, popup_fill, rgb, SP_2, SP_6,
    TEXT_DIALOG_BODY, TEXT_DIALOG_TITLE,
};
use crate::widgets::buttons::{button, button_wide, button_width, Btn};

/// The centered-dialog card frame: the WDS dialog radius and
/// padding over the shared popup fill. Centered dialogs frame
/// through here; menus and popovers keep `popup_frame`.
pub fn dialog_frame(t: Tokens) -> egui::Frame {
    theme_dialog_frame(t).fill(popup_fill(t)).shadow(modal_shadow(t))
}

/// Paints the dialog backdrop: a full-window foreground area
/// wearing the tinted WDS scrim at phase progress `p`, so the
/// dim fades with the dialog it belongs to. Returns true when
/// the backdrop itself was clicked (the dialog's cancel). The
/// caller owns the phase and the open state; this helper only
/// paints and reports.
pub fn dialog_backdrop(ctx: &egui::Context, id: &str, t: Tokens, p: f32) -> bool {
    dialog_backdrop_at(ctx, id, t, p, egui::Order::Foreground)
}

/// The dialog backdrop for dialogs hosted in an `egui::Window`:
/// the same scrim one layer down, so the window (which lives
/// in the foreground layer) stays above it for painting and
/// hit-testing. A foreground scrim would sit over the window
/// and eat its clicks.
pub fn dialog_backdrop_below(ctx: &egui::Context, id: &str, t: Tokens) -> bool {
    dialog_backdrop_at(ctx, id, t, 1.0, egui::Order::Middle)
}

/// [`dialog_backdrop_below`] at phase progress `p`, for the
/// centered dialogs whose card rides in the foreground layer
/// while the scrim fades with the dialog's entrance: the
/// confirmation modal, message info, the bug center and the
/// lists intro. These surfaces hand-rolled a flat black dim
/// in the middle layer before; the scrim is the one tinted
/// family now, and a click on the card itself never reaches
/// it because the card's frame sits a layer above.
pub fn dialog_backdrop_below_phase(ctx: &egui::Context, id: &str, t: Tokens, p: f32) -> bool {
    dialog_backdrop_at(ctx, id, t, p, egui::Order::Middle)
}

/// The window-hosted dialog's dismiss check: Escape pressed
/// or the (below-layer) backdrop clicked. Paints the backdrop
/// as a side effect, like `dialog_backdrop`.
pub fn dialog_dismissed(ctx: &egui::Context, id: &str, t: Tokens) -> bool {
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let hit = dialog_backdrop_below(ctx, id, t);
    esc || hit
}

fn dialog_backdrop_at(
    ctx: &egui::Context,
    id: &str,
    t: Tokens,
    p: f32,
    order: egui::Order,
) -> bool {
    let mut clicked = false;
    egui::Area::new(egui::Id::unique(("dialog_backdrop", id)))
        .order(order)
        .fixed_pos(egui::Pos2::ZERO)
        .show(ctx, |ui| {
            let screen = ui.ctx().content_rect();
            let resp = ui.allocate_rect(screen, egui::Sense::click());
            ui.painter().rect_filled(screen, 0.0, modal_backdrop(t, p));
            if resp.clicked() {
                clicked = true;
            }
        });
    clicked
}

/// The dialog content width: the 400 pt dialog class (352 of
/// content inside the frame's 24 pt padding), clamped so the
/// whole dialog still fits the app's minimum window instead
/// of centring off-screen.
pub fn dialog_content_width(ctx: &egui::Context) -> f32 {
    dialog_content_width_for(ctx.content_rect().width())
}

/// [`dialog_content_width`] at a window width: the 352 pt
/// content cap, shrinking with the window so the framed
/// dialog (content plus the frame's 48 pt of padding)
/// always fits inside it, down to a window narrower than
/// the old 200 pt floor, where the floor itself pushed
/// the card off both edges.
fn dialog_content_width_for(window_width: f32) -> f32 {
    (window_width - 48.0).clamp(0.0, 352.0)
}

/// The dialog title: the WDS dialog headline step (20 pt
/// strong, primary text), the same step the confirmation
/// modal's title wears.
pub fn dialog_title(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).size(TEXT_DIALOG_TITLE).strong());
}

/// The dialog body: 15 pt in the secondary text color, the
/// confirmation modal's body step.
pub fn dialog_body(ui: &mut egui::Ui, t: Tokens, text: &str) {
    ui.label(egui::RichText::new(text).size(TEXT_DIALOG_BODY).color(rgb(t.text_secondary)));
}

/// The plain two-action dialog row: Cancel first (left) as
/// the quiet outline, the confirming action last,
/// right-aligned, in the caller's treatment (`Btn::Primary`
/// for a normal confirm, `Btn::Danger` only for a destructive
/// one). Returns (cancel_clicked, confirm_clicked). A spacer
/// matching the confirmation modal's body-to-actions gap is
/// painted above the row.
pub fn dialog_actions(
    ui: &mut egui::Ui,
    t: Tokens,
    cancel_label: &str,
    confirm_label: &str,
    confirm_kind: Btn,
) -> (bool, bool) {
    let mut cancel = false;
    let mut confirm = false;
    ui.add_space(SP_6);
    // Side by side while both labels fit the dialog; in a
    // narrow dialog (or with long localized labels) the
    // actions stack full-width, confirm first, instead of
    // squeezing one pill to nothing beside the other.
    let needed = button_width(ui, cancel_label) + SP_2 + button_width(ui, confirm_label);
    if needed <= ui.available_width() {
        ui.horizontal(|ui| {
            if button(ui, t, cancel_label, Btn::Quiet).clicked() {
                cancel = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if button(ui, t, confirm_label, confirm_kind).clicked() {
                    confirm = true;
                }
            });
        });
    } else {
        let width = ui.available_width();
        if button_wide(ui, t, confirm_label, confirm_kind, true, width).clicked() {
            confirm = true;
        }
        ui.add_space(SP_2);
        if button_wide(ui, t, cancel_label, Btn::Quiet, true, width).clicked() {
            cancel = true;
        }
    }
    (cancel, confirm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_content_fits_every_window_width() {
        assert_eq!(dialog_content_width_for(1200.0), 352.0, "the dialog class cap");
        assert_eq!(dialog_content_width_for(400.0), 352.0);
        assert_eq!(dialog_content_width_for(320.0), 272.0);
        assert_eq!(dialog_content_width_for(200.0), 152.0, "below the old floor");
        assert_eq!(dialog_content_width_for(40.0), 0.0);
    }

    /// One frame of a backdrop under a centered card, the
    /// construction every centered dialog uses. Returns
    /// whether the backdrop reported the click.
    fn frame(ctx: &egui::Context, below: bool, events: Vec<egui::Event>) -> bool {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        let mut hit = false;
        let mut out = ctx.run_ui(input, |ctx| {
            hit = if below {
                dialog_backdrop_below_phase(ctx, "probe", Tokens::dark(), 1.0)
            } else {
                dialog_backdrop(ctx, "probe", Tokens::dark(), 1.0)
            };
            egui::Area::new(egui::Id::unique("probe_card"))
                .pivot(egui::Align2::CENTER_CENTER)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    dialog_frame(Tokens::dark()).show(ui, |ui| {
                        ui.set_width(352.0);
                        ui.label("Title text here");
                        ui.add_space(80.0);
                        let _ = button(ui, Tokens::dark(), "Cancel", Btn::Quiet);
                    });
                });
        });
        out.textures_delta.clear();
        hit
    }

    fn press(pos: egui::Pos2) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
        ]
    }

    fn release(pos: egui::Pos2) -> Vec<egui::Event> {
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        }]
    }

    fn click(ctx: &egui::Context, below: bool, pos: egui::Pos2) -> bool {
        frame(ctx, below, press(pos));
        frame(ctx, below, release(pos))
    }

    /// The scrim dismisses, the card does not: a click on
    /// the card's empty space (its padding and title, where
    /// no control sits) must never read as a backdrop click,
    /// in either layer arrangement the dialogs use. Before
    /// the hand-rolled dims joined this shell, each surface
    /// re-derived the layering on its own.
    #[test]
    fn card_clicks_never_reach_the_scrim() {
        for below in [false, true] {
            let ctx = egui::Context::default();
            frame(&ctx, below, vec![]);
            frame(&ctx, below, vec![]);
            assert!(
                !click(&ctx, below, egui::pos2(400.0, 300.0)),
                "below={below}: a click on the card dismissed the dialog"
            );
            assert!(
                click(&ctx, below, egui::pos2(40.0, 40.0)),
                "below={below}: a click on the scrim did not dismiss"
            );
        }
    }
}

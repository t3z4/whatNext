//! The profile form's tail status lines (split from
//! my_profile.rs).

use super::{MyProfileMode, MyProfileState, SavePhase};
use crate::theme::{rgb, SP_1_5, SP_2_5};
use core::theme::Tokens;
use eframe::egui::{self, RichText};

/// The form's tail: the photo error and the live save's
/// status line. There is no save button: field editors
/// commit per field and photo changes save as they are
/// made, so all that remains to show is progress and
/// failure.
pub(super) fn status_lines(
    ui: &mut egui::Ui,
    t: Tokens,
    state: &mut MyProfileState,
    mode: MyProfileMode,
) {
    if state.photo_error {
        ui.add_space(SP_1_5);
        ui.label(
            RichText::new(crate::i18n::t("profile.my_photo_error")).size(10.0).color(rgb(t.danger)),
        );
    }
    if mode == MyProfileMode::Live {
        match &state.save_phase {
            SavePhase::Saving => {
                ui.add_space(SP_2_5);
                crate::widgets::loading_row(
                    ui,
                    &crate::i18n::t("profile.my_saving"),
                    14.0,
                    t.text_secondary,
                );
            }
            SavePhase::Failed(message) => {
                ui.add_space(SP_2_5);
                ui.label(RichText::new(message.clone()).size(12.0).color(rgb(t.danger)));
            }
            SavePhase::Idle => {}
        }
    }
}

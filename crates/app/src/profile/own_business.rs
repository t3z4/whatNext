//! The own business profile section of the Edit profile
//! panel: the signed-in account's business profile, read
//! through the backend's own-profile fetch and edited
//! through `UpdateOwnBusinessProfile`.
//!
//! Placement: this section lives inside the Edit profile
//! panel (`draw_my_profile_body`'s host, the settings
//! flow's left panel), under the personal profile form.
//! The standalone Settings > Business page was removed in
//! an earlier era and a settings test keeps removed pages
//! unsearchable, so the editor does not resurrect that
//! page shape; the my-profile surface is the tree's own
//! home for editing the account's own profile, and the
//! business profile is part of that profile.
//!
//! The contract profile carries no business name field:
//! the fields are description, email, address, websites,
//! categories and opening hours, and the form edits
//! exactly those. Categories can be kept or removed but
//! not added (the update type's docs: the protocol offers
//! no category directory to a linked device).

use crate::state::{BusinessState, OwnBusinessForm};
use crate::theme::{rgb, SP_1, SP_1_5, SP_2_5};
use crate::widgets::{button, button_enabled, loading_row, text_field, Btn};
use core::theme::Tokens;
use eframe::egui::{self, RichText};

/// Intents from the own business section, applied by the
/// settings host after the draw (the same pattern as
/// `MyProfileIntents`).
#[derive(Debug, Default)]
pub struct OwnBusinessIntents {
    /// The Edit button was clicked: seed the draft from
    /// the fetched profile and open the editor.
    pub open_editor: bool,
    /// The editor's Cancel was clicked: drop the draft.
    pub close_editor: bool,
    /// The editor's Save was clicked: send the delta.
    pub save_editor: bool,
}

/// The wire day name's locale key (same mapping as the
/// business profile dock's `day_key`).
fn day_key(day: &str) -> &'static str {
    match day {
        "mon" => "business.day_mon",
        "tue" => "business.day_tue",
        "wed" => "business.day_wed",
        "thu" => "business.day_thu",
        "fri" => "business.day_fri",
        "sat" => "business.day_sat",
        _ => "business.day_sun",
    }
}

/// The hour modes the editor offers for one day, in wire
/// spelling. A day whose mode is none of these keeps its
/// server spelling as an extra, verbatim option.
const DAY_MODES: [&str; 4] = ["specific_hours", "open_24h", "appointment_only", "closed"];

fn mode_label(mode: &str) -> String {
    match mode {
        "open_24h" => crate::i18n::t("business.open_24h"),
        "appointment_only" => crate::i18n::t("business.appointment_only"),
        "specific_hours" => crate::i18n::t("business.day_specific"),
        "closed" => crate::i18n::t("business.closed"),
        other => other.to_owned(),
    }
}

fn section_label(ui: &mut egui::Ui, t: Tokens, label: &str) {
    ui.label(RichText::new(label).size(14.0).color(rgb(t.text_secondary)));
    ui.add_space(SP_1_5);
}

fn value_line(ui: &mut egui::Ui, t: Tokens, text: &str) {
    if !text.trim().is_empty() {
        ui.label(RichText::new(text).size(14.0).color(rgb(t.text_primary)));
        ui.add_space(SP_1);
    }
}

/// Draws the own business profile section. The host calls
/// `ensure_own_business_profile` before drawing, so the
/// states here are honest: loading while the fetch is in
/// flight, the fetch failure when it failed, the
/// not-a-business note for an account with no business
/// profile, the read-only summary with its Edit door for
/// a business account, and the editor itself while open
/// (with its saving and save-failure states).
pub fn draw_own_business_section(
    ui: &mut egui::Ui,
    t: Tokens,
    business: &mut BusinessState,
) -> OwnBusinessIntents {
    let mut intents = OwnBusinessIntents::default();
    // QA hook: stage the editor open once the profile has
    // landed (screenshots only).
    if business.own_editor_qa_open && business.own_editor.is_none() {
        if let Some(Some(profile)) = &business.own_profile {
            business.own_editor = Some(OwnBusinessForm::seed(profile));
        }
    }
    ui.label(
        RichText::new(crate::i18n::t("business.own_title"))
            .font(crate::theme::semibold(crate::theme::TEXT_HEADING)),
    );
    ui.add_space(SP_2_5);
    if let Some(message) = &business.own_profile_failed {
        ui.label(
            RichText::new(crate::i18n::t("business.own_failed")).size(14.0).color(rgb(t.danger)),
        );
        ui.add_space(SP_1);
        ui.label(RichText::new(message.clone()).size(12.0).color(rgb(t.text_secondary)));
        return intents;
    }
    if business.own_profile_fetching || business.own_profile.is_none() {
        loading_row(ui, &crate::i18n::t("business.own_loading"), 14.0, t.text_secondary);
        return intents;
    }
    let Some(profile) = business.own_profile.clone() else {
        return intents;
    };
    let Some(profile) = profile else {
        ui.label(
            RichText::new(crate::i18n::t("business.own_not_business"))
                .size(14.0)
                .color(rgb(t.text_secondary)),
        );
        return intents;
    };
    if business.own_editor.is_none() {
        value_line(ui, t, &profile.description);
        value_line(ui, t, profile.email.as_deref().unwrap_or(""));
        value_line(ui, t, profile.address.as_deref().unwrap_or(""));
        value_line(ui, t, &profile.websites.join("\n"));
        let categories: Vec<&str> = profile.categories.iter().map(|c| c.name.as_str()).collect();
        value_line(ui, t, &categories.join(", "));
        if button(ui, t, &crate::i18n::t("business.own_edit"), Btn::Secondary).clicked() {
            intents.open_editor = true;
        }
        return intents;
    }
    let saving = business.own_saving;
    let Some(form) = &mut business.own_editor else {
        return intents;
    };
    ui.add_enabled_ui(!saving, |ui| {
        section_label(ui, t, &crate::i18n::t("business.description"));
        ui.add(
            egui::TextEdit::multiline(&mut form.description)
                .desired_width(ui.available_width())
                .desired_rows(3)
                .font(egui::FontId::proportional(14.0)),
        );
        ui.add_space(SP_2_5);
        section_label(ui, t, &crate::i18n::t("business.email"));
        text_field(ui, t, &mut form.email, "", ui.available_width());
        ui.add_space(SP_2_5);
        section_label(ui, t, &crate::i18n::t("business.address"));
        text_field(ui, t, &mut form.address, "", ui.available_width());
        ui.add_space(SP_2_5);
        section_label(ui, t, &crate::i18n::t("business.websites"));
        ui.add(
            egui::TextEdit::multiline(&mut form.websites)
                .desired_width(ui.available_width())
                .desired_rows(2)
                .font(egui::FontId::proportional(14.0)),
        );
        ui.add_space(SP_2_5);
        section_label(ui, t, &crate::i18n::t("business.categories"));
        if form.categories.is_empty() {
            ui.label(
                RichText::new(crate::i18n::t("business.categories_bound"))
                    .size(12.0)
                    .color(rgb(t.text_secondary)),
            );
        } else {
            for category in &mut form.categories {
                ui.checkbox(&mut category.keep, category.name.clone());
            }
            ui.label(
                RichText::new(crate::i18n::t("business.categories_bound"))
                    .size(12.0)
                    .color(rgb(t.text_secondary)),
            );
        }
        ui.add_space(SP_2_5);
        section_label(ui, t, &crate::i18n::t("business.hours"));
        section_label(ui, t, &crate::i18n::t("business.timezone"));
        text_field(ui, t, &mut form.timezone, "", ui.available_width());
        ui.add_space(SP_1_5);
        text_field(
            ui,
            t,
            &mut form.hours_note,
            &crate::i18n::t("business.own_hours_note"),
            ui.available_width(),
        );
        ui.add_space(SP_1_5);
        for day in &mut form.days {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(crate::i18n::t(day_key(&day.day)))
                        .size(13.0)
                        .color(rgb(t.text_secondary)),
                );
                egui::ComboBox::from_id_salt(("own_business_day_mode", day.day.clone()))
                    .selected_text(mode_label(&day.mode))
                    .show_ui(ui, |ui| {
                        for mode in DAY_MODES {
                            ui.selectable_value(&mut day.mode, mode.to_owned(), mode_label(mode));
                        }
                        if !DAY_MODES.contains(&day.mode.as_str()) {
                            let current = day.mode.clone();
                            ui.selectable_value(&mut day.mode, current.clone(), current);
                        }
                    });
                if day.mode == "specific_hours" {
                    text_field(ui, t, &mut day.open, "09:00", 64.0);
                    text_field(ui, t, &mut day.close, "17:00", 64.0);
                }
            });
            ui.add_space(SP_1);
        }
    });
    if saving {
        ui.add_space(SP_1_5);
        loading_row(ui, &crate::i18n::t("business.own_saving"), 14.0, t.text_secondary);
    }
    if let Some(message) = &business.own_save_failed {
        ui.add_space(SP_1_5);
        ui.label(RichText::new(message.clone()).size(12.0).color(rgb(t.danger)));
    }
    ui.add_space(SP_2_5);
    ui.horizontal(|ui| {
        if button_enabled(ui, t, &crate::i18n::t("common.save"), Btn::Primary, !saving).clicked() {
            intents.save_editor = true;
        }
        ui.add_space(SP_1_5);
        if button_enabled(ui, t, &crate::i18n::t("common.cancel"), Btn::Secondary, !saving)
            .clicked()
        {
            intents.close_editor = true;
        }
    });
    intents
}

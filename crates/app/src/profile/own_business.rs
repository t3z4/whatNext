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
//! Rhythm: per field, like the personal profile form above
//! it. The summary shows every field read-only with its
//! own pencil; opening one field edits only that field
//! in place, and committing it sends only that field's
//! delta. There is no global Save/Cancel: a field that
//! was never opened never sends anything.
//!
//! Categories can be kept, removed, or added: the add
//! picker offers the backend's category directory
//! (`FetchBusinessCategories`), and a picked category
//! joins the draft until the field commits.
//!
//! The contract profile carries no business name field:
//! the fields are description, email, address, websites,
//! categories and opening hours, and the form edits
//! exactly those. The business's display name is the
//! account name, edited in the profile form above.

use crate::icons::Icon;
use crate::state::{BusinessState, OwnBusinessCategoryForm, OwnBusinessField, OwnBusinessForm};
use crate::theme::{rgb, SP_1, SP_1_5, SP_2_5};
use crate::widgets::{button, icon_button, loading_row, text_field, Btn};
use core::theme::Tokens;
use eframe::egui::{self, RichText};

/// Intents from the own business section, applied by the
/// settings host after the draw (the same pattern as
/// `MyProfileIntents`).
#[derive(Debug, Default)]
pub struct OwnBusinessIntents {
    /// A field's pencil was clicked: seed the draft from
    /// the fetched profile and open that field's inline
    /// editor.
    pub edit_field: Option<OwnBusinessField>,
    /// A field editor's commit was clicked: send only
    /// that field's delta.
    pub commit_field: Option<OwnBusinessField>,
    /// A field editor's cancel was clicked: drop the
    /// draft and close the editor.
    pub cancel_field: bool,
    /// The category picker was opened while the directory
    /// had not landed: fetch it.
    pub fetch_categories: bool,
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

/// One field's tag in the persisted editing marker (the
/// my-profile pattern: view state in egui's frame data,
/// not app state). 0 means no field is being edited.
fn field_tag(field: OwnBusinessField) -> u8 {
    match field {
        OwnBusinessField::Description => 1,
        OwnBusinessField::Email => 2,
        OwnBusinessField::Address => 3,
        OwnBusinessField::Websites => 4,
        OwnBusinessField::Categories => 5,
        OwnBusinessField::Hours => 6,
    }
}

fn field_of_tag(tag: u8) -> Option<OwnBusinessField> {
    match tag {
        1 => Some(OwnBusinessField::Description),
        2 => Some(OwnBusinessField::Email),
        3 => Some(OwnBusinessField::Address),
        4 => Some(OwnBusinessField::Websites),
        5 => Some(OwnBusinessField::Categories),
        6 => Some(OwnBusinessField::Hours),
        _ => None,
    }
}

/// Which field's inline editor is open, if any.
fn editing_field(ui: &egui::Ui) -> Option<OwnBusinessField> {
    field_of_tag(
        ui.data(|d| d.get_persisted::<u8>(egui::Id::unique("own_business_editing")))
            .unwrap_or(0),
    )
}

fn set_editing_field(ui: &mut egui::Ui, field: Option<OwnBusinessField>) {
    let tag = field.map_or(0, field_tag);
    ui.data_mut(|d| d.insert_persisted(egui::Id::unique("own_business_editing"), tag));
    if field.is_some() {
        ui.data_mut(|d| d.insert_persisted(egui::Id::unique("own_business_focus"), tag));
    }
}

/// True once per editor opening: the caller focuses the
/// field's input the first frame the editor paints.
fn take_focus_request(ui: &mut egui::Ui, field: OwnBusinessField) -> bool {
    let want = field_tag(field);
    let pending =
        ui.data_mut(|d| d.get_persisted::<u8>(egui::Id::unique("own_business_focus"))).unwrap_or(0);
    if pending == want {
        ui.data_mut(|d| d.insert_persisted(egui::Id::unique("own_business_focus"), 0_u8));
        true
    } else {
        false
    }
}

/// Whether the category picker inside the categories
/// editor is open.
fn category_picker_open(ui: &egui::Ui) -> bool {
    ui.data(|d| d.get_persisted::<bool>(egui::Id::unique("own_business_category_picker")))
        .unwrap_or(false)
}

fn set_category_picker_open(ui: &mut egui::Ui, open: bool) {
    ui.data_mut(|d| d.insert_persisted(egui::Id::unique("own_business_category_picker"), open));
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

/// One field's label key.
fn field_label(field: OwnBusinessField) -> &'static str {
    match field {
        OwnBusinessField::Description => "business.description",
        OwnBusinessField::Email => "business.email",
        OwnBusinessField::Address => "business.address",
        OwnBusinessField::Websites => "business.websites",
        OwnBusinessField::Categories => "business.categories",
        OwnBusinessField::Hours => "business.hours",
    }
}

/// One field's read-only summary lines, from the fetched
/// profile: the values the pencil next to them edits.
fn field_summary_lines(field: OwnBusinessField, profile: &backend::LiveBusinessProfile) -> Vec<String> {
    match field {
        OwnBusinessField::Description => vec![profile.description.clone()],
        OwnBusinessField::Email => vec![profile.email.clone().unwrap_or_default()],
        OwnBusinessField::Address => vec![profile.address.clone().unwrap_or_default()],
        OwnBusinessField::Websites => profile.websites.clone(),
        OwnBusinessField::Categories => {
            vec![profile.categories.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ")]
        }
        OwnBusinessField::Hours => hours_summary_lines(profile),
    }
}

/// The hours summary: the timezone when stated, then one
/// line per stated day with its hours text.
fn hours_summary_lines(profile: &backend::LiveBusinessProfile) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(timezone) = &profile.hours_timezone {
        if !timezone.trim().is_empty() {
            lines.push(timezone.clone());
        }
    }
    for day in &profile.hours {
        let hours = match day.mode.as_str() {
            "specific_hours" => match (day.open_minutes, day.close_minutes) {
                (Some(o), Some(c)) => format!(
                    "{:02}:{:02} - {:02}:{:02}",
                    o / 60,
                    o % 60,
                    c / 60,
                    c % 60
                ),
                _ => mode_label(&day.mode),
            },
            _ => mode_label(&day.mode),
        };
        lines.push(format!("{}: {hours}", crate::i18n::t(day_key(&day.day))));
    }
    lines
}

/// Draws the own business profile section. The host calls
/// `ensure_own_business_profile` before drawing, so the
/// states here are honest: loading while the fetch is in
/// flight, the fetch failure when it failed, the
/// not-a-business note for an account with no business
/// profile, and the per-field summary with its inline
/// editors for a business account (with the saving and
/// save-failure states while a field commit is in flight
/// or failed).
pub fn draw_own_business_section(
    ui: &mut egui::Ui,
    t: Tokens,
    business: &mut BusinessState,
) -> OwnBusinessIntents {
    let mut intents = OwnBusinessIntents::default();
    // QA hook: stage the description field editor open once
    // the profile has landed (screenshots only).
    if business.own_editor_qa_open && business.own_editor.is_none() {
        if let Some(Some(profile)) = &business.own_profile {
            business.own_editor = Some(OwnBusinessForm::seed(profile));
            set_editing_field(ui, Some(OwnBusinessField::Description));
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
    // The draft going away (a field commit landed, a
    // cancel) closes whatever field editor was open: the
    // marker only lives while a draft does.
    if business.own_editor.is_none() {
        set_editing_field(ui, None);
    }
    let saving = business.own_saving;
    for field in [
        OwnBusinessField::Description,
        OwnBusinessField::Email,
        OwnBusinessField::Address,
        OwnBusinessField::Websites,
        OwnBusinessField::Categories,
        OwnBusinessField::Hours,
    ] {
        field_section(ui, t, business, &profile, field, &mut intents, saving);
    }
    if saving {
        ui.add_space(SP_1_5);
        loading_row(ui, &crate::i18n::t("business.own_saving"), 14.0, t.text_secondary);
    }
    if let Some(message) = &business.own_save_failed {
        ui.add_space(SP_1_5);
        ui.label(RichText::new(message.clone()).size(12.0).color(rgb(t.danger)));
    }
    intents
}

/// One field's section: its label with the pencil at the
/// right edge and its summary lines, or the field's inline
/// editor while the pencil has it open.
#[allow(clippy::too_many_arguments)]
fn field_section(
    ui: &mut egui::Ui,
    t: Tokens,
    business: &mut BusinessState,
    profile: &backend::LiveBusinessProfile,
    field: OwnBusinessField,
    intents: &mut OwnBusinessIntents,
    saving: bool,
) {
    let label = crate::i18n::t(field_label(field));
    // The pencils lock while a field commit is in flight:
    // opening another field then would reseed the draft
    // under the save.
    ui.add_enabled_ui(!saving, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&label).size(14.0).color(rgb(t.text_secondary)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, t, Icon::Edit, 28.0, &crate::i18n::t("common.edit"), None)
                    .clicked()
                {
                    set_editing_field(ui, Some(field));
                    intents.edit_field = Some(field);
                }
            });
        });
    });
    ui.add_space(SP_1_5);
    if editing_field(ui) == Some(field) {
        if business.own_editor.is_some() {
            ui.add_enabled_ui(!saving, |ui| {
                field_editor(ui, t, business, field, intents);
            });
            commit_cancel_row(ui, t, field, intents, saving);
        }
        ui.add_space(SP_2_5);
        return;
    }
    for line in field_summary_lines(field, profile) {
        value_line(ui, t, &line);
    }
    ui.add_space(SP_2_5);
}

/// One field's inline editor: the input for that field
/// only, bound to the draft. The categories editor also
/// carries the directory picker; the hours editor carries
/// the day rows. The draft is borrowed out of the business
/// state inside each arm, so the categories arm (which
/// also reads the directory state) never holds the draft
/// and the whole state at once.
fn field_editor(
    ui: &mut egui::Ui,
    t: Tokens,
    business: &mut BusinessState,
    field: OwnBusinessField,
    intents: &mut OwnBusinessIntents,
) {
    if field == OwnBusinessField::Categories {
        categories_editor(ui, t, business, intents);
    } else {
        let Some(form) = business.own_editor.as_mut() else {
            return;
        };
        match field {
            OwnBusinessField::Description => {
                let resp = ui.add(
                    egui::TextEdit::multiline(&mut form.description)
                        .desired_width(ui.available_width())
                        .desired_rows(3)
                        .font(egui::FontId::proportional(14.0)),
                );
                if take_focus_request(ui, field) {
                    resp.request_focus();
                }
            }
            OwnBusinessField::Email => {
                let resp = text_field(ui, t, &mut form.email, "", ui.available_width());
                if take_focus_request(ui, field) {
                    resp.request_focus();
                }
                enter_commits(ui, &resp, field, intents);
            }
            OwnBusinessField::Address => {
                let resp = text_field(ui, t, &mut form.address, "", ui.available_width());
                if take_focus_request(ui, field) {
                    resp.request_focus();
                }
                enter_commits(ui, &resp, field, intents);
            }
            OwnBusinessField::Websites => {
                let resp = ui.add(
                    egui::TextEdit::multiline(&mut form.websites)
                        .desired_width(ui.available_width())
                        .desired_rows(2)
                        .font(egui::FontId::proportional(14.0)),
                );
                if take_focus_request(ui, field) {
                    resp.request_focus();
                }
            }
            OwnBusinessField::Categories => unreachable!("handled above"),
            OwnBusinessField::Hours => hours_editor(ui, t, form),
        }
    }
    // Escape cancels the open field editor, like the
    // personal profile's inline editors.
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        set_editing_field(ui, None);
        set_category_picker_open(ui, false);
        intents.cancel_field = true;
    }
}

/// Enter commits a single-line field editor, the way the
/// personal profile's inline editors commit on Enter: the
/// field lost focus on the Enter frame.
fn enter_commits(
    ui: &mut egui::Ui,
    resp: &egui::Response,
    field: OwnBusinessField,
    intents: &mut OwnBusinessIntents,
) {
    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        intents.commit_field = Some(field);
    }
}

/// The commit / cancel pair under an open field editor:
/// the check commits only this field, the cross drops the
/// draft. Disabled while a save is in flight, so a second
/// commit cannot race the first.
fn commit_cancel_row(
    ui: &mut egui::Ui,
    t: Tokens,
    field: OwnBusinessField,
    intents: &mut OwnBusinessIntents,
    saving: bool,
) {
    ui.add_space(SP_1);
    ui.add_enabled_ui(!saving, |ui| {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, t, Icon::Check, 28.0, &crate::i18n::t("common.save"), None)
                    .clicked()
                {
                    intents.commit_field = Some(field);
                }
                if icon_button(ui, t, Icon::X, 28.0, &crate::i18n::t("common.cancel"), None)
                    .clicked()
                {
                    set_editing_field(ui, None);
                    set_category_picker_open(ui, false);
                    intents.cancel_field = true;
                }
            });
        });
    });
}

/// The categories editor: the draft's categories as
/// keep/remove checkboxes, then the add row that opens
/// the directory picker. The directory snapshot is
/// cloned out before the draft is borrowed, so the
/// picker reads it while the checkboxes mutate the draft.
fn categories_editor(
    ui: &mut egui::Ui,
    t: Tokens,
    business: &mut BusinessState,
    intents: &mut OwnBusinessIntents,
) {
    let fetching = business.business_categories_fetching;
    let failed = business.business_categories_failed.clone();
    let directory = business.business_categories.clone();
    let Some(form) = business.own_editor.as_mut() else {
        return;
    };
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
    ui.add_space(SP_1_5);
    if button(ui, t, &crate::i18n::t("business.add_category"), Btn::Secondary).clicked() {
        let open = !category_picker_open(ui);
        set_category_picker_open(ui, open);
        if open && directory.is_none() && !fetching {
            intents.fetch_categories = true;
        }
    }
    if category_picker_open(ui) {
        ui.add_space(SP_1_5);
        category_picker(ui, t, fetching, &failed, &directory, form);
    }
}

/// The category directory picker: the fetched directory
/// minus the categories the draft already carries, as one
/// button each; picking one joins the draft (kept) until
/// the field commits. Loading and failure paint honestly
/// instead of an empty list.
fn category_picker(
    ui: &mut egui::Ui,
    t: Tokens,
    fetching: bool,
    failed: &Option<String>,
    directory: &Option<Vec<backend::LiveBusinessCategory>>,
    form: &mut OwnBusinessForm,
) {
    if fetching {
        loading_row(ui, &crate::i18n::t("business.categories_loading"), 12.0, t.text_secondary);
        return;
    }
    if let Some(message) = failed {
        ui.label(RichText::new(message.clone()).size(12.0).color(rgb(t.danger)));
        return;
    }
    let Some(directory) = directory else {
        return;
    };
    let offered: Vec<backend::LiveBusinessCategory> = directory
        .iter()
        .filter(|c| !form.categories.iter().any(|d| d.id == c.id))
        .cloned()
        .collect();
    if offered.is_empty() {
        ui.label(
            RichText::new(crate::i18n::t("business.categories_empty"))
                .size(12.0)
                .color(rgb(t.text_secondary)),
        );
        return;
    }
    for category in offered {
        if button(ui, t, &category.name, Btn::Secondary).clicked() {
            form.categories.push(OwnBusinessCategoryForm {
                id: category.id,
                name: category.name,
                keep: true,
            });
        }
        ui.add_space(SP_1);
    }
}

/// The hours editor: the timezone and note fields, then
/// one row per day with its mode and, for specific hours,
/// its open and close times.
fn hours_editor(ui: &mut egui::Ui, t: Tokens, form: &mut OwnBusinessForm) {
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
}

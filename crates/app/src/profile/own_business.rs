//! The own business profile section of the Edit profile
//! panel: the signed-in account's business profile, read
//! through the backend's own-profile fetch and edited
//! through `UpdateOwnBusinessProfile`.
//!
//! Anatomy follows the owner's WA Web "Business
//! information" reference (no custom): a leading icon per
//! field, the business name as a small label over its
//! value (display only here, the way WA Web keeps the
//! name phone-only; the personal Name row above edits the
//! push name), description and address as outlined input
//! boxes whose placeholder is the field name, opening
//! hours and categories as a small label, summary and
//! chips with an Edit pill at the right edge, then the
//! Links section (one outlined website box per site plus
//! the green add-another line) and the Contact
//! information section (outlined email box, phone number
//! readout), each under a hairline and a semibold header.
//! Service area, location note and map, and the products
//! section have no backend support and are not faked.
//!
//! Rhythm: tapping an input box or an Edit pill opens
//! that field's editor in place and the field saves in
//! place, the native way: a text box commits when it
//! loses focus, a category chip commits when it is
//! tapped, an hours row commits when its mode or times
//! settle. Each commit sends only that field's delta.
//! There is no commit/cancel row and no global
//! Save/Cancel. The timezone the profile carries rides
//! the hours delta silently; WA shows no timezone or
//! hours-note control here, so neither is painted.

use crate::icons::Icon;
use crate::state::{
    BusinessState, OwnBusinessCategoryForm, OwnBusinessField, OwnBusinessForm, OwnBusinessQa,
};
use crate::theme::{rgb, SP_1, SP_1_5, SP_2, SP_2_5, SP_4};
use crate::tokens::{profile, TEXT_BODY, TEXT_BODY2, TEXT_CAPTION};
use crate::widgets::loading_row;
use core::theme::Tokens;
use eframe::egui::{self, RichText};

/// Intents from the own business section, applied by the
/// settings host after the draw (the same pattern as
/// `MyProfileIntents`).
#[derive(Debug, Default)]
pub struct OwnBusinessIntents {
    pub edit_field: Option<OwnBusinessField>,
    pub commit_field: Option<OwnBusinessField>,
    pub cancel_field: bool,
    pub fetch_categories: bool,
    pub retry_profile: bool,
}

/// Width of the leading icon column: the native panel
/// starts every field's content at one inset.
const ICON_COL: f32 = 36.0;
/// Height of one outlined input box.
const INPUT_H: f32 = 38.0;

/// The wire day name's locale key (same mapping as the
/// business profile dock's `day_key`), or `None` for a
/// day name this client does not know.
fn day_key(day: &str) -> Option<&'static str> {
    Some(match day {
        "mon" => "business.day_mon",
        "tue" => "business.day_tue",
        "wed" => "business.day_wed",
        "thu" => "business.day_thu",
        "fri" => "business.day_fri",
        "sat" => "business.day_sat",
        "sun" => "business.day_sun",
        _ => return None,
    })
}

/// A day row's label: the localized day name, or the
/// wire name verbatim when this client cannot name it
/// (never relabelled Sunday).
fn day_label(day: &str) -> String {
    match day_key(day) {
        Some(key) => crate::i18n::t(key),
        None => day.to_owned(),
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
        OwnBusinessField::Name => 7,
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
        7 => Some(OwnBusinessField::Name),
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
        ui.data_mut(|d| d.get_persisted::<u8>(egui::Id::unique("own_business_editing")))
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

/// Whether the add-another line was tapped while the
/// Links block was closed: the draft seeds after the
/// draw, so the extra empty box is pushed on the next
/// frame, once the editor exists.
fn pending_website_box(ui: &egui::Ui) -> bool {
    ui.data_mut(|d| d.get_persisted::<bool>(egui::Id::unique("own_business_add_website")))
        .unwrap_or(false)
}

fn set_pending_website_box(ui: &mut egui::Ui, pending: bool) {
    ui.data_mut(|d| d.insert_persisted(egui::Id::unique("own_business_add_website"), pending));
}

/// A field's small label, the native panel's label voice.
fn small_label(ui: &mut egui::Ui, t: Tokens, label: &str) {
    ui.label(RichText::new(label).size(TEXT_CAPTION).color(rgb(t.text_secondary)));
}

/// One field block: leading icon, then the content column.
fn field_block<R>(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: Icon,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ICON_COL, INPUT_H), egui::Sense::hover());
        crate::icons::draw(
            ui.painter(),
            icon,
            egui::pos2(rect.left() + 10.0, rect.top() + 14.0),
            20.0,
            rgb(t.text_secondary),
            rgb(t.bg_panel),
        );
        ui.vertical(|ui| add(ui)).inner
    })
    .inner
}

/// The native Edit pill at a block's right edge.
fn edit_pill(ui: &mut egui::Ui, t: Tokens) -> bool {
    let label = crate::i18n::t("common.edit");
    let width = 64.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 32.0), egui::Sense::click());
    // Filled and borderless, the native pill: a tile
    // surface one rung over the panel, no outline.
    let fill = if resp.hovered() { t.bg_tile_alt } else { t.bg_tile };
    ui.painter().rect_filled(rect, egui::CornerRadius::same(t.radius.panel), rgb(fill));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(TEXT_BODY2),
        rgb(t.text_primary),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// A closed outlined input box: the value, or the field
/// name as its placeholder while empty. A click opens
/// the field's editor.
fn closed_input(ui: &mut egui::Ui, t: Tokens, value: &str, placeholder: &str) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, INPUT_H), egui::Sense::click());
    ui.painter().rect_stroke(
        rect,
        egui::CornerRadius::same(t.radius.micro),
        egui::Stroke::new(1.0_f32, rgb(t.border)),
        egui::StrokeKind::Inside,
    );
    let empty = value.trim().is_empty();
    let shown = if empty { placeholder } else { value };
    let shown = crate::widgets::ellipsize(
        ui,
        shown,
        egui::FontId::proportional(TEXT_BODY2),
        (width - 24.0).max(40.0),
    );
    ui.painter().text(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        shown,
        egui::FontId::proportional(TEXT_BODY2),
        rgb(if empty { t.text_secondary } else { t.text_primary }),
    );
    resp.on_hover_cursor(egui::CursorIcon::Text).clicked()
}

/// An open outlined input box bound to the draft.
fn open_input(
    ui: &mut egui::Ui,
    t: Tokens,
    value: &mut String,
    placeholder: &str,
    rows: usize,
) -> egui::Response {
    let width = ui.available_width();
    let frame = egui::Frame::new()
        .stroke(egui::Stroke::new(1.0_f32, rgb(t.border)))
        .corner_radius(t.radius.micro)
        .inner_margin(egui::Margin::symmetric(12, 9));
    let shown = frame.show(ui, |ui| {
        let edit = if rows > 1 {
            egui::TextEdit::multiline(value).desired_rows(rows)
        } else {
            egui::TextEdit::singleline(value)
        };
        ui.add(
            edit.frame(egui::Frame::NONE)
                .hint_text(placeholder)
                .font(egui::FontId::proportional(TEXT_BODY2))
                .desired_width((width - 26.0).max(40.0)),
        )
    });
    if shown.inner.has_focus() {
        ui.painter().rect_stroke(
            shown.response.rect,
            t.radius.micro,
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
    shown.inner
}

/// A section header under its hairline (Links, Contact
/// information), the native group voice.
fn section_header(ui: &mut egui::Ui, t: Tokens, label: &str) {
    ui.add_space(SP_4);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, egui::CornerRadius::ZERO, rgb(t.border));
    ui.add_space(SP_4);
    ui.label(
        RichText::new(label).font(crate::theme::semibold(TEXT_BODY)).color(rgb(t.text_primary)),
    );
    ui.add_space(SP_2_5);
}

fn open_field(ui: &mut egui::Ui, field: OwnBusinessField, intents: &mut OwnBusinessIntents) {
    set_editing_field(ui, Some(field));
    intents.edit_field = Some(field);
}

/// Draws the own business profile section. The host calls
/// `ensure_own_business_profile` before drawing, so the
/// states here are honest: loading, fetch failure,
/// not-a-business, and the native field blocks with their
/// in-place editors (saving and save-failure included).
pub fn draw_own_business_section(
    ui: &mut egui::Ui,
    t: Tokens,
    business: &mut BusinessState,
    account_name: &str,
    phone: Option<&str>,
) -> OwnBusinessIntents {
    let mut intents = OwnBusinessIntents::default();
    // QA hook: stage the named business surface once the
    // profile has landed (screenshots only).
    if let Some(qa) = business.own_editor_qa_open {
        if qa == OwnBusinessQa::Categories && business.business_categories.is_none() {
            intents.fetch_categories = true;
        }
        if qa != OwnBusinessQa::BelowFold && business.own_editor.is_none() {
            if let Some(Some(profile)) = &business.own_profile {
                business.own_editor = Some(OwnBusinessForm::seed(profile, account_name));
                set_editing_field(
                    ui,
                    Some(match qa {
                        OwnBusinessQa::Categories => OwnBusinessField::Categories,
                        _ => OwnBusinessField::Hours,
                    }),
                );
            }
        }
    }
    ui.label(
        RichText::new(crate::i18n::t("business.own_title"))
            .font(crate::theme::semibold(crate::theme::TEXT_HEADING)),
    );
    ui.add_space(SP_4);
    if let Some(message) = &business.own_profile_failed {
        ui.label(
            RichText::new(crate::i18n::t("business.own_failed"))
                .size(TEXT_BODY2)
                .color(rgb(t.danger)),
        );
        ui.add_space(SP_1);
        ui.label(RichText::new(message.clone()).size(TEXT_CAPTION).color(rgb(t.text_secondary)));
        ui.add_space(SP_2_5);
        if crate::widgets::button(
            ui,
            t,
            &crate::i18n::t("business.retry"),
            crate::widgets::Btn::Secondary,
        )
        .clicked()
        {
            intents.retry_profile = true;
        }
        return intents;
    }
    if business.own_profile_fetching || business.own_profile.is_none() {
        crate::widgets::loading_fields(ui, t, 4);
        return intents;
    }
    let Some(profile) = business.own_profile.clone() else {
        return intents;
    };
    let Some(profile) = profile else {
        ui.label(
            RichText::new(crate::i18n::t("business.own_not_business"))
                .size(TEXT_BODY2)
                .color(rgb(t.text_secondary)),
        );
        return intents;
    };
    if business.own_editor.is_none() {
        set_editing_field(ui, None);
    }
    let saving = business.own_saving;
    ui.add_enabled_ui(!saving, |ui| {
        // Business name: small label over the value.
        field_block(ui, t, Icon::Storefront, |ui| {
            small_label(ui, t, &crate::i18n::t("business.business_name"));
            ui.label(
                RichText::new(account_name).size(profile::ROW_SIZE).color(rgb(t.text_primary)),
            );
        });
        ui.add_space(SP_4);
        text_field_block(
            ui,
            t,
            business,
            OwnBusinessField::Description,
            Icon::ListBulleted,
            &profile.description,
            &crate::i18n::t("business.description"),
            1,
            &mut intents,
        );
        ui.add_space(SP_2_5);
        text_field_block(
            ui,
            t,
            business,
            OwnBusinessField::Address,
            Icon::LocationOn,
            profile.address.as_deref().unwrap_or_default(),
            &crate::i18n::t("business.address"),
            1,
            &mut intents,
        );
        ui.add_space(SP_4);
        let hours_top = ui.cursor().top();
        hours_block(ui, t, business, &profile, &mut intents);
        ui.add_space(SP_4);
        let categories_top = ui.cursor().top();
        categories_block(ui, t, business, &profile, &mut intents);
        section_header(ui, t, &crate::i18n::t("business.links_title"));
        websites_block(ui, t, business, &profile, &mut intents);
        section_header(ui, t, &crate::i18n::t("business.contact_title"));
        text_field_block(
            ui,
            t,
            business,
            OwnBusinessField::Email,
            Icon::Mail,
            profile.email.as_deref().unwrap_or_default(),
            &crate::i18n::t("business.email"),
            1,
            &mut intents,
        );
        if let Some(phone) = phone.filter(|p| !p.trim().is_empty()) {
            ui.add_space(SP_4);
            field_block(ui, t, Icon::Phone, |ui| {
                small_label(ui, t, &crate::i18n::t("profile.my_phone"));
                ui.label(RichText::new(phone).size(profile::ROW_SIZE).color(rgb(t.text_primary)));
            });
        }
        // QA hook: hold the staged surface in view inside
        // the panel scroll area (screenshots only).
        match business.own_editor_qa_open {
            Some(OwnBusinessQa::Hours) => {
                let rect = egui::Rect::from_min_size(
                    egui::pos2(ui.cursor().left(), hours_top),
                    egui::vec2(ui.available_width(), 1.0),
                );
                ui.scroll_to_rect(rect, Some(egui::Align::TOP));
            }
            Some(OwnBusinessQa::Categories) => {
                let rect = egui::Rect::from_min_size(
                    egui::pos2(ui.cursor().left(), categories_top),
                    egui::vec2(ui.available_width(), 1.0),
                );
                ui.scroll_to_rect(rect, Some(egui::Align::TOP));
            }
            Some(OwnBusinessQa::BelowFold) => {
                let rect = egui::Rect::from_min_size(
                    ui.cursor().min,
                    egui::vec2(ui.available_width(), 1.0),
                );
                ui.scroll_to_rect(rect, Some(egui::Align::BOTTOM));
            }
            _ => {}
        }
    });
    if saving {
        ui.add_space(SP_2_5);
        loading_row(ui, &crate::i18n::t("business.own_saving"), 14.0, t.text_secondary);
    }
    if let Some(message) = &business.own_save_failed {
        ui.add_space(SP_2_5);
        ui.label(RichText::new(message.clone()).size(TEXT_CAPTION).color(rgb(t.danger)));
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) && editing_field(ui).is_some() {
        set_editing_field(ui, None);
        set_pending_website_box(ui, false);
        intents.cancel_field = true;
    }
    intents
}

/// One outlined-box text field (description, address,
/// email): closed it paints the value in the box, open
/// the box edits the draft and saves in place when it
/// loses focus (Enter included), the native rhythm.
#[allow(clippy::too_many_arguments)]
fn text_field_block(
    ui: &mut egui::Ui,
    t: Tokens,
    business: &mut BusinessState,
    field: OwnBusinessField,
    icon: Icon,
    value: &str,
    placeholder: &str,
    rows: usize,
    intents: &mut OwnBusinessIntents,
) {
    field_block(ui, t, icon, |ui| {
        if editing_field(ui) == Some(field) {
            if let Some(form) = business.own_editor.as_mut() {
                let buffer = match field {
                    OwnBusinessField::Description => &mut form.description,
                    OwnBusinessField::Address => &mut form.address,
                    _ => &mut form.email,
                };
                let resp = open_input(ui, t, buffer, placeholder, rows);
                if take_focus_request(ui, field) {
                    resp.request_focus();
                } else if resp.lost_focus() {
                    intents.commit_field = Some(field);
                }
            }
        } else if closed_input(ui, t, value, placeholder) {
            open_field(ui, field, intents);
        }
    });
}

/// The opening-hours block: small label, the schedule
/// template summary and the Edit pill, then the week
/// (Sunday first, day and hours in two columns). The
/// editor swaps the list for the aligned day rows.
fn hours_block(
    ui: &mut egui::Ui,
    t: Tokens,
    business: &mut BusinessState,
    profile: &backend::LiveBusinessProfile,
    intents: &mut OwnBusinessIntents,
) {
    field_block(ui, t, Icon::Schedule, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                small_label(ui, t, &crate::i18n::t("business.hours"));
                let summary = hours_template(profile);
                let muted = profile.hours.is_empty();
                ui.label(
                    RichText::new(summary)
                        .font(crate::theme::semibold(profile::ROW_SIZE))
                        .color(rgb(if muted { t.text_secondary } else { t.text_primary })),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if editing_field(ui) != Some(OwnBusinessField::Hours) && edit_pill(ui, t) {
                    open_field(ui, OwnBusinessField::Hours, intents);
                }
            });
        });
        ui.add_space(SP_1_5);
        if editing_field(ui) == Some(OwnBusinessField::Hours) {
            if let Some(form) = business.own_editor.as_mut() {
                if hours_editor(ui, t, form) {
                    intents.commit_field = Some(OwnBusinessField::Hours);
                }
            }
        } else {
            for day_name in ["sun", "mon", "tue", "wed", "thu", "fri", "sat"] {
                if let Some(day) = profile.hours.iter().find(|d| d.day == day_name) {
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(110.0, 20.0), egui::Sense::hover());
                        ui.painter().text(
                            egui::pos2(rect.left(), rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            day_label(&day.day),
                            egui::FontId::proportional(TEXT_BODY2),
                            rgb(t.text_primary),
                        );
                        ui.label(
                            RichText::new(day_hours_text(day))
                                .size(TEXT_BODY2)
                                .color(rgb(t.text_primary)),
                        );
                    });
                }
            }
        }
    });
}

/// The schedule template the summary names, in WA's own
/// template wording.
fn hours_template(profile: &backend::LiveBusinessProfile) -> String {
    if profile.hours.is_empty() {
        return crate::i18n::t("business.add_hours");
    }
    if profile.hours.iter().all(|d| d.mode == "closed") {
        crate::i18n::t("business.closed")
    } else if profile.hours.iter().all(|d| d.mode == "open_24h") {
        crate::i18n::t("business.always_open")
    } else if profile.hours.iter().all(|d| d.mode == "appointment_only") {
        crate::i18n::t("business.appointments_only")
    } else {
        crate::i18n::t("business.selected_hours")
    }
}

fn day_hours_text(day: &backend::LiveBusinessDayHours) -> String {
    match day.mode.as_str() {
        "specific_hours" => match (day.open_minutes, day.close_minutes) {
            (Some(o), Some(c)) => {
                format!("{:02}:{:02} - {:02}:{:02}", o / 60, o % 60, c / 60, c % 60)
            }
            _ => mode_label(&day.mode),
        },
        _ => mode_label(&day.mode),
    }
}

/// The categories block: small label, category chips and
/// the Edit pill. The editor swaps the chips for the
/// selectable chip rows (the native category surface:
/// chosen categories as filled chips, the directory as
/// outlined chips, three at most).
fn categories_block(
    ui: &mut egui::Ui,
    t: Tokens,
    business: &mut BusinessState,
    profile: &backend::LiveBusinessProfile,
    intents: &mut OwnBusinessIntents,
) {
    field_block(ui, t, Icon::Blocks, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                small_label(ui, t, &crate::i18n::t("business.categories"));
                if editing_field(ui) != Some(OwnBusinessField::Categories) {
                    ui.horizontal_wrapped(|ui| {
                        // The native cap on display: three
                        // chips, even when the profile
                        // carries more (the extras stay
                        // server-side; committing preserves
                        // them, see the form).
                        for category in profile.categories.iter().take(3) {
                            chip(ui, t, &category.name, false, false);
                        }
                    });
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if editing_field(ui) != Some(OwnBusinessField::Categories) && edit_pill(ui, t) {
                    open_field(ui, OwnBusinessField::Categories, intents);
                    if business.business_categories.is_none() {
                        intents.fetch_categories = true;
                    }
                }
            });
        });
        if editing_field(ui) == Some(OwnBusinessField::Categories) {
            categories_editor(ui, t, business, intents);
        }
    });
}

/// One category chip: outlined at rest, filled with the
/// active-chip surface when chosen in the editor. A
/// selectable chip answers its tap.
fn chip(ui: &mut egui::Ui, t: Tokens, label: &str, chosen: bool, selectable: bool) -> bool {
    let text_w = ui.ctx().fonts_mut(|f| {
        f.layout_no_wrap(
            label.to_owned(),
            egui::FontId::proportional(TEXT_BODY2),
            egui::Color32::WHITE,
        )
        .size()
        .x
    });
    let sense = if selectable { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(text_w + 24.0, 32.0), sense);
    if chosen {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(t.radius.panel),
            rgb(t.chip_active),
        );
    } else {
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(t.radius.panel),
            egui::Stroke::new(1.0_f32, rgb(t.border)),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(TEXT_BODY2),
        rgb(t.text_primary),
    );
    selectable && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The categories editor: the chosen categories as
/// filled selectable chips (tap to remove), then the
/// directory's remaining categories as outlined
/// selectable chips (tap to add), three chosen at most.
/// A tap saves in place, the native rhythm.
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
    let mut toggled = false;
    ui.horizontal_wrapped(|ui| {
        for category in &mut form.categories {
            if category.keep && chip(ui, t, &category.name.clone(), true, true) {
                category.keep = false;
                toggled = true;
            }
        }
    });
    let kept = form.categories.iter().filter(|c| c.keep).count();
    if kept < 3 {
        ui.add_space(SP_1_5);
        if directory.is_none() && fetching {
            crate::widgets::loading_rows(ui, t, 3, 48.0, 18.0);
        } else if directory.is_none() {
            // No directory to pick from: say why and offer
            // the retry in place, never a blank editor.
            if let Some(message) = &failed {
                ui.label(RichText::new(message.clone()).size(TEXT_CAPTION).color(rgb(t.danger)));
                ui.add_space(SP_1_5);
            }
            if crate::widgets::button(
                ui,
                t,
                &crate::i18n::t("business.retry"),
                crate::widgets::Btn::Secondary,
            )
            .clicked()
            {
                intents.fetch_categories = true;
            }
        } else if let Some(directory) = &directory {
            let offered: Vec<backend::LiveBusinessCategory> = directory
                .iter()
                .filter(|c| !form.categories.iter().any(|d| d.id == c.id && d.keep))
                .cloned()
                .collect();
            if offered.is_empty() {
                crate::empty_states::inline(
                    ui,
                    t,
                    crate::empty_states::Pictogram::Catalog,
                    &crate::i18n::t("business.categories_empty"),
                );
            } else {
                ui.horizontal_wrapped(|ui| {
                    for category in offered {
                        if chip(ui, t, &category.name, false, true)
                            && form.categories.iter().filter(|c| c.keep).count() < 3
                        {
                            match form.categories.iter_mut().find(|d| d.id == category.id) {
                                Some(existing) => existing.keep = true,
                                None => form.categories.push(OwnBusinessCategoryForm {
                                    id: category.id,
                                    name: category.name,
                                    keep: true,
                                }),
                            }
                            toggled = true;
                        }
                    }
                });
            }
        }
    }
    if toggled {
        intents.commit_field = Some(OwnBusinessField::Categories);
    }
}

/// The Links block: one outlined website box per site
/// and the green add-another line (two sites at most).
/// The editor binds one box per draft entry; the boxes
/// are draft state, so an empty second box the
/// add-another line opened stays open across frames.
/// A box saves in place when focus leaves the block.
fn websites_block(
    ui: &mut egui::Ui,
    t: Tokens,
    business: &mut BusinessState,
    profile: &backend::LiveBusinessProfile,
    intents: &mut OwnBusinessIntents,
) {
    field_block(ui, t, Icon::Link, |ui| {
        let placeholder = crate::i18n::t("business.websites");
        if editing_field(ui) == Some(OwnBusinessField::Websites) {
            let mut add_clicked = false;
            let mut focus_left = false;
            let mut focus_held = false;
            if let Some(form) = business.own_editor.as_mut() {
                if pending_website_box(ui) {
                    form.add_website_box();
                    set_pending_website_box(ui, false);
                }
                if form.websites.is_empty() {
                    form.websites.push(String::new());
                }
                let boxes = form.websites.len();
                for (index, site) in form.websites.iter_mut().enumerate() {
                    let resp = open_input(ui, t, site, &placeholder, 1);
                    if index + 1 == boxes && take_focus_request(ui, OwnBusinessField::Websites) {
                        resp.request_focus();
                    }
                    focus_left |= resp.lost_focus();
                    focus_held |= resp.has_focus();
                    ui.add_space(SP_2);
                }
                if form.websites.len() < 2 && add_another_line(ui, t) {
                    add_clicked = form.add_website_box();
                    if add_clicked {
                        set_editing_field(ui, Some(OwnBusinessField::Websites));
                    }
                }
            }
            if focus_left && !focus_held && !add_clicked {
                intents.commit_field = Some(OwnBusinessField::Websites);
            }
        } else {
            if profile.websites.is_empty() {
                if closed_input(ui, t, "", &placeholder) {
                    open_field(ui, OwnBusinessField::Websites, intents);
                }
            } else {
                // The native cap on display: two boxes,
                // even when the profile carries more (the
                // extras stay server-side; committing
                // preserves them, see the form).
                for site in profile.websites.iter().take(2) {
                    if closed_input(ui, t, site, &placeholder) {
                        open_field(ui, OwnBusinessField::Websites, intents);
                    }
                    ui.add_space(SP_2);
                }
            }
            if profile.websites.len() < 2 {
                ui.add_space(SP_1);
                if add_another_line(ui, t) {
                    set_pending_website_box(ui, true);
                    open_field(ui, OwnBusinessField::Websites, intents);
                }
            }
        }
    });
}

/// The green add-another-website line, worded as WA
/// words it, with no invented prefix.
fn add_another_line(ui: &mut egui::Ui, t: Tokens) -> bool {
    let label = crate::i18n::t("business.add_website");
    let resp = ui.add(
        egui::Label::new(RichText::new(label).size(TEXT_BODY2).color(rgb(t.accent)))
            .sense(egui::Sense::click()),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The hours editor: one row per day (Sunday first),
/// sized to the panel column it sits in: the day name
/// and the mode picker share the first line inside the
/// available width, and a specific-hours day puts its
/// open and close boxes on the line under it, split
/// across the same width. Nothing is fixed wider than
/// the column, so the close box never clips. Returns
/// whether the field should save in place now: a mode
/// settled on anything but specific hours, or a time
/// box losing focus to outside the row.
fn hours_editor(ui: &mut egui::Ui, t: Tokens, form: &mut OwnBusinessForm) -> bool {
    let mut commit = false;
    let mut order: Vec<usize> = (0..form.days.len()).collect();
    order.sort_by_key(|&i| match form.days[i].day.as_str() {
        "sun" => 0,
        "mon" => 1,
        "tue" => 2,
        "wed" => 3,
        "thu" => 4,
        "fri" => 5,
        "sat" => 6,
        _ => 7,
    });
    for index in order {
        let day = &mut form.days[index];
        let avail = ui.available_width();
        let day_w = (avail * 0.34).clamp(64.0, 92.0);
        let mode_w = (avail - day_w - SP_2).clamp(96.0, 168.0);
        ui.horizontal(|ui| {
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(day_w, INPUT_H), egui::Sense::hover());
            ui.painter().text(
                egui::pos2(rect.left(), rect.center().y),
                egui::Align2::LEFT_CENTER,
                day_label(&day.day),
                egui::FontId::proportional(TEXT_BODY2),
                rgb(t.text_primary),
            );
            let picked = egui::ComboBox::from_id_salt(("own_business_day_mode", day.day.clone()))
                .width(mode_w)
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
            if picked.response.changed() && day.mode != "specific_hours" {
                commit = true;
            }
        });
        if day.mode == "specific_hours" {
            ui.add_space(SP_1);
            let time_w = ((avail - SP_2 - 14.0) / 2.0).clamp(56.0, 120.0);
            let mut focus_left = false;
            let mut focus_held = false;
            ui.horizontal(|ui| {
                let open = ui.add_sized(
                    [time_w, INPUT_H],
                    egui::TextEdit::singleline(&mut day.open).hint_text("09:00"),
                );
                ui.label(RichText::new("-").size(TEXT_BODY2).color(rgb(t.text_secondary)));
                let close = ui.add_sized(
                    [time_w, INPUT_H],
                    egui::TextEdit::singleline(&mut day.close).hint_text("17:00"),
                );
                focus_left = open.lost_focus() || close.lost_focus();
                focus_held = open.has_focus() || close.has_focus();
            });
            if focus_left && !focus_held {
                commit = true;
            }
        }
        ui.add_space(SP_1);
    }
    commit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(modes: &[&str]) -> backend::LiveBusinessProfile {
        backend::LiveBusinessProfile {
            description: String::new(),
            email: None,
            websites: Vec::new(),
            categories: Vec::new(),
            address: None,
            hours_timezone: None,
            hours: modes
                .iter()
                .map(|mode| backend::LiveBusinessDayHours {
                    day: "mon".to_owned(),
                    mode: (*mode).to_owned(),
                    open_minutes: Some(480),
                    close_minutes: Some(1020),
                })
                .collect(),
        }
    }

    #[test]
    fn hours_template_names_the_native_templates() {
        assert_eq!(hours_template(&profile(&[])), "Add opening hours");
        assert_eq!(hours_template(&profile(&["open_24h", "open_24h"])), "Always open");
        assert_eq!(hours_template(&profile(&["appointment_only"])), "Appointments only");
        assert_eq!(
            hours_template(&profile(&["specific_hours", "closed"])),
            "Open for selected hours"
        );
        assert_eq!(hours_template(&profile(&["closed", "closed"])), "Closed");
    }
}

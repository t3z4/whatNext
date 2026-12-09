//! The new-chat panel's split-out pieces: the picker
//! step's username lookup block, the panel's outcome
//! handling, and the picker's section and seed helpers.

use super::*;
use crate::tokens;

/// The picker's username lookup block: a search typed as
/// a username offers the lookup in place, and the
/// checking, not-found, failed, and key-required states
/// paint under the search pill. The key-required state is
/// a plain inline line: the native flow resolves username
/// lookups inline and carries no key form or retry block.
pub(super) fn username_lookup_block(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    new_chat: &mut crate::state::NewChatState,
    lookup_username: &mut bool,
) {
    drop_stale_username_outcomes(new_chat);
    // A search typed as a username offers the username
    // lookup in place: the row names the handle as typed
    // and starts the resolution that opens the chat.
    let typed_username = new_chat.search.trim().to_owned();
    if typed_username.starts_with('@')
        && typed_username.len() > 1
        && new_chat.username_checking.is_none()
        && new_chat.username_key_required.is_none()
        && new_chat_action_row(
            ui,
            t,
            crate::icons::Icon::Plus,
            crate::icons::SIZE_MENU,
            &crate::i18n::tf("chats.message_username", "username", &typed_username),
        )
    {
        *lookup_username = true;
    }
    if new_chat.username_checking.is_some() {
        ui.add_space(SP_1);
        crate::widgets::loading_row(
            ui,
            &crate::i18n::t("chats.checking_username"),
            14.0,
            t.text_secondary,
        );
    }
    if let Some(username) = &new_chat.username_not_found {
        ui.add_space(SP_1);
        ui.label(
            RichText::new(crate::i18n::tf("chats.username_not_found", "username", username))
                .size(tokens::TEXT_CAPTION)
                .color(rgb(t.text_secondary)),
        );
    }
    if let Some(error) = &new_chat.username_error {
        ui.add_space(SP_1);
        ui.label(RichText::new(error.clone()).size(tokens::TEXT_CAPTION).color(rgb(t.danger)));
    }
    if let Some(username) = &new_chat.username_key_required {
        ui.add_space(SP_1);
        ui.label(
            RichText::new(crate::i18n::tf("chats.username_key_required", "username", username))
                .size(tokens::TEXT_CAPTION)
                .color(rgb(t.text_secondary)),
        );
    }
}

/// Whether two username spellings name the same handle:
/// the leading `@` and letter case are presentation, not
/// identity (the server reports its own spelling, which
/// may carry neither).
pub(crate) fn same_username(a: &str, b: &str) -> bool {
    a.trim().trim_start_matches('@').eq_ignore_ascii_case(b.trim().trim_start_matches('@'))
}

/// Drops the username outcomes that answer a handle other
/// than the one currently typed: a not-found, key-required
/// or failure line belongs to its own handle, so editing
/// the search to another handle (or away from a handle
/// entirely) must not leave the old answer standing under
/// the new search, and a key-required answer for one
/// handle must not block looking up the next.
pub(crate) fn drop_stale_username_outcomes(new_chat: &mut crate::state::NewChatState) {
    let typed = new_chat.search.trim().to_owned();
    let stale = |outcome: &Option<String>| {
        outcome.as_ref().is_some_and(|handle| !same_username(handle, &typed))
    };
    if stale(&new_chat.username_not_found) {
        new_chat.username_not_found = None;
    }
    if stale(&new_chat.username_key_required) {
        new_chat.username_key_required = None;
    }
    if stale(&new_chat.username_error_for) {
        new_chat.username_error = None;
        new_chat.username_error_for = None;
    }
}

/// Applies the new-chat panel's gathered outcomes in the
/// panel's own order: the username lookups, the contact
/// form's save, the dialpad's confirm, then back and close.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply_new_chat_outcomes(
    app: &mut App,
    lookup_username: bool,
    save: bool,
    dial_start: bool,
    back: bool,
    close: bool,
) {
    if lookup_username {
        let username = app.panels.new_chat.search.clone();
        app.start_username_lookup(username);
    }
    if save {
        app.do_new_contact_save();
    }
    if dial_start {
        // The dialpad's confirm: the same start-by-number
        // lookup the contact form's Message action runs.
        app.do_new_contact_message();
    }
    if back {
        // Back abandons what the sub-step started: an
        // in-flight check or save loses its claim, so a
        // late outcome cannot open a chat or move the
        // picker after the user left the step.
        app.panels.new_chat.step = crate::state::NewChatStep::Picker;
        app.panels.new_chat.clear_lookup_state();
        app.panels.new_chat.saving = None;
        app.panels.new_chat.save_error = None;
    }
    if close {
        app.close_new_chat();
    }
}

/// One labeled field of the new-contact form, the native
/// construction: a small label over a frameless input on a
/// baseline rule; the label and the rule take the accent
/// while the input has keyboard focus, and the rule rests
/// faint at one point. The label's slot is reserved before
/// the input draws, so its color can answer the input's
/// focus in the same frame. Returns the input's response
/// (its `changed` reports the user's typing).
pub(super) fn labeled_field(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    label: &str,
    value: &mut String,
    width: f32,
) -> egui::Response {
    let (label_rect, _) = ui.allocate_exact_size(Vec2::new(width, 15.0), egui::Sense::hover());
    let frame = egui::Frame::new().inner_margin(egui::Margin::symmetric(2, 6));
    let shown = frame.show(ui, |ui| {
        ui.add(
            egui::TextEdit::singleline(value)
                .frame(egui::Frame::NONE)
                .desired_width((width - 4.0).max(0.0)),
        )
    });
    let resp = shown.inner;
    let focused = resp.has_focus();
    ui.painter().text(
        egui::pos2(label_rect.left() + 2.0, label_rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(tokens::TEXT_CAPTION),
        rgb(if focused { t.accent } else { t.text_secondary }),
    );
    let rect = shown.response.rect;
    let y = rect.bottom() + 1.0;
    let (color, weight) = if focused { (rgb(t.accent), 2.0) } else { (rgb(t.text_faint), 1.0) };
    ui.painter().hline(rect.x_range(), y, egui::Stroke::new(weight, color));
    resp
}

/// The country list step of the new-contact form: a search
/// field and one row per country (flag, name, dial code),
/// the panel's own list grammar. A click records the pick
/// on the state (and marks the form edited) and reports
/// through `picked`; the caller returns to the form.
pub(super) fn country_picker_body(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    new_chat: &mut crate::state::NewChatState,
    picked: &mut bool,
) {
    crate::widgets::search_pill(
        ui,
        t,
        egui::Id::unique("new_contact_country_search"),
        &crate::i18n::t("connect.search_country"),
        &crate::i18n::t("search.clear"),
        &mut new_chat.country_search,
    );
    ui.add_space(SP_2);
    egui::ScrollArea::vertical().id_salt("new_contact_countries").show(ui, |ui| {
        for country in crate::countries::COUNTRIES {
            if !crate::countries::matches(country, &new_chat.country_search) {
                continue;
            }
            let row = crate::widgets::list_row_std(
                ui,
                t,
                ("new_contact_country", country.iso.to_owned()),
                country.iso == new_chat.form_country_iso,
                egui::Sense::click(),
            );
            ui.painter().text(
                row.avatar_center(),
                egui::Align2::CENTER_CENTER,
                crate::countries::flag_emoji(country.iso),
                egui::FontId::proportional(tokens::TEXT_HEADING),
                rgb(t.text_primary),
            );
            crate::widgets::paint_row_title(
                ui,
                &row,
                country.name,
                crate::theme::medium(tokens::rich::ROW_SIZE),
                rgb(t.text_primary),
                row.rect.width() - 86.0,
            );
            ui.painter().text(
                egui::pos2(row.rect.right() - 16.0, row.rect.center().y),
                egui::Align2::RIGHT_CENTER,
                format!("+{}", country.dial),
                egui::FontId::proportional(tokens::TEXT_BODY2),
                rgb(t.text_secondary),
            );
            let row_label = format!("{}, +{}", country.name, country.dial);
            let row_selected = country.iso == new_chat.form_country_iso;
            row.response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::Button,
                    true,
                    row_selected,
                    row_label.clone(),
                )
            });
            if row.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                new_chat.form_country_iso = country.iso.to_owned();
                new_chat.form_dirty = true;
                *picked = true;
            }
        }
    });
}

/// The alphabetical section key for one picker contact:
/// '#' for a name starting with a digit or symbol (a
/// raw-number contact included), else the uppercased first
/// letter.
pub(crate) fn new_chat_section_key(name: &str) -> char {
    match name.chars().next() {
        Some(c) if c.is_alphabetic() => c.to_uppercase().next().unwrap_or('#'),
        _ => '#',
    }
}

/// The avatar color seed for a picker row: a stable hash of
/// the person's name and number, so a contact wears the
/// same disc color in every frame and session.
pub(crate) fn new_chat_seed(name: &str, phone: &str) -> u8 {
    let mut hash: u32 = 0;
    for byte in name.bytes().chain(phone.bytes()) {
        hash = hash.wrapping_mul(31).wrapping_add(u32::from(byte));
    }
    (hash % 251) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(search: &str) -> crate::state::NewChatState {
        let mut state = crate::state::NewChatState::new(&crate::state::Args::for_test());
        state.search = search.to_owned();
        state
    }

    /// Outcomes answer their own handle only: the same
    /// handle in another spelling keeps its answer, a
    /// different handle drops every stale line so the next
    /// lookup is offered again.
    #[test]
    fn stale_username_outcomes_drop_when_the_handle_changes() {
        let mut kept = state("@Emma.Wilson");
        kept.username_not_found = Some("@emma.wilson".to_owned());
        kept.username_key_required = Some("emma.wilson".to_owned());
        kept.username_error = Some("boom".to_owned());
        kept.username_error_for = Some("@EMMA.WILSON".to_owned());
        drop_stale_username_outcomes(&mut kept);
        assert!(kept.username_not_found.is_some(), "the same handle keeps its answer");
        assert!(kept.username_key_required.is_some());
        assert!(kept.username_error.is_some());

        let mut changed = state("@sarah.miller");
        changed.username_not_found = Some("@emma.wilson".to_owned());
        changed.username_key_required = Some("emma.wilson".to_owned());
        changed.username_error = Some("boom".to_owned());
        changed.username_error_for = Some("@emma.wilson".to_owned());
        drop_stale_username_outcomes(&mut changed);
        assert!(changed.username_not_found.is_none(), "another handle drops the stale answer");
        assert!(
            changed.username_key_required.is_none(),
            "a key-required answer for one handle does not block the next"
        );
        assert!(changed.username_error.is_none());
        assert!(changed.username_error_for.is_none());

        let mut cleared = state("emma");
        cleared.username_not_found = Some("@emma.wilson".to_owned());
        drop_stale_username_outcomes(&mut cleared);
        assert!(cleared.username_not_found.is_none(), "leaving the handle drops its answer");
    }
}

/// One action row of the new-chat popup's picker step: an accent disc
/// carrying the action's glyph in the avatar slot, its label in the text
/// column, on the shared list row wash. Returns true when clicked.
/// The disc is 48 across: the native action discs measure 60 px in
/// the owner's 125%-scale frames (the new-chat references
/// image-661899f6.png and image-293b9dba.png), which is 48 pt, the
/// size the contact avatars beside them also carry.
pub(super) fn new_chat_action_row(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    icon: crate::icons::Icon,
    glyph_size: f32,
    label: &str,
) -> bool {
    let row = crate::widgets::list_row(
        ui,
        t,
        ("new_chat_action", label.to_owned()),
        56.0,
        false,
        egui::Sense::click(),
    );
    let center = row.avatar_center();
    ui.painter().circle_filled(center, 24.0, rgb(t.accent));
    // Native person_add and group_add are filled silhouettes, so those rows
    // take the filled draw; the WDS trio keeps its measured resting draw.
    let draw = if matches!(icon, crate::icons::Icon::PersonAdd | crate::icons::Icon::GroupAdd) {
        crate::icons::draw_filled
    } else {
        crate::icons::draw
    };
    draw(ui.painter(), icon, center, glyph_size, rgb(t.on_accent()), rgb(t.accent));
    ui.painter().text(
        egui::Pos2::new(row.text_left(), row.rect.center().y),
        Align2::LEFT_CENTER,
        label,
        crate::theme::medium(ROW_SIZE),
        rgb(t.text_primary),
    );
    let row_label = label.to_owned();
    row.response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, row_label.clone()));
    row.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// One contact row of the new-chat popup's picker step: the
/// contact's profile photo when one resolves (see
/// [`App::new_chat_contact_photo`]), else the initials
/// avatar, then the name with the person's About as its
/// second line when the session's About cache holds one
/// (the native row's second line; the row never carries
/// the number under the name, the number still searches
/// and dials), on the shared standard list row. Returns
/// true when clicked.
pub(super) fn new_chat_contact_row(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    contact: &crate::state::NewChatContact,
    photo: crate::widgets::AvatarPhoto,
) -> bool {
    let row = crate::widgets::list_row_std(
        ui,
        t,
        ("new_chat_contact", contact.name.clone(), contact.phone.clone()),
        false,
        egui::Sense::click(),
    );
    crate::widgets::paint_person_avatar_state(
        ui.painter(),
        row.avatar_center(),
        25.0,
        &contact.name,
        new_chat_seed(&contact.name, &contact.phone),
        photo,
    );
    crate::widgets::paint_row_title(
        ui,
        &row,
        &contact.name,
        crate::theme::medium(TITLE_SIZE),
        rgb(t.text_primary),
        row.rect.width() - 86.0,
    );
    if !contact.about.is_empty() {
        crate::widgets::paint_row_snippet(
            ui,
            &row,
            &contact.about,
            egui::FontId::proportional(BODY2),
            rgb(t.text_secondary),
            row.rect.right() - 14.0,
        );
    }
    let row_label = match contact.about.is_empty() {
        true => contact.name.clone(),
        false => format!("{}, {}", contact.name, contact.about),
    };
    row.response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, row_label.clone()));
    row.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

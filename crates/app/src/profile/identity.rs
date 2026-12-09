//! Contact identity support for the profile dock: the
//! fetch-once dispatch of a contact's About and public
//! identity, the username the identity carries for the
//! dock's user body, the `@username` line, and the
//! phone-number display form the dock header carries.

use super::ProfileKind;
use crate::state::App;
use crate::theme::{rgb, SP_1};
use core::theme::Tokens;
use eframe::egui;

/// Queues the fetch-once asks for a user chat's About and
/// public identity (each marked before it is queued, so
/// the dock asks once per contact per session), and
/// resolves the contact's username from the identity
/// fetched so far, for the dock's user body.
pub(super) fn contact_username_fetch(
    app: &mut App,
    kind: ProfileKind,
    user_id_line: &Option<String>,
    dock_commands: &mut Vec<backend::BackendCommand>,
) -> Option<String> {
    if kind == ProfileKind::User && app.session.live_mode {
        if let Some(jid) = user_id_line {
            if app.session.contact_about_requested.insert(jid.clone()) {
                dock_commands
                    .push(backend::BackendCommand::FetchContactAbout { chat_jid: jid.clone() });
            }
            if app.session.contact_info_requested.insert(jid.clone()) {
                dock_commands
                    .push(backend::BackendCommand::FetchContactInfo { chat_jid: jid.clone() });
            }
        }
    }
    // The contact's username from the fetched public
    // identity, shown under the identifier line in the
    // display form (the stored value carries no `@`).
    if kind == ProfileKind::User {
        user_id_line
            .as_ref()
            .and_then(|jid| app.session.contact_info.get(jid))
            .and_then(|info| info.username.clone())
    } else {
        None
    }
}

/// Sends one dock-queued contact fetch (About or public
/// identity), releasing its fetch-once mark when the
/// dispatch never left, so a later dock opening asks
/// again. Returns the command back when it is not a
/// contact fetch, for the caller's own dispatch.
pub(super) fn dispatch_contact_fetch(
    app: &mut App,
    cmd: backend::BackendCommand,
) -> Option<backend::BackendCommand> {
    if let backend::BackendCommand::FetchContactAbout { chat_jid } = &cmd {
        let chat_jid = chat_jid.clone();
        if !app.send_backend_outcome(cmd) {
            app.session.contact_about_requested.remove(&chat_jid);
        }
        return None;
    }
    if let backend::BackendCommand::FetchContactInfo { chat_jid } = &cmd {
        let chat_jid = chat_jid.clone();
        if !app.send_backend_outcome(cmd) {
            app.session.contact_info_requested.remove(&chat_jid);
        }
        return None;
    }
    Some(cmd)
}

/// The contact's `@username` line under the identifier
/// block, in the display form (the stored value carries
/// no `@`).
pub(super) fn username_line(ui: &mut egui::Ui, t: Tokens, username: &str) {
    ui.add_space(SP_1);
    // One truncating centred line inside the title margin,
    // like the header subtitle: a long username stays inside
    // the dock instead of painting past its edges.
    let mut job = egui::text::LayoutJob::single_section(
        format!("@{username}"),
        egui::TextFormat {
            font_id: egui::FontId::proportional(12.0),
            color: rgb(t.text_faint),
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::from_wrap_mode_and_width(
        egui::TextWrapMode::Truncate,
        (ui.available_width() - 32.0).max(0.0),
    );
    let galley = ui.painter().layout_job(job);
    let (row, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), galley.size().y),
        egui::Sense::hover(),
    );
    let origin = egui::pos2(row.center().x - galley.size().x / 2.0, row.top());
    ui.painter().galley(origin, galley, rgb(t.text_faint));
}

/// The number line the contact info header prints under
/// the name: the contact's real phone number, resolved, or
/// no line at all. A phone-addressed chat shows its own
/// number (when the user part is a plausible subscriber
/// number; a system address has no number to show). A
/// LID-addressed chat resolves through the identities the
/// app already holds: the fetched public identity's
/// phone-number form first (the backend's user-info answer
/// discloses it), then the saved-contact phone form. A LID's
/// own digits are never printed as a number: an unresolved
/// LID shows no line rather than a fake one.
pub(crate) fn contact_number_line(app: &App, jid: &str) -> Option<String> {
    fn user_of(j: &str) -> &str {
        j.split(['@', ':']).next().unwrap_or(j)
    }
    if jid.ends_with("@s.whatsapp.net") {
        let user = user_of(jid);
        return crate::live::is_plausible_phone_user(user).then(|| format!("+{user}"));
    }
    if jid.ends_with("@lid") {
        if let Some(pn) = app.session.contact_info.get(jid).and_then(|info| info.pn_jid.as_deref())
        {
            let user = user_of(pn);
            if crate::live::is_plausible_phone_user(user) {
                return Some(format!("+{user}"));
            }
        }
        let digits = app.contact_phone_form(jid);
        if crate::live::is_plausible_phone_user(&digits) {
            return Some(format!("+{digits}"));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> App {
        let ctx = egui::Context::default();
        App::new(crate::state::Args::for_test(), &ctx)
    }

    /// A phone-addressed contact's number line is its own
    /// number; a system address has no number line at all.
    #[test]
    fn number_line_for_phone_and_system_chats() {
        let app = test_app();
        assert_eq!(
            contact_number_line(&app, "6281234567890@s.whatsapp.net"),
            Some("+6281234567890".to_owned())
        );
        assert_eq!(contact_number_line(&app, "0@s.whatsapp.net"), None);
    }

    /// The owner's filed defect: the contact info header
    /// printed his own LID (`+27170734866654`) as if it were
    /// his number. A LID's digits are never the number line.
    #[test]
    fn lid_digits_are_never_the_number_line() {
        let app = test_app();
        assert_eq!(contact_number_line(&app, "27170734866654@lid"), None);
    }

    /// When the fetched public identity discloses the
    /// person's phone-number form, the LID-addressed chat's
    /// number line is that real number.
    #[test]
    fn lid_resolves_through_the_fetched_identity() {
        let mut app = test_app();
        app.session.contact_info.insert(
            "27170734866654@lid".to_owned(),
            backend::ContactUserInfo {
                jid: "27170734866654@lid".to_owned(),
                pn_jid: Some("6281234567890@s.whatsapp.net".to_owned()),
                lid: None,
                about: None,
                picture_id: None,
                is_business: false,
                verified_name: None,
                username: None,
            },
        );
        assert_eq!(
            contact_number_line(&app, "27170734866654@lid"),
            Some("+6281234567890".to_owned())
        );
    }
}

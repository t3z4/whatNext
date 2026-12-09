//! The new-chat picker's username lookup dispatch (see
//! [`start_username_lookup`]).

use super::*;
use crate::state::App;

/// Starts the new-chat picker's lookup for a username:
/// the search text as typed (a leading `@` is kept; the
/// backend strips it). The lookup resolves inline, with
/// no username-key form: an account that withholds its
/// identity behind a key answers key-required and the
/// picker names that state. The dialog tracks the
/// in-flight input so a late outcome for a replaced input
/// is ignored.
pub(crate) fn start_username_lookup(app: &mut App, username: String) {
    let username = username.trim().to_owned();
    if username.is_empty()
        || app.panels.new_chat.username_checking.is_some()
        || app.session.username_lookup_in_flight.is_some()
    {
        // One username lookup at a time, session-wide: the
        // success event carries no input back, so a second
        // lookup starting while the first task may still
        // finish would make its answer unidentifiable. The
        // in-flight slot clears when the running lookup's
        // own outcome lands.
        return;
    }
    // The latest lookup is the standing intent: a number
    // check still in flight loses its claim, so its late
    // success cannot open that chat over this handle.
    app.panels.new_chat.clear_number_lookup();
    app.panels.new_chat.clear_username_lookup();
    if app.send_backend_outcome(BackendCommand::LookupUsername {
        username: username.clone(),
        username_key: None,
    }) {
        app.session.username_lookup_in_flight = Some(username.clone());
        app.panels.new_chat.username_checking = Some(username);
    }
}

/// The known @username for one picker contact, from the
/// session's contact-info cache: the contact's own address
/// first, then its canonical saved-contact form, then a
/// phone form mapping to it, the same identity walk the
/// About line takes. Empty when no fetched identity has
/// named one yet; the picker search matches it whenever
/// it is known, so searching a saved person's handle
/// finds their row instead of only offering a fresh
/// lookup for someone already in the list.
pub(crate) fn picker_username(
    app: &crate::state::App,
    session: Option<&crate::live::LiveSession>,
    jid: Option<&str>,
    phone_forms: &std::collections::HashMap<&str, &str>,
) -> String {
    let canonical = jid.and_then(|j| session.and_then(|s| s.saved_contact_forms.get(j)));
    let phone_form = jid.and_then(|j| phone_forms.get(j).copied());
    [jid, canonical.map(String::as_str), phone_form]
        .into_iter()
        .flatten()
        .find_map(|form| {
            app.session
                .contact_info
                .get(form)
                .and_then(|info| info.username.clone())
                .filter(|username| !username.trim().is_empty())
        })
        .unwrap_or_default()
}


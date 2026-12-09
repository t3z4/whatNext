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
    app.panels.new_chat.checking = None;
    app.panels.new_chat.not_found = None;
    app.panels.new_chat.error = None;
    app.panels.new_chat.username_not_found = None;
    app.panels.new_chat.username_error = None;
    app.panels.new_chat.username_error_for = None;
    app.panels.new_chat.username_key_required = None;
    if app.send_backend_outcome(BackendCommand::LookupUsername {
        username: username.clone(),
        username_key: None,
    }) {
        app.session.username_lookup_in_flight = Some(username.clone());
        app.panels.new_chat.username_checking = Some(username);
    }
}

//! Channel directory tests, split out of the actions
//! channel tests so that file stays under its size fence;
//! the harness helpers are shared from the sibling
//! channel_tests module.

use super::channel_tests::{drain_all, live_app, sent_commands};
use backend::{BackendCommand, BackendEvent};

/// The panel's show asks for the directory once: the
/// latch holds while the answer is in flight, and the
/// failure releases it so a later show asks again.
#[test]
pub(super) fn the_panel_asks_for_the_directory_once_per_answer() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    app.channels_request_directory();
    app.channels_request_directory();
    let sent = sent_commands(&cmd_rx);
    assert_eq!(
        sent.iter().filter(|c| matches!(c, BackendCommand::FetchChannelDirectory)).count(),
        1,
        "one directory ask while the answer is in flight: {sent:?}"
    );
    tx.send(BackendEvent::ChannelDirectoryFailed {
        message: "Loading the channel directory failed: connection lost".to_owned(),
        detail: "fake backend seeded failure: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.channels_request_directory();
    let sent = sent_commands(&cmd_rx);
    assert_eq!(
        sent.iter().filter(|c| matches!(c, BackendCommand::FetchChannelDirectory)).count(),
        1,
        "the failure released the latch, so the next show asks again: {sent:?}"
    );
}

/// The directory failure banner names the surface, the
/// cause, and the retry, and the notice carries the
/// technical detail so the error report's Details field is
/// no longer none (RIF-249: the 0.4.6 banner read
/// "Loading the channel directory failed: it failed; try
/// again" with Details: none).
#[test]
pub(super) fn a_directory_failure_names_the_surface_and_keeps_its_detail() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::ChannelDirectoryFailed {
        message: "Loading the channel directory failed: the request timed out".to_owned(),
        detail: "IQ request timed out".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let notice = app.shell.notice.as_ref().expect("a notice is raised");
    assert_eq!(
        notice.text,
        "Could not load the recommended channels. The request timed out. Open the Channels tab again to retry.",
        "banner names the surface, cause, and retry: {}",
        notice.text
    );
    assert_eq!(notice.source.as_deref(), Some("IQ request timed out"));
    assert_eq!(notice.context.as_deref(), Some("channel directory"));
    assert!(!app.panels.channel_find_loading, "the failure settles the loading state");
}

/// The owner's exact 0.4.6 wording still gets a specific
/// frame: even an unclassified backend message is wrapped
/// with the surface and the retry, and its detail rides
/// along to the report instead of Details: none.
#[test]
pub(super) fn the_owners_generic_wording_still_gets_a_specific_frame() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::ChannelDirectoryFailed {
        message: "Loading the channel directory failed: it failed; try again".to_owned(),
        detail: "MEX GraphQL error: code=500, message='Fatal server error'".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let notice = app.shell.notice.as_ref().expect("a notice is raised");
    assert_eq!(
        notice.text,
        "Could not load the recommended channels. It failed; try again. Open the Channels tab again to retry.",
        "banner frames even the generic wording: {}",
        notice.text
    );
    assert_eq!(
        notice.source.as_deref(),
        Some("MEX GraphQL error: code=500, message='Fatal server error'")
    );
}

//! Channel directory tests, split out of the actions
//! channel tests so that file stays under its size fence;
//! the harness helpers are shared from the sibling
//! channel_tests module.

use super::channel_tests::{drain_all, live_app, sent_commands};
use backend::{BackendCommand, BackendEvent};

/// The panel's show asks for the directory once: the
/// latch holds while the answer is in flight, and a
/// failure backs off instead of re-asking (and
/// re-banner-ing) on the next show. Once the backoff
/// instant passes, a show asks again.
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
    assert!(!app.channels_request_directory(), "backoff: no ask is in flight");
    let sent = sent_commands(&cmd_rx);
    assert_eq!(
        sent.iter().filter(|c| matches!(c, BackendCommand::FetchChannelDirectory)).count(),
        0,
        "a refusal is not re-asked on the next show: {sent:?}"
    );
    if let Some(session) = &mut app.session.live {
        session.channel_directory_retry_at = None;
    }
    assert!(app.channels_request_directory(), "after backoff the ask goes out");
    let sent = sent_commands(&cmd_rx);
    assert_eq!(
        sent.iter().filter(|c| matches!(c, BackendCommand::FetchChannelDirectory)).count(),
        1,
        "the expired backoff lets the next show ask again: {sent:?}"
    );
}

/// The directory failure banner names the surface, the
/// cause, and the retry (RIF-249: the 0.4.6 banner read
/// "Loading the channel directory failed: it failed; try
/// again"). The technical detail rides to the log only;
/// the banner is a plain error notice since RIF-99 dropped
/// the error-report rig.
#[test]
pub(super) fn a_directory_failure_names_surface_cause_and_retry() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::ChannelDirectoryFailed {
        message: "Loading the channel directory failed: the request timed out".to_owned(),
        detail: "IQ request timed out".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let notice = app.shell.notice.as_ref().expect("a notice is raised");
    assert_eq!(
        notice.text, "Could not load the recommended channels. The request timed out.",
        "banner names the surface, cause, and retry: {}",
        notice.text
    );
    assert_eq!(notice.kind, crate::state::NoticeKind::Error);
    assert!(!app.panels.channel_find_loading, "the failure settles the loading state");
}

/// The owner's exact 0.4.6 wording still gets a specific
/// frame: even an unclassified backend message is wrapped
/// with the surface and the retry.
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
        notice.text, "Could not load the recommended channels. It failed; try again.",
        "banner frames even the generic wording: {}",
        notice.text
    );
    assert_eq!(notice.kind, crate::state::NoticeKind::Error);
}

/// A failure never clears the cached directory: the
/// recommendations the server already gave stand, and
/// nothing invented replaces them.
#[test]
pub(super) fn a_directory_failure_keeps_the_cached_directory() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::ChannelDirectoryListed {
        channels: vec![backend::LiveChannel {
            jid: "120363000000000001@newsletter".to_owned(),
            name: "City News".to_owned(),
            description: String::new(),
            followers: 10,
            verified: false,
            role: backend::LiveChannelRole::Guest,
            muted: false,
            follower_muted: false,
            invite_code: None,
            created_at: 0,
        }],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.shell.notice = None;
    tx.send(BackendEvent::ChannelDirectoryFailed {
        message: "Loading the channel directory failed: WhatsApp refused it for this account"
            .to_owned(),
        detail: "MEX GraphQL error: code=403".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().expect("live session");
    assert_eq!(session.channel_directory.len(), 1, "the cache stands after a refusal");
    assert_eq!(session.channel_directory[0].name, "City News");
    assert_eq!(session.channel_directory_failures, 1);
    assert!(session.channel_directory_retry_at.is_some(), "the refusal backs off");
    assert!(app.shell.notice.is_none(), "a cached directory needs no banner");
}

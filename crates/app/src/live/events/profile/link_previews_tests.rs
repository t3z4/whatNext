//! Link preview tests: link preview change handling in the profile event family.

use super::super::chat_state_routing_tests::{drain_all, live_app};
use super::super::*;

/// The link-previews preference round-trips through the
/// settings document: the Privacy page toggle's value is
/// what persist_settings writes, and the load path brings
/// it back, in both directions.
#[test]
fn link_previews_setting_round_trips_through_the_settings_document() {
    let (mut app, _tx, _ctx, _cmd_rx, _data_dir_guard) = live_app();
    for enabled in [false, true] {
        app.settings.link_previews = enabled;
        let doc = app.settings_json();
        assert_eq!(
            doc["link_previews"],
            serde_json::json!(enabled),
            "the toggle value must reach the settings document"
        );
        let (mut fresh, _tx2, _ctx2, _rx2, _data_dir_guard) = live_app();
        fresh.settings.link_previews = !enabled;
        fresh.apply_settings_document(&doc);
        assert_eq!(fresh.settings.link_previews, enabled, "the stored value loads back");
    }
}

/// Regression, the owner's 0.3.0 report: on the pairing
/// screen the per-frame handover handed the stored
/// preference to a session that was neither linked nor
/// synced. The backend's account write is an app-state
/// patch, which cannot be built before bootstrap, so the
/// write failed and the failure landed as an error banner
/// over the QR code; the latched synced marker then meant
/// the value was never re-sent after pairing. The handover
/// must wait for a linked, once-synced session, and land
/// on the first frame after sync completes.
#[test]
fn link_previews_handover_waits_for_a_linked_synced_session() {
    let (mut app, _tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    app.settings.link_previews = false;
    app.settings.link_previews_synced = None;
    {
        let session = app.session.live.as_mut().unwrap();
        session.status = crate::live::LinkStatus::WaitingQr;
        session.synced_once = false;
    }
    app.poll_workers(&ctx);
    app.poll_workers(&ctx);
    assert!(
        cmd_rx.try_recv().is_err(),
        "no handover may leave while the session is unpaired and unsynced"
    );
    assert_eq!(
        app.settings.link_previews_synced, None,
        "the marker stays unset while deferred, so a later frame retries"
    );
    // Pairing completes and the first sync lands: the very
    // next frame hands the stored value over.
    {
        let session = app.session.live.as_mut().unwrap();
        session.status = crate::live::LinkStatus::Linked;
        session.synced_once = true;
    }
    app.poll_workers(&ctx);
    let cmd = cmd_rx.try_recv().expect("the deferred handover leaves on the first ready frame");
    assert!(
        matches!(cmd, backend::BackendCommand::SetLinkPreviews { enabled: false }),
        "the handover carries the stored value, got {cmd:?}"
    );
    assert_eq!(app.settings.link_previews_synced, Some(false));
}

/// A link-previews preference pushed by app-state sync is
/// adopted into the local toggle and persisted, the same
/// server-wins rule as the default timer, and adopting it
/// sends nothing back: the synced marker already carries
/// the adopted value, so the per-frame handover stays quiet.
#[test]
fn server_link_previews_change_is_adopted() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    app.settings.link_previews = true;
    app.settings.link_previews_synced = Some(true);
    tx.send(BackendEvent::LinkPreviewsChanged { enabled: false }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(!app.settings.link_previews, "the synced value drives the toggle");
    assert_eq!(
        app.settings_json()["link_previews"],
        serde_json::json!(false),
        "the adopted value is what persist_settings writes"
    );
    assert_eq!(app.settings.link_previews_synced, Some(false));
    assert!(cmd_rx.try_recv().is_err(), "adopting a pushed value sends nothing back");
}

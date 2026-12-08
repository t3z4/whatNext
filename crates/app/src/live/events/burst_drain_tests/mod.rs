//! Burst-drain test harness root: the shared live app builders and event constructors the burst suites drive.

use super::*;
use crate::state::{App, Args};
use std::path::PathBuf;
mod username_tests;
const CHAT_JID: &str = "6281234567890@s.whatsapp.net";
const BASE_TS: i64 = 1_700_000_000;

/// An app in live mode whose backend channel the test feeds by hand, with an in-memory archive attached so the batch
/// flush is exercised too. The command receiver is returned with the app: dropping it would close the channel the
/// session sends commands on.
pub(super) fn live_app() -> (
    App,
    std::sync::mpsc::Sender<BackendEvent>,
    egui::Context,
    std::sync::mpsc::Receiver<BackendCommand>,
) {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::parse(), &ctx);
    // App::new starts a real live session against this
    // machine's data dir (Args defaults to live), and that
    // start kicks off the deferred archive load on a worker
    // thread. The harness installs its own session below, so
    // the startup session is dropped first and the load is
    // settled here, while it can only land on no session and
    // be discarded: keyed on the load's own completion state
    // (the pending load clearing), never a frame count. After
    // this the load can never land mid-test and swap the
    // harness session's store, chat list and mirror for the
    // machine archive's contents, whatever the timing.
    app.session.live = None;
    app.session.archive_reopen = None;
    for _ in 0..30_000 {
        if app.session.archive_load.is_none() {
            break;
        }
        app.poll_archive_load();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(app.session.archive_load.is_none(), "the startup archive load did not settle");
    let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<BackendCommand>();
    let (evt_tx, evt_rx) = std::sync::mpsc::channel::<BackendEvent>();
    app.session.live = Some(LiveSession {
        saved_contacts: std::collections::HashMap::new(),
        saved_contact_forms: std::collections::HashMap::new(),
        retired_contact_forms: std::collections::HashMap::new(),
        saved_contacts_report_step: 0,
        orphaned_contact_forms: std::collections::HashSet::new(),
        pending_archive: None,
        channels: BackendChannels { commands: cmd_tx, events: evt_rx },
        status: LinkStatus::Linked,
        qr: None,
        qr_expires_at: None,
        pair_code: None,
        pair_code_at: None,
        passkey: None,
        passkey_ceremony: Default::default(),
        account: "Test account".to_owned(),
        meta_ai_jid: None,
        connected_at: None,
        syncing: false,
        sync_paused: false,
        sync_last_activity: None,
        synced_once: false,
        sync_percent: None,
        sync_completed_at: None,
        sync_finishing: false,
        seeded_unread: std::collections::HashSet::new(),
        msg_index: HashMap::new(),
        msg_index_complete: std::collections::HashSet::new(),
        chat_positions: HashMap::new(),
        roster_generation: 0,
        archive_starred_generation: 0,
        ephemeral_index: std::collections::BTreeMap::new(),
        store: Some(store::Store::open_in_memory().unwrap()),
        jids: HashMap::new(),
        messages: HashMap::new(),
        times: HashMap::new(),
        fake: true,
        logout_requested: false,
        app_state_resyncing: false,
        flags: HashMap::new(),
        engaged_chats: std::collections::HashSet::new(),
        photo_refs: HashMap::new(),
        voice_refs: HashMap::new(),
        video_refs: HashMap::new(),
        video_thumbs: HashMap::new(),
        poster_refs: HashMap::new(),
        video_dims: HashMap::new(),
        document_refs: HashMap::new(),
        gif_videos: std::collections::HashSet::new(),
        sticker_anim: HashMap::new(),
        sticker_thumbs: HashMap::new(),
        document_thumbs: HashMap::new(),
        location_thumbs: HashMap::new(),
        preview_thumbs: HashMap::new(),
        view_once_ids: std::collections::HashSet::new(),
        verified_names: HashMap::new(),
        verified_levels: HashMap::new(),
        verified_checked: std::collections::HashSet::new(),
        sticker_refs: HashMap::new(),
        photo_thumbs: HashMap::new(),
        message_mentions: HashMap::new(),
        names: HashMap::new(),
        avatar_bytes: HashMap::new(),
        media_thumb_budget: crate::live::ByteBudget::default(),
        avatar_byte_budget: crate::live::ByteBudget::default(),
        avatar_missing: HashMap::new(),
        avatar_requested: std::collections::HashSet::new(),
        history: HashMap::new(),
        channel_meta: HashMap::new(),
        channel_infos: HashMap::new(),
        server_ids: HashMap::new(),
        channel_history: HashMap::new(),
        pending_channel_votes: HashMap::new(),
        channels_list_requested: false,
        channel_directory: Vec::new(),
        channel_directory_requested: false,
        channel_info_requested: std::collections::HashSet::new(),
        history_armed: std::collections::HashSet::new(),
        paged_chats: std::collections::HashSet::new(),
        paged_to_start: std::collections::HashSet::new(),
        history_boundary: std::collections::HashSet::new(),
        poll_ballots: HashMap::new(),
        event_ballots: HashMap::new(),
    });
    app.session.live_mode = true;
    (app, evt_tx, ctx, cmd_rx)
}

pub(super) fn incoming(id: &str, ts: i64) -> BackendEvent {
    BackendEvent::MessageUpsert(LiveMessage::text(
        id,
        CHAT_JID,
        Some("Sender".to_owned()),
        format!("message {id}"),
        ts,
        false,
    ))
}

pub(super) fn drain_all(app: &mut App, ctx: &egui::Context) {
    for _ in 0..512 {
        app.poll_backend(ctx);
        // Quiescent means the queue is empty AND no budgeted
        // flush is still pending: a flush that deferred on
        // its frame budget holds unapplied work (including
        // the deferred conversation rebuild) even when every event has left the queue.
        // Quiescent also requires no deferred archive load in
        // flight or staging: its landing swaps the session's
        // store and chat list and seeds the mirror, so a drain
        // that returned earlier would let assertions race it.
        if app.session.archive_load.is_none()
            && app.session.live.as_ref().is_none_or(|s| s.pending_archive.is_none())
            && app.session.event_queue.is_empty()
            && !app.session.event_batch.flush_pending
        {
            return;
        }
        // Yield between polls: the deferred archive load
        // settles on a worker thread, and a tight spin can
        // starve it past the iteration cap on a slow or
        // throttled machine.
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("the event queue did not drain");
}

pub(super) fn viewed_status(id: &str, author_jid: &str) -> backend::LiveStatus {
    backend::LiveStatus {
        id: id.to_owned(),
        author_jid: author_jid.to_owned(),
        author_name: Some("Sarah".to_owned()),
        body: "hello status".to_owned(),
        timestamp: BASE_TS,
        from_me: false,
        kind: backend::LiveMessageKind::Text,
        background_argb: Some(0xFF00_A884),
        reactions: Vec::new(),
        my_reaction: None,
        photo_ref: None,
        photo_thumbnail: None,
        video_ref: None,
        video_thumbnail: None,
        poster_ref: None,
        video_width: None,
        video_height: None,
    }
}

include!("status_audience_tests.rs");
include!("landing_sends_tests.rs");
include!("media_fetch_tests.rs");
include!("burst_archive_tests.rs");
include!("sync_roster_tests.rs");
include!("receipts_presence_tests.rs");

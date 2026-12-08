//! The staged archive apply: stage 0 installs the
//! chat list while the messages are still staged, slices
//! seed the messages across polls, queued backend events
//! stay held until the snapshot is fully installed, and
//! the finished mirror matches the retention window end
//! state: a chat larger than the window
//! seeds only its newest rows.

use super::logout_tests::live_app;
use super::*;
use crate::state::App;

const CHAT_JID: &str = "6281234567890@s.whatsapp.net";
const BIG_CHAT_JID: &str = "120363000000001@g.us";
const EVENT_CHAT_JID: &str = "6281299999999@s.whatsapp.net";
const SMALL_COUNT: usize = 5;

fn live_chat(jid: &str, kind: backend::LiveChatKind, title: &str, ts: i64) -> backend::LiveChat {
    backend::LiveChat {
        jid: jid.to_owned(),
        title: title.to_owned(),
        kind,
        preview: String::new(),
        preview_sender: None,
        timestamp: ts,
        unread: 0,
        unread_reported: false,
        archived: false,
        locked: false,
        pinned: false,
        ephemeral_secs: 0,
        muted: false,
        mute_until: 0,
        parent_jid: None,
        is_parent: false,
        from_history: false,
    }
}

fn text_messages(chat_jid: &str, count: usize) -> Vec<(backend::LiveMessage, i64)> {
    (0..count)
        .map(|i| {
            (
                backend::LiveMessage::text(
                    format!("m{i}"),
                    chat_jid,
                    Some("Sender".to_owned()),
                    format!("archived message {i}"),
                    1_700_000_000 + i64::try_from(i).unwrap_or(0) * 60,
                    false,
                ),
                0,
            )
        })
        .collect()
}

/// A snapshot of two chats, the second larger than one
/// slice's cap, so the apply provably needs several slices.
fn snapshot(big_count: usize) -> ArchiveLoad {
    ArchiveLoad {
        store: store::Store::open_in_memory().unwrap(),
        avatars: Vec::new(),
        chats: vec![
            live_chat(CHAT_JID, backend::LiveChatKind::Dm, "Sender", 1_700_000_000),
            live_chat(BIG_CHAT_JID, backend::LiveChatKind::Group, "Group chat", 1_700_000_100),
        ],
        messages: vec![
            text_messages(CHAT_JID, SMALL_COUNT),
            text_messages(BIG_CHAT_JID, big_count),
        ],
        call_records: Vec::new(),
        problems: Vec::new(),
    }
}

/// An app whose pending load channel will deliver `load`
/// on the next poll, on the logout harness's live app.
fn app_with_snapshot(
    load: ArchiveLoad,
) -> (App, egui::Context, std::sync::mpsc::Receiver<BackendCommand>) {
    let (mut app, _tx, ctx, cmd_rx) = live_app();
    let (load_tx, load_rx) = std::sync::mpsc::channel::<ArchiveLoad>();
    app.session.archive_load = Some(PendingArchiveLoad {
        rx: load_rx,
        gen: app.session.archive_load_gen,
        started: std::time::Instant::now(),
    });
    load_tx.send(load).unwrap();
    (app, ctx, cmd_rx)
}

/// Drives the staged apply to completion through the poll,
/// one slice per call, and returns how many slices it took.
fn drive_apply(app: &mut App) -> usize {
    let mut slices = 0;
    while app.session.live.as_ref().is_some_and(|session| session.pending_archive.is_some()) {
        app.poll_archive_load();
        slices += 1;
        assert!(slices < 1_000, "the staged apply did not terminate");
    }
    slices
}

#[test]
fn stage_zero_installs_the_list_while_messages_are_staged() {
    let big_count = ARCHIVE_SLICE_MESSAGE_CAP + 10;
    let (mut app, _ctx, _cmd_rx) = app_with_snapshot(snapshot(big_count));
    app.poll_archive_load();
    let session = app.session.live.as_ref().unwrap();
    assert!(session.pending_archive.is_some(), "the messages wait in the staging");
    assert!(session.store.is_some(), "the store is installed at stage 0");
    assert!(session.messages.is_empty(), "no chat is seeded yet");
    assert_eq!(app.chatlist.chats.len(), 2, "the chat list is usable from stage 0");
    assert!(app.session.archive_load.is_some(), "the formal load holds events while staging");
}

#[test]
fn staged_apply_matches_the_retention_window_end_state() {
    let big_count = ARCHIVE_SLICE_MESSAGE_CAP + 10;
    let (mut app, _ctx, _cmd_rx) = app_with_snapshot(snapshot(big_count));
    app.poll_archive_load();
    drive_apply(&mut app);
    assert!(app.session.archive_load.is_none(), "the formal load closed at the finish");
    let session = app.session.live.as_mut().unwrap();
    let small_id = jid_id(CHAT_JID);
    let big_id = jid_id(BIG_CHAT_JID);
    assert_eq!(session.messages[&small_id].len(), SMALL_COUNT);
    // The seed applies the background retention tier:
    // an over-window chat seeds only its
    // newest rows; the rest stay in the archive and page
    // back on demand.
    let big_rows = &session.messages[&big_id];
    assert_eq!(big_rows.len(), MIRROR_RETENTION_BACKGROUND, "the big chat seeds its window");
    assert_eq!(
        big_rows.first().unwrap().1.body,
        format!("archived message {}", big_count - MIRROR_RETENTION_BACKGROUND),
        "the window starts at the oldest retained message"
    );
    assert_eq!(big_rows.last().unwrap().1.body, format!("archived message {}", big_count - 1));
    assert!(session.msg_index_complete.contains(&small_id), "the small chat's index is complete");
    assert!(session.msg_index_complete.contains(&big_id), "the big chat's index is complete");
    let last_big = message_id(BIG_CHAT_JID, &format!("m{}", big_count - 1));
    assert_eq!(
        session.message_position(big_id, last_big),
        Some(MIRROR_RETENTION_BACKGROUND - 1),
        "the last row sits at the window's last position"
    );
    assert_eq!(app.chatlist.selected_chat, small_id, "the finish selects the first chat");
    assert_eq!(app.conversation.conversation.len(), SMALL_COUNT, "the open conversation is synced");
}

/// The wholesale replace at stage 0 is safe only because
/// the roster it replaces is the empty one `start_live`
/// cleared (event application is held for the whole load,
/// so nothing can file a chat into it first). The window
/// where the roster IS populated while the apply is still
/// running is the staging itself: the list is usable from
/// stage 0, so a roster field mutation made between slices
/// (the writes the roster actions perform) must survive
/// the finish, not be overwritten by a later slice.
#[test]
fn roster_mutation_during_staging_survives_the_finish() {
    let big_count = ARCHIVE_SLICE_MESSAGE_CAP + 10;
    let (mut app, _ctx, _cmd_rx) = app_with_snapshot(snapshot(big_count));
    app.poll_archive_load();
    assert!(
        app.session.live.as_ref().is_some_and(|s| s.pending_archive.is_some()),
        "the apply is still staging after stage 0"
    );
    let small_id = jid_id(CHAT_JID);
    let big_id = jid_id(BIG_CHAT_JID);
    for chat in &mut app.chatlist.chats {
        if chat.id == small_id {
            chat.unread = 7;
        }
        if chat.id == big_id {
            chat.pinned = true;
        }
    }
    drive_apply(&mut app);
    let small = app.chatlist.chats.iter().find(|c| c.id == small_id).expect("small chat listed");
    assert_eq!(small.unread, 7, "a mid-staging roster write survives the finish");
    let big = app.chatlist.chats.iter().find(|c| c.id == big_id).expect("big chat listed");
    assert!(big.pinned, "a mid-staging roster write survives the finish");
}

/// M-1: the archive-side expiry pass runs when the
/// staged apply finishes, so a restart purges a row whose
/// timer ran out while the app was away, with no sync
/// event involved. The construction strands three starred
/// disappearing messages outside the seed window (the chat
/// holds 300 rows; the window keeps the newest 250): one
/// expired and unkept, one expired but kept, one still
/// within its timer. Only the first may go.
#[test]
fn finish_purges_stranded_expired_rows_from_the_archive() {
    let store = store::Store::open_in_memory().unwrap();
    store
        .upsert_chat(&live_chat(
            BIG_CHAT_JID,
            backend::LiveChatKind::Group,
            "Group chat",
            1_700_000_100,
        ))
        .unwrap();
    let mut rows: Vec<(backend::LiveMessage, i64)> = Vec::new();
    let mut expired = backend::LiveMessage::text(
        "m0",
        BIG_CHAT_JID,
        Some("Sender".to_owned()),
        "expired stranded secret",
        1_700_000_000,
        false,
    );
    expired.expires_at = 1_700_000_500;
    rows.push((expired, store::FLAG_STARRED));
    let mut kept = backend::LiveMessage::text(
        "m1",
        BIG_CHAT_JID,
        Some("Sender".to_owned()),
        "kept stranded secret",
        1_700_000_060,
        false,
    );
    kept.expires_at = 1_700_000_500;
    rows.push((kept, store::FLAG_STARRED | store::FLAG_KEPT));
    let mut fresh = backend::LiveMessage::text(
        "m2",
        BIG_CHAT_JID,
        Some("Sender".to_owned()),
        "fresh stranded secret",
        1_700_000_120,
        false,
    );
    fresh.expires_at = 4_000_000_000;
    rows.push((fresh, store::FLAG_STARRED));
    for i in 3..300usize {
        rows.push((
            backend::LiveMessage::text(
                format!("m{i}"),
                BIG_CHAT_JID,
                Some("Sender".to_owned()),
                format!("archived message {i}"),
                1_700_000_180 + i64::try_from(i).unwrap_or(0) * 60,
                false,
            ),
            0,
        ));
    }
    for (msg, flags) in &rows {
        store.upsert_message(msg, *flags).unwrap();
    }
    let load = load_archive_snapshot(store);
    let (mut app, _ctx, _cmd_rx) = app_with_snapshot(load);
    app.poll_archive_load();
    drive_apply(&mut app);

    {
        let session = app.session.live.as_ref().unwrap();
        let store = session.store.as_ref().unwrap();
        let archived = store.messages(BIG_CHAT_JID).unwrap();
        assert_eq!(archived.len(), 299, "exactly the one due row was purged");
        assert!(
            archived.iter().all(|(m, _)| m.id != "m0"),
            "the expired unkept row is gone from the archive"
        );
        assert!(archived.iter().any(|(m, _)| m.id == "m1"), "the kept row survives its timer");
        assert!(archived.iter().any(|(m, _)| m.id == "m2"), "the unexpired row survives");
        assert!(
            store.search_messages("expired stranded secret", 10).unwrap().is_empty(),
            "search no longer finds the purged body"
        );
        assert!(
            session.archive_starred_generation > 0,
            "the purge moved the archive starred generation"
        );
        // The mirror seeded only the window, so none of
        // the three stranded rows is in it: the panel
        // assertions below read the archive alone.
        let big_id = jid_id(BIG_CHAT_JID);
        assert_eq!(session.messages[&big_id].len(), MIRROR_RETENTION_BACKGROUND);
    }
    let memo = app.starred_view();
    let panel_ids: Vec<u64> = memo.entries.iter().map(|(_, _, m)| m.id).collect();
    assert!(
        !panel_ids.contains(&message_id(BIG_CHAT_JID, "m0")),
        "the rebuilt panel drops the purged row"
    );
    assert!(
        panel_ids.contains(&message_id(BIG_CHAT_JID, "m1")),
        "the rebuilt panel keeps the kept star"
    );
    assert!(
        panel_ids.contains(&message_id(BIG_CHAT_JID, "m2")),
        "the rebuilt panel keeps the fresh star"
    );
}

/// Seeds a saved download and a cached playback file for
/// one message in the real data dir, under the stem the
/// removal helpers match, and returns their paths. Any
/// leftover from an earlier run is removed first.
fn seed_media_files(chat_jid: &str, message_id: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let data_dir = backend::data_dir();
    backend::remove_download_for_message(&data_dir, chat_jid, message_id);
    let stem = backend::downloaded_media_stem(chat_jid, message_id);
    let download = data_dir.join("downloads").join(format!("{stem}.bin"));
    let cache = data_dir.join("video-cache").join(format!("{stem}.mp4"));
    std::fs::create_dir_all(download.parent().expect("the downloads dir")).unwrap();
    std::fs::create_dir_all(cache.parent().expect("the cache dir")).unwrap();
    std::fs::write(&download, b"media").unwrap();
    std::fs::write(&cache, b"media").unwrap();
    (download, cache)
}

/// At the seed-completion site, the
/// finish pass purges a stranded expired row from the
/// archive, and the row's saved download and cached
/// playback file go with it. The
/// kept and unexpired stranded rows keep their files.
#[test]
fn finish_removes_stranded_expired_rows_media_files() {
    // Hermetic home, held for the whole test: the seeded
    // media files land under data_dir() and the finish pass
    // removes them through data_dir() again, so a parallel
    // fixture repinning the override between the two would
    // strand the seeded files and fail the removal assert.
    let mut guard = backend::acquire_data_dir_lock();
    let home = std::env::temp_dir()
        .join(format!("whatNext-archive-apply-test-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::create_dir_all(&home);
    guard.set_home(home.clone());
    backend::set_data_dir_override(Some(home));
    let store = store::Store::open_in_memory().unwrap();
    store
        .upsert_chat(&live_chat(
            BIG_CHAT_JID,
            backend::LiveChatKind::Group,
            "Group chat",
            1_700_000_100,
        ))
        .unwrap();
    let mut rows: Vec<(backend::LiveMessage, i64)> = Vec::new();
    let mut expired = backend::LiveMessage::text(
        "d0",
        BIG_CHAT_JID,
        Some("Sender".to_owned()),
        "expired stranded secret",
        1_700_000_000,
        false,
    );
    expired.expires_at = 1_700_000_500;
    rows.push((expired, store::FLAG_STARRED));
    let mut kept = backend::LiveMessage::text(
        "d1",
        BIG_CHAT_JID,
        Some("Sender".to_owned()),
        "kept stranded secret",
        1_700_000_060,
        false,
    );
    kept.expires_at = 1_700_000_500;
    rows.push((kept, store::FLAG_STARRED | store::FLAG_KEPT));
    let mut fresh = backend::LiveMessage::text(
        "d2",
        BIG_CHAT_JID,
        Some("Sender".to_owned()),
        "fresh stranded secret",
        1_700_000_120,
        false,
    );
    fresh.expires_at = 4_000_000_000;
    rows.push((fresh, store::FLAG_STARRED));
    for i in 3..300usize {
        rows.push((
            backend::LiveMessage::text(
                format!("m{i}"),
                BIG_CHAT_JID,
                Some("Sender".to_owned()),
                format!("archived message {i}"),
                1_700_000_180 + i64::try_from(i).unwrap_or(0) * 60,
                false,
            ),
            0,
        ));
    }
    for (msg, flags) in &rows {
        store.upsert_message(msg, *flags).unwrap();
    }
    let (d0_download, d0_cache) = seed_media_files(BIG_CHAT_JID, "d0");
    let (d1_download, d1_cache) = seed_media_files(BIG_CHAT_JID, "d1");
    let (d2_download, d2_cache) = seed_media_files(BIG_CHAT_JID, "d2");
    let load = load_archive_snapshot(store);
    let (mut app, _ctx, _cmd_rx) = app_with_snapshot(load);
    app.poll_archive_load();
    drive_apply(&mut app);

    assert!(!d0_download.exists(), "the purged row's saved download is removed");
    assert!(!d0_cache.exists(), "the purged row's cached playback file is removed");
    assert!(d1_download.exists() && d1_cache.exists(), "the kept row's files survive");
    assert!(d2_download.exists() && d2_cache.exists(), "the unexpired row's files survive");
    let session = app.session.live.as_ref().unwrap();
    let store = session.store.as_ref().unwrap();
    assert_eq!(store.messages(BIG_CHAT_JID).unwrap().len(), 299, "the due row was purged");
    // Leave no seeded files behind for other tests.
    backend::remove_download_for_message(&backend::data_dir(), BIG_CHAT_JID, "d1");
    backend::remove_download_for_message(&backend::data_dir(), BIG_CHAT_JID, "d2");
}

#[test]
fn staged_apply_spreads_over_slices_when_the_seed_exceeds_the_cap() {
    // Three chats of 300 archived rows each: every chat
    // seeds its 250-row window, so the seed totals 750
    // against the per-slice cap of 512 and the apply needs
    // at least two slices by the slice arithmetic alone,
    // whatever the wall clock does.
    let jids = [CHAT_JID, BIG_CHAT_JID, "120363000000002@g.us"];
    let load = ArchiveLoad {
        store: store::Store::open_in_memory().unwrap(),
        avatars: Vec::new(),
        chats: jids
            .iter()
            .enumerate()
            .map(|(i, jid)| {
                live_chat(
                    jid,
                    backend::LiveChatKind::Group,
                    "Group chat",
                    1_700_000_000 + i64::try_from(i).unwrap_or(0),
                )
            })
            .collect(),
        messages: jids.iter().map(|jid| text_messages(jid, 300)).collect(),
        call_records: Vec::new(),
        problems: Vec::new(),
    };
    let (mut app, _ctx, _cmd_rx) = app_with_snapshot(load);
    app.poll_archive_load();
    let slices = drive_apply(&mut app);
    assert!(slices >= 2, "an over-cap seed takes several slices, took {slices}");
    let session = app.session.live.as_ref().unwrap();
    for jid in jids {
        assert_eq!(
            session.messages[&jid_id(jid)].len(),
            MIRROR_RETENTION_BACKGROUND,
            "each chat seeds its window"
        );
    }
}

#[test]
fn queued_events_apply_only_after_the_snapshot_is_fully_installed() {
    let big_count = ARCHIVE_SLICE_MESSAGE_CAP + 10;
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let (load_tx, load_rx) = std::sync::mpsc::channel::<ArchiveLoad>();
    app.session.archive_load = Some(PendingArchiveLoad {
        rx: load_rx,
        gen: app.session.archive_load_gen,
        started: std::time::Instant::now(),
    });
    load_tx.send(snapshot(big_count)).unwrap();
    tx.send(BackendEvent::ChatUpsert(live_chat(
        EVENT_CHAT_JID,
        backend::LiveChatKind::Dm,
        "Queued",
        1_700_000_200,
    )))
    .unwrap();
    // The snapshot lands and the staging runs slice by
    // slice; for as long as any of it is outstanding, the
    // queued event must not apply.
    for _ in 0..1_000 {
        app.poll_backend(&ctx);
        let staging =
            app.session.live.as_ref().is_some_and(|session| session.pending_archive.is_some());
        if !staging {
            break;
        }
        assert!(
            !app.chatlist.chats.iter().any(|chat| chat.id == jid_id(EVENT_CHAT_JID)),
            "the queued event applied before the snapshot was fully installed"
        );
    }
    assert!(
        app.session.live.as_ref().is_some_and(|session| session.pending_archive.is_none()),
        "the staged apply finished"
    );
    // With the snapshot installed, the held event applies,
    // in order, on a following poll.
    for _ in 0..512 {
        app.poll_backend(&ctx);
        if app.chatlist.chats.iter().any(|chat| chat.id == jid_id(EVENT_CHAT_JID)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(
        app.chatlist.chats.iter().any(|chat| chat.id == jid_id(EVENT_CHAT_JID)),
        "the queued event applied once the staging finished"
    );
}

/// Audit C-8: every other section of the archive snapshot
/// records a load failure in the snapshot's problems list;
/// a failed call-history read must do the same instead of
/// silently yielding an empty history.
#[test]
fn snapshot_records_a_call_history_load_failure_in_its_problems() {
    let store = store::Store::open_in_memory().unwrap();
    store
        .record_call(&backend::CallRecord {
            id: 0,
            call_id: "call-1".to_owned(),
            chat_jid: CHAT_JID.to_owned(),
            video: false,
            outgoing: false,
            missed: true,
            duration_secs: 0,
            started_at: 1_700_000_000,
        })
        .unwrap();
    store.test_support_execute("DROP TABLE calls").unwrap();
    assert!(store.call_history().is_err(), "control: the call history read really fails");
    let load = load_archive_snapshot(store);
    assert!(load.call_records.is_empty(), "a failed read still yields an empty history");
    assert!(
        load.problems.iter().any(|problem| problem.contains("call history")),
        "the failure is recorded in the snapshot problems, got: {:?}",
        load.problems
    );
}

#[test]
pub(super) fn a_logout_on_a_dead_channel_leaves_the_session_untouched() {
    let (mut app, _tx, _ctx, cmd_rx) = live_app();
    assert!(app.can_log_out(), "control: the linked session can log out");
    drop(cmd_rx);
    app.log_out();
    assert!(app.can_log_out(), "a logout that never left can be re-issued");
    assert!(
        matches!(app.session.live.as_ref().unwrap().status, LinkStatus::Linked),
        "the session stays linked when the disconnect never left"
    );
}

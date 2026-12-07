//! Session isolation tests: a logout ends the archive, so the
//! next session starts empty (RIF-245). The repro is at the
//! session/store level with local sessions: a seeded file-backed
//! archive, logout through the real end-of-run path, then a fresh
//! `start_live` on the same data home. No live pairing is involved.

use super::logout_tests::{drain_all, live_app, sent_commands};
use super::*;
use crate::state::App;

const CHAT_JID: &str = "6281234567890@s.whatsapp.net";

/// The key the seeded archive is encrypted under, hex-encoded
/// into the `db.key` file the app's key loader reads first, so
/// the seeded archive opens under exactly the key the app uses.
const SEED_KEY: [u8; 32] = [7u8; 32];

static TEST_HOME_COUNTER: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// A harness app against a throwaway data home holding a seeded
/// file-backed archive: one DM chat with one message from the
/// ended account. The data-dir lock is held for the whole test
/// (the returned guard keeps it until the test ends), so no
/// other fixture can retarget the process-wide override
/// mid-test. Returns the app, the event sender, the egui
/// context, the command receiver, and the temp home.
fn seeded_app() -> (
    App,
    std::sync::mpsc::Sender<BackendEvent>,
    egui::Context,
    std::sync::mpsc::Receiver<BackendCommand>,
    std::path::PathBuf,
    backend::DataDirGuard,
) {
    let mut guard = backend::acquire_data_dir_lock();
    let home = std::env::temp_dir().join(format!(
        "whatNext-session-isolation-test-home-{}-{}",
        std::process::id(),
        TEST_HOME_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).expect("data home");
    // The key file the app loader reads: 64 lowercase hex chars.
    let hex: String = SEED_KEY.iter().map(|b| format!("{b:02x}")).collect();
    std::fs::write(home.join("db.key"), hex).unwrap();
    // The ended account's archive: one chat, one message.
    let store = store::Store::open(&home.join("archive.db"), &SEED_KEY).unwrap();
    store
        .upsert_chat(&backend::LiveChat {
            jid: CHAT_JID.to_owned(),
            title: "Sender".to_owned(),
            kind: backend::LiveChatKind::Dm,
            preview: "hello from the old account".to_owned(),
            preview_sender: None,
            timestamp: 1_700_000_000,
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
            from_history: true,
        })
        .unwrap();
    store
        .upsert_message(
            &backend::LiveMessage::text(
                "seed-1",
                CHAT_JID,
                Some("Sender".to_owned()),
                "hello from the old account".to_owned(),
                1_700_000_000,
                false,
            ),
            0,
        )
        .unwrap();
    drop(store);
    guard.set_home(home.clone());
    backend::set_data_dir_override(Some(home.clone()));
    // The startup session's own archive load is settled and
    // discarded by the harness, as in live_app: the seeded
    // history below is installed through the production
    // begin/advance/finish path instead, on the harness
    // session, so the test controls exactly what session A
    // holds.
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let store = store::Store::open(&home.join("archive.db"), &SEED_KEY).unwrap();
    let load = super::load_archive_snapshot(store);
    app.begin_archive_apply(load);
    drain_all(&mut app, &ctx);
    (app, tx, ctx, cmd_rx, home, guard)
}

/// Logout ends the archive: the file (and its sidecars) are
/// gone, the in-memory blocked set is cleared, and the next
/// session on the same data home starts empty instead of
/// reloading the unlinked account's history.
#[test]
fn session_starts_empty_after_logout() {
    let (mut app, tx, ctx, cmd_rx, home, _guard) = seeded_app();
    let chat_id = jid_id(CHAT_JID);
    assert!(
        app.chatlist.chats.iter().any(|c| c.id == chat_id),
        "session A holds the seeded chat before logout"
    );
    assert_eq!(
        app.session
            .live
            .as_ref()
            .unwrap()
            .store
            .as_ref()
            .unwrap()
            .chats()
            .unwrap()
            .len(),
        1,
        "session A's store holds the seeded chat"
    );
    // The previous account's block list is the secondary leak:
    // it must not survive into the next session either.
    app.session.blocked_chats.insert(chat_id);
    // The real end-of-run semantics, not the fake shortcut: the
    // deregistration test flips the same flag for the same
    // reason.
    app.session.live.as_mut().unwrap().fake = false;
    // The seeded chat is selected by the archive apply, so the
    // presence watch subscribes to it first; that command is
    // unrelated to the logout, which must still send Disconnect
    // exactly once.
    app.log_out();
    let sent = sent_commands(&cmd_rx);
    assert_eq!(
        sent.iter().filter(|c| matches!(c, BackendCommand::Disconnect)).count(),
        1,
        "Disconnect is sent exactly once: {sent:?}"
    );
    tx.send(BackendEvent::LoggedOut).unwrap();
    drop(tx);
    drain_all(&mut app, &ctx);
    assert!(app.session.live.is_none(), "the session is dropped");
    assert!(app.session.logged_out);
    assert_eq!(app.shell.screen, crate::state::Screen::Connect);
    assert!(!home.join("archive.db").exists(), "the archive file is gone at logout");
    assert!(!home.join("archive.db-wal").exists(), "the archive wal sidecar is gone");
    assert!(!home.join("archive.db-shm").exists(), "the archive shm sidecar is gone");
    assert!(app.session.blocked_chats.is_empty(), "the blocked set goes with the session");
    // A fresh link on the same data home: the new session mints
    // a fresh empty archive and loads nothing from the ended
    // account.
    app.start_live(&ctx, true, false);
    drain_all(&mut app, &ctx);
    assert!(app.session.live.is_some(), "the new session started");
    assert!(!app.session.logged_out, "the new session is not marked logged out");
    assert!(
        app.chatlist.chats.is_empty(),
        "the new session starts with no chats, not the old account's: {:?}",
        app.chatlist.chats.iter().map(|c| c.id).collect::<Vec<_>>()
    );
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    assert!(store.chats().unwrap().is_empty(), "the new store holds no chats");
    assert_eq!(
        store.blocked_chats().unwrap(),
        None,
        "the old block list did not migrate into the new archive"
    );
    drop(app);
    let _ = std::fs::remove_dir_all(&home);
}

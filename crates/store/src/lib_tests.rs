//! Tests for the chat archive store, split out of `lib.rs`.

use super::*;
use backend::fake::{scripted_chats, scripted_messages};

pub(crate) fn temp_db_path(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("whatNext-store-test-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("archive.db")
}

pub(crate) fn call_record(call_id: &str, started_at: i64) -> backend::CallRecord {
    backend::CallRecord {
        id: 0,
        call_id: call_id.to_owned(),
        chat_jid: "12025550111@s.whatsapp.net".to_owned(),
        video: false,
        outgoing: false,
        missed: true,
        duration_secs: 0,
        started_at,
    }
}

/// A malformed label row fails the labels query alone:
/// the association queries read strings only and keep
/// working. This independence is why the app's load
/// prune must never run against a failed labels load.
#[test]
fn a_malformed_label_row_fails_only_the_labels_query() {
    let store = Store::open_in_memory().unwrap();
    store
        .conn
        .execute(
            "INSERT INTO labels (id, name, color, predefined_id)
             VALUES ('bad', 'Bad', 'red', NULL)",
            [],
        )
        .unwrap();
    store.set_chat_label("bad", "123@s.whatsapp.net", true).unwrap();
    assert!(store.labels().is_err(), "the typed read rejects the text color");
    assert_eq!(store.chat_labels().unwrap().len(), 1, "the associations still read");
}

/// The store's page cache is the deliberate 64 MiB bound
/// init sets, not the library default.
#[test]
fn page_cache_is_the_deliberate_bound() {
    let store = Store::open_in_memory().unwrap();
    let cache_size: i64 =
        store.conn.query_row("PRAGMA cache_size", [], |row| row.get(0)).unwrap();
    assert_eq!(cache_size, -65536, "the cache bound is the chosen 64 MiB");
}

/// WAL connections run with synchronous = NORMAL (1), the
/// setting init chooses, not the WAL default FULL (2).
#[test]
fn synchronous_is_normal_under_wal() {
    let store = Store::open_in_memory().unwrap();
    let synchronous: i64 =
        store.conn.query_row("PRAGMA synchronous", [], |row| row.get(0)).unwrap();
    assert_eq!(synchronous, 1, "synchronous is the chosen NORMAL");
}

/// The call history round-trips every field and reads back
/// newest first, the order the Calls panel renders.
#[test]
fn call_history_round_trips_newest_first() {
    let store = Store::open_in_memory().unwrap();
    let mut connected = call_record("call-old", 1_700_000_000);
    connected.missed = false;
    connected.outgoing = true;
    connected.video = true;
    connected.duration_secs = 125;
    store.record_call(&connected).unwrap();
    store.record_call(&call_record("call-new", 1_700_003_600)).unwrap();
    let history = store.call_history().unwrap();
    assert_eq!(history.len(), 2);
    let newest = &history[0];
    assert_eq!(newest.call_id, "call-new");
    assert!(newest.missed && !newest.outgoing && !newest.video);
    assert_ne!(newest.id, 0, "read-back records carry their row id");
    let oldest = &history[1];
    assert_eq!(oldest.call_id, "call-old");
    assert_eq!(oldest.chat_jid, "12025550111@s.whatsapp.net");
    assert!(oldest.video && oldest.outgoing && !oldest.missed);
    assert_eq!(oldest.duration_secs, 125);
    assert_eq!(oldest.started_at, 1_700_000_000);
}

/// A call reported twice (its end event and a missed-call
/// event) is stored once, under the first record.
#[test]
fn record_call_keeps_only_the_first_record_of_a_call() {
    let store = Store::open_in_memory().unwrap();
    let first = store.record_call(&call_record("call-1", 1_700_000_000)).unwrap();
    assert!(first.is_some(), "the first record is stored");
    let mut duplicate = call_record("call-1", 1_700_000_000);
    duplicate.missed = false;
    duplicate.duration_secs = 30;
    let second = store.record_call(&duplicate).unwrap();
    assert!(second.is_none(), "the duplicate is ignored");
    let history = store.call_history().unwrap();
    assert_eq!(history.len(), 1);
    assert!(history[0].missed, "the first record wins");
}

/// The history is durable: records written by one open are
/// read back by the next, so the Calls panel survives an app
/// restart.
#[test]
fn call_history_survives_a_reopen() {
    let path = temp_db_path("calls");
    let _ = std::fs::remove_file(&path);
    let key = [7u8; 32];
    {
        let store = Store::open(&path, &key).unwrap();
        store.record_call(&call_record("call-1", 1_700_000_000)).unwrap();
    }
    let store = Store::open(&path, &key).unwrap();
    let history = store.call_history().unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].call_id, "call-1");
    let _ = std::fs::remove_file(&path);
}

/// Favorites round-trip through their dedicated
/// accessors, and a chat-list sync (which writes rows
/// through `upsert_chat`, the only chat write the sync
/// paths have) cannot wipe a flag: the favorite column is
/// not part of that write, by construction.
#[test]
fn chat_favorites_round_trip_and_survive_chat_upserts() {
    let store = Store::open_in_memory().unwrap();
    let chats = scripted_chats();
    for chat in &chats {
        store.upsert_chat(chat).unwrap();
    }
    assert!(store.chat_favorites().unwrap().is_empty(), "nothing is a favorite by default");

    store.set_chat_favorite(&chats[0].jid, true).unwrap();
    store.set_chat_favorite(&chats[2].jid, true).unwrap();
    // JID order, not insertion order.
    let mut expected = vec![chats[0].jid.clone(), chats[2].jid.clone()];
    expected.sort();
    assert_eq!(store.chat_favorites().unwrap(), expected);

    // A re-sync rewrites every chat row (new previews, new
    // timestamps); the favorites must come through intact.
    for chat in &chats {
        let mut resynced = chat.clone();
        resynced.preview = "a newer preview".to_owned();
        resynced.timestamp += 60;
        store.upsert_chat(&resynced).unwrap();
    }
    assert_eq!(store.chat_favorites().unwrap(), expected, "a sync must not wipe favorites");

    store.set_chat_favorite(&chats[0].jid, false).unwrap();
    assert_eq!(store.chat_favorites().unwrap(), vec![chats[2].jid.clone()]);

    // A JID the archive does not hold cannot become a
    // favorite, and setting one is not an error.
    store.set_chat_favorite("0@s.whatsapp.net", true).unwrap();
    assert_eq!(store.chat_favorites().unwrap(), vec![chats[2].jid.clone()]);
}

/// The flags are durable state, not session
/// state: they read back after the archive is closed and
/// reopened.
#[test]
fn chat_favorites_survive_a_reopen() {
    let path = temp_db_path("favorites");
    let _ = std::fs::remove_file(&path);
    let key = [7u8; 32];
    let jid = scripted_chats()[1].jid.clone();
    {
        let store = Store::open(&path, &key).unwrap();
        store.upsert_chat(&scripted_chats()[1]).unwrap();
        store.set_chat_favorite(&jid, true).unwrap();
    }
    let store = Store::open(&path, &key).unwrap();
    assert_eq!(store.chat_favorites().unwrap(), vec![jid]);
    let _ = std::fs::remove_file(&path);
}

/// An archive written by the previous build
/// (schema v9: every current table, no favorite column)
/// migrates to v10 with its rows intact and no favorites,
/// and the migrated archive takes flags.
#[test]
fn migration_from_v9_adds_an_unset_favorite_column() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE chats (
            jid TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            kind TEXT NOT NULL,
            preview TEXT NOT NULL DEFAULT '',
            preview_sender TEXT,
            timestamp INTEGER NOT NULL DEFAULT 0,
            unread INTEGER NOT NULL DEFAULT 0,
            archived INTEGER NOT NULL DEFAULT 0,
            pinned INTEGER NOT NULL DEFAULT 0,
            ephemeral_secs INTEGER NOT NULL DEFAULT 0,
            muted INTEGER NOT NULL DEFAULT 0,
            mute_until INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE messages (
            chat_jid TEXT NOT NULL,
            id TEXT NOT NULL,
            sender TEXT,
            body TEXT NOT NULL,
            timestamp INTEGER NOT NULL,
            from_me INTEGER NOT NULL DEFAULT 0,
            data TEXT,
            flags INTEGER NOT NULL DEFAULT 0,
            expires_at INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (chat_jid, id)
        );
        CREATE TABLE store_meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE calls (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            call_id TEXT NOT NULL UNIQUE,
            chat_jid TEXT NOT NULL,
            video INTEGER NOT NULL DEFAULT 0,
            outgoing INTEGER NOT NULL DEFAULT 0,
            missed INTEGER NOT NULL DEFAULT 0,
            duration_secs INTEGER NOT NULL DEFAULT 0,
            started_at INTEGER NOT NULL DEFAULT 0
        );
        INSERT INTO chats (jid, title, kind) VALUES ('123@s.whatsapp.net', 'Ana', 'dm');
        PRAGMA user_version = 9;",
    )
    .unwrap();
    let store = Store {
        conn,
        write_commits: std::sync::atomic::AtomicU64::new(0),
        revision: std::sync::atomic::AtomicU64::new(0),
    };
    store.migrate().unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    assert!(store.chat_favorites().unwrap().is_empty(), "existing chats start unfavorited");
    let chats = store.chats().unwrap();
    assert_eq!(chats.len(), 1, "the v9 row survived the migration");
    assert_eq!(chats[0].title, "Ana");
    store.set_chat_favorite("123@s.whatsapp.net", true).unwrap();
    assert_eq!(store.chat_favorites().unwrap(), vec!["123@s.whatsapp.net".to_owned()]);
}

#[test]
fn encrypted_archive_opens_only_with_its_key() {
    let path = temp_db_path("encrypted");
    let key = [7u8; 32];
    {
        let store = Store::open(&path, &key).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    }
    // The file on disk is not a plaintext SQLite database.
    let bytes = std::fs::read(&path).unwrap();
    assert!(!bytes.starts_with(b"SQLite format 3\0"));
    // The right key reopens it; a wrong key is refused.
    assert!(Store::open(&path, &key).is_ok());
    assert!(Store::open(&path, &[9u8; 32]).is_err());
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn plaintext_archive_is_converted_on_first_open() {
    let path = temp_db_path("migrate");
    {
        // A legacy plaintext archive with a row of user data.
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE legacy (body TEXT); INSERT INTO legacy VALUES ('hello');",
        )
        .unwrap();
    }
    let key = [3u8; 32];
    let store = Store::open(&path, &key).unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    let bytes = std::fs::read(&path).unwrap();
    assert!(!bytes.starts_with(b"SQLite format 3\0"));
    // The legacy table survived the conversion, readable only
    // through a keyed connection.
    let conn = Connection::open(&path).unwrap();
    apply_key(&conn, &key).unwrap();
    let body: String = conn.query_row("SELECT body FROM legacy", [], |row| row.get(0)).unwrap();
    assert_eq!(body, "hello");
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn migration_reaches_current_version_and_is_idempotent() {
    let store = Store::open_in_memory().unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    store.migrate().unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
}

#[test]
fn migration_converges_when_version_zero_already_has_tables() {
    // A pre-versioning archive: the v1 tables exist but
    // user_version was never stamped, so it reads 0. The
    // ladder must not die on "table already exists"; it adds
    // the missing columns and reaches the current version.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE chats (
            jid TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            kind TEXT NOT NULL,
            preview TEXT NOT NULL DEFAULT '',
            preview_sender TEXT,
            timestamp INTEGER NOT NULL DEFAULT 0,
            unread INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE messages (
            chat_jid TEXT NOT NULL,
            id TEXT NOT NULL,
            sender TEXT,
            body TEXT NOT NULL,
            timestamp INTEGER NOT NULL,
            from_me INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (chat_jid, id)
        );
        CREATE INDEX idx_messages_chat_time ON messages (chat_jid, timestamp);
        INSERT INTO chats (jid, title, kind) VALUES ('123@s.whatsapp.net', 'Ana', 'dm');",
    )
    .unwrap();
    let store = Store {
        conn,
        write_commits: std::sync::atomic::AtomicU64::new(0),
        revision: std::sync::atomic::AtomicU64::new(0),
    };
    store.migrate().unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    // The converged schema is fully usable and the row kept.
    store.upsert_chat(&scripted_chats()[0]).unwrap();
    let chats = store.chats().unwrap();
    assert!(chats.iter().any(|c| c.title == "Ana"), "pre-existing row survived: {chats:?}");
    store.migrate().unwrap();
}

#[test]
fn migration_converges_when_a_step_was_already_applied() {
    // Version says 3, but the v4 columns are already present
    // (an interrupted or hand-repaired file): the v4 step
    // must not die on "duplicate column name".
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE chats (
            jid TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            kind TEXT NOT NULL,
            preview TEXT NOT NULL DEFAULT '',
            preview_sender TEXT,
            timestamp INTEGER NOT NULL DEFAULT 0,
            unread INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE messages (
            chat_jid TEXT NOT NULL,
            id TEXT NOT NULL,
            sender TEXT,
            body TEXT NOT NULL,
            timestamp INTEGER NOT NULL,
            from_me INTEGER NOT NULL DEFAULT 0,
            data TEXT,
            flags INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (chat_jid, id)
        );
        ALTER TABLE chats ADD COLUMN archived INTEGER NOT NULL DEFAULT 0;
        ALTER TABLE chats ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
        PRAGMA user_version = 3;",
    )
    .unwrap();
    let store = Store {
        conn,
        write_commits: std::sync::atomic::AtomicU64::new(0),
        revision: std::sync::atomic::AtomicU64::new(0),
    };
    store.migrate().unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    store.upsert_chat(&scripted_chats()[0]).unwrap();
}

#[test]
fn chat_and_message_round_trip() {
    let store = Store::open_in_memory().unwrap();
    for chat in scripted_chats() {
        store.upsert_chat(&chat).unwrap();
    }
    for msg in scripted_messages() {
        store.upsert_message(&msg, 0).unwrap();
    }
    let chats = store.chats().unwrap();
    assert_eq!(chats.len(), 8);
    assert_eq!(chats[0].jid, scripted_chats()[0].jid, "most recent first");
    let msgs: Vec<LiveMessage> = store
        .messages(backend::fake::FAKE_DM_JID)
        .unwrap()
        .into_iter()
        .map(|(m, _)| m)
        .collect();
    assert_eq!(msgs, scripted_messages());
}

/// The forwarding chain count archives with the message,
/// so the "Forwarded many times" label survives a restart;
/// a message that was never forwarded reads back as zero.
#[test]
fn forwarding_score_round_trips() {
    let store = Store::open_in_memory().unwrap();
    let chat = &scripted_chats()[0];
    store.upsert_chat(chat).unwrap();
    let mut forwarded =
        LiveMessage::text("f1", chat.jid.clone(), None, "passed along", 100, false);
    forwarded.forwarded = true;
    forwarded.forwarding_score = 7;
    store.upsert_message(&forwarded, 0).unwrap();
    let plain = LiveMessage::text("f2", chat.jid.clone(), None, "first hand", 200, false);
    store.upsert_message(&plain, 0).unwrap();
    let msgs: Vec<LiveMessage> =
        store.messages(&chat.jid).unwrap().into_iter().map(|(m, _)| m).collect();
    let fwd = msgs.iter().find(|m| m.id == "f1").expect("forwarded message stored");
    assert!(fwd.forwarded);
    assert_eq!(fwd.forwarding_score, 7);
    let plain = msgs.iter().find(|m| m.id == "f2").expect("plain message stored");
    assert!(!plain.forwarded);
    assert_eq!(plain.forwarding_score, 0);
}

#[test]
fn comment_parent_linkage_round_trips() {
    let store = Store::open_in_memory().unwrap();
    let chat = &scripted_chats()[0];
    store.upsert_chat(chat).unwrap();
    let mut comment =
        LiveMessage::text("c1", chat.jid.clone(), None, "under the post", 100, false);
    comment.comment_parent_id = Some("post-1".to_owned());
    store.upsert_message(&comment, 0).unwrap();
    let plain = LiveMessage::text("p1", chat.jid.clone(), None, "the post", 90, false);
    store.upsert_message(&plain, 0).unwrap();
    // A rewrite that states no linkage (a receipt-driven
    // re-upsert of the same comment) must not erase the
    // archived parent.
    let rewrite = LiveMessage::text("c1", chat.jid.clone(), None, "under the post", 100, false);
    store.upsert_message(&rewrite, 0).unwrap();
    let msgs: Vec<LiveMessage> =
        store.messages(&chat.jid).unwrap().into_iter().map(|(m, _)| m).collect();
    let loaded = msgs.iter().find(|m| m.id == "c1").expect("comment stored");
    assert_eq!(loaded.comment_parent_id.as_deref(), Some("post-1"));
    let plain = msgs.iter().find(|m| m.id == "p1").expect("post stored");
    assert_eq!(plain.comment_parent_id, None);
}

#[test]
fn rekey_message_migrates_the_pending_row_to_the_assigned_id() {
    let store = Store::open_in_memory().unwrap();
    let chat = &scripted_chats()[0];
    store.upsert_chat(chat).unwrap();
    let mut pending =
        LiveMessage::text("minted-1", chat.jid.clone(), None, "a comment", 100, true);
    pending.delivery = Some(backend::DeliveryState::Sending);
    pending.comment_parent_id = Some("post-1".to_owned());
    store.upsert_message(&pending, 0).unwrap();
    assert!(store.rekey_message(&chat.jid, "minted-1", "assigned-1").unwrap());
    // The migrated row answers to the assigned ID: the
    // confirmation's delivery write now lands on it.
    assert!(store
        .set_message_delivery(&chat.jid, "assigned-1", backend::DeliveryState::Sent)
        .unwrap());
    let msgs: Vec<LiveMessage> =
        store.messages(&chat.jid).unwrap().into_iter().map(|(m, _)| m).collect();
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].id, "assigned-1");
    assert_eq!(msgs[0].delivery, Some(backend::DeliveryState::Sent));
    assert_eq!(msgs[0].comment_parent_id.as_deref(), Some("post-1"));
    // No row under the old name, and a repeat rekey is a no-op.
    assert!(!store.rekey_message(&chat.jid, "minted-1", "assigned-1").unwrap());
}

#[test]
fn rekey_message_advances_the_content_revision_only_when_it_changes_a_row() {
    let store = Store::open_in_memory().unwrap();
    let chat = &scripted_chats()[0];
    store.upsert_chat(chat).unwrap();
    let pending = LiveMessage::text("minted-1", chat.jid.clone(), None, "a comment", 100, true);
    store.upsert_message(&pending, 0).unwrap();
    let before = store.revision();
    assert!(store.rekey_message(&chat.jid, "minted-1", "assigned-1").unwrap());
    assert_eq!(store.revision(), before + 1, "a successful rekey is a content change");
    // No-ops (missing source, identical IDs) advance nothing.
    assert!(!store.rekey_message(&chat.jid, "minted-1", "assigned-1").unwrap());
    assert!(!store.rekey_message(&chat.jid, "assigned-1", "assigned-1").unwrap());
    assert_eq!(store.revision(), before + 1);
}

#[test]
fn rekey_message_drops_the_minted_row_when_the_assigned_row_exists() {
    let store = Store::open_in_memory().unwrap();
    let chat = &scripted_chats()[0];
    store.upsert_chat(chat).unwrap();
    let mut pending =
        LiveMessage::text("minted-1", chat.jid.clone(), None, "a comment", 100, true);
    pending.delivery = Some(backend::DeliveryState::Sending);
    store.upsert_message(&pending, 0).unwrap();
    let confirmed =
        LiveMessage::text("assigned-1", chat.jid.clone(), None, "a comment", 100, true);
    store.upsert_message(&confirmed, 0).unwrap();
    assert!(store.rekey_message(&chat.jid, "minted-1", "assigned-1").unwrap());
    let msgs: Vec<LiveMessage> =
        store.messages(&chat.jid).unwrap().into_iter().map(|(m, _)| m).collect();
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].id, "assigned-1");
}

/// When the confirmed row already exists, the minted
/// row is dropped, but a star or pin the user set on
/// the pending send was written under the minted ID:
/// the flags must land on the confirmed row, or the
/// user's mark silently vanishes at confirmation
/// (CodeRabbit #127).
#[test]
fn rekey_message_carries_the_pending_rows_flags_to_the_confirmed_row() {
    let store = Store::open_in_memory().unwrap();
    let chat = &scripted_chats()[0];
    store.upsert_chat(chat).unwrap();
    let mut pending =
        LiveMessage::text("minted-1", chat.jid.clone(), None, "a comment", 100, true);
    pending.delivery = Some(backend::DeliveryState::Sending);
    store.upsert_message(&pending, FLAG_STARRED | FLAG_PINNED_MESSAGE).unwrap();
    let confirmed =
        LiveMessage::text("assigned-1", chat.jid.clone(), None, "a comment", 100, true);
    store.upsert_message(&confirmed, 0).unwrap();
    assert!(store.rekey_message(&chat.jid, "minted-1", "assigned-1").unwrap());
    assert_eq!(
        store.message_flags(&chat.jid, "assigned-1").unwrap(),
        FLAG_STARRED | FLAG_PINNED_MESSAGE,
        "the pending row's star and pin survive the drop"
    );
    let msgs: Vec<LiveMessage> =
        store.messages(&chat.jid).unwrap().into_iter().map(|(m, _)| m).collect();
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].id, "assigned-1");
}

#[test]
fn delivery_state_round_trips_and_never_downgrades() {
    // Delivery is persisted synced state. A
    // Read message reloads as Read, a Sent-only message as
    // Sent, and a later rewrite carrying a lesser state
    // never lowers the archived one.
    let store = Store::open_in_memory().unwrap();
    let chat = &scripted_chats()[0];
    store.upsert_chat(chat).unwrap();
    let mut read_msg = LiveMessage::text("d1", chat.jid.clone(), None, "seen", 100, true);
    read_msg.delivery = Some(backend::DeliveryState::Read);
    store.upsert_message(&read_msg, 0).unwrap();
    let mut sent_msg = LiveMessage::text("d2", chat.jid.clone(), None, "sent", 200, true);
    sent_msg.delivery = Some(backend::DeliveryState::Sent);
    store.upsert_message(&sent_msg, 0).unwrap();
    let loaded = store.messages(&chat.jid).unwrap();
    assert_eq!(loaded[0].0.delivery, Some(backend::DeliveryState::Read));
    assert_eq!(loaded[1].0.delivery, Some(backend::DeliveryState::Sent));
    // A re-upsert with a lesser state keeps Read.
    let mut lesser = read_msg.clone();
    lesser.delivery = Some(backend::DeliveryState::Delivered);
    store.upsert_message(&lesser, 0).unwrap();
    // The receipt path advances monotonically too.
    assert!(store.set_message_delivery(&chat.jid, "d2", backend::DeliveryState::Read).unwrap());
    assert!(!store
        .set_message_delivery(&chat.jid, "d2", backend::DeliveryState::Sent)
        .unwrap());
    let loaded = store.messages(&chat.jid).unwrap();
    assert_eq!(loaded[0].0.delivery, Some(backend::DeliveryState::Read));
    assert_eq!(loaded[1].0.delivery, Some(backend::DeliveryState::Read));
}

#[test]
fn newest_message_skips_a_corrupt_row_to_the_survivor() {
    let store = Store::open_in_memory().unwrap();
    let chat = &scripted_chats()[0];
    store.upsert_chat(chat).unwrap();
    let survivor = LiveMessage::text(
        "survivor",
        chat.jid.clone(),
        Some("A".into()),
        "survivor text",
        100,
        false,
    );
    store.upsert_message(&survivor, 0).unwrap();
    let newest = LiveMessage::text(
        "newest",
        chat.jid.clone(),
        Some("A".into()),
        "newest text",
        200,
        false,
    );
    store.upsert_message(&newest, 0).unwrap();
    store
        .conn
        .execute("UPDATE messages SET data = 'not-json' WHERE id = 'newest'", [])
        .unwrap();
    // The store's own convention (messages_reporting): the
    // corrupt row is skipped and the survivor remains.
    let (rows, skipped) = store.messages_reporting(&chat.jid).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.id, "survivor");
    assert_eq!(skipped, vec!["newest".to_string()]);
    // The preview recompute's reader follows the same
    // convention instead of handing back the sentinel row.
    let newest_read = store.newest_message(&chat.jid).unwrap();
    assert!(
        newest_read
            .as_ref()
            .is_some_and(|(m, _)| m.id == "survivor" && m.body == "survivor text"),
        "newest_message should skip the corrupt row to the survivor, got: {:?}",
        newest_read.map(|(m, _)| (m.id, m.body, m.sender_jid))
    );
}

#[test]
fn local_outbox_states_round_trip_and_transition_exactly() {
    // A pending echo archived at send time
    // reloads as Sending (never as sent), the local setter
    // moves it to Failed and back (the two states share a
    // rank, so only the exact setter can), synced evidence
    // still advances it monotonically, and the local setter
    // never lowers a confirmed row afterwards.
    let store = Store::open_in_memory().unwrap();
    let chat = &scripted_chats()[0];
    store.upsert_chat(chat).unwrap();
    let mut echo = LiveMessage::text("p1", chat.jid.clone(), None, "pending", 100, true);
    echo.delivery = Some(backend::DeliveryState::Sending);
    store.upsert_message(&echo, 0).unwrap();
    let loaded = store.messages(&chat.jid).unwrap();
    assert_eq!(loaded[0].0.delivery, Some(backend::DeliveryState::Sending));
    assert!(store.set_local_delivery(&chat.jid, "p1", backend::DeliveryState::Failed).unwrap());
    let loaded = store.messages(&chat.jid).unwrap();
    assert_eq!(loaded[0].0.delivery, Some(backend::DeliveryState::Failed));
    assert!(store
        .set_local_delivery(&chat.jid, "p1", backend::DeliveryState::Sending)
        .unwrap());
    // Receipt evidence advances the pending row as usual.
    assert!(store
        .set_message_delivery(&chat.jid, "p1", backend::DeliveryState::Delivered)
        .unwrap());
    // And a late local transition cannot lower it again.
    assert!(!store
        .set_local_delivery(&chat.jid, "p1", backend::DeliveryState::Failed)
        .unwrap());
    let loaded = store.messages(&chat.jid).unwrap();
    assert_eq!(loaded[0].0.delivery, Some(backend::DeliveryState::Delivered));
}

#[test]
fn starred_messages_span_all_chats() {
    // The Starred panel's source is the
    // persisted flags across chats, including chats that
    // were never opened.
    let store = Store::open_in_memory().unwrap();
    for chat in scripted_chats() {
        store.upsert_chat(&chat).unwrap();
    }
    let a = LiveMessage::text(
        "sa",
        scripted_chats()[0].jid.clone(),
        Some("A".into()),
        "one",
        100,
        false,
    );
    let b = LiveMessage::text(
        "sb",
        scripted_chats()[1].jid.clone(),
        Some("B".into()),
        "two",
        200,
        false,
    );
    store.upsert_message(&a, FLAG_STARRED).unwrap();
    store.upsert_message(&b, FLAG_STARRED).unwrap();
    let starred = store.starred_messages().unwrap();
    assert_eq!(starred.len(), 2);
    assert_eq!(starred[0].0.id, "sb", "newest first");
    assert_eq!(starred[1].0.id, "sa");
}

#[test]
fn timed_mute_end_round_trips_through_the_archive() {
    // Schema v12: a timed mute's end persists with the mute
    // flag, so the mute survives a restart with its deadline
    // intact (section 24).
    let store = Store::open_in_memory().unwrap();
    let mut chat = scripted_chats()[0].clone();
    chat.muted = true;
    chat.mute_until = 1_700_028_800;
    store.upsert_chat(&chat).unwrap();
    let chats = store.chats().unwrap();
    let read = chats.iter().find(|c| c.jid == chat.jid).unwrap();
    assert!(read.muted);
    assert_eq!(read.mute_until, 1_700_028_800);
}

#[test]
fn locked_flag_round_trips_through_the_archive() {
    // Schema v13: the chat-lock flag persists on the chat
    // row, so a locked chat is still locked (and hidden)
    // after a restart, and an upsert can unlock it again.
    let store = Store::open_in_memory().unwrap();
    let mut chat = scripted_chats()[0].clone();
    chat.locked = true;
    store.upsert_chat(&chat).unwrap();
    let chats = store.chats().unwrap();
    let read = chats.iter().find(|c| c.jid == chat.jid).unwrap();
    assert!(read.locked);
    chat.locked = false;
    store.upsert_chat(&chat).unwrap();
    let chats = store.chats().unwrap();
    let read = chats.iter().find(|c| c.jid == chat.jid).unwrap();
    assert!(!read.locked);
}

#[test]
fn labels_and_quick_replies_round_trip_through_the_archive() {
    // Schema v14: label definitions, their chat and
    // message associations, and the synced quick replies
    // persist, and deleting a label prunes its
    // associations with it.
    let store = Store::open_in_memory().unwrap();
    let label = backend::LiveLabel {
        id: "7".to_owned(),
        name: "Urgent".to_owned(),
        color: 3,
        predefined_id: None,
        list_type: Some(5),
    };
    store.set_label(&label).unwrap();
    store.set_chat_label("7", "123@s.whatsapp.net", true).unwrap();
    store.set_message_label("7", "123@s.whatsapp.net", "M1", true).unwrap();
    let reply = backend::LiveQuickReply {
        id: "q1".to_owned(),
        shortcut: "hours".to_owned(),
        message: "We are open 8 to 5.".to_owned(),
        keywords: vec!["open".to_owned(), "time".to_owned()],
        count: 2,
    };
    store.set_quick_reply(&reply).unwrap();
    assert_eq!(store.labels().unwrap(), vec![label]);
    assert_eq!(
        store.chat_labels().unwrap(),
        vec![("7".to_owned(), "123@s.whatsapp.net".to_owned())]
    );
    assert_eq!(
        store.message_labels().unwrap(),
        vec![("7".to_owned(), "123@s.whatsapp.net".to_owned(), "M1".to_owned())]
    );
    assert_eq!(store.quick_replies().unwrap(), vec![reply]);
    store.set_chat_label("7", "123@s.whatsapp.net", false).unwrap();
    assert!(store.chat_labels().unwrap().is_empty());
    store.delete_label("7").unwrap();
    assert!(store.labels().unwrap().is_empty());
    assert!(store.message_labels().unwrap().is_empty());
    store.delete_quick_reply("q1").unwrap();
    assert!(store.quick_replies().unwrap().is_empty());
}

#[test]
fn quick_replies_report_corrupt_keywords_instead_of_emptying_them() {
    // A corrupt keywords column must surface as an error,
    // not read back as an empty list: a later set_quick_reply
    // round-trip over a silently emptied list would
    // permanently overwrite the stored keywords.
    let store = Store::open_in_memory().unwrap();
    let reply = backend::LiveQuickReply {
        id: "q1".to_owned(),
        shortcut: "hours".to_owned(),
        message: "We are open 8 to 5.".to_owned(),
        keywords: vec!["open".to_owned(), "time".to_owned()],
        count: 2,
    };
    store.set_quick_reply(&reply).unwrap();
    store
        .conn
        .execute(
            "UPDATE quick_replies SET keywords = 'not json' WHERE id = ?1",
            rusqlite::params![reply.id],
        )
        .unwrap();
    let err = store.quick_replies().unwrap_err();
    assert!(matches!(err, StoreError::Sqlite(_)), "got {err:?}");
}

#[test]
fn blocked_chats_round_trip_through_the_archive() {
    // The blocked set's persisted home is this encrypted
    // archive: a fresh archive has never
    // stored a set, a stored set reads back exactly, a
    // replacement replaces wholesale, and a stored empty set
    // stays distinguishable from "never stored".
    let store = Store::open_in_memory().unwrap();
    assert_eq!(store.blocked_chats().unwrap(), None, "nothing stored yet");
    store.set_blocked_chats(&[11, 22, 33]).unwrap();
    assert_eq!(store.blocked_chats().unwrap(), Some(vec![11, 22, 33]));
    store.set_blocked_chats(&[7]).unwrap();
    assert_eq!(store.blocked_chats().unwrap(), Some(vec![7]), "replacement is wholesale");
    store.set_blocked_chats(&[]).unwrap();
    assert_eq!(
        store.blocked_chats().unwrap(),
        Some(Vec::new()),
        "a stored empty set is a statement, not an absence"
    );
}

/// The synced sticker sets persist in the archive: a fresh
/// archive reads both as empty, a stored set reads back
/// exactly, and a replacement replaces wholesale.
#[test]
fn sticker_sync_sets_round_trip_through_the_archive() {
    let store = Store::open_in_memory().unwrap();
    assert!(store.sticker_favorites().unwrap().is_empty());
    assert!(store.recent_sticker_removal_cutoffs().unwrap().is_empty());
    store.set_sticker_favorites(&["hash-a".to_owned(), "hash-b".to_owned()]).unwrap();
    store.set_recent_sticker_removal_cutoffs(&[("hash-c".to_owned(), 1_700_000_000)]).unwrap();
    assert_eq!(store.sticker_favorites().unwrap(), ["hash-a", "hash-b"]);
    assert_eq!(
        store.recent_sticker_removal_cutoffs().unwrap(),
        [("hash-c".to_owned(), Some(1_700_000_000))],
        "a removal reads back with the cutoff it was stored with"
    );
    store.set_sticker_favorites(&["hash-d".to_owned()]).unwrap();
    assert_eq!(store.sticker_favorites().unwrap(), ["hash-d"], "replacement is wholesale");
}

/// A removals value written before
/// cutoffs existed is a plain array of filehashes. It
/// reads back with unresolved (`None`) cutoffs, never as
/// an error and never silently dropped: the caller
/// resolves each against the archive scan.
#[test]
fn legacy_recent_sticker_removals_read_back_with_unresolved_cutoffs() {
    let store = Store::open_in_memory().unwrap();
    store.set_meta_raw(RECENT_STICKER_REMOVALS_KEY, "[\"hash-a\",\"hash-b\"]").unwrap();
    assert_eq!(
        store.recent_sticker_removal_cutoffs().unwrap(),
        [("hash-a".to_owned(), None), ("hash-b".to_owned(), None)]
    );
}

/// The filehash resolution scan reads the references the
/// message writes archived: one row per distinct sticker,
/// newest first, keyed by the base64 of the reference's
/// decrypted-file digest.
#[test]
fn sticker_refs_by_filehash_resolves_the_archived_references() {
    let store = Store::open_in_memory().unwrap();
    let reference = |seed: u8| backend::StickerRef {
        direct_path: format!("/sticker-{seed}"),
        media_key: vec![seed; 32],
        file_sha256: vec![seed; 32],
        file_enc_sha256: vec![seed.wrapping_add(1); 32],
        file_length: 100,
    };
    let mut older = search_text("s1", "111@s.whatsapp.net", "Sticker", 100);
    older.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Sticker,
        caption: String::new(),
        seconds: 0,
        size_bytes: 10,
    };
    older.sticker_ref = Some(reference(7));
    store.upsert_message(&older, 0).unwrap();
    let mut newer = search_text("s2", "111@s.whatsapp.net", "Sticker", 200);
    newer.kind = older.kind.clone();
    newer.sticker_ref = Some(reference(9));
    store.upsert_message(&newer, 0).unwrap();
    // The same sticker again, later: still one row, under
    // the newest occurrence.
    let mut repeat = search_text("s3", "222@s.whatsapp.net", "Sticker", 300);
    repeat.kind = older.kind.clone();
    repeat.sticker_ref = Some(reference(7));
    store.upsert_message(&repeat, 0).unwrap();

    let rows = store.sticker_refs_by_filehash().unwrap();
    assert_eq!(rows.len(), 2, "one row per distinct sticker: {rows:?}");
    assert_eq!(rows[0].0, core::model::sticker_filehash(&[7u8; 32]), "newest first");
    assert_eq!(rows[0].2, 300);
    assert_eq!(rows[1].0, core::model::sticker_filehash(&[9u8; 32]));
    assert_eq!(rows[1].1.direct_path, "/sticker-9");
}

#[test]
fn upsert_messages_writes_the_whole_batch() {
    let store = Store::open_in_memory().unwrap();
    let msgs = scripted_messages();
    let batch: Vec<(LiveMessage, i64)> =
        msgs.iter().cloned().map(|m| (m, FLAG_STARRED)).collect();
    store.upsert_messages(&batch).unwrap();
    let loaded = store.messages(&msgs[0].chat_jid).unwrap();
    assert_eq!(loaded.len(), msgs.len(), "every batched row lands");
    assert!(
        loaded.iter().all(|(_, flags)| *flags == FLAG_STARRED),
        "batched rows carry their flags"
    );
    assert_eq!(
        loaded.iter().map(|(m, _)| m).collect::<Vec<_>>(),
        msgs.iter().collect::<Vec<_>>(),
        "batched rows round-trip like single upserts"
    );
    // An empty batch is a no-op, not an error.
    store.upsert_messages(&[]).unwrap();
}

#[test]
fn upsert_updates_in_place() {
    let store = Store::open_in_memory().unwrap();
    let mut chat = scripted_chats()[0].clone();
    store.upsert_chat(&chat).unwrap();
    chat.preview = "changed".to_owned();
    store.upsert_chat(&chat).unwrap();
    let chats = store.chats().unwrap();
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].preview, "changed");

    let mut msg = scripted_messages()[0].clone();
    store.upsert_message(&msg, 0).unwrap();
    msg.body = "edited".to_owned();
    store.upsert_message(&msg, 0).unwrap();
    let msgs = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].0.body, "edited");
}

/// The quoted message's protocol ID archives with the
/// message, so the quote block's jump target survives a
/// restart; a message that quotes nothing archives none.
#[test]
fn quoted_id_round_trips() {
    let store = Store::open_in_memory().unwrap();
    let mut quoted = scripted_messages()[0].clone();
    quoted.quoted_sender = Some("Sarah Miller".to_owned());
    quoted.quoted_body = Some("original context".to_owned());
    quoted.quoted_id = Some("wamid-original".to_owned());
    store.upsert_message(&quoted, 0).unwrap();
    let plain = scripted_messages()[1].clone();
    store.upsert_message(&plain, 0).unwrap();
    let rows = store.messages(&quoted.chat_jid).unwrap();
    let loaded = &rows.iter().find(|(m, _)| m.id == quoted.id).unwrap().0;
    assert_eq!(loaded.quoted_id.as_deref(), Some("wamid-original"));
    let loaded_plain = &rows.iter().find(|(m, _)| m.id == plain.id).unwrap().0;
    assert_eq!(loaded_plain.quoted_id, None);
}

#[test]
fn set_message_flags_preserves_the_row() {
    let store = Store::open_in_memory().unwrap();
    let mut msg = scripted_messages()[0].clone();
    msg.quoted_body = Some("original context".to_owned());
    store.upsert_message(&msg, 0).unwrap();
    assert!(store.set_message_flags(&msg.chat_jid, &msg.id, FLAG_STARRED).unwrap());
    let rows = store.messages(&msg.chat_jid).unwrap();
    let (loaded, flags) = &rows[0];
    assert_eq!(*flags, FLAG_STARRED);
    assert_eq!(loaded.timestamp, msg.timestamp, "timestamp must survive");
    assert_eq!(loaded.quoted_body.as_deref(), Some("original context"));
    assert_eq!(loaded.body, msg.body);
    // Missing rows report false instead of fabricating one.
    assert!(!store.set_message_flags(&msg.chat_jid, "nope", 0).unwrap());
}

/// A single-bit update lands on the stored word without
/// disturbing its other bits, in both directions, and a
/// missing row reports false.
#[test]
fn update_message_flag_changes_one_bit_of_the_stored_word() {
    let store = Store::open_in_memory().unwrap();
    let msg = scripted_messages()[0].clone();
    store.upsert_message(&msg, FLAG_STARRED | FLAG_PINNED_MESSAGE).unwrap();
    assert!(store.update_message_flag(&msg.chat_jid, &msg.id, FLAG_KEPT, true).unwrap());
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows[0].1, FLAG_STARRED | FLAG_PINNED_MESSAGE | FLAG_KEPT);
    assert!(store.update_message_flag(&msg.chat_jid, &msg.id, FLAG_STARRED, false).unwrap());
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows[0].1, FLAG_PINNED_MESSAGE | FLAG_KEPT, "only the named bit moved");
    assert!(!store.update_message_flag(&msg.chat_jid, "nope", FLAG_KEPT, true).unwrap());
}

/// The archive-side expiry pass: a row whose
/// timer ran out is deleted by its own stamp, a kept row
/// past its timer survives (keep-in-chat is the feature's
/// own exemption), an unexpired row and a row with no timer
/// survive, and a second pass finds nothing left to do.
#[test]
fn delete_expired_messages_removes_only_unkept_expired_rows() {
    let store = Store::open_in_memory().unwrap();
    let chat_jid = "6281234567890@s.whatsapp.net";
    let mut expired = LiveMessage::text("gone", chat_jid, None, "timed secret", 100, false);
    expired.expires_at = 500;
    store.upsert_message(&expired, FLAG_STARRED).unwrap();
    let mut kept = LiveMessage::text("kept", chat_jid, None, "kept secret", 110, false);
    kept.expires_at = 500;
    store.upsert_message(&kept, FLAG_STARRED | FLAG_KEPT).unwrap();
    let mut pending = LiveMessage::text("pending", chat_jid, None, "not yet", 120, false);
    pending.expires_at = 5_000;
    store.upsert_message(&pending, 0).unwrap();
    let plain = LiveMessage::text("plain", chat_jid, None, "no timer", 130, false);
    store.upsert_message(&plain, 0).unwrap();

    assert_eq!(
        store.delete_expired_messages(1_000).unwrap(),
        [(chat_jid.to_owned(), "gone".to_owned())],
        "the pass names the one row it removed, so the caller can remove its files"
    );
    let rows = store.messages(chat_jid).unwrap();
    let ids: Vec<&str> = rows.iter().map(|(m, _)| m.id.as_str()).collect();
    assert_eq!(ids, ["kept", "pending", "plain"], "only the unkept expired row is gone");
    // The archive-fed surfaces read the same rows: the
    // deleted star leaves the starred set, the kept star
    // stays in it, and search no longer finds the body.
    let starred = store.starred_messages().unwrap();
    assert_eq!(starred.len(), 1, "the kept star alone remains starred");
    assert_eq!(starred[0].0.id, "kept");
    let hits = store.search_messages("timed secret", 10).unwrap();
    assert!(hits.is_empty(), "search no longer finds the expired body");
    assert!(store.delete_expired_messages(1_000).unwrap().is_empty(), "the pass is idempotent");
}

/// A rewrite's flag word is floored at the stored word:
/// an upsert carrying no word for a row (the
/// entry-less resolution) cannot clear the bits the row
/// carries, including the keep bit no LiveMessage field
/// models, while a rewrite carrying a new bit still lands
/// it and the row's other fields still refresh.
#[test]
fn upsert_floors_the_flag_word_at_the_stored_word() {
    let store = Store::open_in_memory().unwrap();
    let mut msg = scripted_messages()[0].clone();
    store.upsert_message(&msg, FLAG_STARRED | FLAG_KEPT).unwrap();
    msg.body = "rewritten".to_owned();
    store.upsert_message(&msg, 0).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.body, "rewritten", "the rewrite still lands");
    assert_eq!(
        rows[0].1,
        FLAG_STARRED | FLAG_KEPT,
        "the stored bits survive a wordless rewrite"
    );
    store.upsert_message(&msg, FLAG_PINNED_MESSAGE).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(
        rows[0].1,
        FLAG_STARRED | FLAG_KEPT | FLAG_PINNED_MESSAGE,
        "a carried bit joins the stored word"
    );
}

/// Avatars round-trip: bytes with their picture id, the
/// negative row (no bytes) that keeps a photo-less contact
/// from being re-asked for a day, the full listing the app
/// seeds its session from, and deletion on invalidation.
#[test]
fn avatars_round_trip_with_negatives_and_delete() {
    let store = Store::open_in_memory().unwrap();
    store
        .put_avatar("111@s.whatsapp.net", Some("pic-1"), Some(&[1, 2, 3]), 1_700_000_000)
        .unwrap();
    store.put_avatar("222@s.whatsapp.net", None, None, 1_700_000_100).unwrap();
    let (picture_id, bytes, fetched_at) = store.avatar("111@s.whatsapp.net").unwrap().unwrap();
    assert_eq!(picture_id.as_deref(), Some("pic-1"));
    assert_eq!(bytes, Some(vec![1, 2, 3]));
    assert_eq!(fetched_at, 1_700_000_000);
    let (picture_id, bytes, _) = store.avatar("222@s.whatsapp.net").unwrap().unwrap();
    assert!(picture_id.is_none() && bytes.is_none(), "the negative row carries no picture");
    assert!(store.avatar("333@s.whatsapp.net").unwrap().is_none());
    assert_eq!(store.avatars().unwrap().len(), 2);
    store.delete_avatar("111@s.whatsapp.net").unwrap();
    assert!(store.avatar("111@s.whatsapp.net").unwrap().is_none());
    // A fresh answer replaces the negative.
    store.put_avatar("222@s.whatsapp.net", Some("pic-2"), Some(&[9]), 1_700_000_200).unwrap();
    let (_, bytes, _) = store.avatar("222@s.whatsapp.net").unwrap().unwrap();
    assert_eq!(bytes, Some(vec![9]));
}

/// The media-retry recovery persists its refreshed direct
/// path into the archived reference, so the next session
/// downloads from the live location directly.
#[test]
fn media_direct_path_refresh_rewrites_the_archived_reference() {
    let store = Store::open_in_memory().unwrap();
    let mut msg = scripted_messages()[0].clone();
    msg.photo_ref = Some(photo_reference());
    store.upsert_message(&msg, 0).unwrap();
    store.update_media_direct_path(&msg.chat_jid, &msg.id, "/v/t62.7118-24/fresh.enc").unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(
        rows[0].0.photo_ref.as_ref().map(|r| r.direct_path.as_str()),
        Some("/v/t62.7118-24/fresh.enc")
    );
    assert!(store.has_message(&msg.chat_jid, &msg.id).unwrap());
    assert!(!store.has_message(&msg.chat_jid, "nope").unwrap());
}

/// Mentions, the photo thumbnail and the sticker reference
/// ride the message's data blob and come back on reload:
/// that round-trip is what lets a restarted app render a
/// history sticker as a sticker and a mention by name.
#[test]
fn mentions_thumbnail_and_sticker_ref_round_trip() {
    let store = Store::open_in_memory().unwrap();
    let mut msg = scripted_messages()[0].clone();
    msg.mentions = vec!["111@lid".to_owned(), "222@s.whatsapp.net".to_owned()];
    msg.photo_thumbnail = Some(vec![0xFF, 0xD8, 0xFF, 0xD9]);
    msg.sticker_ref = Some(backend::StickerRef {
        direct_path: "/v/t62.15575-24/sticker.enc".to_owned(),
        media_key: vec![1u8; 32],
        file_sha256: vec![2u8; 32],
        file_enc_sha256: vec![3u8; 32],
        file_length: 4321,
    });
    store.upsert_message(&msg, 0).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    let loaded = &rows[0].0;
    assert_eq!(loaded.mentions, msg.mentions);
    assert_eq!(loaded.photo_thumbnail, msg.photo_thumbnail);
    assert_eq!(loaded.sticker_ref, msg.sticker_ref);
}

pub(crate) fn photo_reference() -> backend::PhotoRef {
    backend::PhotoRef {
        direct_path: "/v/t62.7118-24/photo.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![8u8; 32],
        file_enc_sha256: vec![9u8; 32],
        file_length: 123_456,
    }
}

/// A photo's re-download reference is archived with the
/// message and comes back on reload: that round-trip is what
/// keeps a received photo fetchable after a restart.
#[test]
fn photo_ref_round_trips_with_the_message() {
    let store = Store::open_in_memory().unwrap();
    let mut msg = scripted_messages()[0].clone();
    msg.photo_ref = Some(photo_reference());
    store.upsert_message(&msg, 0).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows[0].0.photo_ref, Some(photo_reference()));
    // A message archived without a reference stays without one.
    let plain = scripted_messages()[0].clone();
    assert_eq!(plain.photo_ref, None);
}

fn voice_reference() -> backend::VoiceRef {
    backend::VoiceRef {
        direct_path: "/v/t62.7118-24/voice.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![8u8; 32],
        file_enc_sha256: vec![9u8; 32],
        file_length: 45_678,
    }
}

/// A voice note's re-download reference round-trips with the
/// message exactly like a photo's: that is what keeps a note
/// received in an earlier session playable after a restart.
#[test]
fn voice_ref_round_trips_with_the_message() {
    let store = Store::open_in_memory().unwrap();
    let mut msg = scripted_messages()[0].clone();
    msg.voice_ref = Some(voice_reference());
    store.upsert_message(&msg, 0).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows[0].0.voice_ref, Some(voice_reference()));
    // A message archived without a reference stays without one.
    let plain = scripted_messages()[0].clone();
    assert_eq!(plain.voice_ref, None);
}

/// A message author's JID round-trips with the message: it
/// is the participant a group reaction must name, so an
/// archived group message keeps its author across a restart
/// instead of only while it is fresh in the session.
#[test]
fn sender_jid_round_trips_with_the_message() {
    let store = Store::open_in_memory().unwrap();
    let mut msg = scripted_messages()[0].clone();
    msg.sender_jid = Some("6281234567890@s.whatsapp.net".to_owned());
    store.upsert_message(&msg, 0).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows[0].0.sender_jid.as_deref(), Some("6281234567890@s.whatsapp.net"));
    // A message archived without an author stays without one.
    let plain = scripted_messages()[0].clone();
    assert_eq!(plain.sender_jid, None);
}

/// Rows archived before the author JID was recorded carry a
/// data payload without the field at all; they still load,
/// with no author.
#[test]
fn message_data_without_sender_jid_loads_with_none() {
    let mut value = serde_json::to_value(MessageData::default()).unwrap();
    value.as_object_mut().unwrap().remove("sender_jid");
    let data: MessageData = serde_json::from_value(value).unwrap();
    assert_eq!(data.sender_jid, None);
}

fn video_reference() -> backend::VideoRef {
    backend::VideoRef {
        direct_path: "/v/t62.7118-24/video.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![8u8; 32],
        file_enc_sha256: vec![9u8; 32],
        file_length: 1_234_567,
    }
}

fn video_thumbnail() -> Vec<u8> {
    vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 0xFF, 0xD9]
}

/// A video's re-download reference and its embedded thumbnail
/// round-trip with the message: the reference keeps the video
/// fetchable after a restart, the thumbnail keeps its bubble
/// and viewer honest (the video's own frame, not a generated
/// picture) without fetching its bytes.
#[test]
fn video_ref_and_thumbnail_round_trip_with_the_message() {
    let store = Store::open_in_memory().unwrap();
    let mut msg = scripted_messages()[0].clone();
    msg.video_ref = Some(video_reference());
    msg.video_thumbnail = Some(video_thumbnail());
    store.upsert_message(&msg, 0).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows[0].0.video_ref, Some(video_reference()));
    assert_eq!(rows[0].0.video_thumbnail, Some(video_thumbnail()));
    // A message archived without either stays without either.
    let plain = scripted_messages()[0].clone();
    assert_eq!(plain.video_ref, None);
    assert_eq!(plain.video_thumbnail, None);
}

/// Clearing a video reference (the view-once spend) removes
/// the reference and the thumbnail together: the row, its
/// body and its kind all survive, and clearing a row that has
/// neither (or does not exist) is a quiet no-op.
#[test]
fn clear_video_ref_drops_reference_and_thumbnail() {
    let store = Store::open_in_memory().unwrap();
    let mut msg = scripted_messages()[0].clone();
    msg.video_ref = Some(video_reference());
    msg.video_thumbnail = Some(video_thumbnail());
    store.upsert_message(&msg, 0).unwrap();
    store.clear_video_ref(&msg.chat_jid, &msg.id).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.video_ref, None);
    assert_eq!(rows[0].0.video_thumbnail, None);
    assert_eq!(rows[0].0.body, msg.body);
    assert_eq!(rows[0].0.kind, msg.kind);
    store.clear_video_ref(&msg.chat_jid, &msg.id).unwrap();
    store.clear_video_ref(&msg.chat_jid, "no-such-id").unwrap();
}

/// A rewrite of a message whose translation carries no
/// re-download reference (a history re-sync whose media
/// payload is incomplete, a receipt-driven re-upsert) must
/// not erase the reference the original payload archived:
/// the stored reference is the only copy, and losing it
/// strands the media in every later session with "no stored
/// download reference". A rewrite that does carry a
/// reference (a re-delivered payload) replaces the stored
/// one, and the view-once spend still drops it.
#[test]
fn media_refs_survive_a_rewrite_that_carries_none() {
    let store = Store::open_in_memory().unwrap();
    let mut msg = scripted_messages()[0].clone();
    msg.video_ref = Some(video_reference());
    msg.poster_ref = Some(poster_reference());
    msg.photo_ref = Some(backend::PhotoRef {
        direct_path: "/v/t62.7118-24/photo.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![8u8; 32],
        file_enc_sha256: vec![9u8; 32],
        file_length: 123_456,
    });
    store.upsert_message(&msg, 0).unwrap();

    // The rewrite: the same message, no references at all.
    let mut rewrite = msg.clone();
    rewrite.video_ref = None;
    rewrite.poster_ref = None;
    rewrite.photo_ref = None;
    store.upsert_message(&rewrite, 0).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows[0].0.video_ref, Some(video_reference()));
    assert_eq!(rows[0].0.poster_ref, Some(poster_reference()));
    assert!(rows[0].0.photo_ref.is_some());

    // A rewrite carrying a reference replaces the stored one.
    let mut refreshed = video_reference();
    refreshed.direct_path = "/v/t62.7118-24/video-2.enc".to_owned();
    let mut rewrite = msg.clone();
    rewrite.video_ref = Some(refreshed.clone());
    store.upsert_message(&rewrite, 0).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows[0].0.video_ref, Some(refreshed));

    // The view-once spend still drops what preservation kept.
    store.clear_video_ref(&msg.chat_jid, &msg.id).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows[0].0.video_ref, None);
    assert_eq!(rows[0].0.poster_ref, None);
}

/// The restart boundary, end to end at the store: a video
/// archived with its re-download reference and rewritten
/// once by an upsert that carries none still resolves its
/// reference after the store is dropped and reopened from
/// disk, which is exactly what the next session's archive
/// seed reads.
#[test]
fn media_ref_resolves_after_a_reopen() {
    let path = temp_db_path("media-ref-reopen");
    let chat_jid = scripted_messages()[0].chat_jid.clone();
    {
        let store = Store::open(&path, &[1u8; 32]).unwrap();
        let mut msg = scripted_messages()[0].clone();
        msg.video_ref = Some(video_reference());
        store.upsert_message(&msg, 0).unwrap();
        let mut rewrite = msg.clone();
        rewrite.video_ref = None;
        store.upsert_message(&rewrite, 0).unwrap();
    }
    let store = Store::open(&path, &[1u8; 32]).unwrap();
    let rows = store.messages(&chat_jid).unwrap();
    assert_eq!(rows[0].0.video_ref, Some(video_reference()));
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

/// A document's reference, name, page count and thumbnail
/// round-trip with the message, as do the GIF flag, the
/// sticker's animation state and frame, and a location's
/// snapshot; the view-once spends drop exactly their own
/// kind's reference.
#[test]
fn media_extras_round_trip_and_spends_drop_their_refs() {
    let store = Store::open_in_memory().unwrap();
    let mut msg = scripted_messages()[0].clone();
    msg.document_ref = Some(backend::DocumentRef {
        direct_path: "/v/t62.7118-24/doc.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![8u8; 32],
        file_enc_sha256: vec![9u8; 32],
        file_length: 54_321,
    });
    msg.document_name = Some("report.pdf".to_owned());
    msg.document_page_count = Some(12);
    msg.document_thumbnail = Some(video_thumbnail());
    msg.gif_playback = true;
    msg.sticker_animated = true;
    msg.sticker_thumbnail = Some(video_thumbnail());
    msg.location_thumbnail = Some(video_thumbnail());
    msg.voice_ref = Some(backend::VoiceRef {
        direct_path: "/v/t62.7118-24/voice.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![8u8; 32],
        file_enc_sha256: vec![9u8; 32],
        file_length: 45_678,
    });
    msg.voice_waveform = Some(vec![1u8; 32]);
    msg.sticker_ref = Some(backend::StickerRef {
        direct_path: "/v/t62.7118-24/sticker.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![8u8; 32],
        file_enc_sha256: vec![9u8; 32],
        file_length: 12_345,
    });
    store.upsert_message(&msg, 0).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    let row = &rows[0].0;
    assert_eq!(row.document_ref, msg.document_ref);
    assert_eq!(row.document_name.as_deref(), Some("report.pdf"));
    assert_eq!(row.document_page_count, Some(12));
    assert_eq!(row.document_thumbnail, Some(video_thumbnail()));
    assert!(row.gif_playback);
    assert!(row.sticker_animated);
    assert_eq!(row.sticker_thumbnail, Some(video_thumbnail()));
    assert_eq!(row.location_thumbnail, Some(video_thumbnail()));
    // The spends drop exactly their own reference.
    store.clear_voice_ref(&msg.chat_jid, &msg.id).unwrap();
    store.clear_sticker_ref(&msg.chat_jid, &msg.id).unwrap();
    store.clear_document_ref(&msg.chat_jid, &msg.id).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows[0].0.voice_ref, None);
    assert_eq!(rows[0].0.voice_waveform, None);
    assert_eq!(rows[0].0.sticker_ref, None);
    assert_eq!(rows[0].0.document_ref, None);
    // The rest of the row survives the spends.
    assert_eq!(rows[0].0.document_name.as_deref(), Some("report.pdf"));
    assert_eq!(rows[0].0.body, msg.body);
}

/// A video's poster reference and wire dimensions round-trip
/// with the message, a fetched poster lands in the thumbnail
/// slot, and the view-once spend drops the poster reference
/// with the rest of the video's fetchable material.
#[test]
fn poster_ref_dimensions_and_fetched_poster_round_trip() {
    let store = Store::open_in_memory().unwrap();
    let mut msg = scripted_messages()[0].clone();
    msg.video_ref = Some(video_reference());
    msg.poster_ref = Some(poster_reference());
    msg.video_width = Some(1280);
    msg.video_height = Some(720);
    store.upsert_message(&msg, 0).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows[0].0.poster_ref, Some(poster_reference()));
    assert_eq!(rows[0].0.video_width, Some(1280));
    assert_eq!(rows[0].0.video_height, Some(720));
    assert_eq!(rows[0].0.video_thumbnail, None);
    // A fetched poster becomes the archived thumbnail.
    store.set_video_thumbnail(&msg.chat_jid, &msg.id, &video_thumbnail()).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows[0].0.video_thumbnail, Some(video_thumbnail()));
    // Storing a thumbnail for a missing row is a quiet no-op.
    store.set_video_thumbnail(&msg.chat_jid, "no-such-id", &video_thumbnail()).unwrap();
    // The spend drops the poster reference too.
    store.clear_video_ref(&msg.chat_jid, &msg.id).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows[0].0.poster_ref, None);
    assert_eq!(rows[0].0.video_thumbnail, None);
}

/// A message row whose rich payload no longer decodes:
/// the bulk read skips exactly that row and reports it,
/// and a targeted rewrite fails loudly instead of
/// silently erasing the row's data.
#[test]
fn corrupt_payload_rows_degrade_per_row_and_fail_loudly_on_write() {
    let store = Store::open_in_memory().unwrap();
    let mut msg = scripted_messages()[0].clone();
    msg.photo_ref = Some(backend::PhotoRef {
        direct_path: "/v/t62.7118-24/photo.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![8u8; 32],
        file_enc_sha256: vec![9u8; 32],
        file_length: 12_345,
    });
    store.upsert_message(&msg, 0).unwrap();
    store
        .conn
        .execute(
            "UPDATE messages SET data = '{broken' WHERE chat_jid = ?1 AND id = ?2",
            params![msg.chat_jid, msg.id],
        )
        .unwrap();
    let (rows, skipped) = store.messages_reporting(&msg.chat_jid).unwrap();
    assert!(rows.is_empty(), "the corrupt row is skipped, the chat still loads");
    assert_eq!(skipped, vec![msg.id.clone()], "and the loss is reported by ID");
    let err = store.clear_photo_ref(&msg.chat_jid, &msg.id).unwrap_err();
    assert!(
        matches!(err, StoreError::CorruptData { .. }),
        "a rewrite over corrupt data fails loudly, got {err:?}"
    );
}

/// A rewrite over a row whose stored payload no longer
/// decodes is refused, whatever kind the rewrite carries:
/// the row is not replayed as plain text, not overwritten,
/// The view-once caption scrub skips a row it cannot read
/// instead of aborting: one corrupt payload must not block
/// the archive open that runs the scrub, and the bulk read
/// already skips such a row, so nothing readable can leak
/// from it. The readable view-once rows around it are still
pub(crate) fn poster_reference() -> backend::PosterRef {
    backend::PosterRef {
        direct_path: "/v/t62.7118-24/poster.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![11u8; 32],
        file_enc_sha256: vec![12u8; 32],
    }
}

pub(crate) fn search_text(id: &str, chat: &str, body: &str, ts: i64) -> LiveMessage {
    LiveMessage::text(id, chat, Some("Ana".to_owned()), body, ts, false)
}

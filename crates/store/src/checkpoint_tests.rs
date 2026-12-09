//! Busy-lock and WAL checkpoint tests, kept in a dedicated
//! test file so the host file fence ceiling is untouched
//! (the step3_tests precedent).

use super::*;
use backend::fake::scripted_chats;

fn temp_db_path(tag: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("whatNext-store-test-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("archive.db")
}

/// A second process (or a checkpoint) holding the archive
/// briefly must not fail a write on first contact: init
/// sets a busy timeout so SQLite waits for the lock
/// instead of returning SQLITE_BUSY at once.
#[test]
fn busy_timeout_waits_for_a_held_lock() {
    let store = Store::open_in_memory().unwrap();
    let timeout: i64 = store.conn.query_row("PRAGMA busy_timeout", [], |row| row.get(0)).unwrap();
    assert_eq!(timeout, 5000, "writes wait up to five seconds for a held lock");
}

/// The WAL truncation after a deletion is the physical
/// half of the delete: when another reader holds a
/// snapshot the checkpoint cannot truncate, and that must
/// surface as an error instead of a silent success that
/// leaves pre-delete frames in the WAL.
#[test]
fn checkpoint_truncate_reports_a_busy_reader() {
    let path = temp_db_path("checkpoint-busy");
    let _ = std::fs::remove_file(&path);
    let key = [7u8; 32];
    let store = Store::open(&path, &key).unwrap();
    let chat = &scripted_chats()[0];
    store.upsert_chat(chat).unwrap();
    let msg = LiveMessage::text("m1", chat.jid.clone(), None, "secret", 100, false);
    store.upsert_message(&msg, 0).unwrap();
    // A second connection holding a read snapshot pins the
    // WAL frames the truncation needs to drop.
    let reader = Connection::open(&path).unwrap();
    reader.execute_batch(&format!("PRAGMA key = \"{}\";", dbkey::key_pragma(&key))).unwrap();
    reader.execute_batch("BEGIN; SELECT count(*) FROM messages;").unwrap();
    let outcome = store.delete_message(&chat.jid, "m1");
    assert!(outcome.is_err(), "a busy checkpoint is reported, not hidden: {outcome:?}");
    reader.execute_batch("ROLLBACK;").unwrap();
    drop(reader);
    assert!(store.checkpoint_truncate().is_ok(), "the truncation lands once the reader lets go");
}


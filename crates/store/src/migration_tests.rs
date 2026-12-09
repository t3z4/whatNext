//! Schema migration failure-path tests, kept in a dedicated
//! test file so the host file fence ceiling is untouched
//! (the step3_tests precedent).

use super::{Store, SCHEMA_VERSION};
use rusqlite::Connection;

/// A failed v19 step (the trigram index build) leaves the
/// archive exactly as it was: the step's DDL, rebuild and
/// version bump share one transaction, so the failure rolls
/// the whole step back, the file stays at v18 with its rows
/// readable, and the next open retries the step from the
/// same state instead of meeting a half-built index. The
/// sabotage is a plain table squatting on the index name,
/// which makes the rebuild statement fail the way a full
/// disk mid-rebuild would: partway through the step, after
/// the triggers were created.
#[test]
fn migration_to_v19_failure_rolls_back_and_retries() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE messages (
            chat_jid TEXT NOT NULL,
            id TEXT NOT NULL,
            sender TEXT,
            body TEXT NOT NULL,
            timestamp INTEGER NOT NULL,
            from_me INTEGER NOT NULL DEFAULT 0,
            data TEXT,
            flags INTEGER NOT NULL DEFAULT 0,
            expires_at INTEGER NOT NULL DEFAULT 0,
            search_text TEXT NOT NULL DEFAULT '',
            PRIMARY KEY (chat_jid, id)
        );
        INSERT INTO messages (chat_jid, id, sender, body, timestamp, search_text)
            VALUES ('111@s.whatsapp.net', 'm1', 'Ana', 'meridian briefing', 100, 'meridian briefing');
        CREATE TABLE messages_fts (squatter TEXT);
        PRAGMA user_version = 18;",
    )
    .unwrap();
    let store = Store {
        conn,
        write_commits: std::sync::atomic::AtomicU64::new(0),
        revision: std::sync::atomic::AtomicU64::new(0),
    };
    assert!(store.migrate().is_err(), "the squatted index name fails the step");
    assert_eq!(store.schema_version().unwrap(), 18, "the version bump rolled back");
    let body: String = store
        .conn
        .query_row("SELECT body FROM messages WHERE id = 'm1'", [], |row| row.get(0))
        .unwrap();
    assert_eq!(body, "meridian briefing", "the archived row is untouched");
    let triggers: i64 = store
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'trigger' AND name LIKE 'messages_fts%'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(triggers, 0, "the step's triggers rolled back with it");
    // The retry the next launch would run: with the blocker
    // gone the same file migrates clean and search answers
    // through the new index.
    store.conn.execute_batch("DROP TABLE messages_fts;").unwrap();
    store.migrate().unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    let hits = store.search_messages("meridian", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].message_id, "m1");
}

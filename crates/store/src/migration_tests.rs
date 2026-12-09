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

/// The v20 step adds the partial indexes behind the
/// starred and sticker reads and extends the per-chat
/// index with the row id, on an archive that already holds
/// rows: the rows stay readable and each read's plan is
/// served by its index instead of a table scan.
#[test]
fn migration_to_v20_adds_read_indexes() {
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
        CREATE INDEX idx_messages_chat_time ON messages (chat_jid, timestamp);
        INSERT INTO messages (chat_jid, id, body, timestamp, data, flags)
            VALUES ('111@s.whatsapp.net', 'm1', 'plain', 100, NULL, 0),
                   ('111@s.whatsapp.net', 'm2', 'starred', 200, NULL, 8),
                   ('111@s.whatsapp.net', 'm3', '', 300, '{\"sticker_ref\":{}}', 0);
        PRAGMA user_version = 19;",
    )
    .unwrap();
    let store = Store {
        conn,
        write_commits: std::sync::atomic::AtomicU64::new(0),
        revision: std::sync::atomic::AtomicU64::new(0),
    };
    store.migrate().unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    let plan = |sql: &str| -> String {
        let mut stmt = store.conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let rows = stmt.query_map([], |row| row.get::<_, String>(3)).unwrap();
        rows.collect::<Result<Vec<_>, _>>().unwrap().join(" | ")
    };
    assert!(
        plan("SELECT id FROM messages WHERE flags & 8 != 0 ORDER BY timestamp DESC, id DESC")
            .contains("idx_messages_starred"),
        "the starred read is served by its partial index"
    );
    assert!(
        plan(
            "SELECT data, timestamp FROM messages \
              WHERE data LIKE '%\"sticker_ref\"%' ORDER BY timestamp DESC"
        )
        .contains("idx_messages_sticker"),
        "the sticker read is served by its partial index"
    );
    let chat_plan = plan(
        "SELECT id FROM messages WHERE chat_jid = '111@s.whatsapp.net' \
         ORDER BY timestamp DESC, id DESC",
    );
    assert!(chat_plan.contains("idx_messages_chat_time"), "chat read uses its index: {chat_plan}");
    assert!(!chat_plan.contains("TEMP B-TREE"), "chat read needs no sort: {chat_plan}");
    let starred = store.starred_messages().unwrap();
    assert_eq!(starred.len(), 1);
    assert_eq!(starred[0].0.id, "m2");
}

/// The v21 step indexes the label associations by the row
/// they name, so the deletion and rekey cleanup seeks
/// instead of scanning every association in the archive.
#[test]
fn migration_to_v21_adds_label_cleanup_indexes() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE chat_labels (
            label_id TEXT NOT NULL,
            chat_jid TEXT NOT NULL,
            PRIMARY KEY (label_id, chat_jid)
        );
        CREATE TABLE message_labels (
            label_id TEXT NOT NULL,
            chat_jid TEXT NOT NULL,
            message_id TEXT NOT NULL,
            PRIMARY KEY (label_id, chat_jid, message_id)
        );
        INSERT INTO chat_labels VALUES ('7', '111@s.whatsapp.net');
        INSERT INTO message_labels VALUES ('7', '111@s.whatsapp.net', 'm1');
        PRAGMA user_version = 20;",
    )
    .unwrap();
    let store = Store {
        conn,
        write_commits: std::sync::atomic::AtomicU64::new(0),
        revision: std::sync::atomic::AtomicU64::new(0),
    };
    store.migrate().unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    let plan = |sql: &str| -> String {
        let mut stmt = store.conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let rows = stmt.query_map([], |row| row.get::<_, String>(3)).unwrap();
        rows.collect::<Result<Vec<_>, _>>().unwrap().join(" | ")
    };
    let message_plan = plan(
        "DELETE FROM message_labels \
         WHERE chat_jid = '111@s.whatsapp.net' AND message_id = 'm1'",
    );
    assert!(
        message_plan.contains("idx_message_labels_chat_message"),
        "message cleanup seeks its index: {message_plan}"
    );
    let chat_plan = plan("DELETE FROM chat_labels WHERE chat_jid = '111@s.whatsapp.net'");
    assert!(
        chat_plan.contains("idx_chat_labels_chat"),
        "chat cleanup seeks its index: {chat_plan}"
    );
}

/// The v22 step indexes the two prune predicates that run
/// on every open: aged negative avatar rows by fetch time
/// (a partial index, so positive picture rows never enter
/// it) and the call history in its read order, so neither
/// prune scans its table to find nothing to do.
#[test]
fn migration_to_v22_adds_prune_indexes() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE avatars (
            jid TEXT PRIMARY KEY,
            picture_id TEXT,
            bytes BLOB,
            fetched_at INTEGER NOT NULL DEFAULT 0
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
        CREATE INDEX idx_calls_started ON calls (started_at);
        INSERT INTO avatars VALUES ('111@s.whatsapp.net', NULL, NULL, 100);
        INSERT INTO avatars VALUES ('222@s.whatsapp.net', 'p1', x'01', 100);
        INSERT INTO calls (call_id, chat_jid, started_at)
            VALUES ('c1', '111@s.whatsapp.net', 100);
        PRAGMA user_version = 21;",
    )
    .unwrap();
    let store = Store {
        conn,
        write_commits: std::sync::atomic::AtomicU64::new(0),
        revision: std::sync::atomic::AtomicU64::new(0),
    };
    store.migrate().unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    let plan = |sql: &str| -> String {
        let mut stmt = store.conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let rows = stmt.query_map([], |row| row.get::<_, String>(3)).unwrap();
        rows.collect::<Result<Vec<_>, _>>().unwrap().join(" | ")
    };
    let avatar_plan =
        plan("DELETE FROM avatars WHERE bytes IS NULL AND fetched_at > 0 AND fetched_at < 200");
    assert!(
        avatar_plan.contains("idx_avatars_negative_fetched"),
        "the avatar prune seeks its partial index: {avatar_plan}"
    );
    let calls_plan = plan(
        "DELETE FROM calls WHERE id IN \
         (SELECT id FROM calls ORDER BY started_at DESC, id DESC LIMIT -1 OFFSET 1000)",
    );
    assert!(
        calls_plan.contains("idx_calls_started"),
        "the calls prune reads its index in order: {calls_plan}"
    );
    assert!(!calls_plan.contains("TEMP B-TREE"), "the calls prune needs no sort: {calls_plan}");
    let history_plan = plan("SELECT id FROM calls ORDER BY started_at DESC, id DESC");
    assert!(
        !history_plan.contains("TEMP B-TREE"),
        "the call history read needs no sort: {history_plan}"
    );
}

/// The ladder converges from partial states at every rung;
/// the search index is no exception. An archive at the
/// current version whose FTS table or triggers are missing
/// (a hand-repaired or partially restored file) heals on
/// the next migrate instead of failing every search, or
/// silently missing every row written while the triggers
/// were gone.
#[test]
fn migrate_heals_a_missing_search_index_at_current_version() {
    let store = Store::open_in_memory().unwrap();
    let msg = backend::LiveMessage::text(
        "m1",
        "111@s.whatsapp.net",
        None,
        "meridian briefing",
        100,
        false,
    );
    store.upsert_message(&msg, 0).unwrap();
    assert_eq!(store.search_messages("meridian", 10).unwrap().len(), 1);
    store
        .conn
        .execute_batch(
            "DROP TRIGGER messages_fts_ai;
             DROP TRIGGER messages_fts_ad;
             DROP TRIGGER messages_fts_au;
             DROP TABLE messages_fts;",
        )
        .unwrap();
    store.migrate().unwrap();
    let hits = store.search_messages("meridian", 10).unwrap();
    assert_eq!(hits.len(), 1, "search answers again after the heal");
    // Rows written after the heal are indexed by the
    // restored triggers.
    let msg = backend::LiveMessage::text(
        "m2",
        "111@s.whatsapp.net",
        None,
        "meridian followup",
        200,
        false,
    );
    store.upsert_message(&msg, 0).unwrap();
    assert_eq!(store.search_messages("meridian", 10).unwrap().len(), 2);
}

/// The convergence pass covers the plain indexes too: an
/// archive at the current version missing its read, label,
/// or prune indexes heals on migrate instead of silently
/// scanning until the next schema bump, and a healthy
/// archive pays only existence probes, never a rebuild.
#[test]
fn migrate_heals_missing_plain_indexes_at_current_version() {
    let store = Store::open_in_memory().unwrap();
    store
        .conn
        .execute_batch(
            "DROP INDEX idx_messages_chat_time;
             DROP INDEX idx_messages_starred;
             DROP INDEX idx_chat_labels_chat;
             DROP INDEX idx_message_labels_chat_message;
             DROP INDEX idx_avatars_negative_fetched;
             DROP INDEX idx_calls_started;
             DROP INDEX idx_messages_sender_jid;
             DROP INDEX idx_messages_expires_at;",
        )
        .unwrap();
    store.migrate().unwrap();
    let names: Vec<String> = {
        let mut stmt = store
            .conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'index' ORDER BY name")
            .unwrap();
        let rows = stmt.query_map([], |row| row.get::<_, String>(0)).unwrap();
        rows.collect::<Result<Vec<_>, _>>().unwrap()
    };
    for expected in [
        "idx_messages_chat_time",
        "idx_messages_starred",
        "idx_chat_labels_chat",
        "idx_message_labels_chat_message",
        "idx_avatars_negative_fetched",
        "idx_calls_started",
        "idx_messages_sender_jid",
        "idx_messages_expires_at",
    ] {
        assert!(names.iter().any(|name| name == expected), "{expected} healed: {names:?}");
    }
    // A second migrate on the healed archive is a no-op
    // that keeps the version and the indexes.
    store.migrate().unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
}

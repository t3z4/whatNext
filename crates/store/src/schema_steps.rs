//! The migration steps that need more than a column or a
//! table: the index-building steps of the ladder in
//! [`super::Store::migrate`], split out of `schema.rs` so
//! the ladder and the open path stay readable in one file.

use super::*;

/// The index-building ladder steps (v19 to v22): each runs
/// its step function and stamps the next version in the
/// caller's transaction, so the step and its version bump
/// commit together like every other rung.
pub(crate) fn migrate_index_step(
    tx: &rusqlite::Transaction<'_>,
    version: i64,
) -> Result<(), StoreError> {
    match version {
        18 => migrate_search_index(tx)?,
        19 => migrate_read_indexes(tx)?,
        20 => migrate_label_indexes(tx)?,
        21 => migrate_prune_indexes(tx)?,
        _ => return Err(StoreError::BadSchemaVersion(version)),
    }
    tx.execute_batch(&format!("PRAGMA user_version = {};", version + 1))?;
    Ok(())
}

/// The stored definition of index `name`, or `None` when
/// the archive does not carry it. The heal pass compares
/// the definition instead of blindly rebuilding: dropping
/// and recreating a healthy index on every open would tax
/// every launch with a full index build.
fn index_sql(tx: &rusqlite::Transaction<'_>, name: &str) -> Result<Option<String>, StoreError> {
    use rusqlite::OptionalExtension;
    Ok(tx
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'index' AND name = ?1",
            params![name],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten())
}

/// Whether `table` has `column`. The probe reads zero rows
/// for a missing table, so it covers that case too: a
/// migration step whose table or column never arrived can
/// skip its DDL instead of failing the open. table_xinfo,
/// not table_info: the latter hides generated columns, so
/// the sender_jid probe would read a present column as
/// missing and skip its index forever.
pub(crate) fn column_exists(
    tx: &rusqlite::Transaction<'_>,
    table: &str,
    column: &str,
) -> Result<bool, StoreError> {
    Ok(tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_xinfo(?1) WHERE name = ?2)",
        params![table, column],
        |row| row.get(0),
    )?)
}

/// The v19 step: the trigram full-text index over
/// `search_text`. Search was a substring scan over every row
/// (8.8 s at 1M messages in the 0.6.0 baseline), so its cost
/// tracked archive size instead of hit count. An
/// external-content FTS5 table with the trigram tokenizer
/// indexes every 3-character substring of `search_text`,
/// which turns a phrase MATCH into the same substring test
/// the scan ran, served from the index. `columnsize = 0`:
/// nothing ranks by bm25, so the per-column size table is
/// dead weight. Triggers keep the index in step with the
/// content table; the update trigger skips rewrites that
/// leave `search_text` unchanged (a re-sync upsert of the
/// same message), which would otherwise pay a delete plus
/// insert in the index for no change. The rebuild populates
/// the index from the rows already archived, in the same
/// transaction, so a crash mid-migration retries the whole
/// step instead of leaving a half-built index at the new
/// version. A file with no `search_text` column (see
/// [`add_column_if_missing`]) has nothing to index and skips
/// the DDL, like the v15 and v17 index steps.
pub(crate) fn migrate_search_index(tx: &rusqlite::Transaction<'_>) -> Result<(), StoreError> {
    if column_exists(tx, "messages", "search_text")? {
        // Already whole: the heal pass in `migrate` runs
        // this on every open, and a rebuild of a healthy
        // index would tax every launch for nothing. Any
        // missing piece (the table or a trigger) recreates
        // the structures and rebuilds, because rows written
        // while a trigger was gone are not in the index.
        let pieces: i64 = tx.query_row(
            "SELECT COUNT(*) FROM sqlite_master
             WHERE name IN ('messages_fts', 'messages_fts_ai',
                            'messages_fts_ad', 'messages_fts_au')",
            [],
            |row| row.get(0),
        )?;
        if pieces == 4 {
            return Ok(());
        }
        tx.execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
                search_text,
                content = 'messages',
                content_rowid = 'rowid',
                tokenize = 'trigram',
                columnsize = 0
            );
            CREATE TRIGGER IF NOT EXISTS messages_fts_ai
            AFTER INSERT ON messages BEGIN
                INSERT INTO messages_fts (rowid, search_text)
                VALUES (new.rowid, new.search_text);
            END;
            CREATE TRIGGER IF NOT EXISTS messages_fts_ad
            AFTER DELETE ON messages BEGIN
                INSERT INTO messages_fts (messages_fts, rowid, search_text)
                VALUES ('delete', old.rowid, old.search_text);
            END;
            CREATE TRIGGER IF NOT EXISTS messages_fts_au
            AFTER UPDATE OF search_text ON messages
            WHEN old.search_text IS NOT new.search_text BEGIN
                INSERT INTO messages_fts (messages_fts, rowid, search_text)
                VALUES ('delete', old.rowid, old.search_text);
                INSERT INTO messages_fts (rowid, search_text)
                VALUES (new.rowid, new.search_text);
            END;
            INSERT INTO messages_fts (messages_fts) VALUES ('rebuild');",
        )?;
    }
    Ok(())
}

/// The v15 and v17 indexes, recreated by the heal pass
/// when missing: sender renames seek `sender_jid`, the
/// expiry pass seeks `expires_at` among timed rows.
pub(crate) fn migrate_sender_expiry_indexes(
    tx: &rusqlite::Transaction<'_>,
) -> Result<(), StoreError> {
    if column_exists(tx, "messages", "sender_jid")? {
        tx.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_messages_sender_jid
                ON messages (sender_jid);",
        )?;
    }
    if column_exists(tx, "messages", "expires_at")? {
        tx.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_messages_expires_at
                ON messages (expires_at) WHERE expires_at != 0;",
        )?;
    }
    Ok(())
}

/// The v20 step: indexes for the archive-wide reads that
/// previously scanned every message row. The starred panel
/// filters on one flag bit and the sticker index matches a
/// payload substring; both are selective (a small share of
/// rows), so each gets a partial index holding only its
/// matching rows, in the newest-first order the read
/// returns. The per-chat index gains the row id its reads
/// order by, so a page or a full chat read is served in
/// index order instead of sorting the chat's rows to break
/// timestamp ties. Measured on a synthetic 200,000-message
/// archive: the starred read went from 12.5 ms to 0.3 ms
/// and the sticker scan from 92.9 ms to 2.0 ms. Each index
/// is skipped when a partial archive lacks the columns it
/// needs, like the v15 and v17 index steps.
pub(crate) fn migrate_read_indexes(tx: &rusqlite::Transaction<'_>) -> Result<(), StoreError> {
    if column_exists(tx, "messages", "id")? && column_exists(tx, "messages", "timestamp")? {
        if column_exists(tx, "messages", "chat_jid")? {
            // Recreate only when missing or still in the
            // pre-v20 shape without the id tiebreak; the
            // heal pass runs this on every open.
            let current = index_sql(tx, "idx_messages_chat_time")?;
            if !current.as_deref().is_some_and(|sql| sql.contains("timestamp, id")) {
                tx.execute_batch(
                    "DROP INDEX IF EXISTS idx_messages_chat_time;
                     CREATE INDEX idx_messages_chat_time
                        ON messages (chat_jid, timestamp, id);",
                )?;
            }
        }
        if column_exists(tx, "messages", "flags")? {
            // The predicate spells the starred bit out as a
            // literal: `starred_messages` states it the same
            // way, and a bound parameter could not prove the
            // query stays inside this partial index.
            tx.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_messages_starred
                    ON messages (timestamp DESC, id DESC)
                    WHERE flags & 8 != 0;",
            )?;
        }
        if column_exists(tx, "messages", "data")? {
            // The predicate is the exact substring test
            // `sticker_refs_by_filehash` runs, so the planner
            // can prove the read stays inside the index.
            tx.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_messages_sticker
                    ON messages (timestamp DESC)
                    WHERE data LIKE '%\"sticker_ref\"%';",
            )?;
        }
    }
    Ok(())
}

/// The v21 step: indexes behind the label-association
/// cleanup. The association primary keys lead with
/// `label_id`, but deletion and rekey look associations up
/// by the row they name (`chat_jid`, and `message_id` for
/// messages), which the keys cannot seek: every cleanup
/// scanned every association in the archive, and the bulk
/// paths repeated that scan per removed message inside the
/// write transaction. A file without the association
/// tables (see [`add_column_if_missing`]) has nothing to
/// index and skips the DDL.
pub(crate) fn migrate_label_indexes(tx: &rusqlite::Transaction<'_>) -> Result<(), StoreError> {
    if column_exists(tx, "chat_labels", "chat_jid")? {
        tx.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_chat_labels_chat
                ON chat_labels (chat_jid);",
        )?;
    }
    if column_exists(tx, "message_labels", "chat_jid")?
        && column_exists(tx, "message_labels", "message_id")?
    {
        tx.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_message_labels_chat_message
                ON message_labels (chat_jid, message_id);",
        )?;
    }
    Ok(())
}

/// The v22 step: indexes behind the open-time prunes.
/// The avatar prune filters on `fetched_at` among negative
/// rows only, which no index covered, so every open scanned
/// the avatar table (picture blobs included) to find the
/// aged negatives; the partial index holds exactly the
/// negative rows, keyed by fetch time. The calls index
/// gains the `id` tiebreak its readers order by, so the
/// history read and the cap prune walk it in order instead
/// of sorting. A file without the tables (see
/// [`add_column_if_missing`]) skips the DDL.
pub(crate) fn migrate_prune_indexes(tx: &rusqlite::Transaction<'_>) -> Result<(), StoreError> {
    if column_exists(tx, "avatars", "fetched_at")? && column_exists(tx, "avatars", "bytes")? {
        tx.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_avatars_negative_fetched
                ON avatars (fetched_at) WHERE bytes IS NULL;",
        )?;
    }
    if column_exists(tx, "calls", "started_at")? && column_exists(tx, "calls", "id")? {
        let current = index_sql(tx, "idx_calls_started")?;
        if !current.as_deref().is_some_and(|sql| sql.contains("started_at DESC, id DESC")) {
            tx.execute_batch(
                "DROP INDEX IF EXISTS idx_calls_started;
                 CREATE INDEX idx_calls_started ON calls (started_at DESC, id DESC);",
            )?;
        }
    }
    Ok(())
}

/// Runs one `ALTER TABLE ... ADD COLUMN` unless the table
/// already has the column.
///
/// Migration steps must converge from states the ladder itself
/// did not produce: a file whose `user_version` disagrees with
/// its actual tables (a pre-versioning archive, a downgraded or
/// hand-repaired file) would otherwise fail every launch with
/// "duplicate column name" and never open again. The version
/// bookkeeping stays honest: the step still records its version
/// bump in the same transaction, it just tolerates its own
/// effects already being present.
pub(crate) fn add_column_if_missing(
    tx: &rusqlite::Transaction<'_>,
    table: &str,
    column: &str,
    ddl: &str,
) -> Result<(), StoreError> {
    // A table the ladder never created for this file (an
    // archive from before the table existed, carried forward
    // by version bumps alone) has no column to add: the step
    // is moot for it, and the ALTER would fail the whole
    // migration with "no such table".
    let table_exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        rusqlite::params![table],
        |row| row.get(0),
    )?;
    if !table_exists {
        return Ok(());
    }
    let exists = {
        // table_xinfo, not table_info: table_info hides
        // generated columns, so a step adding one (v15) would
        // look unapplied forever and die on its own column.
        let mut stmt = tx.prepare(&format!("PRAGMA table_xinfo({table})"))?;
        let names = stmt.query_map([], |row| row.get::<_, String>(1))?;
        names.collect::<Result<Vec<String>, _>>()?
    };
    if !exists.iter().any(|name| name == column) {
        tx.execute_batch(ddl)?;
    }
    Ok(())
}

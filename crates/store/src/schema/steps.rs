//! The v14 label and quick-reply migration step, called
//! by the ladder in schema.rs (split from schema.rs).

use crate::StoreError;

/// The v14 step: labels and synced business quick replies.
/// v14: labels and synced business quick
/// replies. Both are account state that
/// app-state sync replays at link time; the
/// tables are their local persistence, so
/// the sets render at launch and a change
/// made offline-visible survives a restart
/// like every other synced chat state.
/// Quick reply keywords ride as a JSON
/// array in one column: they are a small
/// ordered list, never queried by content.
pub(super) fn migrate_label_tables(tx: &rusqlite::Transaction<'_>) -> Result<(), StoreError> {
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS labels (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL DEFAULT '',
            color INTEGER NOT NULL DEFAULT 0,
            predefined_id INTEGER
        );
        CREATE TABLE IF NOT EXISTS chat_labels (
            label_id TEXT NOT NULL,
            chat_jid TEXT NOT NULL,
            PRIMARY KEY (label_id, chat_jid)
        );
        CREATE TABLE IF NOT EXISTS message_labels (
            label_id TEXT NOT NULL,
            chat_jid TEXT NOT NULL,
            message_id TEXT NOT NULL,
            PRIMARY KEY (label_id, chat_jid, message_id)
        );
        CREATE TABLE IF NOT EXISTS quick_replies (
            id TEXT PRIMARY KEY,
            shortcut TEXT NOT NULL DEFAULT '',
            message TEXT NOT NULL DEFAULT '',
            keywords TEXT NOT NULL DEFAULT '[]',
            count INTEGER NOT NULL DEFAULT 0
        );",
    )?;
    Ok(())
}

/// The v13 step: the chat-lock flag joins the other
/// chat-actions state on the chat row, so a locked chat
/// stays locked (and hidden) across restarts.
pub(super) fn migrate_locked_column(tx: &rusqlite::Transaction<'_>) -> Result<(), StoreError> {
    crate::schema_steps::add_column_if_missing(
        tx,
        "chats",
        "locked",
        "ALTER TABLE chats ADD COLUMN locked INTEGER NOT NULL DEFAULT 0",
    )
}

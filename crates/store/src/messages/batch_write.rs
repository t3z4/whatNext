//! The batch message write: many rows under one commit,
//! with a corrupt stored row isolated from the rest of its
//! batch (see `upsert_messages`).

use backend::LiveMessage;

use crate::{Store, StoreError};

impl Store {
    /// Inserts or replaces many message rows in a single
    /// transaction. A history-sync burst can carry thousands
    /// of upserts; paying one commit per row made the burst
    /// the slowest part of linking. Every row lands or none
    /// does, with one exception: a row whose stored payload
    /// no longer decodes is skipped alone, so one corrupt
    /// row cannot hold the rest of the batch hostage.
    ///
    /// # Errors
    /// [`StoreError`] on SQLite failures, and the first
    /// [`StoreError::CorruptData`] met, reported after the
    /// rest of the batch has committed.
    pub fn upsert_messages(&self, msgs: &[(LiveMessage, i64)]) -> Result<(), StoreError> {
        self.note_revision();
        let tx = self.conn.unchecked_transaction()?;
        // Each row writes under its own savepoint: a row
        // whose stored payload does not decode is rolled
        // back alone (its stored bytes stay untouched, per
        // the refusal in write_message), the remaining rows
        // commit, and the first corruption is reported to
        // the caller after the commit. Any other error
        // still aborts the whole batch.
        let mut first_corrupt: Option<StoreError> = None;
        for (msg, flags) in msgs {
            // Cached statements: the savepoint pair runs per
            // row, so re-parsing it per row taxed every
            // history-sync burst for no benefit.
            tx.prepare_cached("SAVEPOINT upsert_row")?.execute([])?;
            match Self::write_message(&tx, msg, *flags) {
                Ok(()) => {
                    tx.prepare_cached("RELEASE upsert_row")?.execute([])?;
                }
                Err(e @ StoreError::CorruptData { .. }) => {
                    tx.prepare_cached("ROLLBACK TO upsert_row")?.execute([])?;
                    tx.prepare_cached("RELEASE upsert_row")?.execute([])?;
                    if first_corrupt.is_none() {
                        first_corrupt = Some(e);
                    }
                }
                Err(e) => return Err(e),
            }
        }
        tx.commit()?;
        self.note_write_commit();
        match first_corrupt {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}

/// The kind and body a message row stores: a view-once
/// caption is sealed out of the archive, split from
/// `write_message`.
pub(super) fn sealed_kind_body(msg: &LiveMessage) -> (Option<backend::LiveMessageKind>, &str) {
    // A view-once message's caption is part of its sealed
    // payload: the live mirror keeps it (the viewer shows it
    // with the media itself), but the archive must not. A
    // view-once row is stored with an empty body and an
    // empty kind caption; the kind and the view-once flag
    // survive, so after a restart the message still renders
    // as the view-once placeholder, with no caption left to
    // leak. Rows written before this rule are scrubbed by
    // the one-time pass in `init` (they are identifiable:
    // the flag is part of the stored data).
    let stored_kind = match &msg.kind {
        backend::LiveMessageKind::Text => None,
        backend::LiveMessageKind::Media { media, seconds, size_bytes, .. } if msg.view_once => {
            Some(backend::LiveMessageKind::Media {
                media: *media,
                caption: String::new(),
                seconds: *seconds,
                size_bytes: *size_bytes,
            })
        }
        other => Some(other.clone()),
    };
    let stored_body = if msg.view_once { "" } else { msg.body.as_str() };
    (stored_kind, stored_body)
}

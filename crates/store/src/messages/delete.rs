//! Message deletion: single, batch, expiry, and whole-chat
//! removal, with the freed pages reclaimed (split from
//! messages.rs).

use rusqlite::params;

use crate::{Store, StoreError, FLAG_KEPT, FLAG_STARRED};

impl Store {
    /// Deletes one stored message. Returns whether a row
    /// existed. The deletion is physical, not just logical:
    /// `secure_delete` zeroes the freed page in the database
    /// file, and the WAL is truncated so the frames written
    /// before the deletion do not keep the body for the rest
    /// of the session. (The freed page itself is dropped by
    /// the next mass deletion's VACUUM.) Single deletions like
    /// a delete-for-me landing from another device take this
    /// path; the disappearing-messages expiry pass removes its
    /// whole catch through [`Store::delete_messages`] instead,
    /// so a pass pays one commit and one reclaim, not one per
    /// message.
    ///
    /// # Errors
    /// [`StoreError`] on SQLite failures.
    pub fn delete_message(&self, chat_jid: &str, id: &str) -> Result<bool, StoreError> {
        self.note_revision();
        let tx = self.conn.unchecked_transaction()?;
        let changed = tx.execute(
            "DELETE FROM messages WHERE chat_jid = ?1 AND id = ?2",
            params![chat_jid, id],
        )?;
        // The message's label associations go with the row,
        // in the same transaction.
        tx.execute(
            "DELETE FROM message_labels WHERE chat_jid = ?1 AND message_id = ?2",
            params![chat_jid, id],
        )?;
        tx.commit()?;
        if changed > 0 {
            self.checkpoint_truncate()?;
        }
        Ok(changed > 0)
    }

    /// Deletes many stored messages, given as (chat JID,
    /// message id) pairs, in a single transaction, and
    /// reclaims what they freed (WAL truncation plus VACUUM;
    /// see [`Store::delete_chat`] for why mass deletions pay
    /// for the rewrite). Returns how many rows existed. An
    /// empty batch is a no-op, matching
    /// [`Store::upsert_messages`].
    ///
    /// # Errors
    /// [`StoreError`] on SQLite failures.
    pub fn delete_messages(&self, keys: &[(String, String)]) -> Result<usize, StoreError> {
        self.note_revision();
        if keys.is_empty() {
            return Ok(0);
        }
        let tx = self.conn.unchecked_transaction()?;
        let mut deleted = 0;
        {
            // Cached statements for the whole batch: the
            // per-key `execute` re-parsed the same SQL for
            // every pair in the batch.
            let mut stmt =
                tx.prepare_cached("DELETE FROM messages WHERE chat_jid = ?1 AND id = ?2")?;
            let mut labels = tx.prepare_cached(
                "DELETE FROM message_labels WHERE chat_jid = ?1 AND message_id = ?2",
            )?;
            for (chat_jid, id) in keys {
                deleted += stmt.execute(params![chat_jid, id])?;
                labels.execute(params![chat_jid, id])?;
            }
        }
        tx.commit()?;
        if deleted > 0 {
            self.reclaim_deleted()?;
        }
        Ok(deleted)
    }

    /// Deletes every stored message whose disappearing timer
    /// has run out: `expires_at` set and at or before `now`
    /// (Unix seconds, the same clock
    /// [`core::model::Message::is_expired`] reads), with the
    /// kept bit clear. A kept message is the
    /// one exemption the feature itself defines: its owner
    /// chose to keep it past its timer, so it survives until
    /// they remove it.
    ///
    /// This pass is the archive-side half of expiry. The app's
    /// expiry mechanisms work from the session mirror, so a row
    /// the mirror no longer retains (older than the seed and
    /// retention window) is registered nowhere and no mirror
    /// check can ever reach it; left to those mechanisms alone
    /// it would stay in the archive, readable in every
    /// archive-fed surface, for as long as the archive lives.
    /// Deleting by the row's own stamp here makes the archive
    /// honor the timer on its own, independent of what any
    /// session happens to hold. A pass that removed anything
    /// reclaims the freed space like the other mass deletions:
    /// an expired body lingering in a free page would not be
    /// expiry. Returns the removed rows' (chat JID, message
    /// id) pairs: deleting a row is only half of expiry, and
    /// the caller removes each row's saved download and
    /// cached playback file by the identity returned here.
    ///
    /// # Errors
    /// [`StoreError`] on SQLite failures.
    pub fn delete_expired_messages(&self, now: u64) -> Result<Vec<(String, String)>, StoreError> {
        self.note_revision();
        let tx = self.conn.unchecked_transaction()?;
        // One statement deletes and reports the catch: the
        // select-then-delete-per-row form paid a second index
        // probe and a fresh statement parse for every expired
        // row, which is the whole cost of a large catch-up
        // pass after the archive sat closed past many timers.
        // The label associations of the removed rows go in
        // the same transaction, through one cached statement.
        let removed: Vec<(String, String)> = {
            let mut stmt = tx.prepare(
                "DELETE FROM messages
                 WHERE expires_at != 0 AND expires_at <= ?1 AND (flags & ?2) = 0
                 RETURNING chat_jid, id",
            )?;
            let rows = stmt
                .query_map(params![i64::try_from(now).unwrap_or(i64::MAX), FLAG_KEPT], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })?;
            rows.collect::<Result<_, _>>()?
        };
        {
            let mut stmt = tx.prepare_cached(
                "DELETE FROM message_labels WHERE chat_jid = ?1 AND message_id = ?2",
            )?;
            for (chat_jid, id) in &removed {
                stmt.execute(params![chat_jid, id])?;
            }
        }
        tx.commit()?;
        if !removed.is_empty() {
            self.reclaim_deleted_or_log("expiring messages");
        }
        Ok(removed)
    }

    /// Deletes a chat's stored messages while keeping the chat
    /// row itself. A chat cleared on another device empties
    /// here the way it empties there: `up_to` bounds the clear
    /// to messages stamped at or before it (Unix seconds;
    /// `None` clears everything), and `keep_starred` spares
    /// rows whose flags carry [`FLAG_STARRED`], the clearing
    /// device's keep-starred choice. Returns the removed
    /// rows' message ids: the caller removes each row's
    /// saved download and cached playback file by the
    /// identity returned here. A clear
    /// that removed anything reclaims the freed space like
    /// [`Store::delete_chat`] does.
    ///
    /// # Errors
    /// [`StoreError`] on SQLite failures.
    pub fn delete_chat_messages(
        &self,
        chat_jid: &str,
        keep_starred: bool,
        up_to: Option<i64>,
    ) -> Result<Vec<String>, StoreError> {
        self.note_revision();
        let tx = self.conn.unchecked_transaction()?;
        let mut removed: Vec<String> = Vec::new();
        {
            let mut stmt = tx.prepare(
                "SELECT id FROM messages
                 WHERE chat_jid = ?1
                   AND (?2 IS NULL OR timestamp <= ?2)
                   AND (?3 = 0 OR (flags & ?4) = 0)",
            )?;
            let rows = stmt.query_map(
                params![chat_jid, up_to, i64::from(keep_starred), FLAG_STARRED],
                |row| row.get::<_, String>(0),
            )?;
            for row in rows {
                removed.push(row?);
            }
        }
        for id in &removed {
            tx.execute(
                "DELETE FROM message_labels WHERE chat_jid = ?1 AND message_id = ?2",
                params![chat_jid, id],
            )?;
        }
        tx.execute(
            "DELETE FROM messages
             WHERE chat_jid = ?1
               AND (?2 IS NULL OR timestamp <= ?2)
               AND (?3 = 0 OR (flags & ?4) = 0)",
            params![chat_jid, up_to, i64::from(keep_starred), FLAG_STARRED],
        )?;
        tx.commit()?;
        if !removed.is_empty() {
            self.reclaim_deleted_or_log("clearing chat messages");
        }
        Ok(removed)
    }
}

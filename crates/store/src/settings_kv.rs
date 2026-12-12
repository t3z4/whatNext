//! Key-value settings persisted in the archive's
//! `store_meta` table.

use super::*;

impl Store {
    /// The persisted blocked-chat set (chat ids), or `None` when
    /// no set has ever been stored in this archive. The
    /// distinction matters to the caller: a stored empty set is
    /// the server's word that nothing is blocked, while `None`
    /// means the archive has nothing to say and a legacy copy
    /// elsewhere (the legacy settings file) may still need
    /// migrating in. See [`BLOCKED_CHATS_KEY`] for why the set
    /// lives here and not in the settings file.
    ///
    /// # Errors
    /// [`StoreError`] on SQLite failures or a stored value that
    /// is not the JSON array [`Store::set_blocked_chats`] wrote.
    pub fn blocked_chats(&self) -> Result<Option<Vec<u64>>, StoreError> {
        match self.meta_raw(BLOCKED_CHATS_KEY)? {
            None => Ok(None),
            Some(raw) => Ok(Some(parse_meta_json(&raw)?)),
        }
    }

    /// Replaces the persisted blocked-chat set. Called whenever
    /// the set changes locally and whenever the server's
    /// connect-time blocklist is adopted, so the stored copy
    /// always mirrors the last known truth.
    ///
    /// # Errors
    /// [`StoreError`] on SQLite failures.
    pub fn set_blocked_chats(&self, ids: &[u64]) -> Result<(), StoreError> {
        self.set_meta_raw(BLOCKED_CHATS_KEY, &meta_json(ids)?)
    }

    /// The persisted blocked-JID set, empty when no
    /// set has ever been stored. See
    /// [`BLOCKED_JIDS_KEY`] for why the addresses live
    /// in the encrypted archive.
    ///
    /// # Errors
    /// [`StoreError`] on SQLite failures or a stored
    /// value that is not the JSON array
    /// [`Store::set_blocked_jids`] wrote.
    pub fn blocked_jids(&self) -> Result<Vec<String>, StoreError> {
        self.meta_string_set(BLOCKED_JIDS_KEY)
    }

    /// Replaces the persisted blocked-JID set. Called
    /// whenever the set changes locally and whenever
    /// the server's blocklist is adopted, so the
    /// stored copy always mirrors the last known
    /// truth.
    ///
    /// # Errors
    /// [`StoreError`] on SQLite failures.
    pub fn set_blocked_jids(&self, jids: &[String]) -> Result<(), StoreError> {
        self.set_meta_string_set(BLOCKED_JIDS_KEY, jids)
    }

    /// Reads one raw `store_meta` value: the string under
    /// `key`, or `None` when the key was never written.
    fn meta_raw(&self, key: &str) -> Result<Option<String>, StoreError> {
        let raw: Option<String> = self
            .conn
            .prepare_cached("SELECT value FROM store_meta WHERE key = ?1")?
            .query_row(params![key], |row| row.get(0))
            .map(Some)
            .or_else(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                other => Err(other),
            })?;
        Ok(raw)
    }

    /// Writes one raw `store_meta` value, replacing what the
    /// key held.
    pub(crate) fn set_meta_raw(&self, key: &str, raw: &str) -> Result<(), StoreError> {
        // Sync re-adopts the same sets at every connect;
        // the guard leaves an unchanged value untouched
        // instead of rewriting its page each time.
        self.conn
            .prepare_cached(
                "INSERT INTO store_meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value
                 WHERE store_meta.value IS NOT excluded.value",
            )?
            .execute(params![key, raw])?;
        Ok(())
    }

    /// Reads one string-set value from `store_meta`: the JSON
    /// array under `key`, or an empty vec when the key was
    /// never written. Shared by the synced sticker favorites,
    /// whose callers have no use for the never-written
    /// distinction the blocked set's reader preserves.
    fn meta_string_set(&self, key: &str) -> Result<Vec<String>, StoreError> {
        let Some(raw) = self.meta_raw(key)? else {
            return Ok(Vec::new());
        };
        parse_meta_json(&raw)
    }

    /// Writes one string-set value to `store_meta`, replacing
    /// what the key held.
    fn set_meta_string_set(&self, key: &str, values: &[String]) -> Result<(), StoreError> {
        self.set_meta_raw(key, &meta_json(values)?)
    }

    /// The persisted synced sticker favorites: the filehashes
    /// the app-state sync marks favorite, in stored order.
    /// Empty when no set has ever been stored.
    ///
    /// # Errors
    /// [`StoreError`] on SQLite failures or a stored value
    /// that is not the JSON array the setter wrote.
    pub fn sticker_favorites(&self) -> Result<Vec<String>, StoreError> {
        self.meta_string_set(STICKER_FAVORITES_KEY)
    }

    /// Replaces the persisted synced sticker favorites.
    /// Called on every sync-driven change, so the stored copy
    /// always mirrors the last known set.
    ///
    /// # Errors
    /// [`StoreError`] on SQLite failures.
    pub fn set_sticker_favorites(&self, filehashes: &[String]) -> Result<(), StoreError> {
        self.set_meta_string_set(STICKER_FAVORITES_KEY, filehashes)
    }

    /// The persisted synced recent-sticker removals, as
    /// (filehash, cutoff) pairs: a removal suppresses the
    /// filehash's archived sticker occurrences at or before
    /// its cutoff, and a later occurrence revives the sticker.
    /// A value written before cutoffs
    /// existed is a plain array of filehashes; those entries
    /// read back with a `None` cutoff, for the caller to
    /// resolve against the archive scan. Empty when none have
    /// ever been stored.
    ///
    /// # Errors
    /// [`StoreError`] on SQLite failures or a stored value
    /// that is neither the pair array the setter wrote nor
    /// the legacy string array.
    pub fn recent_sticker_removal_cutoffs(&self) -> Result<Vec<(String, Option<i64>)>, StoreError> {
        let Some(raw) = self.meta_raw(RECENT_STICKER_REMOVALS_KEY)? else {
            return Ok(Vec::new());
        };
        parse_recent_sticker_removals(&raw)
    }

    /// Replaces the persisted synced recent-sticker removals
    /// with the (filehash, cutoff) pairs given.
    ///
    /// # Errors
    /// [`StoreError`] on SQLite failures.
    pub fn set_recent_sticker_removal_cutoffs(
        &self,
        removals: &[(String, i64)],
    ) -> Result<(), StoreError> {
        self.set_meta_raw(RECENT_STICKER_REMOVALS_KEY, &meta_json(removals)?)
    }
}

/// Maps a JSON codec failure onto the store error the
/// `store_meta` readers and writers have always reported, so
/// every key-value setting fails the same way.
fn meta_json_error(e: serde_json::Error) -> StoreError {
    StoreError::Sqlite(rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}

/// Parses one stored `store_meta` JSON value.
fn parse_meta_json<T: serde::de::DeserializeOwned>(raw: &str) -> Result<T, StoreError> {
    serde_json::from_str(raw).map_err(meta_json_error)
}

/// Serializes one `store_meta` JSON value for storage.
fn meta_json<T: serde::Serialize + ?Sized>(value: &T) -> Result<String, StoreError> {
    serde_json::to_string(value).map_err(meta_json_error)
}

/// Parses the stored recent-sticker removals value: the
/// current (filehash, cutoff) pair array, or the legacy plain
/// filehash array whose entries read back with a `None`
/// cutoff. Any other shape is an error, never a silent empty
/// set, so a corrupt value cannot quietly revive removed
/// stickers.
fn parse_recent_sticker_removals(raw: &str) -> Result<Vec<(String, Option<i64>)>, StoreError> {
    let invalid = |what: &str| {
        StoreError::Sqlite(rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            what.to_owned(),
        ))))
    };
    let value: serde_json::Value = parse_meta_json(raw)?;
    let array = value.as_array().ok_or_else(|| invalid("the removals value is not an array"))?;
    let mut out = Vec::new();
    for entry in array {
        match entry {
            serde_json::Value::String(hash) => out.push((hash.clone(), None)),
            serde_json::Value::Array(pair) if pair.len() == 2 => {
                let hash =
                    pair[0].as_str().ok_or_else(|| invalid("a removal pair without a filehash"))?;
                let cutoff =
                    pair[1].as_i64().ok_or_else(|| invalid("a removal pair without a cutoff"))?;
                out.push((hash.to_owned(), Some(cutoff)));
            }
            _ => return Err(invalid("a removal entry of no known shape")),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removal_pairs_parse_with_their_cutoffs() {
        let parsed = parse_recent_sticker_removals(r#"[["hash-a", 1700000000], ["hash-b", -5]]"#)
            .expect("pair array parses");
        assert_eq!(
            parsed,
            [("hash-a".to_owned(), Some(1_700_000_000)), ("hash-b".to_owned(), Some(-5))]
        );
    }

    #[test]
    fn legacy_removal_hashes_parse_without_cutoffs() {
        let parsed =
            parse_recent_sticker_removals(r#"["hash-a", "hash-b"]"#).expect("legacy array parses");
        assert_eq!(parsed, [("hash-a".to_owned(), None), ("hash-b".to_owned(), None)]);
    }

    #[test]
    fn mixed_removal_shapes_parse_entry_by_entry() {
        let parsed = parse_recent_sticker_removals(r#"["hash-a", ["hash-b", 42]]"#)
            .expect("mixed array parses");
        assert_eq!(parsed, [("hash-a".to_owned(), None), ("hash-b".to_owned(), Some(42))]);
    }

    #[test]
    fn malformed_removal_values_are_errors_not_empty_sets() {
        for raw in [
            "not json",
            r#"{"hash-a": 1}"#,
            "[42]",
            r#"[["hash-a"]]"#,
            r#"[["hash-a", 1, 2]]"#,
            "[[42, 1]]",
            r#"[["hash-a", "soon"]]"#,
            r#"[["hash-a", 1.5]]"#,
        ] {
            assert!(parse_recent_sticker_removals(raw).is_err(), "rejects {raw}");
        }
    }
}

//! Global message search over the archive.

use super::*;

/// One hit of the global message search (design standard
/// section 25): an archived message whose visible text matched
/// the query, with the context the result list renders. The
/// body is the message's own text or its media caption; for an
/// unsupported message it is the payload label, the only text
/// that message has.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    /// JID of the chat the message belongs to.
    pub chat_jid: String,
    /// The message's id inside its chat.
    pub message_id: String,
    /// The sender's display name as archived.
    pub sender: String,
    /// The matched text (message body or media caption).
    pub body: String,
    /// Unix seconds.
    pub timestamp: i64,
    /// Whether the account owner sent the message.
    pub from_me: bool,
}

impl Store {
    /// Global message search over the archive (design standard
    /// section 25): every message, in any chat, whose visible
    /// text contains `query` as a case-insensitive substring,
    /// newest first, at most `limit` hits.
    ///
    /// Only text a reader of the conversation can see counts,
    /// mirroring core's one matcher (`visible_text`): a plain
    /// text message's body, a photo or video's caption, or a
    /// document's file name (a nameless document reads as
    /// "Document", the name the app conversion gives it). Every
    /// other media kind (audio, voice, sticker) has no
    /// searchable text: an audio file's caption slot carries
    /// its format label, not content, and a document never
    /// matches by its caption or body fallback. An unsupported
    /// message is the one exception: its body is its payload
    /// label and that label is the whole of what the message
    /// can say, so it matches on it. Deleted rows and
    /// view-once rows never match either.
    ///
    /// The match runs in SQL over the `search_text` column,
    /// which stores each row's lowercased searchable text from
    /// write time (see `searchable_text`). A needle of three
    /// or more characters goes through the trigram FTS5 index
    /// over that column (schema v19) as a quoted phrase, which
    /// is the same substring test served from the index
    /// instead of a scan of every row; `instr` still verifies
    /// each candidate, so the index can only narrow the rows
    /// read, never change what matches. A shorter needle has
    /// no trigram to look up and keeps the `instr` scan. A
    /// zero-hit search decodes no payloads at all. Only
    /// candidate rows are decoded, to
    /// apply the deleted and view-once rules and to build the
    /// hit; a candidate whose payload does not decode is
    /// corrupt and is skipped, like every other reader skips
    /// it, never matched by its body column. Candidates are
    /// walked in result order until `limit` valid hits are
    /// collected or they run out.
    ///
    /// # Errors
    /// [`StoreError`] on SQLite failures.
    pub fn search_messages(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>, StoreError> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let phrase = fts_phrase(&needle);
        let mut stmt = self.conn.prepare(match phrase {
            Some(_) => {
                "SELECT m.chat_jid, m.id, m.sender, m.body, m.timestamp, m.from_me, m.flags, m.data
                 FROM messages_fts
                 JOIN messages m ON m.rowid = messages_fts.rowid
                 WHERE messages_fts MATCH ?1 AND instr(m.search_text, ?2) > 0 AND (m.flags & ?3) = 0
                 ORDER BY m.timestamp DESC, m.id DESC, m.chat_jid DESC"
            }
            None => {
                "SELECT chat_jid, id, sender, body, timestamp, from_me, flags, data
                 FROM messages
                 WHERE instr(search_text, ?2) > 0 AND (flags & ?3) = 0
                 ORDER BY timestamp DESC, id DESC, chat_jid DESC"
            }
        })?;
        // Deleted rows are filtered in SQL: their payloads
        // never cross into Rust just to be skipped there.
        let rows = stmt.query_map(params![phrase, needle, FLAG_DELETED], |row| {
            let data_text: Option<String> = row.get(7)?;
            let sender: Option<String> = row.get(2)?;
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                sender.unwrap_or_default(),
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, i64>(5)? != 0,
                row.get::<_, i64>(6)?,
                data_text,
            ))
        })?;
        collect_hits(rows, limit)
    }

    /// Every archived message stamped in `[start, end)` unix
    /// seconds, newest first, at most `limit` hits: the
    /// jump-to-date read behind the date filter with no query
    /// standing. The same visibility rules as
    /// [`Store::search_messages`]: deleted and view-once rows
    /// never stand, a corrupt payload is skipped, and a
    /// document reports its file name as the hit text.
    ///
    /// # Errors
    /// [`StoreError`] on SQLite failures.
    pub fn messages_between(
        &self,
        start: i64,
        end: i64,
        limit: usize,
    ) -> Result<Vec<SearchHit>, StoreError> {
        if limit == 0 || end <= start {
            return Ok(Vec::new());
        }
        let mut stmt = self.conn.prepare(
            "SELECT chat_jid, id, sender, body, timestamp, from_me, flags, data
             FROM messages
             WHERE timestamp >= ?1 AND timestamp < ?2 AND (flags & ?3) = 0
             ORDER BY timestamp DESC, id DESC, chat_jid DESC",
        )?;
        let rows = stmt.query_map(params![start, end, FLAG_DELETED], |row| {
            let data_text: Option<String> = row.get(7)?;
            let sender: Option<String> = row.get(2)?;
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                sender.unwrap_or_default(),
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, i64>(5)? != 0,
                row.get::<_, i64>(6)?,
                data_text,
            ))
        })?;
        collect_hits(rows, limit)
    }
}

/// Decode candidate rows into hits under the visibility
/// rules both archive reads share, stopping at `limit`
/// valid hits.
fn collect_hits(
    rows: rusqlite::MappedRows<'_, impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<HitRow>>,
    limit: usize,
) -> Result<Vec<SearchHit>, StoreError> {
    let mut hits = Vec::new();
    for row in rows {
        let (chat_jid, message_id, sender, body, timestamp, from_me, flags, data_text) = row?;
        if flags & FLAG_DELETED != 0 {
            continue;
        }
        let data: MessageData = match data_text.as_deref() {
            None => MessageData::default(),
            Some(text) => match serde_json::from_str(text) {
                Ok(data) => data,
                Err(_) => continue,
            },
        };
        if data.view_once {
            continue;
        }
        // A document hit reports its file name as the
        // hit text: that is the text that matched, and
        // the snippet is built from it.
        let hit_body = match &data.kind {
            Some(backend::LiveMessageKind::Media {
                media: backend::MediaKind::Document, ..
            }) => searchable_text(&body, &data).unwrap_or(body),
            _ => body,
        };
        hits.push(SearchHit { chat_jid, message_id, sender, body: hit_body, timestamp, from_me });
        if hits.len() >= limit {
            break;
        }
    }
    Ok(hits)
}

/// One candidate row as both archive reads select it.
type HitRow = (String, String, String, String, i64, bool, i64, Option<String>);

/// The FTS5 phrase for one normalized search needle, or
/// `None` when the needle is too short for the trigram index
/// and the caller keeps the substring scan. The trigram
/// tokenizer indexes 3-character substrings, so it can only
/// answer needles at least that long (counted in characters,
/// not bytes, so a two-character needle in a multibyte script
/// still scans). The needle rides as a quoted FTS5 phrase
/// (embedded quotes doubled, the FTS5 escaping rule), which
/// keeps every other character literal: `%`, `_`, `-` and
/// spaces match as themselves, exactly as the scan matched
/// them.
fn fts_phrase(needle: &str) -> Option<String> {
    (needle.chars().count() >= 3).then(|| format!("\"{}\"", needle.replace('"', "\"\"")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_needles_stay_on_the_substring_scan() {
        assert_eq!(fts_phrase(""), None);
        assert_eq!(fts_phrase("a"), None);
        assert_eq!(fts_phrase("ze"), None);
        assert_eq!(fts_phrase("über").as_deref(), Some("\"über\""));
        assert_eq!(fts_phrase("éé"), None, "two characters, four bytes, still scans");
    }

    #[test]
    fn needles_ride_as_quoted_phrases_with_quotes_doubled() {
        assert_eq!(fts_phrase("abc").as_deref(), Some("\"abc\""));
        assert_eq!(fts_phrase("report").as_deref(), Some("\"report\""));
        assert_eq!(fts_phrase("\"café\"").as_deref(), Some("\"\"\"café\"\"\""));
        assert_eq!(fts_phrase("100% done_").as_deref(), Some("\"100% done_\""));
        assert_eq!(fts_phrase("meridian briefing").as_deref(), Some("\"meridian briefing\""));
    }
}

//! Store, whatNext's own chat archive.
//!
//! The protocol library's session store holds device keys and
//! protocol state only; it is not a chat database. This crate is the
//! app's archive: chats and messages, written through from backend
//! events and loaded on start in live mode.
//!
//! - SQLite via `rusqlite` with the bundled SQLCipher engine
//!   (builds the same on Linux, Windows, and macOS).
//! - Schema versioning via `PRAGMA user_version` with explicit
//!   migrations (see [`migrate`]).
//! - **Encrypted at rest**: the archive
//!   and the protocol library's session store are both SQLCipher
//!   databases under one key whose durable home is an owner-only
//!   key file beside the data, mirrored to the OS keyring (see
//!   [`dbkey`]). Archives written by older, plaintext builds are
//!   converted in place on first open ([`encrypt_file_in_place`]).
//! - **Physical deletion**: connections run
//!   with `secure_delete` on, so a deleted row's content is
//!   zeroed as its page is freed instead of lingering in the
//!   file; mass deletions additionally checkpoint and VACUUM
//!   (see [`Store::delete_chat`]), and a one-time purge on first
//!   open clears the free pages archives accumulated before
//!   this discipline existed (see [`Store::open`]).
#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::fmt;
use std::path::Path;

pub mod dbkey;

pub use dbkey::load_or_create_key;

mod chats;
mod media;
mod messages;
mod schema;
mod schema_steps;
mod search;
mod settings_kv;

#[cfg(test)]
#[path = "step3_tests.rs"]
mod step3_tests;

#[cfg(test)]
#[path = "chats_tests.rs"]
mod chats_tests;

#[cfg(test)]
#[path = "views_count_tests.rs"]
mod views_count_tests;

#[cfg(test)]
#[path = "migration_tests.rs"]
mod migration_tests;

#[cfg(test)]
#[path = "lock_tests.rs"]
mod lock_tests;

#[cfg(test)]
#[path = "edge_tests.rs"]
mod edge_tests;

#[cfg(test)]
#[path = "pure_tests.rs"]
mod pure_tests;

pub use search::SearchHit;

use backend::{LiveChat, LiveChatKind, LiveMessage};
use rusqlite::{params, Connection};

/// Errors from the archive store.
#[derive(Debug)]
pub enum StoreError {
    /// Underlying SQLite error.
    Sqlite(rusqlite::Error),
    /// Filesystem error (for example while writing a backup copy).
    Io(std::io::Error),
    /// The database schema is newer than this build understands.
    SchemaTooNew {
        /// The schema version found in the file.
        found: i64,
        /// The newest schema version this build can migrate to.
        supported: i64,
    },
    /// The database carries a schema version this build cannot
    /// interpret at all (negative or otherwise invalid).
    BadSchemaVersion(i64),
    /// One message row's rich payload is not decodable. Named
    /// by chat and message so the failure is diagnosable;
    /// silently treating it as empty would erase the row's
    /// references and thumbnails on the next rewrite.
    CorruptData {
        /// Chat the corrupt row belongs to.
        chat_jid: String,
        /// The corrupt row's message ID.
        id: String,
    },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(e) => write!(f, "archive database error: {e}"),
            Self::Io(e) => write!(f, "archive file error: {e}"),
            Self::BadSchemaVersion(v) => {
                write!(f, "archive schema version {v} is not a version this build understands")
            }
            Self::SchemaTooNew { found, supported } => write!(
                f,
                "archive schema version {found} is newer than this build supports ({supported})"
            ),
            Self::CorruptData { chat_jid, id } => {
                write!(f, "archive message data is corrupt (chat {chat_jid}, message {id})")
            }
        }
    }
}

impl std::error::Error for StoreError {}

/// Bounds how long a connection waits for a held archive
/// lock before surfacing SQLITE_BUSY. More than one
/// connection can hold the same archive (the replay worker
/// beside the session store, a second app instance), and
/// without a timeout a writer that meets a held write lock
/// fails at once instead of waiting out a transaction that
/// is about to commit; five seconds covers a checkpoint or
/// a bulk history write while still surfacing a genuinely
/// stuck lock as an error instead of hanging startup. Set
/// before anything else touches the file: keying, WAL
/// conversion, and the plaintext conversion all read or
/// write under the same lock, so a timeout applied later
/// would arrive after the first failure it exists to
/// prevent. The in-memory archive needs none: its single
/// connection has no contender.
fn apply_busy_timeout(conn: &Connection) -> Result<(), StoreError> {
    conn.execute_batch("PRAGMA busy_timeout = 5000;")?;
    Ok(())
}

/// Applies the SQLCipher key to a fresh connection and proves it
/// by reading the schema: on a wrongly keyed database that read
/// fails, which is exactly the error the caller should surface.
fn apply_key(conn: &Connection, key: &[u8; 32]) -> Result<(), StoreError> {
    apply_busy_timeout(conn)?;
    conn.execute_batch(&format!("PRAGMA key = \"{}\";", dbkey::key_pragma(key)))?;
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))?;
    Ok(())
}

/// Converts a plaintext SQLite database file to a SQLCipher
/// database under `key`, in place. A missing file, an empty file,
/// and a file that does not start with the plaintext SQLite header
/// (already encrypted, or not a database at all) are left alone,
/// so callers can run this unconditionally before opening. Used
/// for the archive itself and, by the app, for the protocol
/// session store before the backend opens it.
///
/// # Errors
/// [`StoreError`] on filesystem or SQLite failures during the
/// conversion; the original file is replaced only after the
/// encrypted copy is complete.
pub fn encrypt_file_in_place(path: &Path, key: &[u8; 32]) -> Result<(), StoreError> {
    use std::io::Read;
    let Ok(mut file) = std::fs::File::open(path) else {
        return Ok(());
    };
    let mut header = [0u8; 16];
    let is_plaintext = file.read_exact(&mut header).is_ok() && &header == b"SQLite format 3\0";
    drop(file);
    if !is_plaintext {
        return Ok(());
    }
    let mut tmp_name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    tmp_name.push(".encrypting");
    let tmp = path.with_file_name(tmp_name);
    let _ = std::fs::remove_file(&tmp);
    {
        let conn = Connection::open(path)?;
        // Fold any WAL frames into the plaintext main file
        // first: the sidecars are removed below before the
        // rename, and a crash in that window must not lose
        // rows that lived only in the WAL.
        let _ = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        apply_busy_timeout(&conn)?;
        // `sqlcipher_export` copies schema and data but not the
        // header's `user_version`, which the archive's migration
        // ladder keys on; carry it across explicitly or a legacy
        // database would restart the ladder from zero and collide
        // with its own tables.
        let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        let escaped = tmp.to_string_lossy().replace('\'', "''");
        conn.execute_batch(&format!(
            "ATTACH DATABASE '{escaped}' AS encrypted KEY \"{}\";",
            dbkey::key_pragma(key)
        ))?;
        conn.query_row("SELECT sqlcipher_export('encrypted')", [], |_| Ok(()))?;
        conn.execute_batch(&format!("PRAGMA encrypted.user_version = {version};"))?;
        conn.execute_batch("DETACH DATABASE encrypted;")?;
    }
    // The export read the plaintext database through its
    // connection, write-ahead log included; the sidecars of both
    // files are spent once the connections are closed.
    for suffix in ["-wal", "-shm", "-journal"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        let _ = std::fs::remove_file(format!("{}{suffix}", tmp.display()));
    }
    // The encrypted copy must be durable before it replaces
    // the plaintext original: without the fsync a crash can
    // rename an empty or torn file over the only copy, the
    // same discipline the key file writer follows.
    // A writable handle: on Windows a read-only handle
    // cannot flush file buffers, so File::open would make
    // every conversion fail before the rename there.
    std::fs::OpenOptions::new()
        .write(true)
        .open(&tmp)
        .and_then(|f| f.sync_all())
        .map_err(StoreError::Io)?;
    std::fs::rename(&tmp, path).map_err(StoreError::Io)?;
    #[cfg(unix)]
    {
        // A bare filename's parent is the empty path; the
        // directory to sync is the current one.
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        if let Ok(dir) = std::fs::File::open(parent) {
            let _ = dir.sync_all();
        }
    }
    Ok(())
}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sqlite(e)
    }
}

impl From<std::io::Error> for StoreError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// The newest schema version this build migrates to.
pub const SCHEMA_VERSION: i64 = 22;

/// `store_meta` key recording that the one-time freelist purge
/// (see [`Store::open`]) has run for this archive. The purge
/// rewrites the whole file, so it must happen exactly once per
/// archive, not on every startup; the flag is written only
/// after the purge completes, so a crash mid-purge simply
/// retries on the next open.
const FREELIST_PURGED_KEY: &str = "freelist_purged";

/// `store_meta` key recording that the one-time view-once
/// caption scrub has run for this archive. Same discipline as
/// [`FREELIST_PURGED_KEY`]: exactly once per archive, flag
/// written only after the scrub completes.
const VIEW_ONCE_CAPTIONS_SCRUBBED_KEY: &str = "view_once_captions_scrubbed";

/// `store_meta` key holding the persisted blocked-chat set (a
/// JSON array of chat ids). The set lives in this encrypted
/// archive rather than in the plaintext settings file: a chat id
/// is a fast non-cryptographic hash of a phone-number JID, and
/// the phone-number space is small enough to reverse by
/// dictionary, so the settings file would hand anyone who copies
/// it the user's blocked phone numbers. The
/// server's blocklist, fetched at every connect, stays the
/// source of truth; this copy only covers the time before that
/// fetch lands.
const BLOCKED_CHATS_KEY: &str = "blocked_chats";

/// The `store_meta` key of the blocked-JID set: the
/// full addresses, as a JSON array of strings, for
/// shells whose blocked page lists and unblocks
/// contacts with no roster row. It lives in the
/// encrypted archive for the same reason
/// [`BLOCKED_CHATS_KEY`] does, only more so: these
/// are the phone numbers themselves.
const BLOCKED_JIDS_KEY: &str = "blocked_jids";

/// The `store_meta` key of the synced sticker favorites set:
/// the filehashes the account's app-state sync marks as
/// favorite stickers, as a JSON array of strings. The set
/// lives in the archive (not the settings file) for the same
/// reason the blocked set does: it is account data the sync
/// owns, persisted beside the messages it describes.
const STICKER_FAVORITES_KEY: &str = "sticker_favorites";

/// The `store_meta` key of the synced recent-sticker removals:
/// the filehashes the app-state sync reports as removed from
/// the recents, as a JSON array of strings. Recents themselves
/// are derived from the archived sticker messages (newest
/// first) minus this set, so only the removals need storing.
const RECENT_STICKER_REMOVALS_KEY: &str = "recent_sticker_removals";

/// Message flag bit 1 was the retired AI-generated marker; the
/// bit stays unassigned so existing archives keep their meaning.
/// Message flag bit: the sender deleted this message for everyone
/// while the archived body was retained locally. No longer set
/// (a revoke now always lands as FLAG_DELETED); the bit stays
/// assigned so existing archives keep their meaning.
pub const FLAG_DELETED_BY_SENDER: i64 = 2;
/// Message flag bit: the message was deleted for everyone and the
/// body replaced by the placeholder.
pub const FLAG_DELETED: i64 = 4;

/// Message flag: I starred this message.
pub const FLAG_STARRED: i64 = 8;

/// Message flag: this message is pinned in its chat.
pub const FLAG_PINNED_MESSAGE: i64 = 16;

/// Message flag: this view-once message has been opened. Once
/// opened it stays opened, so the state is persisted with the
/// message instead of living only in the session.
pub const FLAG_VIEW_ONCE_OPENED: i64 = 32;

/// Message flag: this disappearing message is kept in the chat
/// (keep in chat). A kept message does not disappear when its
/// timer runs out, so the state persists with the message like
/// the star and pin flags.
pub const FLAG_KEPT: i64 = 64;

/// Message flag: this incoming voice note has been played.
/// Once played it stays played, so the state is persisted
/// with the message like the view-once opened flag, instead
/// of living only in the playback session.
pub const FLAG_PLAYED: i64 = 128;

/// The rich payload of one message, stored as JSON in the
/// `messages.data` column (schema v2). Absence (NULL) means a plain
/// text message with no extras.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct MessageData {
    #[serde(default)]
    kind: Option<backend::LiveMessageKind>,
    /// The author's JID, archived with the message so actions
    /// that must name the author (a group reaction above all)
    /// still work on history after a restart, not only on
    /// messages seen live this session. Rows written before
    /// this field existed read back as None.
    #[serde(default)]
    sender_jid: Option<String>,
    #[serde(default)]
    reactions: Vec<(String, u32)>,
    #[serde(default)]
    my_reaction: Option<String>,
    #[serde(default)]
    quoted_sender: Option<String>,
    #[serde(default)]
    quoted_body: Option<String>,
    /// The quoted message's protocol ID, archived so the
    /// quote block's jump target survives a restart like the
    /// excerpt does. Rows written before this field existed
    /// read back as None.
    #[serde(default)]
    quoted_id: Option<String>,
    #[serde(default)]
    link_preview: Option<backend::LivePreview>,
    #[serde(default)]
    edited: bool,
    #[serde(default)]
    forwarded: bool,
    /// The wire forwarding chain length, archived so the
    /// "Forwarded many times" label survives a restart.
    #[serde(default)]
    forwarding_score: u32,
    #[serde(default)]
    view_once: bool,
    /// A photo's re-download reference, archived with the message
    /// so its bytes stay fetchable in later sessions. Dropped for
    /// a view-once photo once its single view has been spent (see
    /// [`Store::clear_photo_ref`]).
    #[serde(default)]
    photo_ref: Option<backend::PhotoRef>,
    /// A voice message's re-download reference, archived with the
    /// message so the note stays fetchable for playback in later
    /// sessions.
    #[serde(default)]
    voice_ref: Option<backend::VoiceRef>,
    /// A video's re-download reference, archived with the message
    /// so its bytes stay fetchable in later sessions. Dropped for
    /// a view-once video once its single view has been spent (see
    /// [`Store::clear_video_ref`]).
    #[serde(default)]
    video_ref: Option<backend::VideoRef>,
    /// A video's embedded JPEG thumbnail (a real frame of the
    /// video), archived with the message so its bubble and
    /// viewer can present the video's own image in later
    /// sessions without fetching its bytes. Dropped together
    /// with the reference for a view-once video once its view
    /// has been spent.
    #[serde(default)]
    video_thumbnail: Option<Vec<u8>>,
    /// A video's hosted poster reference, archived with the
    /// message so the poster stays fetchable in later sessions
    /// for videos whose payload carried no embedded thumbnail.
    /// Dropped together with the video reference for a view-once
    /// video once its single view has been spent (see
    /// [`Store::clear_video_ref`]): the poster is a real frame
    /// of the sealed content.
    #[serde(default)]
    poster_ref: Option<backend::PosterRef>,
    /// A video's wire-stated frame width, archived with the
    /// message so its tile can take the video's own proportions
    /// in later sessions before any bytes are fetched.
    #[serde(default)]
    video_width: Option<u32>,
    /// A video's wire-stated frame height. See
    /// [`MessageData::video_width`].
    #[serde(default)]
    video_height: Option<u32>,
    /// A voice note's wire waveform bytes, archived with the
    /// message so its bubble renders the sender's own waveform
    /// in later sessions, never a locally invented shape.
    #[serde(default)]
    voice_waveform: Option<Vec<u8>>,
    /// The JIDs the message mentions, archived so the app can
    /// keep resolving them to display names after a restart.
    #[serde(default)]
    mentions: Vec<String>,
    /// A photo's embedded JPEG thumbnail (the photo itself at
    /// preview fidelity), archived like the video thumbnail so
    /// the tile can paint the message's own image in later
    /// sessions without fetching its bytes.
    #[serde(default)]
    photo_thumbnail: Option<Vec<u8>>,
    /// A sticker's re-download reference, archived with the
    /// message so its bytes stay fetchable in later sessions.
    #[serde(default)]
    sticker_ref: Option<backend::StickerRef>,
    /// A video's GIF flag, archived with the message so the
    /// clip still loops in later sessions.
    #[serde(default)]
    gif_playback: bool,
    /// A sticker's animation flags, archived with the message
    /// so its badge stays honest in later sessions.
    #[serde(default)]
    sticker_animated: bool,
    /// A sticker's Lottie flag. See [`MessageData::sticker_animated`].
    #[serde(default)]
    sticker_lottie: bool,
    /// A sticker's embedded static frame, archived with the
    /// message (a Lottie sticker's only picture).
    #[serde(default)]
    sticker_thumbnail: Option<Vec<u8>>,
    /// A document's re-download reference, archived with the
    /// message so a document received in an earlier session
    /// stays downloadable after a restart. Dropped for a
    /// view-once document once its single view has been spent
    /// (see [`Store::clear_document_ref`]).
    #[serde(default)]
    document_ref: Option<backend::DocumentRef>,
    /// A document's own file name, archived with the message
    /// in its own field (the kind's caption slot holds only
    /// the sender's caption).
    #[serde(default)]
    document_name: Option<String>,
    /// A document's stated page count.
    #[serde(default)]
    document_page_count: Option<u32>,
    /// A document's embedded JPEG thumbnail, archived with
    /// the message so its card can present the document's own
    /// preview image in later sessions.
    #[serde(default)]
    document_thumbnail: Option<Vec<u8>>,
    /// A location's embedded map snapshot, archived with the
    /// message so its card can present the place's own picture
    /// in later sessions.
    #[serde(default)]
    location_thumbnail: Option<Vec<u8>>,
    /// A poll's creation secret, archived with the poll so the
    /// app can hand it back to the backend in later sessions
    /// (votes are encrypted under it; without it the poll could
    /// neither be voted on nor tallied after a restart). It sits
    /// in this encrypted archive, never in plaintext settings.
    #[serde(default)]
    poll_secret: Option<Vec<u8>>,
    /// A poll's creator JID, archived alongside the secret (the
    /// vote key derivation needs both).
    #[serde(default)]
    poll_creator: Option<String>,
    /// A poll's latest ballot per voter, `(voter JID, selected
    /// option indices)`, as aggregated by the app. Kept so a
    /// voter's changed vote after a restart replaces their old
    /// ballot instead of counting twice.
    #[serde(default)]
    poll_ballots: Vec<(String, Vec<usize>)>,
    /// An event's creation secret, archived with the event so
    /// the app can hand it back to the backend in later
    /// sessions (responses are encrypted under it; without it
    /// the event could neither be answered nor tallied after a
    /// restart). It sits in this encrypted archive, never in
    /// plaintext settings.
    #[serde(default)]
    event_secret: Option<Vec<u8>>,
    /// An event's creator JID, archived alongside the secret
    /// (the response key derivation needs both).
    #[serde(default)]
    event_creator: Option<String>,
    /// An event's latest response per responder, `(responder
    /// JID, response)`, as aggregated by the app. Kept so a
    /// responder's changed answer after a restart replaces
    /// their old one instead of counting twice.
    #[serde(default)]
    event_ballots: Vec<(String, backend::EventRsvp)>,
    /// The sender's verified business name, when the payload
    /// stated one; the app badges the chat from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    verified_name: Option<String>,
    /// Synced delivery state of an outgoing message,
    /// archived so read ticks survive a restart. Merges are
    /// monotonic: a rewrite never lowers it.
    #[serde(default)]
    delivery: Option<backend::DeliveryState>,
    /// For a channel comment: the protocol ID of the post it
    /// comments on, archived so the thread linkage survives a
    /// restart like the message itself does. Rows written
    /// before this field existed read back as None.
    #[serde(default)]
    comment_parent_id: Option<String>,
    /// Channel post view count (admins only), archived so the
    /// eye counter survives a restart; old rows read `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    views_count: Option<u64>,
}

/// One stored profile picture row: (picture_id, bytes,
/// fetched_at). Bytes are `None` on a negative row (the identity
/// has no picture, or privacy refused it).
pub type AvatarRow = (Option<String>, Option<Vec<u8>>, i64);

/// [`Store::messages_reporting`] result: the decoded rows plus
/// the IDs of rows skipped because their payload was corrupt.
pub type MessagesReport = (Vec<(LiveMessage, i64)>, Vec<String>);

/// One row of the full avatar listing: the identity's JID plus
/// its [`AvatarRow`].
pub type AvatarListing = (String, Option<String>, Option<Vec<u8>>, i64);

/// The archive store: one SQLite file, versioned schema.
pub struct Store {
    conn: Connection,
    /// Archive write commit units issued so far (see
    /// [`Store::write_commit_count`]).
    write_commits: std::sync::atomic::AtomicU64,
    /// Content revision (see [`Store::revision`]).
    revision: std::sync::atomic::AtomicU64,
}

/// The searchable text of one stored row, under the same
/// rules `search_messages` has always used: a plain text
/// row's body, a photo or video's caption, a document's file
/// name (a nameless document reads as "Document", the name
/// the app conversion gives it), or an unsupported row's body
/// (its payload label, the whole of what it can say). Every
/// other kind has no searchable text.
fn searchable_text(body: &str, data: &MessageData) -> Option<String> {
    match &data.kind {
        None => Some(body.to_owned()),
        Some(backend::LiveMessageKind::Text) => Some(body.to_owned()),
        Some(backend::LiveMessageKind::Media { media: backend::MediaKind::Document, .. }) => Some(
            data.document_name
                .clone()
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| "Document".to_owned()),
        ),
        Some(backend::LiveMessageKind::Media {
            media: backend::MediaKind::Photo | backend::MediaKind::Video,
            caption,
            ..
        }) => Some(caption.clone()),
        Some(backend::LiveMessageKind::Media { .. }) => None,
        Some(backend::LiveMessageKind::Unsupported(_)) => Some(body.to_owned()),
        Some(_) => None,
    }
}

/// The stored `search_text` value for one row: its searchable
/// text lowercased, or the empty string when it has none.
fn search_text_value(body: &str, data: &MessageData) -> String {
    searchable_text(body, data).map(|text| text.to_lowercase()).unwrap_or_default()
}

impl Store {
    /// How many archive write commit units this store has issued
    /// on the event-application write paths: one unit per write
    /// statement executed outside an explicit transaction (each
    /// is its own SQLCipher commit), and one unit per batched
    /// call however many rows it carries. The instrumented
    /// methods are the chat and message writers, the delivery,
    /// flag and tally writers, the two renames and the call
    /// recorder; user-action writers (labels, favorites, deletes)
    /// are not counted. The counter exists so sync-burst costs
    /// are measurable in tests and diagnostics instead of argued
    /// about; it is a store-API measure, not a raw SQLite one.
    pub fn write_commit_count(&self) -> u64 {
        self.write_commits.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Test support for other crates' tests: runs one raw
    /// SQL batch against the archive so a downstream test can
    /// put the store into a state its public writers cannot
    /// produce (a corrupt message payload, a missing table)
    /// and watch the code under test react to the resulting
    /// read or write failure. No production code calls this.
    ///
    /// # Errors
    /// [`StoreError`] on SQLite failures.
    #[doc(hidden)]
    pub fn test_support_execute(&self, sql: &str) -> Result<(), StoreError> {
        self.conn.execute_batch(sql)?;
        Ok(())
    }

    /// Records one issued write commit unit (see
    /// [`Store::write_commit_count`]).
    fn note_write_commit(&self) {
        self.write_commits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// The archive's content revision: bumped by every
    /// write that can change what a search over the archive
    /// returns (message and chat writes, renames, flag
    /// writes, deletions), so a reader can key a cache on
    /// the content it actually read instead of on its query
    /// alone. Unlike the write-commit counter above, this
    /// one also counts user-action writers such as deletes:
    /// it versions content, not sync cost.
    pub fn revision(&self) -> u64 {
        self.revision.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Records one content-changing write (see
    /// [`Store::revision`]).
    fn note_revision(&self) {
        self.revision.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// Flushes the WAL into the database file and truncates
    /// it to zero length, so frames written before a
    /// deletion do not linger for the rest of the session.
    /// The pragma reports (busy, log, checkpointed): busy
    /// means a reader still pins the WAL and the frames
    /// were not dropped, so it is an error, never a silent
    /// success claiming a physical deletion that never
    /// happened.
    pub(crate) fn checkpoint_truncate(&self) -> Result<(), StoreError> {
        let busy: i64 =
            self.conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
        if busy != 0 {
            return Err(StoreError::Sqlite(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
                Some("wal checkpoint could not truncate: a reader holds the archive".to_owned()),
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "checkpoint_tests.rs"]
mod checkpoint_tests;

#[cfg(test)]
#[path = "encrypt_tests.rs"]
mod encrypt_tests;

#[cfg(test)]
#[path = "export_tests.rs"]
mod export_tests;

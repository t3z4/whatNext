//! Live [`BackendPort`] adapter over the real backend contract.
//!
//! [`LiveBackend`] owns the two channels [`backend::spawn_backend`]
//! hands the UI: it drains real [`backend::BackendEvent`]s into a
//! local cache, serves the port's synchronous snapshots from that
//! cache, and translates port mutations back into real
//! [`backend::BackendCommand`]s. The same adapter runs against the
//! real WhatsApp session and against [`backend::FakeBackend`],
//! because both speak the one contract; nothing in here knows
//! which implementation is on the other end of the channels.
//!
//! Mapping rules, kept honest where the two vocabularies differ:
//!
//! * Identity: the wire keys chats, channels, and communities by
//!   JID and messages, statuses, and calls by protocol id string.
//!   The port keys everything by small numeric ids, so the adapter
//!   interns each wire identity to a stable numeric id for the
//!   life of the session and keeps the reverse map for commands.
//!   Ids are session-local and never persisted.
//! * Time: the wire carries unix seconds, the port model carries
//!   whole minutes. Snapshots divide by 60, so sub-minute ordering
//!   inside one minute falls back to the numeric id, which is
//!   assigned in arrival order.
//! * Fields the wire does not carry stay empty or zero instead of
//!   being invented: a chat subtitle only appears once a presence
//!   event names it, a channel's unread count and last post come
//!   from its roster chat row, a community's unread count is the
//!   sum of its subgroup chats, and a call's peer name is the chat
//!   title when the roster knows it, else the raw JID.
//! * Fields the port model cannot carry are dropped at this
//!   boundary and listed in `PARITY.md`: media references and
//!   thumbnails, poll and event payloads beyond a text label,
//!   channel and broadcast chat kinds (the model has only direct
//!   and group), the sending delivery rung, and every settings
//!   field that is local app preference rather than account state.
//!
//! Reads are `&self` snapshots, so they cannot drain the event
//! channel. The shell calls [`LiveBackend::poll`] (or
//! [`crate::backend::BackendPort::drain_events`], which polls first) once per
//! frame before rendering, the same cadence the egui app drains
//! its backend channel at. Mutations poll first too, so a command
//! never acts on a cache the wire has already moved past.
//!
//! Global search is the one read the event cache cannot answer
//! honestly, because it must cover the whole archive, not just
//! this session's upserts. It runs through an injected
//! [`ArchiveSearch`] closure shaped exactly like the store's
//! `search_messages` result; with the `archive` feature,
//! [`store_search`] builds that closure from a real
//! `store::Store`. Without a closure, search falls back to the
//! cached messages only and says so in `PARITY.md`.

use std::sync::Arc;


/// One archive search hit, field for field the store crate's
/// `SearchHit`: the matched message plus the chat it lives in.
/// The adapter interns `chat_jid` and `message_id` into port ids
/// and fills the chat name from its roster cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveHit {
    pub chat_jid: String,
    pub message_id: String,
    pub sender: String,
    pub body: String,
    /// Unix seconds, as the archive stores it.
    pub timestamp: i64,
    pub from_me: bool,
}

/// Archive search as the adapter consumes it: query plus hit
/// limit in, newest-first hits out, mirroring
/// `Store::search_messages`. A closure, not the store type
/// itself, so the default build carries no store dependency (see
/// the `archive` feature note in this crate's `Cargo.toml`).
pub type ArchiveSearch = Arc<dyn Fn(&str, usize) -> Vec<ArchiveHit> + Send + Sync>;

/// Binds archive search to a real [`store::Store`]. Store errors
/// degrade to no hits rather than failing the port read, which
/// has no error channel; the egui app surfaces archive errors
/// through its own error state, and the GPUI shell will do the
/// same once it owns the store handle.
#[cfg(feature = "archive")]
#[must_use]
pub fn store_search(store: Arc<store::Store>) -> ArchiveSearch {
    Arc::new(move |query, limit| {
        store
            .search_messages(query, limit)
            .map(|hits| {
                hits.into_iter()
                    .map(|hit| ArchiveHit {
                        chat_jid: hit.chat_jid,
                        message_id: hit.message_id,
                        sender: hit.sender,
                        body: hit.body,
                        timestamp: hit.timestamp,
                        from_me: hit.from_me,
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

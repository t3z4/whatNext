//! Event batching: the per-frame event batch, its deferred store writes and tally writes, and the chat sort cadence. Split out of `live/mod.rs` under the module fences successor-swap pattern (see MODULES.md).

use super::*;

/// The chat-list sort decision for one batch flush, as a pure function so the cadence is testable without a session:
/// returns whether this flush sorts, and the flushes-since-sort counter to carry into the next flush. A forced sort (a sync
/// completion) and any flush outside a sync episode always sort and reset the counter; inside an episode the counter advances
/// and only every [`SYNC_SORT_FLUSH_INTERVAL`]-th flush sorts.
pub(crate) fn chat_sort_cadence(
    syncing: bool,
    force: bool,
    flushes_since_sort: u32,
) -> (bool, u32) {
    if force || !syncing {
        return (true, 0);
    }
    let next = flushes_since_sort + 1;
    if next >= SYNC_SORT_FLUSH_INTERVAL {
        (true, 0)
    } else {
        (false, next)
    }
}

/// One step of the batch flush, in the order the flush runs them. The flush is resumable: it advances this
/// cursor as it works and stops between work units when the frame budget is spent, so a flush that does not finish in
/// one frame continues at the cursor on the next, in the same order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum FlushStep {
    /// Sort each touched chat's messages and rebuild its
    /// position index.
    #[default]
    SortMessages,
    /// Write the batch's merged chat rows.
    ChatUpserts,
    /// Apply the batch's favorite flags.
    Favorites,
    /// Write the batch's message upserts.
    StoreWrites,
    /// Write the batch's delivery advances.
    DeliveryWrites,
    /// Write the batch's poll tallies.
    PollTallies,
    /// Write the batch's event tallies.
    EventTallies,
    /// Write the rows of chats whose unread badge changed.
    ChatRows,
    /// Apply the batch's deferred message-row updates.
    DeferredWrites,
    /// Sort the chat list (subject to the sync cadence).
    SortChats,
    /// Rebuild the open conversation.
    Conversation,
    /// Nothing left: the flush is complete.
    Done,
}

/// Side effects deferred while one batch of backend events is being applied, coalesced to once per batch by
/// `App::finish_event_batch`. Without this, every upsert in a burst paid a full sort of its chat's messages, a full sort of
/// the chat list, a full clone of the open conversation and its own archive transaction: quadratic work on the UI thread.
#[derive(Default)]
pub(crate) struct EventBatch {
    /// True between the first and the last event of a batch.
    pub(crate) active: bool,
    /// Chats whose message vec a batch upsert appended to; each is sorted once when the batch finishes. Order inside the batch
    /// does not matter: every in-batch reader of a chat's messages (echo matching, receipts, reactions, edits) looks messages
    /// up by ID or by minimum timestamp, never by position.
    pub(crate) unsorted_chats: std::collections::HashSet<u64>,
    /// The chat list needs its one sort for this batch.
    pub(crate) chats_dirty: bool,
    /// The open conversation needs its one rebuild for this batch.
    pub(crate) conversation_dirty: bool,
    /// Message upserts whose archive write is deferred to the
    /// batch flush, which writes them in a single transaction.
    /// Flags are NOT captured here: they are resolved from the
    /// session's flag map at flush time, so a star or revoke that
    /// lands later in the same batch is part of the stored row,
    /// exactly as if each write had happened in event order.
    /// The one exception is a message this same flush's trim
    /// drains before the write step runs: the trim removes its
    /// flag-map entry, so its word is snapshotted into
    /// [`Self::trimmed_flags`] at drain time and the write step
    /// prefers the snapshot for it.
    pub(crate) store_writes: Vec<LiveMessage>,
    /// Flag words of the messages this batch's trim has drained
    /// so far, recorded by `trim_chat_window` at the moment each
    /// row leaves the mirror (the word as the flag map held it
    /// then, zero included: presence in this map is what marks
    /// the word as final). The flush's write step resolves a
    /// drained message's flags from here instead of the live
    /// flag map, whose entry the trim removed; entries are
    /// consumed by that step, and any left over die with the
    /// batch reset. Not flush work in itself: see
    /// [`Self::has_queued_work`]. One exception: the keep bit
    /// is not final in the snapshot, because a keep can land
    /// after the drain in the live flag map; the write step
    /// and the expiry purge both take a missing keep bit from
    /// the live word.
    pub(crate) trimmed_flags: std::collections::HashMap<u64, i64>,
    /// Poll tally states produced by vote events in this batch.
    /// They are full snapshots (counts, my votes, ballots) taken
    /// from the mirror as each vote was applied, and the flush
    /// writes them after the batch's upserts, so a vote on a poll
    /// whose creation upsert sits in the same batch still lands
    /// on an existing row, and the last snapshot wins.
    pub(crate) poll_tally_writes: Vec<PollTallyWrite>,
    /// Event tally states produced by response events in this
    /// batch, with the same snapshot contract as
    /// [`Self::poll_tally_writes`]: the flush writes them after
    /// the batch's upserts and the last snapshot wins.
    pub(crate) event_tally_writes: Vec<EventTallyWrite>,
    /// Chats whose unread badge a batch upsert raised. The
    /// badge lives in the mirror, but the archive row must carry
    /// the same count (a restart reloads from the archive), so
    /// the flush writes these chats' rows from the mirror once
    /// per batch instead of once per message.
    pub(crate) chat_rows_dirty: std::collections::HashSet<u64>,
    /// Chat rows a batch chat upsert merged, queued instead of
    /// written one commit per event (a first link
    /// delivers around a thousand). The flush writes them first,
    /// deduplicated per chat with the last queued row winning,
    /// so the archive sees the same final row the old immediate
    /// writes produced, in one transaction.
    pub(crate) chat_upserts: Vec<LiveChat>,
    /// Delivery advances a batch's receipts proved, queued
    /// instead of written one commit per protocol ID.
    /// The flush writes them after the batch's message
    /// upserts, deduplicated per message with the strongest
    /// state winning, in one transaction.
    pub(crate) delivery_writes: Vec<(String, String, backend::DeliveryState)>,
    /// The strongest delivery state each message reached inside
    /// this batch, recorded where the advance happens (a message
    /// upsert's merged state, a receipt). The flush overlays it
    /// on the batch's recorded upsert copies, replacing the old
    /// full-mirror rescan that rebuilt this map from every
    /// message on every flush.
    pub(crate) delivery_overlay: HashMap<u64, backend::DeliveryState>,
    /// Favorite flags a batch's FavoritesSync set, queued
    /// instead of written during the batch: `set_chat_favorite`
    /// is an UPDATE against the chat row, and a row whose first
    /// upsert is still queued in this same batch does not exist
    /// yet when the sync event applies, so the immediate write
    /// silently landed nowhere. The flush applies these after
    /// the batch's chat upserts, in event order.
    pub(crate) favorite_writes: Vec<(String, bool)>,
    /// Store UPDATEs against message rows that an event in this
    /// batch produced, queued for the same reason as
    /// `favorite_writes`: a sender rename, an event edit, a
    /// media path or a video thumbnail that lands while the
    /// message's own upsert is still queued would UPDATE a row
    /// that does not exist yet, and the flush's upsert would
    /// then overwrite with the pre-update copy. The flush
    /// applies these last, after every upsert and delivery
    /// write, in event order.
    pub(crate) deferred_writes: Vec<DeferredStoreWrite>,
    /// The flush step the next `finish_event_batch` call resumes
    /// at. While a flush is unfinished this cursor and
    /// the queues above hold its remaining work; event
    /// application never starts a newer batch until the cursor
    /// reaches `Done`, so a later batch can never overtake an
    /// unfinished flush.
    pub(crate) flush_step: FlushStep,
    /// True while a flush stopped mid-way on the frame budget
    /// and still holds work. The next frame's drain continues
    /// the flush before it applies any newer event.
    pub(crate) flush_pending: bool,
    /// A sort of the chat list is owed regardless of the sync
    /// cadence: set when a sync completion lands in this batch,
    /// because the order the list settles into at the end of an
    /// episode must be the fully sorted one.
    pub(crate) force_chat_sort: bool,
    /// Flushes that requested a chat-list sort since the sort
    /// last ran, carried across batches for the sync cadence
    /// (see [`chat_sort_cadence`]). This is cadence bookkeeping,
    /// not flush work: it survives the per-batch reset.
    pub(crate) flushes_since_sort: u32,
}

/// One store UPDATE against a message row, deferred to the
/// batch flush (see [`EventBatch::deferred_writes`]).
pub(crate) enum DeferredStoreWrite {
    /// `store.rename_sender`: a sender's stored labels take a
    /// resolved name.
    RenameSender {
        /// The sender whose labels are rewritten.
        sender_jid: String,
        /// The resolved display name.
        name: String,
    },
    /// `store.set_event_fields`: an event message's edited
    /// fields.
    SetEventFields {
        /// Chat the event message lives in.
        chat_jid: String,
        /// Protocol ID of the event message.
        message_id: String,
        /// Edited event name.
        name: String,
        /// Edited description.
        description: String,
        /// Edited start (unix seconds).
        start_time: i64,
        /// Edited end (unix seconds).
        end_time: i64,
        /// Edited location.
        location: String,
        /// Edited join link.
        join_link: String,
        /// Whether the event is a scheduled call.
        scheduled_call: bool,
        /// Whether extra guests are allowed.
        extra_guests: bool,
        /// Whether the event is canceled.
        canceled: bool,
        /// The edited event's body (its preview text).
        body: String,
    },
    /// `store.set_message_body`: a text message's edited
    /// body.
    SetMessageBody {
        /// Chat the edited message lives in.
        chat_jid: String,
        /// Protocol ID of the edited message.
        message_id: String,
        /// The edited body.
        body: String,
    },
    /// `store.set_message_reactions`: a message's reaction
    /// summary and my own reaction, as the reaction updates
    /// established them.
    SetMessageReactions {
        /// Chat the reacted message lives in.
        chat_jid: String,
        /// Protocol ID of the reacted message.
        message_id: String,
        /// The (emoji, count) summary.
        reactions: Vec<(String, u32)>,
        /// My own reaction, when I hold one.
        my_reaction: Option<String>,
    },
    /// No store write of its own: a marker the flush's
    /// StoreWrites step queues once per chat whose message
    /// upserts it landed, so the DeferredWrites step can
    /// check whether the archive's newest row for the chat
    /// is one the mirror cannot name.
    PreviewRecheck {
        /// Chat whose upserts landed in this flush.
        chat_jid: String,
    },
    /// `store.update_media_direct_path`: a media message's
    /// direct download path.
    MediaDirectPath {
        /// Chat the media message lives in.
        chat_jid: String,
        /// Protocol ID of the media message.
        message_id: String,
        /// The direct path the server reported.
        direct_path: String,
    },
    /// `store.set_video_thumbnail`: a video message's poster
    /// bytes.
    VideoThumbnail {
        /// Chat the video message lives in.
        chat_jid: String,
        /// Protocol ID of the video message.
        message_id: String,
        /// The poster image bytes.
        bytes: Vec<u8>,
    },
}

impl EventBatch {
    /// Records one delivery advance into the batch overlay,
    /// keeping the strongest state per message.
    pub(crate) fn record_delivery(&mut self, msg_id: u64, state: backend::DeliveryState) {
        let slot = self.delivery_overlay.entry(msg_id).or_insert(state);
        *slot = backend::DeliveryState::max_opt(Some(*slot), Some(state)).unwrap_or(state);
    }

    /// Whether any deferred side effect is still queued. The
    /// flush consults this before it may call itself done:
    /// while a flush sits pending between frames the
    /// batch stays active, so a side path can queue fresh work
    /// into a step the cursor already passed, and that work must
    /// send the flush around again instead of being dropped
    /// with the reset.
    pub(crate) fn has_queued_work(&self) -> bool {
        !self.unsorted_chats.is_empty()
            || self.chats_dirty
            || self.conversation_dirty
            || !self.store_writes.is_empty()
            || !self.poll_tally_writes.is_empty()
            || !self.event_tally_writes.is_empty()
            || !self.chat_rows_dirty.is_empty()
            || !self.chat_upserts.is_empty()
            || !self.delivery_writes.is_empty()
            || !self.favorite_writes.is_empty()
            || !self.deferred_writes.is_empty()
            || self.force_chat_sort
    }
}

/// One poll's aggregated tally state, on its way to the archive:
/// per-option counts, my votes, and the per-voter ballots they
/// were derived from.
pub(crate) struct PollTallyWrite {
    /// Chat JID the poll lives in.
    pub(crate) chat_jid: String,
    /// Protocol ID of the poll message.
    pub(crate) message_id: String,
    /// Per-option vote counts, in option order.
    pub(crate) counts: Vec<u32>,
    /// Option indices I voted for.
    pub(crate) my_votes: Vec<usize>,
    /// Latest ballot per voter.
    pub(crate) ballots: Vec<(String, Vec<usize>)>,
}

/// One event's aggregated tally state, on its way to the
/// archive: the three counts, my response, and the
/// per-responder ballots they were derived from.
pub(crate) struct EventTallyWrite {
    /// Chat JID the event lives in.
    pub(crate) chat_jid: String,
    /// Protocol ID of the event message.
    pub(crate) message_id: String,
    /// Responses counted Going.
    pub(crate) going: u32,
    /// Responses counted Maybe.
    pub(crate) maybe: u32,
    /// Responses counted Not going.
    pub(crate) not_going: u32,
    /// My current response, when I have answered.
    pub(crate) my_rsvp: Option<backend::EventRsvp>,
    /// Latest response per responder.
    pub(crate) ballots: Vec<(String, backend::EventRsvp)>,
}

/// One chat's older-history fetch state within a session
/// (design standard section 22).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HistoryFetch {
    /// A page request is outstanding with the phone.
    Fetching,
    /// The phone's history for this chat is exhausted: the
    /// completion marker arrived, or a page came back empty.
    /// Latched for the session; scrolling never re-asks.
    Exhausted,
}

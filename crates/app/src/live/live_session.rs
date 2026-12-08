//! The live session value: channels, link state and the live data mirrors, plus the archive load snapshots it hands over. Split out of `live/mod.rs` under the module fences successor-swap pattern (see MODULES.md).

use super::*;

/// One running live session: channels, link state, and the live data
/// mirrors the UI renders.
pub(crate) struct LiveSession {
    pub(crate) channels: BackendChannels,
    pub(crate) status: LinkStatus,
    /// Latest QR matrix to draw, when waiting for a scan.
    pub(crate) qr: Option<QrMatrix>,
    /// When the current QR payload stops being valid, from the
    /// validity window the library reported with it. A payload
    /// past this instant is dead even if nothing else has
    /// happened yet, so the expiry sweep drops it rather than
    /// leaving a dead code on screen (the pairing-code field
    /// below follows the same discipline).
    pub(crate) qr_expires_at: Option<std::time::Instant>,
    /// Latest pairing code, when in code mode.
    pub(crate) pair_code: Option<String>,
    /// When the current pairing code arrived. Pair codes die after
    /// roughly three minutes; the UI must never present a dead code
    /// as live.
    pub(crate) pair_code_at: Option<std::time::Instant>,
    /// The outstanding passkey gate stage, when the server has
    /// gated this link. Cleared when the link completes or the
    /// passkey flow fails.
    pub(crate) passkey: Option<crate::passkey::PasskeyStage>,
    /// The in-app ceremony producing the assertion for the
    /// outstanding gate (see `crate::passkey`): its panel
    /// state and message inbox. Idle unless a ceremony is
    /// running or an assertion was just submitted.
    pub(crate) passkey_ceremony: crate::passkey::CeremonySlot,
    /// Account label reported on connect.
    pub(crate) account: String,
    /// The Meta AI bot chat the server offers this account, as
    /// reported by the backend's connect-time bot directory
    /// read (`BackendEvent::MetaAiOffered`). The rail's Meta AI
    /// entry shows only while this names a chat, and opening
    /// the entry targets it. `None` until a directory read
    /// reports, and after one that offers no bot: no offer, no
    /// entry, never a chat that cannot answer.
    pub(crate) meta_ai_jid: Option<String>,
    /// Wall-clock unix second at which the current connection
    /// came up, restamped on every (re)connect. A message stamped
    /// before it was sent while this client was offline: it
    /// arrives as history sync or catch-up, not live, and must
    /// never raise an OS notification. `None` until the first
    /// connect completes; nothing is live before that either.
    pub(crate) connected_at: Option<i64>,
    /// Catch-up sync state, fed by the backend's sync events:
    /// `syncing` is true from a (re)connect until the backend
    /// reports the sync complete or sync activity goes quiet
    /// (see `poll_backend`), and `synced_once` records that at
    /// least one full catch-up has completed this session (the
    /// chat list's status row reads these; design standard
    /// section 14). The percentage the row may show is kept in
    /// `sync_percent` below under strict honesty rules: only a
    /// number the library actually reported, max-clamped within
    /// the episode, never extrapolated, and 100 reserved for a
    /// real completion event. Phases that report no number keep
    /// the row indeterminate.
    pub(crate) syncing: bool,
    /// The catch-up drain was interrupted before finishing
    /// (the backend's `SyncInterrupted`): the client is not
    /// caught up and the remainder stays queued server-side.
    /// The Settings home paints its conditional sync-paused
    /// warning row while this holds; fresh progress or a
    /// completion clears it.
    pub(crate) sync_paused: bool,
    /// When sync activity was last reported (a connect, a
    /// history chunk, an offline-sync preview). The quiet-window
    /// fallback clears `syncing` when this goes stale, because
    /// the library's completion event covers only the offline
    /// drain and a catch-up can end without it.
    pub(crate) sync_last_activity: Option<std::time::Instant>,
    /// Whether a catch-up sync has completed this session.
    pub(crate) synced_once: bool,
    /// The strongest history-sync progress stamp the library has
    /// reported for the current sync episode, when it reported
    /// one at all. The stamp is the phone's own per-chunk number
    /// with no monotonicity promise, so the session keeps the
    /// maximum and displays it as reported, never extrapolated;
    /// phases that report no number leave this `None` and the
    /// status row stays indeterminate. Set to 100 only by a real
    /// completion event. Reset when a new episode begins.
    pub(crate) sync_percent: Option<u32>,
    /// When the current sync episode truly completed. The status
    /// row shows its short completed state (with the 100 above)
    /// while this is fresh, then clears; a new progress report
    /// cancels the hold because a new episode has begun.
    pub(crate) sync_completed_at: Option<std::time::Instant>,
    /// The episode's reported progress has reached its ceiling
    /// (the max-clamped 99) and sync work is still being
    /// applied after it: the honest "finishing" phase, in which
    /// the remaining work is real but carries no number. Set by
    /// [`LiveSession::note_sync_work_applied`] (the drain notes
    /// every applied event) and by
    /// [`LiveSession::note_app_state_patch`]; cleared on sync
    /// completion, on sync interruption, and when a new episode
    /// begins. Never set from an extrapolated or invented
    /// progress value: it is a phase label, not a number.
    pub(crate) sync_finishing: bool,
    /// Chats whose unread badge a history upsert seeded from the
    /// payload's own count. Their history messages carry the
    /// already-counted marker and must not increment the badge a
    /// second time (the first-link double count).
    pub(crate) seeded_unread: std::collections::HashSet<u64>,
    /// Per-chat message ID to position index over `messages`,
    /// sparing message upserts the linear position scan that
    /// made history filing quadratic per chat. A
    /// validated cache only: every lookup confirms the cached
    /// position still holds the ID and falls back to a scan when
    /// it does not, so a stale entry costs time, never
    /// correctness. Rebuilt whenever a chat's vec is sorted
    /// after mutation; dropped when a vec is mutated anywhere
    /// else.
    pub(crate) msg_index: HashMap<u64, HashMap<u64, usize>>,
    /// Chats whose `msg_index` entry is known to map EVERY row
    /// of the chat's vec (built by a full rebuild and afterwards
    /// maintained by the push and replacement sites that record
    /// their rows). For those chats an index miss proves the
    /// message is absent, so a lookup for a genuinely new
    /// message is O(1) instead of a scan: without this, filing
    /// N new messages into one chat stayed quadratic in scans
    /// even with the index. Any structural mutation that does
    /// not rebuild (a purge, a chat delete, an expiry sweep)
    /// drops the chat from both maps together
    /// (`invalidate_msg_index`), and a partial index built by
    /// incremental inserts is never marked complete.
    pub(crate) msg_index_complete: std::collections::HashSet<u64>,
    /// Numeric chat ID → position in the app's chat list, the
    /// chat counterpart of [`Self::msg_index`]: the batch flush
    /// resolves a queued row's mirror title and builds unread
    /// rows through it instead of scanning the whole list per
    /// row. A validated cache with the same discipline
    /// as the message index: a lookup counts only when the row
    /// at the cached position still carries the ID, and any
    /// doubt falls back to a scan, so a stale entry (a sort or
    /// a removal outside the event path rewrote the list) costs
    /// time, never correctness. Maintained on chat insert and
    /// rebuilt wherever the flush itself reorders or shrinks
    /// the list.
    pub(crate) chat_positions: HashMap<u64, usize>,
    /// Bumped whenever event application changes anything
    /// the chat-list filter reads: a chat inserted or
    /// removed, or any filter-relevant field of a chat row
    /// changed (title, preview, preview sender, unread count,
    /// archived, locked, pinned, favorite, kind), or a chat's
    /// activity timestamp moved (the list order reads it), or
    /// a chat's verified state changed. Chat-list surfaces key
    /// their caches on it, so a roster change they did not
    /// witness directly still invalidates them. The invariant
    /// the caches rely on is the converse: if this number did
    /// not move, no filter input and no list position changed.
    /// Starts at 0 and only ever moves forward.
    pub(crate) roster_generation: u64,
    /// Bumped whenever a write changes what the archive's
    /// starred query returns, or the rendered bits of a row it
    /// returns, in a way the session flag map cannot witness:
    /// the Starred panel's memo folds the flag words
    /// of the entries the map holds, but a starred message the
    /// mirror no longer retains (outside the seed window, or
    /// drained by the trim) has no entry, so an unstar from
    /// another device or an archive row deletion for such a
    /// message moves no folded input while the archive itself
    /// changes. The apply paths that write the archive's
    /// starred set or delete its rows call
    /// [`Self::note_archive_starred_change`] when the write
    /// lands, and the panel's key folds this counter next to
    /// the roster generation, so the memo rebuilds exactly
    /// when the archive it caches may have moved. Starts at 0
    /// and only ever moves forward.
    pub(crate) archive_starred_generation: u64,
    /// The ephemeral index: expiry second to the
    /// (chat ID, message ID) pairs whose disappearing timer
    /// ends then. Only messages that carry an expiry are
    /// indexed, so the per-second expiry sweep consumes due
    /// buckets from here instead of scanning every message of
    /// every chat. Maintained at the mirror's message choke
    /// points (the upsert placement, `push_message`, the local
    /// echo push, the archive apply, the delete-for-me
    /// restore) and dropped from in `forget_live_message`,
    /// which every removal path funnels through. The sweep
    /// verifies each due pair against the mirror before
    /// acting, and a full reconciliation scan runs at most
    /// once a minute, so a missed registration can only delay
    /// an expiry, never lose it.
    pub(crate) ephemeral_index: std::collections::BTreeMap<u64, Vec<(u64, u64)>>,
    /// The chat archive (write-through). `None` if it failed to open.
    pub(crate) store: Option<store::Store>,
    /// The archive snapshot's staged apply, while one is in
    /// flight (see `session::PendingArchiveApply`): the snapshot
    /// has landed and its store is installed above, but its
    /// messages are still being seeded into the mirrors slice by
    /// slice across frames, so no single frame pays the whole
    /// archive. Backend event application holds until this
    /// clears, exactly as it held while the load itself was in
    /// flight, so queued events still apply only after the
    /// snapshot is fully installed, in their original order.
    pub(crate) pending_archive: Option<session::PendingArchiveApply>,
    /// Numeric chat ID → JID.
    pub(crate) jids: HashMap<u64, String>,
    /// The account's saved contacts (JID → saved name), as the
    /// backend's identity book reports them through
    /// `BackendEvent::SavedContacts`: each report replaces this
    /// map whole. The status audience and the privacy people
    /// pickers draw from it; it is never merged with the chat
    /// list, so a DM partner who is not a saved contact is not
    /// in it.
    pub(crate) saved_contacts: std::collections::HashMap<String, String>,
    /// Every known JID form of a saved contact (their
    /// canonical JID and each alternate form the backend
    /// reports) mapped to that contact's canonical JID, as
    /// reported through `BackendEvent::SavedContacts`: each
    /// report replaces this map whole, alongside
    /// `saved_contacts`. Lists recorded in another form (an
    /// exception list carrying a LID form, a DM chat addressed
    /// by LID) are canonicalized through this map before they
    /// are compared against the canonical saved set.
    pub(crate) saved_contact_forms: std::collections::HashMap<String, String>,
    /// JID forms a saved-contacts report retired (a contact's
    /// previous number, above all) mapped to the canonical
    /// key the person stands under in the current report and
    /// the report step that learned the edge (see
    /// [`Self::saved_contacts_report_step`]), learned by
    /// comparing successive reports in the SavedContacts
    /// handler: the old form leaves the form map while the
    /// person's stable alternate form persists under the new
    /// key, and that pair of facts is the only continuity
    /// evidence a number change leaves behind. Stored lists
    /// (the status privacy list) resolve through this map
    /// when the current form map no longer knows the form
    /// they name, so an entry recorded before the change
    /// follows the person instead of dangling. A form the
    /// current report knows is never answered from here: if
    /// a later report assigns the form to someone else, the
    /// current map wins by being consulted first (see
    /// [`Self::resolve_stored_jid`]).
    pub(crate) retired_contact_forms: std::collections::HashMap<String, (String, u64)>,
    /// The report step of the most recent saved-contacts
    /// report this session has applied: the SavedContacts
    /// handler advances it once per report, and every
    /// retired edge that report learns is stamped with it
    /// (see [`Self::retired_contact_forms`]). The stamp is
    /// the only record of whether one move followed another
    /// across reports or landed with it inside one report,
    /// and the heal walk reads it for exactly that
    /// distinction (see
    /// [`Self::resolve_stored_jid_follow_first`]).
    pub(crate) saved_contacts_report_step: u64,
    /// JID forms a saved-contacts report proved changed
    /// hands from an owner who left the saved set: the old
    /// entry carried a LID form and no LID form of it
    /// survives in the new report (a LID is never recycled,
    /// so its absence is the owner leaving, not moving),
    /// while the form itself stands under a different
    /// identified person's entry. A stored entry naming
    /// such a form was written for the owner who left; no
    /// follow can be learned for it (the owner stands
    /// nowhere in the new report), and resolving it through
    /// the current form map would retarget it to the form's
    /// new holder, so the stored-list heals drop it instead
    /// (see [`Self::heal_stored_entry`]). A mark is cleared
    /// when a later report learns a follow for the form,
    /// when the form leaves the current form map, or when
    /// the user records the form in a fresh editor write
    /// (the write names the form's current holder, so the
    /// form means them from then on).
    pub(crate) orphaned_contact_forms: std::collections::HashSet<String>,
    /// Numeric chat ID → (timestamp, message) pairs, time-ordered.
    pub(crate) messages: HashMap<u64, Vec<(i64, Message)>>,
    /// Numeric chat ID → latest activity timestamp (list ordering).
    pub(crate) times: HashMap<u64, i64>,
    /// True when running on the fake backend (UI labels it as such).
    pub(crate) fake: bool,
    /// The user confirmed a log out for this session and the
    /// disconnect command was sent. The session is torn down
    /// once the backend's event channel closes (the real backend
    /// ends its run on logout; the fake is shut down explicitly),
    /// so everything the backend still has to say, including a
    /// deregistration failure, is applied first.
    pub(crate) logout_requested: bool,
    /// A user-triggered app-state resync is running: claimed
    /// when the Settings action sends its command, released
    /// when the backend's resync result event lands. While it
    /// is set the action stays disabled, so a second trigger
    /// cannot be sent (the backend guards overlaps too, and
    /// answers a stray second command with a failure).
    pub(crate) app_state_resyncing: bool,
    /// Archive flags per numeric message ID (the store's `FLAG_*`
    /// bits: deleted, starred, pinned), preserved across upserts
    /// and persisted in the store.
    pub(crate) flags: HashMap<u64, i64>,
    /// Photo re-download references per numeric message ID,
    /// seeded from the archive at start and extended by every
    /// photo upsert. A display fetch for a photo the backend no
    /// longer holds in its session cache passes the reference
    /// along, so photos from before this session stay fetchable.
    pub(crate) photo_refs: HashMap<u64, backend::PhotoRef>,
    /// Voice re-download references per numeric message ID,
    /// seeded and extended exactly like `photo_refs`. A playback
    /// fetch passes the reference along, so a voice note from
    /// before this session stays playable.
    pub(crate) voice_refs: HashMap<u64, backend::VoiceRef>,
    /// Video re-download references per numeric message ID,
    /// seeded and extended exactly like `photo_refs`. A playback
    /// fetch passes the reference along, so a video from before
    /// this session stays playable.
    pub(crate) video_refs: HashMap<u64, backend::VideoRef>,
    /// Video thumbnails (the wire JPEG bytes) per numeric
    /// message ID, seeded and extended exactly like
    /// `video_refs`, so a video's bubble and viewer can present
    /// its own frame in later sessions without fetching its
    /// bytes.
    pub(crate) video_thumbs: HashMap<u64, Vec<u8>>,
    /// Video poster references per numeric message ID, seeded
    /// and extended exactly like `photo_refs`. A poster fetch
    /// for a video whose payload carried no embedded thumbnail
    /// passes the reference along, so the tile can present the
    /// video's own hosted frame.
    pub(crate) poster_refs: HashMap<u64, backend::PosterRef>,
    /// Video frame dimensions (width, height) per numeric
    /// message ID, as the wire payload stated them, seeded and
    /// extended exactly like `video_refs`. The tile takes the
    /// video's own proportions from here before any thumbnail
    /// or bytes are here.
    pub(crate) video_dims: HashMap<u64, (u32, u32)>,
    /// Sticker re-download references per numeric message ID,
    /// seeded and extended exactly like `photo_refs`.
    pub(crate) sticker_refs: HashMap<u64, backend::StickerRef>,
    /// Document re-download references per numeric message ID,
    /// seeded and extended exactly like `photo_refs`. A document
    /// download passes the reference along, so a document from
    /// before this session still downloads.
    pub(crate) document_refs: HashMap<u64, backend::DocumentRef>,
    /// GIF-marked videos per numeric message ID: the clip loops
    /// and wears no playback controls in the viewer, and its
    /// tile wears the GIF badge.
    pub(crate) gif_videos: std::collections::HashSet<u64>,
    /// Sticker animation flags per numeric message ID,
    /// `(animated, lottie)`, seeded and extended exactly like
    /// `sticker_refs`. The tile badges an animated sticker it
    /// can only show as a still, and presents a Lottie
    /// sticker's embedded frame instead of fetching its
    /// (non-image) bytes.
    pub(crate) sticker_anim: HashMap<u64, (bool, bool)>,
    /// Sticker static frames (the wire PNG bytes) per numeric
    /// message ID: a Lottie sticker's only picture.
    pub(crate) sticker_thumbs: HashMap<u64, Vec<u8>>,
    /// Document thumbnails (the wire JPEG bytes) per numeric
    /// message ID, seeded and extended exactly like
    /// `video_thumbs`, so a document's card can present the
    /// document's own preview image.
    pub(crate) document_thumbs: HashMap<u64, Vec<u8>>,
    /// Location map snapshots (the wire JPEG bytes) per numeric
    /// message ID, seeded and extended exactly like
    /// `video_thumbs`, so a location's card can present the
    /// place's own picture.
    pub(crate) location_thumbs: HashMap<u64, Vec<u8>>,
    /// Link preview images (the wire JPEG bytes) per numeric
    /// message ID, seeded and extended exactly like
    /// `video_thumbs`, so a preview card can present the page's
    /// own picture instead of a stand-in.
    pub(crate) preview_thumbs: HashMap<u64, Vec<u8>>,
    /// View-once message IDs whose kind carries no view-once
    /// flag of its own (voice notes, documents, stickers):
    /// the stream reads the message's sealed state from here.
    pub(crate) view_once_ids: std::collections::HashSet<u64>,
    /// Certified business names by identity JID, from history
    /// payloads and usync answers. A certified name is a
    /// display source only; it never badges a chat by itself.
    pub(crate) verified_names: HashMap<String, String>,
    /// The latest server-asserted verification tier per
    /// identity JID, from message envelopes. Only the top
    /// tier ("high") badges a chat; a certified name without
    /// it, or a lower tier, does not.
    pub(crate) verified_levels: HashMap<String, String>,
    /// Identity JIDs whose verified-name state is settled for
    /// this session (answered, or asked and in flight), so the
    /// lookup runs at most once per identity per session.
    pub(crate) verified_checked: std::collections::HashSet<String>,
    /// Photo thumbnails (the wire JPEG bytes) per numeric
    /// message ID, seeded and extended exactly like
    /// `video_thumbs`, so a photo's tile can paint the photo
    /// itself at preview fidelity before its full bytes are
    /// fetched, and size itself from the real aspect ratio.
    pub(crate) photo_thumbs: HashMap<u64, Vec<u8>>,
    /// Mentioned JIDs per numeric message ID, seeded from the
    /// archive and extended by every upsert. The bubble
    /// substitutes display names for the body's `@<number>`
    /// spans at render time, resolving through `names`.
    pub(crate) message_mentions: HashMap<u64, Vec<String>>,
    /// The session's name directory: JID (either form) to the
    /// best known display name, fed by sender-name events,
    /// group member lists, and chat titles. Mention rendering
    /// resolves through it; entries only ever improve (a raw
    /// identifier never overwrites a name), the same monotonic
    /// rule the store enforces.
    pub(crate) names: HashMap<String, String>,
    /// Profile picture bytes per JID, staged from the store's
    /// avatar rows at start. Decoded into
    /// `media.live_avatar_textures` on first display (decoding
    /// needs a graphics context the session does not own).
    pub(crate) avatar_bytes: HashMap<String, Vec<u8>>,
    /// Byte-budget tracker for `photo_thumbs` and `video_thumbs`
    /// under their one combined budget; see [`ByteBudget`].
    /// Writes to those maps go through `put_photo_thumb`,
    /// `put_video_thumb` and the matching remove helpers, never
    /// directly, so this accounting cannot drift from the maps.
    pub(crate) media_thumb_budget: ByteBudget<MediaThumbKey, MEDIA_THUMB_BUDGET_BYTES>,
    /// Byte-budget tracker for `avatar_bytes`; see
    /// [`ByteBudget`]. Writes go through `put_avatar_bytes` and
    /// `remove_avatar_bytes`.
    pub(crate) avatar_byte_budget: ByteBudget<String, AVATAR_BUDGET_BYTES>,
    /// JIDs whose picture lookup answered definitively (no
    /// picture, or privacy refused), with the unix second of
    /// the answer. A negative younger than a day is not
    /// re-asked; an older one is, because people set pictures.
    pub(crate) avatar_missing: HashMap<String, i64>,
    /// JIDs with a picture fetch in flight, plus JIDs whose
    /// fetch failed this session (transport failures stay
    /// retryable across sessions, not within one frame loop).
    /// Cleared per JID when the wire reports a picture change.
    pub(crate) avatar_requested: std::collections::HashSet<String>,
    /// Per-chat older-history fetch state (design standard
    /// section 22): a chat is present while a page request is
    /// outstanding, or once the phone's history for it is
    /// exhausted; absence is idle. Session-scoped by
    /// construction: a new session re-earns every latch.
    pub(crate) history: HashMap<u64, HistoryFetch>,
    /// Channel metadata by JID (role, followers, invite code),
    /// fed by the backend's channel events. The roster carries
    /// the channel's chat; this carries what the Channels
    /// surface and the channel conversation need beyond it.
    pub(crate) channel_meta: HashMap<String, backend::LiveChannel>,
    /// Channel info payloads by JID, from the last info fetch
    /// per channel (admin count and the follower sample are
    /// not part of the plain metadata).
    pub(crate) channel_infos: HashMap<String, backend::LiveChannelInfo>,
    /// Channel updates by (chat ID, server ID) to numeric
    /// message ID, extended by every upsert that carries a
    /// server ID: channel reactions, channel poll votes and
    /// channel counter updates all key on the server ID,
    /// never the protocol ID, and server IDs are only unique
    /// within their channel. Session-scoped: a channel's
    /// history fetch on open re-earns them after a restart.
    pub(crate) server_ids: HashMap<(u64, u64), u64>,
    /// Per-chat channel-history fetch state, the HistoryFetch
    /// discipline on the channel pagination: present while a
    /// page request is outstanding or the channel's history
    /// is exhausted; absence is idle.
    pub(crate) channel_history: HashMap<u64, HistoryFetch>,
    /// Optimistic channel poll votes by numeric message ID:
    /// the selection the app showed before a vote command, so
    /// a ChannelPollVoteFailed can restore it (the
    /// pending_reactions discipline for channel polls).
    pub(crate) pending_channel_votes: HashMap<u64, Vec<usize>>,
    /// The subscribed-channel list has been requested this
    /// session: the Channels panel asks once, and the answer
    /// (or its failure, shown in the panel) is what it shows
    /// until the panel's own retry.
    pub(crate) channels_list_requested: bool,
    /// The channel directory as the backend last reported
    /// it (ChannelDirectoryListed): the recommended channels
    /// the discovery surfaces offer, each with its
    /// server-reported name, follower count and verified
    /// flag. Kept apart from `channel_meta`: the directory
    /// is an offer list, not metadata about channels the
    /// account has a relationship with, and
    /// `channel_suggestions` merges the two at read time.
    pub(crate) channel_directory: Vec<backend::LiveChannel>,
    /// The channel directory has been requested and no
    /// answer (or failure) has landed yet: the discovery
    /// surfaces ask on show, and the latch keeps a re-show
    /// from re-asking while the first answer is in flight.
    /// The Find page re-asks on open once the latch is clear.
    pub(crate) channel_directory_requested: bool,
    /// Channel JIDs whose per-channel metadata fetch
    /// (FetchChannelInfo) has been sent on this session's
    /// channel opens: the fetch upgrades the
    /// list-grade metadata (its follower count above all) to
    /// the per-channel answer, and it goes out once per
    /// session per channel, not on every open.
    pub(crate) channel_info_requested: std::collections::HashSet<String>,
    /// Chats whose scroll-trigger for an older page is armed
    /// (design standard section 22): armed when a chat opens
    /// and after the stream has scrolled away from the top,
    /// disarmed when a fetch fires, so resting at the top
    /// never loops requests.
    pub(crate) history_armed: std::collections::HashSet<u64>,
    /// Chats whose mirrored window the user has extended past
    /// the retention cap this session (a scroll-to-top page, a
    /// full page-in for search, export or the profile dock, a
    /// locate of an older message). Trimming skips these chats:
    /// a window the user deliberately grew must not shrink
    /// under them mid-view. The cap re-applies to them at the
    /// next session's archive seed, which starts every chat
    /// from the retained window again.
    pub(crate) paged_chats: std::collections::HashSet<u64>,
    /// Chats whose mirrored window already reaches the
    /// archive's oldest row for that chat: a store
    /// page came back short or empty, so scrolling to the top
    /// goes straight to the phone fetch (the section 22 path)
    /// instead of re-reading a page that cannot exist. Set
    /// only from a real store answer, never guessed.
    pub(crate) paged_to_start: std::collections::HashSet<u64>,
    /// Chats whose history transfer reported that the phone
    /// still holds older messages beyond the transferred
    /// window (the backend's `HistoryBoundary` event): the
    /// stream shows the native "use your phone to see older
    /// messages" pill at the top of these conversations until
    /// a fetched page reports the history exhausted.
    pub(crate) history_boundary: std::collections::HashSet<u64>,
    /// Per-voter poll ballots per numeric message ID, seeded
    /// from the archive at start and extended by every vote
    /// event. A vote replaces the voter's whole previous ballot
    /// (last-vote-wins), so the tallies can only be kept honest
    /// while the previous ballots are remembered; the archive
    /// copy rides on the stored message (see
    /// `store::Store::set_poll_tally`).
    pub(crate) poll_ballots: HashMap<u64, Vec<(String, Vec<usize>)>>,
    /// Per-responder event ballots per numeric message ID, the
    /// event counterpart of [`Self::poll_ballots`]: seeded from
    /// the archive at start and extended by every response
    /// event, so last-response-wins stays honest across
    /// restarts (see `store::Store::set_event_tally`).
    pub(crate) event_ballots: HashMap<u64, Vec<(String, backend::EventRsvp)>>,
    /// Chats where the user performed a real read action (scrolled
    /// to the newest messages, focused or typed in the composer,
    /// sent a reply) since the last receipt went out. Read
    /// receipts are gated on this set (the owner's read-by-action
    /// rule): merely opening a chat, or a message arriving while
    /// its screen happens to be open, never marks anything read.
    pub(crate) engaged_chats: std::collections::HashSet<u64>,
}

/// One in-flight deferred archive load:
/// the worker thread reads the whole archive into a snapshot
/// (see `session::load_archive_snapshot`) and sends it back
/// with the store it read from; the poll on the UI thread
/// applies it (see `session::App::poll_archive_load`). The
/// generation stamps which live start the load belongs to, so
/// a snapshot from a session that has since ended can never
/// land in its successor.
pub(crate) struct PendingArchiveLoad {
    pub(crate) rx: std::sync::mpsc::Receiver<ArchiveLoad>,
    pub(crate) gen: u64,
    pub(crate) started: std::time::Instant,
}

/// The archive snapshot one load delivers: everything the old
/// synchronous startup load read from the store, in the order
/// it read it, plus the store itself (the session takes it
/// back when the snapshot applies; the store's single
/// connection is never duplicated, it is only away with the
/// worker while the load runs).
pub(crate) struct ArchiveLoad {
    pub(crate) store: store::Store,
    pub(crate) avatars: Vec<store::AvatarListing>,
    pub(crate) chats: Vec<backend::LiveChat>,
    /// Archived messages per chat, aligned by index with
    /// [`Self::chats`].
    pub(crate) messages: Vec<Vec<(backend::LiveMessage, i64)>>,
    pub(crate) call_records: Vec<backend::CallRecord>,
    /// Read failures collected on the way, in the wording the
    /// startup load has always reported them with; the apply
    /// surfaces them exactly once, as it did.
    pub(crate) problems: Vec<String>,
}

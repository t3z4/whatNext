//! Session domain state: the live session, link and pairing
//! state, sync caches, and the lock-code stage. Owned by
//! [`crate::state::App`] as `app.session`; see MODULES.md rule 1
//! and docs/STATE-FIELDS.md for the field partition map.

use super::{CodeError, CodePrompt, ContactPresence, PairMode};
use core::model::Chat;

/// One entry in a message's receipt history: the receipt
/// kind, its formatted time ("HH:MM"), and the JID of the
/// receipt's actor when the backend event named one. The
/// real backend always names the actor (the receipt's
/// sender); the fake backend and older scripted events may
/// not. The message-info dock builds its per-person
/// sections from the actor-carrying entries only and never
/// invents a person for an actor-less one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReceiptEntry {
    pub(crate) kind: backend::ReceiptKind,
    pub(crate) at: String,
    pub(crate) actor: Option<String>,
}

/// The wire spec of one interactive answer, retained under
/// its echo's app message ID in
/// [`SessionState::interactive_answers`] so the answer's
/// retry re-dispatches the answer itself, not its label.
#[derive(Debug, Clone)]
pub(crate) struct InteractiveAnswer {
    /// Protocol ID of the message being answered.
    pub(crate) message_id: String,
    /// Author JID of the answered message, when known.
    pub(crate) sender_jid: Option<String>,
    /// The answer answers a list message (vs a buttons one).
    pub(crate) is_list: bool,
    /// The answer proto family the original arrived as.
    pub(crate) flavor: backend::LiveButtonsFlavor,
    /// The picked button's wire index (template answers).
    pub(crate) choice_index: u32,
    /// The picked row or button's wire id.
    pub(crate) choice_id: String,
    /// The picked row or button's label.
    pub(crate) choice_text: String,
}

/// One stored account slot on this device: its stable id
/// (the `accounts/<id>/` directory and, past the first slot,
/// its own archive) and the label the switcher shows. The
/// first slot keeps the historical id `default`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AccountSlot {
    pub(crate) id: String,
    pub(crate) label: String,
}

/// Live-session and sync state, partitioned out of the root
/// `App` struct at modularization step 3a.
pub(crate) struct SessionState {
    pub(crate) pair_mode: PairMode,
    /// The full international number the pairing request
    /// consumes, composed from the selected country and the
    /// national number on every edit (see `countries`).
    pub(crate) pair_phone: String,
    /// The pairing form's selected country (ISO alpha-2),
    /// preselected from the device locale; its dial code is
    /// what `pair_phone` is composed with.
    pub(crate) pair_country_iso: String,
    /// The pairing form's national number as typed, without a
    /// country code.
    pub(crate) pair_national: String,
    /// Whether the country picker popup is open.
    pub(crate) country_picker_open: bool,
    /// The country picker's search text.
    pub(crate) country_search: String,
    /// The country selector's rect from the last drawn frame.
    /// The picker anchors to it (dropping from the selector at
    /// the connect card's width) instead of floating over the
    /// window, so it needs the rect one frame after it is drawn.
    pub(crate) country_anchor: Option<egui::Rect>,
    /// The connect card's rect from the last drawn frame; the
    /// country picker takes its width from it.
    pub(crate) connect_card_rect: Option<egui::Rect>,
    pub(crate) pair_code_shown: bool,
    /// The account slot the running (or next) live session
    /// belongs to. `default` is the first slot; adding an
    /// account allocates a fresh slot so its pairing never
    /// reuses a linked session's store.
    pub(crate) account_id: String,
    /// Every account slot stored on this device, for the
    /// account switcher. Refreshed from disk whenever the
    /// switcher opens and whenever a session links.
    pub(crate) known_accounts: Vec<AccountSlot>,
    /// While an added account pairs, the slot to return to
    /// when the user backs out. `None` outside that flow.
    pub(crate) return_account: Option<String>,
    /// True while the in-app demo session (entered from the
    /// connect screen, no pairing) is showing. The shell
    /// marks it with a banner and an exit back to the
    /// connection screen.
    pub(crate) demo_active: bool,
    /// The pairing slot to restart when the demo session
    /// exits, when the demo was entered over a live pairing
    /// flow. `None` when there is nothing to resume.
    pub(crate) demo_resume_account: Option<String>,
    /// True when the shell renders live data instead of the demo set.
    pub(crate) live_mode: bool,
    /// The running live session, when live mode is on.
    pub(crate) live: Option<crate::live::LiveSession>,
    /// Why the most recent live start failed before a session
    /// existed (for example the database key could not be read),
    /// when it did. The connect screen renders this state instead
    /// of any pairing surface: a start that never produced a
    /// session must not present a scannable-looking code or a
    /// waiting-for-scan status. Cleared by the next start attempt.
    pub(crate) live_start_error: Option<String>,
    /// Whether the most recent live start ran the fake backend.
    /// The retry and relink paths restart under the same backend
    /// kind the session they replace used, so a QA fake session
    /// never relinks as a real one. Set by `start_live`.
    pub(crate) live_fake: bool,
    /// A live session ended by logging out and no new session
    /// has started since. The connect screen starts a fresh
    /// link on its own while this is set (see `draw_connect`),
    /// so a logged-out device returns to the plain login page
    /// instead of parking on a panel; cleared when a fresh
    /// session starts.
    pub(crate) logged_out: bool,
    /// Whether the backend's session store held a saved session
    /// when the current live start began (the
    /// `backend::stored_session_exists` probe, recorded by
    /// `start_live` before the backend spawns). It chooses the
    /// first paint only: the session-restore gate arms on it,
    /// and the backend's outcome events arbitrate what the
    /// stored session is actually worth.
    pub(crate) stored_session: bool,
    /// The session-restore gate: armed at
    /// startup when a stored session exists, holding the first
    /// paint on the restoring spinner until the backend's
    /// outcome events arbitrate (linked, logged out, failed) or
    /// the bounded timeout yields to the connect flow. `None`
    /// whenever the gate is not holding the paint.
    pub(crate) restore_gate: Option<std::time::Instant>,
    /// The deferred startup archive load:
    /// the worker reading the archive into a snapshot, while
    /// the first paint and the backend link proceed. While it
    /// is in flight the session's store is with the worker and
    /// `poll_backend` holds event application, so the snapshot
    /// lands on an untouched mirror exactly as the old
    /// synchronous load did. Cleared when the snapshot applies
    /// or the load fails.
    pub(crate) archive_load: Option<crate::live::PendingArchiveLoad>,
    /// Generation counter for archive loads: every live start
    /// takes the next value and stamps its load with it, so the
    /// poll can tell a current load from a superseded one.
    pub(crate) archive_load_gen: u64,
    /// The archive's reopen coordinates (file path and key),
    /// captured by `start_live` when it opens the store. If the
    /// deferred load fails, the store that went to the load
    /// worker never comes back; these are what let the failure
    /// path open a fresh store on the same file so the
    /// session's archive writes land again.
    /// `None` when no archive opened this run.
    pub(crate) archive_reopen: Option<(std::path::PathBuf, [u8; 32])>,
    /// Privacy values reported by the account (live mode), spelling
    /// per `backend::BackendCommand::SetPrivacy`.
    pub(crate) privacy_state: std::collections::BTreeMap<String, String>,
    /// The own-presence state last published to the backend
    /// (`true` = available), if any this session. `None` after a
    /// link drops, so the next link re-publishes from scratch.
    pub(crate) own_presence_sent: Option<bool>,
    /// Per-contact About texts fetched this session (contact
    /// JID → About), filled by `BackendEvent::ContactAbout`
    /// answers. Session-scoped like the other per-contact
    /// profile caches: every surface asks once per contact
    /// per session and reads the answer from here.
    pub(crate) contact_about: std::collections::HashMap<String, String>,
    /// Contact JIDs whose About fetch is in flight or done
    /// this session, so no surface asks once per frame. The
    /// profile dock and the contact pickers share this one
    /// set: both dispatch the same single-contact fetch, and
    /// its answer fills the one cache above.
    pub(crate) contact_about_requested: std::collections::HashSet<String>,
    /// Per-contact public identities fetched this session
    /// (contact JID -> identity), filled by
    /// `BackendEvent::ContactInfo` answers. Session-scoped
    /// like the About cache: the profile panel asks once
    /// per contact per session and reads the answer from
    /// here (its username line, and its About when the
    /// identity carries one).
    pub(crate) contact_info: std::collections::HashMap<String, backend::ContactUserInfo>,
    /// Contact JIDs whose identity fetch is in flight or
    /// done this session, so the profile panel asks once,
    /// not once per frame. A failed fetch releases its
    /// mark, so a later opening asks again.
    pub(crate) contact_info_requested: std::collections::HashSet<String>,
    /// The username whose backend lookup task is in flight,
    /// if any: the session-level record the dialog's own
    /// `username_checking` is checked against, because the
    /// dialog state is cleared when the picker closes while
    /// the backend task keeps running. A `ContactResolved`
    /// success carries no input back, so it is accepted as a
    /// username answer only while this slot names the same
    /// handle the dialog is checking; the slot is cleared by
    /// the lookup's own outcomes and by a success consumed
    /// or dropped as stale, never by the dialog closing.
    pub(crate) username_lookup_in_flight: Option<String>,
    /// Privacy exception lists this client set this session
    /// (category → contact JIDs), the editing state behind the
    /// Privacy page's exception pickers. Session-scoped: the
    /// protocol fetch does not return the lists a phone
    /// configured, so a fresh session starts from what it can
    /// see (the category's `contact_blacklist` value) and this
    /// map records only what this client itself set.
    pub(crate) privacy_exception_lists: std::collections::BTreeMap<String, Vec<String>>,
    /// The privacy category whose exception-list editor the
    /// Privacy page currently shows open, when the user opened
    /// it by hand. Pure UI state: opening the editor must not
    /// by itself record a list or send one to the account (the
    /// category only flips to its exception-list value when
    /// the user actually toggles a contact), so the open
    /// editor is remembered here instead of being inferred
    /// from the category's account value.
    pub(crate) privacy_exceptions_open: Option<String>,
    /// App message ID → protocol message ID (live mode). Holds
    /// an entry per message in the session mirror (plus, briefly,
    /// a send whose binding landed before its upsert); when a
    /// message leaves the mirror its entry is dropped with it
    /// (see `App::forget_live_message`), so the map tracks the
    /// mirror instead of the whole session history.
    pub(crate) protocol_ids: std::collections::HashMap<u64, String>,
    /// App message ID → author JID (live mode): the participant a
    /// reply quotes. Same lifecycle as `protocol_ids`.
    /// Shared behind an `Arc`: the stream paint loop holds a
    /// snapshot of this map across its mutable borrow of the
    /// app, and a plain map was deep-cloned (every author
    /// JID string) on every frame to make that snapshot.
    /// Writers go through `Arc::make_mut`, which copies only
    /// while a frame actually holds the snapshot.
    pub(crate) sender_jids: std::sync::Arc<std::collections::HashMap<u64, String>>,
    /// Echo app message ID → the wire spec of the interactive
    /// answer the echo stands for (live mode). An answer echoes
    /// locally as a plain text message, so without this record
    /// a failed answer's retry could only resend the picked
    /// label as plain text and lose the answer's stanza
    /// binding. Same lifecycle as `protocol_ids`.
    pub(crate) interactive_answers: std::collections::HashMap<u64, InteractiveAnswer>,
    /// Author JID → the app message IDs that carry it: the
    /// inverse of `sender_jids`, kept in step by
    /// `note_sender_jid` / `drop_sender_jid`, so a sender rename
    /// rewrites exactly that sender's labels instead of scanning
    /// every mirrored message.
    pub(crate) sender_msgs: std::collections::HashMap<String, std::collections::HashSet<u64>>,
    /// Chat ID → protocol IDs of unread incoming messages (live).
    pub(crate) unread_live: std::collections::HashMap<u64, Vec<String>>,
    /// (Chat ID, protocol ID) pairs a self receipt has already
    /// adopted this session, so a redelivered or overlapping
    /// self receipt cannot decrement a chat badge twice for the
    /// same message. Session-scoped: cleared with the rest of
    /// the in-flight state when a session ends.
    pub(crate) self_read_adopted: std::collections::HashSet<(u64, String)>,
    /// Receipt history per app message ID.
    pub(crate) receipt_log: std::collections::HashMap<u64, Vec<ReceiptEntry>>,
    /// First-insertion order of `receipt_log`'s keys, so the
    /// log's size cap can drop the oldest histories instead of
    /// clearing the whole map (VRF-05).
    pub(crate) receipt_log_order: std::collections::VecDeque<u64>,
    /// Live mode: chats whose peer is currently typing, mapped to
    /// the local time the last typing event arrived (the header
    /// shows "typing..." for a few seconds after it).
    pub(crate) live_typing: std::collections::HashMap<u64, std::time::Instant>,
    /// Live mode: the watched DM contact's presence, as last
    /// reported by the backend. The presence watch subscribes to
    /// exactly one contact (the open DM conversation), and an
    /// entry is dropped the moment its feed stops: the chat is
    /// left, the connection drops, or the session ends. The
    /// header therefore never presents presence it is no longer
    /// receiving as if it were current.
    pub(crate) live_presence: std::collections::HashMap<u64, ContactPresence>,
    /// The DM chat the backend is currently asked to watch
    /// presence for: (chat ID, JID). Kept next to the state it
    /// feeds so `sync_presence_watch` can move the subscription
    /// as the open conversation changes.
    pub(crate) presence_watch: Option<(u64, String)>,
    /// Who is typing in a chat, by name, for the chat list's
    /// typing row state. Demo mode seeds it; the live layer
    /// reports typing through `live_typing` instants instead,
    /// which carry no name.
    pub(crate) typing_names: std::collections::HashMap<u64, String>,
    /// Contacts blocked from this client (live: also sent to the
    /// backend; demo: local state with an honest caption).
    /// Persisted in the encrypted archive store (older builds
    /// kept it in the settings file, whose copy
    /// is migrated on the first live start), and replaced by the
    /// backend's connect-time Blocklist event when a live session
    /// reports the server's list: the persisted copy only covers
    /// the time before that fetch lands.
    pub(crate) blocked_chats: std::collections::HashSet<u64>,
    /// The stored lock-code verifier (salt and digest only,
    /// loaded from the settings file; the code itself is
    /// never stored). The code gates the locked-chats folder.
    pub(crate) lock_code: Option<core::lockcode::LockCode>,
    /// Whether the code has unlocked the locked-chats
    /// folder for the current visit; cleared whenever the
    /// screen is left, so entering the folder always asks
    /// for the code.
    pub(crate) folder_unlocked: bool,
    /// The open code prompt, if any.
    pub(crate) code_prompt: Option<CodePrompt>,
    /// The code typed into the code prompt.
    pub(crate) code_entry: String,
    /// The repeat field of the prompt's create form.
    pub(crate) code_entry_repeat: String,
    /// The code prompt's inline failure, if the last submit
    /// failed.
    pub(crate) code_error: Option<CodeError>,
    /// Whether the app lock screen currently gates the
    /// whole window . Set at launch when app
    /// lock is enabled and a code exists, and by the
    /// manual Lock action; cleared only by entering
    /// the code on the lock screen.
    pub(crate) app_locked: bool,
    /// The code typed on the lock screen.
    pub(crate) app_lock_entry: String,
    /// Whether the last lock-screen submit failed.
    pub(crate) app_lock_error: bool,
    /// Failed lock-screen submits this lock session,
    /// shown honestly after a failure.
    pub(crate) app_lock_attempts: u32,
    /// Sticker filehashes the account's other devices marked
    /// favorite (app-state sync), and the recent-sticker
    /// removals the sync reported. Both sets persist in the
    /// archive store (loaded with the business archive at live
    /// start, written through on every change), and the media
    /// picker's stickers tab reads them for its Favorites and
    /// Recents sections.
    pub(crate) synced_sticker_favorites: std::collections::HashSet<String>,
    /// Recent-sticker removals as (filehash, cutoff) pairs:
    /// a removal suppresses the sticker's archived
    /// occurrences at or before its cutoff; a later
    /// occurrence revives it.
    pub(crate) synced_recent_sticker_removals: std::collections::HashMap<String, i64>,
    /// Communities created during this session, through the
    /// "New community" form: demo mode creates them locally, live
    /// mode appends them when the backend's CommunityCreated
    /// event lands. They merge into the overview list and their
    /// homes resolve like any other community's.
    pub(crate) session_communities: Vec<core::model::Community>,
    /// The participating communities the backend last reported
    /// (BackendEvent::ParticipatingCommunities): the server's
    /// set, which replaces the tag-derived set once loaded.
    pub(crate) participating_communities: Vec<backend::CommunityOverview>,
    /// Whether a participating-communities answer has landed
    /// this session: before it does, the overview falls back to
    /// the tag-derived set; after it, the reported set is the
    /// whole truth and unreported communities drop out.
    pub(crate) participating_loaded: bool,
    /// QA hook (--empty-communities): report no communities at
    /// all, so screenshots can reach the panel's empty state
    /// (the demo and fake rosters always carry one).
    pub(crate) qa_empty_communities: bool,
    /// Whether the participating-communities fetch has been
    /// sent this session (the overview panel sends it once).
    pub(crate) participating_requested: bool,
    /// Subgroups per community chat id, as the backend last
    /// reported them (BackendEvent::CommunitySubgroups).
    pub(crate) community_subgroups:
        std::collections::HashMap<u64, Vec<backend::CommunitySubgroupInfo>>,
    /// Communities whose subgroup and linked-participant
    /// fetches have been sent (the home sends them once per
    /// community per session).
    pub(crate) community_query_requested: std::collections::HashSet<u64>,
    /// Not-yet-joined subgroup chats reported by the query
    /// side, held outside the chat list like the demo other
    /// groups: a subgroup joins the list only when joined.
    pub(crate) community_other_chats: Vec<core::model::Chat>,
    /// Participants across a community's linked groups, per
    /// community chat id (BackendEvent::
    /// CommunityLinkedParticipants): the home's member list
    /// prefers these rows over the parent group's alone.
    pub(crate) community_linked_members: std::collections::HashMap<u64, Vec<super::MemberRow>>,
    /// Live community structure by chat id: a subgroup maps to
    /// its parent community's chat id, a parent maps to itself.
    /// Learned from group metadata (BackendEvent::ChatCommunity
    /// and LiveChat parent fields); the Communities panel
    /// derives from it, never from name heuristics.
    pub(crate) chat_parents: std::collections::HashMap<u64, u64>,
    /// The announcement chats of the session-created communities,
    /// kept outside `chats` under the same rule as the demo
    /// announcement chat: the chat list never renders them as
    /// regular rows, and opening one loads it into the detached
    /// slot.
    pub(crate) session_announcements: Vec<Chat>,
    /// OS notification requests queued by the upsert path for new
    /// incoming messages; drained per frame by the notify module.
    pub(crate) pending_notifications: Vec<crate::notify::NotifyRequest>,
    /// Backend events received but not yet applied. `poll_backend`
    /// applies them in per-frame budgeted batches, so a history
    /// sync burst cannot freeze the UI; the rest wait here, in
    /// order, for the following frames (see live.rs).
    pub(crate) event_queue: std::collections::VecDeque<backend::BackendEvent>,
    /// Side effects deferred while one event batch is being
    /// applied: per-chat sorts, the chat-list sort, the
    /// conversation rebuild and the archive writes are coalesced
    /// to once per batch instead of once per event (see live.rs).
    pub(crate) event_batch: crate::live::EventBatch,
}

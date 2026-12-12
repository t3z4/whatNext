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
//! * Identity details are fetched per shown row, never in
//!   bulk: `request_contact_details` sends the wire
//!   `FetchContactAbout` and `FetchAvatar` once per direct
//!   chat, and the answers (`ContactAbout`, `ContactInfo`,
//!   `AvatarBytes`, `AvatarMissing`, `AvatarUnavailable`,
//!   `AvatarChanged`) land on the row's `about` and `photo`.
//!   The own profile answer fills the settings name, About
//!   and photo. The pairing `QrCode` payload is cached with
//!   its expiry
//!   for the connect surface; `QrExpired`, link and logout
//!   retire it, so a dead code never paints as scannable.
//! * Media bytes ride on the message: the wire thumbnail
//!   (photo, video frame, sticker still, document, or
//!   location snapshot) lands on `Message::media_bytes` at
//!   upsert, and `request_photo_bytes` fetches a shown
//!   photo's full pixels per message, deduplicated, the
//!   egui `ensure_photo_fetch` rule. The `PhotoBytes`
//!   answer upgrades the same field in place. View-once
//!   media is the hard exception: its thumbnail, its
//!   re-download reference, and any fetched bytes are
//!   never stored, and no fetch is ever sent for it.
//! * Labels ride app-state sync: `LabelEdited`,
//!   `ChatLabelChanged` and `MessageLabelChanged`
//!   reports (another device, the
//!   pairing replay, or this client's echo) file the set,
//!   saves and association toggles apply optimistically
//!   with snapshot rollback on `LabelActionFailed`, and a
//!   delete applies only on `LabelDeleted`, the egui
//!   settlement rules whole. Parked composer drafts
//!   persist in the slot settings document under the
//!   egui `drafts` key, keyed by the egui chat id, and
//!   restore when the roster names their chat, so a
//!   draft survives a restart and a document either
//!   shell wrote reads whole in the other. Contact
//!   lookup sends the wire `LookupContact` /
//!   `LookupUsername` and answers through port events;
//!   a resolved person already in
//!   the roster under either address form opens as that
//!   chat, never a second row.
//! * Business data rides its typed Fetched/Failed answers:
//!   profiles and catalogs fetch once with failure latches,
//!   catalog pages append deduped by product id with hidden
//!   products kept for the own catalog and dropped for a
//!   browsed one, product images fetch once per URL, order
//!   summaries file from order messages (the token stays in
//!   the adapter), quick replies sync like labels, and a
//!   landed own-profile save re-reads the profile, the egui
//!   settlement rules whole.
//! * Star and reaction writes send the wire `StarMessage`
//!   and `React` commands exactly as the egui app builds
//!   them (group author named, own and direct targets
//!   unnamed, empty emoji clears), apply optimistically,
//!   and roll back on `StarFailed` / `ReactionFailed`.
//!   Drafts park per chat in the adapter cache, own
//!   statuses file apart from the feed, channel and
//!   broadcast roster rows keep their wire kind, and a
//!   pending send echo reads `Sending` until confirmed.
//! * Calls dispatch the wire call commands exactly as
//!   the egui app builds them and translate every call
//!   event back: an outgoing call's facts park here at
//!   dispatch so its `Ended` phase files the history
//!   record (direction, kind, declined, duration) the
//!   way the egui record builder does, a link call
//!   files none, and a start the backend refuses on the
//!   generic error answers `ActionFailed` instead of
//!   leaving a pending adoption behind. Remote video
//!   access units and the local preview frames ride
//!   through whole to the stage; a keyframe supersedes
//!   the units still queued behind it.
//! * Voice notes carry their length, waveform and played
//!   record on the port message; the archived `VoiceRef`
//!   stays beside it for `FetchVoice`, view-once notes keep
//!   no reference and refuse the fetch, and a played
//!   incoming note dispatches `MarkAsPlayed` once playback
//!   starts. Message edits dispatch first, apply
//!   optimistically with the edited mark, and roll back on
//!   `EditMessageFailed`, the egui settlement.
//! * Block, disappearing timer, channel reaction and
//!   follower mute, and channel favorite settle the egui
//!   way: dispatch first, apply optimistically, roll back
//!   on the typed failure event. The `Blocklist` seed and
//!   `FavoritesSync` replace their sets wholesale, and the
//!   blocked set plus both sticker-favorite sets persist
//!   in the slot settings document so a relaunch paints
//!   the last confirmed state before the seed lands.
//!   Typing, own presence and the presence subscription
//!   send only on an actual change, the egui discipline.
//! * Poll and event messages carry their whole standing
//!   on the port message: options, tallies, my ballot and
//!   the named voters; the event fields, tallies, my
//!   answer and my guests. Votes, answers and edits
//!   dispatch first, apply optimistically, and roll back
//!   whole on their typed failure events, the egui
//!   settlement; creation secrets register once so later
//!   encrypted votes and answers decrypt. Fields the
//!   port model cannot carry are dropped at this
//!   boundary and listed in `PARITY.md`: media references
//!   other than a photo's, and every settings field that
//!   is local app preference rather than account state.
//!
//! Reads are `&self` snapshots, so they cannot drain the event
//! channel. The shell calls [`LiveBackend::poll`] (or
//! [`crate::backend::BackendPort::drain_events`], which polls first) once per
//! frame before rendering, the same cadence the egui app drains
//! its backend channel at. Mutations poll first too, so a command
//! never acts on a cache the wire has already moved past.
//!
//! Global search, jump to date, the starred list, and the
//! history page a jump outside the loaded rows pages in are
//! the reads the event cache cannot answer honestly, because
//! they must cover the whole archive, not just this session's
//! upserts. They run through injected closures shaped exactly
//! like the store's reads; with the `archive` feature,
//! [`store_archive`] builds them from a real `store::Store`.
//! Without closures they fall back to the cached messages
//! only, and the port says so (`search_covers_archive`) so
//! the shell can label the narrower scope. An archive read
//! that fails answers empty and records its reason for
//! `search_failure`, never painting as no results.

use std::collections::VecDeque;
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
/// The error is the store's own reason, carried so the shell
/// can paint a failed state instead of no results.
pub type ArchiveSearch = Arc<dyn Fn(&str, usize) -> Result<Vec<ArchiveHit>, String> + Send + Sync>;

/// Jump to date as the adapter consumes it: a half-open unix
/// window plus hit limit in, newest-first hits out, mirroring
/// `Store::messages_between`.
pub type ArchiveDaySearch =
    Arc<dyn Fn(i64, i64, usize) -> Result<Vec<ArchiveHit>, String> + Send + Sync>;

/// The archive's starred rows as the adapter consumes them:
/// the wire message plus its archive flags, newest first,
/// mirroring `Store::starred_messages`. The flags carry the
/// deleted and pinned bits the row paints by.
pub type ArchiveStarred =
    Arc<dyn Fn() -> Result<Vec<(backend::LiveMessage, i64)>, String> + Send + Sync>;

/// One page of a chat's archived history as the adapter
/// consumes it: chat JID plus the (timestamp, id)
/// boundary strictly before which rows stand, and the
/// page limit in, the page oldest first out with each
/// row's archive flags, mirroring
/// `Store::messages_before`.
pub type ArchivePage = Arc<
    dyn Fn(&str, i64, &str, usize) -> Result<Vec<(backend::LiveMessage, i64)>, String>
        + Send
        + Sync,
>;

/// How many older messages one archive page loads, the
/// egui `MIRROR_PAGE`: a bounded store read plus a
/// bounded filing, repeated until a short page latches
/// the chat paged to its start.
const ARCHIVE_PAGE: usize = 200;

/// The archive reads together, as one host attach.
#[derive(Clone)]
pub struct ArchiveAccess {
    pub search: ArchiveSearch,
    pub day: ArchiveDaySearch,
    pub starred: ArchiveStarred,
    pub page: ArchivePage,
}

/// The account sets as the encrypted archive holds
/// them: blocked JIDs and synced sticker-favorite
/// filehashes. Blocked JIDs are phone numbers, so
/// they persist in the archive's encrypted
/// `store_meta`, never the plaintext settings
/// document, the egui privacy-audit rule.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountSets {
    pub blocked_jids: Vec<String>,
    pub sticker_favorites: Vec<String>,
}

/// Archive persistence for [`AccountSets`] as the
/// adapter consumes it: load once at attach, save on
/// every change, `false` when the write failed. A
/// closure pair, not the store type, for the same
/// reason [`ArchiveSearch`] is one.
#[derive(Clone)]
pub struct AccountSetsStore {
    pub load: Arc<dyn Fn() -> AccountSets + Send + Sync>,
    pub save: Arc<dyn Fn(&AccountSets) -> bool + Send + Sync>,
}

/// Binds account-set persistence to a real
/// [`store::Store`]: blocked JIDs and sticker
/// favorites in its encrypted `store_meta`.
#[cfg(feature = "archive")]
#[must_use]
pub fn store_account_sets(store: Arc<std::sync::Mutex<store::Store>>) -> AccountSetsStore {
    let load_store = store.clone();
    AccountSetsStore {
        load: Arc::new(move || {
            let store = load_store.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            AccountSets {
                blocked_jids: store.blocked_jids().unwrap_or_default(),
                sticker_favorites: store.sticker_favorites().unwrap_or_default(),
            }
        }),
        save: Arc::new(move |sets| {
            let store = store.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            store.set_blocked_jids(&sets.blocked_jids).is_ok()
                && store.set_sticker_favorites(&sets.sticker_favorites).is_ok()
        }),
    }
}

/// The label set as the encrypted archive holds it:
/// definitions plus chat and message associations, the
/// egui `load_business_archive` seed the sync events then
/// correct. `definitions_loaded` is false when the
/// definitions read failed: the associations still file,
/// but no orphan prune runs against an empty definition
/// list that says nothing about them, the egui rule.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LabelArchive {
    /// Whether the definitions read succeeded.
    pub definitions_loaded: bool,
    /// Label definitions in id order.
    pub labels: Vec<backend::LiveLabel>,
    /// Chat associations as (label id, chat JID) pairs.
    pub chat_labels: Vec<(String, String)>,
    /// Message associations as (label id, chat JID,
    /// message id) triples.
    pub message_labels: Vec<(String, String, String)>,
}

/// Archive persistence for the label set as the adapter
/// consumes it: load once at attach, then write through
/// on every sync adoption (a definition report, an
/// association report, a deletion), never on an
/// optimistic own write, whose failure rollback the
/// archive must not need to undo, the egui discipline.
/// Closures, not the store type, for the same reason
/// [`ArchiveSearch`] is one.
type ChatLabelWriter = Arc<dyn Fn(&str, &str, bool) + Send + Sync>;
type MessageLabelWriter = Arc<dyn Fn(&str, &str, &str, bool) + Send + Sync>;

#[derive(Clone)]
pub struct LabelArchiveStore {
    /// The launch seed.
    pub load: Arc<dyn Fn() -> LabelArchive + Send + Sync>,
    /// Insert or replace one definition.
    pub save_label: Arc<dyn Fn(&backend::LiveLabel) + Send + Sync>,
    /// Delete one definition and its associations.
    pub delete_label: Arc<dyn Fn(&str) + Send + Sync>,
    /// Set or clear one chat association.
    pub set_chat_label: ChatLabelWriter,
    /// Set or clear one message association.
    pub set_message_label: MessageLabelWriter,
}

/// Binds label persistence to a real [`store::Store`]:
/// the definitions and associations tables the egui
/// shell writes through.
#[cfg(feature = "archive")]
#[must_use]
pub fn store_labels(store: Arc<std::sync::Mutex<store::Store>>) -> LabelArchiveStore {
    let load_store = store.clone();
    let save_store = store.clone();
    let delete_store = store.clone();
    let chat_store = store.clone();
    LabelArchiveStore {
        load: Arc::new(move || {
            let store = load_store.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let (definitions_loaded, labels) = match store.labels() {
                Ok(labels) => (true, labels),
                Err(_) => (false, Vec::new()),
            };
            LabelArchive {
                definitions_loaded,
                labels,
                chat_labels: store.chat_labels().unwrap_or_default(),
                message_labels: store.message_labels().unwrap_or_default(),
            }
        }),
        save_label: Arc::new(move |label| {
            let store = save_store.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let _ = store.set_label(label);
        }),
        delete_label: Arc::new(move |label_id| {
            let store = delete_store.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let _ = store.delete_label(label_id);
        }),
        set_chat_label: Arc::new(move |label_id, chat_jid, labeled| {
            let store = chat_store.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let _ = store.set_chat_label(label_id, chat_jid, labeled);
        }),
        set_message_label: Arc::new(move |label_id, chat_jid, message_id, labeled| {
            let store = store.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let _ = store.set_message_label(label_id, chat_jid, message_id, labeled);
        }),
    }
}

/// Archive persistence for the quick reply set as the
/// adapter consumes it: load once at attach, then write
/// through on every sync adoption (an edit report, a
/// deletion report, the delete ack), never on an
/// optimistic own save or a delete dispatch, whose
/// failure rollback the archive must not need to undo,
/// the egui discipline. Closures, not the store type,
/// for the same reason [`ArchiveSearch`] is one.
#[derive(Clone)]
pub struct QuickReplyArchiveStore {
    /// The launch seed, in id order.
    pub load: Arc<dyn Fn() -> Vec<crate::backend::QuickReply> + Send + Sync>,
    /// Insert or replace one reply.
    pub save_reply: Arc<dyn Fn(&crate::backend::QuickReply) + Send + Sync>,
    /// Delete one reply.
    pub delete_reply: Arc<dyn Fn(&str) + Send + Sync>,
}

/// Binds quick reply persistence to a real
/// [`store::Store`]: the quick replies table the egui
/// shell writes through. A load that fails (corrupt
/// keywords included) seeds nothing rather than an
/// emptied set a later write could file back over the
/// stored rows, the store's own rule.
#[cfg(feature = "archive")]
#[must_use]
pub fn store_quick_replies(store: Arc<std::sync::Mutex<store::Store>>) -> QuickReplyArchiveStore {
    let load_store = store.clone();
    let save_store = store.clone();
    QuickReplyArchiveStore {
        load: Arc::new(move || {
            let store = load_store.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            store
                .quick_replies()
                .unwrap_or_default()
                .into_iter()
                .map(|reply| crate::backend::QuickReply {
                    id: reply.id,
                    shortcut: reply.shortcut,
                    message: reply.message,
                    keywords: reply.keywords,
                    count: reply.count,
                })
                .collect()
        }),
        save_reply: Arc::new(move |reply| {
            let store = save_store.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let _ = store.set_quick_reply(&backend::LiveQuickReply {
                id: reply.id.clone(),
                shortcut: reply.shortcut.clone(),
                message: reply.message.clone(),
                keywords: reply.keywords.clone(),
                count: reply.count,
            });
        }),
        delete_reply: Arc::new(move |id| {
            let store = store.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let _ = store.delete_quick_reply(id);
        }),
    }
}

/// Binds archive search to a real [`store::Store`]. Store
/// errors travel as the closure's error so the shell paints
/// a failed state with its retry, never no results.
#[cfg(feature = "archive")]
#[must_use]
pub fn store_search(store: Arc<std::sync::Mutex<store::Store>>) -> ArchiveSearch {
    // The store wraps one rusqlite connection and is not Sync,
    // so the host shares it behind a mutex, the same shape the
    // egui app keeps its archive handle in.
    Arc::new(move |query, limit| {
        store
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .search_messages(query, limit)
            .map(|hits| hits.into_iter().map(archive_hit).collect())
            .map_err(|error| error.to_string())
    })
}

/// One store hit as the adapter's hit, field for field.
#[cfg(feature = "archive")]
fn archive_hit(hit: store::SearchHit) -> ArchiveHit {
    ArchiveHit {
        chat_jid: hit.chat_jid,
        message_id: hit.message_id,
        sender: hit.sender,
        body: hit.body,
        timestamp: hit.timestamp,
        from_me: hit.from_me,
    }
}

/// Binds the archive reads to one real
/// [`store::Store`]: global search, jump to date, the
/// starred rows, and the history page a jump outside
/// the loaded rows pages in, sharing the one mutex the
/// host opened.
#[cfg(feature = "archive")]
#[must_use]
pub fn store_archive(store: Arc<std::sync::Mutex<store::Store>>) -> ArchiveAccess {
    let day_store = store.clone();
    let starred_store = store.clone();
    let page_store = store.clone();
    ArchiveAccess {
        search: store_search(store),
        day: Arc::new(move |start, end, limit| {
            day_store
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .messages_between(start, end, limit)
                .map(|hits| hits.into_iter().map(archive_hit).collect())
                .map_err(|error| error.to_string())
        }),
        starred: Arc::new(move || {
            starred_store
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .starred_messages()
                .map_err(|error| error.to_string())
        }),
        page: Arc::new(move |chat_jid, before_ts, before_id, limit| {
            page_store
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .messages_before(chat_jid, before_ts, before_id, limit)
                .map_err(|error| error.to_string())
        }),
    }
}

// ---------------------------------------------------------------------------
// Cache entries: the port snapshot plus the wire facts the snapshot
// cannot carry but later commands and derivations still need.
// ---------------------------------------------------------------------------

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender as CommandSender};
use std::sync::{Mutex, MutexGuard};

use backend::{
    mint_message_id, AccountRestrictionKind as WireRestrictionKind, BackendChannels,
    BackendCommand as WireCommand, BackendEvent as WireEvent,
    CallAudioControl as WireCallAudioControl, CallControl as WireCallControl,
    CallPhase as WireCallPhase, CallRecord, ChatAction, CommunityOverview, CommunitySubgroupInfo,
    DeliveryState, EventRsvp as WireRsvp, HistoryMessageRecord, HistoryShareReport, LabelAction,
    LiveChannel, LiveChannelRole, LiveChat, LiveChatKind, LiveMessage, LiveMessageKind,
    LiveNoticeKind, LivePreview, LiveStatus, MediaKind, ParticipantOp, PhotoRef,
    PinDuration as WirePinDuration, PosterRef, QuotedRef, ReceiptKind, VideoRef, VoiceRef,
};

use crate::backend::{
    assemble_snapshot, discover_gpui_slots, next_gpui_slot, record_registry_label,
    taken_gpui_slots, valid_user_jid, validate_label_name, validate_quick_reply,
    AccountRestrictionKind, AccountSlotInfo, BackendError, BackendEvent as PortEvent, BackendPort,
    BackendResult, BlockedContact, BroadcastListInfo, BusinessCatalog, BusinessCategories,
    BusinessCategory, BusinessDayHours, BusinessOrder, BusinessOrderItem, BusinessOrderLoad,
    BusinessOrderSummary, BusinessProduct, BusinessProfile, BusinessProfileState,
    BusinessProfileUpdate, CallControlKind, CallLinkPreview, CallParticipant, CallPhase,
    CallWaitingUser, ChannelActionKind, CommunityActionKind, ContactCard, ContactLookup,
    EventDraftFields, GroupActionKind, GroupInfo, GroupJoinRequest, GroupMember, GroupPermission,
    GroupPermissions, GroupReportedMessage, InvitePreview, OutgoingMedia, OutgoingMediaKind,
    OutgoingStatusMedia, PrivacyCategory, PrivacyRecord, QuickReply, SearchHit, StatusContactInfo,
};
use crate::model::{
    apply_actor_reaction, apply_my_reaction, format_clock, is_meta_ai_jid, Call, CallDirection,
    CallId, CallKind, Channel, ChannelId, ChannelInfo, ChannelPoll, ChannelPollOption, ChannelPost,
    ChannelPostKind, ChannelRole, Chat, ChatFilter, ChatId, ChatKind, Community, CommunityId,
    CommunityMember, CommunityOtherGroup, ContactMessage, DemoModel, EventMessage, EventRsvp,
    Label, LinkPreview, MediaAutoDownload, Message, MessageId, MessageKind, MessageReceipt,
    MessageStatus, NoticeKind, PhotoBytes, PinDuration, PollMessage, Privacy,
    ReceiptKind as ModelReceiptKind, Sender, Settings, StatusAudience, StatusAudienceMode,
    StatusId, StatusKind, StatusMediaFetch, StatusUpdate, StatusVideoSource, StatusViewer,
    MAX_PINNED_CHATS,
};
use crate::storage::{ClearOutcome, StorageClear, StorageReport, StorageRoots};

/// The broadcast address statuses arrive under. It is never a
/// chat row, the same filter the egui app applies to its roster.
const STATUS_BROADCAST_JID: &str = "status@broadcast";

/// Whether the local-preference half of the port
/// settings moved: what the settings document carries
/// and nothing the wire owns.
fn local_settings_changed(a: &Settings, b: &Settings) -> bool {
    a.theme != b.theme
        || a.enter_to_send != b.enter_to_send
        || a.animated_autoplay != b.animated_autoplay
        || a.keep_chats_archived != b.keep_chats_archived
        || a.notify_messages != b.notify_messages
        || a.notify_groups != b.notify_groups
        || a.notify_status != b.notify_status
        || a.notify_calls != b.notify_calls
        || a.notification_sound != b.notification_sound
        || a.message_preview_in_notifications != b.message_preview_in_notifications
        || a.update_last_check != b.update_last_check
        || a.update_auto_check != b.update_auto_check
        || a.tray_residence != b.tray_residence
        || a.autostart != b.autostart
        || a.app_lock_enabled != b.app_lock_enabled
        || a.lock_code != b.lock_code
        || a.auto_download_photos != b.auto_download_photos
        || a.auto_download_audio != b.auto_download_audio
        || a.auto_download_videos != b.auto_download_videos
        || a.auto_download_documents != b.auto_download_documents
        || a.link_previews != b.link_previews
        || a.default_ephemeral_secs != b.default_ephemeral_secs
        || a.chat_doodle != b.chat_doodle
        || a.font_size_points != b.font_size_points
        || a.replace_emoticons != b.replace_emoticons
        || a.spell_check != b.spell_check
        || a.spell_personal != b.spell_personal
        || a.notify_outgoing_sound != b.notify_outgoing_sound
        || a.language != b.language
        || a.theme_system != b.theme_system
        || a.advanced_render_scale != b.advanced_render_scale
        || a.advanced_frame_cap != b.advanced_frame_cap
        || a.advanced_animations != b.advanced_animations
        || a.advanced_debug != b.advanced_debug
        || a.advanced_media_cap != b.advanced_media_cap
        || a.advanced_cache_scale != b.advanced_cache_scale
        || a.custom_theme != b.custom_theme
        || a.chat_wallpaper != b.chat_wallpaper
        || a.wallpaper_photo != b.wallpaper_photo
}

/// Applies one parsed settings document's local keys
/// over `settings`, the egui loader's fallbacks (which
/// are the model defaults). Unknown keys and wrong
/// types are ignored, never an error.
fn apply_local_settings(settings: &mut Settings, doc: &serde_json::Value) {
    // The egui ThemeId spellings; Auto has no port
    // standing yet, so it leaves the scheme standing.
    match doc["theme"].as_str() {
        Some("Light") => {
            settings.theme = crate::model::Theme::Light;
            settings.theme_system = false;
        }
        Some("Dark") => {
            settings.theme = crate::model::Theme::Dark;
            settings.theme_system = false;
        }
        // The egui Auto spelling: follow the system
        // appearance; the shell resolves the scheme.
        Some("Auto") => settings.theme_system = true,
        _ => {}
    }
    settings.enter_to_send = doc["enter_sends"].as_bool().unwrap_or(true);
    settings.animated_autoplay = doc["animated_autoplay"].as_bool().unwrap_or(true);
    settings.keep_chats_archived = doc["keep_archived"].as_bool().unwrap_or(true);
    settings.notify_messages = doc["notify_messages"].as_bool().unwrap_or(true);
    settings.notify_groups = doc["notify_groups"].as_bool().unwrap_or(true);
    settings.notify_status = doc["notify_status"].as_bool().unwrap_or(false);
    settings.notify_calls = doc["notify_calls"].as_bool().unwrap_or(true);
    settings.notification_sound = doc["notify_sound"].as_bool().unwrap_or(true);
    settings.message_preview_in_notifications = doc["notify_preview"].as_bool().unwrap_or(false);
    // The egui update keys: the stamp only moves on a
    // completed check, and the opt-out defaults on.
    settings.update_last_check = doc["update_last_check"].as_u64().unwrap_or(0);
    settings.update_auto_check = doc["update_auto_check"].as_bool().unwrap_or(true);
    // Tray residence rests on and autostart rests off,
    // the egui defaults. This slot's document never
    // carried the egui pre-stamp ambient false, so a
    // stored value here is a choice and wins as written;
    // a missing key keeps the default.
    settings.tray_residence = doc["tray_residence"].as_bool().unwrap_or(true);
    settings.autostart = doc["autostart"].as_bool().unwrap_or(false);
    // The lock code verifier, under the egui document's
    // key names. Only the salt and the iterated digest
    // persist, never the code; a malformed pair loads as
    // no code, and app lock only counts with a verifier
    // to unlock with.
    settings.lock_code = match (doc["lock_salt"].as_str(), doc["lock_hash"].as_str()) {
        (Some(salt), Some(digest)) => core::lockcode::LockCode::from_parts(salt, digest),
        _ => None,
    };
    settings.app_lock_enabled =
        doc["app_lock_enabled"].as_bool().unwrap_or(false) && settings.lock_code.is_some();
    settings.auto_download_photos = match doc["auto_download_photos"].as_str() {
        Some("never") => MediaAutoDownload::Never,
        Some("wifi_and_mobile") => MediaAutoDownload::WifiAndMobile,
        _ => MediaAutoDownload::Wifi,
    };
    // The About emoji and duration the read-back never
    // carries, under the egui document's key names.
    settings.about_emoji = doc["my_about_emoji"].as_str().unwrap_or_default().to_owned();
    settings.about_expiry_secs = doc["my_about_expiry_secs"].as_u64();
    // The custom theme under the egui document's
    // `custom_theme` key; a malformed value loads as the
    // disabled native theme, never a guessed accent.
    settings.custom_theme = serde_json::from_value(doc["custom_theme"].clone()).unwrap_or_default();
    settings.chat_wallpaper = doc["chat_wallpaper"].as_str().unwrap_or("default").to_owned();
    // Batch 28 settings, under the egui key names and
    // defaults: link previews, the default timer (only
    // the protocol durations load), doodle, emoticons,
    // spell check with its personal words, outgoing
    // sound, and the advanced debug, media cap and
    // cache scale, each clamped to its offered set.
    settings.auto_download_audio = MediaAutoDownload::from_key(doc["auto_download_audio"].as_str());
    settings.auto_download_videos = match doc["auto_download_videos"].as_str() {
        Some("wifi") => MediaAutoDownload::Wifi,
        Some("wifi_and_mobile") => MediaAutoDownload::WifiAndMobile,
        _ => MediaAutoDownload::Never,
    };
    settings.auto_download_documents =
        MediaAutoDownload::from_key(doc["auto_download_documents"].as_str());
    settings.link_previews = doc["link_previews"].as_bool().unwrap_or(true);
    settings.default_ephemeral_secs = match doc["default_ephemeral_secs"].as_u64() {
        Some(secs) if core::model::EPHEMERAL_OPTIONS.contains(&(secs as u32)) => secs as u32,
        _ => 0,
    };
    settings.chat_doodle = doc["chat_doodle"].as_bool().unwrap_or(true);
    settings.font_size_points = match doc["font_size"].as_u64() {
        Some(14) => 14,
        Some(18) => 18,
        _ => 16,
    };
    settings.replace_emoticons = doc["replace_emoticons"].as_bool().unwrap_or(true);
    settings.spell_check = doc["spell_check"].as_bool().unwrap_or(true);
    settings.spell_personal = doc["spell_personal"]
        .as_array()
        .map(|words| words.iter().filter_map(|w| w.as_str().map(ToOwned::to_owned)).collect())
        .unwrap_or_default();
    settings.notify_outgoing_sound = doc["notify_outgoing_sound"].as_bool().unwrap_or(false);
    settings.language = doc["language"].as_str().and_then(crate::i18n::Locale::from_code);
    settings.advanced_render_scale = match doc["advanced_render_scale"].as_u64() {
        Some(value @ (75 | 90 | 110 | 125 | 150)) => value as u32,
        _ => 100,
    };
    settings.advanced_frame_cap = match doc["advanced_frame_cap"].as_u64() {
        Some(value @ (30 | 60 | 120)) => value as u32,
        _ => 0,
    };
    settings.advanced_animations = doc["advanced_animations"].as_bool().unwrap_or(true);
    settings.advanced_debug = doc["advanced_debug"].as_bool().unwrap_or(false);
    settings.advanced_media_cap = match doc["advanced_media_cap"].as_u64() {
        Some(512) => 512,
        Some(2048) => 2048,
        _ => 1024,
    };
    settings.advanced_cache_scale = match doc["advanced_cache_scale"].as_u64() {
        Some(50) => 50,
        Some(200) => 200,
        Some(400) => 400,
        _ => 100,
    };
}

/// Stamps the local preferences into a settings
/// document under the egui key names.
fn write_local_settings(doc: &mut serde_json::Value, settings: &Settings) {
    doc["theme"] = serde_json::json!(if settings.theme_system {
        "Auto"
    } else {
        match settings.theme {
            crate::model::Theme::Light => "Light",
            crate::model::Theme::Dark => "Dark",
        }
    });
    doc["enter_sends"] = serde_json::json!(settings.enter_to_send);
    doc["animated_autoplay"] = serde_json::json!(settings.animated_autoplay);
    doc["keep_archived"] = serde_json::json!(settings.keep_chats_archived);
    // The retired master switch key leaves the document
    // on the next save: the category switches are the
    // whole gate, the egui rule, and a stored master
    // value must not linger as a second opinion.
    if let Some(object) = doc.as_object_mut() {
        object.remove("notifications_enabled");
    }
    doc["notify_messages"] = serde_json::json!(settings.notify_messages);
    doc["notify_groups"] = serde_json::json!(settings.notify_groups);
    doc["notify_status"] = serde_json::json!(settings.notify_status);
    doc["notify_calls"] = serde_json::json!(settings.notify_calls);
    doc["notify_sound"] = serde_json::json!(settings.notification_sound);
    doc["notify_preview"] = serde_json::json!(settings.message_preview_in_notifications);
    doc["update_last_check"] = serde_json::json!(settings.update_last_check);
    doc["update_auto_check"] = serde_json::json!(settings.update_auto_check);
    doc["tray_residence"] = serde_json::json!(settings.tray_residence);
    doc["autostart"] = serde_json::json!(settings.autostart);
    doc["app_lock_enabled"] = serde_json::json!(settings.app_lock_enabled);
    doc["lock_salt"] = serde_json::json!(settings.lock_code.as_ref().map(|c| c.salt()));
    doc["lock_hash"] = serde_json::json!(settings.lock_code.as_ref().map(|c| c.digest()));
    doc["auto_download_photos"] = serde_json::json!(match settings.auto_download_photos {
        MediaAutoDownload::Never => "never",
        MediaAutoDownload::Wifi => "wifi",
        MediaAutoDownload::WifiAndMobile => "wifi_and_mobile",
    });
    doc["my_about_emoji"] = serde_json::json!(settings.about_emoji);
    doc["my_about_expiry_secs"] = serde_json::json!(settings.about_expiry_secs);
    doc["custom_theme"] =
        serde_json::to_value(&settings.custom_theme).unwrap_or(serde_json::Value::Null);
    doc["chat_wallpaper"] = serde_json::json!(settings.chat_wallpaper);
    doc["auto_download_audio"] = serde_json::json!(settings.auto_download_audio.key());
    doc["auto_download_videos"] = serde_json::json!(settings.auto_download_videos.key());
    doc["auto_download_documents"] = serde_json::json!(settings.auto_download_documents.key());
    doc["link_previews"] = serde_json::json!(settings.link_previews);
    doc["default_ephemeral_secs"] = serde_json::json!(settings.default_ephemeral_secs);
    doc["chat_doodle"] = serde_json::json!(settings.chat_doodle);
    doc["font_size"] = serde_json::json!(settings.font_size_points);
    doc["replace_emoticons"] = serde_json::json!(settings.replace_emoticons);
    doc["spell_check"] = serde_json::json!(settings.spell_check);
    doc["spell_personal"] = serde_json::json!(settings.spell_personal);
    doc["notify_outgoing_sound"] = serde_json::json!(settings.notify_outgoing_sound);
    doc["language"] = serde_json::json!(settings.language.map(|locale| locale.code()));
    doc["advanced_render_scale"] = serde_json::json!(settings.advanced_render_scale);
    doc["advanced_frame_cap"] = serde_json::json!(settings.advanced_frame_cap);
    doc["advanced_animations"] = serde_json::json!(settings.advanced_animations);
    doc["advanced_debug"] = serde_json::json!(settings.advanced_debug);
    doc["advanced_media_cap"] = serde_json::json!(settings.advanced_media_cap);
    doc["advanced_cache_scale"] = serde_json::json!(settings.advanced_cache_scale);
}

/// The wallpaper photo file beside the slot settings
/// document. The bytes live outside the document so a
/// photo never bloats every settings save.
fn wallpaper_photo_path(settings_file: &std::path::Path) -> std::path::PathBuf {
    settings_file.with_file_name("wallpaper.jpg")
}

/// The settings document key of one chat's draft: the
/// egui chat id, FNV-1a over the chat JID, written as a
/// decimal string because JSON object keys are strings.
/// The same derivation the egui `jid_id` uses, so a
/// document either shell wrote reads back whole in the
/// other.
fn draft_document_key(chat_jid: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in chat_jid.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Clears the ended account's persisted state from the
/// slot settings document before a relink respawn reads
/// it back: the lock code verifier and its app-lock
/// switch (logging out is the documented recovery for a
/// forgotten code, and a fresh link starts without one,
/// the egui teardown), the About emoji standing (the
/// ended account's own-profile state) and the parked
/// composer drafts with their comment targets (the
/// ended account's unsent words, never the next
/// account's to inherit). Device-local
/// preferences in the same document (theme, wallpaper,
/// notification switches, the update stamp) stand, the
/// way the egui settings survive a logout. A missing or
/// malformed document is already clear; every other key
/// is preserved verbatim.
pub fn clear_persisted_account_state(settings_file: &std::path::Path) {
    let Ok(text) = std::fs::read_to_string(settings_file) else {
        return;
    };
    let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(&text) else {
        return;
    };
    let Some(object) = doc.as_object_mut() else {
        return;
    };
    object.remove("lock_salt");
    object.remove("lock_hash");
    object.remove("my_about_emoji");
    object.remove("my_about_expiry_secs");
    object.remove("blocked_jids");
    object.remove("sticker_favorites");
    object.remove("drafts");
    object.remove("draft_comment_targets");
    // `local_sticker_favorites` stands: pack favorites
    // are a device preference, not the ended account's
    // state, and survive a relink like the theme does.
    object.insert("app_lock_enabled".to_owned(), serde_json::json!(false));
    let tmp = settings_file.with_extension("json.tmp");
    if std::fs::write(&tmp, doc.to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, settings_file);
    }
}

/// How many archive hits one port search asks the store for. The
/// port has no paging yet, so this bounds one result list the way
/// the egui global search bounds its own.
const SEARCH_LIMIT: usize = 200;

/// The device's local zone, resolved once: the `TZ`
/// environment variable when it names an IANA zone, else
/// the system zone. `None` when neither resolves, in
/// which case every helper below falls back to UTC. The
/// same resolution the egui app's `live::timefmt` uses, so
/// both apps read one clock on one device.
fn local_zone() -> Option<tz::TimeZoneRef<'static>> {
    static ZONE: std::sync::OnceLock<Option<tz::TimeZoneRef<'static>>> = std::sync::OnceLock::new();
    *ZONE.get_or_init(|| {
        if let Ok(tz) = std::env::var("TZ") {
            let name = tz.trim().trim_start_matches(':');
            if !name.is_empty() {
                if let Some(zone) = tzdb::tz_by_name(name) {
                    return Some(zone);
                }
                // A TZ that names a zoneinfo file path
                // rather than a bare zone name.
                if let Some(idx) = name.rfind("zoneinfo/") {
                    if let Some(zone) = tzdb::tz_by_name(&name[idx + "zoneinfo/".len()..]) {
                        return Some(zone);
                    }
                }
            }
        }
        tzdb::local_tz()
    })
}

/// Seconds the device zone is ahead of UTC at
/// `timestamp`, for day decisions outside this module
/// (the restriction notice names its end day on the
/// reader's local grid, the egui `fmt_day_in_zone`
/// rule, never the UTC grid).
pub(crate) fn local_utc_offset_seconds(timestamp: i64) -> i64 {
    utc_offset_in_zone(timestamp, local_zone())
}

/// Seconds the zone is ahead of UTC at `timestamp`
/// (negative when behind), DST included.
fn utc_offset_in_zone(timestamp: i64, zone: Option<tz::TimeZoneRef<'static>>) -> i64 {
    zone.and_then(|zone| zone.find_local_time_type(timestamp).ok())
        .map_or(0, |local| i64::from(local.ut_offset()))
}

/// Whole minutes on the zone's local wall-clock grid: the
/// model's minute values are wall minutes, so
/// `format_clock` and `format_day_label` read local time
/// and local day boundaries with no offset of their own.
/// This is the egui app's display grid (`timestamp +
/// utc_offset`, then clock and day read off it) folded
/// into the one conversion every wire timestamp crosses.
fn minutes_in_zone(unix_seconds: i64, zone: Option<tz::TimeZoneRef<'static>>) -> i64 {
    (unix_seconds + utc_offset_in_zone(unix_seconds, zone)).div_euclid(60)
}

/// Wall-clock unix seconds, for call start stamps the
/// wire events do not carry.
fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0))
}

/// Whether two addresses name the same account,
/// ignoring a device suffix (`user:21@server` against
/// `user@server`), the egui call identity rule.
fn same_call_jid(a: &str, b: &str) -> bool {
    fn bare(jid: &str) -> String {
        let (user, server) = jid.split_once('@').unwrap_or((jid, ""));
        let user = user.split(':').next().unwrap_or(user);
        format!("{user}@{server}")
    }
    bare(a) == bare(b)
}

/// [`minutes_in_zone`] for the device's local zone.
fn minutes(unix_seconds: i64) -> i64 {
    minutes_in_zone(unix_seconds, local_zone())
}

/// The wall clock in unix seconds, for a post whose
/// answer carries no timestamp of its own.
fn now_unix_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
}

/// The inverse crossing for a form's wall-clock minutes:
/// the unix instant that wall time names in the device
/// zone, the egui `unix_from_local_wall`. The offset is
/// read at the guessed instant and once more at the
/// corrected one, so a DST edge settles on the offset
/// actually standing there.
fn unix_from_wall_minutes(wall_minutes: i64) -> i64 {
    unix_from_wall_minutes_in(wall_minutes, local_zone())
}

fn unix_from_wall_minutes_in(wall_minutes: i64, zone: Option<tz::TimeZoneRef<'static>>) -> i64 {
    let guess = wall_minutes * 60;
    let corrected = guess - utc_offset_in_zone(guess, zone);
    guess - utc_offset_in_zone(corrected, zone)
}

/// Wall minutes for a business profile's own timezone,
/// the egui `open_status` reading: the profile zone when
/// it names a known one, the device zone the model clock
/// already stands on when it names none or an unknown
/// one. `wall_minutes` is the model clock, device-local
/// wall minutes, so the crossing goes back through the
/// unix instant that wall time names before the profile
/// zone reads it; applying the profile offset to the
/// wall grid directly would count the device offset
/// twice east or west of UTC.
pub(crate) fn profile_zone_minutes(wall_minutes: i64, timezone: Option<&str>) -> i64 {
    profile_zone_minutes_in(wall_minutes, local_zone(), timezone)
}

fn profile_zone_minutes_in(
    wall_minutes: i64,
    local: Option<tz::TimeZoneRef<'static>>,
    timezone: Option<&str>,
) -> i64 {
    let Some(zone) = timezone.and_then(tzdb::tz_by_name) else {
        return wall_minutes;
    };
    minutes_in_zone(unix_from_wall_minutes_in(wall_minutes, local), Some(zone))
}

/// Wire member rows into port members. An empty display
/// name stays empty here; the shell resolves its label
/// from the roster or masks the address, never painting
/// a raw phone number or LID as a name.
fn member_rows(rows: Vec<(String, String, bool, Option<String>)>) -> Vec<CommunityMember> {
    rows.into_iter()
        .map(|(address, label, admin, member_label)| CommunityMember {
            address,
            label,
            admin,
            member_label,
        })
        .collect()
}

/// Whether a label is just a formatted phone number
/// standing in for an unresolved name.
fn is_phone_label(label: &str) -> bool {
    let digits = label.chars().filter(char::is_ascii_digit).count();
    digits >= 7
        && label.chars().all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '(' | ')'))
}

/// Substitutes every whole `@<user>` mention token in one
/// pass, returning the display body and the exact range
/// each substituted mention stands at there. A token is
/// whole only when the character before `@` is not a word
/// character or another `@` (`foo@628111` and `@@628111`
/// stand as typed) and the character after the user is not
/// a word character (`@628111abc`, `@628111_foo` and a
/// longer number stand as typed). One pass over the raw
/// body is what keeps the ranges true: no later
/// substitution can shift an earlier span, and a typed
/// lookalike of a display name never gains a span.
fn substitute_mentions(
    body: &str,
    replacements: &[(String, String)],
) -> (String, Vec<crate::model::MentionSpan>) {
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut order: Vec<&(String, String)> = replacements.iter().collect();
    order.sort_by_key(|(user, _)| std::cmp::Reverse(user.len()));
    let mut display = String::with_capacity(body.len());
    let mut spans = Vec::new();
    let mut rest = body;
    let mut prev: Option<char> = None;
    while let Some(at) = rest.find('@') {
        let (before, tail) = rest.split_at(at);
        display.push_str(before);
        let before_char = before.chars().last().or(prev);
        let after = &tail[1..];
        let landed = if matches!(before_char, Some(c) if is_word(c) || c == '@') {
            None
        } else {
            order.iter().find_map(|(user, text)| {
                let rest_after = after.strip_prefix(user.as_str())?;
                if matches!(rest_after.chars().next(), Some(c) if is_word(c)) {
                    None
                } else {
                    Some((text, rest_after))
                }
            })
        };
        match landed {
            Some((text, rest_after)) => {
                let start = display.len();
                display.push_str(text);
                spans.push(crate::model::MentionSpan::new(text.clone(), start..display.len()));
                prev = text.chars().last();
                rest = rest_after;
            }
            None => {
                display.push('@');
                prev = Some('@');
                rest = after;
            }
        }
    }
    display.push_str(rest);
    (display, spans)
}

/// The label for one person the wire named by address:
/// a roster name or a backend-carried name wins, else
/// the formatted number for a phone address (the
/// native unsaved-contact label) or the masked
/// identifier for a LID, the egui
/// `resolve_person_label` rule. Never a raw JID.
fn person_label(roster_name: Option<&str>, backend_name: &str, address: &str) -> String {
    let backend_name = backend_name.trim();
    if !backend_name.is_empty() && !backend_name.contains('\u{2022}') {
        return backend_name.to_owned();
    }
    if let Some(name) = roster_name.map(str::trim).filter(|name| !name.is_empty()) {
        return name.to_owned();
    }
    let user = address.split('@').next().unwrap_or(address);
    let user = user.split(':').next().unwrap_or(user);
    if address.ends_with("@s.whatsapp.net")
        && (7..=15).contains(&user.len())
        && user.bytes().all(|byte| byte.is_ascii_digit())
    {
        return format!("+{user}");
    }
    if user.len() >= 7 && user.bytes().all(|byte| byte.is_ascii_digit()) {
        format!("{} \u{2022}\u{2022}\u{2022} {}", &user[..3], &user[user.len() - 4..])
    } else {
        user.to_owned()
    }
}

/// A username as the picker classified it: no `@`,
/// lowercased, so a wire answer keys to the standing
/// check however the server spelled it back.
fn normalize_handle(username: &str) -> String {
    username.trim().trim_start_matches('@').to_lowercase()
}

/// The avatar tint seed for one wire identity. The wire
/// carries no seed (`LiveChat` has no such field); the
/// core model's `avatar_seed` is derived in the egui app
/// as `jid_id(jid) % 251` over an FNV-1a hash of the JID,
/// and this is that same derivation, so both apps tint
/// one identity with one hue. Whether native assigns the
/// same slot stays UNVERIFIED, as the egui table records.
fn avatar_seed(jid: &str) -> u8 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in jid.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash % 251) as u8
}

/// The wire kind one address states by its server alone,
/// for a chat filed before its roster row lands.
fn live_kind_of(jid: &str) -> LiveChatKind {
    if jid.ends_with("@g.us") {
        LiveChatKind::Group
    } else if jid.ends_with("@newsletter") {
        LiveChatKind::Channel
    } else if jid.ends_with("@broadcast") {
        LiveChatKind::Broadcast
    } else {
        LiveChatKind::Dm
    }
}

struct ChatEntry {
    chat: Chat,
    /// Last-message preview text from the roster row. The port
    /// `Chat` has no preview field (the shell derives it from the
    /// last cached message), so the roster preview is kept here
    /// for search matching until history fills the cache.
    preview: String,
    wire_kind: LiveChatKind,
    parent_jid: Option<String>,
    is_parent: bool,
    ephemeral_secs: u32,
    /// The timed mute's end in unix seconds, 0 for an
    /// indefinite mute or none: the wire sends no event
    /// when a timed mute simply runs out, so the poll
    /// lifts it locally at the end, the egui tick rule.
    mute_until: i64,
    /// Presence line from the last presence event, empty until
    /// one arrives. The roster row carries no presence.
    presence: String,
    typing: bool,
    /// When the standing typing mark goes stale: the
    /// egui freshness window, so a lost stop event never
    /// leaves the row typing forever.
    typing_until: Option<std::time::Instant>,
    /// About fetch state: requested or answered. The answer
    /// itself is `chat.about`; an empty answer (unset or
    /// privacy-refused, indistinguishable on the wire)
    /// still counts as answered, so the row is not re-asked
    /// every paint.
    about_asked: bool,
    /// Avatar fetch state, the egui funnel's marks: asked
    /// (in flight or answered with bytes), or missing (the
    /// negative answer stands for the session; a transport
    /// failure clears `avatar_asked` so a later shown row
    /// retries, caller-driven, never a per-paint storm).
    avatar_asked: bool,
    avatar_missing: bool,
    /// The picture's server id from the last answer, the
    /// change token a `ContactInfo` picture id compares
    /// against before the cached bytes are trusted.
    picture_id: Option<String>,
}

impl ChatEntry {
    fn refresh_subtitle(&mut self) {
        // Typing stands as its own fact on the chat; the
        // subtitle keeps the presence line under it, so the
        // row and header can paint the localized typing
        // line and fall back to presence when it stops.
        self.chat.typing = self.typing;
        self.chat.subtitle = self.presence.clone();
    }
}

/// Full-photo fetch state for one message, the egui
/// `PhotoFetchState` plus its landed mark: the thumbnail
/// paints from upsert either way, so this only governs
/// whether the full-pixel fetch may be sent again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PhotoFetch {
    /// Never asked; a shown row may ask.
    Idle,
    /// Asked; the answer has not landed.
    Loading,
    /// Full pixels landed on the message; never ask again.
    Loaded,
    /// The fetch failed; only the retry gesture re-asks.
    Failed,
}

#[derive(Clone)]
struct MessageMeta {
    sender_jid: Option<String>,
    from_me: bool,
    timestamp: i64,
    /// The wire kind is a photo, the one kind the
    /// `FetchPhoto` command serves. Video and sticker
    /// messages share the port `Image` kind but fetch
    /// through their own commands, so they never enter
    /// the photo fetch.
    is_photo: bool,
    /// View-once: no thumbnail, no reference, no fetch,
    /// no stored bytes, ever.
    view_once: bool,
    /// The photo's archived re-download reference, kept
    /// beside the message the way the egui session keeps
    /// `photo_refs`, so a photo the backend no longer
    /// holds in its session cache stays fetchable. Never
    /// kept for view-once media.
    photo_ref: Option<PhotoRef>,
    photo_fetch: PhotoFetch,
    /// The wire kind is a voice note, the one kind the
    /// `FetchVoice` and `MarkAsPlayed` commands serve.
    is_voice: bool,
    /// The voice note's archived re-download reference,
    /// kept beside the message the way the egui session
    /// keeps `voice_refs`. Never kept for view-once
    /// media.
    voice_ref: Option<VoiceRef>,
    /// Voice fetch state, the poster fetch's dedupe:
    /// auto-download prefetches an idle note once, a
    /// failed prefetch waits for the user's own tap,
    /// and a landed note never prefetches again even
    /// after the shell's byte cache evicts it.
    voice_fetch: PhotoFetch,
    /// The wire kind is a video, the one kind the
    /// `FetchVideo` and `FetchVideoPoster` commands
    /// serve.
    is_video: bool,
    /// The video's archived re-download reference, kept
    /// beside the message the way the egui session keeps
    /// `video_refs`. Never kept for view-once media:
    /// its bytes are never served to a linked device.
    video_ref: Option<VideoRef>,
    /// The hosted poster's archived reference, for a
    /// video whose payload carried no embedded
    /// thumbnail. Never kept for view-once media.
    poster_ref: Option<PosterRef>,
    /// Poster fetch state, the photo fetch's dedupe:
    /// asked once per shown video without a thumbnail.
    poster_fetch: PhotoFetch,
    /// Channel post facts the port message cannot carry:
    /// the server id votes and counters key on, the poll
    /// standing, the reaction summary, and the view
    /// count, all from the wire message whole.
    server_id: Option<u64>,
    poll: Option<ChannelPoll>,
    reactions: Vec<(String, u32)>,
    my_reaction: Option<String>,
    views: Option<u64>,
    /// Other actors' standing reactions, actor to emoji,
    /// so a changed or cleared reaction adjusts the tally
    /// instead of double-counting, the status accounting
    /// applied to messages. Seeded empty: the upsert tally
    /// is the snapshot, this map only knows actors this
    /// session watched react.
    reaction_actors: BTreeMap<String, String>,
    /// Other voters' latest poll ballots, voter JID to
    /// picks, the aggregation table `PollVote` diffs
    /// against; seeded from the upsert's archived
    /// ballots, my own ballot never stands here.
    poll_ballots: Vec<(String, Vec<usize>)>,
    /// Other responders' latest event answers, the
    /// poll ballots' counterpart.
    event_ballots: Vec<(String, WireRsvp)>,
    /// The wire mentioned-JID list the message carries,
    /// filed beside it the way the egui session files
    /// `message_mentions`: the chat row's mention badge
    /// derives from the unread tail's lists naming the
    /// account, never from the painted body text.
    mentions: Vec<String>,
}

struct StatusEntry {
    status: StatusUpdate,
    author_jid: String,
    /// The archived re-download references the wire
    /// status carried, kept beside it the way message
    /// photo references are kept, so the media fetch can
    /// ask by reference once the session cache is gone.
    photo_ref: Option<PhotoRef>,
    video_ref: Option<VideoRef>,
    /// Other actors' standing reactions on this update,
    /// actor to emoji: the tally on the update counts
    /// from here, the egui per-actor accounting, so a
    /// changed or cleared reaction never double-counts.
    reaction_actors: BTreeMap<String, String>,
}

/// My channel reaction and its tally before a write,
/// restored whole when the write fails.
type ReactionSnapshot = (Option<String>, Vec<(String, u32)>);

/// Optimistic writes awaiting settlement for one key,
/// in dispatch order: each entry is the standing value
/// before its write and the value it intends. A
/// toggle back before the first write settles queues
/// behind it instead of overwriting its snapshot, so
/// a failure restores the right value in either
/// order: the oldest unsettled write is the one a
/// failure or confirmation names (the contract
/// carries no per-write id, and the backend answers
/// in dispatch order). When the failed write is not
/// the last, the next write's snapshot re-bases onto
/// the failed write's snapshot, because that write
/// never landed, and the standing optimistic value
/// (the last intent) stays painted.
/// A chat's mute standing: the flag with its timed
/// end in unix seconds, 0 for indefinite or none.
type MuteStanding = (bool, i64);

struct PendingQueue<P, I> {
    entries: std::collections::VecDeque<(P, I)>,
}

impl<P, I> Default for PendingQueue<P, I> {
    fn default() -> Self {
        Self { entries: std::collections::VecDeque::new() }
    }
}

impl<P, I> PendingQueue<P, I> {
    fn push(&mut self, previous: P, intent: I) {
        self.entries.push_back((previous, intent));
    }

    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The last write's intent, the value standing
    /// painted while the queue is non-empty.
    fn final_intent(&self) -> Option<&I> {
        self.entries.back().map(|(_, intent)| intent)
    }

    /// Settles the oldest write as failed. Returns the
    /// value to restore when no write remains; with a
    /// later write still in flight the standing value
    /// is its intent and nothing restores yet.
    fn fail(&mut self) -> Option<P> {
        let (previous, _) = self.entries.pop_front()?;
        match self.entries.front_mut() {
            Some((next_previous, _)) => {
                *next_previous = previous;
                None
            }
            None => Some(previous),
        }
    }

    /// Drops the oldest write without restoring or
    /// re-basing: the write's local half stands (a
    /// read that happened here), only its sync failed.
    fn drop_oldest(&mut self) {
        self.entries.pop_front();
    }

    /// Drops every leading write whose intent the
    /// reported value confirms, in order. A write the
    /// report does not confirm stays queued: a stale
    /// seed never settles or overwrites it.
    fn confirm(&mut self, mut confirmed: impl FnMut(&I) -> bool) {
        while self.entries.front().is_some_and(|(_, intent)| confirmed(intent)) {
            self.entries.pop_front();
        }
    }
}

/// Fails the oldest write queued under `key`,
/// dropping the queue when it empties.
fn queue_fail<K: Ord, P, I>(map: &mut BTreeMap<K, PendingQueue<P, I>>, key: &K) -> Option<P> {
    let queue = map.get_mut(key)?;
    let restored = queue.fail();
    if queue.is_empty() {
        map.remove(key);
    }
    restored
}

/// Confirms the leading writes queued under `key`
/// whose intent `confirmed` accepts, dropping the
/// queue when it empties, and returns the intent
/// still standing painted, if any write remains.
fn queue_confirm<K: Ord, P, I: Clone>(
    map: &mut BTreeMap<K, PendingQueue<P, I>>,
    key: &K,
    confirmed: impl FnMut(&I) -> bool,
) -> Option<I> {
    let queue = map.get_mut(key)?;
    queue.confirm(confirmed);
    let standing = queue.final_intent().cloned();
    if queue.is_empty() {
        map.remove(key);
    }
    standing
}

/// Adopts a change report against the queue under
/// `key`: leading writes the report confirms settle,
/// and a report that contradicts the standing intent
/// supersedes the queue whole, because a change
/// report is the server's truth at its moment (a
/// remote toggle after ours), unlike a connect seed
/// fetched before a write landed. Returns the intent
/// still standing painted, if any write remains.
fn queue_adopt<K: Ord, P, I: Clone + PartialEq>(
    map: &mut BTreeMap<K, PendingQueue<P, I>>,
    key: &K,
    reported: &I,
) -> Option<I> {
    let standing = queue_confirm(map, key, |intent| intent == reported);
    match standing {
        Some(intent) if intent != *reported => {
            map.remove(key);
            None
        }
        other => other,
    }
}

/// The chat-action flags carrying a pending snapshot
/// (mute carries its own, with the timed end),
/// keyed beside the chat JID. Favorite rides its own
/// map, seeded by `FavoritesSync`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ChatFlag {
    Archived,
    Pinned,
    Locked,
}

struct ChannelEntry {
    channel: Channel,
    /// The info fetch's payload tail (admin count and
    /// follower sample), filed by `ChannelInfoFetched`
    /// and kept across metadata refreshes, which carry
    /// neither fact: a list refresh must not blank the
    /// info page's rows back to unknown.
    info: Option<ChannelInfo>,
}

/// Wire identity to port id interning, one map pair per kind.
/// Ids start at 1 and grow in arrival order, never reused within
/// the session, so a snapshot id a surface kept can never come to
/// name a different chat, message, status, channel, community,
/// or call later in the same session.
#[derive(Default)]
struct Ids {
    chats: HashMap<String, ChatId>,
    chat_wire: HashMap<ChatId, String>,
    next_chat: u32,
    messages: HashMap<(String, String), MessageId>,
    message_wire: HashMap<MessageId, (String, String)>,
    next_message: u64,
    statuses: HashMap<String, StatusId>,
    status_wire: HashMap<StatusId, String>,
    next_status: u32,
    channels: HashMap<String, ChannelId>,
    channel_wire: HashMap<ChannelId, String>,
    next_channel: u32,
    communities: HashMap<String, CommunityId>,
    community_wire: HashMap<CommunityId, String>,
    next_community: u32,
    calls: HashMap<String, CallId>,
    next_call: u32,
}

impl Ids {
    fn chat(&mut self, jid: &str) -> ChatId {
        if let Some(id) = self.chats.get(jid) {
            return *id;
        }
        self.next_chat += 1;
        let id = ChatId(self.next_chat);
        self.chats.insert(jid.to_owned(), id);
        self.chat_wire.insert(id, jid.to_owned());
        id
    }

    fn message(&mut self, chat_jid: &str, message_id: &str) -> MessageId {
        let key = (chat_jid.to_owned(), message_id.to_owned());
        if let Some(id) = self.messages.get(&key) {
            return *id;
        }
        self.next_message += 1;
        let id = MessageId(self.next_message);
        self.messages.insert(key.clone(), id);
        self.message_wire.insert(id, key);
        id
    }

    fn status(&mut self, wire_id: &str) -> StatusId {
        if let Some(id) = self.statuses.get(wire_id) {
            return *id;
        }
        self.next_status += 1;
        let id = StatusId(self.next_status);
        self.statuses.insert(wire_id.to_owned(), id);
        self.status_wire.insert(id, wire_id.to_owned());
        id
    }

    fn channel(&mut self, jid: &str) -> ChannelId {
        if let Some(id) = self.channels.get(jid) {
            return *id;
        }
        self.next_channel += 1;
        let id = ChannelId(self.next_channel);
        self.channels.insert(jid.to_owned(), id);
        self.channel_wire.insert(id, jid.to_owned());
        id
    }

    fn community(&mut self, jid: &str) -> CommunityId {
        if let Some(id) = self.communities.get(jid) {
            return *id;
        }
        self.next_community += 1;
        let id = CommunityId(self.next_community);
        self.communities.insert(jid.to_owned(), id);
        self.community_wire.insert(id, jid.to_owned());
        id
    }

    fn call(&mut self, call_id: &str) -> CallId {
        if let Some(id) = self.calls.get(call_id) {
            return *id;
        }
        self.next_call += 1;
        let id = CallId(self.next_call);
        self.calls.insert(call_id.to_owned(), id);
        id
    }
}

// ---------------------------------------------------------------------------
// The adapter
// ---------------------------------------------------------------------------

/// One label definition in the cache; associations live
/// in the adapter's `chat_labels` and `message_labels`
/// maps, so a definition report never has to restate
/// them. The wire classification rides along whole: it
/// is the only honest signal for the custom-list split.
struct LabelEntry {
    name: String,
    color: i32,
    predefined_id: Option<i32>,
    list_type: Option<i32>,
}

/// One catalog in the cache: the port state plus the
/// load-more cursor the port state only flags.
#[derive(Default)]
struct CatalogEntry {
    catalog: BusinessCatalog,
    after: Option<String>,
}

/// One product image fetch standing: in flight, landed
/// bytes, or failed (the tile keeps its neutral form and
/// the failure is never re-asked per paint).
enum ProductImage {
    Loading,
    Ready(PhotoBytes),
    Failed,
}

/// One order filed from its order message; the token is
/// the details fetch's capability and never leaves the
/// adapter.
struct OrderEntry {
    chat_id: ChatId,
    item_count: u32,
    total_amount_1000: i64,
    currency: String,
    status: String,
    placed_minutes: i64,
    token: String,
}

fn port_business_profile(profile: backend::LiveBusinessProfile) -> BusinessProfile {
    BusinessProfile {
        description: profile.description,
        email: profile.email,
        websites: profile.websites,
        categories: profile
            .categories
            .into_iter()
            .map(|category| BusinessCategory { id: category.id, name: category.name })
            .collect(),
        address: profile.address,
        hours_timezone: profile.hours_timezone,
        hours: profile
            .hours
            .into_iter()
            .map(|day| BusinessDayHours {
                day: day.day,
                mode: day.mode,
                open_minutes: day.open_minutes,
                close_minutes: day.close_minutes,
            })
            .collect(),
    }
}

fn port_business_product(product: backend::LiveProduct) -> BusinessProduct {
    BusinessProduct {
        id: product.id,
        name: product.name,
        description: product.description,
        price_amount_1000: product.price_amount_1000,
        sale_amount_1000: product.sale_amount_1000,
        price_currency: product.price_currency,
        availability: product.availability,
        hidden: product.hidden,
        image_url: product.image_url,
        image: None,
    }
}

fn wire_business_update(update: BusinessProfileUpdate) -> backend::LiveBusinessProfileUpdate {
    backend::LiveBusinessProfileUpdate {
        description: update.description,
        email: update.email,
        address: update.address,
        websites: update.websites,
        categories: update.categories,
        hours: update.hours.map(|hours| backend::LiveBusinessHoursUpdate {
            timezone: hours.timezone,
            note: hours.note,
            days: hours
                .days
                .into_iter()
                .map(|day| backend::LiveBusinessDayHours {
                    day: day.day,
                    mode: day.mode,
                    open_minutes: day.open_minutes,
                    close_minutes: day.close_minutes,
                })
                .collect(),
        }),
    }
}

/// [`crate::backend::BackendPort`] over a real backend session.
///
/// Construct it from the channels [`backend::spawn_backend`]
/// returns, then drive it the way the port contract says: poll
/// or drain once per frame, render from the snapshots, mutate
/// through the port methods. [`LiveBackend::connect`] and
/// [`LiveBackend::request_lists`] cover the two startup commands
/// the port itself has no vocabulary for (pairing and the
/// channel/community list fetches); everything else goes through
/// the port.
/// One dispatched community action awaiting its wire
/// settlement. Most community commands answer with a
/// typed event; their failures surface as the generic
/// wire `Error`, so the oldest pending action is the one
/// an `Error` settles, and its optimistic half (an exit's
/// removed community, a reset's dropped link) rolls back
/// from the snapshot kept here.
/// One dispatched channel write awaiting its answer
/// event, oldest first. The create names no channel yet;
/// its answer carries the new one. An edit keeps the
/// post's previous body so a refusal restores it whole,
/// the egui pending-edit rule.
struct PendingChannelAction {
    kind: ChannelActionKind,
    channel_jid: Option<String>,
    edit_snapshot: Option<((String, String), String)>,
}

/// One dispatched group write awaiting its answer
/// event, oldest first. The create names no group yet;
/// its answering upsert carries the new one, the egui
/// `create_pending` claim.
struct PendingGroupAction {
    kind: GroupActionKind,
    chat_jid: Option<String>,
    /// An info save's subject and description, applied
    /// only when `GroupInfoSaved` answers, the egui
    /// pending queue.
    info: Option<(Option<String>, Option<String>)>,
}

struct PendingCommunityAction {
    kind: CommunityActionKind,
    community_jid: Option<String>,
    /// The community as it stood before an optimistic
    /// exit removed it; restored whole on failure.
    exit_snapshot: Option<Community>,
}

/// The one live call's facts as this adapter tracked
/// them: parked at dispatch (outgoing, id not yet
/// confirmed) or at the offer (incoming), so the
/// `Ended` phase can file the history record from the
/// call's own direction, kind and answer flags, the
/// egui record builder's inputs. A call that rang
/// behind the standing one waits in the same shape.
struct LiveCall {
    /// Confirmed backend call id; `None` while an
    /// outgoing start or link join awaits its first
    /// phase report.
    call_id: Option<String>,
    /// Chat JID the call belongs to; empty for a link
    /// call, which files no history record.
    chat_jid: String,
    video: bool,
    outgoing: bool,
    link: bool,
    /// Unix second it started (dispatch or offer).
    started_at: i64,
    /// It reached Active at some point.
    connected: bool,
    /// This device declined the incoming call.
    declined: bool,
}

/// An own-profile save dispatched on the wire and not yet
/// settled by the backend's answer: the fields it carried,
/// so the confirming `OwnProfile` read-back can be told
/// from a stale fetch answer that still carries the old
/// values. The standing settings keep the confirmed
/// values until settlement; nothing paints the draft as
/// saved early.
struct PendingOwnProfile {
    name: Option<String>,
    about: Option<String>,
    /// Emoji and duration riding an About save. The
    /// read-back carries neither, so they settle with
    /// the About text they rode on and then stand as
    /// the confirmed values.
    about_emoji: Option<String>,
    about_expiry_secs: Option<u64>,
    /// `Some(Some(bytes))` sets the picture, `Some(None)`
    /// removes it, mirroring the wire command.
    photo: Option<Option<Vec<u8>>>,
}

impl PendingOwnProfile {
    /// Whether a read-back carries this save's fields: the
    /// name and About must match exactly, and the picture
    /// must stand or fall as the save asked (the server
    /// may re-encode the bytes, so presence is the proof,
    /// never byte equality).
    fn confirmed_by(&self, profile: &backend::OwnProfile) -> bool {
        self.name.as_ref().is_none_or(|name| name == &profile.name)
            && self.about.as_ref().is_none_or(|about| about == &profile.about)
            && self.photo.as_ref().is_none_or(|photo| photo.is_some() == profile.photo.is_some())
    }
}

/// A pre-write reaction standing: my confirmed emoji
/// and the optimistic emoji that replaced it. The tally
/// itself is never snapshotted whole, so another
/// actor's reaction landing while mine is pending
/// survives my rollback.
type MessageReactionSnapshot = PendingWrite<Option<String>>;

/// A removed delete-for-me message awaiting settlement:
/// the message and its whole meta record (media
/// references and flags, server ID, poll, views, the
/// per-actor reaction map), so a failure files both
/// back exactly as they stood.
type DeleteForMeSnapshot = (Message, Option<MessageMeta>);

/// The fields a revoke tombstone clears, held for a
/// field-level rollback: a failure restores exactly
/// these, so a star, pin or edit that landed while the
/// revoke was pending stands.
struct RevokeSnapshot {
    body: String,
    media_bytes: Option<PhotoBytes>,
    video_source: Option<crate::model::FetchedVideoSource>,
    reactions: Vec<(String, u32)>,
    my_reaction: Option<String>,
}

/// One optimistic write awaiting settlement: the
/// confirmed value it replaced and the optimistic value
/// it painted. Pending writes queue per message in
/// dispatch order, so a second write before the first
/// settles keeps its own snapshot, and a failure
/// restores its confirmed value only while its
/// optimistic value still stands; a superseded write
/// hands its confirmed value to the next queued write
/// instead of clobbering the newer standing.
type PendingWrite<T> = (T, T);

/// Queued pending writes per message key.
type PendingMap<T> = BTreeMap<(String, String), VecDeque<T>>;

/// Pop the oldest queued write for one message.
fn pop_pending<T>(map: &mut PendingMap<T>, key: &(String, String)) -> Option<T> {
    let queue = map.get_mut(key)?;
    let value = queue.pop_front();
    if queue.is_empty() {
        map.remove(key);
    }
    value
}

/// Queue one optimistic write for one message.
fn push_pending<T>(map: &mut PendingMap<T>, key: (String, String), value: T) {
    map.entry(key).or_default().push_back(value);
}

/// Which passkey stage the wire gate stands at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PasskeyLatch {
    AwaitingAssertion,
    AwaitingConfirmation,
}

/// One archive star's wire target: (chat JID, message
/// id, sender JID, from me).
type ArchiveStarTarget = (String, String, Option<String>, bool);

pub struct LiveBackend {
    commands: CommandSender<WireCommand>,
    events_rx: Receiver<WireEvent>,
    pending: Vec<PortEvent>,
    /// Senders whose queued access-unit chain overflowed
    /// the queue bounds and was dropped whole: their inter
    /// units drop until the next keyframe resyncs the
    /// chain, so the decoder never receives a chain with a
    /// silent hole in it.
    call_au_resync: HashSet<Option<String>>,
    connected: bool,
    /// Unix second the current connection came up, for the
    /// notification history gate: a message stamped before
    /// it is catch-up, not news. `None` while disconnected,
    /// when nothing is live.
    connected_at: Option<i64>,
    account: Option<String>,
    /// A confirmed log out was dispatched and not yet
    /// settled by its `LoggedOut`: the latch that keeps
    /// the wire `Disconnect` exactly once, the egui
    /// session rule.
    logout_requested: bool,
    /// The wire event channel closed: the backend run
    /// ended and every event it queued has been applied.
    /// Set only by `poll` reading the closure, never
    /// guessed from a logout alone.
    events_closed: bool,
    own_jid: String,
    own_lid: String,
    last_error: Option<String>,
    /// A live start that aborted before anything
    /// spawned (see [`LiveBackend::failed_start`]): the
    /// user-facing reason `connect` answers, so the
    /// shell parks on its failed-start panel instead of
    /// pairing against a store it must not open.
    start_error: Option<String>,
    /// Behind a mutex because port reads take `&self` and
    /// archive search must intern hit identities on read.
    ids: Mutex<Ids>,
    chats: BTreeMap<String, ChatEntry>,
    messages: BTreeMap<(String, String), Message>,
    message_meta: BTreeMap<(String, String), MessageMeta>,
    /// The receipt history behind Message info, the
    /// egui `receipt_log`: every wire receipt files
    /// here bounded (32 entries a message, 4,096
    /// histories, oldest first out), actor addresses
    /// raw until the port read resolves them to labels.
    /// Session state only; a restart starts the log
    /// empty and the panel falls back honestly.
    receipt_log: BTreeMap<MessageId, Vec<MessageReceipt>>,
    receipt_log_order: VecDeque<MessageId>,
    /// Pre-write star values awaiting wire settlement,
    /// the egui `pending_stars` rule: a `StarChanged`
    /// confirms and clears the entry, a `StarFailed`
    /// restores the snapshot. An unsettled earlier write
    /// keeps its older snapshot.
    pending_stars: PendingMap<PendingWrite<bool>>,
    /// The reaction counterpart of `pending_stars`: my
    /// confirmed and optimistic emoji per queued write.
    /// Channel posts never queue here; their settlement
    /// is the channel lane's, keyed by server ID.
    pending_reactions: PendingMap<MessageReactionSnapshot>,
    /// Pre-write pin values awaiting settlement, the
    /// star rule: `MessagePinChanged` confirms,
    /// `PinFailed` restores.
    pending_pins: PendingMap<PendingWrite<bool>>,
    /// Pre-revoke field snapshots awaiting settlement:
    /// `MessageRevoked` confirms the tombstone, a
    /// `RevokeMessageFailed` restores the cleared fields.
    pending_revokes: PendingMap<RevokeSnapshot>,
    /// Removed delete-for-me messages awaiting
    /// settlement, message and meta whole, so a
    /// `DeleteForMeFailed` files both back exactly.
    pending_delete_for_me: PendingMap<DeleteForMeSnapshot>,
    /// Pre-edit (body, edited mark) snapshots awaiting
    /// wire settlement, the egui `pending_edits` rule:
    /// a `MessageEdited` confirms and clears the entry,
    /// an `EditMessageFailed` restores it verbatim.
    pending_edits: PendingMap<PendingWrite<(String, bool)>>,
    /// Pre-vote my-selection snapshots awaiting
    /// settlement: a `PollVote` echo from me confirms,
    /// a `PollVoteFailed` re-applies the confirmed
    /// selection as my ballot whole.
    pending_poll_votes: PendingMap<PendingWrite<Vec<usize>>>,
    /// Pre-answer (my response, guest count) snapshots:
    /// an `EventResponse` echo confirms, an
    /// `EventRespondFailed` restores both whole.
    pending_event_rsvps: PendingMap<PendingWrite<(Option<EventRsvp>, i32)>>,
    /// Pre-edit event field snapshots in submit order:
    /// an `EventEdited` echo settles the oldest, an
    /// `EventEditFailed` restores it (spliced into the
    /// next queued edit while one stands, the egui
    /// queue rule).
    pending_event_edits: PendingMap<PendingWrite<EventMessage>>,
    /// Poll and event creation secrets already handed
    /// back to the backend this session, so a re-upsert
    /// never re-registers what the session holds.
    registered_secrets: HashSet<(String, String)>,
    /// Pre-leave archived flags awaiting settlement: a
    /// `LeaveGroupFailed` restores the row, the egui
    /// `pending_leave` rule.
    pending_leave: BTreeMap<String, bool>,
    /// Pre-write status reactions awaiting settlement,
    /// keyed by wire status id.
    pending_status_reactions: BTreeMap<String, Option<char>>,
    /// Pre-write channel follow standings awaiting
    /// settlement, keyed by channel JID.
    pending_channel_follows: BTreeMap<String, bool>,
    /// Pre-vote poll standings awaiting settlement,
    /// keyed by (channel JID, server id): a
    /// `ChannelPollVoteFailed` restores the standing,
    /// the egui `pending_channel_votes` rule.
    pending_channel_votes: BTreeMap<(String, u64), ChannelPoll>,
    /// Dispatched channel writes awaiting settlement,
    /// oldest first.
    pending_channel_actions: Vec<PendingChannelAction>,
    /// Parked composer drafts by chat JID, the egui
    /// `chat_drafts` map. Drafts are local app state with
    /// no wire command; they live in the adapter cache so
    /// the port, not the shell, owns them, and a snapshot
    /// paints the native draft preview from the same map
    /// the composer writes through. They persist in the
    /// slot settings document under the egui `drafts`
    /// key, so a draft typed here survives a restart.
    drafts: BTreeMap<String, String>,
    /// Drafts restored from the settings document whose
    /// chat this session has not named yet, keyed by the
    /// document's own key: the egui chat id, the FNV-1a
    /// hash of the chat JID, which cannot be inverted
    /// back to a JID. A restored draft resolves the
    /// moment its chat is interned (the roster names it)
    /// and stands in the document until then, so typing
    /// in another chat never wipes a draft whose chat
    /// has not loaded yet.
    restored_drafts: BTreeMap<u64, String>,
    /// Label definitions by opaque id, filed from sync
    /// reports and optimistic saves.
    labels: BTreeMap<String, LabelEntry>,
    /// Chat associations by chat JID, the egui
    /// `chat_labels` map.
    chat_labels: BTreeMap<String, std::collections::BTreeSet<String>>,
    /// Message associations by (chat JID, protocol id),
    /// the egui `message_labels` map.
    message_labels: BTreeMap<(String, String), std::collections::BTreeSet<String>>,
    /// Pre-save label snapshots awaiting settlement:
    /// `None` is a create, so a failure removes the row.
    /// The first in-flight snapshot stands.
    pending_label_saves: BTreeMap<String, Option<(String, i32)>>,
    /// Pre-toggle association standings, keyed by
    /// (label id, chat JID).
    pending_chat_labels: BTreeMap<(String, String), bool>,
    /// Pre-toggle message standings, keyed by
    /// (label id, chat JID, protocol id).
    pending_message_labels: BTreeMap<(String, String, String), bool>,
    /// Minted label id counter, the egui
    /// `next_business_id` sequence.
    label_id_counter: u64,
    /// Ids sync reported deleted this session: a late
    /// association report naming one is refused, so a
    /// deleted label's tags never revive if the id is
    /// minted again, the egui `deleted_label_ids` set. A
    /// definition report for the id clears it.
    deleted_label_ids: HashSet<String>,
    /// Encrypted-archive persistence for the label set,
    /// when the host attached it. Without it (demo,
    /// tests, a build with no archive) the set fills
    /// from sync replay alone.
    label_archive: Option<LabelArchiveStore>,
    /// The own business profile fetch standing, with its
    /// in-flight flag beside it (Loading alone cannot say
    /// asked from unasked).
    own_business_profile: BusinessProfileState,
    own_business_fetching: bool,
    /// Chat partners' business profiles by JID, and the
    /// fetches in flight.
    business_profiles: BTreeMap<String, BusinessProfileState>,
    business_profile_fetching: HashSet<String>,
    business_categories: BusinessCategories,
    /// Catalogs by business JID (the own JID for the own
    /// catalog).
    catalogs: BTreeMap<String, CatalogEntry>,
    /// An own-catalog ask that arrived before the own JID
    /// was known; dispatched when the profile lands.
    own_catalog_pending: bool,
    product_images: BTreeMap<String, ProductImage>,
    /// Synced quick replies in arrival order, with the
    /// pre-save snapshots awaiting settlement.
    quick_replies: Vec<QuickReply>,
    /// Encrypted-archive persistence for the quick reply
    /// set, when the host attached it. Without it (demo,
    /// tests, a build with no archive) the set fills
    /// from sync replay alone.
    quick_reply_archive: Option<QuickReplyArchiveStore>,
    pending_quick_saves: BTreeMap<String, Option<QuickReply>>,
    quick_reply_counter: u64,
    /// Orders by (chat JID, order id), filed from order
    /// messages, and their details load states.
    orders: BTreeMap<(String, String), OrderEntry>,
    order_loads: BTreeMap<(String, String), BusinessOrderLoad>,
    /// Certified names by JID (`None` is the answered
    /// no-name), and the identities already asked.
    verified_names: BTreeMap<String, Option<String>>,
    /// The envelope-asserted verification tier by sender
    /// JID, the egui `verified_levels` book: only the top
    /// tier badges a chat row, and a later lower assertion
    /// retracts it.
    verified_levels: BTreeMap<String, String>,
    verified_asked: HashSet<String>,
    own_verified_pending: bool,
    statuses: BTreeMap<String, StatusEntry>,
    /// Own status updates by wire id, apart from the
    /// feed map above: a `from_me` wire status files
    /// here, never in the feed, and never counts toward
    /// the unseen badge.
    own_statuses: BTreeMap<String, StatusEntry>,
    muted_status_authors: HashSet<String>,
    /// The saved contacts the backend's identity book
    /// reported, canonical JID to saved name, replaced
    /// whole on each report. The status audience base
    /// set and the picker's saved half.
    saved_contacts: BTreeMap<String, String>,
    /// The session name directory, the egui
    /// `session.names`: sender push names, direct-chat
    /// titles, and group and community member names by
    /// JID, learned as events land. Spell seeding and
    /// mention resolution read it whole.
    names: BTreeMap<String, String>,
    /// A saved contact's other address forms, each
    /// naming its canonical JID, so an audience list
    /// recorded in either form resolves to the person.
    contact_alt_forms: HashMap<String, String>,
    /// The status-privacy record as last adopted;
    /// `None` while no audience has been observed, which
    /// is not an all-contacts answer.
    status_audience: Option<StatusAudience>,
    /// The fetch-once mark: a `FetchStatusPrivacy`
    /// already left this session, so a state landing
    /// without the audience keys never re-asks in a loop.
    status_privacy_asked: bool,
    /// The audience the most recent post used, and each
    /// posted update's own audience by wire id: a revoke
    /// fans out to the audience its post used, the egui
    /// `post_audiences` rule.
    last_status_audience: Vec<String>,
    status_post_audiences: HashMap<String, Vec<String>>,
    /// The stage background of a text post in flight,
    /// filed when its answer lands, and the staged media
    /// of a media post in flight, whose bytes are the
    /// posted update's local copy.
    pending_status_bg_argb: u32,
    pending_status_media: Option<OutgoingStatusMedia>,
    channels: BTreeMap<String, ChannelEntry>,
    communities: BTreeMap<String, Community>,
    /// Server-reported subgroup lists by community JID,
    /// the query side's answer. Joined versus joinable is
    /// read off the roster at snapshot time.
    community_subgroups: BTreeMap<String, Vec<CommunitySubgroupInfo>>,
    /// Linked-participant member rows by community JID.
    community_members: BTreeMap<String, Vec<CommunityMember>>,
    /// Parent-group member rows by chat JID, the fallback
    /// member list and the own-admin source.
    group_members: BTreeMap<String, Vec<CommunityMember>>,
    /// Own-admin standing by group JID, from each
    /// `GroupMembers` answer; unknown until fetched.
    group_own_admin: BTreeMap<String, bool>,
    /// Own member label by group JID, from each
    /// `GroupMembers` answer.
    group_own_label: BTreeMap<String, Option<String>>,
    /// Description this client last saved per group;
    /// the wire reports none on the roster, so unknown
    /// stays empty, the egui seed.
    group_descriptions: BTreeMap<String, String>,
    /// Invite link by group JID once fetched; a reset
    /// dispatch drops it at once.
    group_invite_links: BTreeMap<String, String>,
    /// Permission standings by group JID, each field
    /// unknown until its state answer lands.
    group_permissions: BTreeMap<String, GroupPermissions>,
    /// Pending membership requests by group JID, once
    /// a fetch or review answered.
    group_join_requests: BTreeMap<String, Vec<GroupJoinRequest>>,
    /// Reported messages by group JID, once the admin
    /// fetch answered, and its failure line apart.
    group_reported: BTreeMap<String, Vec<GroupReportedMessage>>,
    group_reported_error: BTreeMap<String, String>,
    /// Groups whose history share failed retryably;
    /// the prepared bundle stands backend-side.
    group_history_retry: HashSet<String>,
    /// Communities whose structure fetch already left
    /// this session, the egui query latch. A failed query
    /// releases its latch.
    community_details_requested: HashSet<String>,
    /// Groups whose member list was already asked for
    /// (link candidates and parents), fetch-once.
    group_members_requested: HashSet<String>,
    /// Dispatched community actions awaiting settlement,
    /// oldest first.
    pending_group_actions: Vec<PendingGroupAction>,
    pending_community_actions: Vec<PendingCommunityAction>,
    /// The description of a create in flight, filed when
    /// `CommunityCreated` registers the community, the
    /// egui pending-create rule.
    pending_community_create: Option<Option<String>>,
    /// The invite link whose preview fetch is in flight;
    /// a stale answer for another link is dropped.
    pending_invite_preview: Option<String>,
    calls: BTreeMap<String, Call>,
    call_peers: BTreeMap<String, String>,
    /// The standing live call's tracked facts, if any.
    live_call: Option<LiveCall>,
    /// An incoming call that rang behind the standing
    /// one, kept for its history settlement; only the
    /// first is kept, the backend's ringing-slot rule.
    waiting_call: Option<LiveCall>,
    settings: Settings,
    /// The own-profile save in flight, if any. A second
    /// profile save is refused while one stands, and a
    /// disconnect settles it as failed rather than
    /// stranding the editor's saving state.
    pending_own_profile: Option<PendingOwnProfile>,
    /// The slot-local settings document the local
    /// preferences persist in, when the host attached
    /// one (`with_settings_file`). `None` keeps them
    /// session-only, the demo and test standing.
    settings_file: Option<std::path::PathBuf>,
    /// The link-preview value the running session was
    /// actually handed, the egui marker: `None` until
    /// the handover leaves, so a failed dispatch
    /// retries on a later poll instead of stranding
    /// the choice for the session.
    link_previews_synced: Option<bool>,
    /// The first sync completed this session, latched
    /// only by `SyncCompleted` (which the library can
    /// deliver before `Connected`, so the latch stands
    /// across the connect and across reconnects). The
    /// link-preview handover is an app-state patch and
    /// cannot land before it, the egui
    /// linked-and-synced gate. A privacy state or an
    /// account adoption is not sync evidence.
    link_previews_synced_once: bool,
    /// The storage roots the Storage and data page
    /// measures, when the host attached them
    /// (`with_storage_roots`). `None` keeps the page
    /// honestly unavailable, the test standing.
    storage_roots: Option<StorageRoots>,
    /// The standing pairing QR payload and when it dies.
    qr: Option<(String, std::time::Instant)>,
    /// The passkey gate stage the wire last reported:
    /// assertion outstanding, then confirmation. The
    /// latch that refuses a submit or confirm no gate
    /// stands behind, cleared on link, logout, failure
    /// and crash.
    passkey_stage: Option<PasskeyLatch>,
    /// A park (`Shutdown`) was dispatched for an account
    /// switch: the run is ending without unlinking, so
    /// a second park sends nothing.
    parked: bool,
    privacy: BTreeMap<String, String>,
    /// Test seam: sends left before `send` starts
    /// refusing, so a dispatch can fail mid-sequence
    /// the way a dying channel does.
    #[cfg(test)]
    fail_sends_after: std::cell::Cell<Option<usize>>,
    /// Confirmed privacy exception lists by wire
    /// category, adopted from `PrivacyState`'s
    /// `{category}_exceptions` keys.
    privacy_exceptions: BTreeMap<String, Vec<String>>,
    /// The account's blocked JIDs, contacts and channels
    /// in one set: seeded from the slot document, replaced
    /// wholesale by the connect `Blocklist`, moved
    /// optimistically by `BlockContact` writes.
    blocked_jids: HashSet<String>,
    /// Pre-write blocked standings awaiting settlement,
    /// keyed by JID; a `BlockFailed` restores the snapshot.
    pending_blocks: BTreeMap<String, PendingQueue<bool, bool>>,
    /// Pre-write disappearing timers awaiting settlement,
    /// keyed by chat JID.
    pending_timers: BTreeMap<String, PendingQueue<u32, u32>>,
    /// Pre-write favorite flags awaiting settlement,
    /// keyed by chat JID; a favorite `ChatActionFailed`
    /// restores the snapshot, the egui pending rule.
    pending_favorites: BTreeMap<String, PendingQueue<bool, bool>>,
    /// Pre-write channel reactions awaiting settlement,
    /// keyed by (channel JID, server id): my reaction and
    /// the tally snapshot, restored whole on failure.
    pending_channel_reactions: BTreeMap<(String, u64), PendingQueue<ReactionSnapshot, String>>,
    /// Pre-write follower-mute standings awaiting
    /// settlement, keyed by channel JID.
    pending_follower_mutes: BTreeMap<String, PendingQueue<bool, bool>>,
    /// Pre-write channel mute standings awaiting
    /// settlement, keyed by channel JID; a
    /// `ChannelMuteFailed` restores the snapshot.
    pending_channel_mutes: BTreeMap<String, PendingQueue<bool, bool>>,
    /// Pre-write archive, pin and lock flags awaiting
    /// settlement, keyed by (chat JID, flag); a
    /// `ChatActionFailed` restores the snapshot and the
    /// flag's own change report confirms it.
    pending_chat_flags: BTreeMap<(String, ChatFlag), PendingQueue<bool, bool>>,
    /// Pre-write mute standings awaiting settlement,
    /// keyed by chat JID: the flag with its timed end,
    /// so a refused unmute restores the timed mute
    /// whole, the egui snapshot rule.
    pending_chat_mutes: BTreeMap<String, PendingQueue<MuteStanding, MuteStanding>>,
    /// Pre-write unread counts awaiting settlement,
    /// keyed by chat JID; a read or unread failure
    /// restores the count.
    pending_reads: BTreeMap<String, PendingQueue<u32, u32>>,
    /// The chat a composing state was last sent to, so a
    /// switch pauses the old chat instead of orphaning
    /// its indicator, the egui `typing_sent_for`.
    typing_sent_for: Option<String>,
    /// The own presence last announced this link; `None`
    /// until the first transition, forgotten on a drop.
    own_presence_sent: Option<bool>,
    /// The contact JID the presence subscription stands
    /// on, armed only once the command left.
    presence_watch: Option<String>,
    /// Synced sticker-favorite filehashes, adopted from
    /// `StickerFavoriteChanged`, seeded and persisted in
    /// the slot document.
    synced_sticker_favorites: std::collections::BTreeSet<String>,
    /// Device-local pack sticker favorites by path-hash
    /// id, persisted beside the synced set and never
    /// presented as synced.
    local_sticker_favorites: Vec<u64>,
    search: Option<ArchiveSearch>,
    /// Jump-to-date archive read, attached with `search`.
    day_search: Option<ArchiveDaySearch>,
    /// Starred-rows archive read, attached with `search`.
    starred_search: Option<ArchiveStarred>,
    /// History-page archive read, attached with `search`:
    /// the page a jump outside the loaded rows files in.
    page_search: Option<ArchivePage>,
    /// Chats whose archive a page read already exhausted,
    /// by JID: the egui `paged_to_start` latch, so a jump
    /// target the archive does not hold costs one latched
    /// check, never a re-read of the whole history.
    archive_paged_to_start: HashSet<String>,
    /// Why the last archive read failed, behind a mutex
    /// because the port reads take `&self`. Cleared by the
    /// next successful archive read.
    search_failure: Mutex<Option<String>>,
    /// Unstar targets for archive rows the session cache
    /// does not hold, filed by the starred read so an
    /// unstar can still dispatch: message id to (chat JID,
    /// message id, sender JID, from me).
    archive_star_targets: Mutex<HashMap<MessageId, ArchiveStarTarget>>,
    /// Archive stars unstarred this session, hidden from
    /// the starred read until the archive row itself
    /// settles or the message is starred again.
    archive_unstarred: Mutex<HashSet<MessageId>>,
    /// Encrypted-archive persistence for the blocked
    /// and synced sticker sets, when the host attached
    /// it. Without it (demo, tests, a build with no
    /// archive) the sets persist in the slot document
    /// as before; with it they never touch plaintext.
    account_sets: Option<AccountSetsStore>,
}

impl LiveBackend {
    /// Wraps the channels of a spawned backend. The backend may
    /// be the real session or [`backend::FakeBackend`]; the
    /// adapter cannot tell and does not need to.
    #[must_use]
    pub fn new(channels: BackendChannels) -> Self {
        Self {
            commands: channels.commands,
            events_rx: channels.events,
            pending: Vec::new(),
            call_au_resync: HashSet::new(),
            connected: false,
            connected_at: None,
            account: None,
            logout_requested: false,
            events_closed: false,
            own_jid: String::new(),
            own_lid: String::new(),
            last_error: None,
            start_error: None,
            ids: Mutex::new(Ids::default()),
            chats: BTreeMap::new(),
            messages: BTreeMap::new(),
            message_meta: BTreeMap::new(),
            receipt_log: BTreeMap::new(),
            receipt_log_order: VecDeque::new(),
            pending_stars: BTreeMap::new(),
            pending_reactions: BTreeMap::new(),
            pending_pins: BTreeMap::new(),
            pending_revokes: BTreeMap::new(),
            pending_delete_for_me: BTreeMap::new(),
            pending_edits: BTreeMap::new(),
            pending_poll_votes: BTreeMap::new(),
            pending_event_rsvps: BTreeMap::new(),
            pending_event_edits: BTreeMap::new(),
            registered_secrets: HashSet::new(),
            pending_leave: BTreeMap::new(),
            pending_status_reactions: BTreeMap::new(),
            pending_channel_follows: BTreeMap::new(),
            pending_channel_votes: BTreeMap::new(),
            pending_channel_actions: Vec::new(),
            drafts: BTreeMap::new(),
            restored_drafts: BTreeMap::new(),
            labels: BTreeMap::new(),
            chat_labels: BTreeMap::new(),
            message_labels: BTreeMap::new(),
            pending_label_saves: BTreeMap::new(),
            pending_chat_labels: BTreeMap::new(),
            pending_message_labels: BTreeMap::new(),
            label_id_counter: 0,
            deleted_label_ids: HashSet::new(),
            label_archive: None,
            own_business_profile: BusinessProfileState::Loading,
            own_business_fetching: false,
            business_profiles: BTreeMap::new(),
            business_profile_fetching: HashSet::new(),
            business_categories: BusinessCategories::default(),
            catalogs: BTreeMap::new(),
            own_catalog_pending: false,
            product_images: BTreeMap::new(),
            quick_replies: Vec::new(),
            quick_reply_archive: None,
            pending_quick_saves: BTreeMap::new(),
            quick_reply_counter: 0,
            orders: BTreeMap::new(),
            order_loads: BTreeMap::new(),
            verified_names: BTreeMap::new(),
            verified_levels: BTreeMap::new(),
            verified_asked: HashSet::new(),
            own_verified_pending: false,
            statuses: BTreeMap::new(),
            own_statuses: BTreeMap::new(),
            muted_status_authors: HashSet::new(),
            saved_contacts: BTreeMap::new(),
            names: BTreeMap::new(),
            contact_alt_forms: HashMap::new(),
            status_audience: None,
            status_privacy_asked: false,
            last_status_audience: Vec::new(),
            status_post_audiences: HashMap::new(),
            pending_status_bg_argb: 0,
            pending_status_media: None,
            channels: BTreeMap::new(),
            communities: BTreeMap::new(),
            community_subgroups: BTreeMap::new(),
            community_members: BTreeMap::new(),
            group_members: BTreeMap::new(),
            group_own_admin: BTreeMap::new(),
            group_own_label: BTreeMap::new(),
            group_descriptions: BTreeMap::new(),
            group_invite_links: BTreeMap::new(),
            group_permissions: BTreeMap::new(),
            group_join_requests: BTreeMap::new(),
            group_reported: BTreeMap::new(),
            group_reported_error: BTreeMap::new(),
            group_history_retry: HashSet::new(),
            community_details_requested: HashSet::new(),
            group_members_requested: HashSet::new(),
            pending_group_actions: Vec::new(),
            pending_community_actions: Vec::new(),
            pending_community_create: None,
            pending_invite_preview: None,
            calls: BTreeMap::new(),
            call_peers: BTreeMap::new(),
            live_call: None,
            waiting_call: None,
            settings: Settings::default(),
            pending_own_profile: None,
            settings_file: None,
            link_previews_synced: None,
            link_previews_synced_once: false,
            storage_roots: None,
            qr: None,
            passkey_stage: None,
            parked: false,
            privacy: BTreeMap::new(),
            #[cfg(test)]
            fail_sends_after: std::cell::Cell::new(None),
            privacy_exceptions: BTreeMap::new(),
            blocked_jids: HashSet::new(),
            pending_blocks: BTreeMap::new(),
            pending_timers: BTreeMap::new(),
            pending_favorites: BTreeMap::new(),
            pending_channel_reactions: BTreeMap::new(),
            pending_follower_mutes: BTreeMap::new(),
            pending_channel_mutes: BTreeMap::new(),
            pending_chat_flags: BTreeMap::new(),
            pending_chat_mutes: BTreeMap::new(),
            pending_reads: BTreeMap::new(),
            typing_sent_for: None,
            own_presence_sent: None,
            presence_watch: None,
            synced_sticker_favorites: std::collections::BTreeSet::new(),
            local_sticker_favorites: Vec::new(),
            account_sets: None,
            search: None,
            day_search: None,
            starred_search: None,
            page_search: None,
            archive_paged_to_start: HashSet::new(),
            search_failure: Mutex::new(None),
            archive_star_targets: Mutex::new(HashMap::new()),
            archive_unstarred: Mutex::new(HashSet::new()),
        }
    }

    /// A live start that aborted before anything
    /// spawned: no worker, no store opened, the reason
    /// standing for `connect` to answer. The channels
    /// are closed by construction, so nothing can be
    /// dispatched into the aborted start; the shell's
    /// retry and start-fresh paths respawn through the
    /// host factory like any failed start.
    #[must_use]
    pub fn failed_start(message: String) -> Self {
        let (commands, command_rx) = std::sync::mpsc::channel();
        drop(command_rx);
        let (event_tx, events) = std::sync::mpsc::channel();
        drop(event_tx);
        let mut live = Self::new(BackendChannels { commands, events });
        live.last_error = Some(message.clone());
        live.start_error = Some(message);
        live
    }

    /// Attaches archive search alone (see [`store_search`]).
    /// Without it, port search covers only this session's
    /// cached messages.
    #[must_use]
    pub fn with_search(mut self, search: ArchiveSearch) -> Self {
        self.search = Some(search);
        self
    }

    /// Attaches the archive reads (see
    /// [`store_archive`]): global search, jump to date,
    /// the starred rows, and the history page stand on
    /// the archive whole.
    #[must_use]
    pub fn with_archive(mut self, access: ArchiveAccess) -> Self {
        self.search = Some(access.search);
        self.day_search = Some(access.day);
        self.starred_search = Some(access.starred);
        self.page_search = Some(access.page);
        self
    }

    /// Attaches encrypted-archive persistence for the
    /// blocked and synced sticker sets and loads them
    /// from it. The archive copy wins over the slot
    /// document; a set only the document holds (written
    /// before the archive stood behind it) migrates in
    /// and its plaintext keys are scrubbed, so blocked
    /// phone numbers never rest in settings.json once
    /// an archive is attached, the egui rule. Call
    /// after `with_settings_file` so the migration can
    /// see the document's copy.
    #[must_use]
    pub fn with_account_sets(mut self, store: AccountSetsStore) -> Self {
        let loaded = (store.load)();
        let migrated = (loaded.blocked_jids.is_empty() && !self.blocked_jids.is_empty())
            || (loaded.sticker_favorites.is_empty() && !self.synced_sticker_favorites.is_empty());
        if !loaded.blocked_jids.is_empty() || self.blocked_jids.is_empty() {
            self.blocked_jids = loaded.blocked_jids.into_iter().collect();
        }
        if !loaded.sticker_favorites.is_empty() || self.synced_sticker_favorites.is_empty() {
            self.synced_sticker_favorites = loaded.sticker_favorites.into_iter().collect();
        }
        self.account_sets = Some(store);
        if migrated {
            self.persist_account_sets();
        } else {
            self.scrub_plaintext_account_sets();
        }
        self
    }

    /// Attaches encrypted-archive persistence for the
    /// label set and loads the launch seed from it: the
    /// definitions and associations the last session's
    /// sync filed, so the filter row, tags and labels
    /// page paint before the pairing replay lands, the
    /// egui `load_business_archive` rule. Associations
    /// whose label no longer exists leave with the load
    /// (in memory and in the archive) when the
    /// definitions read succeeded; on its failure they
    /// stand unpruned, because an empty definition list
    /// from a failed read says nothing about them.
    /// A definition or association sync already filed
    /// this session stands over the seed.
    #[must_use]
    pub fn with_label_archive(mut self, store: LabelArchiveStore) -> Self {
        let loaded = (store.load)();
        for label in &loaded.labels {
            self.labels.entry(label.id.clone()).or_insert(LabelEntry {
                name: label.name.clone(),
                color: label.color,
                predefined_id: label.predefined_id,
                list_type: label.list_type,
            });
        }
        for (label_id, chat_jid) in &loaded.chat_labels {
            if loaded.definitions_loaded && !self.labels.contains_key(label_id) {
                (store.set_chat_label)(label_id, chat_jid, false);
            } else {
                self.set_association(chat_jid, label_id, true);
            }
        }
        for (label_id, chat_jid, message_id) in &loaded.message_labels {
            if loaded.definitions_loaded && !self.labels.contains_key(label_id) {
                (store.set_message_label)(label_id, chat_jid, message_id, false);
            } else {
                self.set_message_association(chat_jid, message_id, label_id, true);
            }
        }
        self.label_archive = Some(store);
        self
    }

    /// Attaches encrypted-archive persistence for the
    /// quick reply set and loads the launch seed from
    /// it: the replies the last session's sync filed,
    /// so the list and the composer shortcuts paint
    /// before the pairing replay lands, the egui
    /// `load_business_archive` rule. A reply sync
    /// already filed this session stands over the seed.
    #[must_use]
    pub fn with_quick_reply_archive(mut self, store: QuickReplyArchiveStore) -> Self {
        for reply in (store.load)() {
            if !self.quick_replies.iter().any(|standing| standing.id == reply.id) {
                self.quick_replies.push(reply);
            }
        }
        self.quick_reply_archive = Some(store);
        self
    }

    /// Removes the blocked and synced-sticker keys
    /// from the slot document, leaving every other key
    /// (the device-local pack favorites included)
    /// standing. A missing or malformed document holds
    /// no plaintext to scrub.
    fn scrub_plaintext_account_sets(&self) {
        let Some(path) = &self.settings_file else { return };
        let Ok(text) = std::fs::read_to_string(path) else { return };
        let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(&text) else { return };
        let Some(object) = doc.as_object_mut() else { return };
        if object.remove("blocked_jids").is_none() && object.remove("sticker_favorites").is_none() {
            return;
        }
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, doc.to_string()).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }

    /// Attaches the slot-local settings document and
    /// loads the local preferences from it: theme, enter
    /// to send, keep archived and the notification
    /// switches, under the egui document's key names
    /// (`enter_sends`, `keep_archived`, `notify_preview`
    /// and family) so both shells read one vocabulary.
    /// The file lives in this slot's own directory, never
    /// the egui app's document, so neither shell rewrites
    /// the other's keys. A missing or malformed document
    /// leaves the defaults standing; account state
    /// (name, about, privacy) is never read from disk,
    /// it lands from the wire.
    #[must_use]
    pub fn with_settings_file(mut self, path: std::path::PathBuf) -> Self {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(doc) = serde_json::from_str::<serde_json::Value>(&text) {
                apply_local_settings(&mut self.settings, &doc);
                // The last confirmed blocked and sticker
                // favorite sets, so a relaunch paints them
                // before the connect seed lands; the seed
                // then replaces the blocked set wholesale.
                let strings = |key: &str| -> Vec<String> {
                    doc[key]
                        .as_array()
                        .map(|rows| {
                            rows.iter().filter_map(|row| row.as_str().map(str::to_owned)).collect()
                        })
                        .unwrap_or_default()
                };
                self.blocked_jids = strings("blocked_jids").into_iter().collect();
                self.synced_sticker_favorites = strings("sticker_favorites").into_iter().collect();
                self.local_sticker_favorites = doc["local_sticker_favorites"]
                    .as_array()
                    .map(|rows| rows.iter().filter_map(serde_json::Value::as_u64).collect())
                    .unwrap_or_default();
                // The parked composer drafts, under the
                // egui document key and keyed the egui
                // way, so a draft typed before the restart
                // restores into its chat when the roster
                // names it. Whitespace-only entries carry
                // no draft and are skipped, the egui load
                // rule; a malformed key or value is
                // skipped the same way, never an error.
                if let Some(drafts) = doc["drafts"].as_object() {
                    for (key, text) in drafts {
                        if let (Ok(key), Some(text)) = (key.parse::<u64>(), text.as_str()) {
                            if !text.trim().is_empty() {
                                self.restored_drafts.insert(key, text.to_owned());
                            }
                        }
                    }
                }
            }
        }
        if self.settings.chat_wallpaper == "photo" {
            if let Ok(bytes) = std::fs::read(wallpaper_photo_path(&path)) {
                if !bytes.is_empty() {
                    self.settings.wallpaper_photo =
                        Some(std::sync::Arc::from(bytes.into_boxed_slice()));
                }
            }
            if self.settings.wallpaper_photo.is_none() {
                // The choice names a photo that is not on
                // disk anymore; rest on the native ground
                // instead of painting a missing photo.
                self.settings.chat_wallpaper = "default".to_owned();
            }
        }
        self.settings_file = Some(path);
        self
    }

    /// Attaches the storage roots the Storage and data
    /// page measures and clears: the data directory
    /// root for the shared media folders and this
    /// slot's own directory for the archive.
    #[must_use]
    pub fn with_storage_roots(mut self, roots: StorageRoots) -> Self {
        self.storage_roots = Some(roots);
        self
    }

    /// Writes the local preferences back to the attached
    /// document, merging over whatever keys already
    /// stand so a newer build's keys survive an older
    /// one's save. The failure is returned, not swallowed:
    /// most callers ignore it like the egui persist, but
    /// the autostart switch already changed OS state on
    /// the assumption the save landed and must roll that
    /// back when it did not. No attached document (demo,
    /// tests) is success: nothing was promised to disk.
    fn persist_local_settings(&self) -> std::io::Result<()> {
        let Some(path) = &self.settings_file else { return Ok(()) };
        let mut doc = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .filter(serde_json::Value::is_object)
            .unwrap_or_else(|| serde_json::json!({}));
        write_local_settings(&mut doc, &self.settings);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // The wallpaper photo rides beside the document:
        // written while the choice stands on it, removed
        // when it no longer does, so no stale photo
        // outlives its choice.
        let photo_path = wallpaper_photo_path(path);
        match &self.settings.wallpaper_photo {
            Some(bytes) if self.settings.chat_wallpaper == "photo" => {
                let tmp = photo_path.with_extension("jpg.tmp");
                std::fs::write(&tmp, bytes)?;
                std::fs::rename(&tmp, &photo_path)?;
            }
            _ => {
                let _ = std::fs::remove_file(&photo_path);
            }
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, doc.to_string())?;
        std::fs::rename(&tmp, path)
    }

    /// The standing draft of one chat: the parked map
    /// first, then a restored draft whose document key
    /// names this chat, so a draft from before the
    /// restart reads whole the moment its chat is known.
    fn standing_draft(&self, chat_jid: &str) -> Option<&str> {
        self.drafts
            .get(chat_jid)
            .or_else(|| self.restored_drafts.get(&draft_document_key(chat_jid)))
            .map(String::as_str)
    }

    /// Writes the parked drafts back to the attached
    /// document under the egui `drafts` key, merging
    /// over whatever keys already stand so the local
    /// preferences, a newer build's keys and the comment
    /// targets beside them survive. Whitespace-only
    /// drafts carry nothing worth restoring and are left
    /// out, the egui writer rule; a restored draft whose
    /// chat has not loaded yet stands as written, so it
    /// cannot be wiped by typing elsewhere. Best effort
    /// like the egui persist on every composer change: a
    /// failed write leaves the in-session draft whole
    /// and only the restart copy stale. No attached
    /// document (demo, tests) writes nothing.
    fn persist_drafts(&self) {
        let Some(path) = &self.settings_file else { return };
        let mut doc = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .filter(serde_json::Value::is_object)
            .unwrap_or_else(|| serde_json::json!({}));
        let mut drafts = serde_json::Map::new();
        for (key, text) in &self.restored_drafts {
            drafts.insert(key.to_string(), serde_json::Value::String(text.clone()));
        }
        for (chat_jid, text) in &self.drafts {
            if text.trim().is_empty() {
                // A whitespace parked draft supersedes a
                // restored copy of the same chat: neither
                // stands in the document.
                drafts.remove(&draft_document_key(chat_jid).to_string());
            } else {
                drafts.insert(
                    draft_document_key(chat_jid).to_string(),
                    serde_json::Value::String(text.clone()),
                );
            }
        }
        doc["drafts"] = serde_json::Value::Object(drafts);
        let written = (|| -> std::io::Result<()> {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let tmp = path.with_extension("json.tmp");
            std::fs::write(&tmp, doc.to_string())?;
            std::fs::rename(&tmp, path)
        })();
        let _ = written;
    }

    /// Writes the blocked and sticker-favorite sets
    /// back: the blocked and synced sets to the
    /// encrypted archive when one is attached (never
    /// the plaintext document), the device-local pack
    /// favorites to the slot document always. Without
    /// an archive (demo, tests, a build with no
    /// archive) the account sets ride the document as
    /// before. A failed write lands in `last_error`
    /// instead of vanishing.
    fn persist_account_sets(&mut self) {
        if let Some(store) = &self.account_sets {
            let mut blocked: Vec<String> = self.blocked_jids.iter().cloned().collect();
            blocked.sort();
            let sets = AccountSets {
                blocked_jids: blocked,
                sticker_favorites: self.synced_sticker_favorites.iter().cloned().collect(),
            };
            if !(store.save)(&sets) {
                self.last_error =
                    Some("Saving the blocked and sticker favorite sets failed.".to_owned());
            }
        }
        let Some(path) = self.settings_file.clone() else { return };
        let mut doc = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .filter(serde_json::Value::is_object)
            .unwrap_or_else(|| serde_json::json!({}));
        if self.account_sets.is_none() {
            let mut blocked: Vec<&String> = self.blocked_jids.iter().collect();
            blocked.sort();
            doc["blocked_jids"] = serde_json::json!(blocked);
            doc["sticker_favorites"] =
                serde_json::json!(self.synced_sticker_favorites.iter().collect::<Vec<_>>());
        } else if let Some(object) = doc.as_object_mut() {
            object.remove("blocked_jids");
            object.remove("sticker_favorites");
        }
        doc["local_sticker_favorites"] = serde_json::json!(self.local_sticker_favorites);
        let written = (|| -> std::io::Result<()> {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let tmp = path.with_extension("json.tmp");
            std::fs::write(&tmp, doc.to_string())?;
            std::fs::rename(&tmp, &path)
        })();
        if written.is_err() {
            self.last_error =
                Some("Saving the blocked and sticker favorite sets failed.".to_owned());
        }
    }

    /// Whether the wire session reported itself connected and
    /// has not since logged out or dropped.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// The connected account label the backend reported, when it
    /// has connected at least once.
    #[must_use]
    pub fn account(&self) -> Option<&str> {
        self.account.as_deref()
    }

    /// The most recent wire error or failure summary, for the
    /// shell's error surface. The port event vocabulary has no
    /// error variant yet, so failures land here instead of being
    /// dropped silently.
    #[must_use]
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Starts QR pairing (or session restore) on the wire. The
    /// connect surface owns the QR and passkey events themselves;
    /// this adapter only tracks the connected outcome.
    pub fn connect(&mut self) -> BackendResult<()> {
        if let Some(message) = &self.start_error {
            return Err(BackendError::StartFailed(message.clone()));
        }
        self.send(WireCommand::ConnectQr)
    }

    /// Whether Log out may be offered: this device is
    /// linked (an account stands, connected now or
    /// temporarily disconnected with the link still
    /// held) and no log out is already in flight. A
    /// session still pairing has nothing to unlink.
    #[must_use]
    pub fn can_log_out(&self) -> bool {
        self.account.is_some() && !self.logout_requested
    }

    /// Dispatches the confirmed log out: the wire
    /// `Disconnect` exactly once. The latch is spent
    /// only once the command left, so a dead channel
    /// leaves the session linked and the log out
    /// re-issuable instead of stranded.
    pub fn log_out(&mut self) -> BackendResult<()> {
        self.poll();
        if !self.can_log_out() {
            return Err(BackendError::Unavailable("no linked session to log out".to_owned()));
        }
        self.send(WireCommand::Disconnect)?;
        self.logout_requested = true;
        Ok(())
    }

    /// Requests a pairing code for `phone` (digits only
    /// after stripping the typed punctuation): the wire
    /// `ConnectPairCode`. The code, or the passkey gate
    /// behind it, lands as a port event.
    pub fn request_pair_code(&mut self, phone: &str) -> BackendResult<()> {
        let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
        if digits.is_empty() {
            return Err(BackendError::Invalid("Enter your phone number first."));
        }
        self.send(WireCommand::ConnectPairCode { phone: digits })
    }

    /// Submits the ceremony's assertion, only while the
    /// gate stands at the assertion stage: a stale
    /// ceremony answering a retired gate sends nothing,
    /// the egui poll rule.
    pub fn submit_passkey_assertion(
        &mut self,
        assertion_json: Vec<u8>,
        credential_id: Vec<u8>,
    ) -> BackendResult<()> {
        self.poll();
        if self.passkey_stage != Some(PasskeyLatch::AwaitingAssertion) {
            return Err(BackendError::Unavailable(
                "no passkey check is waiting for an assertion".to_owned(),
            ));
        }
        self.send(WireCommand::SubmitPasskeyAssertion { assertion_json, credential_id })
    }

    /// Confirms the verification code, only at the
    /// confirmation stage. A dispatch that never left
    /// retires the latch with the failure: the shell
    /// settles the gate as failed, and a standing latch
    /// would let a later confirm dispatch into a gate
    /// that already settled.
    pub fn confirm_passkey_link(&mut self) -> BackendResult<()> {
        self.poll();
        if self.passkey_stage != Some(PasskeyLatch::AwaitingConfirmation) {
            return Err(BackendError::Unavailable(
                "no passkey code is waiting for confirmation".to_owned(),
            ));
        }
        match self.send(WireCommand::ConfirmPasskeyLink) {
            Ok(()) => Ok(()),
            Err(error) => {
                self.passkey_stage = None;
                Err(error)
            }
        }
    }

    /// Parks the session for an account switch: the wire
    /// `Shutdown`, never the `Disconnect` that unlinks.
    /// Latched, so a repeat park sends nothing.
    pub fn park_session(&mut self) -> BackendResult<()> {
        if self.parked || self.start_error.is_some() {
            // An aborted start spawned nothing to park.
            return Ok(());
        }
        self.send(WireCommand::Shutdown)?;
        self.parked = true;
        self.connected = false;
        self.connected_at = None;
        Ok(())
    }

    /// Reconnects the standing session: the wire
    /// `ConnectQr`, which reconnects a linked account
    /// and resumes its sync, the banner retry.
    pub fn reconnect(&mut self) -> BackendResult<()> {
        self.send(WireCommand::ConnectQr)
    }

    /// The slot this session runs on, from the storage
    /// roots the host attached (`accounts/<id>`).
    #[must_use]
    pub fn current_account_slot(&self) -> Option<String> {
        self.storage_roots
            .as_ref()?
            .slot_dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
    }

    /// This binary's registered slots, current included.
    /// Without storage roots the roster is honestly
    /// empty: no disk, no invented accounts.
    #[must_use]
    pub fn account_slots(&self) -> Vec<AccountSlotInfo> {
        match &self.storage_roots {
            Some(roots) => {
                discover_gpui_slots(&roots.data_dir, self.current_account_slot().as_deref())
            }
            None => Vec::new(),
        }
    }

    /// Records the connected account's label in the
    /// shared registry, preserving every other line:
    /// the switcher names stored accounts without
    /// opening their encrypted stores, the egui rule.
    fn record_slot_label(&self, account: &str) {
        let (Some(roots), Some(slot)) = (&self.storage_roots, self.current_account_slot()) else {
            return;
        };
        if account.trim().is_empty() {
            return;
        }
        let path = roots.data_dir.join("accounts-registry.txt");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let _ = std::fs::create_dir_all(&roots.data_dir);
        let _ = std::fs::write(&path, record_registry_label(&text, &slot, account));
    }

    /// Asks the wire for the channel and community lists and
    /// a fresh own-profile read (name, About, photo). The
    /// answers arrive as events and fill the cache; call after
    /// connecting, the way the egui app fetches on link. The
    /// backend also answers the profile unasked at connect;
    /// asking again is the refresh that keeps the settings
    /// surface on the server's copy, not a launch-time guess.
    pub fn request_lists(&mut self) -> BackendResult<()> {
        self.send(WireCommand::FetchChannels)?;
        self.send(WireCommand::FetchParticipatingCommunities)?;
        self.send(WireCommand::FetchOwnProfile)
    }

    /// Whether an archive search closure is attached, so a
    /// host can log which search source stands behind the
    /// shell instead of guessing from the feature set.
    #[must_use]
    pub fn has_archive_search(&self) -> bool {
        self.search.is_some()
    }

    /// Settle one archive read: success clears the recorded
    /// failure, failure records its reason and answers
    /// `None` so the port read stands empty beside it.
    fn archive_read<T>(&self, result: Result<T, String>) -> Option<T> {
        let mut failure =
            self.search_failure.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match result {
            Ok(value) => {
                *failure = None;
                Some(value)
            }
            Err(reason) => {
                *failure = Some(reason);
                None
            }
        }
    }

    /// Archive hits as port hits, oldest first (the archive
    /// answers newest first). Identities intern through the
    /// same table wire messages use, so a hit and its cached
    /// message are one id; the starred mark reads off the
    /// cache where the session holds the message.
    fn archive_hits(&self, hits: Vec<ArchiveHit>) -> Vec<SearchHit> {
        let unstarred =
            self.archive_unstarred.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut out: Vec<SearchHit> = hits
            .into_iter()
            .map(|hit| {
                let mut ids = self.ids();
                let chat_id = ids.chat(&hit.chat_jid);
                let message_id = ids.message(&hit.chat_jid, &hit.message_id);
                drop(ids);
                let cached = self.messages.get(&(hit.chat_jid.clone(), hit.message_id.clone()));
                SearchHit {
                    chat_id,
                    chat_name: self
                        .chats
                        .get(&hit.chat_jid)
                        .map_or_else(|| hit.chat_jid.clone(), |entry| entry.chat.name.clone()),
                    message: Message {
                        id: message_id,
                        chat_id,
                        sender: if hit.from_me { Sender::Me } else { Sender::Other(hit.sender) },
                        kind: MessageKind::Text,
                        body: hit.body,
                        sent_at: minutes(hit.timestamp),
                        status: if hit.from_me {
                            MessageStatus::Sent
                        } else {
                            MessageStatus::Delivered
                        },
                        starred: cached.is_some_and(|message| message.starred)
                            && !unstarred.contains(&message_id),
                        pinned: cached.is_some_and(|message| message.pinned),
                        forwarded: cached.is_some_and(|message| message.forwarded),
                        forwarding_score: cached.map_or(0, |message| message.forwarding_score),
                        deleted: false,
                        reply_to: None,
                        quoted_sender: None,
                        quoted_body: None,
                        reactions: Vec::new(),
                        my_reaction: None,
                        media_bytes: None,
                        view_once: false,
                        view_once_opened: false,
                        edited: false,
                        voice_secs: 0,
                        voice_waveform: None,
                        voice_played: false,
                        video_secs: 0,
                        gif_playback: false,
                        video_source: None,
                        video_fetch: crate::model::StatusMediaFetch::Ready,
                        poll: None,
                        contact: None,
                        display_body: None,
                        mention_spans: Vec::new(),
                        document_name: None,
                        document_size_bytes: 0,
                        document_page_count: None,
                        event: None,
                        order: None,
                        link_preview: None,
                        notice: None,
                    },
                }
            })
            .collect();
        out.reverse();
        out
    }

    fn ids(&self) -> MutexGuard<'_, Ids> {
        self.ids.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn send(&self, command: WireCommand) -> BackendResult<()> {
        #[cfg(test)]
        if let Some(remaining) = self.fail_sends_after.get() {
            if remaining == 0 {
                return Err(BackendError::Unavailable("backend worker is gone".to_owned()));
            }
            self.fail_sends_after.set(Some(remaining - 1));
        }
        self.commands
            .send(command)
            .map_err(|_| BackendError::Unavailable("backend worker is gone".to_owned()))
    }

    /// Drains every queued wire event into the cache and queues
    /// the port events they translate to. Returns how many wire
    /// events were applied. The shell calls this (or
    /// `drain_events`, which polls first) once per frame.
    pub fn poll(&mut self) -> usize {
        // A timed mute whose end passed lifts locally:
        // the wire sends no event for a mute simply
        // running out, the egui tick rule.
        let now = now_unix_seconds();
        let due: Vec<String> = self
            .chats
            .iter()
            .filter(|(_, entry)| {
                entry.chat.muted && entry.mute_until != 0 && entry.mute_until <= now
            })
            .map(|(jid, _)| jid.clone())
            .collect();
        for jid in due {
            if let Some(entry) = self.chats.get_mut(&jid) {
                entry.chat.muted = false;
                entry.mute_until = 0;
            }
            self.push_chat_upsert(&jid);
        }
        // A typing mark past its freshness window lifts
        // locally, the egui six-second rule: the stop
        // event can be lost, the row cannot type forever.
        let stale: Vec<String> = self
            .chats
            .iter()
            .filter(|(_, entry)| {
                entry.typing
                    && entry.typing_until.is_some_and(|until| until <= std::time::Instant::now())
            })
            .map(|(jid, _)| jid.clone())
            .collect();
        for jid in stale {
            if let Some(entry) = self.chats.get_mut(&jid) {
                entry.typing = false;
                entry.typing_until = None;
                entry.refresh_subtitle();
            }
            self.push_chat_upsert(&jid);
        }
        let mut applied = 0;
        loop {
            match self.events_rx.try_recv() {
                Ok(event) => {
                    self.apply_wire_event(event);
                    applied += 1;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    // The run ended; the channel returns
                    // every queued event before reporting
                    // the closure, so nothing the backend
                    // said behind its LoggedOut is lost.
                    self.events_closed = true;
                    break;
                }
            }
        }
        // The egui frame rule: a handover that failed
        // to leave retries on the next poll, marker
        // unset until it actually goes.
        self.handover_link_previews();
        applied
    }

    /// Hand the standing link-preview choice to the
    /// session once it is linked and the first sync
    /// has completed, and the value differs from the
    /// last handover that left. Before that the marker
    /// stays unset and nothing is attempted, so the
    /// first poll after `SyncCompleted` hands the
    /// current value over.
    fn handover_link_previews(&mut self) {
        if self.connected
            && self.link_previews_synced_once
            && self.link_previews_synced != Some(self.settings.link_previews)
            && self
                .send(WireCommand::SetLinkPreviews { enabled: self.settings.link_previews })
                .is_ok()
        {
            self.link_previews_synced = Some(self.settings.link_previews);
        }
    }

    /// Latch the first completed sync and run the
    /// deferred link-preview handover. The one latch:
    /// `SyncCompleted` alone proves bootstrap finished,
    /// and it can land before `Connected`, so the
    /// latch sets whether or not the link stands yet
    /// and the handover itself gates on the link.
    fn note_sync_completed(&mut self) {
        self.link_previews_synced_once = true;
        self.handover_link_previews();
    }

    /// Reset voice fetches dispatched over a link
    /// that just died: they never land, so the mark
    /// must not strand the note. A lost connection
    /// or log-out settles failed (the tap retries, a
    /// prefetch does not); a worker crash settles
    /// idle, so the auto-download prefetch asks the
    /// restarted worker again on the next refresh.
    fn reset_voice_loading(&mut self, settled: PhotoFetch) {
        for meta in self.message_meta.values_mut() {
            if meta.voice_fetch == PhotoFetch::Loading {
                meta.voice_fetch = settled;
            }
        }
    }

    /// Learn one directory name, the egui rule: empty
    /// and unresolved-identifier labels (a raw number
    /// or masked LID standing in for a name) never
    /// enter the directory.
    fn learn_name(&mut self, jid: &str, name: &str) {
        let name = name.trim();
        if !name.is_empty() && !name.contains('\u{2022}') && !is_phone_label(name) {
            self.names.insert(jid.to_owned(), name.to_owned());
        }
    }

    /// Whether the backend run has ended for good (see
    /// the port's `session_ended`): the event channel
    /// closed and its queue drained. Polls first, so the
    /// answer never lags a closure already in hand.
    #[must_use]
    pub fn session_ended(&mut self) -> bool {
        self.poll();
        self.events_closed
    }

    /// Settles an in-flight own-profile save as failed
    /// when the session ends under it, so the editor's
    /// saving state never strands and its draft stays
    /// for a retry after relinking.
    fn fail_pending_own_profile(&mut self, message: &str) {
        if self.pending_own_profile.take().is_some() {
            self.pending.push(PortEvent::OwnProfileSaveSettled {
                success: false,
                message: Some(message.to_owned()),
            });
        }
    }

    /// Queues one remote access unit for the stage's raw
    /// decoder sessions, one chain per sender. A keyframe
    /// supersedes the units still queued from its own
    /// sender only (that decoder resyncs from it, so its
    /// stale chain is worthless; another sender's chain
    /// references its own last unit and stands). Inter
    /// units keep their chain, because each references the
    /// last. The queue is bounded in units and in bytes,
    /// and one unit is bounded on its own (the call
    /// profile is 1280x720; a unit past the bound is not a
    /// call picture): a shell that stopped draining must
    /// not grow it without bound on a peer's word.
    /// Overflow never drops the newest unit out of a chain
    /// the decoder still holds, which would hand it a
    /// silent hole: the overflowing sender's whole queued
    /// chain drops and the sender is marked resync, so its
    /// inter units drop until its next keyframe starts a
    /// whole chain again.
    fn queue_call_au(
        &mut self,
        sender: Option<String>,
        data: Vec<u8>,
        keyframe: bool,
        orientation: u8,
    ) {
        const MAX_QUEUED_AUS: usize = 90;
        const MAX_AU_BYTES: usize = 2 * 1024 * 1024;
        const MAX_QUEUED_AU_BYTES: usize = 8 * 1024 * 1024;
        fn queued_au(event: &PortEvent) -> Option<(&Option<String>, usize)> {
            match event {
                PortEvent::CallRemoteAu { sender, data, .. } => Some((sender, data.len())),
                _ => None,
            }
        }
        if data.len() > MAX_AU_BYTES {
            // Refused before the queue: the chain it belonged
            // to has a hole now, so the queued part drops
            // whole and the sender resyncs at a keyframe.
            self.pending
                .retain(|event| queued_au(event).is_none_or(|(queued, _)| queued != &sender));
            self.call_au_resync.insert(sender);
            return;
        }
        if keyframe {
            self.pending
                .retain(|event| queued_au(event).is_none_or(|(queued, _)| queued != &sender));
            self.call_au_resync.remove(&sender);
        } else if self.call_au_resync.contains(&sender) {
            return;
        }
        let queued_units = self.pending.iter().filter(|event| queued_au(event).is_some()).count();
        let queued_bytes: usize =
            self.pending.iter().filter_map(|event| queued_au(event).map(|(_, len)| len)).sum();
        if queued_units >= MAX_QUEUED_AUS || queued_bytes + data.len() > MAX_QUEUED_AU_BYTES {
            // Overflow: this sender's chain drops whole and
            // resyncs at its next keyframe. A keyframe that
            // still cannot fit evicts the oldest other
            // chains whole, marked the same way, rather than
            // dropping itself into a hole.
            if !keyframe {
                self.pending
                    .retain(|event| queued_au(event).is_none_or(|(queued, _)| queued != &sender));
                self.call_au_resync.insert(sender);
                return;
            }
            while self.pending.iter().filter(|event| queued_au(event).is_some()).count()
                >= MAX_QUEUED_AUS
                || self
                    .pending
                    .iter()
                    .filter_map(|event| queued_au(event).map(|(_, len)| len))
                    .sum::<usize>()
                    + data.len()
                    > MAX_QUEUED_AU_BYTES
            {
                let Some(oldest) = self
                    .pending
                    .iter()
                    .find_map(|event| queued_au(event).map(|(queued, _)| queued.clone()))
                else {
                    break;
                };
                self.pending
                    .retain(|event| queued_au(event).is_none_or(|(queued, _)| queued != &oldest));
                self.call_au_resync.insert(oldest);
            }
        }
        self.pending.push(PortEvent::CallRemoteAu { sender, data, keyframe, orientation });
    }

    /// Applies one wire event to the cache. Public so a host
    /// that drains the channel itself (for the connect surface's
    /// QR and passkey events, say) can still feed every event
    /// through the one translation.
    //
    // The one giant-function allowance in the crate, measured
    // at the batch 30 ratchet: 2650 lines and cognitive
    // complexity 307 against the workspace thresholds of 1596
    // and 278. Splitting the wire-event match by event family
    // retires it; until then no other function may grow past
    // the thresholds.
    #[allow(clippy::too_many_lines, clippy::cognitive_complexity)]
    pub fn apply_wire_event(&mut self, event: WireEvent) {
        match event {
            WireEvent::Connected { account } => {
                self.connected = true;
                self.logout_requested = false;
                self.connected_at = Some(now_unix_seconds());
                self.qr = None;
                self.passkey_stage = None;
                self.record_slot_label(&account);
                self.account = Some(account);
                // The persisted link-preview choice goes
                // out once per session, the egui rule,
                // but the handover waits for app-state
                // sync evidence: the account write is a
                // patch that cannot be built while the
                // first sync still runs, and attempting
                // it here would lose it for the session.
                self.link_previews_synced = None;
                self.pending.push(PortEvent::Connected);
            }
            WireEvent::LoggedOut => {
                self.release_rich_session_state();
                self.call_au_resync.clear();
                self.connected = false;
                self.reset_voice_loading(PhotoFetch::Failed);
                self.link_previews_synced = None;
                // The session ended; the next account
                // earns its own first sync.
                self.link_previews_synced_once = false;
                self.own_presence_sent = None;
                self.presence_watch = None;
                self.typing_sent_for = None;
                self.connected_at = None;
                self.account = None;
                self.logout_requested = false;
                self.qr = None;
                self.passkey_stage = None;
                self.fail_pending_own_profile("Saving your profile failed: you were logged out.");
                self.pending.push(PortEvent::LoggedOut);
            }
            WireEvent::ConnectionLost { reason } => {
                // Not the end of the session: the backend
                // reconnects on the same link and a write
                // dispatched before the drop still answers
                // with its failure event, so the pending
                // rich snapshots and the secret ledger stand
                // for that settlement, the egui rule.
                // Only logout and crash release them.
                self.connected = false;
                self.reset_voice_loading(PhotoFetch::Failed);
                self.link_previews_synced = None;
                self.own_presence_sent = None;
                self.presence_watch = None;
                self.typing_sent_for = None;
                self.connected_at = None;
                self.last_error = Some(reason);
                self.fail_pending_own_profile(
                    "Saving your profile failed: the connection was lost.",
                );
                self.pending.push(PortEvent::Disconnected);
            }
            WireEvent::Crashed { summary, restarted } => {
                self.release_rich_session_state();
                self.connected = false;
                self.reset_voice_loading(PhotoFetch::Idle);
                self.link_previews_synced = None;
                // The link died with the crash: forget
                // the presence, watch and typing markers
                // exactly as a drop does, or a restart
                // landing in the same drain dedupes
                // against announcements the new link
                // never received.
                self.own_presence_sent = None;
                self.presence_watch = None;
                self.typing_sent_for = None;
                self.connected_at = None;
                self.qr = None;
                self.passkey_stage = None;
                self.last_error = Some(summary.clone());
                self.pending.push(PortEvent::WorkerCrashed { summary, restarted });
                if !restarted {
                    self.pending.push(PortEvent::Disconnected);
                }
            }
            WireEvent::PairCode { code } => {
                self.pending.push(PortEvent::PairCodeReady(code));
            }
            WireEvent::PasskeyRequired { request_options_json } => {
                self.qr = None;
                self.passkey_stage = Some(PasskeyLatch::AwaitingAssertion);
                self.pending.push(PortEvent::PasskeyRequired { request_options_json });
            }
            WireEvent::PasskeyConfirmation { code, skip_handoff_ux } => {
                self.passkey_stage = Some(PasskeyLatch::AwaitingConfirmation);
                self.pending.push(PortEvent::PasskeyConfirmation { code, skip_handoff_ux });
            }
            WireEvent::PasskeyFailed { message, continuation } => {
                self.passkey_stage = None;
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::PasskeyFailed { message, continuation });
            }
            WireEvent::Error { message } => {
                // A pending community action's failure
                // surfaces here, the contract's rule; the
                // settlement speaks it and rolls back. A
                // call start or link join the backend
                // refuses answers here too (the fake and
                // the session both report it this way):
                // with no community action ahead of it,
                // the pending adoption is dropped and the
                // refusal spoken, so no stale start can
                // adopt a later call.
                let settled = self.settle_oldest_community_failure(&message)
                    || self.settle_oldest_group_failure(&message);
                if !settled && self.live_call.as_ref().is_some_and(|call| call.call_id.is_none()) {
                    self.live_call = None;
                    self.pending.push(PortEvent::ActionFailed(message.clone()));
                }
                // While no account is linked this error is
                // the link attempt's answer (a refused
                // pairing-code request lands here): forward
                // it scrubbed so the shell settles the
                // attempt as failed and returns to the
                // number form, the egui `Error` arm. A
                // linked session's errors settle above and
                // never unsettle the link.
                if self.account.is_none() {
                    self.qr = None;
                    // The settle retires a standing
                    // passkey gate's latch with it, the
                    // same retire the ban and QR-expiry
                    // settles run, so no stale assertion
                    // or confirmation can answer a later
                    // gate.
                    self.passkey_stage = None;
                    self.pending
                        .push(PortEvent::PairingFailed(core::crash::scrub_for_display(&message)));
                }
                self.last_error = Some(message);
            }
            WireEvent::ChatUpsert(chat) => {
                // A group create settles on its answering
                // group upsert, the egui claim: only a
                // group row can be the created group.
                let created_group = (chat.kind == LiveChatKind::Group
                    && self
                        .pending_group_actions
                        .iter()
                        .any(|pending| pending.kind == GroupActionKind::Create))
                .then(|| chat.jid.clone());
                self.upsert_chat(chat);
                if let Some(jid) = created_group {
                    self.settle_group(GroupActionKind::Create, Some(&jid), true, None);
                }
                // A join-by-link settles on the joined
                // roster row, the contract's answer.
                if self
                    .pending_community_actions
                    .iter()
                    .any(|pending| pending.kind == CommunityActionKind::JoinByLink)
                {
                    self.settle_community(CommunityActionKind::JoinByLink, None, true, None);
                }
            }
            WireEvent::ChatRenamed { chat_jid, title, .. } => {
                // A direct chat's title is the contact's
                // name and joins the directory; a channel
                // or group title is not a person.
                if chat_jid.ends_with("@s.whatsapp.net") || chat_jid.ends_with("@lid") {
                    self.learn_name(&chat_jid, &title);
                }
                if let Some(entry) = self.chats.get_mut(&chat_jid) {
                    entry.chat.name = title;
                    let snapshot = entry.chat.clone();
                    self.pending.push(PortEvent::ChatUpserted(snapshot));
                }
            }
            WireEvent::ChatCommunity { chat_jid, parent_jid, is_parent } => {
                if let Some(entry) = self.chats.get_mut(&chat_jid) {
                    entry.parent_jid = parent_jid;
                    entry.is_parent = is_parent;
                }
            }
            WireEvent::ChatDeleted { chat_jid } => {
                // The deleted chat's draft leaves the
                // persisted set with the chat, restored
                // copy included, or a restart would
                // resurrect it, the egui rule.
                let parked = self.drafts.remove(&chat_jid).is_some();
                let restored =
                    self.restored_drafts.remove(&draft_document_key(&chat_jid)).is_some();
                if parked || restored {
                    self.persist_drafts();
                }
                self.pending_leave.remove(&chat_jid);
                self.chats.remove(&chat_jid);
                // The chat's messages leave the mirror
                // whole, receipt histories with them, the
                // egui forget rule.
                let gone: Vec<MessageId> = self
                    .messages
                    .iter()
                    .filter(|((chat, _), _)| chat == &chat_jid)
                    .map(|(_, message)| message.id)
                    .collect();
                for id in gone {
                    crate::msginfo::forget_receipt(
                        &mut self.receipt_log,
                        &mut self.receipt_log_order,
                        id,
                    );
                }
                self.messages.retain(|(chat, _), _| chat != &chat_jid);
                self.message_meta.retain(|(chat, _), _| chat != &chat_jid);
                let chat_id = self.ids().chat(&chat_jid);
                self.pending.push(PortEvent::ChatDeleted(chat_id));
            }
            WireEvent::ChatCleared { chat_jid, delete_starred, last_message_timestamp } => {
                // The clearing device's choices bound the
                // clear: starred messages survive unless it
                // deleted them too, and nothing stamped
                // after the bound is the clear's to remove.
                let keep = |key: &(String, String), message: &Message| {
                    if key.0 != chat_jid {
                        return true;
                    }
                    if !delete_starred && message.starred {
                        return true;
                    }
                    match last_message_timestamp {
                        Some(bound) => {
                            self.message_meta.get(key).is_some_and(|meta| meta.timestamp > bound)
                        }
                        None => false,
                    }
                };
                let kept: Vec<(String, String)> = self
                    .messages
                    .iter()
                    .filter(|(key, message)| keep(key, message))
                    .map(|(key, _)| key.clone())
                    .collect();
                // Cleared messages leave the mirror, so
                // their receipt histories leave too; a
                // starred survivor keeps its own.
                let gone: Vec<MessageId> = self
                    .messages
                    .iter()
                    .filter(|(key, _)| !kept.contains(key))
                    .map(|(_, message)| message.id)
                    .collect();
                for id in gone {
                    crate::msginfo::forget_receipt(
                        &mut self.receipt_log,
                        &mut self.receipt_log_order,
                        id,
                    );
                }
                self.messages.retain(|key, _| kept.contains(key));
                self.message_meta.retain(|key, _| kept.contains(key));
                if let Some(entry) = self.chats.get_mut(&chat_jid) {
                    entry.preview.clear();
                    let snapshot = entry.chat.clone();
                    self.pending.push(PortEvent::ChatUpserted(snapshot));
                }
                let chat_id = self.ids().chat(&chat_jid);
                self.pending.push(PortEvent::ChatCleared(chat_id));
            }
            WireEvent::ClearChatFailed { chat_jid, message } => {
                // Nothing was staged locally for the
                // command, so nothing rolls back; the
                // report carries its chat so the shell
                // retires only the busy notice its own
                // pending clear armed.
                self.last_error = Some(message.clone());
                let chat_id = self.ids().chat(&chat_jid);
                self.pending.push(PortEvent::ChatClearFailed { chat_id, message });
            }
            WireEvent::DeleteChatFailed { chat_jid, message } => {
                self.last_error = Some(message.clone());
                let chat_id = self.ids().chat(&chat_jid);
                self.pending.push(PortEvent::ChatDeleteFailed { chat_id, message });
            }
            WireEvent::LeaveGroupFailed { chat_jid, message } => {
                // A community exit rides LeaveGroup on the
                // parent: its failure restores the removed
                // community whole before the archive rule
                // below restores the parent row.
                if let Some(at) = self.pending_community_actions.iter().position(|pending| {
                    pending.kind == CommunityActionKind::Exit
                        && pending.community_jid.as_deref() == Some(chat_jid.as_str())
                }) {
                    self.settle_pending_community_failure(at, &message);
                }
                if let Some(previous) = self.pending_leave.remove(&chat_jid) {
                    if let Some(entry) = self.chats.get_mut(&chat_jid) {
                        entry.chat.archived = previous;
                        let snapshot = entry.chat.clone();
                        self.pending.push(PortEvent::ChatUpserted(snapshot));
                    }
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::LinkPreviewsChanged { enabled } => {
                // Another device changed the account
                // preference; adopt and persist it, the
                // egui adoption. The marker takes the
                // adopted value and no command goes back:
                // the sync already carries the value, and
                // an adoption is not sync-completion
                // evidence for the deferred handover.
                self.link_previews_synced = Some(enabled);
                if self.settings.link_previews != enabled {
                    self.settings.link_previews = enabled;
                    let _ = self.persist_local_settings();
                    let snapshot = self.settings.clone();
                    self.pending.push(PortEvent::SettingsChanged(Box::new(snapshot)));
                }
            }
            WireEvent::DefaultDisappearingTimerChanged { duration_secs } => {
                if core::model::EPHEMERAL_OPTIONS.contains(&duration_secs)
                    && self.settings.default_ephemeral_secs != duration_secs
                {
                    self.settings.default_ephemeral_secs = duration_secs;
                    let _ = self.persist_local_settings();
                    let snapshot = self.settings.clone();
                    self.pending.push(PortEvent::SettingsChanged(Box::new(snapshot)));
                }
            }
            WireEvent::MessageUpsert(message) => self.upsert_message(message),
            WireEvent::MessageSent { chat_jid, message_id, link_preview, .. } => {
                let id = self.ids().message(&chat_jid, &message_id);
                if let Some(message) = self.messages.get_mut(&(chat_jid.clone(), message_id)) {
                    if matches!(message.status, MessageStatus::Sending | MessageStatus::Failed) {
                        message.status = MessageStatus::Sent;
                    }
                    // The preview the send attached to the
                    // wire stamps onto the bound echo, so
                    // the sender's bubble carries the same
                    // card the recipients render.
                    if let Some(preview) = &link_preview {
                        message.link_preview = Some(link_preview_from_wire(preview));
                    }
                }
                let chat_id = self.ids().chat(&chat_jid);
                self.pending.push(PortEvent::MessageSent { chat_id, message_id: id });
            }
            WireEvent::MessageSendFailed { chat_jid, message_id, failure } => {
                if let Some(message) = self.messages.get_mut(&(chat_jid, message_id)) {
                    message.status = MessageStatus::Failed;
                }
                self.last_error =
                    Some(format!("send failed ({:?} at {:?})", failure.kind, failure.stage));
            }
            WireEvent::Receipt { chat_jid, message_ids, kind, at, actor } => {
                if chat_jid == STATUS_BROADCAST_JID {
                    // A receipt addressed to the broadcast
                    // is a status view signal, not a chat
                    // receipt: neither names a chat message,
                    // so the generic path must not see them.
                    self.apply_status_receipt(&message_ids, kind, actor.as_deref(), at);
                } else {
                    self.apply_receipt(&chat_jid, &message_ids, kind, at, actor.as_deref());
                }
            }
            WireEvent::ReactionUpdate { chat_jid, message_id, actor, emoji } => {
                if chat_jid == STATUS_BROADCAST_JID {
                    // A reaction addressed to the broadcast
                    // belongs to a status. My own settles
                    // the heart; anyone else's feeds the
                    // update's tally through the per-actor
                    // map, the egui accounting.
                    if actor != "Me" {
                        self.apply_status_reaction_tally(&message_id, &actor, &emoji);
                    } else {
                        self.pending_status_reactions.remove(&message_id);
                        let reaction = emoji.chars().next();
                        if let Some(entry) = self.statuses.get_mut(&message_id) {
                            if entry.status.my_reaction != reaction {
                                entry.status.my_reaction = reaction;
                                let status_id = self.ids().status(&message_id);
                                self.pending
                                    .push(PortEvent::StatusReactionChanged { status_id, reaction });
                            }
                        }
                    }
                } else {
                    // The tally is per actor: my own update
                    // confirms the optimistic write (or
                    // moves my standing when another device
                    // reacted), another actor's change
                    // adjusts the count from their previous
                    // standing this session recorded.
                    let key = (chat_jid.clone(), message_id.clone());
                    let mut changed = false;
                    if actor == "Me" {
                        // My echo settles the oldest queued
                        // write only when it states that
                        // write's optimistic emoji; another
                        // actor never touches my queue, and
                        // a mismatched echo is another
                        // device moving my standing.
                        let echo = (!emoji.is_empty()).then(|| emoji.clone());
                        let settles = self
                            .pending_reactions
                            .get(&key)
                            .and_then(|queue| queue.front())
                            .is_some_and(|(_, optimistic)| *optimistic == echo);
                        if settles {
                            pop_pending(&mut self.pending_reactions, &key);
                        }
                        if !settles {
                            if let Some(message) = self.messages.get_mut(&key) {
                                let next = (!emoji.is_empty()).then(|| emoji.clone());
                                if message.my_reaction != next {
                                    let (tally, mine) = match &next {
                                        Some(tapped) => apply_my_reaction(
                                            &message.reactions,
                                            message.my_reaction.as_deref(),
                                            tapped,
                                        ),
                                        None => match message.my_reaction.clone() {
                                            Some(old) => apply_my_reaction(
                                                &message.reactions,
                                                Some(&old),
                                                &old,
                                            ),
                                            None => (message.reactions.clone(), None),
                                        },
                                    };
                                    message.reactions = tally;
                                    message.my_reaction = mine;
                                    changed = true;
                                }
                            }
                        }
                    } else {
                        let previous = self
                            .message_meta
                            .get(&key)
                            .and_then(|meta| meta.reaction_actors.get(&actor).cloned());
                        if let Some(meta) = self.message_meta.get_mut(&key) {
                            if emoji.is_empty() {
                                meta.reaction_actors.remove(&actor);
                            } else {
                                meta.reaction_actors.insert(actor.clone(), emoji.clone());
                            }
                        }
                        if let Some(message) = self.messages.get_mut(&key) {
                            let tally = apply_actor_reaction(
                                &message.reactions,
                                previous.as_deref(),
                                &emoji,
                            );
                            if tally != message.reactions {
                                message.reactions = tally;
                                changed = true;
                            }
                        }
                    }
                    if changed {
                        let reaction = self.messages.get(&key).and_then(|m| m.my_reaction.clone());
                        let chat_id = self.ids().chat(&chat_jid);
                        let port_id = self.ids().message(&chat_jid, &message_id);
                        self.pending.push(PortEvent::MessageReactionChanged {
                            chat_id,
                            message_id: port_id,
                            reaction,
                        });
                    }
                }
            }
            WireEvent::StarChanged { chat_jid, message_id, starred } => {
                let key = (chat_jid.clone(), message_id.clone());
                pop_pending(&mut self.pending_stars, &key);
                if let Some(message) = self.messages.get_mut(&key) {
                    if message.starred != starred {
                        message.starred = starred;
                        let chat_id = self.ids().chat(&chat_jid);
                        let port_id = self.ids().message(&chat_jid, &message_id);
                        self.pending.push(PortEvent::MessageStarChanged {
                            chat_id,
                            message_id: port_id,
                            starred,
                        });
                    }
                }
            }
            WireEvent::StarFailed { chat_jid, message_id, message } => {
                // The write never reached the server: roll
                // the optimistic star back to the last
                // confirmed value, the egui settlement rule.
                let key = (chat_jid.clone(), message_id.clone());
                if let Some((confirmed, optimistic)) = pop_pending(&mut self.pending_stars, &key) {
                    let standing = self.messages.get(&key).map(|cached| cached.starred);
                    if standing == Some(optimistic) {
                        if let Some(cached) = self.messages.get_mut(&key) {
                            if cached.starred != confirmed {
                                cached.starred = confirmed;
                                let chat_id = self.ids().chat(&chat_jid);
                                let port_id = self.ids().message(&chat_jid, &message_id);
                                self.pending.push(PortEvent::MessageStarChanged {
                                    chat_id,
                                    message_id: port_id,
                                    starred: confirmed,
                                });
                            }
                        }
                    } else if let Some(next) =
                        self.pending_stars.get_mut(&key).and_then(|queue| queue.front_mut())
                    {
                        next.0 = confirmed;
                    }
                }
                self.last_error = Some(message);
            }
            WireEvent::ReactionFailed { chat_jid, message_id, message } => {
                if chat_jid == STATUS_BROADCAST_JID {
                    if let Some(confirmed) = self.pending_status_reactions.remove(&message_id) {
                        if let Some(entry) = self.statuses.get_mut(&message_id) {
                            if entry.status.my_reaction != confirmed {
                                entry.status.my_reaction = confirmed;
                                let status_id = self.ids().status(&message_id);
                                self.pending.push(PortEvent::StatusReactionChanged {
                                    status_id,
                                    reaction: confirmed,
                                });
                            }
                        }
                    }
                    self.last_error = Some(message);
                } else {
                    let key = (chat_jid.clone(), message_id.clone());
                    if let Some((confirmed, optimistic)) =
                        pop_pending(&mut self.pending_reactions, &key)
                    {
                        // Field-level rollback: only my own
                        // contribution leaves the tally, so
                        // reactions other actors landed
                        // while mine was pending stand. A
                        // superseded standing (a newer write
                        // or another device) is not
                        // clobbered; the confirmed value
                        // passes to the next queued write.
                        let mut restored = None;
                        if let Some(cached) = self.messages.get_mut(&key) {
                            if cached.my_reaction == optimistic {
                                let mut tally = cached.reactions.clone();
                                if let Some(old) = &optimistic {
                                    tally = apply_actor_reaction(&tally, Some(old), "");
                                }
                                if let Some(next) = &confirmed {
                                    tally = apply_actor_reaction(&tally, None, next);
                                }
                                cached.reactions = tally;
                                cached.my_reaction = confirmed.clone();
                                restored = Some(confirmed.clone());
                            }
                        }
                        match restored {
                            Some(reaction) => {
                                if let Some(meta) = self.message_meta.get_mut(&key) {
                                    if let Some(cached) = self.messages.get(&key) {
                                        meta.reactions = cached.reactions.clone();
                                        meta.my_reaction = cached.my_reaction.clone();
                                    }
                                }
                                let chat_id = self.ids().chat(&chat_jid);
                                let port_id = self.ids().message(&chat_jid, &message_id);
                                self.pending.push(PortEvent::MessageReactionChanged {
                                    chat_id,
                                    message_id: port_id,
                                    reaction,
                                });
                            }
                            None => {
                                if let Some(next) = self
                                    .pending_reactions
                                    .get_mut(&key)
                                    .and_then(|queue| queue.front_mut())
                                {
                                    next.0 = confirmed;
                                }
                            }
                        }
                    }
                    self.last_error = Some(message.clone());
                    self.pending.push(PortEvent::ActionFailed(message));
                }
            }
            WireEvent::MessageEdited { chat_jid, message_id, new_body } => {
                let key = (chat_jid.clone(), message_id.clone());
                pop_pending(&mut self.pending_edits, &key);
                if let Some(message) = self.messages.get_mut(&key) {
                    message.body = new_body;
                    message.edited = true;
                    let chat_id = self.ids().chat(&chat_jid);
                    let port_id = self.ids().message(&chat_jid, &message_id);
                    self.pending.push(PortEvent::MessageEdited { chat_id, message_id: port_id });
                }
            }
            WireEvent::EditMessageFailed { chat_jid, message_id, message } => {
                // The edit never reached the server: the
                // previous body and mark stand again, and
                // the wire's words are the notice, the
                // egui rollback.
                let key = (chat_jid.clone(), message_id.clone());
                if let Some((confirmed, optimistic)) = pop_pending(&mut self.pending_edits, &key) {
                    let standing =
                        self.messages.get(&key).map(|cached| (cached.body.clone(), cached.edited));
                    if standing.as_ref() == Some(&optimistic) {
                        if let Some(cached) = self.messages.get_mut(&key) {
                            cached.body = confirmed.0;
                            cached.edited = confirmed.1;
                        }
                        let chat_id = self.ids().chat(&chat_jid);
                        let port_id = self.ids().message(&chat_jid, &message_id);
                        self.pending
                            .push(PortEvent::MessageEdited { chat_id, message_id: port_id });
                    } else if let Some(next) =
                        self.pending_edits.get_mut(&key).and_then(|queue| queue.front_mut())
                    {
                        next.0 = confirmed;
                    }
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::MessageRevoked { chat_jid, message_id } => {
                // The tombstone stands: body, media,
                // reactions and fetch references go with
                // the revoke, the surface paints the
                // deleted label from the flag.
                let key = (chat_jid.clone(), message_id.clone());
                pop_pending(&mut self.pending_revokes, &key);
                if let Some(message) = self.messages.get_mut(&key) {
                    message.deleted = true;
                    message.body.clear();
                    message.media_bytes = None;
                    message.video_source = None;
                    message.reactions.clear();
                    message.my_reaction = None;
                    let chat_id = message.chat_id;
                    let port_id = message.id;
                    self.pending.push(PortEvent::MessageRevoked { chat_id, message_id: port_id });
                }
                if let Some(meta) = self.message_meta.get_mut(&key) {
                    meta.is_photo = false;
                    meta.photo_ref = None;
                    meta.photo_fetch = PhotoFetch::Idle;
                    meta.reactions.clear();
                    meta.my_reaction = None;
                    meta.reaction_actors.clear();
                }
            }
            WireEvent::RevokeMessageFailed { chat_jid, message_id, message } => {
                // The revoke never reached the server: the
                // fields the tombstone cleared stand again,
                // and only those. A star, pin or edit that
                // landed while the revoke was pending, and
                // reactions other actors added meanwhile,
                // survive the rollback.
                let key = (chat_jid.clone(), message_id.clone());
                if let Some(snapshot) = pop_pending(&mut self.pending_revokes, &key) {
                    if let Some(cached) = self.messages.get_mut(&key) {
                        if cached.deleted {
                            cached.deleted = false;
                            if cached.body.is_empty() {
                                cached.body = snapshot.body;
                            }
                            if cached.media_bytes.is_none() {
                                cached.media_bytes = snapshot.media_bytes;
                            }
                            if cached.video_source.is_none() {
                                cached.video_source = snapshot.video_source;
                            }
                            let mut tally = snapshot.reactions;
                            for (emoji, count) in &cached.reactions {
                                for _ in 0..*count {
                                    tally = apply_actor_reaction(&tally, None, emoji);
                                }
                            }
                            cached.reactions = tally;
                            if cached.my_reaction.is_none() {
                                cached.my_reaction = snapshot.my_reaction;
                            }
                            let chat_id = cached.chat_id;
                            let port_id = cached.id;
                            self.pending
                                .push(PortEvent::MessageRevoked { chat_id, message_id: port_id });
                        }
                    }
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::MessagePinChanged { chat_jid, message_id, pinned } => {
                let key = (chat_jid.clone(), message_id.clone());
                pop_pending(&mut self.pending_pins, &key);
                if let Some(message) = self.messages.get_mut(&key) {
                    if message.pinned != pinned {
                        message.pinned = pinned;
                        let chat_id = self.ids().chat(&chat_jid);
                        let port_id = self.ids().message(&chat_jid, &message_id);
                        self.pending.push(PortEvent::MessagePinChanged {
                            chat_id,
                            message_id: port_id,
                            pinned,
                        });
                    }
                }
            }
            WireEvent::PinFailed { chat_jid, message_id, message } => {
                let key = (chat_jid.clone(), message_id.clone());
                if let Some((confirmed, optimistic)) = pop_pending(&mut self.pending_pins, &key) {
                    let standing = self.messages.get(&key).map(|cached| cached.pinned);
                    if standing == Some(optimistic) {
                        if let Some(cached) = self.messages.get_mut(&key) {
                            if cached.pinned != confirmed {
                                cached.pinned = confirmed;
                                let chat_id = self.ids().chat(&chat_jid);
                                let port_id = self.ids().message(&chat_jid, &message_id);
                                self.pending.push(PortEvent::MessagePinChanged {
                                    chat_id,
                                    message_id: port_id,
                                    pinned: confirmed,
                                });
                            }
                        }
                    } else if let Some(next) =
                        self.pending_pins.get_mut(&key).and_then(|queue| queue.front_mut())
                    {
                        next.0 = confirmed;
                    }
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::DeleteForMeFailed { chat_jid, message_id, message } => {
                // The delete never reached the server: the
                // removed message and its meta file back
                // exactly as they stood, media references,
                // server ID, poll, views and per-actor
                // reactions included.
                let key = (chat_jid.clone(), message_id.clone());
                if let Some((snapshot, meta)) = pop_pending(&mut self.pending_delete_for_me, &key) {
                    let chat_id = snapshot.chat_id;
                    let port_id = snapshot.id;
                    self.messages.insert(key.clone(), snapshot);
                    match meta {
                        Some(meta) => {
                            self.message_meta.insert(key, meta);
                        }
                        None => {
                            self.message_meta.remove(&key);
                        }
                    }
                    self.pending.push(PortEvent::MessageRevoked { chat_id, message_id: port_id });
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::MessageDeletedForMe { chat_jid, message_id } => {
                pop_pending(
                    &mut self.pending_delete_for_me,
                    &(chat_jid.clone(), message_id.clone()),
                );
                let id = self.ids().message(&chat_jid, &message_id);
                self.messages.remove(&(chat_jid.clone(), message_id.clone()));
                self.message_meta.remove(&(chat_jid.clone(), message_id));
                crate::msginfo::forget_receipt(
                    &mut self.receipt_log,
                    &mut self.receipt_log_order,
                    id,
                );
                let chat_id = self.ids().chat(&chat_jid);
                self.pending.push(PortEvent::MessageDeleted { chat_id, message_id: id });
            }
            WireEvent::MuteChanged { chat_jid, muted, mute_until } => {
                self.adopt_chat_mute(&chat_jid, muted, mute_until);
            }
            WireEvent::PinChanged { chat_jid, pinned } => {
                self.adopt_chat_flag(&chat_jid, ChatFlag::Pinned, pinned);
            }
            WireEvent::ArchiveChanged { chat_jid, archived } => {
                self.adopt_chat_flag(&chat_jid, ChatFlag::Archived, archived);
            }
            WireEvent::LockChanged { chat_jid, locked } => {
                self.adopt_chat_flag(&chat_jid, ChatFlag::Locked, locked);
            }
            WireEvent::ChatReadChanged { chat_jid, unread_count, .. } => {
                // The report confirms a queued read or
                // unread write when its zero-ness matches
                // the intent; a contradicting report is
                // the server's newer truth and supersedes.
                let standing = queue_confirm(&mut self.pending_reads, &chat_jid, |intent| {
                    (*intent == 0) == (unread_count == 0)
                });
                let standing = match standing {
                    Some(intent) if (intent == 0) != (unread_count == 0) => {
                        self.pending_reads.remove(&chat_jid);
                        None
                    }
                    other => other,
                };
                let painted = standing.unwrap_or(unread_count);
                self.update_chat(&chat_jid, |chat| chat.set_unread_count(painted));
                self.refresh_mention_count(&chat_jid);
            }
            WireEvent::MarkUnreadFailed { chat_jid, message } => {
                if let Some(previous) = queue_fail(&mut self.pending_reads, &chat_jid) {
                    self.update_chat(&chat_jid, |chat| chat.set_unread_count(previous));
                    self.refresh_mention_count(&chat_jid);
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::MarkReadFailed { chat_jid, message } => {
                // The read happened here; only the sync
                // to other devices failed, so nothing
                // restores and the notice speaks alone,
                // the contract's rule.
                if let Some(queue) = self.pending_reads.get_mut(&chat_jid) {
                    queue.drop_oldest();
                    if queue.is_empty() {
                        self.pending_reads.remove(&chat_jid);
                    }
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::FavoritesSync { chat_jids } => {
                // The synced set is authoritative for
                // every chat without a write in flight.
                // A queued favorite write the set
                // confirms settles; one it does not (a
                // seed fetched before the write landed)
                // keeps its intent painted and its
                // rollback snapshot, the egui rule.
                let favorites: HashSet<&str> = chat_jids.iter().map(String::as_str).collect();
                let jids: Vec<String> = self.chats.keys().cloned().collect();
                for jid in jids {
                    let synced = favorites.contains(jid.as_str());
                    let standing = queue_confirm(&mut self.pending_favorites, &jid, |intent| {
                        *intent == synced
                    });
                    if let Some(entry) = self.chats.get_mut(&jid) {
                        entry.chat.favorite = standing.unwrap_or(synced);
                    }
                }
                let channel_jids: Vec<String> = self.channels.keys().cloned().collect();
                for jid in channel_jids {
                    if let Some(snapshot) = self.channel_snapshot(&jid) {
                        self.pending.push(PortEvent::ChannelUpdated(snapshot));
                    }
                }
            }
            WireEvent::Blocklist(jids) => {
                // The server's set replaces the persisted
                // copy wholesale. A queued block write
                // the set confirms settles here; one it
                // does not (a connect seed fetched before
                // the write landed) keeps its intent and
                // rollback snapshot instead of being
                // silently overwritten, the egui rule.
                let mut blocked: HashSet<String> = jids.into_iter().collect();
                let pending_jids: Vec<String> = self.pending_blocks.keys().cloned().collect();
                for jid in pending_jids {
                    let seeded = blocked.contains(&jid);
                    if let Some(standing) =
                        queue_confirm(&mut self.pending_blocks, &jid, |intent| *intent == seeded)
                    {
                        if standing {
                            blocked.insert(jid);
                        } else {
                            blocked.remove(&jid);
                        }
                    }
                }
                self.blocked_jids = blocked;
                let chat_jids: Vec<String> = self.chats.keys().cloned().collect();
                for jid in chat_jids {
                    let blocked = self.blocked_jids.contains(&jid);
                    if self.chats.get(&jid).is_some_and(|entry| entry.chat.blocked != blocked) {
                        self.update_chat(&jid, |chat| chat.blocked = blocked);
                    }
                }
                let channel_jids: Vec<String> = self.channels.keys().cloned().collect();
                for jid in channel_jids {
                    if let Some(snapshot) = self.channel_snapshot(&jid) {
                        self.pending.push(PortEvent::ChannelUpdated(snapshot));
                    }
                }
                self.persist_account_sets();
            }
            WireEvent::BlockFailed { chat_jid, message } => {
                if let Some(previous) = queue_fail(&mut self.pending_blocks, &chat_jid) {
                    if previous {
                        self.blocked_jids.insert(chat_jid.clone());
                    } else {
                        self.blocked_jids.remove(&chat_jid);
                    }
                    self.update_chat(&chat_jid, |chat| chat.blocked = previous);
                    if let Some(snapshot) = self.channel_snapshot(&chat_jid) {
                        self.pending.push(PortEvent::ChannelUpdated(snapshot));
                    }
                    self.persist_account_sets();
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::DisappearingChanged { chat_jid, duration_secs } => {
                let standing = queue_adopt(&mut self.pending_timers, &chat_jid, &duration_secs);
                let painted = standing.unwrap_or(duration_secs);
                if let Some(entry) = self.chats.get_mut(&chat_jid) {
                    entry.ephemeral_secs = painted;
                }
                self.update_chat(&chat_jid, |chat| chat.disappearing_secs = painted);
            }
            WireEvent::DisappearingTimerFailed { chat_jid, message } => {
                if let Some(previous) = queue_fail(&mut self.pending_timers, &chat_jid) {
                    if let Some(entry) = self.chats.get_mut(&chat_jid) {
                        entry.ephemeral_secs = previous;
                    }
                    self.update_chat(&chat_jid, |chat| chat.disappearing_secs = previous);
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::ChatActionFailed { chat_jid, action, message } => {
                // Every optimistic chat flag carries a
                // pending snapshot; the failed write
                // restores it instead of leaving the row
                // flipped beside the failure notice. A
                // failed action produces no change
                // report of its own to reconcile through.
                match action {
                    ChatAction::Favorite | ChatAction::Unfavorite => {
                        if let Some(previous) = queue_fail(&mut self.pending_favorites, &chat_jid) {
                            self.update_chat(&chat_jid, |chat| chat.favorite = previous);
                            if let Some(snapshot) = self.channel_snapshot(&chat_jid) {
                                self.pending.push(PortEvent::ChannelUpdated(snapshot));
                            }
                        }
                    }
                    ChatAction::Archive | ChatAction::Unarchive => {
                        self.restore_chat_flag(&chat_jid, ChatFlag::Archived);
                    }
                    ChatAction::Mute | ChatAction::MuteUntil(_) | ChatAction::Unmute => {
                        self.restore_chat_mute(&chat_jid);
                    }
                    ChatAction::Pin | ChatAction::Unpin => {
                        self.restore_chat_flag(&chat_jid, ChatFlag::Pinned);
                    }
                    ChatAction::Lock | ChatAction::Unlock => {
                        self.restore_chat_flag(&chat_jid, ChatFlag::Locked);
                    }
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::ChannelReactionSet { jid, server_id, emoji } => {
                let standing = queue_adopt(
                    &mut self.pending_channel_reactions,
                    &(jid.clone(), server_id),
                    &emoji,
                );
                let painted = standing.unwrap_or(emoji);
                let keys: Vec<(String, String)> = self
                    .message_meta
                    .iter()
                    .filter(|((chat_jid, _), meta)| {
                        chat_jid == &jid && meta.server_id == Some(server_id)
                    })
                    .map(|(key, _)| key.clone())
                    .collect();
                for key in &keys {
                    if let Some(meta) = self.message_meta.get_mut(key) {
                        meta.my_reaction = (!painted.is_empty()).then(|| painted.clone());
                    }
                    if let Some(message) = self.messages.get_mut(key) {
                        message.my_reaction = (!painted.is_empty()).then(|| painted.clone());
                    }
                }
                if let Some(snapshot) = self.channel_snapshot(&jid) {
                    self.pending.push(PortEvent::ChannelUpdated(snapshot));
                }
            }
            WireEvent::ChannelReactionFailed { jid, server_id, message } => {
                if let Some((previous, tally)) =
                    queue_fail(&mut self.pending_channel_reactions, &(jid.clone(), server_id))
                {
                    let keys: Vec<(String, String)> = self
                        .message_meta
                        .iter()
                        .filter(|((chat_jid, _), meta)| {
                            chat_jid == &jid && meta.server_id == Some(server_id)
                        })
                        .map(|(key, _)| key.clone())
                        .collect();
                    for key in &keys {
                        if let Some(meta) = self.message_meta.get_mut(key) {
                            meta.my_reaction = previous.clone();
                            meta.reactions = tally.clone();
                        }
                        if let Some(message) = self.messages.get_mut(key) {
                            message.my_reaction = previous.clone();
                            message.reactions = tally.clone();
                        }
                    }
                    if let Some(snapshot) = self.channel_snapshot(&jid) {
                        self.pending.push(PortEvent::ChannelUpdated(snapshot));
                    }
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::ChannelFollowerMuteSet { jid, muted } => {
                let standing = queue_adopt(&mut self.pending_follower_mutes, &jid, &muted);
                if let Some(entry) = self.channels.get_mut(&jid) {
                    entry.channel.follower_muted = standing.unwrap_or(muted);
                }
                if let Some(snapshot) = self.channel_snapshot(&jid) {
                    self.pending.push(PortEvent::ChannelUpdated(snapshot));
                }
            }
            WireEvent::ChannelFollowerMuteFailed { jid, message } => {
                if let Some(previous) = queue_fail(&mut self.pending_follower_mutes, &jid) {
                    if let Some(entry) = self.channels.get_mut(&jid) {
                        entry.channel.follower_muted = previous;
                    }
                    if let Some(snapshot) = self.channel_snapshot(&jid) {
                        self.pending.push(PortEvent::ChannelUpdated(snapshot));
                    }
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::ChannelMuteFailed { jid, message } => {
                if let Some(previous) = queue_fail(&mut self.pending_channel_mutes, &jid) {
                    if let Some(entry) = self.channels.get_mut(&jid) {
                        entry.channel.muted = previous;
                    }
                }
                self.last_error = Some(message.clone());
                if let Some(snapshot) = self.channel_snapshot(&jid) {
                    self.pending.push(PortEvent::ChannelUpdated(snapshot));
                }
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::StickerFavoriteChanged { filehash, favorite } => {
                if favorite {
                    self.synced_sticker_favorites.insert(filehash);
                } else {
                    self.synced_sticker_favorites.remove(&filehash);
                }
                self.persist_account_sets();
                self.pending.push(PortEvent::StickerFavoritesChanged);
            }
            WireEvent::TypingReceived { chat_jid, typing } => {
                if let Some(entry) = self.chats.get_mut(&chat_jid) {
                    entry.typing = typing;
                    entry.typing_until = typing
                        .then(|| std::time::Instant::now() + std::time::Duration::from_secs(6));
                    entry.refresh_subtitle();
                }
                // The shell paints from its own model: the
                // mark only shows once the upsert carries
                // it there, the door every other chat fact
                // takes.
                self.push_chat_upsert(&chat_jid);
            }
            WireEvent::PresenceReceived { chat_jid, online, last_seen } => {
                if let Some(entry) = self.chats.get_mut(&chat_jid) {
                    entry.presence = if online {
                        "online".to_owned()
                    } else if let Some(at) = last_seen {
                        format!("last seen at {}", format_clock(minutes(at)))
                    } else {
                        String::new()
                    };
                    entry.refresh_subtitle();
                }
                self.push_chat_upsert(&chat_jid);
            }
            WireEvent::StatusReceived { status } => self.upsert_status(*status),
            WireEvent::StatusPosted { text, message_id } => {
                // The post joins My status under its
                // protocol id with the stage background the
                // composer picked; its audience is recorded
                // for its revoke. The matching echo, when
                // it lands, replaces this entry by id.
                self.status_post_audiences
                    .insert(message_id.clone(), self.last_status_audience.clone());
                let id = self.ids().status(&message_id);
                let status = StatusUpdate {
                    id,
                    author: "You".to_owned(),
                    author_address: self.own_jid.clone(),
                    kind: StatusKind::Text {
                        background_argb: Some(self.pending_status_bg_argb),
                        font: 0,
                    },
                    caption: text,
                    media_bytes: None,
                    thumbnail: None,
                    media_fetch: StatusMediaFetch::Ready,
                    video_source: None,
                    reactions: Vec::new(),
                    viewers: Vec::new(),
                    posted_at: minutes(now_unix_seconds()),
                    seen: true,
                    author_muted: false,
                    own: true,
                    my_reaction: None,
                };
                self.own_statuses.insert(
                    message_id,
                    StatusEntry {
                        status: status.clone(),
                        author_jid: self.own_jid.clone(),
                        photo_ref: None,
                        video_ref: None,
                        reaction_actors: BTreeMap::new(),
                    },
                );
                self.pending.push(PortEvent::StatusPosted(status));
            }
            WireEvent::StatusMediaPosted { status } => {
                // The post joins My status carrying the
                // bytes just posted, the only copy the
                // session view can show until redelivery
                // brings references.
                self.status_post_audiences
                    .insert(status.id.clone(), self.last_status_audience.clone());
                let local_bytes = self
                    .pending_status_media
                    .take()
                    .map(|staged| -> PhotoBytes { std::sync::Arc::from(staged.data.as_slice()) });
                let wire_id = status.id.clone();
                self.upsert_status(*status);
                if let Some(entry) = self.own_statuses.get_mut(&wire_id) {
                    if entry.status.media_bytes.is_none() {
                        if matches!(entry.status.kind, StatusKind::Video { .. }) {
                            entry.status.video_source =
                                local_bytes.clone().map(StatusVideoSource::Bytes);
                        }
                        entry.status.media_bytes = local_bytes;
                        entry.status.media_fetch = StatusMediaFetch::Ready;
                    }
                    let snapshot = entry.status.clone();
                    self.pending.push(PortEvent::StatusPosted(snapshot));
                }
            }
            WireEvent::StatusPostFailed { message } => {
                // The staged media stays with the shell's
                // composer for a retry; only the in-flight
                // copy here is dropped.
                self.pending_status_media = None;
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::StatusPostFailed(message));
            }
            WireEvent::StatusDeleted { message_id } => {
                self.statuses.remove(&message_id);
                self.status_post_audiences.remove(&message_id);
                if self.own_statuses.remove(&message_id).is_some() {
                    let id = self.ids().status(&message_id);
                    self.pending.push(PortEvent::OwnStatusDeleted(id));
                }
            }
            WireEvent::StatusDeleteFailed { message_id, message } => {
                let id = self.ids().status(&message_id);
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::StatusDeleteFailed { status_id: id, message });
            }
            WireEvent::StatusMuteChanged { author_jid, muted } => {
                if muted {
                    self.muted_status_authors.insert(author_jid.clone());
                } else {
                    self.muted_status_authors.remove(&author_jid);
                }
                for entry in self.statuses.values_mut() {
                    if entry.author_jid == author_jid {
                        entry.status.author_muted = muted;
                    }
                }
                self.pending
                    .push(PortEvent::StatusAuthorMuteChanged { author_address: author_jid, muted });
            }
            WireEvent::SavedContacts { contacts } => {
                // Replaced whole, the report's contract:
                // canonical keys plus every other form
                // naming its person.
                self.saved_contacts.clear();
                self.contact_alt_forms.clear();
                for contact in contacts {
                    for alt in &contact.alt_jids {
                        self.contact_alt_forms.insert(alt.clone(), contact.jid.clone());
                    }
                    self.learn_name(&contact.jid, &contact.name);
                    self.saved_contacts.insert(contact.jid, contact.name);
                }
                self.pending.push(PortEvent::StatusAudienceChanged);
            }
            WireEvent::ChannelsListed { channels } => {
                for channel in channels {
                    self.upsert_channel(channel);
                }
            }
            WireEvent::ChannelFollowed { channel } => {
                self.pending_channel_follows.remove(&channel.jid);
                self.upsert_channel(channel);
            }
            WireEvent::ChannelCreated { channel } => {
                let jid = channel.jid.clone();
                self.upsert_channel(channel);
                self.settle_channel(ChannelActionKind::Create, Some(&jid), true, None);
            }
            WireEvent::ChannelCreateFailed { message } => {
                self.last_error = Some(message.clone());
                self.settle_channel(ChannelActionKind::Create, None, false, Some(message));
            }
            WireEvent::ChannelInfoUpdated { channel } => {
                let jid = channel.jid.clone();
                self.upsert_channel(channel);
                // Only a dispatched edit settles; an info
                // refresh answering the same event shape
                // must not release a form guard it does not
                // own.
                if self.pending_channel_actions.iter().any(|pending| {
                    pending.kind == ChannelActionKind::UpdateInfo
                        && pending.channel_jid.as_deref() == Some(jid.as_str())
                }) {
                    self.settle_channel(ChannelActionKind::UpdateInfo, Some(&jid), true, None);
                }
            }
            WireEvent::ChannelInfoUpdateFailed { jid, message } => {
                self.last_error = Some(message.clone());
                self.settle_channel(
                    ChannelActionKind::UpdateInfo,
                    Some(&jid),
                    false,
                    Some(message),
                );
            }
            WireEvent::ChannelInfoFetched { info } => {
                // The payload tail files beside the
                // metadata, the egui `channel_infos` map:
                // dropping it left the info page's admin
                // count and follower sample permanently
                // unknown while the fetch kept answering.
                let jid = info.channel.jid.clone();
                self.upsert_channel(info.channel);
                if let Some(entry) = self.channels.get_mut(&jid) {
                    entry.info = Some(ChannelInfo {
                        admin_count: info.admin_count,
                        follower_names: info.follower_names,
                    });
                }
            }
            WireEvent::ChannelUnfollowed { jid } => {
                // The row stands as a guest so it can be
                // followed again from the same surface;
                // removing it would strand the refollow.
                self.pending_channel_follows.remove(&jid);
                if let Some(entry) = self.channels.get_mut(&jid) {
                    entry.channel.following = false;
                    entry.channel.role = ChannelRole::Guest;
                    if let Some(snapshot) = self.channel_snapshot(&jid) {
                        self.pending.push(PortEvent::ChannelUpdated(snapshot));
                    }
                }
            }
            WireEvent::ChannelFollowFailed { jid, message }
            | WireEvent::ChannelUnfollowFailed { jid, message } => {
                if let Some(previous) = self.pending_channel_follows.remove(&jid) {
                    if let Some(entry) = self.channels.get_mut(&jid) {
                        entry.channel.following = previous;
                        if !entry.channel.role.can_post() {
                            entry.channel.role =
                                if previous { ChannelRole::Follower } else { ChannelRole::Guest };
                        }
                        if let Some(snapshot) = self.channel_snapshot(&jid) {
                            self.pending.push(PortEvent::ChannelUpdated(snapshot));
                        }
                    }
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::ChannelMuteSet { jid, muted } => {
                let standing = queue_adopt(&mut self.pending_channel_mutes, &jid, &muted);
                if let Some(entry) = self.channels.get_mut(&jid) {
                    entry.channel.muted = standing.unwrap_or(muted);
                    let snapshot = self.channel_snapshot(&jid);
                    if let Some(snapshot) = snapshot {
                        self.pending.push(PortEvent::ChannelUpdated(snapshot));
                    }
                }
            }
            WireEvent::ChannelAdminDemoted { jid, .. } => {
                if let Some(snapshot) = self.channel_snapshot(&jid) {
                    self.pending.push(PortEvent::ChannelUpdated(snapshot));
                }
                // The admin count moved: refetch the info
                // record so the page reads the server's
                // count, the egui demote rule.
                let _ = self.send(WireCommand::FetchChannelInfo { jid });
            }
            WireEvent::ChannelOwnershipTransferred { jid, .. } => {
                // The previous owner stays on as an admin.
                if let Some(entry) = self.channels.get_mut(&jid) {
                    entry.channel.role = ChannelRole::Admin;
                    entry.channel.following = true;
                }
                if let Some(snapshot) = self.channel_snapshot(&jid) {
                    self.pending.push(PortEvent::ChannelUpdated(snapshot));
                }
                // The roles moved: refetch the info record
                // so the page confirms the server's view,
                // the egui transfer rule.
                let _ = self.send(WireCommand::FetchChannelInfo { jid });
            }
            WireEvent::ChannelPictureChanged { jid } => {
                // Reconcile through the avatar funnel, like
                // a group's: drop the roster row's cached
                // picture so the next shown-row fetch asks
                // the server, never painting the picked
                // bytes as server state.
                if let Some(entry) = self.chats.get_mut(&jid) {
                    entry.chat.photo = None;
                    entry.avatar_asked = false;
                    entry.avatar_missing = false;
                }
                if let Some(snapshot) = self.channel_snapshot(&jid) {
                    self.pending.push(PortEvent::ChannelUpdated(snapshot));
                }
                self.settle_channel(ChannelActionKind::SetPicture, Some(&jid), true, None);
            }
            WireEvent::ChannelPollCreated { jid } => {
                // No local echo exists for a channel poll:
                // pull the newest page so it lands from the
                // backend's own record.
                self.fetch_channel_page(&jid);
                self.settle_channel(ChannelActionKind::CreatePoll, Some(&jid), true, None);
            }
            WireEvent::ChannelPollFailed { jid, message } => {
                self.last_error = Some(message.clone());
                self.settle_channel(
                    ChannelActionKind::CreatePoll,
                    Some(&jid),
                    false,
                    Some(message),
                );
            }
            WireEvent::ChannelUpdateEdited { jid, .. } => {
                self.fetch_channel_page(&jid);
                self.settle_channel(ChannelActionKind::EditPost, Some(&jid), true, None);
            }
            WireEvent::ChannelUpdateEditFailed { jid, message, .. } => {
                self.last_error = Some(message.clone());
                let removed = self.settle_channel(
                    ChannelActionKind::EditPost,
                    Some(&jid),
                    false,
                    Some(message),
                );
                // The edit never reached the server: the
                // update keeps its previous body.
                if let Some((key, body)) = removed.and_then(|pending| pending.edit_snapshot) {
                    if let Some(message) = self.messages.get_mut(&key) {
                        message.body = body;
                    }
                    if let Some(snapshot) = self.channel_snapshot(&jid) {
                        self.pending.push(PortEvent::ChannelUpdated(snapshot));
                    }
                }
            }
            WireEvent::SpamReported { chat_jid } => {
                let chat_id = self.ids().chat(&chat_jid);
                self.pending.push(PortEvent::ChatReported { chat_id });
            }
            WireEvent::SpamReportFailed { message } => {
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::GroupPictureChanged { chat_jid } => {
                // Our own picture write landed: drop the
                // cached picture so the avatar funnel
                // refetches the server's state. No success
                // notice, the picture itself shows it.
                if let Some(entry) = self.chats.get_mut(&chat_jid) {
                    entry.chat.photo = None;
                    entry.avatar_asked = false;
                    entry.avatar_missing = false;
                }
                self.push_chat_upsert(&chat_jid);
            }
            WireEvent::GroupPictureFailed { message, .. } => {
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::ChannelUpdateRevoked { jid, message_id } => {
                // Forget the receipt history without
                // condition, the delete-for-me rule: a
                // receipt filed before the post ever
                // upserted stands in the log with no
                // mirror message beside it, and a revoke
                // that only forgot beside a removed
                // message would leave that orphan history
                // for a later post reusing the wire id to
                // inherit. The id derives through the
                // same interning the receipt filed under.
                let id = self.ids().message(&jid, &message_id);
                crate::msginfo::forget_receipt(
                    &mut self.receipt_log,
                    &mut self.receipt_log_order,
                    id,
                );
                let key = (jid.clone(), message_id);
                let removed = self.messages.remove(&key);
                self.message_meta.remove(&key);
                if let Some(message) = removed {
                    self.pending.push(PortEvent::MessageDeleted {
                        chat_id: message.chat_id,
                        message_id: message.id,
                    });
                }
                if let Some(snapshot) = self.channel_snapshot(&jid) {
                    self.pending.push(PortEvent::ChannelUpdated(snapshot));
                }
            }
            WireEvent::ChannelPollVoted { jid, server_id } => {
                self.pending_channel_votes.remove(&(jid, server_id));
            }
            WireEvent::ChannelPollVoteFailed { jid, server_id, message } => {
                if let Some(previous) = self.pending_channel_votes.remove(&(jid.clone(), server_id))
                {
                    let mut restored = Vec::new();
                    for ((chat_jid, message_id), meta) in self.message_meta.iter_mut() {
                        if chat_jid == &jid && meta.server_id == Some(server_id) {
                            meta.poll = Some(previous.clone());
                            restored.push((chat_jid.clone(), message_id.clone()));
                        }
                    }
                    for key in restored {
                        self.sync_message_poll(&key);
                        self.push_message_changed(&key.0, &key.1);
                    }
                    if let Some(snapshot) = self.channel_snapshot(&jid) {
                        self.pending.push(PortEvent::ChannelUpdated(snapshot));
                    }
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::ChannelPictureFailed { jid, message } => {
                self.last_error = Some(message.clone());
                self.settle_channel(
                    ChannelActionKind::SetPicture,
                    Some(&jid),
                    false,
                    Some(message),
                );
            }
            WireEvent::ChannelAdminDemoteFailed { message, .. }
            | WireEvent::ChannelOwnershipTransferFailed { message, .. }
            | WireEvent::ChannelUpdateRevokeFailed { message, .. } => {
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::ParticipatingCommunities { communities } => {
                // The server's set replaces the locally
                // derived one wholesale, the egui rule: a
                // community the fetch did not report is not
                // offered, however the roster tags read.
                let reported: HashSet<String> =
                    communities.iter().map(|community| community.jid.clone()).collect();
                self.communities.retain(|jid, _| reported.contains(jid));
                for community in communities {
                    self.upsert_community(community);
                }
            }
            WireEvent::CommunityCreated { jid, name } => {
                let description = self.pending_community_create.take().flatten();
                self.upsert_community(CommunityOverview {
                    jid: jid.clone(),
                    name: Some(name),
                    description,
                    participant_count: None,
                });
                // The creator admins the new community; the
                // parent member answer confirms it when the
                // home first asks.
                self.group_own_admin.insert(jid.clone(), true);
                self.settle_community(CommunityActionKind::Create, Some(&jid), true, None);
            }
            WireEvent::CommunityGroupsLinked { community_jid, linked, failed } => {
                for group_jid in &linked {
                    if let Some(entry) = self.chats.get_mut(group_jid) {
                        entry.parent_jid = Some(community_jid.clone());
                    }
                }
                if let Some(snapshot) = self.community_snapshot(&community_jid) {
                    self.pending.push(PortEvent::CommunityUpdated(snapshot));
                }
                let (success, message) = if failed.is_empty() {
                    (true, None)
                } else {
                    (
                        false,
                        Some(format!("The server refused {} of the group links.", failed.len())),
                    )
                };
                self.settle_community(
                    CommunityActionKind::LinkGroup,
                    Some(&community_jid),
                    success,
                    message,
                );
            }
            WireEvent::CommunityGroupsUnlinked { community_jid, unlinked, failed } => {
                for group_jid in &unlinked {
                    if let Some(entry) = self.chats.get_mut(group_jid) {
                        entry.parent_jid = None;
                    }
                }
                if let Some(snapshot) = self.community_snapshot(&community_jid) {
                    self.pending.push(PortEvent::CommunityUpdated(snapshot));
                }
                let (success, message) = if failed.is_empty() {
                    (true, None)
                } else {
                    (
                        false,
                        Some(format!("The server refused {} of the group unlinks.", failed.len())),
                    )
                };
                self.settle_community(
                    CommunityActionKind::UnlinkGroup,
                    Some(&community_jid),
                    success,
                    message,
                );
            }
            WireEvent::CommunitySubgroupCreated { community_jid, group } => {
                // The cached subgroup list predates the
                // creation: file the new group into it, the
                // egui rule, so the home renders it beside
                // the reported subgroups.
                if let Some(subgroups) = self.community_subgroups.get_mut(&community_jid) {
                    if !subgroups.iter().any(|subgroup| subgroup.jid == group.jid) {
                        subgroups.push(CommunitySubgroupInfo {
                            jid: group.jid.clone(),
                            subject: group.title.clone(),
                            participant_count: None,
                            is_default_sub_group: false,
                            is_general_chat: false,
                            is_hidden_group: false,
                        });
                    }
                }
                self.upsert_chat(group);
                if let Some(snapshot) = self.community_snapshot(&community_jid) {
                    self.pending.push(PortEvent::CommunityUpdated(snapshot));
                }
                self.settle_community(
                    CommunityActionKind::CreateSubgroup,
                    Some(&community_jid),
                    true,
                    None,
                );
            }
            WireEvent::CommunitySubgroupJoined { community_jid, group } => {
                let group_id = self.ids().chat(&group.jid);
                self.upsert_chat(group);
                if let Some(snapshot) = self.community_snapshot(&community_jid) {
                    self.pending.push(PortEvent::CommunityUpdated(snapshot));
                }
                self.settle_community(
                    CommunityActionKind::JoinGroup(group_id),
                    Some(&community_jid),
                    true,
                    None,
                );
            }
            WireEvent::CommunitySubgroupJoinApprovalRequired { community_jid, subgroup_jid } => {
                let group_id = self.ids().chat(&subgroup_jid);
                let title = self
                    .community_subgroups
                    .get(&community_jid)
                    .and_then(|subgroups| {
                        subgroups.iter().find(|subgroup| subgroup.jid == subgroup_jid)
                    })
                    .map_or_else(|| "the group".to_owned(), |subgroup| subgroup.subject.clone());
                self.settle_community(
                    CommunityActionKind::JoinGroup(group_id),
                    Some(&community_jid),
                    true,
                    Some(format!("Your request to join {title} is pending approval.")),
                );
            }
            WireEvent::CommunityParticipantsRemoved { community_jid, participants } => {
                if let Some(members) = self.community_members.get_mut(&community_jid) {
                    members.retain(|member| !participants.contains(&member.address));
                }
                if let Some(members) = self.group_members.get_mut(&community_jid) {
                    members.retain(|member| !participants.contains(&member.address));
                }
                if let Some(snapshot) = self.community_snapshot(&community_jid) {
                    self.pending.push(PortEvent::CommunityUpdated(snapshot));
                }
                self.settle_community(
                    CommunityActionKind::RemoveMember,
                    Some(&community_jid),
                    true,
                    None,
                );
            }
            WireEvent::CommunityDeactivated { community_jid } => {
                // Subgroups survive as ordinary groups; the
                // parent chat drops locally, the egui
                // deactivation rule.
                for entry in self.chats.values_mut() {
                    if entry.parent_jid.as_deref() == Some(community_jid.as_str()) {
                        entry.parent_jid = None;
                    }
                }
                let community_id = self.community_id(&community_jid);
                self.communities.remove(&community_jid);
                self.community_subgroups.remove(&community_jid);
                self.community_members.remove(&community_jid);
                self.community_details_requested.remove(&community_jid);
                if self.chats.remove(&community_jid).is_some() {
                    let chat_id = self.ids().chat(&community_jid);
                    self.pending.push(PortEvent::ChatDeleted(chat_id));
                }
                // The community no longer stands, so the
                // settlement names the id captured before
                // removal; the shell closes its home off it.
                self.pending_community_actions.retain(|pending| {
                    !(pending.kind == CommunityActionKind::Deactivate
                        && pending.community_jid.as_deref() == Some(community_jid.as_str()))
                });
                self.pending.push(PortEvent::CommunityActionSettled {
                    community_id,
                    action: CommunityActionKind::Deactivate,
                    success: true,
                    message: None,
                });
            }
            WireEvent::CommunitySubgroups { community_jid, subgroups } => {
                for subgroup in &subgroups {
                    if let Some(entry) = self.chats.get_mut(&subgroup.jid) {
                        if subgroup.jid != community_jid {
                            entry.parent_jid = Some(community_jid.clone());
                        }
                    }
                }
                self.community_subgroups.insert(community_jid.clone(), subgroups);
                if let Some(snapshot) = self.community_snapshot(&community_jid) {
                    self.pending.push(PortEvent::CommunityUpdated(snapshot));
                }
            }
            WireEvent::CommunityLinkedParticipants { community_jid, members } => {
                for (jid, name, _admin, _label) in &members {
                    self.learn_name(jid, name);
                }
                self.community_members.insert(community_jid.clone(), member_rows(members));
                if let Some(snapshot) = self.community_snapshot(&community_jid) {
                    self.pending.push(PortEvent::CommunityUpdated(snapshot));
                }
            }
            WireEvent::CommunityQueryFailed { community_jid, message } => {
                // A failed query releases its latch, so
                // reopening asks again instead of waiting
                // out the session; the failure speaks like a
                // backend error, the egui rule.
                if let Some(jid) = &community_jid {
                    self.community_details_requested.remove(jid);
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::GroupMembers { chat_jid, members, own_admin, own_label } => {
                for (jid, name, _admin, _label) in &members {
                    self.learn_name(jid, name);
                }
                self.group_members.insert(chat_jid.clone(), member_rows(members));
                self.group_own_admin.insert(chat_jid.clone(), own_admin);
                self.group_own_label.insert(chat_jid.clone(), own_label);
                // A participant write settles on the
                // refreshed list, the egui op's second
                // leg; the refusal half, if any, speaks
                // through `ParticipantsRefused`.
                for kind in [
                    GroupActionKind::AddParticipants,
                    GroupActionKind::RemoveMember,
                    GroupActionKind::MemberAdmin,
                ] {
                    if self.pending_group_actions.iter().any(|pending| {
                        pending.kind == kind
                            && pending.chat_jid.as_deref() == Some(chat_jid.as_str())
                    }) {
                        self.settle_group(kind, Some(&chat_jid), true, None);
                    }
                }
                // Repaint signal for the dock reading the
                // refreshed record.
                self.push_chat_upsert(&chat_jid);
                if let Some(snapshot) = self.community_snapshot(&chat_jid) {
                    self.pending.push(PortEvent::CommunityUpdated(snapshot));
                }
                // A member-admin change settles on the
                // refreshed parent list, the egui op's
                // second leg.
                if self.pending_community_actions.iter().any(|pending| {
                    pending.kind == CommunityActionKind::MemberAdmin
                        && pending.community_jid.as_deref() == Some(chat_jid.as_str())
                }) {
                    self.settle_community(
                        CommunityActionKind::MemberAdmin,
                        Some(&chat_jid),
                        true,
                        None,
                    );
                }
            }
            WireEvent::GroupInviteLink { chat_jid, link } => {
                // An ordinary group's link files on the
                // group record and settles its fetch; a
                // community parent's rides the community
                // snapshot below.
                if !self.communities.contains_key(&chat_jid) {
                    self.group_invite_links.insert(chat_jid.clone(), link.clone());
                    for kind in [GroupActionKind::FetchInvite, GroupActionKind::ResetInvite] {
                        if self.pending_group_actions.iter().any(|pending| {
                            pending.kind == kind
                                && pending.chat_jid.as_deref() == Some(chat_jid.as_str())
                        }) {
                            self.settle_group(kind, Some(&chat_jid), true, None);
                        }
                    }
                }
                if let Some(community) = self.communities.get_mut(&chat_jid) {
                    community.invite_link = Some(link);
                    if let Some(snapshot) = self.community_snapshot(&chat_jid) {
                        self.pending.push(PortEvent::CommunityUpdated(snapshot));
                    }
                    for kind in [CommunityActionKind::FetchInvite, CommunityActionKind::ResetInvite]
                    {
                        if self.pending_community_actions.iter().any(|pending| {
                            pending.kind == kind
                                && pending.community_jid.as_deref() == Some(chat_jid.as_str())
                        }) {
                            self.settle_community(kind, Some(&chat_jid), true, None);
                        }
                    }
                }
            }
            WireEvent::GroupInfoSaved { chat_jid } => {
                // The save landed: apply its subject and
                // description only now, the egui rule.
                let info = self
                    .pending_group_actions
                    .iter()
                    .find(|pending| {
                        pending.kind == GroupActionKind::UpdateInfo
                            && pending.chat_jid.as_deref() == Some(chat_jid.as_str())
                    })
                    .and_then(|pending| pending.info.clone());
                if let Some((subject, description)) = info {
                    if let Some(subject) = subject {
                        if let Some(entry) = self.chats.get_mut(&chat_jid) {
                            entry.chat.name = subject;
                        }
                    }
                    if let Some(description) = description {
                        self.group_descriptions.insert(chat_jid.clone(), description);
                    }
                    self.push_chat_upsert(&chat_jid);
                }
                self.settle_group(GroupActionKind::UpdateInfo, Some(&chat_jid), true, None);
            }
            WireEvent::GroupInfoFailed { chat_jid, message } => {
                self.last_error = Some(message.clone());
                self.settle_group(
                    GroupActionKind::UpdateInfo,
                    Some(&chat_jid),
                    false,
                    Some(message),
                );
            }
            WireEvent::GroupApprovalState { chat_jid, enabled } => {
                self.group_permissions.entry(chat_jid.clone()).or_default().approval =
                    Some(enabled);
                if self.pending_group_actions.iter().any(|pending| {
                    pending.kind == GroupActionKind::SetApproval
                        && pending.chat_jid.as_deref() == Some(chat_jid.as_str())
                }) {
                    self.settle_group(GroupActionKind::SetApproval, Some(&chat_jid), true, None);
                }
            }
            WireEvent::GroupModesState { chat_jid, announce, locked } => {
                let permissions = self.group_permissions.entry(chat_jid.clone()).or_default();
                permissions.announce = Some(announce);
                permissions.locked = Some(locked);
                for kind in [GroupActionKind::SetAnnounce, GroupActionKind::SetLocked] {
                    if self.pending_group_actions.iter().any(|pending| {
                        pending.kind == kind
                            && pending.chat_jid.as_deref() == Some(chat_jid.as_str())
                    }) {
                        self.settle_group(kind, Some(&chat_jid), true, None);
                    }
                }
            }
            WireEvent::GroupPermissionsState {
                chat_jid,
                member_add_admins_only,
                member_link_admins_only,
                no_frequently_forwarded,
                allow_admin_reports,
                limit_sharing,
            } => {
                let permissions = self.group_permissions.entry(chat_jid.clone()).or_default();
                permissions.member_add_admins_only = Some(member_add_admins_only);
                permissions.member_link_admins_only = Some(member_link_admins_only);
                permissions.no_frequently_forwarded = Some(no_frequently_forwarded);
                permissions.allow_admin_reports = Some(allow_admin_reports);
                permissions.limit_sharing = Some(limit_sharing);
                if self.pending_group_actions.iter().any(|pending| {
                    pending.kind == GroupActionKind::SetPermission
                        && pending.chat_jid.as_deref() == Some(chat_jid.as_str())
                }) {
                    self.settle_group(GroupActionKind::SetPermission, Some(&chat_jid), true, None);
                }
            }
            WireEvent::GroupInviteInfo {
                link,
                group_jid,
                title,
                member_count,
                description,
                creator_jid,
            } => {
                // Only the outstanding preview fetch moves
                // the dialog; a stale answer is dropped.
                if self.pending_invite_preview.as_deref() == Some(link.as_str()) {
                    self.pending_invite_preview = None;
                    let creator_label = creator_jid
                        .as_deref()
                        .and_then(|jid| self.chats.get(jid))
                        .map(|entry| entry.chat.name.clone())
                        .filter(|name| !name.is_empty());
                    let community = self.communities.contains_key(&group_jid)
                        || self.chats.get(&group_jid).is_some_and(|entry| entry.is_parent);
                    self.pending.push(PortEvent::InvitePreviewReady(InvitePreview {
                        link,
                        title,
                        member_count,
                        description,
                        creator_label,
                        community,
                    }));
                }
            }
            WireEvent::GroupInviteInfoFailed { link, message } => {
                if self.pending_invite_preview.as_deref() == Some(link.as_str()) {
                    self.pending_invite_preview = None;
                    self.pending.push(PortEvent::CommunityActionSettled {
                        community_id: None,
                        action: CommunityActionKind::PreviewInvite,
                        success: false,
                        message: Some(message),
                    });
                }
            }
            WireEvent::JoinRequestPending => {
                // An approval-gated join by link: no roster
                // row appears, the request stands pending.
                self.settle_community(
                    CommunityActionKind::JoinByLink,
                    None,
                    true,
                    Some("Your request to join is pending approval.".to_owned()),
                );
            }
            WireEvent::JoinRequests { chat_jid, requests } => {
                let rows = requests
                    .into_iter()
                    .map(|(address, name)| {
                        let roster = self.chats.get(&address).map(|entry| entry.chat.name.as_str());
                        GroupJoinRequest { label: person_label(roster, &name, &address), address }
                    })
                    .collect();
                self.group_join_requests.insert(chat_jid.clone(), rows);
                let reviewed = self.pending_group_actions.iter().any(|pending| {
                    pending.kind == GroupActionKind::ReviewJoinRequest
                        && pending.chat_jid.as_deref() == Some(chat_jid.as_str())
                });
                for kind in [GroupActionKind::FetchJoinRequests, GroupActionKind::ReviewJoinRequest]
                {
                    if self.pending_group_actions.iter().any(|pending| {
                        pending.kind == kind
                            && pending.chat_jid.as_deref() == Some(chat_jid.as_str())
                    }) {
                        self.settle_group(kind, Some(&chat_jid), true, None);
                    }
                }
                if reviewed {
                    // An approval joins the member list;
                    // refresh it off the review's own
                    // answer, never racing the write.
                    let _ =
                        self.send(WireCommand::FetchGroupMembers { chat_jid: chat_jid.clone() });
                }
                self.push_chat_upsert(&chat_jid);
            }
            WireEvent::GroupHistoryReported { chat_jid, added, refused, report } => {
                // The outcome speaks in parts, each only
                // what the backend reported, the egui
                // wording; the retryable failure stands
                // on the record for the settings page.
                let mut parts: Vec<String> = Vec::new();
                if !added.is_empty() {
                    parts.push(format!("Added {} member(s).", added.len()));
                }
                for (address, reason) in &refused {
                    let roster = self.chats.get(address).map(|entry| entry.chat.name.as_str());
                    parts.push(format!(
                        "{} could not be added: {reason}.",
                        person_label(roster, "", address)
                    ));
                }
                let mut success = true;
                match &report {
                    HistoryShareReport::Shared { messages } => {
                        parts.push(format!("Shared {messages} recent messages with them."));
                        self.group_history_retry.remove(&chat_jid);
                    }
                    HistoryShareReport::NotRequested => {}
                    HistoryShareReport::Skipped { reason } => {
                        parts.push(format!("No history was shared: {reason}."));
                    }
                    HistoryShareReport::Failed { error, retryable } => {
                        success = false;
                        parts.push(error.clone());
                        if *retryable {
                            self.group_history_retry.insert(chat_jid.clone());
                        } else {
                            self.group_history_retry.remove(&chat_jid);
                        }
                    }
                }
                let kind = if self.pending_group_actions.iter().any(|pending| {
                    pending.kind == GroupActionKind::RetryHistory
                        && pending.chat_jid.as_deref() == Some(chat_jid.as_str())
                }) {
                    GroupActionKind::RetryHistory
                } else {
                    GroupActionKind::AddWithHistory
                };
                self.settle_group(
                    kind,
                    Some(&chat_jid),
                    success,
                    (!parts.is_empty()).then(|| parts.join(" ")),
                );
                self.push_chat_upsert(&chat_jid);
            }
            WireEvent::MemberLabelSet { chat_jid, label } => {
                let standing = (!label.is_empty()).then_some(label);
                self.group_own_label.insert(chat_jid.clone(), standing.clone());
                let own = self.own_addresses();
                if let Some(rows) = self.group_members.get_mut(&chat_jid) {
                    for row in rows.iter_mut() {
                        if own.iter().any(|address| {
                            address == &row.address
                                || address.split(['@', ':']).next()
                                    == row.address.split(['@', ':']).next()
                        }) {
                            row.member_label = standing.clone();
                        }
                    }
                }
                self.settle_group(GroupActionKind::SetMemberLabel, Some(&chat_jid), true, None);
                self.push_chat_upsert(&chat_jid);
            }
            WireEvent::MemberLabelFailed { chat_jid, message } => {
                self.last_error = Some(message.clone());
                self.settle_group(
                    GroupActionKind::SetMemberLabel,
                    Some(&chat_jid),
                    false,
                    Some(message),
                );
            }
            WireEvent::MemberLabelChanged { chat_jid, member_jid, label } => {
                if let Some(rows) = self.group_members.get_mut(&chat_jid) {
                    if let Some(row) = rows.iter_mut().find(|row| row.address == member_jid) {
                        row.member_label = label.clone();
                    }
                }
                if self.own_addresses().iter().any(|address| address == &member_jid) {
                    self.group_own_label.insert(chat_jid.clone(), label);
                }
                self.push_chat_upsert(&chat_jid);
            }
            WireEvent::MessageReportedToAdmins { chat_jid, .. } => {
                // The standing reported list predates the
                // new report; drop it so the admin page
                // refetches instead of painting stale.
                self.group_reported.remove(&chat_jid);
                self.settle_group(
                    GroupActionKind::ReportToAdmins,
                    Some(&chat_jid),
                    true,
                    Some("Reported to the group admins.".to_owned()),
                );
            }
            WireEvent::ReportToAdminsFailed { chat_jid, message, .. } => {
                self.last_error = Some(message.clone());
                self.settle_group(
                    GroupActionKind::ReportToAdmins,
                    Some(&chat_jid),
                    false,
                    Some(message),
                );
            }
            WireEvent::ReportedMessages { chat_jid, reports } => {
                let rows = reports
                    .into_iter()
                    .map(|entry| {
                        let reporters = entry
                            .reporters
                            .iter()
                            .map(|reporter| {
                                if reporter.contains('@') {
                                    let roster = self
                                        .chats
                                        .get(reporter)
                                        .map(|entry| entry.chat.name.as_str());
                                    person_label(roster, "", reporter)
                                } else {
                                    reporter.clone()
                                }
                            })
                            .collect();
                        let snippet = self
                            .messages
                            .get(&(chat_jid.clone(), entry.message_id.clone()))
                            .map(|message| {
                                let sender = match &message.sender {
                                    Sender::Me => "You".to_owned(),
                                    Sender::Other(name) => name.clone(),
                                };
                                (sender, message.body.clone())
                            });
                        GroupReportedMessage { snippet, reporters }
                    })
                    .collect();
                self.group_reported.insert(chat_jid.clone(), rows);
                self.group_reported_error.remove(&chat_jid);
                self.settle_group(GroupActionKind::FetchReported, Some(&chat_jid), true, None);
                self.push_chat_upsert(&chat_jid);
            }
            WireEvent::ReportedMessagesFailed { chat_jid, message } => {
                self.group_reported_error.insert(chat_jid.clone(), message.clone());
                self.settle_group(
                    GroupActionKind::FetchReported,
                    Some(&chat_jid),
                    false,
                    Some(message),
                );
                self.push_chat_upsert(&chat_jid);
            }
            WireEvent::ParticipantsRefused { chat_jid, op, refused } => {
                // The refused half speaks by name and reason;
                // the half that landed shows in the refreshed
                // member list, the egui rule.
                let verb = match op {
                    ParticipantOp::Add => "could not be added",
                    ParticipantOp::Remove => "could not be removed",
                    ParticipantOp::Promote => "could not be made admin",
                    ParticipantOp::Demote => "could not be removed as admin",
                };
                let lines: Vec<String> = refused
                    .iter()
                    .map(|(address, reason)| format!("{address} {verb}: {reason}"))
                    .collect();
                if !lines.is_empty() {
                    let message = lines.join(" ");
                    self.last_error = Some(message.clone());
                    self.pending.push(PortEvent::ActionFailed(message));
                }
                let _ = chat_jid;
            }
            WireEvent::CallHistoryRecord { record } => self.upsert_call(record),
            WireEvent::IncomingCall { call_id, chat_jid, video, group_jid } => {
                let facts = LiveCall {
                    call_id: Some(call_id.clone()),
                    chat_jid: chat_jid.clone(),
                    video,
                    outgoing: false,
                    link: false,
                    started_at: now_unix(),
                    connected: false,
                    declined: false,
                };
                if self.live_call.is_none() {
                    self.live_call = Some(facts);
                } else if self.waiting_call.is_none() {
                    // Another call holds the stage: this
                    // offer waits, first one only, the
                    // backend's ringing-slot rule.
                    self.waiting_call = Some(facts);
                }
                let chat_id = self.ids().chat(&chat_jid);
                self.pending.push(PortEvent::IncomingCall {
                    call_id,
                    chat_id,
                    video,
                    group: group_jid.is_some(),
                });
            }
            WireEvent::CallChanged { call_id, chat_jid, phase, seconds, reason } => {
                if phase == WireCallPhase::Ended {
                    self.call_au_resync.clear();
                }
                self.apply_call_changed(&call_id, &chat_jid, phase, seconds);
                let chat_id = (!chat_jid.is_empty()).then(|| self.ids().chat(&chat_jid));
                self.pending.push(PortEvent::CallPhaseChanged {
                    call_id,
                    chat_id,
                    phase: match phase {
                        WireCallPhase::Ringing => CallPhase::Ringing,
                        WireCallPhase::Connecting => CallPhase::Connecting,
                        WireCallPhase::Active => CallPhase::Active,
                        WireCallPhase::Ended => CallPhase::Ended,
                    },
                    seconds,
                    reason,
                });
            }
            WireEvent::CallMissed { call_id, chat_jid, at } => {
                // The missed signal carries no media kind; the
                // backend contract records these as voice calls,
                // and a later history record for the same call
                // replaces this entry whole.
                let known = self.chats.contains_key(&chat_jid);
                self.upsert_call(CallRecord {
                    id: 0,
                    call_id,
                    chat_jid: chat_jid.clone(),
                    video: false,
                    outgoing: false,
                    missed: true,
                    duration_secs: 0,
                    started_at: at,
                });
                // It never rang here, so the history list
                // was the only place it existed; name it
                // for the shell's notice, the egui rule.
                self.pending.push(PortEvent::CallMissed {
                    chat_id: known.then(|| self.ids().chat(&chat_jid)),
                });
            }
            WireEvent::CallEndedElsewhere { call_id, chat_jid, answered, at } => {
                self.apply_call_ended_elsewhere(&call_id, &chat_jid, at);
                let chat_id = self.ids().chat(&chat_jid);
                self.pending.push(PortEvent::CallEndedElsewhere { call_id, chat_id, answered });
            }
            WireEvent::CallParticipants { participants } => {
                let roster = participants
                    .into_iter()
                    .map(|participant| CallParticipant {
                        chat_id: self.call_chat_id(&participant.jid),
                        name: self.call_name(&participant.jid),
                        is_self: self.is_own_address(&participant.jid),
                        address: participant.jid,
                        hand_raised: participant.hand_raised,
                        sharing: participant.sharing,
                        state: participant.state,
                    })
                    .collect();
                self.pending.push(PortEvent::CallParticipants(roster));
            }
            WireEvent::CallReaction { jid, emoji } => {
                self.pending.push(PortEvent::CallReaction { address: jid, emoji });
            }
            WireEvent::CallWaitingRoom { is_admin, approval_required, users } => {
                let users = users
                    .into_iter()
                    .map(|user| CallWaitingUser {
                        chat_id: self.call_chat_id(&user.jid),
                        name: self.call_name(&user.jid),
                        address: user.jid,
                        phone: user.phone,
                    })
                    .collect();
                self.pending.push(PortEvent::CallWaitingRoom {
                    is_admin,
                    approval_required,
                    users,
                });
            }
            WireEvent::CallAudioState { muted, speaker } => {
                self.pending.push(PortEvent::CallAudioState { muted, speaker });
            }
            WireEvent::CallAudioFailed { control, message } => {
                // Typed, never the generic error: only the
                // named toggle's oldest send rolls back.
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::CallControlFailed {
                    control: match control {
                        WireCallAudioControl::Mute => CallControlKind::Mute,
                        WireCallAudioControl::Speaker => CallControlKind::Speaker,
                    },
                    message,
                });
            }
            WireEvent::CallVideoState { local_on, remote_on, local_note } => {
                if !remote_on {
                    self.call_au_resync.clear();
                }
                self.pending.push(PortEvent::CallVideoState { local_on, remote_on, local_note });
            }
            WireEvent::CallVideoFrame { rgba, width, height } => {
                // Only the newest preview matters; a
                // stale frame still queued is worthless
                // once this one exists, the wire's own
                // drop rule.
                self.pending.retain(|event| !matches!(event, PortEvent::CallPreviewFrame { .. }));
                self.pending.push(PortEvent::CallPreviewFrame { rgba, width, height });
            }
            WireEvent::CallVideoAu { sender, data, keyframe, orientation } => {
                self.queue_call_au(sender, data, keyframe, orientation);
            }
            WireEvent::CallLinkCreated { url, video } => {
                self.pending.push(PortEvent::CallLinkCreated { url, video });
            }
            WireEvent::CallLinkPreview { url, creator_jid, video, waiting_room } => {
                let creator_name = self.call_name(&creator_jid);
                self.pending.push(PortEvent::CallLinkPreview(CallLinkPreview {
                    url,
                    creator_name,
                    video,
                    waiting_room,
                }));
            }
            WireEvent::CallLinkFailed { message } => {
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::CallLinkFailed(message));
            }
            WireEvent::CallControlFailed { control, message } => {
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::CallControlFailed {
                    control: match control {
                        WireCallControl::Reaction => CallControlKind::Reaction,
                        WireCallControl::Approval => CallControlKind::Approval,
                        WireCallControl::WaitingAdmit => CallControlKind::WaitingAdmit,
                        WireCallControl::Video => CallControlKind::Camera,
                        WireCallControl::Hand => CallControlKind::Hand,
                        WireCallControl::Invite => CallControlKind::Invite,
                    },
                    message,
                });
            }
            WireEvent::QrCode { payload, valid_for } => {
                self.qr = Some((payload, std::time::Instant::now() + valid_for));
            }
            WireEvent::QrExpired => {
                self.qr = None;
                // The latch stands until the shell
                // settles: a standing or outstanding
                // pairing code outlives the QR budget
                // and keeps its gate with it, so the
                // retire runs through
                // `retire_passkey_gate` under the
                // shell's guard, never here.
                self.pending.push(PortEvent::QrExpired);
            }
            WireEvent::TemporaryBan { code } => {
                self.qr = None;
                self.passkey_stage = None;
                self.pending.push(PortEvent::TemporaryBan { code });
            }
            WireEvent::AccountRestricted { restriction } => {
                // Forwarded whole: the shell words the
                // localized notice, the egui rule, so a
                // restricted account's silent send
                // failures are named.
                self.pending.push(PortEvent::AccountRestricted {
                    kind: match restriction.kind {
                        WireRestrictionKind::ReachoutTimelock => {
                            AccountRestrictionKind::ReachoutTimelock
                        }
                        WireRestrictionKind::NewChatCap => AccountRestrictionKind::NewChatCap,
                    },
                    ends_at: restriction.ends_at,
                });
            }
            WireEvent::ContactAbout { chat_jid, about } => {
                self.apply_about(&chat_jid, &about);
            }
            WireEvent::ContactInfo { chat_jid, info } => {
                // The answer may name the person under another
                // address form than the chat row holds; match
                // any disclosed form before giving up.
                let target = info
                    .as_ref()
                    .and_then(|info| {
                        [Some(info.jid.as_str()), info.pn_jid.as_deref(), info.lid.as_deref()]
                            .into_iter()
                            .flatten()
                            .find(|form| self.chats.contains_key(*form))
                            .map(str::to_owned)
                    })
                    .unwrap_or(chat_jid);
                if let Some(info) = info {
                    if let Some(about) = info.about.as_deref() {
                        self.apply_about(&target, about);
                    } else if let Some(entry) = self.chats.get_mut(&target) {
                        entry.about_asked = true;
                    }
                    // A picture id that moved past the cached
                    // bytes retires them; the next shown row
                    // refetches. No id at all claims nothing.
                    if let Some(entry) = self.chats.get_mut(&target) {
                        if info.picture_id.is_some()
                            && entry.picture_id.is_some()
                            && entry.picture_id != info.picture_id
                        {
                            entry.chat.photo = None;
                            entry.avatar_asked = false;
                            entry.avatar_missing = false;
                            entry.picture_id = info.picture_id;
                        }
                    }
                } else if let Some(entry) = self.chats.get_mut(&target) {
                    entry.about_asked = true;
                }
            }
            WireEvent::ContactInfoFailed { chat_jid, message } => {
                // Nothing is known; release the mark so a
                // later shown row may ask again.
                if let Some(entry) = self.chats.get_mut(&chat_jid) {
                    entry.about_asked = false;
                }
                self.last_error = Some(message);
            }
            WireEvent::AvatarBytes { jid, picture_id, bytes } => {
                let photo: crate::model::PhotoBytes = Arc::from(bytes);
                if jid == self.own_jid {
                    self.settings.own_photo = Some(photo.clone());
                    let snapshot = self.settings.clone();
                    self.pending.push(PortEvent::SettingsChanged(Box::new(snapshot)));
                }
                if let Some(entry) = self.chats.get_mut(&jid) {
                    entry.chat.photo = Some(photo);
                    entry.picture_id = picture_id;
                    entry.avatar_asked = true;
                    entry.avatar_missing = false;
                    let snapshot = entry.chat.clone();
                    self.pending.push(PortEvent::ChatUpserted(snapshot));
                }
            }
            WireEvent::AvatarMissing { jid } => {
                if let Some(entry) = self.chats.get_mut(&jid) {
                    entry.chat.photo = None;
                    entry.avatar_asked = true;
                    entry.avatar_missing = true;
                    let snapshot = entry.chat.clone();
                    self.pending.push(PortEvent::ChatUpserted(snapshot));
                }
            }
            WireEvent::AvatarUnavailable { jid } => {
                // Retryable, never cached as a negative.
                if let Some(entry) = self.chats.get_mut(&jid) {
                    entry.avatar_asked = false;
                }
            }
            WireEvent::AvatarChanged { jid } => {
                let mut refetch = None;
                if let Some(entry) = self.chats.get_mut(&jid) {
                    // An identity already asked about is on
                    // screen; refresh now instead of painting
                    // the stale default form until the next
                    // navigation. One never asked stays lazy.
                    if entry.avatar_asked {
                        refetch = Some(entry.is_parent);
                    }
                    entry.chat.photo = None;
                    entry.picture_id = None;
                    entry.avatar_asked = false;
                    entry.avatar_missing = false;
                    let snapshot = entry.chat.clone();
                    self.pending.push(PortEvent::ChatUpserted(snapshot));
                }
                if let Some(community) = refetch {
                    let sent = self.send(WireCommand::FetchAvatar { jid: jid.clone(), community });
                    if sent.is_ok() {
                        if let Some(entry) = self.chats.get_mut(&jid) {
                            entry.avatar_asked = true;
                        }
                    }
                }
            }
            WireEvent::OwnProfile(profile) => {
                // A save in flight settles success only on a
                // read-back carrying its fields; a stale
                // fetch answer with the old values updates
                // the standing profile but settles nothing.
                let settled = self
                    .pending_own_profile
                    .as_ref()
                    .is_some_and(|pending| pending.confirmed_by(&profile));
                if settled {
                    // The emoji and duration settle with
                    // the About text they rode on: the
                    // read-back cannot confirm them, so
                    // the dispatched values become the
                    // standing ones only now, and persist
                    // beside the session.
                    if let Some(pending) = self.pending_own_profile.take() {
                        if pending.about.is_some() {
                            self.settings.about_emoji =
                                pending.about_emoji.clone().unwrap_or_default();
                            self.settings.about_expiry_secs = pending.about_expiry_secs;
                            // Best effort like the egui
                            // persist: the save already
                            // settled on the wire, and no OS
                            // state rides on this write.
                            let _ = self.persist_local_settings();
                        }
                    }
                }
                self.own_jid = profile.jid;
                self.own_lid = profile.lid;
                // The account's addresses stand now, so
                // every filed unread tail can name its
                // mention share, the egui refresh point.
                self.refresh_all_mention_counts();
                if !profile.name.is_empty() {
                    self.settings.profile_name = profile.name;
                }
                self.settings.about = profile.about;
                self.settings.username = profile.username;
                self.settings.own_photo = profile.photo.map(Arc::from);
                if settled {
                    self.pending
                        .push(PortEvent::OwnProfileSaveSettled { success: true, message: None });
                }
                let snapshot = self.settings.clone();
                self.pending.push(PortEvent::SettingsChanged(Box::new(snapshot)));
                // Own-catalog and own verified-name asks
                // that arrived before the own JID was known
                // dispatch now that it stands.
                if self.own_catalog_pending {
                    self.own_catalog_pending = false;
                    let _ = self.request_business_catalog(None, false);
                    let _ = self.request_business_collections(None);
                }
                if self.own_verified_pending {
                    self.own_verified_pending = false;
                    let _ = self.request_verified_name(None);
                }
            }
            WireEvent::OwnProfileSaveFailed { message } => {
                self.last_error = Some(message.clone());
                // The reconciling read-back that follows
                // carries the values the server kept; it
                // must not resurrect this save as a success,
                // so the pending record dies here and the
                // editor keeps its draft for a retry.
                if self.pending_own_profile.take().is_some() {
                    self.pending.push(PortEvent::OwnProfileSaveSettled {
                        success: false,
                        message: Some(message),
                    });
                }
            }
            WireEvent::SenderNamed { sender_jid, name } => {
                self.learn_name(&sender_jid, &name);
            }
            WireEvent::SyncProgress { .. } => {
                self.pending.push(PortEvent::SyncProgress);
            }
            WireEvent::SyncInterrupted => {
                self.pending.push(PortEvent::SyncInterrupted);
            }
            WireEvent::SyncCompleted => {
                self.pending.push(PortEvent::SyncCompleted);
                self.note_sync_completed();
                // The seeded tails stand filed now, so a
                // roster row that landed before its
                // messages names its mention share, the
                // egui archive-install refresh point.
                self.refresh_all_mention_counts();
            }
            WireEvent::PrivacyState(state) => {
                // A privacy state is not bootstrap
                // evidence; only SyncCompleted latches
                // the link-preview handover gate.
                self.apply_privacy(state);
            }
            WireEvent::PhotoBytes { chat_jid, message_id, bytes } => {
                if chat_jid == STATUS_BROADCAST_JID {
                    self.apply_status_media_bytes(&message_id, bytes);
                } else {
                    self.apply_photo_bytes(&chat_jid, &message_id, bytes);
                }
            }
            WireEvent::VideoReady { chat_jid, message_id, path }
                if chat_jid == STATUS_BROADCAST_JID =>
            {
                // The fetched cache file is the player's
                // source; the poster paints until its first
                // frame presents.
                self.apply_status_video_source(
                    &message_id,
                    StatusVideoSource::File(std::path::PathBuf::from(path)),
                );
            }
            WireEvent::VideoBytes { chat_jid, message_id, bytes }
                if chat_jid == STATUS_BROADCAST_JID =>
            {
                if bytes.is_empty() {
                    self.settle_status_media_fetch(&message_id, StatusMediaFetch::Failed);
                } else {
                    self.apply_status_video_source(
                        &message_id,
                        StatusVideoSource::Bytes(std::sync::Arc::from(bytes.as_slice())),
                    );
                }
            }
            WireEvent::VideoFetchFailed { chat_jid, message_id, .. }
                if chat_jid == STATUS_BROADCAST_JID =>
            {
                self.settle_status_media_fetch(&message_id, StatusMediaFetch::Failed);
            }
            WireEvent::VideoReady { chat_jid, message_id, path } => {
                self.apply_video_source(
                    &chat_jid,
                    &message_id,
                    crate::model::FetchedVideoSource::File(std::path::PathBuf::from(path)),
                );
            }
            WireEvent::VideoBytes { chat_jid, message_id, bytes } => {
                if bytes.is_empty() {
                    self.fail_video_fetch(
                        &chat_jid,
                        &message_id,
                        "That video could not be loaded.",
                    );
                } else {
                    self.apply_video_source(
                        &chat_jid,
                        &message_id,
                        crate::model::FetchedVideoSource::Bytes(Arc::from(bytes.as_slice())),
                    );
                }
            }
            WireEvent::VideoFetchFailed { chat_jid, message_id, message } => {
                self.fail_video_fetch(&chat_jid, &message_id, &message);
            }
            WireEvent::VideoPosterBytes { chat_jid, message_id, bytes } => {
                self.apply_poster_bytes(&chat_jid, &message_id, bytes);
            }
            WireEvent::VideoPosterFetchFailed { chat_jid, message_id, .. } => {
                let key = (chat_jid, message_id);
                if let Some(meta) = self.message_meta.get_mut(&key) {
                    if meta.poster_fetch == PhotoFetch::Loading {
                        meta.poster_fetch = PhotoFetch::Failed;
                    }
                }
            }
            WireEvent::PhotoFetchFailed { chat_jid, message_id, .. }
                if chat_jid == STATUS_BROADCAST_JID =>
            {
                self.settle_status_media_fetch(&message_id, StatusMediaFetch::Failed);
            }
            WireEvent::PhotoFetchFailed { chat_jid, message_id, .. } => {
                // Per message, never a global error: the
                // thumbnail keeps painting and only the
                // retry gesture re-asks. Only a fetch still
                // in flight can fail; a late failure must
                // not clobber pixels that already landed.
                if let Some(meta) = self.message_meta.get_mut(&(chat_jid, message_id)) {
                    if meta.photo_fetch == PhotoFetch::Loading {
                        meta.photo_fetch = PhotoFetch::Failed;
                    }
                }
            }
            WireEvent::LabelEdited { label_id, name, color, predefined_id, list_type, deleted } => {
                self.pending_label_saves.remove(&label_id);
                if deleted {
                    self.remove_label(&label_id);
                } else if let Some(name) = name {
                    self.deleted_label_ids.remove(&label_id);
                    let entry = self.labels.entry(label_id.clone()).or_insert(LabelEntry {
                        name: name.clone(),
                        color: color.unwrap_or(0),
                        predefined_id,
                        list_type,
                    });
                    entry.name = name;
                    if let Some(color) = color {
                        entry.color = color;
                    }
                    // The classification only ever lands
                    // from sync; a report that carries it
                    // replaces the standing one, a report
                    // without it leaves it standing.
                    if predefined_id.is_some() {
                        entry.predefined_id = predefined_id;
                    }
                    if list_type.is_some() {
                        entry.list_type = list_type;
                    }
                    // The standing entry writes through,
                    // classification included, so a report
                    // that omitted it never strips the
                    // archived copy.
                    if let Some(archive) = &self.label_archive {
                        if let Some(entry) = self.labels.get(&label_id) {
                            (archive.save_label)(&backend::LiveLabel {
                                id: label_id.clone(),
                                name: entry.name.clone(),
                                color: entry.color,
                                predefined_id: entry.predefined_id,
                                list_type: entry.list_type,
                            });
                        }
                    }
                }
                self.pending.push(PortEvent::LabelsChanged);
            }
            WireEvent::MessageLabelChanged { label_id, chat_jid, message_id, labeled } => {
                self.pending_message_labels.remove(&(
                    label_id.clone(),
                    chat_jid.clone(),
                    message_id.clone(),
                ));
                // A late report for a deleted label is
                // refused whole, the egui tombstone rule.
                if !(labeled && self.deleted_label_ids.contains(&label_id)) {
                    self.set_message_association(&chat_jid, &message_id, &label_id, labeled);
                    if let Some(archive) = &self.label_archive {
                        (archive.set_message_label)(&label_id, &chat_jid, &message_id, labeled);
                    }
                }
                self.pending.push(PortEvent::LabelsChanged);
            }
            WireEvent::ChatLabelChanged { label_id, chat_jid, labeled } => {
                self.pending_chat_labels.remove(&(label_id.clone(), chat_jid.clone()));
                if !(labeled && self.deleted_label_ids.contains(&label_id)) {
                    self.set_association(&chat_jid, &label_id, labeled);
                    if let Some(archive) = &self.label_archive {
                        (archive.set_chat_label)(&label_id, &chat_jid, labeled);
                    }
                }
                self.pending.push(PortEvent::LabelsChanged);
            }
            WireEvent::LabelDeleted { label_id } => {
                self.remove_label(&label_id);
                self.pending.push(PortEvent::LabelsChanged);
            }
            WireEvent::LabelDeleteFailed { message, .. } => {
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::LabelActionFailed { action, message } => {
                self.rollback_label_action(action);
                self.pending.push(PortEvent::LabelsChanged);
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::ContactResolved { chat, alt_jid } => {
                // One person, one chat: a roster row under
                // either address form opens as-is and the
                // lookup never renames it; otherwise the
                // resolved chat files through the normal
                // upsert path.
                let known = alt_jid
                    .as_deref()
                    .filter(|jid| self.chats.contains_key(*jid))
                    .map(str::to_owned)
                    .or_else(|| self.chats.contains_key(&chat.jid).then(|| chat.jid.clone()));
                let chat_id = match known {
                    Some(jid) => self.ids().chat(&jid),
                    None => {
                        let jid = chat.jid.clone();
                        self.upsert_chat(chat);
                        self.ids().chat(&jid)
                    }
                };
                self.pending.push(PortEvent::ContactResolved(chat_id));
            }
            WireEvent::ContactNotFound { phone } => {
                self.pending.push(PortEvent::ContactNotFound(ContactLookup::Phone(phone)));
            }
            WireEvent::UsernameNotFound { username } => {
                self.pending.push(PortEvent::ContactNotFound(ContactLookup::Username(
                    normalize_handle(&username),
                )));
            }
            WireEvent::UsernameKeyRequired { username, .. } => {
                self.pending.push(PortEvent::ContactLookupKeyRequired(normalize_handle(&username)));
            }
            WireEvent::ContactLookupFailed { message, .. }
            | WireEvent::UsernameLookupFailed { message, .. } => {
                self.pending.push(PortEvent::ContactLookupFailed(message));
            }
            WireEvent::MediaSaved { chat_jid, message_id, path } => {
                // A save addressed to the broadcast names
                // a status, never a chat message: the
                // settlement carries the status id the
                // shell's dedupe mark stands on, the
                // broadcast routing every other status
                // answer takes.
                if chat_jid == STATUS_BROADCAST_JID {
                    let status_id = self.ids().status(&message_id);
                    self.pending.push(PortEvent::StatusMediaSaved { status_id, path });
                } else {
                    let id = self.ids().message(&chat_jid, &message_id);
                    self.pending.push(PortEvent::MediaSaved { message_id: id, path });
                }
            }
            WireEvent::VoiceBytes { chat_jid, message_id, bytes } => {
                // Bytes travel in memory only, straight
                // to the shell's player; nothing is
                // stored on the cached message. A
                // view-once note's bytes are dropped
                // unread even if they arrive anyway: a
                // linked device is never served view-once
                // content, so nothing downstream may hold
                // or play them.
                let key = (chat_jid.clone(), message_id.clone());
                if self.messages.get(&key).is_some_and(|message| message.view_once) {
                    return;
                }
                if let Some(meta) = self.message_meta.get_mut(&key) {
                    meta.voice_fetch = PhotoFetch::Loaded;
                }
                let id = self.ids().message(&chat_jid, &message_id);
                self.pending.push(PortEvent::VoiceBytes { message_id: id, bytes });
            }
            WireEvent::VoiceFetchFailed { chat_jid, message_id, message } => {
                if let Some(meta) =
                    self.message_meta.get_mut(&(chat_jid.clone(), message_id.clone()))
                {
                    meta.voice_fetch = PhotoFetch::Failed;
                }
                let id = self.ids().message(&chat_jid, &message_id);
                self.pending.push(PortEvent::VoiceFetchFailed { message_id: id, message });
            }
            WireEvent::MediaDownloadFailed { chat_jid, message_id, message } => {
                self.last_error = Some(message.clone());
                if chat_jid == STATUS_BROADCAST_JID {
                    let status_id = self.ids().status(&message_id);
                    self.pending.push(PortEvent::StatusMediaDownloadFailed { status_id, message });
                } else {
                    let id = self.ids().message(&chat_jid, &message_id);
                    self.pending.push(PortEvent::MediaDownloadFailed { message_id: id, message });
                }
            }
            WireEvent::BusinessProfileFetched { chat_jid, profile } => {
                self.business_profile_fetching.remove(&chat_jid);
                self.business_profiles.insert(
                    chat_jid,
                    match profile {
                        Some(profile) => {
                            BusinessProfileState::Loaded(port_business_profile(profile))
                        }
                        None => BusinessProfileState::NotBusiness,
                    },
                );
                self.pending.push(PortEvent::BusinessChanged);
            }
            WireEvent::BusinessProfileFetchFailed { chat_jid, message } => {
                self.business_profile_fetching.remove(&chat_jid);
                self.business_profiles.insert(chat_jid, BusinessProfileState::Failed(message));
                self.pending.push(PortEvent::BusinessChanged);
            }
            WireEvent::OwnBusinessProfileFetched { profile } => {
                self.own_business_fetching = false;
                self.own_business_profile = match profile {
                    Some(profile) => BusinessProfileState::Loaded(port_business_profile(profile)),
                    None => BusinessProfileState::NotBusiness,
                };
                self.pending.push(PortEvent::BusinessChanged);
            }
            WireEvent::OwnBusinessProfileFetchFailed { message } => {
                self.own_business_fetching = false;
                self.own_business_profile = BusinessProfileState::Failed(message);
                self.pending.push(PortEvent::BusinessChanged);
            }
            WireEvent::OwnBusinessProfileSaved => {
                // Re-read what the server kept, the egui
                // rule; the editor closes on settlement.
                self.own_business_profile = BusinessProfileState::Loading;
                let _ = self.request_own_business_profile(true);
                self.pending.push(PortEvent::BusinessSaveSettled { success: true, message: None });
                self.pending.push(PortEvent::BusinessChanged);
            }
            WireEvent::OwnBusinessProfileSaveFailed { message } => {
                self.pending.push(PortEvent::BusinessSaveSettled {
                    success: false,
                    message: Some(message),
                });
            }
            WireEvent::BusinessCategoriesFetched { categories } => {
                self.business_categories = BusinessCategories {
                    categories: categories
                        .into_iter()
                        .map(|category| BusinessCategory { id: category.id, name: category.name })
                        .collect(),
                    loading: false,
                    failed: None,
                    landed: true,
                };
                self.pending.push(PortEvent::BusinessChanged);
            }
            WireEvent::BusinessCategoriesFetchFailed { message } => {
                // A directory fetched earlier stays; the
                // failure says the refresh failed.
                self.business_categories.loading = false;
                self.business_categories.failed = Some(message);
                self.pending.push(PortEvent::BusinessChanged);
            }
            WireEvent::CatalogFetched { chat_jid, products, after_cursor } => {
                let own = chat_jid == self.own_jid;
                let mut image_urls = Vec::new();
                let entry = self.catalogs.entry(chat_jid).or_default();
                entry.catalog.loading = false;
                entry.catalog.failed = None;
                entry.catalog.landed = true;
                entry.catalog.has_next_page = after_cursor.is_some();
                entry.after = after_cursor;
                for product in products {
                    // Hidden products are merchant-side
                    // data: kept in the own catalog, dropped
                    // at the door of a browsed one. A page
                    // that answers twice lands once.
                    if (own || !product.hidden)
                        && !entry.catalog.products.iter().any(|p| p.id == product.id)
                    {
                        if let Some(url) = &product.image_url {
                            image_urls.push(url.clone());
                        }
                        entry.catalog.products.push(port_business_product(product));
                    }
                }
                self.ensure_product_images(image_urls);
                self.pending.push(PortEvent::BusinessChanged);
            }
            WireEvent::CatalogFetchFailed { chat_jid, message } => {
                let entry = self.catalogs.entry(chat_jid).or_default();
                entry.catalog.loading = false;
                entry.catalog.failed = Some(message);
                self.pending.push(PortEvent::BusinessChanged);
            }
            WireEvent::CollectionsFetched { chat_jid, collections } => {
                let own = chat_jid == self.own_jid;
                let mut image_urls = Vec::new();
                let entry = self.catalogs.entry(chat_jid).or_default();
                entry.catalog.collections_loading = false;
                entry.catalog.collections_failed = None;
                entry.catalog.collections = Some(
                    collections
                        .into_iter()
                        .map(|collection| crate::backend::BusinessCollection {
                            id: collection.id,
                            name: collection.name,
                            products: collection
                                .products
                                .into_iter()
                                .filter(|product| own || !product.hidden)
                                .map(|product| {
                                    if let Some(url) = &product.image_url {
                                        image_urls.push(url.clone());
                                    }
                                    port_business_product(product)
                                })
                                .collect(),
                        })
                        .collect(),
                );
                self.ensure_product_images(image_urls);
                self.pending.push(PortEvent::BusinessChanged);
            }
            WireEvent::CollectionsFetchFailed { chat_jid, message } => {
                let entry = self.catalogs.entry(chat_jid).or_default();
                entry.catalog.collections_loading = false;
                entry.catalog.collections_failed = Some(message);
                self.pending.push(PortEvent::BusinessChanged);
            }
            WireEvent::ProductImageBytes { url, bytes } => {
                self.product_images.insert(url, ProductImage::Ready(Arc::from(bytes)));
                self.pending.push(PortEvent::BusinessChanged);
            }
            WireEvent::ProductImageFetchFailed { url } => {
                self.product_images.insert(url, ProductImage::Failed);
            }
            WireEvent::OrderDetailsFetched { chat_jid, order_id, order } => {
                self.order_loads.insert(
                    (chat_jid, order_id),
                    BusinessOrderLoad::Loaded(BusinessOrder {
                        items: order
                            .items
                            .into_iter()
                            .map(|item| BusinessOrderItem {
                                name: item.name,
                                price_amount_1000: item.price_amount_1000,
                                price_currency: item.price_currency,
                                quantity: item.quantity,
                                variant: item.variant,
                            })
                            .collect(),
                        subtotal_amount_1000: order.subtotal_amount_1000,
                        total_amount_1000: order.total_amount_1000,
                        currency: order.currency,
                    }),
                );
                self.pending.push(PortEvent::BusinessChanged);
            }
            WireEvent::OrderDetailsFetchFailed { chat_jid, order_id, message } => {
                self.order_loads.insert((chat_jid, order_id), BusinessOrderLoad::Failed(message));
                self.pending.push(PortEvent::BusinessChanged);
            }
            WireEvent::QuickReplyEdited { id, shortcut, message, keywords, count, deleted } => {
                self.pending_quick_saves.remove(&id);
                if deleted {
                    self.quick_replies.retain(|reply| reply.id != id);
                    if let Some(archive) = &self.quick_reply_archive {
                        (archive.delete_reply)(&id);
                    }
                } else {
                    let reply = QuickReply { id: id.clone(), shortcut, message, keywords, count };
                    if let Some(archive) = &self.quick_reply_archive {
                        (archive.save_reply)(&reply);
                    }
                    match self.quick_replies.iter_mut().find(|standing| standing.id == id) {
                        Some(slot) => *slot = reply,
                        None => self.quick_replies.push(reply),
                    }
                }
                self.pending.push(PortEvent::BusinessChanged);
            }
            WireEvent::QuickReplyFailed { id, message } => {
                if let Some(previous) = self.pending_quick_saves.remove(&id) {
                    match previous {
                        Some(reply) => {
                            match self.quick_replies.iter_mut().find(|standing| standing.id == id) {
                                Some(slot) => *slot = reply,
                                None => self.quick_replies.push(reply),
                            }
                        }
                        None => self.quick_replies.retain(|reply| reply.id != id),
                    }
                }
                self.pending.push(PortEvent::BusinessChanged);
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::QuickReplyDeleted { id } => {
                self.quick_replies.retain(|reply| reply.id != id);
                if let Some(archive) = &self.quick_reply_archive {
                    (archive.delete_reply)(&id);
                }
                self.pending.push(PortEvent::BusinessChanged);
                self.pending.push(PortEvent::BusinessSaveSettled { success: true, message: None });
            }
            WireEvent::QuickReplyDeleteFailed { message, .. } => {
                self.pending.push(PortEvent::BusinessSaveSettled {
                    success: false,
                    message: Some(message),
                });
            }
            WireEvent::VerifiedNameResult { jid, name } => {
                self.verified_names.insert(jid, name);
                self.pending.push(PortEvent::BusinessChanged);
            }
            WireEvent::PollVote { chat_jid, message_id, voter_jid, from_me, selected } => {
                if from_me {
                    // My own vote reported back settles
                    // the oldest queued write it confirms.
                    let key = (chat_jid.clone(), message_id.clone());
                    let settles = self
                        .pending_poll_votes
                        .get(&key)
                        .and_then(|queue| queue.front())
                        .is_some_and(|(_, optimistic)| *optimistic == selected);
                    if settles {
                        pop_pending(&mut self.pending_poll_votes, &key);
                    }
                }
                self.apply_poll_vote(&chat_jid, &message_id, &voter_jid, from_me, &selected);
            }
            WireEvent::PollVoteFailed { chat_jid, message_id, message } => {
                // The vote never reached the server:
                // re-apply the selection it replaced as
                // my ballot, which recomputes the tally
                // back, while other voters' ballots that
                // landed meanwhile stand. A superseded
                // standing hands its confirmed selection
                // to the next queued write instead.
                let key = (chat_jid.clone(), message_id.clone());
                if let Some((confirmed, optimistic)) =
                    pop_pending(&mut self.pending_poll_votes, &key)
                {
                    let standing = self
                        .messages
                        .get(&key)
                        .and_then(|cached| cached.poll.as_ref().map(|poll| poll.my_votes.clone()));
                    if standing.as_ref() == Some(&optimistic) {
                        self.apply_poll_vote(&chat_jid, &message_id, "", true, &confirmed);
                    } else if let Some(next) =
                        self.pending_poll_votes.get_mut(&key).and_then(|queue| queue.front_mut())
                    {
                        next.0 = confirmed;
                    }
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::EventResponse {
                chat_jid,
                message_id,
                responder_jid,
                from_me,
                response,
                extra_guest_count,
            } => {
                if from_me {
                    let key = (chat_jid.clone(), message_id.clone());
                    let settles = self
                        .pending_event_rsvps
                        .get(&key)
                        .and_then(|queue| queue.front())
                        .is_some_and(|(_, optimistic)| {
                            optimistic.0 == Some(rsvp_from_wire(response))
                        });
                    if settles {
                        pop_pending(&mut self.pending_event_rsvps, &key);
                    }
                }
                self.apply_event_response(
                    &chat_jid,
                    &message_id,
                    &responder_jid,
                    from_me,
                    response,
                    extra_guest_count,
                );
            }
            WireEvent::EventRespondFailed { chat_jid, message_id, message } => {
                // The answer never reached the server:
                // my previous answer and guest count stand
                // again whole (or clear, when there was
                // none), tallies recomputed from the
                // ballots other responders landed meanwhile.
                let key = (chat_jid.clone(), message_id.clone());
                if let Some((confirmed, optimistic)) =
                    pop_pending(&mut self.pending_event_rsvps, &key)
                {
                    let standing = self.messages.get(&key).and_then(|cached| {
                        cached.event.as_ref().map(|event| (event.my_rsvp, event.my_guests))
                    });
                    if standing == Some(optimistic) {
                        match confirmed.0 {
                            Some(previous) => {
                                self.apply_event_response(
                                    &chat_jid,
                                    &message_id,
                                    "",
                                    true,
                                    rsvp_to_wire(previous),
                                    Some(confirmed.1),
                                );
                            }
                            None => self.apply_event_retraction(&chat_jid, &message_id),
                        }
                    } else if let Some(next) =
                        self.pending_event_rsvps.get_mut(&key).and_then(|queue| queue.front_mut())
                    {
                        next.0 = confirmed;
                    }
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            WireEvent::EventEdited {
                chat_jid,
                message_id,
                name,
                description,
                start_time,
                end_time,
                location,
                join_link,
                scheduled_call,
                extra_guests,
                canceled,
            } => {
                // An edit echo settles the oldest queued
                // edit it confirms; a peer's edit simply
                // applies. Either way the payload is the
                // event's new state, tallies kept.
                let key = (chat_jid.clone(), message_id.clone());
                pop_pending(&mut self.pending_event_edits, &key);
                self.apply_event_fields(
                    &chat_jid,
                    &message_id,
                    event_standing(
                        name,
                        description,
                        start_time,
                        end_time,
                        location,
                        join_link,
                        scheduled_call,
                        extra_guests,
                        canceled,
                        None,
                        0,
                        0,
                        0,
                    ),
                );
            }
            WireEvent::EventEditFailed { chat_jid, message_id, message } => {
                // The failure answers the oldest edit in
                // flight. While a newer edit is still
                // queued, its snapshot re-bases onto this
                // edit's confirmed fields and nothing
                // re-applies yet; only the last entry's
                // failure restores its snapshot whole.
                let key = (chat_jid.clone(), message_id.clone());
                if let Some((confirmed, optimistic)) =
                    pop_pending(&mut self.pending_event_edits, &key)
                {
                    let standing = self.messages.get(&key).and_then(|cached| cached.event.clone());
                    let superseded =
                        self.pending_event_edits.get(&key).is_some_and(|queue| !queue.is_empty());
                    if superseded {
                        if let Some(next) = self
                            .pending_event_edits
                            .get_mut(&key)
                            .and_then(|queue| queue.front_mut())
                        {
                            next.0 = confirmed;
                        }
                    } else if standing.as_ref().is_some_and(|event| {
                        event.name == optimistic.name
                            && event.start_time == optimistic.start_time
                            && event.end_time == optimistic.end_time
                            && event.canceled == optimistic.canceled
                    }) {
                        self.apply_event_fields(&chat_jid, &message_id, confirmed);
                    }
                }
                self.last_error = Some(message.clone());
                self.pending.push(PortEvent::ActionFailed(message));
            }
            // Everything else (pairing, other media fetches, group and
            // administration, history
            // paging) belongs to surfaces the port does not model
            // yet. Those events are not dropped by the app: a
            // host draining the channel itself sees them before
            // feeding the rest through here.
            _ => {}
        }
    }

    /// One About answer onto its row: trimmed, empty reads
    /// as no About (unset, privacy-refused and failed are
    /// one answer on the wire), and the row counts as
    /// answered either way.
    fn apply_about(&mut self, chat_jid: &str, about: &str) {
        if let Some(entry) = self.chats.get_mut(chat_jid) {
            let about = about.trim();
            entry.chat.about = if about.is_empty() { None } else { Some(about.to_owned()) };
            entry.about_asked = true;
            let snapshot = entry.chat.clone();
            self.pending.push(PortEvent::ChatUpserted(snapshot));
        }
    }

    /// One video answer onto its message: the fetched
    /// source stands on the model for the viewer's
    /// player, announced so a waiting viewer starts.
    /// A view-once video's source is dropped unread
    /// even if it arrives anyway, the voice rule.
    fn apply_video_source(
        &mut self,
        chat_jid: &str,
        message_id: &str,
        source: crate::model::FetchedVideoSource,
    ) {
        let key = (chat_jid.to_owned(), message_id.to_owned());
        let Some(message) = self.messages.get_mut(&key) else {
            return;
        };
        if message.view_once || message.kind != MessageKind::Video {
            return;
        }
        message.video_source = Some(source);
        message.video_fetch = crate::model::StatusMediaFetch::Ready;
        let id = self.ids().message(chat_jid, message_id);
        self.pending.push(PortEvent::VideoReady { message_id: id });
        self.push_chat_upsert(chat_jid);
    }

    /// A video fetch failure onto its message: the
    /// poster keeps painting and the viewer offers the
    /// retry; only a fetch in flight can fail.
    fn fail_video_fetch(&mut self, chat_jid: &str, message_id: &str, reason: &str) {
        let key = (chat_jid.to_owned(), message_id.to_owned());
        let Some(message) = self.messages.get_mut(&key) else {
            return;
        };
        if message.video_fetch != crate::model::StatusMediaFetch::Loading {
            return;
        }
        message.video_fetch = crate::model::StatusMediaFetch::Failed;
        let id = self.ids().message(chat_jid, message_id);
        self.pending
            .push(PortEvent::VideoFetchFailed { message_id: id, message: reason.to_owned() });
        self.push_chat_upsert(chat_jid);
    }

    /// One poster answer onto its video message: the
    /// hosted frame becomes the tile's poster bytes.
    /// View-once posters are dropped unread.
    fn apply_poster_bytes(&mut self, chat_jid: &str, message_id: &str, bytes: Vec<u8>) {
        let key = (chat_jid.to_owned(), message_id.to_owned());
        let Some(meta) = self.message_meta.get_mut(&key) else {
            return;
        };
        if meta.view_once || !meta.is_video {
            return;
        }
        if bytes.is_empty() {
            if meta.poster_fetch == PhotoFetch::Loading {
                meta.poster_fetch = PhotoFetch::Failed;
            }
            return;
        }
        meta.poster_fetch = PhotoFetch::Loaded;
        if let Some(message) = self.messages.get_mut(&key) {
            message.media_bytes = Some(Arc::from(bytes));
        }
        self.push_chat_upsert(chat_jid);
    }

    fn apply_photo_bytes(&mut self, chat_jid: &str, message_id: &str, bytes: Vec<u8>) {
        let key = (chat_jid.to_owned(), message_id.to_owned());
        let Some(meta) = self.message_meta.get_mut(&key) else {
            return;
        };
        if meta.view_once || !meta.is_photo {
            return;
        }
        if bytes.is_empty() {
            if meta.photo_fetch == PhotoFetch::Loading {
                meta.photo_fetch = PhotoFetch::Failed;
            }
            return;
        }
        meta.photo_fetch = PhotoFetch::Loaded;
        if let Some(message) = self.messages.get_mut(&key) {
            message.media_bytes = Some(Arc::from(bytes));
        }
        self.push_chat_upsert(chat_jid);
    }

    /// The shown-row photo fetch, the egui
    /// `ensure_photo_fetch` rule: send `FetchPhoto` once
    /// per photo message, skip anything already in
    /// flight, landed, or failed, and never send for a
    /// view-once photo or a non-photo message. With
    /// `retry_failed`, a failed fetch is re-armed first,
    /// the viewer-open retry gesture. A command that
    /// cannot leave records the failure instead of
    /// spinning, exactly as the egui dispatch does.
    fn fetch_photo_bytes(&mut self, ids: &[MessageId], retry_failed: bool) -> BackendResult<()> {
        self.poll();
        for id in ids {
            let Some(key) = self.ids().message_wire.get(id).cloned() else {
                continue;
            };
            let photo_ref = {
                let Some(meta) = self.message_meta.get_mut(&key) else {
                    continue;
                };
                if !meta.is_photo || meta.view_once {
                    continue;
                }
                match meta.photo_fetch {
                    PhotoFetch::Idle => {}
                    PhotoFetch::Failed if retry_failed => {}
                    PhotoFetch::Loading | PhotoFetch::Loaded | PhotoFetch::Failed => continue,
                }
                meta.photo_fetch = PhotoFetch::Loading;
                meta.photo_ref.clone()
            };
            let (chat_jid, message_id) = key.clone();
            if self.send(WireCommand::FetchPhoto { chat_jid, message_id, photo_ref }).is_err() {
                if let Some(meta) = self.message_meta.get_mut(&key) {
                    meta.photo_fetch = PhotoFetch::Failed;
                }
                return Err(BackendError::Unavailable("backend worker is gone".to_owned()));
            }
        }
        Ok(())
    }

    /// Files one chat association standing, pruning the
    /// empty set so the map only holds real tags.
    /// Asks for product image bytes once per URL, the
    /// egui catalog tile's ensure rule; a failed fetch
    /// keeps the neutral tile and is not re-asked.
    fn ensure_product_images(&mut self, urls: Vec<String>) {
        for url in urls {
            if url.is_empty() || self.product_images.contains_key(&url) {
                continue;
            }
            if self.send(WireCommand::FetchProductImage { url: url.clone() }).is_ok() {
                self.product_images.insert(url, ProductImage::Loading);
            }
        }
    }

    /// The JID one business read or fetch names: the
    /// chat's, or the own account's for the own catalog.
    /// `None` while the own JID is not known yet.
    fn business_jid(&self, chat_id: Option<ChatId>) -> BackendResult<Option<String>> {
        match chat_id {
            Some(chat_id) => self.chat_jid(chat_id).map(Some),
            None => Ok((!self.own_jid.is_empty()).then(|| self.own_jid.clone())),
        }
    }

    fn set_association(&mut self, chat_jid: &str, label_id: &str, labeled: bool) {
        if labeled {
            self.chat_labels.entry(chat_jid.to_owned()).or_default().insert(label_id.to_owned());
        } else if let Some(set) = self.chat_labels.get_mut(chat_jid) {
            set.remove(label_id);
            if set.is_empty() {
                self.chat_labels.remove(chat_jid);
            }
        }
    }

    fn set_message_association(
        &mut self,
        chat_jid: &str,
        message_id: &str,
        label_id: &str,
        labeled: bool,
    ) {
        let key = (chat_jid.to_owned(), message_id.to_owned());
        if labeled {
            self.message_labels.entry(key).or_default().insert(label_id.to_owned());
        } else if let Some(set) = self.message_labels.get_mut(&key) {
            set.remove(label_id);
            if set.is_empty() {
                self.message_labels.remove(&key);
            }
        }
    }

    /// Removes a label definition and every association
    /// it had, the prune the official clients apply.
    /// The sync deletion path: the id tombstones against
    /// late association reports and the archive copy
    /// goes with it, the egui `remove_label_everywhere`.
    fn remove_label(&mut self, label_id: &str) {
        self.deleted_label_ids.insert(label_id.to_owned());
        if let Some(archive) = &self.label_archive {
            (archive.delete_label)(label_id);
        }
        self.prune_label(label_id);
    }

    /// The in-memory half of a label removal, shared by
    /// the sync deletion and a failed create's rollback
    /// (which never reached the archive and tombstones
    /// nothing, the egui rollback rule).
    fn prune_label(&mut self, label_id: &str) {
        self.labels.remove(label_id);
        self.pending_label_saves.remove(label_id);
        self.pending_chat_labels.retain(|(id, _), _| id != label_id);
        self.pending_message_labels.retain(|(id, _, _), _| id != label_id);
        for set in self.chat_labels.values_mut() {
            set.remove(label_id);
        }
        self.chat_labels.retain(|_, set| !set.is_empty());
        for set in self.message_labels.values_mut() {
            set.remove(label_id);
        }
        self.message_labels.retain(|_, set| !set.is_empty());
    }

    /// Rolls one failed optimistic label write back to
    /// its snapshot, exactly the apply the carried
    /// action names.
    fn rollback_label_action(&mut self, action: LabelAction) {
        match action {
            LabelAction::Save { label_id, .. } => {
                if let Some(previous) = self.pending_label_saves.remove(&label_id) {
                    match previous {
                        Some((name, color)) => {
                            // Restore name and color only:
                            // the classification sync filed
                            // meanwhile stands.
                            if let Some(entry) = self.labels.get_mut(&label_id) {
                                entry.name = name;
                                entry.color = color;
                            }
                        }
                        None => self.prune_label(&label_id),
                    }
                }
            }
            LabelAction::SetChat { label_id, chat_jid, .. } => {
                if let Some(was) =
                    self.pending_chat_labels.remove(&(label_id.clone(), chat_jid.clone()))
                {
                    self.set_association(&chat_jid, &label_id, was);
                }
            }
            LabelAction::SetMessage { label_id, chat_jid, message_id, .. } => {
                if let Some(was) = self.pending_message_labels.remove(&(
                    label_id.clone(),
                    chat_jid.clone(),
                    message_id.clone(),
                )) {
                    self.set_message_association(&chat_jid, &message_id, &label_id, was);
                }
            }
        }
    }

    /// Adopts a chat flag's change report: queued
    /// writes it confirms settle, a contradicting
    /// report supersedes as the server's newer truth.
    fn adopt_chat_flag(&mut self, chat_jid: &str, flag: ChatFlag, reported: bool) {
        let standing =
            queue_adopt(&mut self.pending_chat_flags, &(chat_jid.to_owned(), flag), &reported);
        let painted = standing.unwrap_or(reported);
        self.update_chat(chat_jid, |chat| match flag {
            ChatFlag::Archived => chat.archived = painted,
            ChatFlag::Pinned => chat.pinned = painted,
            ChatFlag::Locked => chat.locked = painted,
        });
    }

    /// Restores a chat flag after its write failed,
    /// when no later write still stands behind it.
    fn restore_chat_flag(&mut self, chat_jid: &str, flag: ChatFlag) {
        if let Some(previous) =
            queue_fail(&mut self.pending_chat_flags, &(chat_jid.to_owned(), flag))
        {
            self.update_chat(chat_jid, |chat| match flag {
                ChatFlag::Archived => chat.archived = previous,
                ChatFlag::Pinned => chat.pinned = previous,
                ChatFlag::Locked => chat.locked = previous,
            });
        }
    }

    /// Adopts a mute change report against the queue:
    /// the flag and its timed end settle together, and
    /// the end counts only while muted, the egui
    /// `apply_mute_changed` rule.
    fn adopt_chat_mute(&mut self, chat_jid: &str, muted: bool, mute_until: i64) {
        let reported = (muted, if muted && mute_until > 0 { mute_until } else { 0 });
        let standing = queue_adopt(&mut self.pending_chat_mutes, &chat_jid.to_owned(), &reported);
        let (painted, until) = standing.unwrap_or(reported);
        if let Some(entry) = self.chats.get_mut(chat_jid) {
            entry.chat.muted = painted;
            entry.mute_until = until;
        }
        self.push_chat_upsert(chat_jid);
    }

    /// Restores the mute standing after its write
    /// failed, flag and timed end together, when no
    /// later write still stands behind it.
    fn restore_chat_mute(&mut self, chat_jid: &str) {
        if let Some((muted, until)) = queue_fail(&mut self.pending_chat_mutes, &chat_jid.to_owned())
        {
            if let Some(entry) = self.chats.get_mut(chat_jid) {
                entry.chat.muted = muted;
                entry.mute_until = until;
            }
            self.push_chat_upsert(chat_jid);
        }
    }

    fn update_chat(&mut self, chat_jid: &str, change: impl FnOnce(&mut Chat)) {
        if let Some(entry) = self.chats.get_mut(chat_jid) {
            change(&mut entry.chat);
            let snapshot = entry.chat.clone();
            self.pending.push(PortEvent::ChatUpserted(snapshot));
        }
    }

    /// The mention badge one chat's unread tail supports,
    /// derived from the filed messages, the egui
    /// `derive_chat_mentions` rule: among the chat's last
    /// `unread` incoming rows, the ones whose mentioned-JID
    /// list names the account. `None` while the count
    /// cannot be known: the account's own addresses are
    /// not known yet, or no row of the chat is filed. A
    /// zero unread is always derivable: the tail is
    /// empty, so the badge is zero.
    fn derive_mention_count(&self, chat_jid: &str, unread: u32) -> Option<u32> {
        if unread == 0 {
            return Some(0);
        }
        if self.own_jid.is_empty() && self.own_lid.is_empty() {
            return None;
        }
        // The meta map keys by (chat, message), so the
        // chat's rows are one range, never a whole-map
        // scan per roster upsert.
        let mut rows: Vec<(&String, &MessageMeta)> = self
            .message_meta
            .range((chat_jid.to_owned(), String::new())..)
            .take_while(|((chat, _), _)| chat == chat_jid)
            .map(|((_, message_id), meta)| (message_id, meta))
            .collect();
        if rows.is_empty() {
            return None;
        }
        rows.sort_by(|a, b| b.1.timestamp.cmp(&a.1.timestamp).then_with(|| b.0.cmp(a.0)));
        let count = rows
            .iter()
            .filter(|(_, meta)| !meta.from_me)
            .take(unread as usize)
            .filter(|(_, meta)| {
                meta.mentions.iter().any(|jid| {
                    (!self.own_jid.is_empty() && jid == &self.own_jid)
                        || (!self.own_lid.is_empty() && jid == &self.own_lid)
                })
            })
            .count();
        Some(count as u32)
    }

    /// Re-derives one chat's mention badge from its
    /// standing unread tail, pushing the upsert only
    /// when the count actually moves: the landing points
    /// are a read change adopting a new tail length, the
    /// own-profile read-back naming the account, and
    /// sync completion filing the seeded tails (a roster
    /// upsert derives in place instead). A chat whose
    /// tail cannot be derived keeps its badge.
    fn refresh_mention_count(&mut self, chat_jid: &str) {
        let Some(unread) = self.chats.get(chat_jid).map(|entry| entry.chat.unread_count) else {
            return;
        };
        let Some(derived) = self.derive_mention_count(chat_jid, unread) else {
            return;
        };
        if self.chats.get(chat_jid).is_some_and(|entry| entry.chat.mention_count != derived) {
            self.update_chat(chat_jid, |chat| chat.mention_count = derived);
        }
    }

    fn refresh_all_mention_counts(&mut self) {
        let chat_jids: Vec<String> = self.chats.keys().cloned().collect();
        for chat_jid in &chat_jids {
            self.refresh_mention_count(chat_jid);
        }
    }

    /// The mute a roster upsert settles on: the flag and
    /// its end ride together, the egui `protect_mute`
    /// rule. An arrival upsert does not learn either
    /// field, so a reported unmuted or zero end must not
    /// unmute a chat this client knows is muted, nor
    /// turn a timed mute indefinite by zeroing its end;
    /// a timed mute whose end already passed is spent
    /// and carries as unmuted, never as a permanent mute
    /// the expiry pass cannot lift. Real unmutes and
    /// re-mutes arrive through MuteChanged, never here.
    fn protect_mute(reported: (bool, i64), known: Option<(bool, i64)>, now: i64) -> (bool, i64) {
        let (mut muted, mut mute_until) = reported;
        if !muted {
            if let Some((known_muted, known_until)) = known {
                let spent = known_until != 0 && known_until <= now;
                muted = known_muted && !spent;
            }
        }
        if mute_until == 0 {
            if let Some((known_muted, known_until)) = known {
                if known_muted && known_until > now {
                    mute_until = known_until;
                }
            }
        }
        (muted, mute_until)
    }

    /// The asserted verification tier for one identity,
    /// folded across every address form the session knows
    /// for the person (the saved-contact alt forms): an
    /// assertion is recorded under the form the envelope
    /// carried, which need not be the form the chat is
    /// keyed by, and entries that disagree resolve to the
    /// lower tier, so the badge stands only on an
    /// unambiguous top-tier assertion and a downgrade
    /// under either form withholds it, the egui
    /// `verified_level_resolve` rule.
    fn verified_level(&self, jid: &str) -> Option<&str> {
        let canonical = self.contact_alt_forms.get(jid).map_or(jid, String::as_str);
        let mut found: Option<&str> = None;
        for (form, level) in &self.verified_levels {
            let form_canonical =
                self.contact_alt_forms.get(form).map_or(form.as_str(), String::as_str);
            if form != jid && form_canonical != canonical {
                continue;
            }
            match found {
                None => found = Some(level.as_str()),
                Some(prev) if prev != level.as_str() && prev == "high" => {
                    found = Some(level.as_str());
                }
                _ => {}
            }
        }
        found
    }

    /// Whether one chat row wears the verified badge, from
    /// the egui sources whole: the bot flag for Meta AI,
    /// the channel record's server flag for a channel, and
    /// the envelope-asserted top tier for a direct chat.
    /// Groups and broadcast lists never badge, and a
    /// certified name alone never does.
    fn chat_verified(&self, jid: &str, kind: LiveChatKind) -> bool {
        if is_meta_ai_jid(jid) {
            return true;
        }
        match kind {
            LiveChatKind::Channel => {
                self.channels.get(jid).is_some_and(|entry| entry.channel.verified)
            }
            LiveChatKind::Dm => self.verified_level(jid) == Some("high"),
            LiveChatKind::Group | LiveChatKind::Broadcast => false,
        }
    }

    /// Files one message envelope's verified assertion:
    /// the certified name into the name book (and the
    /// fetch-once mark, so the row is not re-asked) and
    /// the asserted tier into the level book, then brings
    /// the sender's direct chat row in line, retracting
    /// the badge on a lower tier, the egui upsert rule.
    fn record_verified_assertion(&mut self, live: &LiveMessage) {
        let Some(sender_jid) = &live.sender_jid else { return };
        if let Some(name) = &live.sender_verified_name {
            self.verified_names.insert(sender_jid.clone(), Some(name.clone()));
            self.verified_asked.insert(sender_jid.clone());
        }
        let Some(level) = &live.sender_verified_level else { return };
        self.verified_levels.insert(sender_jid.clone(), level.clone());
        // The direct chat may stand under the sender form
        // or, in a direct conversation, under the chat
        // form the roster keyed it by; refresh both seats
        // the assertion can name.
        let mut seats = vec![sender_jid.clone()];
        if live.chat_jid != *sender_jid
            && !live.chat_jid.ends_with("@g.us")
            && !live.chat_jid.ends_with("@newsletter")
            && !live.chat_jid.ends_with("@broadcast")
        {
            seats.push(live.chat_jid.clone());
        }
        for seat in seats {
            let verified = self.chat_verified(&seat, LiveChatKind::Dm);
            if let Some(entry) = self.chats.get_mut(&seat) {
                if entry.chat.kind == ChatKind::Direct && entry.chat.verified != verified {
                    entry.chat.verified = verified;
                    let snapshot = entry.chat.clone();
                    self.pending.push(PortEvent::ChatUpserted(snapshot));
                }
            }
        }
    }

    fn upsert_chat(&mut self, live: LiveChat) {
        // The status address is never a chat row. A
        // broadcast list is one, under its own kind, the
        // native roster shape.
        if live.jid == STATUS_BROADCAST_JID {
            return;
        }
        let id = self.ids().chat(&live.jid);
        let previous = self.chats.get(&live.jid);
        let favorite = previous.is_some_and(|entry| entry.chat.favorite);
        // The roster row carries no mention count: the
        // badge derives from the filed unread tail, and
        // a tail that cannot be derived yet keeps the
        // standing count capped at the reported unread.
        let mention_count =
            self.derive_mention_count(&live.jid, live.unread).unwrap_or_else(|| {
                previous.map_or(0, |entry| entry.chat.mention_count.min(live.unread))
            });
        let presence = previous.map_or_else(String::new, |entry| entry.presence.clone());
        let typing = previous.is_some_and(|entry| entry.typing);
        let typing_until = previous.and_then(|entry| entry.typing_until);
        // Identity details the roster row does not carry
        // survive its upserts: About, photo and their fetch
        // marks belong to the identity, not the roster row.
        let about = previous.and_then(|entry| entry.chat.about.clone());
        let photo = previous.and_then(|entry| entry.chat.photo.clone());
        let about_asked = previous.is_some_and(|entry| entry.about_asked);
        let avatar_asked = previous.is_some_and(|entry| entry.avatar_asked);
        let avatar_missing = previous.is_some_and(|entry| entry.avatar_missing);
        let picture_id = previous.and_then(|entry| entry.picture_id.clone());
        let (muted, mute_until) = Self::protect_mute(
            (live.muted, live.mute_until),
            previous.map(|entry| (entry.chat.muted, entry.mute_until)),
            now_unix_seconds(),
        );
        let mut entry = ChatEntry {
            chat: Chat {
                id,
                name: if live.title.is_empty() { live.jid.clone() } else { live.title },
                // The wire kind whole: channel and
                // broadcast rows keep their own kind, and
                // a channel's facts also live in the
                // channels cache.
                kind: match live.kind {
                    LiveChatKind::Dm => ChatKind::Direct,
                    LiveChatKind::Group => ChatKind::Group,
                    LiveChatKind::Channel => ChatKind::Channel,
                    LiveChatKind::Broadcast => ChatKind::Broadcast,
                },
                subtitle: String::new(),
                typing,
                about,
                avatar_seed: avatar_seed(&live.jid),
                photo,
                // The Meta AI flag comes from the address
                // alone (bot server or classic assistant
                // number), never the display name.
                meta_ai: is_meta_ai_jid(&live.jid),
                verified: self.chat_verified(&live.jid, live.kind),
                unread_count: live.unread,
                mention_count,
                pinned: live.pinned,
                archived: live.archived,
                muted,
                favorite,
                locked: live.locked,
                blocked: self.blocked_jids.contains(&live.jid),
                disappearing_secs: live.ephemeral_secs,
                last_activity: minutes(live.timestamp),
            },
            preview: live.preview,
            wire_kind: live.kind,
            parent_jid: live.parent_jid,
            is_parent: live.is_parent,
            ephemeral_secs: live.ephemeral_secs,
            mute_until,
            presence,
            typing,
            typing_until,
            about_asked,
            avatar_asked,
            avatar_missing,
            picture_id,
        };
        entry.refresh_subtitle();
        let snapshot = entry.chat.clone();
        self.chats.insert(live.jid, entry);
        self.pending.push(PortEvent::ChatUpserted(snapshot));
    }

    fn upsert_message(&mut self, live: LiveMessage) {
        self.upsert_message_inner(live, None);
    }

    /// One message onto the cache. `archive_flags` stands
    /// for a row paged in from the archive: its flags
    /// state the deleted, starred, pinned, opened and
    /// played standings the wire payload does not carry,
    /// and the filing raises no notification and never
    /// unarchives the chat, the egui archive seed whole.
    /// A wire upsert states none of that.
    fn upsert_message_inner(&mut self, live: LiveMessage, archive_flags: Option<i64>) {
        if live.chat_jid == STATUS_BROADCAST_JID {
            return;
        }
        self.record_verified_assertion(&live);
        let chat_id = self.ids().chat(&live.chat_jid);
        if !self.chats.contains_key(&live.chat_jid) {
            // A message can land before its roster row (history
            // paging, a brand new chat). Keep it addressable
            // under its JID until the upsert names it; the title
            // is the wire identity, never an invented name.
            let entry = ChatEntry {
                chat: Chat {
                    id: chat_id,
                    name: live.chat_jid.clone(),
                    // No roster row yet: the kind reads off
                    // the address server alone, the one
                    // fact the JID itself states.
                    kind: if live.chat_jid.ends_with("@g.us") {
                        ChatKind::Group
                    } else if live.chat_jid.ends_with("@newsletter") {
                        ChatKind::Channel
                    } else if live.chat_jid.ends_with("@broadcast") {
                        ChatKind::Broadcast
                    } else {
                        ChatKind::Direct
                    },
                    subtitle: String::new(),
                    typing: false,
                    about: None,
                    avatar_seed: avatar_seed(&live.chat_jid),
                    photo: None,
                    meta_ai: is_meta_ai_jid(&live.chat_jid),
                    verified: self.chat_verified(&live.chat_jid, live_kind_of(&live.chat_jid)),
                    unread_count: 0,
                    mention_count: 0,
                    pinned: false,
                    archived: false,
                    muted: false,
                    favorite: false,
                    locked: false,
                    blocked: self.blocked_jids.contains(&live.chat_jid),
                    disappearing_secs: 0,
                    last_activity: minutes(live.timestamp),
                },
                preview: String::new(),
                wire_kind: LiveChatKind::Dm,
                parent_jid: None,
                is_parent: false,
                ephemeral_secs: 0,
                mute_until: 0,
                presence: String::new(),
                typing: false,
                typing_until: None,
                about_asked: false,
                avatar_asked: false,
                avatar_missing: false,
                picture_id: None,
            };
            self.chats.insert(live.chat_jid.clone(), entry);
        }
        let id = self.ids().message(&live.chat_jid, &live.id);
        let reply_to =
            live.quoted_id.as_deref().map(|quoted| self.ids().message(&live.chat_jid, quoted));
        if let LiveMessageKind::Order {
            order_id,
            token,
            item_count,
            total_amount_1000,
            currency,
            status,
        } = &live.kind
        {
            // The orders list files from the order
            // message itself; the token stays here as the
            // details fetch's capability.
            self.orders.insert(
                (live.chat_jid.clone(), order_id.clone()),
                OrderEntry {
                    chat_id,
                    item_count: *item_count,
                    total_amount_1000: *total_amount_1000,
                    currency: currency.clone(),
                    status: status.clone(),
                    placed_minutes: minutes(live.timestamp),
                    token: token.clone(),
                },
            );
        }
        let (kind, body) = message_kind_and_body(&live);
        let sender = if live.from_me {
            Sender::Me
        } else {
            Sender::Other(
                live.sender
                    .clone()
                    .or_else(|| live.sender_jid.clone())
                    .unwrap_or_else(|| live.chat_jid.clone()),
            )
        };
        let key = (live.chat_jid.clone(), live.id.clone());
        let is_new = !self.messages.contains_key(&key);
        // Media bytes: the wire thumbnail lands on the
        // message at upsert, except view-once media, whose
        // thumbnail is dropped here and never stored. A
        // re-upsert never downgrades full pixels a fetch
        // already landed back to the thumbnail, and never
        // resurrects bytes on a message that turned
        // view-once.
        let previous_fetch =
            self.message_meta.get(&key).map_or(PhotoFetch::Idle, |meta| meta.photo_fetch);
        let previous_poster_fetch =
            self.message_meta.get(&key).map_or(PhotoFetch::Idle, |meta| meta.poster_fetch);
        let previous_voice_fetch =
            self.message_meta.get(&key).map_or(PhotoFetch::Idle, |meta| meta.voice_fetch);
        // A landed poster is fetched pixels too: it
        // survives a re-upsert whose payload carries no
        // thumbnail, or the tile would stand on its
        // placeholder forever with the poster fetch
        // already settled loaded and never re-asked.
        let media_bytes = if live.view_once {
            None
        } else if previous_fetch == PhotoFetch::Loaded
            || previous_poster_fetch == PhotoFetch::Loaded
        {
            self.messages
                .get(&key)
                .and_then(|message| message.media_bytes.clone())
                .or_else(|| wire_thumbnail(&live))
        } else {
            wire_thumbnail(&live)
        };
        // The document card's announced size rides the
        // wire media size for the document and audio
        // file kinds, the two the card paints.
        let document_size_bytes = match &live.kind {
            LiveMessageKind::Media {
                media: MediaKind::Document | MediaKind::Audio,
                size_bytes,
                ..
            } => *size_bytes,
            _ => 0,
        };
        let voice_secs = match &live.kind {
            LiveMessageKind::Media {
                media: MediaKind::Voice | MediaKind::Audio, seconds, ..
            } => *seconds,
            _ => 0,
        };
        // The played record is this client's own: a
        // re-upsert never unplays a note it already
        // heard.
        let voice_played = self.messages.get(&key).is_some_and(|message| message.voice_played)
            || archive_flags.is_some_and(|flags| flags & 128 != 0);
        // The opened receipt is a session fact the wire
        // upsert does not carry: a re-upsert never unopens
        // a view-once message its receipt already spent.
        let view_once_opened = live.view_once
            && (self.messages.get(&key).is_some_and(|message| message.view_once_opened)
                || archive_flags.is_some_and(|flags| flags & 32 != 0));
        let video_secs = match &live.kind {
            LiveMessageKind::Media { media: MediaKind::Video, seconds, .. } => *seconds,
            _ => 0,
        };
        // A fetched source survives a re-upsert, and a
        // message that turned view-once loses it whole:
        // sealed content keeps no playable copy here.
        let (video_source, video_fetch) = if live.view_once {
            (None, crate::model::StatusMediaFetch::Ready)
        } else {
            self.messages
                .get(&key)
                .map_or((None, crate::model::StatusMediaFetch::Idle), |message| {
                    (message.video_source.clone(), message.video_fetch)
                })
        };
        // A loaded fetch with no bytes standing is not
        // loaded at all: settle it back to idle so the
        // next shown row asks again instead of trusting
        // a state whose pixels are gone.
        let settled_fetch = |fetch: PhotoFetch| {
            if live.view_once || (fetch == PhotoFetch::Loaded && media_bytes.is_none()) {
                PhotoFetch::Idle
            } else {
                fetch
            }
        };
        let photo_fetch = settled_fetch(previous_fetch);
        let poster_fetch = settled_fetch(previous_poster_fetch);
        // The poll and event standings this upsert
        // carries, with the ballot tables they aggregate
        // from. An archive-loaded upsert states the
        // aggregated tally and its ballots whole; a
        // creation payload states neither, so a
        // re-upsert of a poll or event this session
        // already watched collect votes or answers keeps
        // the standing tally instead of resetting it,
        // the voice-played preservation rule.
        let previous_poll = self.messages.get(&key).and_then(|m| m.poll.clone());
        let previous_event = self.messages.get(&key).and_then(|m| m.event.clone());
        let (poll_standing, poll_ballots) = match &live.kind {
            LiveMessageKind::Poll { question, options, multiple, my_votes, correct } => {
                // My own ballot lives in my_votes alone:
                // an archive table that also carries my
                // address must not list me twice or count
                // me beside myself, the egui voter split.
                let ballots: Vec<(String, Vec<usize>)> = if live.poll_ballots.is_empty() {
                    self.message_meta
                        .get(&key)
                        .map_or_else(Vec::new, |meta| meta.poll_ballots.clone())
                } else {
                    live.poll_ballots.clone()
                }
                .into_iter()
                .filter(|(voter, _)| !self.is_own_address(voter))
                .collect();
                let mut standing = PollMessage {
                    question: question.clone(),
                    options: options.clone(),
                    multiple: *multiple,
                    my_votes: my_votes.clone(),
                    correct: *correct,
                    voters: Vec::new(),
                };
                if let Some(previous) = &previous_poll {
                    // Preservation is whole or not at
                    // all: only a bare re-upsert (no
                    // tally, no ballots) keeps the
                    // standing tally and my ballot. An
                    // upsert that states a tally without
                    // me states my retraction too, and
                    // reviving my ballot beside it would
                    // double count me at the next
                    // recompute.
                    let bare = standing.total_votes() == 0 && live.poll_ballots.is_empty();
                    if bare && previous.total_votes() > 0 {
                        standing.options = previous.options.clone();
                    }
                    if bare && standing.my_votes.is_empty() {
                        standing.my_votes = previous.my_votes.clone();
                    }
                }
                standing.voters = ballots
                    .iter()
                    .map(|(voter, picks)| (self.voter_label(voter), picks.clone()))
                    .collect();
                (Some(standing), ballots)
            }
            _ => (None, Vec::new()),
        };
        let (event_standing_value, event_ballots) = match &live.kind {
            LiveMessageKind::Event {
                name,
                description,
                start_time,
                end_time,
                location,
                join_link,
                scheduled_call,
                extra_guests,
                canceled,
                my_rsvp,
                going,
                maybe,
                not_going,
            } => {
                let ballots: Vec<(String, WireRsvp)> = if live.event_ballots.is_empty() {
                    self.message_meta
                        .get(&key)
                        .map_or_else(Vec::new, |meta| meta.event_ballots.clone())
                } else {
                    live.event_ballots.clone()
                }
                .into_iter()
                .filter(|(responder, _)| !self.is_own_address(responder))
                .collect();
                let mut standing = event_standing(
                    name.clone(),
                    description.clone(),
                    *start_time,
                    *end_time,
                    location.clone(),
                    join_link.clone(),
                    *scheduled_call,
                    *extra_guests,
                    *canceled,
                    my_rsvp.map(rsvp_from_wire),
                    *going,
                    *maybe,
                    *not_going,
                );
                if let Some(previous) = &previous_event {
                    // The poll rule whole: only a bare
                    // re-upsert (no tally, no ballots)
                    // keeps the standing tally and my
                    // answer; a stated tally without me
                    // is my retraction stated, and the
                    // two never mix into a hybrid.
                    let bare = standing.going + standing.maybe + standing.not_going == 0
                        && live.event_ballots.is_empty();
                    if bare && previous.going + previous.maybe + previous.not_going > 0 {
                        standing.going = previous.going;
                        standing.maybe = previous.maybe;
                        standing.not_going = previous.not_going;
                    }
                    if bare && standing.my_rsvp.is_none() {
                        standing.my_rsvp = previous.my_rsvp;
                    }
                    // The guest count is this client's own
                    // stepper state; no upsert states it.
                    standing.my_guests = previous.my_guests;
                }
                (Some(standing), ballots)
            }
            _ => (None, Vec::new()),
        };
        // Voice bytes live in the shell cache, not on
        // the message, so a loaded mark stands as the
        // fetch-once record; only view-once resets it.
        let voice_fetch = if live.view_once { PhotoFetch::Idle } else { previous_voice_fetch };
        let (display_body, mention_spans) = self.mention_display(&body, &live.mentions);
        let message = Message {
            id,
            chat_id,
            sender,
            kind,
            body,
            display_body,
            mention_spans,
            document_name: live.document_name.clone(),
            document_size_bytes,
            document_page_count: live.document_page_count,
            sent_at: minutes(live.timestamp),
            status: delivery_status(live.delivery, live.from_me),
            starred: live.starred || archive_flags.is_some_and(|flags| flags & 8 != 0),
            pinned: live.pinned || archive_flags.is_some_and(|flags| flags & 16 != 0),
            forwarded: live.forwarded,
            forwarding_score: live.forwarding_score,
            // The wire upsert carries no deleted flag; a
            // tombstone this session already stands never
            // un-deletes on a re-upsert.
            deleted: self.messages.get(&key).is_some_and(|message| message.deleted)
                || archive_flags.is_some_and(|flags| flags & 4 != 0),
            reply_to,
            quoted_sender: live.quoted_sender.clone(),
            // A loaded original that stands deleted or
            // view-once states no excerpt here; the bubble
            // paints its sealed-safe preview instead. An
            // original outside the window keeps the wire
            // excerpt, already filtered at the backend
            // boundary for sealed and revoked payloads.
            quoted_body: match live.quoted_id.as_deref() {
                Some(quoted)
                    if self
                        .messages
                        .get(&(live.chat_jid.clone(), quoted.to_owned()))
                        .is_some_and(|original| original.deleted || original.view_once) =>
                {
                    None
                }
                _ => live.quoted_body.clone(),
            },
            reactions: live.reactions.clone(),
            my_reaction: live.my_reaction.clone(),
            media_bytes,
            view_once: live.view_once,
            view_once_opened,
            edited: live.edited,
            voice_secs,
            voice_waveform: live
                .voice_waveform
                .as_ref()
                .filter(|waveform| !waveform.is_empty())
                .map(|waveform| Arc::from(waveform.as_slice())),
            voice_played,
            video_secs,
            gif_playback: live.gif_playback,
            video_source,
            video_fetch,
            poll: poll_standing,
            contact: match &live.kind {
                LiveMessageKind::Contact { name, phone } => {
                    Some(ContactMessage { name: name.clone(), phone: phone.clone() })
                }
                _ => None,
            },
            event: event_standing_value,
            order: match &live.kind {
                LiveMessageKind::Order {
                    order_id,
                    item_count,
                    total_amount_1000,
                    currency,
                    status,
                    ..
                } => Some(crate::model::OrderMessage {
                    order_id: order_id.clone(),
                    item_count: *item_count,
                    total_amount_1000: *total_amount_1000,
                    currency: currency.clone(),
                    status: status.clone(),
                }),
                _ => None,
            },
            // The preview the sender attached rides the
            // upsert whole; a re-upsert that states none
            // keeps the standing card, the voice-played
            // preservation rule, so an edit or receipt
            // echo cannot strip the embed.
            link_preview: live.link_preview.as_ref().map(link_preview_from_wire).or_else(|| {
                self.messages.get(&key).and_then(|message| message.link_preview.clone())
            }),
            notice: match &live.kind {
                LiveMessageKind::Notice(kind) => Some(notice_kind_from_wire(*kind)),
                _ => None,
            },
        };
        let reaction_actors = self
            .message_meta
            .get(&key)
            .map_or_else(BTreeMap::new, |meta| meta.reaction_actors.clone());
        self.message_meta.insert(
            key.clone(),
            MessageMeta {
                sender_jid: live.sender_jid.clone(),
                from_me: live.from_me,
                timestamp: live.timestamp,
                is_photo: matches!(
                    live.kind,
                    LiveMessageKind::Media { media: MediaKind::Photo, .. }
                ),
                view_once: live.view_once,
                // The reference is key material: a view-once
                // photo keeps none, so nothing here can
                // fetch it later by accident.
                photo_ref: if live.view_once { None } else { live.photo_ref.clone() },
                photo_fetch,
                is_voice: matches!(
                    live.kind,
                    LiveMessageKind::Media { media: MediaKind::Voice, .. }
                ),
                voice_ref: if live.view_once { None } else { live.voice_ref.clone() },
                is_video: matches!(
                    live.kind,
                    LiveMessageKind::Media { media: MediaKind::Video, .. }
                ),
                video_ref: if live.view_once { None } else { live.video_ref.clone() },
                poster_ref: if live.view_once { None } else { live.poster_ref.clone() },
                poster_fetch,
                voice_fetch,
                server_id: live.server_id,
                // The channel poll meta derives from the
                // message standing itself, preservation
                // included, so the channel surface and
                // the conversation card can never state
                // different tallies for one poll.
                poll: message.poll.as_ref().map(|standing| ChannelPoll {
                    question: standing.question.clone(),
                    options: standing
                        .options
                        .iter()
                        .enumerate()
                        .map(|(index, (label, votes))| ChannelPollOption {
                            label: label.clone(),
                            votes: *votes,
                            selected: standing.my_votes.contains(&index),
                        })
                        .collect(),
                    multiple: standing.multiple,
                }),
                reactions: live.reactions.clone(),
                my_reaction: live.my_reaction.clone(),
                views: live.views_count,
                reaction_actors,
                poll_ballots,
                event_ballots,
                mentions: live.mentions.clone(),
            },
        );
        self.messages.insert(key.clone(), message.clone());
        self.register_rich_secret(&live);
        // A stub notice is not a participant message:
        // it never notifies and never counts unread,
        // the backend contract. The one-time passcode
        // notice is a real message and still does.
        let stub_notice = matches!(
            live.kind,
            LiveMessageKind::Notice(kind) if kind != LiveNoticeKind::OneTimeCode
        );
        if archive_flags.is_none() && is_new && !live.from_me && !stub_notice {
            // The notification history gate, decided here
            // where the wire stamp and the connect stamp
            // both stand in seconds: catch-up never pops up.
            let live_now = !crate::platform::is_history(live.timestamp, self.connected_at);
            let mentions_me = live.mentions.iter().any(|jid| {
                (!self.own_jid.is_empty() && jid == &self.own_jid)
                    || (!self.own_lid.is_empty() && jid == &self.own_lid)
            });
            self.pending.push(PortEvent::MessageReceived {
                message: Box::new(message),
                live: live_now,
                mentions_me,
            });
        }
        if let Some(entry) = self.chats.get_mut(&live.chat_jid) {
            let activity = minutes(live.timestamp);
            if activity > entry.chat.last_activity {
                entry.chat.last_activity = activity;
            }
        }
        // Keep chats archived off: a new incoming
        // message brings an archived chat back to the
        // main list, the WhatsApp rule the egui
        // upsert applies. The switch persisted and
        // painted in Settings > Chats history; this
        // is the seam it drives. Own messages never
        // unarchive here: sending already settles the
        // row through the send path.
        if archive_flags.is_none()
            && !live.from_me
            && !self.settings.keep_chats_archived
            && self.chats.get(&live.chat_jid).is_some_and(|entry| entry.chat.archived)
        {
            self.update_chat(&live.chat_jid, |chat| chat.archived = false);
        }
    }

    /// The mention display body and spans for one upsert:
    /// each mentioned JID's `@<user>` in the raw body reads
    /// as `@<display name>` from the identity book, the
    /// formatted number when the book cannot name a phone
    /// JID, and a masked span for a LID, the egui
    /// substitution rule. No mentions, no display body, and
    /// no span ever stands for text the wire did not tag.
    fn mention_display(
        &self,
        body: &str,
        mentions: &[String],
    ) -> (Option<String>, Vec<crate::model::MentionSpan>) {
        if mentions.is_empty() {
            return (None, Vec::new());
        }
        let replacement = |jid: &str| -> Option<String> {
            let user = jid.split('@').next().unwrap_or(jid);
            if user.is_empty() {
                return None;
            }
            let name = self
                .saved_contacts
                .get(jid)
                .or_else(|| self.names.get(jid))
                .filter(|name| !name.is_empty());
            match name {
                Some(name) => Some(format!("@{name}")),
                None if jid.ends_with("@s.whatsapp.net") => Some(format!("@+{user}")),
                None if jid.ends_with("@lid") => {
                    Some("@\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}".to_owned())
                }
                None => None,
            }
        };
        let mut replacements: Vec<(String, String)> = Vec::new();
        for jid in mentions {
            let user = jid.split('@').next().unwrap_or(jid);
            if replacements.iter().any(|(standing, _)| standing == user) {
                continue;
            }
            if let Some(text) = replacement(jid) {
                replacements.push((user.to_owned(), text));
            }
        }
        // A span stands only where a substitution really
        // landed, at the exact range it landed.
        let (display, spans) = substitute_mentions(body, &replacements);
        if spans.is_empty() {
            return (None, Vec::new());
        }
        (Some(display), spans)
    }

    /// The display label for one voter or responder
    /// address: a saved contact or roster name wins,
    /// else the formatted number or masked identifier,
    /// never a raw JID, the egui voter resolution.
    fn voter_label(&self, jid: &str) -> String {
        let roster = self.saved_contacts.get(jid).map(String::as_str).or_else(|| {
            self.chats.get(jid).map(|entry| entry.chat.name.as_str()).filter(|name| *name != jid)
        });
        person_label(roster, "", jid)
    }

    /// Releases the poll and event state the ended
    /// session owned, the egui `release_in_flight_state`
    /// rule: the pending vote, answer, edit and channel
    /// vote snapshots are settled only by that session's
    /// outcome events, so a survivor would be spent by
    /// the next session's first failure and roll back to
    /// a standing it never made; the registered-secret
    /// ledger goes too, so a restarted backend is handed
    /// the archive secrets again on the next upsert, the
    /// egui per-session registration.
    fn release_rich_session_state(&mut self) {
        self.pending_poll_votes.clear();
        self.pending_event_rsvps.clear();
        self.pending_event_edits.clear();
        self.pending_channel_votes.clear();
        self.registered_secrets.clear();
    }

    /// Hands one poll or event creation secret the
    /// upsert carried back to the backend, once per
    /// message this session, so a poll or event from
    /// an earlier session stays votable and its
    /// incoming votes stay decryptable, the egui
    /// archive registration. Registering is silent;
    /// a dead worker simply never hears it and the
    /// vote itself answers with its failure event.
    fn register_rich_secret(&mut self, live: &LiveMessage) {
        let key = (live.chat_jid.clone(), live.id.clone());
        if self.registered_secrets.contains(&key) {
            return;
        }
        let command = match &live.kind {
            LiveMessageKind::Poll { options, .. } => {
                let (Some(secret), Some(creator)) = (&live.poll_secret, &live.poll_creator) else {
                    return;
                };
                WireCommand::RegisterPollSecret {
                    chat_jid: live.chat_jid.clone(),
                    message_id: live.id.clone(),
                    creator_jid: creator.clone(),
                    secret: secret.clone(),
                    options: options.iter().map(|(label, _)| label.clone()).collect(),
                }
            }
            LiveMessageKind::Event { .. } => {
                let (Some(secret), Some(creator)) = (&live.event_secret, &live.event_creator)
                else {
                    return;
                };
                WireCommand::RegisterEventSecret {
                    chat_jid: live.chat_jid.clone(),
                    message_id: live.id.clone(),
                    creator_jid: creator.clone(),
                    secret: secret.clone(),
                }
            }
            _ => return,
        };
        if self.send(command).is_ok() {
            self.registered_secrets.insert(key);
        }
    }

    /// Announces one poll or event standing change to
    /// the shell, which repaints from the snapshot.
    fn push_message_changed(&mut self, chat_jid: &str, message_id: &str) {
        let chat_id = self.ids().chat(chat_jid);
        let port_id = self.ids().message(chat_jid, message_id);
        self.pending.push(PortEvent::MessageChanged { chat_id, message_id: port_id });
    }

    /// Rebuilds one message's poll standing from its
    /// channel poll meta, so a channel vote cast from
    /// either surface paints the same card. Quiz and
    /// voter rows the channel contract does not carry
    /// keep their standing values.
    fn sync_message_poll(&mut self, key: &(String, String)) {
        let Some(channel_poll) = self.message_meta.get(key).and_then(|meta| meta.poll.clone())
        else {
            return;
        };
        if let Some(message) = self.messages.get_mut(key) {
            let correct = message.poll.as_ref().and_then(|poll| poll.correct);
            let voters = message.poll.as_ref().map_or_else(Vec::new, |poll| poll.voters.clone());
            message.poll = Some(PollMessage {
                question: channel_poll.question.clone(),
                options: channel_poll
                    .options
                    .iter()
                    .map(|option| (option.label.clone(), option.votes))
                    .collect(),
                multiple: channel_poll.multiple,
                my_votes: channel_poll
                    .options
                    .iter()
                    .enumerate()
                    .filter(|(_, option)| option.selected)
                    .map(|(index, _)| index)
                    .collect(),
                correct,
                voters,
            });
        }
    }

    /// Applies one decrypted poll vote: the voter's
    /// whole current selection replaces their previous
    /// ballot through the shared core aggregation, so
    /// counts move by the difference only and
    /// re-applying the same ballot is a no-op. A poll
    /// this session does not hold is left alone; its
    /// archive copy is the history lane's to settle.
    fn apply_poll_vote(
        &mut self,
        chat_jid: &str,
        message_id: &str,
        voter: &str,
        from_me: bool,
        selected: &[usize],
    ) {
        let key = (chat_jid.to_owned(), message_id.to_owned());
        // My ballot stands in my_votes alone, so an own
        // address seeded before my identity was known
        // never counts beside myself here either.
        let raw_ballots: Vec<(String, Vec<usize>)> =
            self.message_meta.get(&key).map_or_else(Vec::new, |meta| meta.poll_ballots.clone());
        let ballots: Vec<(String, Vec<usize>)> =
            raw_ballots.iter().filter(|(voter, _)| !self.is_own_address(voter)).cloned().collect();
        let Some(message) = self.messages.get_mut(&key) else {
            return;
        };
        let Some(poll) = &mut message.poll else {
            return;
        };
        let tally = core::rich::apply_poll_ballot(
            &poll.options,
            &poll.my_votes,
            &ballots,
            voter,
            from_me,
            selected,
        );
        if tally.options == poll.options
            && tally.my_votes == poll.my_votes
            && tally.ballots == raw_ballots
        {
            return;
        }
        poll.options = tally.options;
        poll.my_votes = tally.my_votes;
        let voters: Vec<(String, Vec<usize>)> = tally
            .ballots
            .iter()
            .map(|(voter, picks)| (self.voter_label(voter), picks.clone()))
            .collect();
        if let Some(message) = self.messages.get_mut(&key) {
            if let Some(poll) = &mut message.poll {
                poll.voters = voters;
            }
        }
        if let Some(meta) = self.message_meta.get_mut(&key) {
            meta.poll_ballots = tally.ballots;
        }
        self.push_message_changed(chat_jid, message_id);
    }

    /// Applies one decrypted event response, the poll
    /// vote's counterpart: the responder's whole
    /// current answer replaces their previous one and
    /// the tallies recompute from the ballots plus my
    /// own. My guest count moves only on my own answer
    /// stating one.
    fn apply_event_response(
        &mut self,
        chat_jid: &str,
        message_id: &str,
        responder: &str,
        from_me: bool,
        response: WireRsvp,
        guests: Option<i32>,
    ) {
        let key = (chat_jid.to_owned(), message_id.to_owned());
        let ballots: Vec<(String, core::model::EventRsvp)> =
            self.message_meta.get(&key).map_or_else(Vec::new, |meta| {
                meta.event_ballots
                    .iter()
                    .filter(|(responder, _)| !self.is_own_address(responder))
                    .map(|(responder, answer)| {
                        (responder.clone(), rsvp_to_core(rsvp_from_wire(*answer)))
                    })
                    .collect()
            });
        let Some(message) = self.messages.get_mut(&key) else {
            return;
        };
        let Some(event) = &mut message.event else {
            return;
        };
        let tally = core::rich::apply_event_response(
            event.my_rsvp.map(rsvp_to_core),
            &ballots,
            responder,
            from_me,
            rsvp_to_core(rsvp_from_wire(response)),
        );
        let changed = tally.going != event.going
            || tally.maybe != event.maybe
            || tally.not_going != event.not_going
            || tally.my_rsvp.map(rsvp_from_core) != event.my_rsvp
            || (from_me && guests.is_some_and(|guests| guests.max(0) != event.my_guests));
        event.going = tally.going;
        event.maybe = tally.maybe;
        event.not_going = tally.not_going;
        event.my_rsvp = tally.my_rsvp.map(rsvp_from_core);
        if from_me {
            if let Some(guests) = guests {
                event.my_guests = guests.max(0);
            }
        }
        if let Some(meta) = self.message_meta.get_mut(&key) {
            meta.event_ballots = tally
                .ballots
                .iter()
                .map(|(responder, answer)| {
                    (responder.clone(), rsvp_to_wire(rsvp_from_core(*answer)))
                })
                .collect();
        }
        if changed {
            self.push_message_changed(chat_jid, message_id);
        }
    }

    /// Retracts my own event answer whole, the
    /// rollback when a first response never landed:
    /// my answer and guest count clear and the tallies
    /// recompute from the remaining ballots.
    fn apply_event_retraction(&mut self, chat_jid: &str, message_id: &str) {
        let key = (chat_jid.to_owned(), message_id.to_owned());
        let ballots: Vec<(String, core::model::EventRsvp)> =
            self.message_meta.get(&key).map_or_else(Vec::new, |meta| {
                meta.event_ballots
                    .iter()
                    .filter(|(responder, _)| !self.is_own_address(responder))
                    .map(|(responder, answer)| {
                        (responder.clone(), rsvp_to_core(rsvp_from_wire(*answer)))
                    })
                    .collect()
            });
        let Some(message) = self.messages.get_mut(&key) else {
            return;
        };
        let Some(event) = &mut message.event else {
            return;
        };
        let tally = core::rich::retract_event_response(&ballots);
        event.going = tally.going;
        event.maybe = tally.maybe;
        event.not_going = tally.not_going;
        event.my_rsvp = None;
        event.my_guests = 0;
        self.push_message_changed(chat_jid, message_id);
    }

    /// Applies one event edit whole (mine confirmed, a
    /// peer's, or a rollback snapshot), keeping my
    /// answer, guest count and the tallies the ballots
    /// already earned, the egui keep rule.
    fn apply_event_fields(&mut self, chat_jid: &str, message_id: &str, fields: EventMessage) {
        let key = (chat_jid.to_owned(), message_id.to_owned());
        let Some(message) = self.messages.get_mut(&key) else {
            return;
        };
        if message.event.is_none() {
            return;
        }
        let previous = message.event.clone().unwrap_or_default();
        let mut next = fields;
        next.my_rsvp = previous.my_rsvp;
        next.my_guests = previous.my_guests;
        next.going = previous.going;
        next.maybe = previous.maybe;
        next.not_going = previous.not_going;
        if next == previous {
            return;
        }
        message.body = next.name.clone();
        message.event = Some(next);
        self.push_message_changed(chat_jid, message_id);
        self.push_chat_upsert(chat_jid);
    }

    /// A receipt addressed to the status broadcast: the
    /// egui `apply_status_receipt` rule whole. A read
    /// receipt names one of my statuses and its actor is
    /// the viewer (the library's status addressing puts
    /// the viewer in the sender slot): the viewer joins
    /// the update's viewed-by list, a repeat view
    /// refreshing the time instead of double-counting,
    /// and a replayed older time never moves it back. A
    /// read-self receipt is my own view from another
    /// device: the named feed statuses count as seen
    /// here too, so opening one sends no second receipt.
    /// Delivered and played carry no view signal.
    fn apply_status_receipt(
        &mut self,
        message_ids: &[String],
        kind: ReceiptKind,
        actor: Option<&str>,
        at: i64,
    ) {
        match kind {
            ReceiptKind::ReadSelf => {
                for wire_id in message_ids {
                    if let Some(entry) = self.statuses.get_mut(wire_id) {
                        if !entry.status.seen {
                            entry.status.seen = true;
                            let status_id = entry.status.id;
                            self.pending.push(PortEvent::StatusSeen(status_id));
                        }
                    }
                }
            }
            ReceiptKind::Read => {
                let Some(actor) = actor else { return };
                for wire_id in message_ids {
                    let Some(entry) = self.own_statuses.get_mut(wire_id) else {
                        continue;
                    };
                    let viewed_at = minutes(at);
                    match entry.status.viewers.iter_mut().find(|v| v.address == actor) {
                        Some(slot) => {
                            if viewed_at <= slot.viewed_at {
                                continue;
                            }
                            slot.viewed_at = viewed_at;
                        }
                        None => entry
                            .status
                            .viewers
                            .push(StatusViewer { address: actor.to_owned(), viewed_at }),
                    }
                    let snapshot = entry.status.clone();
                    self.pending.push(PortEvent::OwnStatusChanged(snapshot));
                }
            }
            _ => {}
        }
    }

    /// One other actor's reaction on a status: the
    /// per-actor map settles (empty clears), the tally
    /// recounts in actor order so it never shuffles
    /// between paints, and an own
    /// update repaints through `OwnStatusChanged`, a
    /// feed update through `StatusChanged`.
    fn apply_status_reaction_tally(&mut self, wire_id: &str, actor: &str, emoji: &str) {
        let own = self.own_statuses.contains_key(wire_id);
        let Some(entry) =
            self.own_statuses.get_mut(wire_id).or_else(|| self.statuses.get_mut(wire_id))
        else {
            return;
        };
        if emoji.is_empty() {
            entry.reaction_actors.remove(actor);
        } else {
            entry.reaction_actors.insert(actor.to_owned(), emoji.to_owned());
        }
        let mut counts: Vec<(String, u32)> = Vec::new();
        for standing in entry.reaction_actors.values() {
            if let Some((_, count)) = counts.iter_mut().find(|(e, _)| e == standing) {
                *count += 1;
            } else {
                counts.push((standing.clone(), 1));
            }
        }
        if entry.status.reactions == counts {
            return;
        }
        entry.status.reactions = counts;
        let snapshot = entry.status.clone();
        self.pending.push(if own {
            PortEvent::OwnStatusChanged(snapshot)
        } else {
            PortEvent::StatusChanged(snapshot)
        });
    }

    fn apply_receipt(
        &mut self,
        chat_jid: &str,
        message_ids: &[String],
        kind: ReceiptKind,
        at: i64,
        actor: Option<&str>,
    ) {
        // File the history first, the egui order: the
        // log records what the wire said even for a
        // message the cache no longer holds, and the
        // panel derives its rows from exactly this.
        let model_kind = match kind {
            ReceiptKind::Sent => ModelReceiptKind::Sent,
            ReceiptKind::Delivered => ModelReceiptKind::Delivered,
            ReceiptKind::Read => ModelReceiptKind::Read,
            ReceiptKind::Played => ModelReceiptKind::Played,
            ReceiptKind::ReadSelf => ModelReceiptKind::ReadSelf,
            ReceiptKind::PlayedSelf => ModelReceiptKind::PlayedSelf,
        };
        for message_id in message_ids {
            let id = self.ids().message(chat_jid, message_id);
            crate::msginfo::push_receipt(
                &mut self.receipt_log,
                &mut self.receipt_log_order,
                id,
                MessageReceipt {
                    kind: model_kind,
                    at_minutes: minutes(at),
                    actor: actor.map(str::to_owned),
                },
            );
        }
        let mut status = match kind {
            ReceiptKind::Sent => MessageStatus::Sent,
            ReceiptKind::Delivered => MessageStatus::Delivered,
            // Played proves the peer opened the note,
            // which is past read: the ticks rise to Read,
            // the egui receipt rule, in a DM and under
            // the group cap below alike.
            ReceiptKind::Read
            | ReceiptKind::ReadSelf
            | ReceiptKind::Played
            | ReceiptKind::PlayedSelf => MessageStatus::Read,
        };
        // Group correctness, the egui cap: one member's
        // named Read is not everyone's, so the ticks
        // advance to Delivered at most; Read in a group
        // is the aggregate the library reports without
        // a single actor. The panel still names the
        // reader from the log above.
        let self_receipt = matches!(kind, ReceiptKind::ReadSelf | ReceiptKind::PlayedSelf);
        if status == MessageStatus::Read
            && actor.is_some()
            && !self_receipt
            && self.chats.get(chat_jid).is_some_and(|entry| entry.chat.is_group())
        {
            status = MessageStatus::Delivered;
        }
        for message_id in message_ids {
            if let Some(message) = self.messages.get_mut(&(chat_jid.to_owned(), message_id.clone()))
            {
                // Receipts only ever move a message forward.
                if status_rank(status) > status_rank(message.status) {
                    message.status = status;
                }
                // Played on another of the account's own
                // devices: the note is heard, so the
                // unplayed dot leaves here too.
                if kind == ReceiptKind::PlayedSelf {
                    message.voice_played = true;
                }
                // The opened receipt: a `played` or
                // `played-self` receipt naming a view-once
                // message is the phone reporting that the
                // view was spent, to the sender (`played`)
                // or to the account's own linked devices
                // (`played-self`). A read receipt proves
                // only that the chat was seen, never that
                // the sealed media was opened, so it does
                // not spend the view here.
                if message.view_once
                    && matches!(kind, ReceiptKind::Played | ReceiptKind::PlayedSelf)
                {
                    message.view_once_opened = true;
                }
            }
        }
        if matches!(kind, ReceiptKind::ReadSelf | ReceiptKind::PlayedSelf) {
            // Read on another of the account's own devices: the
            // chat's unread state follows.
            self.update_chat(chat_jid, |chat| chat.set_unread_count(0));
        }
    }

    fn upsert_status(&mut self, live: LiveStatus) {
        // Own statuses file apart from the feed, under
        // the My status surface; the feed list stays other
        // people's updates, like the demo data.
        let id = self.ids().status(&live.id);
        let previous = if live.from_me {
            self.own_statuses.get(&live.id)
        } else {
            self.statuses.get(&live.id)
        };
        let seen = live.from_me || previous.is_some_and(|entry| entry.status.seen);
        // A redelivery replaces the entry by id, keeping
        // bytes already fetched (or an own post's local
        // copy) and a failed fetch's standing, so the
        // viewer never loses pixels it already holds.
        let kept_bytes = previous.and_then(|entry| entry.status.media_bytes.clone());
        let kept_video_source = previous.and_then(|entry| entry.status.video_source.clone());
        let kept_fetch = previous.map(|entry| entry.status.media_fetch);
        // Viewers and the per-actor reaction map are
        // session facts no redelivery carries: they stand
        // across it, and a tally counted from standing
        // actors outranks the redelivered summary.
        let kept_viewers = previous.map_or_else(Vec::new, |entry| entry.status.viewers.clone());
        let kept_actors =
            previous.map_or_else(BTreeMap::new, |entry| entry.reaction_actors.clone());
        let kept_tally = previous
            .filter(|entry| !entry.reaction_actors.is_empty())
            .map(|entry| entry.status.reactions.clone());
        let (kind, caption) = match &live.kind {
            LiveMessageKind::Media { media, caption, seconds, .. } => {
                let kind = match media {
                    MediaKind::Photo | MediaKind::Sticker => StatusKind::Photo,
                    MediaKind::Video => StatusKind::Video { seconds: *seconds },
                    MediaKind::Voice | MediaKind::Audio => StatusKind::Voice { seconds: *seconds },
                    MediaKind::Document => StatusKind::Other(live.body.clone()),
                };
                (kind, caption.clone())
            }
            LiveMessageKind::Other(label) | LiveMessageKind::Unsupported(label) => {
                (StatusKind::Other(label.clone()), String::new())
            }
            _ => (
                StatusKind::Text { background_argb: live.background_argb, font: 0 },
                live.body.clone(),
            ),
        };
        let thumbnail = match &kind {
            StatusKind::Photo => live.photo_thumbnail.as_deref(),
            StatusKind::Video { .. } => live.video_thumbnail.as_deref(),
            _ => None,
        }
        .filter(|bytes| !bytes.is_empty())
        .map(|bytes| -> PhotoBytes { std::sync::Arc::from(bytes) });
        let media_fetch = if kept_bytes.is_some()
            || kept_video_source.is_some()
            || matches!(
                kind,
                StatusKind::Text { .. } | StatusKind::Voice { .. } | StatusKind::Other(_)
            ) {
            StatusMediaFetch::Ready
        } else {
            kept_fetch.unwrap_or(StatusMediaFetch::Idle)
        };
        let entry = StatusEntry {
            status: StatusUpdate {
                id,
                author: if live.from_me {
                    // The wire names no author for an own
                    // status (`author_name` is `None` by
                    // contract); the row is this account.
                    "You".to_owned()
                } else {
                    live.author_name.clone().unwrap_or_else(|| live.author_jid.clone())
                },
                author_address: if live.from_me {
                    self.own_jid.clone()
                } else {
                    live.author_jid.clone()
                },
                kind,
                caption,
                media_bytes: kept_bytes,
                thumbnail,
                media_fetch,
                video_source: kept_video_source,
                reactions: kept_tally.unwrap_or_else(|| live.reactions.clone()),
                viewers: kept_viewers,
                posted_at: minutes(live.timestamp),
                seen,
                author_muted: !live.from_me && self.muted_status_authors.contains(&live.author_jid),
                own: live.from_me,
                my_reaction: self
                    .statuses
                    .get(&live.id)
                    .and_then(|entry| entry.status.my_reaction)
                    .filter(|_| self.pending_status_reactions.contains_key(&live.id))
                    .or_else(|| live.my_reaction.as_deref().and_then(|emoji| emoji.chars().next())),
            },
            author_jid: live.author_jid,
            photo_ref: live.photo_ref,
            video_ref: live.video_ref,
            reaction_actors: kept_actors,
        };
        if live.from_me {
            let snapshot = entry.status.clone();
            self.own_statuses.insert(live.id, entry);
            self.pending.push(PortEvent::OwnStatusChanged(snapshot));
        } else {
            // The new-post signal, decided here where the
            // held set and the connect stamp both stand: an
            // id the feed does not hold yet is a new post,
            // a redelivery of a held id is not, and media
            // bytes or a seen receipt ride their own paths
            // above, never this one. Catch-up stamped
            // before this connection came up is history and
            // never pops up, the message rule.
            let is_new = previous.is_none();
            let live_now = !crate::platform::is_history(live.timestamp, self.connected_at);
            let snapshot = entry.status.clone();
            self.statuses.insert(live.id, entry);
            if is_new {
                self.pending.push(PortEvent::StatusReceived { status: snapshot, live: live_now });
            }
        }
    }

    /// One status photo's fetched bytes onto its update:
    /// the full pixels replace the thumbnail on the
    /// stage. An empty payload is a failed fetch, never
    /// a blank stage.
    fn apply_status_media_bytes(&mut self, wire_id: &str, bytes: Vec<u8>) {
        if bytes.is_empty() {
            self.settle_status_media_fetch(wire_id, StatusMediaFetch::Failed);
            return;
        }
        let entry = self.statuses.get_mut(wire_id).or_else(|| self.own_statuses.get_mut(wire_id));
        if let Some(entry) = entry {
            entry.status.media_bytes = Some(std::sync::Arc::from(bytes.as_slice()));
            entry.status.media_fetch = StatusMediaFetch::Ready;
            let snapshot = entry.status.clone();
            self.pending.push(PortEvent::StatusChanged(snapshot));
        }
    }

    /// One status video's fetched source onto its update:
    /// the shell's player opens it, and the fetch settles
    /// ready on the same landing.
    fn apply_status_video_source(&mut self, wire_id: &str, source: StatusVideoSource) {
        let entry = self.statuses.get_mut(wire_id).or_else(|| self.own_statuses.get_mut(wire_id));
        if let Some(entry) = entry {
            entry.status.video_source = Some(source);
            entry.status.media_fetch = StatusMediaFetch::Ready;
            let snapshot = entry.status.clone();
            self.pending.push(PortEvent::StatusChanged(snapshot));
        }
    }

    /// Settles one status update's media fetch state. A
    /// late failure never clobbers bytes that landed:
    /// only a fetch still loading can fail.
    fn settle_status_media_fetch(&mut self, wire_id: &str, fetch: StatusMediaFetch) {
        let entry = self.statuses.get_mut(wire_id).or_else(|| self.own_statuses.get_mut(wire_id));
        if let Some(entry) = entry {
            if fetch == StatusMediaFetch::Failed
                && entry.status.media_fetch != StatusMediaFetch::Loading
            {
                return;
            }
            entry.status.media_fetch = fetch;
            let snapshot = entry.status.clone();
            self.pending.push(PortEvent::StatusChanged(snapshot));
        }
    }

    /// Resolves one address form to the saved contact's
    /// canonical JID, so a list recorded under a LID or
    /// a phone form names the same person either way.
    /// An address no report knows passes through.
    fn resolve_contact_address(&self, address: &str) -> String {
        if self.saved_contacts.contains_key(address) {
            address.to_owned()
        } else {
            self.contact_alt_forms.get(address).cloned().unwrap_or_else(|| address.to_owned())
        }
    }

    /// The account's status contacts: the saved contacts
    /// the identity book reported, sorted so the
    /// audience is deterministic. The base set is the
    /// address book, not the chat list, so a DM partner
    /// who is not a saved contact is never in the
    /// audience: it can only be narrower than the book,
    /// never wider. The egui `status_contact_jids` rule.
    fn status_contact_jids(&self) -> Vec<String> {
        self.saved_contacts.keys().cloned().collect()
    }

    /// The recipient list the standing privacy record
    /// computes, its list resolved to canonical forms
    /// first so the compare is person to person. Before
    /// any record lands the contacts default stands, the
    /// egui mirror's starting value.
    fn status_recipients(&self) -> Vec<String> {
        let audience = self.status_audience.clone().unwrap_or_default();
        let resolved = StatusAudience {
            list: audience
                .list
                .iter()
                .map(|address| self.resolve_contact_address(address))
                .collect(),
            ..audience
        };
        resolved.recipients(&self.status_contact_jids())
    }

    fn upsert_channel(&mut self, live: LiveChannel) {
        let id = self.ids().channel(&live.jid);
        let previous = self.channels.get(&live.jid);
        let chat_id = self.ids().chats.get(&live.jid).copied();
        let entry = ChannelEntry {
            channel: Channel {
                id,
                name: live.name,
                description: live.description.clone(),
                following: live.role != LiveChannelRole::Guest,
                role: match live.role {
                    LiveChannelRole::Guest => ChannelRole::Guest,
                    LiveChannelRole::Follower => ChannelRole::Follower,
                    LiveChannelRole::Admin => ChannelRole::Admin,
                    LiveChannelRole::Owner => ChannelRole::Owner,
                },
                followers: live.followers,
                verified: live.verified,
                follower_muted: live.follower_muted,
                favorite: previous.is_some_and(|entry| entry.channel.favorite),
                blocked: self.blocked_jids.contains(&live.jid),
                invite_code: live.invite_code.clone(),
                chat_id,
                // The creation day rides the metadata; a
                // refresh that reports none keeps the day
                // already known rather than blanking the
                // info row.
                created_at: if live.created_at > 0 {
                    minutes(live.created_at)
                } else {
                    previous.map_or(0, |entry| entry.channel.created_at)
                },
                // Unread, last post, and activity are roster
                // facts, merged in channel_snapshot; the values
                // here are only the fallback before the roster
                // row lands.
                unread_count: previous.map_or(0, |entry| entry.channel.unread_count),
                muted: live.muted,
                last_post: previous
                    .map_or_else(String::new, |entry| entry.channel.last_post.clone()),
                last_activity: previous.map_or(0, |entry| entry.channel.last_activity),
            },
            info: previous.and_then(|entry| entry.info.clone()),
        };
        self.channels.insert(live.jid.clone(), entry);
        // The channel's server flag badges its archived
        // chat row too, the egui channel row rule.
        let verified = self.chat_verified(&live.jid, LiveChatKind::Channel);
        if let Some(chat_entry) = self.chats.get_mut(&live.jid) {
            if chat_entry.chat.verified != verified {
                chat_entry.chat.verified = verified;
                let snapshot = chat_entry.chat.clone();
                self.pending.push(PortEvent::ChatUpserted(snapshot));
            }
        }
        if let Some(snapshot) = self.channel_snapshot(&live.jid) {
            self.pending.push(PortEvent::ChannelUpdated(snapshot));
        }
    }

    /// A channel snapshot with the roster row's unread count,
    /// preview, and activity merged in, since `LiveChannel`
    /// itself carries none of those.
    fn channel_snapshot(&self, jid: &str) -> Option<Channel> {
        let entry = self.channels.get(jid)?;
        let mut channel = entry.channel.clone();
        if channel.chat_id.is_none() {
            channel.chat_id = self.ids().chats.get(jid).copied();
        }
        if let Some(roster) = self.chats.get(jid) {
            channel.unread_count = roster.chat.unread_count;
            channel.last_post = roster.preview.clone();
            channel.last_activity = roster.chat.last_activity;
            channel.favorite = roster.chat.favorite;
        }
        channel.blocked = self.blocked_jids.contains(jid);
        Some(channel)
    }

    fn upsert_community(&mut self, live: CommunityOverview) {
        let id = self.ids().community(&live.jid);
        let previous = self.communities.get(&live.jid);
        let mut community = Community::bare(
            id,
            live.name
                .filter(|name| !name.is_empty())
                .or_else(|| previous.map(|community| community.name.clone()))
                .unwrap_or_else(|| live.jid.clone()),
        );
        community.description =
            live.description.or_else(|| previous.and_then(|c| c.description.clone()));
        community.member_count = live
            .participant_count
            .or_else(|| previous.map(|community| community.member_count))
            .unwrap_or(0);
        community.invite_link = previous.and_then(|c| c.invite_link.clone());
        self.communities.insert(live.jid.clone(), community);
        if let Some(snapshot) = self.community_snapshot(&live.jid) {
            self.pending.push(PortEvent::CommunityUpdated(snapshot));
        }
    }

    /// The port id of a community JID, when the community
    /// stands in the cache.
    fn community_id(&self, jid: &str) -> Option<CommunityId> {
        self.communities.get(jid).map(|community| community.id)
    }

    /// Queues a settlement for the shell and drops the
    /// matching pending dispatch, when one stands.
    /// Settles one pending channel write: removes the
    /// oldest matching dispatch (a create matches on kind
    /// alone, its channel unknown until the answer) and
    /// queues the port settlement. Returns the removed
    /// dispatch so an edit failure can restore its
    /// snapshot. A stray answer with no dispatch still
    /// settles, the community rule: the shell guards on
    /// its own in-flight marks.
    fn settle_channel(
        &mut self,
        kind: ChannelActionKind,
        channel_jid: Option<&str>,
        success: bool,
        message: Option<String>,
    ) -> Option<PendingChannelAction> {
        let removed = self
            .pending_channel_actions
            .iter()
            .position(|pending| {
                pending.kind == kind
                    && (kind == ChannelActionKind::Create
                        || pending.channel_jid.as_deref() == channel_jid)
            })
            .map(|at| self.pending_channel_actions.remove(at));
        let channel_id = channel_jid.and_then(|jid| self.ids().channels.get(jid).copied());
        self.pending.push(PortEvent::ChannelActionSettled {
            channel_id,
            action: kind,
            success,
            message,
        });
        removed
    }

    /// Pulls a channel's newest history page so a created
    /// poll or an edited update lands from the backend's
    /// own record, the egui convergence rule. Best
    /// effort: a dead worker already answered through the
    /// settlement.
    fn fetch_channel_page(&self, jid: &str) {
        let channel_name =
            self.channels.get(jid).map_or_else(String::new, |entry| entry.channel.name.clone());
        let _ = self.send(WireCommand::FetchChannelHistory {
            jid: jid.to_owned(),
            channel_name,
            count: 30,
            before: None,
        });
    }

    /// The group JID behind a chat id, refusing a
    /// non-group in the management writes' words.
    fn group_jid(&self, chat_id: ChatId) -> BackendResult<String> {
        let jid = self.chat_jid(chat_id)?;
        if !self.chats[&jid].chat.is_group() {
            return Err(BackendError::Invalid("Only a group carries group settings."));
        }
        Ok(jid)
    }

    /// The shareable history records for a group from
    /// this device's loaded messages: plain text only,
    /// the newest 100, oldest first, the egui archive
    /// rule over the cache this adapter holds. The
    /// library applies its own eligibility on top.
    fn history_records(&self, chat_jid: &str) -> Vec<HistoryMessageRecord> {
        let mut records: Vec<HistoryMessageRecord> = self
            .messages
            .iter()
            .filter(|((jid, _), message)| {
                jid == chat_jid
                    && message.kind == MessageKind::Text
                    && !message.body.trim().is_empty()
            })
            .map(|((_, wire_id), message)| {
                let meta = self.message_meta.get(&(chat_jid.to_owned(), wire_id.clone()));
                HistoryMessageRecord {
                    id: wire_id.clone(),
                    author_jid: meta.and_then(|meta| meta.sender_jid.clone()),
                    from_me: meta.is_some_and(|meta| meta.from_me),
                    timestamp: meta.map_or(0, |meta| meta.timestamp),
                    body: message.body.clone(),
                    mentions: Vec::new(),
                    delivery: meta.filter(|meta| meta.from_me).map(|_| match message.status {
                        MessageStatus::Sending => DeliveryState::Sending,
                        MessageStatus::Failed => DeliveryState::Failed,
                        MessageStatus::Sent => DeliveryState::Sent,
                        MessageStatus::Delivered => DeliveryState::Delivered,
                        MessageStatus::Read => DeliveryState::Read,
                    }),
                }
            })
            .collect();
        records.sort_by_key(|record| record.timestamp);
        let excess = records.len().saturating_sub(100);
        records.drain(..excess);
        records
    }

    /// One participant write plus the member-list
    /// refresh that settles it, the egui op's two legs.
    /// The pending mark arms only when both left.
    fn group_participant_op(
        &mut self,
        chat_id: ChatId,
        participants: Vec<String>,
        op: ParticipantOp,
        kind: GroupActionKind,
    ) -> BackendResult<()> {
        let jid = self.chat_jid(chat_id)?;
        if !self.chats[&jid].chat.is_group() {
            return Err(BackendError::Invalid("Only a group carries participants."));
        }
        self.send(WireCommand::GroupParticipants { chat_jid: jid.clone(), participants, op })?;
        self.send(WireCommand::FetchGroupMembers { chat_jid: jid.clone() })?;
        self.pending_group_actions.push(PendingGroupAction {
            kind,
            chat_jid: Some(jid),
            info: None,
        });
        Ok(())
    }

    /// Queues a group settlement and drops the matching
    /// pending dispatch, when one stands. A create
    /// matches on kind alone, its group unknown until
    /// the answer.
    fn settle_group(
        &mut self,
        kind: GroupActionKind,
        chat_jid: Option<&str>,
        success: bool,
        message: Option<String>,
    ) {
        if let Some(at) = self.pending_group_actions.iter().position(|pending| {
            pending.kind == kind
                && (kind == GroupActionKind::Create || pending.chat_jid.as_deref() == chat_jid)
        }) {
            self.pending_group_actions.remove(at);
        }
        let chat_id = chat_jid.map(|jid| self.ids().chat(jid));
        self.pending.push(PortEvent::GroupActionSettled {
            chat_id,
            action: kind,
            success,
            message,
        });
    }

    /// A generic wire `Error` settles the oldest pending
    /// group write as failed, the community rule.
    fn settle_oldest_group_failure(&mut self, message: &str) -> bool {
        let Some(pending) = self.pending_group_actions.first() else {
            return false;
        };
        let (kind, jid) = (pending.kind, pending.chat_jid.clone());
        self.settle_group(kind, jid.as_deref(), false, Some(message.to_owned()));
        true
    }

    fn settle_community(
        &mut self,
        kind: CommunityActionKind,
        community_jid: Option<&str>,
        success: bool,
        message: Option<String>,
    ) {
        if let Some(at) = self.pending_community_actions.iter().position(|pending| {
            pending.kind == kind && pending.community_jid.as_deref() == community_jid
        }) {
            self.pending_community_actions.remove(at);
        }
        let community_id = community_jid.and_then(|jid| self.community_id(jid));
        self.pending.push(PortEvent::CommunityActionSettled {
            community_id,
            action: kind,
            success,
            message,
        });
    }

    /// A generic wire `Error` settles the oldest pending
    /// community action as failed, rolling its optimistic
    /// half back; with none pending it is the plain error
    /// record it always was. Returns whether it settled
    /// one, so the caller knows the notice already spoke.
    fn settle_oldest_community_failure(&mut self, message: &str) -> bool {
        if self.pending_community_actions.is_empty() {
            return false;
        }
        self.settle_pending_community_failure(0, message);
        true
    }

    /// Settles the pending action at `at` as failed, with
    /// its rollback.
    fn settle_pending_community_failure(&mut self, at: usize, message: &str) {
        let pending = self.pending_community_actions.remove(at);
        if let (Some(jid), Some(snapshot)) = (&pending.community_jid, pending.exit_snapshot) {
            // The exit never landed: the community stands
            // again exactly as it did.
            self.communities.insert(jid.clone(), snapshot);
            if let Some(restored) = self.community_snapshot(jid) {
                self.pending.push(PortEvent::CommunityUpdated(restored));
            }
        }
        if pending.kind == CommunityActionKind::Create {
            self.pending_community_create = None;
        }
        let community_id = pending.community_jid.as_deref().and_then(|jid| self.community_id(jid));
        self.pending.push(PortEvent::CommunityActionSettled {
            community_id,
            action: pending.kind,
            success: false,
            message: Some(message.to_owned()),
        });
    }

    /// A community snapshot with its structure derived
    /// from the caches: joined subgroups from the parent
    /// tags and the subgroup answer, joinable ones from
    /// the answer alone, members from the linked report
    /// with the parent list as fallback, own-admin and
    /// invite link as learned, unread and activity from
    /// the subgroup chats, and the announcement preview
    /// from the parent chat. The overview carries none of
    /// this; nothing here is invented, unknown stays
    /// empty.
    fn community_snapshot(&self, jid: &str) -> Option<Community> {
        let mut community = self.communities.get(jid)?.clone();
        let mut joined: Vec<ChatId> = Vec::new();
        let mut unread = 0_u32;
        let mut activity = community.last_activity;
        for (chat_jid, entry) in &self.chats {
            if entry.parent_jid.as_deref() == Some(jid) && chat_jid != jid {
                joined.push(entry.chat.id);
                unread = unread.saturating_add(entry.chat.unread_count);
                activity = activity.max(entry.chat.last_activity);
            }
        }
        let mut other: Vec<CommunityOtherGroup> = Vec::new();
        if let Some(subgroups) = self.community_subgroups.get(jid) {
            for subgroup in subgroups {
                if subgroup.jid == jid {
                    continue;
                }
                match self.chats.get(&subgroup.jid) {
                    Some(entry) => {
                        if !joined.contains(&entry.chat.id) {
                            joined.push(entry.chat.id);
                        }
                    }
                    None => other.push(CommunityOtherGroup {
                        id: self.ids().chat(&subgroup.jid),
                        name: subgroup.subject.clone(),
                        member_count: subgroup.participant_count,
                    }),
                }
            }
        }
        joined.sort_by(|a, b| {
            let activity_of = |id: &ChatId| {
                self.chats
                    .values()
                    .find(|entry| entry.chat.id == *id)
                    .map_or(0, |entry| entry.chat.last_activity)
            };
            activity_of(b).cmp(&activity_of(a)).then_with(|| a.cmp(b))
        });
        community.groups = joined;
        community.other_groups = other;
        community.members = match self.community_members.get(jid) {
            Some(members) if !members.is_empty() => members.clone(),
            _ => self.group_members.get(jid).cloned().unwrap_or_default(),
        };
        if community.member_count == 0 {
            community.member_count = community.members.len() as u32;
        }
        community.own_admin = self.group_own_admin.get(jid).copied().unwrap_or(false);
        community.announcement_chat = self.chats.get(jid).map(|entry| entry.chat.id);
        community.announcement =
            self.chats.get(jid).map_or_else(String::new, |entry| entry.preview.clone());
        community.link_candidates = self
            .chats
            .iter()
            .filter(|(chat_jid, entry)| {
                entry.chat.is_group()
                    && entry.parent_jid.is_none()
                    && !entry.is_parent
                    && chat_jid.as_str() != jid
                    && self.group_own_admin.get(chat_jid.as_str()).copied().unwrap_or(false)
            })
            .map(|(_, entry)| entry.chat.id)
            .collect();
        community.unread_count = unread;
        community.last_activity = activity;
        Some(community)
    }

    /// One phase report against the tracked call facts:
    /// an outgoing start adopts its confirmed id from
    /// the first report, Active stamps connected, and
    /// Ended files the history record from the tracked
    /// direction, kind and answer flags, the egui
    /// record builder. A link call files none (no chat
    /// stands behind it). An end for the call that
    /// waited behind the stage settles it as missed.
    fn apply_call_changed(
        &mut self,
        call_id: &str,
        chat_jid: &str,
        phase: WireCallPhase,
        seconds: u32,
    ) {
        if self.waiting_call.as_ref().is_some_and(|call| call.call_id.as_deref() == Some(call_id))
            && phase == WireCallPhase::Ended
        {
            let waiting = self.waiting_call.take().expect("checked above");
            self.upsert_call(CallRecord {
                id: 0,
                call_id: call_id.to_owned(),
                chat_jid: waiting.chat_jid,
                video: waiting.video,
                outgoing: false,
                missed: true,
                duration_secs: 0,
                started_at: waiting.started_at,
            });
            return;
        }
        let Some(call) = self.live_call.as_mut() else {
            return;
        };
        match &call.call_id {
            // The first report for a dispatched start or
            // join confirms its id. A report naming a
            // different chat than the dispatched one is
            // not this start's answer, unless it is the
            // link join's empty chat.
            None => {
                if !call.link && !chat_jid.is_empty() && call.chat_jid != chat_jid {
                    return;
                }
                call.call_id = Some(call_id.to_owned());
            }
            Some(standing) if standing != call_id => return,
            Some(_) => {}
        }
        if phase == WireCallPhase::Active {
            call.connected = true;
        }
        if phase != WireCallPhase::Ended {
            return;
        }
        let ended = self.live_call.take().expect("tracked above");
        if ended.link || ended.chat_jid.is_empty() {
            return;
        }
        self.upsert_call(CallRecord {
            id: 0,
            call_id: call_id.to_owned(),
            chat_jid: ended.chat_jid,
            video: ended.video,
            outgoing: ended.outgoing,
            missed: !ended.outgoing && !ended.connected && !ended.declined,
            duration_secs: if ended.connected { seconds } else { 0 },
            started_at: ended.started_at,
        });
        // A waiting offer the stage now presents becomes
        // the tracked call.
        if self.live_call.is_none() {
            self.live_call = self.waiting_call.take();
        }
    }

    /// A call that rang here ended on another device:
    /// the history entry is incoming and not missed,
    /// built from the tracked facts when this device
    /// showed it ringing (or held it waiting), and
    /// recorded directly when it never rang here. A
    /// call on screen past ringing is left alone: its
    /// own end event records it with its real duration.
    fn apply_call_ended_elsewhere(&mut self, call_id: &str, chat_jid: &str, at: i64) {
        if self.waiting_call.as_ref().is_some_and(|call| call.call_id.as_deref() == Some(call_id)) {
            let waiting = self.waiting_call.take().expect("checked above");
            self.upsert_call(CallRecord {
                id: 0,
                call_id: call_id.to_owned(),
                chat_jid: waiting.chat_jid,
                video: waiting.video,
                outgoing: false,
                missed: false,
                duration_secs: 0,
                started_at: waiting.started_at,
            });
            return;
        }
        match self.live_call.as_ref() {
            Some(call) if call.call_id.as_deref() == Some(call_id) => {
                if call.outgoing || call.connected {
                    return;
                }
                let ended = self.live_call.take().expect("checked above");
                self.upsert_call(CallRecord {
                    id: 0,
                    call_id: call_id.to_owned(),
                    chat_jid: ended.chat_jid,
                    video: ended.video,
                    outgoing: false,
                    missed: false,
                    duration_secs: 0,
                    started_at: ended.started_at,
                });
                if self.live_call.is_none() {
                    self.live_call = self.waiting_call.take();
                }
            }
            Some(_) => {
                // Another call holds the stage and this
                // one never rang here: record it directly.
                self.record_elsewhere_direct(call_id, chat_jid, at);
            }
            None => self.record_elsewhere_direct(call_id, chat_jid, at),
        }
    }

    fn record_elsewhere_direct(&mut self, call_id: &str, chat_jid: &str, at: i64) {
        // The signal carries no media kind, so the entry
        // is a voice call, the egui direct record.
        self.upsert_call(CallRecord {
            id: 0,
            call_id: call_id.to_owned(),
            chat_jid: chat_jid.to_owned(),
            video: false,
            outgoing: false,
            missed: false,
            duration_secs: 0,
            started_at: at,
        });
    }

    /// The roster chat behind a call address, when the
    /// roster knows one.
    fn call_chat_id(&self, address: &str) -> Option<ChatId> {
        self.chats.contains_key(address).then(|| self.ids().chat(address))
    }

    /// Whether an address is this account, either form,
    /// ignoring a device suffix.
    fn is_own_address(&self, address: &str) -> bool {
        [&self.own_jid, &self.own_lid]
            .into_iter()
            .filter(|own| !own.is_empty())
            .any(|own| same_call_jid(own, address))
    }

    /// A call participant's or link creator's display
    /// name, the egui resolution: the roster chat's
    /// title when it is a real name, then a member
    /// list's label, then the number alone for a phone
    /// address. A raw address is never the name, and a
    /// numeric LID is an opaque id, not a number.
    fn call_name(&self, address: &str) -> Option<String> {
        if let Some(entry) = self.chats.get(address) {
            let title = entry.chat.name.trim();
            if !title.is_empty() && !title.contains('@') {
                return Some(title.to_owned());
            }
        }
        if let Some(member) = self
            .group_members
            .values()
            .flatten()
            .find(|member| same_call_jid(&member.address, address))
        {
            let label = member.label.trim();
            if !label.is_empty() && !label.contains('@') {
                return Some(label.to_owned());
            }
        }
        let (local, domain) = address.split_once('@').unwrap_or((address, ""));
        if domain == "s.whatsapp.net"
            && !local.is_empty()
            && local.bytes().all(|b| b.is_ascii_digit() || b == b'+')
        {
            return Some(local.to_owned());
        }
        None
    }

    fn upsert_call(&mut self, record: CallRecord) {
        let id = self.ids().call(&record.call_id);
        let direction = if record.missed {
            CallDirection::Missed
        } else if record.outgoing {
            CallDirection::Outgoing
        } else {
            CallDirection::Incoming
        };
        self.call_peers.insert(record.call_id.clone(), record.chat_jid.clone());
        self.pending.push(PortEvent::CallHistoryChanged);
        self.calls.insert(
            record.call_id,
            Call {
                id,
                peer: record.chat_jid,
                kind: if record.video { CallKind::Video } else { CallKind::Audio },
                direction,
                started_at: minutes(record.started_at),
                duration_seconds: if record.missed || record.duration_secs == 0 {
                    None
                } else {
                    Some(record.duration_secs)
                },
            },
        );
    }

    fn apply_privacy(&mut self, state: BTreeMap<String, String>) {
        // The status audience rides this map in its own
        // keys (an app-state record, not a privacy-IQ
        // category): adopt it when present, resolved to
        // canonical contact forms; when a state lands
        // without it, ask once per session, because a
        // backend with no audience observed yet answers
        // without the keys and re-asking on every state
        // would loop commands forever. The egui
        // `apply_privacy_state` rule.
        if let Some(mode) = state.get("statusprivacy") {
            let previous = self.status_audience.clone().unwrap_or_default();
            let list: Vec<String> = state
                .get("statusprivacy_list")
                .map(|list| {
                    list.split(',')
                        .filter(|address| !address.is_empty())
                        .map(|address| self.resolve_contact_address(address))
                        .collect()
                })
                .unwrap_or_default();
            self.status_audience = Some(StatusAudience {
                mode: StatusAudienceMode::from_wire(mode),
                list,
                share_facebook: state
                    .get("statusprivacy_share_fb")
                    .map_or(previous.share_facebook, |on| on == "true"),
                share_instagram: state
                    .get("statusprivacy_share_ig")
                    .map_or(previous.share_instagram, |on| on == "true"),
            });
            self.status_privacy_asked = true;
            self.pending.push(PortEvent::StatusAudienceChanged);
        } else if !self.status_privacy_asked && self.send(WireCommand::FetchStatusPrivacy).is_ok() {
            // The fetch-once mark stands only when the
            // ask actually left.
            self.status_privacy_asked = true;
        }
        for (category, value) in state {
            if let Some(base) = category.strip_suffix("_exceptions") {
                // Confirmed exception lists ride the map
                // comma-joined; adopt each named list so a
                // rejected edit's read-back restores the
                // server's list, the egui rule. A category
                // with no key keeps its mirror.
                let adopted: Vec<String> = value
                    .split(',')
                    .filter(|address| !address.is_empty())
                    .map(|address| self.resolve_contact_address(address))
                    .collect();
                self.privacy_exceptions.insert(base.to_owned(), adopted);
            } else {
                self.privacy.insert(category, value);
            }
        }
        self.pending.push(PortEvent::PrivacyChanged);
        if let Some(last) = self.privacy.get("last") {
            self.settings.last_seen_privacy = match last.as_str() {
                "contacts" => Privacy::MyContacts,
                "none" => Privacy::Nobody,
                // "all" and the exception-list values the port
                // cannot express read as everyone, the same
                // coarse mapping the settings surface applies.
                _ => Privacy::Everyone,
            };
        }
        if let Some(receipts) = self.privacy.get("readreceipts") {
            self.settings.read_receipts = receipts != "none";
        }
        let snapshot = self.settings.clone();
        self.pending.push(PortEvent::SettingsChanged(Box::new(snapshot)));
    }
}

fn status_rank(status: MessageStatus) -> u8 {
    // Core `Delivery::rank`: sending and failed share
    // the floor, receipts only move a message forward.
    match status {
        MessageStatus::Sending | MessageStatus::Failed => 0,
        MessageStatus::Sent => 1,
        MessageStatus::Delivered => 2,
        MessageStatus::Read => 3,
    }
}

/// Wire delivery to port status. `None` means the wire
/// stated no delivery, which for an outgoing message is
/// the sent state and for an incoming one the delivered
/// state, matching the demo model's incoming convention.
fn delivery_status(delivery: Option<DeliveryState>, from_me: bool) -> MessageStatus {
    // Through core's Delivery, the presentation vocabulary the
    // egui app renders, so the two apps agree on every rung,
    // the sending rung included.
    let delivery = match delivery {
        Some(DeliveryState::Sending) => core::model::Delivery::Sending,
        Some(DeliveryState::Failed) => core::model::Delivery::Failed,
        Some(DeliveryState::Sent) => core::model::Delivery::Sent,
        Some(DeliveryState::Delivered) => core::model::Delivery::Delivered,
        Some(DeliveryState::Read) => core::model::Delivery::Read,
        None if from_me => core::model::Delivery::Sent,
        None => core::model::Delivery::Delivered,
    };
    match delivery {
        core::model::Delivery::Sending => MessageStatus::Sending,
        core::model::Delivery::Sent => MessageStatus::Sent,
        core::model::Delivery::Failed => MessageStatus::Failed,
        core::model::Delivery::Delivered => MessageStatus::Delivered,
        core::model::Delivery::Read => MessageStatus::Read,
    }
}

/// The wire RSVP in port terms.
fn rsvp_from_wire(response: WireRsvp) -> EventRsvp {
    match response {
        WireRsvp::Going => EventRsvp::Going,
        WireRsvp::Maybe => EventRsvp::Maybe,
        WireRsvp::NotGoing => EventRsvp::NotGoing,
    }
}

/// The port RSVP in wire terms.
fn rsvp_to_wire(response: EventRsvp) -> WireRsvp {
    match response {
        EventRsvp::Going => WireRsvp::Going,
        EventRsvp::Maybe => WireRsvp::Maybe,
        EventRsvp::NotGoing => WireRsvp::NotGoing,
    }
}

/// The core RSVP in port terms, for the shared
/// `core::rich` aggregation.
fn rsvp_from_core(response: core::model::EventRsvp) -> EventRsvp {
    match response {
        core::model::EventRsvp::Going => EventRsvp::Going,
        core::model::EventRsvp::Maybe => EventRsvp::Maybe,
        core::model::EventRsvp::NotGoing => EventRsvp::NotGoing,
    }
}

/// The port RSVP in core terms.
fn rsvp_to_core(response: EventRsvp) -> core::model::EventRsvp {
    match response {
        EventRsvp::Going => core::model::EventRsvp::Going,
        EventRsvp::Maybe => core::model::EventRsvp::Maybe,
        EventRsvp::NotGoing => core::model::EventRsvp::NotGoing,
    }
}

/// An event standing from wire fields whole, the
/// `LiveMessageKind::Event` and `EventEdited` shapes
/// in one place. Tallies, my answer and guest count
/// start at the wire's stated values; the caller
/// keeps the standing ones over an edit.
#[allow(clippy::too_many_arguments)]
fn event_standing(
    name: String,
    description: String,
    start_time: i64,
    end_time: i64,
    location: String,
    join_link: String,
    scheduled_call: bool,
    extra_guests: bool,
    canceled: bool,
    my_rsvp: Option<EventRsvp>,
    going: u32,
    maybe: u32,
    not_going: u32,
) -> EventMessage {
    EventMessage {
        name,
        description,
        start_time,
        end_time,
        start_wall_minutes: minutes(start_time),
        end_wall_minutes: if end_time > 0 { minutes(end_time) } else { 0 },
        location,
        join_link,
        scheduled_call,
        extra_guests,
        canceled,
        my_rsvp,
        my_guests: 0,
        going,
        maybe,
        not_going,
    }
}

/// The port notice kind for a wire one, the core
/// `NoticeKind` set whole.
fn notice_kind_from_wire(kind: LiveNoticeKind) -> NoticeKind {
    match kind {
        LiveNoticeKind::Encryption => NoticeKind::Encryption,
        LiveNoticeKind::Business => NoticeKind::Business,
        LiveNoticeKind::MetaAi => NoticeKind::MetaAi,
        LiveNoticeKind::OneTimeCode => NoticeKind::OneTimeCode,
    }
}

/// The port link preview for a wire one: title,
/// description and URL whole, and the embedded
/// thumbnail bytes shared behind the model's `Arc`
/// when the sender carried any. An empty thumbnail
/// reads as none, so the card stands text-only
/// instead of painting a broken image.
fn link_preview_from_wire(preview: &LivePreview) -> LinkPreview {
    LinkPreview {
        title: preview.title.clone(),
        description: preview.description.clone(),
        url: preview.url.clone(),
        thumbnail: preview.thumbnail.as_deref().filter(|bytes| !bytes.is_empty()).map(Arc::from),
    }
}

/// The port kind and display body for a wire message. Rich kinds
/// the model cannot carry yet (buttons, list, carousel,
/// order) read as text with the label the wire itself
/// states. A poll and an event carry their standing on the
/// message, the body keeping the question and the name for
/// previews, quotes and search. Media captions become the
/// body, the way the archive search treats them as the
/// visible text.
fn message_kind_and_body(live: &LiveMessage) -> (MessageKind, String) {
    match &live.kind {
        LiveMessageKind::Text => (MessageKind::Text, live.body.clone()),
        LiveMessageKind::Media { media, caption, .. } => {
            let kind = match media {
                MediaKind::Photo | MediaKind::Sticker => MessageKind::Image,
                MediaKind::Video => MessageKind::Video,
                MediaKind::Voice | MediaKind::Audio => MessageKind::Voice,
                MediaKind::Document => MessageKind::Document,
            };
            // A document's caption is its body and its file
            // name rides `document_name`, so the caption
            // paints rich under the tile; other media keep
            // the caption-or-body rule.
            let body = if *media == MediaKind::Document {
                caption.clone()
            } else if caption.is_empty() {
                live.body.clone()
            } else {
                caption.clone()
            };
            (kind, body)
        }
        LiveMessageKind::Location { name, .. } => (MessageKind::Location, name.clone()),
        LiveMessageKind::Poll { question, .. } => (MessageKind::Poll, question.clone()),
        LiveMessageKind::Event { name, .. } => (MessageKind::Event, name.clone()),
        LiveMessageKind::Contact { name, .. } => (MessageKind::Contact, name.clone()),
        LiveMessageKind::Other(label) => (MessageKind::Text, label.clone()),
        LiveMessageKind::Unsupported(label) => (MessageKind::Unsupported, label.clone()),
        LiveMessageKind::Notice(_) => (MessageKind::Notice, live.body.clone()),
        LiveMessageKind::Order { .. } => (MessageKind::Order, live.body.clone()),
        LiveMessageKind::Buttons { .. }
        | LiveMessageKind::ListMsg { .. }
        | LiveMessageKind::Carousel { .. }
        | LiveMessageKind::Unavailable => (MessageKind::Text, live.body.clone()),
    }
}

/// The thumbnail bytes a wire message carries for its
/// kind: the photo itself at preview fidelity, a video's
/// own frame, a sticker's still frame, a document's
/// preview image, or a location's map snapshot. Voice
/// and text carry none. An empty payload reads as no
/// thumbnail, so the tile stands on its labelled
/// placeholder instead of a broken image. View-once is
/// the caller's gate: this never decides that.
fn wire_thumbnail(live: &LiveMessage) -> Option<PhotoBytes> {
    let bytes = match &live.kind {
        LiveMessageKind::Media { media, .. } => match media {
            MediaKind::Photo => live.photo_thumbnail.as_deref(),
            MediaKind::Video => live.video_thumbnail.as_deref(),
            MediaKind::Sticker => live.sticker_thumbnail.as_deref(),
            MediaKind::Document => live.document_thumbnail.as_deref(),
            MediaKind::Voice | MediaKind::Audio => None,
        },
        LiveMessageKind::Location { .. } => live.location_thumbnail.as_deref(),
        _ => None,
    }?;
    if bytes.is_empty() {
        None
    } else {
        Some(Arc::from(bytes))
    }
}

// ---------------------------------------------------------------------------
// Port implementation: reads from the cache, mutations as wire
// commands plus the optimistic cache update the demo backend
// performs, so surfaces converge the same way on both. A command
// that cannot leave (dead worker) fails before any mutation, so
// the cache never claims a change the wire never heard about.
// Wire-side failures arrive later as events and land in
// last_error; the confirming upsert or Changed event then
// reconciles the optimistic state.
// ---------------------------------------------------------------------------

impl LiveBackend {
    /// The shared outgoing start: a group chat's call
    /// belongs to the group, any other chat's is 1:1.
    /// The tracked facts park only when the command
    /// actually left, so a dead channel never paints a
    /// later call with this start's kind.
    fn dispatch_call_start(
        &mut self,
        chat_id: ChatId,
        video: bool,
        group: bool,
    ) -> BackendResult<()> {
        self.poll();
        let chat_jid = self.chat_jid(chat_id)?;
        if self.live_call.is_some() {
            return Err(BackendError::Invalid("A call is already in progress."));
        }
        let command = if group {
            WireCommand::StartGroupCall { chat_jid: chat_jid.clone(), video }
        } else {
            WireCommand::StartCall { chat_jid: chat_jid.clone(), video }
        };
        self.send(command)?;
        self.live_call = Some(LiveCall {
            call_id: None,
            chat_jid,
            video,
            outgoing: true,
            link: false,
            started_at: now_unix(),
            connected: false,
            declined: false,
        });
        Ok(())
    }

    fn community_jid(&self, id: CommunityId) -> BackendResult<String> {
        self.ids()
            .community_wire
            .get(&id)
            .cloned()
            .filter(|jid| self.communities.contains_key(jid))
            .ok_or(BackendError::UnknownCommunity(id))
    }

    /// The wire id of one standing status update, feed
    /// or own; an id the session no longer holds refuses
    /// before any dispatch.
    fn status_wire_id(&self, id: StatusId) -> BackendResult<String> {
        self.ids()
            .status_wire
            .get(&id)
            .cloned()
            .filter(|wire_id| {
                self.statuses.contains_key(wire_id) || self.own_statuses.contains_key(wire_id)
            })
            .ok_or(BackendError::UnknownStatus(id))
    }

    fn chat_jid(&self, id: ChatId) -> BackendResult<String> {
        self.ids()
            .chat_wire
            .get(&id)
            .cloned()
            .filter(|jid| self.chats.contains_key(jid))
            .ok_or(BackendError::UnknownChat(id))
    }

    fn channel_jid(&self, id: ChannelId) -> BackendResult<String> {
        self.ids()
            .channel_wire
            .get(&id)
            .cloned()
            .filter(|jid| self.channels.contains_key(jid))
            .ok_or(BackendError::UnknownChannel(id))
    }

    /// Resolves a channel post id this adapter minted
    /// (the interned message id in words) back to its
    /// wire key, refusing a post that belongs to
    /// another chat or no longer stands.
    fn channel_post_key(&self, jid: &str, post_id: &str) -> BackendResult<(String, String)> {
        let message_id = post_id
            .parse::<u64>()
            .map(MessageId)
            .map_err(|_| BackendError::Invalid("That post is no longer available."))?;
        let key = self
            .ids()
            .message_wire
            .get(&message_id)
            .cloned()
            .filter(|(chat_jid, _)| chat_jid == jid)
            .ok_or(BackendError::Invalid("That post is no longer available."))?;
        if !self.messages.contains_key(&key) {
            return Err(BackendError::Invalid("That post is no longer available."));
        }
        Ok(key)
    }

    /// The one channel reaction settlement, keyed by
    /// (channel JID, server ID): the channels pills reach
    /// it through the minted channel id above, a
    /// conversation menu pick through the post JID, and
    /// both stand on the same pending queue.
    fn settle_channel_reaction(
        &mut self,
        jid: &str,
        post_id: &str,
        emoji: &str,
    ) -> BackendResult<()> {
        self.poll();
        let key = self.channel_post_key(jid, post_id)?;
        let (server_id, previous, tally) = {
            let meta = self.message_meta.get(&key);
            match meta.and_then(|meta| meta.server_id) {
                Some(server_id) => (
                    server_id,
                    meta.and_then(|meta| meta.my_reaction.clone()),
                    meta.map_or_else(Vec::new, |meta| meta.reactions.clone()),
                ),
                // Without a server id the update's page is
                // still loading; fetch the page so the
                // retry can land, and refuse honestly
                // rather than painting a reaction the
                // server does not have, the egui rule.
                None => {
                    self.fetch_channel_page(jid);
                    return Err(BackendError::Invalid(
                        "Loading this channel's updates. Try the reaction again in a moment.",
                    ));
                }
            }
        };
        let next = (!emoji.is_empty()).then(|| emoji.to_owned());
        if previous == next {
            return Ok(());
        }
        self.send(WireCommand::ReactToChannelUpdate {
            jid: jid.to_owned(),
            server_id,
            emoji: emoji.to_owned(),
        })?;
        self.pending_channel_reactions
            .entry((jid.to_owned(), server_id))
            .or_default()
            .push((previous.clone(), tally.clone()), emoji.to_owned());
        // Clearing taps my standing reaction off; the
        // empty wire emoji is not itself a tally entry.
        let new_tally = match (&next, &previous) {
            (Some(emoji), _) => core::rich::apply_my_reaction(&tally, previous.as_deref(), emoji).0,
            (None, Some(previous)) => {
                core::rich::apply_my_reaction(&tally, Some(previous), previous).0
            }
            (None, None) => tally.clone(),
        };
        if let Some(meta) = self.message_meta.get_mut(&key) {
            meta.reactions = new_tally.clone();
            meta.my_reaction = next.clone();
        }
        // The conversation reads the message record, the
        // channels surface the meta: one tally, both
        // written here so a menu pick and a pill pick
        // paint the same standing.
        if let Some(message) = self.messages.get_mut(&key) {
            message.reactions = new_tally;
            message.my_reaction = next.clone();
        }
        let chat_id = self.ids().chats.get(jid).copied();
        if let Some(chat_id) = chat_id {
            if let Ok(raw) = post_id.parse::<u64>() {
                self.pending.push(PortEvent::MessageReactionChanged {
                    chat_id,
                    message_id: MessageId(raw),
                    reaction: next,
                });
            }
        }
        if let Some(snapshot) = self.channel_snapshot(jid) {
            self.pending.push(PortEvent::ChannelUpdated(snapshot));
        }
        Ok(())
    }

    fn chat_action(&mut self, id: ChatId, action: ChatAction) -> BackendResult<String> {
        let jid = self.chat_jid(id)?;
        self.send(WireCommand::ChatAction { chat_jid: jid.clone(), action })?;
        Ok(jid)
    }

    /// The wire key and target facts one message write
    /// names, built the egui way: a group target authored
    /// by someone else names its author (the library
    /// builds the target key's participant from it and
    /// refuses without one), my own messages and direct
    /// chats name none.
    /// Move my reaction in the one tally both surfaces
    /// read, message and meta together.
    fn apply_reaction_tally(&mut self, key: &(String, String), reaction: Option<&str>) {
        if let Some(message) = self.messages.get_mut(key) {
            let (tally, mine) = match reaction {
                Some(emoji) => {
                    apply_my_reaction(&message.reactions, message.my_reaction.as_deref(), emoji)
                }
                None => match message.my_reaction.clone() {
                    Some(old) => apply_my_reaction(&message.reactions, Some(&old), &old),
                    None => (message.reactions.clone(), None),
                },
            };
            message.reactions = tally;
            message.my_reaction = mine;
        }
        if let Some(meta) = self.message_meta.get_mut(key) {
            if let Some(message) = self.messages.get(key) {
                meta.reactions = message.reactions.clone();
                meta.my_reaction = message.my_reaction.clone();
            }
        }
    }

    fn message_target(
        &self,
        id: MessageId,
    ) -> BackendResult<((String, String), Option<String>, bool)> {
        let key = self
            .ids()
            .message_wire
            .get(&id)
            .cloned()
            .filter(|key| self.messages.contains_key(key))
            .ok_or(BackendError::UnknownMessage(id))?;
        let meta = self.message_meta.get(&key);
        let from_me = meta.is_some_and(|meta| meta.from_me);
        let sender_jid = if !from_me && key.0.ends_with("@g.us") {
            meta.and_then(|meta| meta.sender_jid.clone())
        } else {
            None
        };
        Ok((key, sender_jid, from_me))
    }

    fn push_chat_upsert(&mut self, jid: &str) {
        if let Some(entry) = self.chats.get(jid) {
            self.pending.push(PortEvent::ChatUpserted(entry.chat.clone()));
        }
    }

    /// Files the pending echo of one dispatched send
    /// under its minted wire id, the arrangement every
    /// egui live send takes: the backend upsert for the
    /// same message replaces the echo when it lands, and
    /// `MessageSendFailed` settles it to Failed. The
    /// caller dispatches first, so a dead worker never
    /// leaves an echo for a send that never left.
    #[allow(clippy::too_many_arguments)]
    fn file_send_echo(
        &mut self,
        chat_id: ChatId,
        jid: &str,
        wire_id: String,
        kind: MessageKind,
        body: String,
        media_bytes: Option<PhotoBytes>,
        view_once: bool,
        is_photo: bool,
    ) -> MessageId {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX));
        let id = self.ids().message(jid, &wire_id);
        let message = Message {
            id,
            chat_id,
            sender: Sender::Me,
            kind,
            body: body.clone(),
            sent_at: minutes(now),
            status: MessageStatus::Sending,
            starred: false,
            pinned: false,
            forwarded: false,
            forwarding_score: 0,
            deleted: false,
            reply_to: None,
            quoted_sender: None,
            quoted_body: None,
            reactions: Vec::new(),
            my_reaction: None,
            media_bytes: if view_once { None } else { media_bytes },
            view_once,
            view_once_opened: false,
            edited: false,
            voice_secs: 0,
            voice_waveform: None,
            voice_played: false,
            video_secs: 0,
            gif_playback: false,
            video_source: None,
            video_fetch: crate::model::StatusMediaFetch::Ready,
            poll: None,
            contact: None,
            display_body: None,
            mention_spans: Vec::new(),
            document_name: None,
            document_size_bytes: 0,
            document_page_count: None,
            event: None,
            order: None,
            link_preview: None,
            notice: None,
        };
        let key = (jid.to_owned(), wire_id);
        self.message_meta.insert(
            key.clone(),
            MessageMeta {
                sender_jid: None,
                from_me: true,
                timestamp: now,
                is_photo,
                view_once,
                photo_ref: None,
                photo_fetch: PhotoFetch::Idle,
                is_voice: false,
                voice_ref: None,
                is_video: false,
                video_ref: None,
                poster_ref: None,
                poster_fetch: PhotoFetch::Idle,
                voice_fetch: PhotoFetch::Idle,
                server_id: None,
                poll: None,
                reactions: Vec::new(),
                my_reaction: None,
                views: None,
                reaction_actors: BTreeMap::new(),
                poll_ballots: Vec::new(),
                event_ballots: Vec::new(),
                mentions: Vec::new(),
            },
        );
        self.messages.insert(key, message);
        if let Some(entry) = self.chats.get_mut(jid) {
            entry.chat.last_activity = minutes(now);
            entry.chat.set_unread_count(0);
            entry.chat.archived = false;
            entry.preview = body;
        }
        self.pending.push(PortEvent::MessageSent { chat_id, message_id: id });
        self.push_chat_upsert(jid);
        id
    }

    fn ephemeral_secs(&self, jid: &str) -> u32 {
        self.chats.get(jid).map_or(0, |entry| entry.ephemeral_secs)
    }
}

/// The settings fields one `update_settings` dispatch
/// actually put on the wire, so a partway failure
/// settles exactly those and no others.
#[derive(Default)]
struct SentSettings {
    timer: bool,
    link_previews: bool,
    last_seen: bool,
    read_receipts: bool,
    profile: bool,
}

impl SentSettings {
    fn any(&self) -> bool {
        self.timer || self.link_previews || self.last_seen || self.read_receipts || self.profile
    }

    /// Fold the sent fields of `attempted` into the
    /// standing settings. The profile fields stay
    /// confirmed-only until the read-back, so a sent
    /// profile settles nothing here.
    fn apply(&self, standing: &mut Settings, attempted: &Settings) {
        if self.timer {
            standing.default_ephemeral_secs = attempted.default_ephemeral_secs;
        }
        if self.link_previews {
            standing.link_previews = attempted.link_previews;
        }
        if self.last_seen {
            standing.last_seen_privacy = attempted.last_seen_privacy;
        }
        if self.read_receipts {
            standing.read_receipts = attempted.read_receipts;
        }
    }
}

impl BackendPort for LiveBackend {
    fn chats(&self, filter: ChatFilter, query: &str) -> Vec<Chat> {
        let query = query.trim().to_lowercase();
        let body_hits: HashSet<ChatId> = if query.is_empty() {
            HashSet::new()
        } else {
            self.messages
                .values()
                .filter(|message| message.body.to_lowercase().contains(&query))
                .map(|message| message.chat_id)
                .collect()
        };
        let mut visible: Vec<Chat> = self
            .chats
            .values()
            .filter(|entry| filter.matches(&entry.chat))
            .filter(|entry| {
                query.is_empty()
                    || entry.chat.name.to_lowercase().contains(&query)
                    || entry.preview.to_lowercase().contains(&query)
                    || body_hits.contains(&entry.chat.id)
            })
            .map(|entry| entry.chat.clone())
            .collect();
        visible.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.last_activity.cmp(&a.last_activity))
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.id.cmp(&b.id))
        });
        visible
    }

    fn chat(&self, id: ChatId) -> BackendResult<Chat> {
        let jid = self.chat_jid(id)?;
        Ok(self.chats[&jid].chat.clone())
    }

    fn chat_id_for_jid(&self, jid: &str) -> Option<ChatId> {
        // The roster map, not the intern table: an interned
        // JID from a stray message must not resolve a deep
        // link to a chat this account does not have.
        self.chats.get(jid).map(|entry| entry.chat.id)
    }

    fn unread_badge_count(&self) -> u32 {
        // Channel roster rows are excluded: channels carry their
        // own badge (channel_unread_count), and counting both
        // would double-report one unread post.
        self.chats
            .values()
            .filter(|entry| {
                entry.wire_kind != LiveChatKind::Channel
                    && !entry.chat.archived
                    && !entry.chat.muted
                    && !entry.chat.locked
            })
            .map(|entry| entry.chat.unread_count)
            .sum()
    }

    fn archived_count(&self) -> usize {
        // The Archived destination's own filter, as in
        // the model: an archived chat in the locked
        // folder is the folder's, never this count's.
        self.chats.values().filter(|entry| ChatFilter::Archived.matches(&entry.chat)).count()
    }

    fn mark_read(&mut self, id: ChatId) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(id)?;
        let previous = self.chats.get(&jid).map_or(0, |entry| entry.chat.unread_count);
        self.send(WireCommand::MarkChatRead { chat_jid: jid.clone() })?;
        if previous > 0 {
            self.pending_reads.entry(jid.clone()).or_default().push(previous, 0);
        }
        if self.settings.read_receipts {
            let message_ids: Vec<String> = self
                .messages
                .iter()
                .filter(|((chat, _), message)| {
                    chat == &jid && !message.is_outgoing() && message.status != MessageStatus::Read
                })
                .map(|((_, message_id), _)| message_id.clone())
                .collect();
            if !message_ids.is_empty() {
                self.send(WireCommand::MarkAsRead {
                    chat_jid: jid.clone(),
                    sender_jid: None,
                    message_ids,
                })?;
            }
        }
        if let Some(entry) = self.chats.get_mut(&jid) {
            entry.chat.set_unread_count(0);
        }
        for ((chat, _), message) in &mut self.messages {
            if chat == &jid && !message.is_outgoing() {
                message.status = MessageStatus::Read;
            }
        }
        self.push_chat_upsert(&jid);
        Ok(())
    }

    fn mark_unread(&mut self, id: ChatId) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(id)?;
        let previous = self.chats.get(&jid).map_or(0, |entry| entry.chat.unread_count);
        self.send(WireCommand::MarkChatUnread { chat_jid: jid.clone() })?;
        if previous == 0 {
            self.pending_reads.entry(jid.clone()).or_default().push(0, 1);
        }
        if let Some(entry) = self.chats.get_mut(&jid) {
            entry.chat.set_unread_count(entry.chat.unread_count.max(1));
        }
        self.push_chat_upsert(&jid);
        Ok(())
    }

    fn set_archived(&mut self, id: ChatId, archived: bool) -> BackendResult<()> {
        self.poll();
        if self.chat(id)?.archived == archived {
            return Ok(());
        }
        let previous = self.chat(id)?.archived;
        let action = if archived { ChatAction::Archive } else { ChatAction::Unarchive };
        let jid = self.chat_action(id, action)?;
        self.pending_chat_flags
            .entry((jid.clone(), ChatFlag::Archived))
            .or_default()
            .push(previous, archived);
        if let Some(entry) = self.chats.get_mut(&jid) {
            entry.chat.archived = archived;
        }
        self.push_chat_upsert(&jid);
        Ok(())
    }

    fn set_muted(&mut self, id: ChatId, muted: bool) -> BackendResult<()> {
        self.poll();
        if self.chat(id)?.muted == muted {
            return Ok(());
        }
        let previous = self
            .chats
            .get(&self.chat_jid(id)?)
            .map_or((false, 0), |entry| (entry.chat.muted, entry.mute_until));
        let action = if muted { ChatAction::Mute } else { ChatAction::Unmute };
        let jid = self.chat_action(id, action)?;
        self.pending_chat_mutes.entry(jid.clone()).or_default().push(previous, (muted, 0));
        if let Some(entry) = self.chats.get_mut(&jid) {
            entry.chat.muted = muted;
            // This verb only sets an indefinite mute or
            // an unmute; any previous timed end is spent.
            entry.mute_until = 0;
        }
        self.push_chat_upsert(&jid);
        Ok(())
    }

    fn mute_chat_for(
        &mut self,
        id: ChatId,
        choice: crate::rowmenu::MuteChoice,
    ) -> BackendResult<()> {
        self.poll();
        let previous = self
            .chats
            .get(&self.chat_jid(id)?)
            .map_or((false, 0), |entry| (entry.chat.muted, entry.mute_until));
        // Dispatch first: the flip below is optimistic,
        // while the failure event that would roll it back
        // can only answer a command that left. A timed
        // choice carries its end on the wire exactly as
        // the egui apply_mute_for computes it; the end
        // stands on the entry so the poll lifts the flag
        // when it passes, the egui tick rule.
        let until = choice.until_secs(now_unix_seconds());
        let action = match until {
            Some(until) => ChatAction::MuteUntil(until.saturating_mul(1000)),
            None => ChatAction::Mute,
        };
        let jid = self.chat_action(id, action)?;
        self.pending_chat_mutes
            .entry(jid.clone())
            .or_default()
            .push(previous, (true, until.unwrap_or(0)));
        if let Some(entry) = self.chats.get_mut(&jid) {
            entry.chat.muted = true;
            entry.mute_until = until.unwrap_or(0);
        }
        self.push_chat_upsert(&jid);
        Ok(())
    }

    fn set_pinned(&mut self, id: ChatId, pinned: bool) -> BackendResult<()> {
        self.poll();
        if self.chat(id)?.pinned == pinned {
            return Ok(());
        }
        if pinned
            && self.chats.values().filter(|entry| entry.chat.pinned).count() >= MAX_PINNED_CHATS
        {
            return Err(BackendError::PinLimitReached);
        }
        let previous = self.chat(id)?.pinned;
        let action = if pinned { ChatAction::Pin } else { ChatAction::Unpin };
        let jid = self.chat_action(id, action)?;
        self.pending_chat_flags
            .entry((jid.clone(), ChatFlag::Pinned))
            .or_default()
            .push(previous, pinned);
        if let Some(entry) = self.chats.get_mut(&jid) {
            entry.chat.pinned = pinned;
        }
        self.push_chat_upsert(&jid);
        Ok(())
    }

    fn set_favorite(&mut self, id: ChatId, favorite: bool) -> BackendResult<()> {
        self.poll();
        if self.chat(id)?.favorite == favorite {
            return Ok(());
        }
        let previous = self.chat(id)?.favorite;
        let action = if favorite { ChatAction::Favorite } else { ChatAction::Unfavorite };
        let jid = self.chat_action(id, action)?;
        self.pending_favorites.entry(jid.clone()).or_default().push(previous, favorite);
        if let Some(entry) = self.chats.get_mut(&jid) {
            entry.chat.favorite = favorite;
        }
        self.push_chat_upsert(&jid);
        Ok(())
    }

    fn set_locked(&mut self, id: ChatId, locked: bool) -> BackendResult<()> {
        self.poll();
        if self.chat(id)?.locked == locked {
            return Ok(());
        }
        let previous = self.chat(id)?.locked;
        let action = if locked { ChatAction::Lock } else { ChatAction::Unlock };
        let jid = self.chat_action(id, action)?;
        self.pending_chat_flags
            .entry((jid.clone(), ChatFlag::Locked))
            .or_default()
            .push(previous, locked);
        if let Some(entry) = self.chats.get_mut(&jid) {
            entry.chat.locked = locked;
        }
        self.push_chat_upsert(&jid);
        Ok(())
    }

    fn set_blocked(&mut self, id: ChatId, blocked: bool) -> BackendResult<()> {
        self.poll();
        // The blocked set is the standing truth, so a
        // contact with no roster row (blocked from the
        // phone) unblocks through the same verb; an id
        // naming neither a roster chat nor a blocked
        // address refuses before any dispatch.
        let jid = self
            .ids()
            .chat_wire
            .get(&id)
            .cloned()
            .filter(|jid| self.chats.contains_key(jid) || self.blocked_jids.contains(jid))
            .ok_or(BackendError::UnknownChat(id))?;
        let previous = self.blocked_jids.contains(&jid);
        if previous == blocked {
            return Ok(());
        }
        // Dispatch first: the flip below persists at once,
        // while the failure event that would roll it back
        // can only answer a command that left, the egui
        // rule.
        self.send(WireCommand::BlockContact { chat_jid: jid.clone(), block: blocked })?;
        self.pending_blocks.entry(jid.clone()).or_default().push(previous, blocked);
        if blocked {
            self.blocked_jids.insert(jid.clone());
        } else {
            self.blocked_jids.remove(&jid);
        }
        self.update_chat(&jid, |chat| chat.blocked = blocked);
        if let Some(snapshot) = self.channel_snapshot(&jid) {
            self.pending.push(PortEvent::ChannelUpdated(snapshot));
        }
        self.persist_account_sets();
        Ok(())
    }

    fn blocked_contacts(&self) -> Vec<BlockedContact> {
        // Direct addresses only: a blocked channel or
        // group never lists on the contacts page. The
        // name resolves roster first, then the saved
        // contacts, then the formatted number, the
        // egui blocked page's rule.
        let mut contacts: Vec<BlockedContact> = self
            .blocked_jids
            .iter()
            .filter(|jid| jid.ends_with("@s.whatsapp.net") || jid.ends_with("@lid"))
            .map(|jid| {
                let roster = self.chats.get(jid).map(|entry| &entry.chat);
                let saved = self
                    .saved_contacts
                    .get(jid)
                    .or_else(|| {
                        self.contact_alt_forms
                            .get(jid)
                            .and_then(|canonical| self.saved_contacts.get(canonical))
                    })
                    .map(String::as_str)
                    .unwrap_or_default();
                BlockedContact {
                    chat_id: self.ids().chat(jid),
                    name: person_label(roster.map(|chat| chat.name.as_str()), saved, jid),
                    detail: roster.map_or_else(String::new, |chat| {
                        chat.about.clone().unwrap_or_else(|| chat.subtitle.clone())
                    }),
                }
            })
            .collect();
        contacts.sort_by(|a, b| a.name.cmp(&b.name));
        contacts
    }

    fn set_disappearing_timer(&mut self, id: ChatId, secs: u32) -> BackendResult<()> {
        self.poll();
        let previous = self.chat(id)?.disappearing_secs;
        if previous == secs {
            return Ok(());
        }
        let jid = self.chat_jid(id)?;
        self.send(WireCommand::SetDisappearingTimer {
            chat_jid: jid.clone(),
            duration_secs: secs,
        })?;
        self.pending_timers.entry(jid.clone()).or_default().push(previous, secs);
        if let Some(entry) = self.chats.get_mut(&jid) {
            entry.ephemeral_secs = secs;
        }
        self.update_chat(&jid, |chat| chat.disappearing_secs = secs);
        Ok(())
    }

    fn set_typing(&mut self, chat_id: ChatId, typing: bool) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        if typing {
            if self.typing_sent_for.as_deref() == Some(jid.as_str()) {
                return Ok(());
            }
            if let Some(old) = self.typing_sent_for.take() {
                let _ = self.send(WireCommand::SetTyping { chat_jid: old, typing: false });
            }
            self.send(WireCommand::SetTyping { chat_jid: jid.clone(), typing: true })?;
            self.typing_sent_for = Some(jid);
        } else if let Some(old) = self.typing_sent_for.take() {
            self.send(WireCommand::SetTyping { chat_jid: old, typing: false })?;
        }
        Ok(())
    }

    fn set_own_presence(&mut self, available: bool) -> BackendResult<()> {
        self.poll();
        if !self.connected {
            self.own_presence_sent = None;
            return Ok(());
        }
        if self.own_presence_sent == Some(available) {
            return Ok(());
        }
        if !available && self.own_presence_sent.is_none() {
            // Nothing was announced this link, so there is
            // no availability to withdraw, the egui rule.
            self.own_presence_sent = Some(false);
            return Ok(());
        }
        self.send(WireCommand::SetOwnPresence { available })?;
        self.own_presence_sent = Some(available);
        Ok(())
    }

    fn set_presence_watch(&mut self, chat_id: Option<ChatId>) -> BackendResult<()> {
        self.poll();
        let desired = match chat_id {
            Some(id)
                if self.connected
                    && self
                        .chat(id)
                        .is_ok_and(|chat| !chat.is_group() && chat.kind == ChatKind::Direct) =>
            {
                Some(self.chat_jid(id)?)
            }
            _ => None,
        };
        if desired == self.presence_watch {
            return Ok(());
        }
        if let Some(old) = self.presence_watch.take() {
            if let Some(entry) = self.chats.get_mut(&old) {
                entry.presence.clear();
                entry.refresh_subtitle();
            }
            let _ = self
                .send(WireCommand::SetPresenceSubscription { chat_jid: old, subscribed: false });
        }
        if let Some(jid) = desired {
            // Armed only once the command left, so a dead
            // channel re-earns the watch on a later call.
            self.send(WireCommand::SetPresenceSubscription {
                chat_jid: jid.clone(),
                subscribed: true,
            })?;
            self.presence_watch = Some(jid);
        }
        Ok(())
    }

    fn synced_sticker_favorites(&self) -> Vec<String> {
        self.synced_sticker_favorites.iter().cloned().collect()
    }

    fn local_sticker_favorites(&self) -> Vec<u64> {
        self.local_sticker_favorites.clone()
    }

    fn set_local_sticker_favorite(&mut self, id: u64, favorite: bool) -> BackendResult<()> {
        let standing = self.local_sticker_favorites.contains(&id);
        if standing == favorite {
            return Ok(());
        }
        if favorite {
            self.local_sticker_favorites.push(id);
        } else {
            self.local_sticker_favorites.retain(|held| *held != id);
        }
        self.persist_account_sets();
        self.pending.push(PortEvent::StickerFavoritesChanged);
        Ok(())
    }

    fn clear_chat(&mut self, id: ChatId, keep_starred: bool) -> BackendResult<()> {
        self.poll();
        // A channel is never cleared from the chat list:
        // it lives in the Channels list, the egui rule,
        // so no wire command leaves for one.
        if self.chat(id)?.is_channel() {
            return Err(BackendError::Unsupported("clearing a channel chat"));
        }
        let jid = self.chat_jid(id)?;
        // Dispatch only: the local clear is the confirming
        // `ChatCleared` report's, never this call's.
        self.send(WireCommand::ClearChat { chat_jid: jid, keep_starred })
    }

    fn delete_chat(&mut self, id: ChatId) -> BackendResult<()> {
        self.poll();
        if self.chat(id)?.is_channel() {
            return Err(BackendError::Unsupported("deleting a channel chat"));
        }
        let jid = self.chat_jid(id)?;
        self.send(WireCommand::DeleteChat { chat_jid: jid })
    }

    fn leave_group(&mut self, id: ChatId) -> BackendResult<()> {
        self.poll();
        if !self.chat(id)?.is_group() {
            return Err(BackendError::Unsupported("leave group"));
        }
        let jid = self.chat_jid(id)?;
        self.send(WireCommand::LeaveGroup { chat_jid: jid.clone() })?;
        // Optimistic archive, settled by the failure
        // event alone; no success event stands.
        let previous = self.chats.get(&jid).is_some_and(|entry| entry.chat.archived);
        self.pending_leave.entry(jid.clone()).or_insert(previous);
        if let Some(entry) = self.chats.get_mut(&jid) {
            entry.chat.archived = true;
        }
        self.push_chat_upsert(&jid);
        Ok(())
    }

    fn messages(&self, chat_id: ChatId) -> BackendResult<Vec<Message>> {
        self.chat(chat_id)?;
        let mut messages: Vec<Message> =
            self.messages.values().filter(|message| message.chat_id == chat_id).cloned().collect();
        messages.sort_by_key(|message| (message.sent_at, message.id));
        Ok(messages)
    }

    fn page_chat_fully(&mut self, chat_id: ChatId) -> bool {
        let Ok(jid) = self.chat_jid(chat_id) else {
            return false;
        };
        let Some(page_read) = self.page_search.clone() else {
            return false;
        };
        if self.archive_paged_to_start.contains(&jid) {
            return false;
        }
        // The boundary the first page stands strictly
        // before: the oldest row the cache holds, by the
        // (timestamp, id) pair the archive orders by. A
        // chat with nothing cached pages from its newest
        // slice, bounded by a timestamp no real row
        // reaches, the egui boundary whole.
        let (mut before_ts, mut before_id) = self
            .messages
            .iter()
            .filter(|((chat_jid, _), _)| chat_jid == &jid)
            .map(|((_, wire_id), message)| {
                let ts = self
                    .message_meta
                    .get(&(jid.clone(), wire_id.clone()))
                    .map_or_else(|| message.sent_at.saturating_mul(60), |meta| meta.timestamp);
                (ts, wire_id.clone())
            })
            .min()
            .unwrap_or((i64::MAX, String::new()));
        // Pages collect newest first and file oldest
        // first once the read settles: filing a newer
        // page before an older one would intern its
        // rows first and scramble the same-minute order
        // the snapshot sorts by. A failed page still
        // files the pages already read, the egui
        // extended conversation, and latches nothing,
        // so the next jump retries the page that failed.
        let mut pages: Vec<Vec<(LiveMessage, i64)>> = Vec::new();
        while let Some(page) =
            self.archive_read(page_read(&jid, before_ts, &before_id, ARCHIVE_PAGE))
        {
            let page_len = page.len();
            if page_len < ARCHIVE_PAGE {
                self.archive_paged_to_start.insert(jid.clone());
            }
            // The next boundary is this page's oldest
            // row: strictly before it the next page
            // stands, so a same-timestamp row straddling
            // the boundary is neither repeated nor
            // skipped.
            let oldest = page.first().map(|(live, _)| (live.timestamp, live.id.clone()));
            pages.push(page);
            match oldest {
                Some((ts, id))
                    if page_len == ARCHIVE_PAGE && (ts, &id) != (before_ts, &before_id) =>
                {
                    before_ts = ts;
                    before_id = id;
                }
                _ => break,
            }
        }
        let mut filed = false;
        for page in pages.into_iter().rev() {
            for (live, flags) in page {
                if live.chat_jid != jid
                    || self.messages.contains_key(&(jid.clone(), live.id.clone()))
                {
                    continue;
                }
                self.upsert_message_inner(live, Some(flags));
                filed = true;
            }
        }
        filed
    }

    fn message_receipts(&self, id: MessageId) -> Vec<MessageReceipt> {
        // Actor addresses resolve to display labels at
        // this boundary, the egui `known_person_names`
        // read: a saved contact or a learned session
        // name wins, then the roster row, then the
        // formatted number or masked identifier. Never
        // a raw JID in the panel.
        self.receipt_log
            .get(&id)
            .map(|entries| {
                entries
                    .iter()
                    .map(|entry| MessageReceipt {
                        kind: entry.kind,
                        at_minutes: entry.at_minutes,
                        actor: entry.actor.as_deref().map(|actor| {
                            let backend_name = self
                                .saved_contacts
                                .get(actor)
                                .or_else(|| self.names.get(actor))
                                .map_or("", String::as_str);
                            let roster =
                                self.chats.get(actor).map(|entry| entry.chat.name.as_str());
                            person_label(roster, backend_name, actor)
                        }),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn send_message(
        &mut self,
        chat_id: ChatId,
        body: &str,
        reply_to: Option<MessageId>,
        mentions: &[String],
    ) -> BackendResult<MessageId> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        let body = body.trim();
        if body.is_empty() {
            return Err(BackendError::EmptyMessage);
        }
        // The reply quote resolves at send time against
        // this chat, the egui `live_quote_for_reply` rule:
        // the target must stand here, its excerpt is the
        // message as it stands now (deleted placeholder,
        // view-once kind label, never sealed content), and
        // a target that left the chat refuses the send
        // whole instead of going out unquoted.
        let quote = match reply_to {
            Some(target) => {
                let (key, _, _) = self.message_target(target)?;
                if key.0 != jid {
                    return Err(BackendError::UnknownMessage(target));
                }
                let original = &self.messages[&key];
                let sender_name = match &original.sender {
                    Sender::Me => "You".to_owned(),
                    Sender::Other(name) => name.clone(),
                };
                let excerpt = original.preview();
                let sender_jid =
                    self.message_meta.get(&key).and_then(|meta| meta.sender_jid.clone());
                Some((
                    target,
                    sender_name,
                    QuotedRef {
                        message_id: key.1.clone(),
                        sender_jid,
                        excerpt: excerpt.clone(),
                        remote_jid: None,
                    },
                    excerpt,
                ))
            }
            None => None,
        };
        // The app mints the protocol id at compose time and the
        // local echo files under it, so the wire stanza, the
        // echo upsert, and every receipt name one id from birth.
        let wire_id = mint_message_id();
        let ephemeral_secs = self.chats.get(&jid).map_or(0, |entry| entry.ephemeral_secs);
        self.send(WireCommand::SendText {
            chat_jid: jid.clone(),
            send_id: Some(wire_id.clone()),
            body: body.to_owned(),
            mentions: mentions.to_vec(),
            quoted: quote.as_ref().map(|(_, _, quoted, _)| quoted.clone()),
            ephemeral_secs,
        })?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX));
        let id = self.ids().message(&jid, &wire_id);
        // The echo paints the picked mentions resolved,
        // the upsert rule, so the sent row reads
        // `@<name>` at once instead of the raw number
        // until the wire echo lands.
        let (display_body, mention_spans) = self.mention_display(body, mentions);
        let message = Message {
            id,
            chat_id,
            sender: Sender::Me,
            kind: MessageKind::Text,
            body: body.to_owned(),
            sent_at: minutes(now),
            // The pending echo: sending until the wire
            // `MessageSent` or a receipt confirms it, the
            // native clock rung.
            status: MessageStatus::Sending,
            starred: false,
            pinned: false,
            forwarded: false,
            forwarding_score: 0,
            deleted: false,
            reply_to: quote.as_ref().map(|(target, _, _, _)| *target),
            quoted_sender: quote.as_ref().map(|(_, sender, _, _)| sender.clone()),
            quoted_body: quote.as_ref().map(|(_, _, _, excerpt)| excerpt.clone()),
            reactions: Vec::new(),
            my_reaction: None,
            media_bytes: None,
            view_once: false,
            view_once_opened: false,
            edited: false,
            voice_secs: 0,
            voice_waveform: None,
            voice_played: false,
            video_secs: 0,
            gif_playback: false,
            video_source: None,
            video_fetch: crate::model::StatusMediaFetch::Ready,
            poll: None,
            contact: None,
            display_body,
            mention_spans,
            document_name: None,
            document_size_bytes: 0,
            document_page_count: None,
            event: None,
            order: None,
            link_preview: None,
            notice: None,
        };
        let key = (jid.clone(), wire_id);
        self.message_meta.insert(
            key.clone(),
            MessageMeta {
                sender_jid: None,
                from_me: true,
                timestamp: now,
                is_photo: false,
                view_once: false,
                photo_ref: None,
                photo_fetch: PhotoFetch::Idle,
                is_voice: false,
                voice_ref: None,
                is_video: false,
                video_ref: None,
                poster_ref: None,
                poster_fetch: PhotoFetch::Idle,
                voice_fetch: PhotoFetch::Idle,
                server_id: None,
                poll: None,
                reactions: Vec::new(),
                my_reaction: None,
                views: None,
                reaction_actors: BTreeMap::new(),
                poll_ballots: Vec::new(),
                event_ballots: Vec::new(),
                mentions: mentions.to_vec(),
            },
        );
        self.messages.insert(key, message);
        // The sent draft leaves the persisted set with
        // the send, restored copy included, or a restart
        // would resurrect it, the egui rule.
        let parked = self.drafts.remove(&jid).is_some();
        let restored = self.restored_drafts.remove(&draft_document_key(&jid)).is_some();
        if parked || restored {
            self.persist_drafts();
            self.pending.push(PortEvent::DraftChanged { chat_id, draft: String::new() });
        }
        if let Some(entry) = self.chats.get_mut(&jid) {
            entry.chat.last_activity = minutes(now);
            entry.chat.set_unread_count(0);
            entry.chat.archived = false;
            entry.preview = body.to_owned();
        }
        self.pending.push(PortEvent::MessageSent { chat_id, message_id: id });
        self.push_chat_upsert(&jid);
        Ok(id)
    }

    fn delete_message(&mut self, id: MessageId) -> BackendResult<()> {
        self.poll();
        let (chat_jid, message_id) = self
            .ids()
            .message_wire
            .get(&id)
            .cloned()
            .filter(|key| self.messages.contains_key(key))
            .ok_or(BackendError::UnknownMessage(id))?;
        let meta = self.message_meta.get(&(chat_jid.clone(), message_id.clone()));
        let snapshot = self.messages.get(&(chat_jid.clone(), message_id.clone())).cloned();
        let rollback = snapshot.map(|message| (message, meta.cloned()));
        self.send(WireCommand::DeleteMessageForMe {
            chat_jid: chat_jid.clone(),
            message_id: message_id.clone(),
            sender_jid: meta.and_then(|meta| meta.sender_jid.clone()),
            from_me: meta.is_some_and(|meta| meta.from_me),
            delete_media: true,
            message_timestamp: meta.map(|meta| meta.timestamp),
        })?;
        if let Some(rollback) = rollback {
            push_pending(
                &mut self.pending_delete_for_me,
                (chat_jid.clone(), message_id.clone()),
                rollback,
            );
        }
        self.messages.remove(&(chat_jid.clone(), message_id.clone()));
        self.message_meta.remove(&(chat_jid.clone(), message_id));
        // The message leaves the mirror now, so its
        // receipt history leaves with it, the egui
        // funnel rule.
        crate::msginfo::forget_receipt(&mut self.receipt_log, &mut self.receipt_log_order, id);
        let chat_id = self.ids().chat(&chat_jid);
        self.pending.push(PortEvent::MessageDeleted { chat_id, message_id: id });
        self.push_chat_upsert(&chat_jid);
        Ok(())
    }

    fn delete_message_for_everyone(&mut self, id: MessageId) -> BackendResult<()> {
        self.poll();
        let (key, sender_jid, from_me) = self.message_target(id)?;
        if self.messages[&key].deleted {
            return Err(BackendError::Invalid("This message was already deleted."));
        }
        if key.0.ends_with("@newsletter") {
            // A channel post revokes through the channel
            // contract and stands until
            // `ChannelUpdateRevoked` confirms, the
            // `delete_channel_post` rule.
            return self.send(WireCommand::RevokeChannelUpdate {
                jid: key.0.clone(),
                message_id: key.1.clone(),
            });
        }
        // Dispatch first: the tombstone below is durable
        // local state, while the failure event that would
        // roll it back can only answer a command that left.
        self.send(WireCommand::RevokeMessage {
            chat_jid: key.0.clone(),
            message_id: key.1.clone(),
            sender_jid,
            from_me,
        })?;
        if let Some(message) = self.messages.get(&key) {
            push_pending(
                &mut self.pending_revokes,
                key.clone(),
                RevokeSnapshot {
                    body: message.body.clone(),
                    media_bytes: message.media_bytes.clone(),
                    video_source: message.video_source.clone(),
                    reactions: message.reactions.clone(),
                    my_reaction: message.my_reaction.clone(),
                },
            );
        }
        if let Some(message) = self.messages.get_mut(&key) {
            message.deleted = true;
            message.body.clear();
            message.media_bytes = None;
            message.video_source = None;
            message.reactions.clear();
            message.my_reaction = None;
            let chat_id = message.chat_id;
            self.pending.push(PortEvent::MessageRevoked { chat_id, message_id: id });
        }
        self.push_chat_upsert(&key.0);
        Ok(())
    }

    fn set_message_pinned(
        &mut self,
        id: MessageId,
        pinned: bool,
        duration: PinDuration,
    ) -> BackendResult<()> {
        self.poll();
        let (key, sender_jid, from_me) = self.message_target(id)?;
        if self.messages[&key].pinned == pinned {
            return Ok(());
        }
        if pinned && self.messages[&key].deleted {
            return Err(BackendError::Invalid("A deleted message cannot be pinned."));
        }
        self.send(WireCommand::PinMessage {
            chat_jid: key.0.clone(),
            message_id: key.1.clone(),
            sender_jid,
            from_me,
            pin: pinned,
            duration: match duration {
                PinDuration::Hours24 => WirePinDuration::Hours24,
                PinDuration::Days7 => WirePinDuration::Days7,
                PinDuration::Days30 => WirePinDuration::Days30,
            },
        })?;
        let previous = self.messages[&key].pinned;
        push_pending(&mut self.pending_pins, key.clone(), (previous, pinned));
        if let Some(message) = self.messages.get_mut(&key) {
            message.pinned = pinned;
        }
        let chat_id = self.ids().chat(&key.0);
        self.pending.push(PortEvent::MessagePinChanged { chat_id, message_id: id, pinned });
        Ok(())
    }

    fn report_message(&mut self, id: MessageId) -> BackendResult<()> {
        self.poll();
        let (key, sender_jid, from_me) = self.message_target(id)?;
        if from_me {
            return Err(BackendError::Invalid("Your own message cannot be reported."));
        }
        let message_timestamp = self.message_meta.get(&key).map_or(0, |meta| meta.timestamp);
        self.send(WireCommand::ReportSpam {
            chat_jid: key.0.clone(),
            message_id: key.1.clone(),
            sender_jid,
            message_timestamp,
        })
    }

    fn send_poll(
        &mut self,
        chat_id: ChatId,
        question: &str,
        options: &[String],
        multiple: bool,
    ) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        let options: Vec<String> = options
            .iter()
            .map(|option| option.trim().to_owned())
            .filter(|option| !option.is_empty())
            .collect();
        if question.trim().is_empty() || options.len() < 2 {
            return Err(BackendError::Invalid("A poll needs a question and at least two options."));
        }
        // One builder, two send contracts: a channel
        // roster chat posts through `CreateChannelPoll`,
        // a chat through `CreatePoll`, the egui rule.
        if jid.ends_with("@newsletter") {
            if self.channels.get(&jid).is_some_and(|entry| !entry.channel.role.can_post()) {
                return Err(BackendError::Invalid("Only channel admins can post to the channel."));
            }
            self.send(WireCommand::CreateChannelPoll {
                jid: jid.clone(),
                question: question.trim().to_owned(),
                options,
                multiple,
            })?;
            self.pending_channel_actions.push(PendingChannelAction {
                kind: ChannelActionKind::CreatePoll,
                channel_jid: Some(jid),
                edit_snapshot: None,
            });
            return Ok(());
        }
        self.send(WireCommand::CreatePoll {
            chat_jid: jid,
            question: question.trim().to_owned(),
            options,
            multiple,
            correct: None,
        })
    }

    fn create_event(&mut self, chat_id: ChatId, fields: &EventDraftFields) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        if fields.name.trim().is_empty() {
            return Err(BackendError::Invalid("An event needs a name."));
        }
        if fields.end_wall_minutes.is_some_and(|end| end <= fields.start_wall_minutes) {
            return Err(BackendError::Invalid("The end time must be after the start time."));
        }
        self.send(WireCommand::CreateEvent {
            chat_jid: jid,
            name: fields.name.trim().to_owned(),
            description: fields.description.trim().to_owned(),
            start_time: unix_from_wall_minutes(fields.start_wall_minutes),
            end_time: fields.end_wall_minutes.map_or(0, unix_from_wall_minutes),
            location: fields.location.trim().to_owned(),
            join_link: fields.link.trim().to_owned(),
            scheduled_call: false,
            extra_guests: fields.extra_guests,
        })
    }

    fn vote_poll(&mut self, id: MessageId, option: usize) -> BackendResult<()> {
        self.poll();
        let ((chat_jid, message_id), _, _) = self.message_target(id)?;
        if chat_jid.ends_with("@newsletter") {
            // Channel polls vote through the channel
            // contract, keyed by server id, the egui
            // rule, settled by the one pending queue
            // the channels surface votes through.
            let key = (chat_jid.clone(), message_id.clone());
            let (server_id, poll) = {
                let meta = self.message_meta.get(&key);
                match meta.and_then(|meta| meta.server_id.zip(meta.poll.clone())) {
                    Some(pair) => pair,
                    None => {
                        // Without the update's server id
                        // the vote cannot be keyed: fetch
                        // the newest page and ask for a
                        // second tap once it lands, the
                        // egui channel loading rule.
                        self.fetch_channel_page(&chat_jid);
                        return Err(BackendError::Invalid(
                            "Loading this channel's updates. Try the vote again in a moment.",
                        ));
                    }
                }
            };
            if option >= poll.options.len() {
                return Err(BackendError::Invalid("That poll option is no longer available."));
            }
            let options: Vec<(String, u32)> =
                poll.options.iter().map(|option| (option.label.clone(), option.votes)).collect();
            let mine: Vec<usize> = poll
                .options
                .iter()
                .enumerate()
                .filter(|(_, option)| option.selected)
                .map(|(index, _)| index)
                .collect();
            let (new_options, new_mine) =
                core::rich::apply_vote(&options, &mine, poll.multiple, option);
            let names: Vec<String> = new_mine
                .iter()
                .filter_map(|index| new_options.get(*index))
                .map(|(name, _)| name.clone())
                .collect();
            self.send(WireCommand::VoteChannelPoll {
                jid: chat_jid.clone(),
                server_id,
                options: names,
            })?;
            self.pending_channel_votes
                .entry((chat_jid.clone(), server_id))
                .or_insert_with(|| poll.clone());
            if let Some(meta) = self.message_meta.get_mut(&key) {
                meta.poll = Some(ChannelPoll {
                    question: poll.question.clone(),
                    options: new_options
                        .into_iter()
                        .enumerate()
                        .map(|(index, (label, votes))| ChannelPollOption {
                            label,
                            votes,
                            selected: new_mine.contains(&index),
                        })
                        .collect(),
                    multiple: poll.multiple,
                });
            }
            self.sync_message_poll(&key);
            if let Some(snapshot) = self.channel_snapshot(&chat_jid) {
                self.pending.push(PortEvent::ChannelUpdated(snapshot));
            }
            self.push_message_changed(&chat_jid, &message_id);
            return Ok(());
        }
        let key = (chat_jid.clone(), message_id.clone());
        let Some(message) = self.messages.get(&key) else {
            return Err(BackendError::UnknownMessage(id));
        };
        if message.deleted {
            return Err(BackendError::Invalid("That poll cannot be voted on."));
        }
        let Some(poll) = &message.poll else {
            return Err(BackendError::Invalid("That poll cannot be voted on."));
        };
        if option >= poll.options.len() {
            return Err(BackendError::Invalid("That poll cannot be voted on."));
        }
        // The post-vote selection, computed before
        // anything applies: dispatch goes first, and a
        // command that never left applies nothing.
        let previous = poll.my_votes.clone();
        let (_, next) =
            core::rich::apply_vote(&poll.options, &poll.my_votes, poll.multiple, option);
        self.send(WireCommand::VotePoll {
            chat_jid: chat_jid.clone(),
            message_id: message_id.clone(),
            options: next.clone(),
        })?;
        push_pending(&mut self.pending_poll_votes, key, (previous, next.clone()));
        self.apply_poll_vote(&chat_jid, &message_id, "", true, &next);
        Ok(())
    }

    fn respond_event(
        &mut self,
        id: MessageId,
        response: EventRsvp,
        guests: i32,
    ) -> BackendResult<()> {
        self.poll();
        let ((chat_jid, message_id), _, _) = self.message_target(id)?;
        let key = (chat_jid.clone(), message_id.clone());
        let Some(message) = self.messages.get(&key) else {
            return Err(BackendError::UnknownMessage(id));
        };
        let Some(event) = &message.event else {
            return Err(BackendError::Invalid("That event cannot be answered."));
        };
        if message.deleted || event.canceled {
            return Err(BackendError::Invalid("That event cannot be answered."));
        }
        let guests = guests.max(0);
        let previous = (event.my_rsvp, event.my_guests);
        self.send(WireCommand::RespondEvent {
            chat_jid: chat_jid.clone(),
            message_id: message_id.clone(),
            response: rsvp_to_wire(response),
            extra_guest_count: Some(guests),
        })?;
        push_pending(&mut self.pending_event_rsvps, key, (previous, (Some(response), guests)));
        self.apply_event_response(
            &chat_jid,
            &message_id,
            "",
            true,
            rsvp_to_wire(response),
            Some(guests),
        );
        Ok(())
    }

    fn edit_event(
        &mut self,
        id: MessageId,
        fields: &EventDraftFields,
        canceled: bool,
    ) -> BackendResult<()> {
        self.poll();
        if fields.name.trim().is_empty() {
            return Err(BackendError::Invalid("An event needs a name."));
        }
        if fields.end_wall_minutes.is_some_and(|end| end <= fields.start_wall_minutes) {
            return Err(BackendError::Invalid("The end time must be after the start time."));
        }
        let ((chat_jid, message_id), _, from_me) = self.message_target(id)?;
        let key = (chat_jid.clone(), message_id.clone());
        let Some(message) = self.messages.get(&key) else {
            return Err(BackendError::UnknownMessage(id));
        };
        let Some(previous) = message.event.clone() else {
            return Err(BackendError::Invalid("That event cannot be edited."));
        };
        if message.deleted || !from_me {
            return Err(BackendError::Invalid("That event cannot be edited."));
        }
        // An untouched wall reading keeps the event's
        // exact instant, so a fold-hour start never
        // moves to its twin on an edit that did not
        // touch the time, the egui retention.
        let start_time = if fields.start_wall_minutes == previous.start_wall_minutes
            && previous.start_time > 0
        {
            previous.start_time
        } else {
            unix_from_wall_minutes(fields.start_wall_minutes)
        };
        let end_time = match fields.end_wall_minutes {
            None => 0,
            Some(end) if end == previous.end_wall_minutes && previous.end_time > 0 => {
                previous.end_time
            }
            Some(end) => unix_from_wall_minutes(end),
        };
        if end_time > 0 && end_time <= start_time {
            return Err(BackendError::Invalid("The end time must be after the start time."));
        }
        let next = event_standing(
            fields.name.trim().to_owned(),
            fields.description.trim().to_owned(),
            start_time,
            end_time,
            fields.location.trim().to_owned(),
            fields.link.trim().to_owned(),
            previous.scheduled_call,
            fields.extra_guests,
            canceled,
            previous.my_rsvp,
            previous.going,
            previous.maybe,
            previous.not_going,
        );
        self.send(WireCommand::EditEvent {
            chat_jid: chat_jid.clone(),
            message_id: message_id.clone(),
            name: next.name.clone(),
            description: next.description.clone(),
            start_time: next.start_time,
            end_time: next.end_time,
            location: next.location.clone(),
            join_link: next.join_link.clone(),
            scheduled_call: next.scheduled_call,
            extra_guests: next.extra_guests,
            canceled: next.canceled,
        })?;
        push_pending(&mut self.pending_event_edits, key, (previous, next.clone()));
        self.apply_event_fields(&chat_jid, &message_id, next);
        Ok(())
    }

    fn send_media(&mut self, chat_id: ChatId, media: &OutgoingMedia) -> BackendResult<MessageId> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        if media.data.is_empty() {
            return Err(BackendError::Invalid("That attachment is empty."));
        }
        let (wire_kind, gif_playback, kind, body) = match media.kind {
            OutgoingMediaKind::Photo => {
                (MediaKind::Photo, false, MessageKind::Image, media.caption.trim().to_owned())
            }
            OutgoingMediaKind::Video => {
                (MediaKind::Video, false, MessageKind::Video, media.caption.trim().to_owned())
            }
            OutgoingMediaKind::Gif => {
                (MediaKind::Video, true, MessageKind::Video, media.caption.trim().to_owned())
            }
            OutgoingMediaKind::Sticker => {
                (MediaKind::Sticker, false, MessageKind::Image, String::new())
            }
            // A document or audio file's caption is its
            // body and its file name rides
            // `document_name`, the received message's
            // split; the echo stamps both below.
            OutgoingMediaKind::Document => {
                (MediaKind::Document, false, MessageKind::Document, media.caption.trim().to_owned())
            }
            OutgoingMediaKind::Audio => {
                (MediaKind::Audio, false, MessageKind::Document, media.caption.trim().to_owned())
            }
            // A recorded note: the voice kind with the
            // Opus mime the shell states, no caption and
            // no file name, the egui recording send.
            OutgoingMediaKind::Voice => {
                (MediaKind::Voice, false, MessageKind::Voice, String::new())
            }
        };
        let wire_id = mint_message_id();
        self.send(WireCommand::SendMedia {
            chat_jid: jid.clone(),
            send_id: Some(wire_id.clone()),
            kind: wire_kind,
            data: media.data.clone(),
            mime: media.mime.clone(),
            caption: media.caption.trim().to_owned(),
            file_name: media.file_name.clone(),
            gif_playback,
            seconds: media.seconds,
            view_once: media.view_once,
            ephemeral_secs: self.ephemeral_secs(&jid),
        })?;
        // The echo paints the sent pixels at once for
        // the image kinds, the egui sticker and staged
        // photo seeding; a document or audio file carries
        // no preview bytes.
        // A video's bytes are its moving picture, not a
        // poster: they file as the local source below,
        // never as paintable media bytes.
        let bytes: Option<PhotoBytes> = match media.kind {
            OutgoingMediaKind::Photo | OutgoingMediaKind::Sticker => {
                Some(Arc::from(media.data.as_slice()))
            }
            OutgoingMediaKind::Video
            | OutgoingMediaKind::Gif
            | OutgoingMediaKind::Document
            | OutgoingMediaKind::Audio
            | OutgoingMediaKind::Voice => None,
        };
        let echo = self.file_send_echo(
            chat_id,
            &jid,
            wire_id,
            kind,
            body,
            bytes,
            media.view_once,
            media.kind == OutgoingMediaKind::Photo,
        );
        if matches!(media.kind, OutgoingMediaKind::Video | OutgoingMediaKind::Gif)
            && !media.view_once
        {
            // The echo plays from the bytes just sent,
            // the local source a fetched video would land
            // as; a view-once send keeps none.
            let key = (jid.clone(), self.ids().message_wire[&echo].1.clone());
            if let Some(message) = self.messages.get_mut(&key) {
                message.video_secs = media.seconds;
                message.gif_playback = media.kind == OutgoingMediaKind::Gif;
                message.video_source =
                    Some(crate::model::FetchedVideoSource::Bytes(Arc::from(media.data.as_slice())));
                message.video_fetch = crate::model::StatusMediaFetch::Ready;
            }
            if let Some(meta) = self.message_meta.get_mut(&key) {
                meta.is_video = true;
            }
        }
        if matches!(media.kind, OutgoingMediaKind::Document | OutgoingMediaKind::Audio) {
            // The echo card states the file it sent:
            // its name and honest size at once, the
            // received card's sub-line.
            let key = (jid.clone(), self.ids().message_wire[&echo].1.clone());
            if let Some(message) = self.messages.get_mut(&key) {
                message.document_name =
                    media.file_name.clone().filter(|name| !name.trim().is_empty());
                message.document_size_bytes = media.data.len() as u64;
            }
        }
        if media.kind == OutgoingMediaKind::Voice {
            // The echo bubble states the recorded length
            // and measured waveform at once, the egui
            // live voice echo.
            let key = (jid.clone(), self.ids().message_wire[&echo].1.clone());
            if let Some(message) = self.messages.get_mut(&key) {
                message.voice_secs = media.seconds;
                message.voice_waveform =
                    media.waveform.clone().map(|waveform| Arc::from(waveform.as_slice()));
            }
            if let Some(meta) = self.message_meta.get_mut(&key) {
                meta.is_voice = true;
            }
        }
        Ok(echo)
    }

    fn send_location(
        &mut self,
        chat_id: ChatId,
        name: &str,
        latitude: f64,
        longitude: f64,
    ) -> BackendResult<MessageId> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        if !latitude.is_finite()
            || !longitude.is_finite()
            || !(-90.0..=90.0).contains(&latitude)
            || !(-180.0..=180.0).contains(&longitude)
        {
            return Err(BackendError::Invalid(
                "Latitude and longitude must be decimal numbers within range.",
            ));
        }
        let wire_id = mint_message_id();
        self.send(WireCommand::SendLocation {
            chat_jid: jid.clone(),
            send_id: Some(wire_id.clone()),
            name: name.trim().to_owned(),
            latitude,
            longitude,
            ephemeral_secs: self.ephemeral_secs(&jid),
        })?;
        Ok(self.file_send_echo(
            chat_id,
            &jid,
            wire_id,
            MessageKind::Location,
            name.trim().to_owned(),
            None,
            false,
            false,
        ))
    }

    fn contacts(&self) -> Vec<ContactCard> {
        // The egui contact picker's roster rule: direct
        // chats whose address is a phone number, named
        // as the roster names them, alphabetical. A LID
        // address carries no number to send, so it never
        // stands here.
        let mut contacts: Vec<ContactCard> = self
            .chats
            .iter()
            .filter(|(_, entry)| entry.wire_kind == LiveChatKind::Dm)
            .filter_map(|(jid, entry)| {
                let user = jid.strip_suffix("@s.whatsapp.net")?;
                if user.is_empty() || !user.chars().all(|ch| ch.is_ascii_digit()) {
                    return None;
                }
                Some(ContactCard {
                    chat_id: entry.chat.id,
                    name: entry.chat.name.clone(),
                    phone: user.to_owned(),
                })
            })
            .collect();
        contacts.sort_by(|a, b| {
            a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.phone.cmp(&b.phone))
        });
        contacts
    }

    fn send_contact(
        &mut self,
        chat_id: ChatId,
        name: &str,
        phone: &str,
    ) -> BackendResult<MessageId> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        if name.trim().is_empty() || !phone.chars().any(|ch| ch.is_ascii_digit()) {
            return Err(BackendError::Invalid("A contact needs a name and a phone number."));
        }
        let wire_id = mint_message_id();
        self.send(WireCommand::SendContact {
            chat_jid: jid.clone(),
            send_id: Some(wire_id.clone()),
            name: name.trim().to_owned(),
            phone: phone.to_owned(),
            ephemeral_secs: self.ephemeral_secs(&jid),
        })?;
        let echo = self.file_send_echo(
            chat_id,
            &jid,
            wire_id,
            MessageKind::Contact,
            name.trim().to_owned(),
            None,
            false,
            false,
        );
        // The echo paints the card at once, name and
        // number standing, the egui live contact echo;
        // the confirming upsert restates both.
        let key = (jid.clone(), self.ids().message_wire[&echo].1.clone());
        if let Some(message) = self.messages.get_mut(&key) {
            message.contact =
                Some(ContactMessage { name: name.trim().to_owned(), phone: phone.to_owned() });
        }
        Ok(echo)
    }

    fn forward_message(&mut self, id: MessageId, to: ChatId) -> BackendResult<()> {
        self.poll();
        let ((from_jid, message_id), _, _) = self.message_target(id)?;
        if self.messages.get(&(from_jid.clone(), message_id.clone())).is_some_and(|m| m.view_once) {
            return Err(BackendError::Invalid("View-once media cannot be forwarded."));
        }
        if self.messages.get(&(from_jid.clone(), message_id.clone())).is_some_and(|m| m.deleted) {
            return Err(BackendError::Invalid("This message was deleted."));
        }
        let to_jid = self.chat_jid(to)?;
        // Dispatch only, no optimistic copy: the forward
        // lands from its own upsert in the target chat.
        self.send(WireCommand::ForwardMessage {
            from_chat_jid: from_jid,
            message_id,
            to_chat_jid: to_jid,
        })
    }

    fn download_media(&mut self, id: MessageId) -> BackendResult<()> {
        self.poll();
        let ((chat_jid, message_id), _, _) = self.message_target(id)?;
        if self.messages.get(&(chat_jid.clone(), message_id.clone())).is_some_and(|m| m.view_once) {
            return Err(BackendError::Invalid("View-once media cannot be saved."));
        }
        // No archived document reference rides the port
        // model yet, so a document from before this
        // session answers through the backend's own
        // failure event rather than a guessed reference.
        self.send(WireCommand::DownloadMedia { chat_jid, message_id, document_ref: None })
    }

    fn edit_message(&mut self, id: MessageId, new_body: &str) -> BackendResult<()> {
        self.poll();
        if new_body.trim().is_empty() {
            return Err(BackendError::EmptyMessage);
        }
        let ((chat_jid, message_id), _, _) = self.message_target(id)?;
        // Dispatch first: the failure event that would
        // roll the local apply back can only answer a
        // command that left. A channel update edits
        // through the channel contract, the egui rule;
        // its failure settles through the channel
        // settlement the channels lane already wires.
        if chat_jid.ends_with("@newsletter") {
            self.send(WireCommand::EditChannelUpdate {
                jid: chat_jid.clone(),
                message_id: message_id.clone(),
                text: new_body.trim().to_owned(),
            })?;
        } else {
            self.send(WireCommand::EditMessage {
                chat_jid: chat_jid.clone(),
                message_id: message_id.clone(),
                new_body: new_body.trim().to_owned(),
            })?;
        }
        let key = (chat_jid, message_id);
        if let Some(message) = self.messages.get(&key) {
            let previous = (message.body.clone(), message.edited);
            let optimistic = (new_body.trim().to_owned(), true);
            push_pending(&mut self.pending_edits, key.clone(), (previous, optimistic));
        }
        if let Some(message) = self.messages.get_mut(&key) {
            message.body = new_body.trim().to_owned();
            message.edited = true;
        }
        let chat_id = self.ids().chat(&key.0);
        self.pending.push(PortEvent::MessageEdited { chat_id, message_id: id });
        Ok(())
    }

    fn set_recording(&mut self, chat_id: ChatId, recording: bool) -> BackendResult<()> {
        self.poll();
        let chat_jid = self.chat_jid(chat_id)?;
        self.send(WireCommand::SetRecording { chat_jid, recording })
    }

    fn mark_voice_played(&mut self, id: MessageId) -> BackendResult<()> {
        self.poll();
        let ((chat_jid, message_id), sender_jid, from_me) = self.message_target(id)?;
        // The local played record lands first, before
        // the receipt's addressing: a note that started
        // playing in this client is played in this
        // client, the egui rule.
        if let Some(message) = self.messages.get_mut(&(chat_jid.clone(), message_id.clone())) {
            message.voice_played = true;
        }
        // Own notes earn no receipt.
        if from_me {
            return Ok(());
        }
        self.send(WireCommand::MarkAsPlayed { chat_jid, sender_jid, message_ids: vec![message_id] })
    }

    fn fetch_voice(&mut self, id: MessageId) -> BackendResult<()> {
        self.poll();
        let ((chat_jid, message_id), _, _) = self.message_target(id)?;
        let key = (chat_jid.clone(), message_id.clone());
        if self.messages.get(&key).is_some_and(|m| m.view_once) {
            return Err(BackendError::Invalid(
                "View once voice message. For your privacy, it opens only on your phone.",
            ));
        }
        // The user's own tap: a fetch already running
        // is the answer, a failed or evicted one asks
        // again.
        if self.message_meta.get(&key).is_some_and(|meta| meta.voice_fetch == PhotoFetch::Loading) {
            return Ok(());
        }
        let voice_ref = self.message_meta.get(&key).and_then(|meta| meta.voice_ref.clone());
        match self.send(WireCommand::FetchVoice { chat_jid, message_id, voice_ref }) {
            Ok(()) => {
                if let Some(meta) = self.message_meta.get_mut(&key) {
                    meta.voice_fetch = PhotoFetch::Loading;
                }
                Ok(())
            }
            Err(error) => {
                if let Some(meta) = self.message_meta.get_mut(&key) {
                    meta.voice_fetch = PhotoFetch::Failed;
                }
                Err(error)
            }
        }
    }

    fn prefetch_voice(&mut self, id: MessageId) -> BackendResult<bool> {
        self.poll();
        let Some(key) = self.ids().message_wire.get(&id).cloned() else {
            return Ok(false);
        };
        // Auto-download asks once per note: idle only,
        // never view-once, and a failed or landed note
        // waits for the user's tap instead of retrying
        // on every row refresh. Only a dispatched fetch
        // reports true, so the shell fetching mark
        // never strands over a no-op.
        let voice_ref = {
            let Some(meta) = self.message_meta.get_mut(&key) else {
                return Ok(false);
            };
            if !meta.is_voice || meta.view_once || meta.voice_fetch != PhotoFetch::Idle {
                return Ok(false);
            }
            meta.voice_fetch = PhotoFetch::Loading;
            meta.voice_ref.clone()
        };
        let (chat_jid, message_id) = key.clone();
        if self.send(WireCommand::FetchVoice { chat_jid, message_id, voice_ref }).is_err() {
            if let Some(meta) = self.message_meta.get_mut(&key) {
                meta.voice_fetch = PhotoFetch::Failed;
            }
            return Err(BackendError::Unavailable("backend worker is gone".to_owned()));
        }
        Ok(true)
    }

    fn spell_names(&self) -> Vec<String> {
        // The live name directory whole beside the
        // chat titles the shell adds, a superset of
        // the egui session names: learned sender,
        // member and
        // direct-chat names, saved contacts, certified
        // names, group and community member rows, the
        // senders standing on filed messages, and the
        // own profile name.
        let mut names: Vec<String> = self.names.values().cloned().collect();
        names.extend(self.saved_contacts.values().cloned());
        names.extend(self.verified_names.values().flatten().cloned());
        for members in self.group_members.values().chain(self.community_members.values()) {
            names.extend(members.iter().map(|member| member.label.clone()));
        }
        for message in self.messages.values() {
            if let Sender::Other(name) = &message.sender {
                names.push(name.clone());
            }
        }
        if !self.settings.profile_name.is_empty() {
            names.push(self.settings.profile_name.clone());
        }
        names.retain(|name| {
            !name.trim().is_empty() && !name.contains('\u{2022}') && !is_phone_label(name)
        });
        names.sort();
        names.dedup();
        names
    }

    fn fetch_video(&mut self, id: MessageId) -> BackendResult<()> {
        self.poll();
        let ((chat_jid, message_id), _, _) = self.message_target(id)?;
        let key = (chat_jid.clone(), message_id.clone());
        let Some(message) = self.messages.get(&key) else {
            return Err(BackendError::UnknownMessage(id));
        };
        if message.kind != MessageKind::Video {
            return Err(BackendError::Invalid("That message is not a video."));
        }
        if message.view_once {
            return Err(BackendError::Invalid(
                "View once video. For your privacy, it opens only on your phone.",
            ));
        }
        if message.video_source.is_some() {
            self.pending.push(PortEvent::VideoReady { message_id: id });
            return Ok(());
        }
        if message.video_fetch == crate::model::StatusMediaFetch::Loading {
            return Ok(());
        }
        let video_ref = self.message_meta.get(&key).and_then(|meta| meta.video_ref.clone());
        match self.send(WireCommand::FetchVideo {
            chat_jid,
            message_id,
            video_ref,
            view_once: false,
        }) {
            Ok(()) => {
                if let Some(message) = self.messages.get_mut(&key) {
                    message.video_fetch = crate::model::StatusMediaFetch::Loading;
                }
                Ok(())
            }
            Err(error) => {
                if let Some(message) = self.messages.get_mut(&key) {
                    message.video_fetch = crate::model::StatusMediaFetch::Failed;
                }
                Err(error)
            }
        }
    }

    fn request_video_posters(&mut self, ids: &[MessageId]) -> BackendResult<()> {
        self.poll();
        for id in ids {
            let Some(key) = self.ids().message_wire.get(id).cloned() else {
                continue;
            };
            // Only a video still standing on no poster
            // asks, once: the embedded thumbnail already
            // paints, a landed poster replaced it, and a
            // failed fetch waits, the egui
            // `ensure_poster_fetch` rule. View-once never
            // asks: its poster is sealed content.
            let has_poster =
                self.messages.get(&key).is_some_and(|message| message.media_bytes.is_some());
            if has_poster {
                continue;
            }
            let poster_ref = {
                let Some(meta) = self.message_meta.get_mut(&key) else {
                    continue;
                };
                if !meta.is_video || meta.view_once || meta.poster_fetch != PhotoFetch::Idle {
                    continue;
                }
                meta.poster_fetch = PhotoFetch::Loading;
                meta.poster_ref.clone()
            };
            let (chat_jid, message_id) = key.clone();
            if self
                .send(WireCommand::FetchVideoPoster { chat_jid, message_id, poster_ref })
                .is_err()
            {
                if let Some(meta) = self.message_meta.get_mut(&key) {
                    meta.poster_fetch = PhotoFetch::Failed;
                }
                return Err(BackendError::Unavailable("backend worker is gone".to_owned()));
            }
        }
        Ok(())
    }

    fn set_message_starred(&mut self, id: MessageId, starred: bool) -> BackendResult<()> {
        self.poll();
        // An archive star the session cache does not hold
        // still unstarrs: the starred read filed its wire
        // target, so the command dispatches the same way.
        let (key, sender_jid, from_me) = match self.message_target(id) {
            Ok(target) => target,
            Err(error) => {
                let filed = self
                    .archive_star_targets
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .get(&id)
                    .cloned();
                match filed {
                    Some((chat_jid, message_id, sender_jid, from_me)) => {
                        let sender_jid =
                            if !from_me && chat_jid.ends_with("@g.us") { sender_jid } else { None };
                        ((chat_jid, message_id), sender_jid, from_me)
                    }
                    None => return Err(error),
                }
            }
        };
        let previous = self.messages.get(&key).map_or(!starred, |message| message.starred);
        if previous == starred && self.messages.contains_key(&key) {
            return Ok(());
        }
        self.send(WireCommand::StarMessage {
            chat_jid: key.0.clone(),
            message_id: key.1.clone(),
            sender_jid,
            from_me,
            star: starred,
        })?;
        // Optimistic, with the pre-write value held until
        // the wire settles it (see `pending_stars`). The
        // archive row hides at once on unstar and returns
        // on a re-star, before the store row settles.
        push_pending(&mut self.pending_stars, key.clone(), (previous, starred));
        if let Some(message) = self.messages.get_mut(&key) {
            message.starred = starred;
        }
        {
            let mut unstarred =
                self.archive_unstarred.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if starred {
                unstarred.remove(&id);
            } else {
                unstarred.insert(id);
            }
        }
        let chat_id = self.ids().chat(&key.0);
        self.pending.push(PortEvent::MessageStarChanged { chat_id, message_id: id, starred });
        Ok(())
    }

    fn set_message_reaction(&mut self, id: MessageId, reaction: Option<&str>) -> BackendResult<()> {
        self.poll();
        let (key, sender_jid, from_me) = self.message_target(id)?;
        if self.messages[&key].deleted {
            return Err(BackendError::Invalid("A deleted message cannot be reacted to."));
        }
        if self.messages[&key].my_reaction.as_deref() == reaction {
            return Ok(());
        }
        // A channel post reacts through the channel route
        // only, never through a second pending snapshot
        // here: settlement is the channel lane's, keyed by
        // (channel JID, server ID).
        if key.0.ends_with("@newsletter") {
            // The one settlement authority: resolve the
            // channel and hand the pick to its verb, keyed
            // by (channel JID, server ID) there.
            // By JID, not by minted channel id: a post
            // opened from the chat list can react before
            // the channels roster ever listed it, and the
            // settlement queue keys by JID either way.
            let jid = key.0.clone();
            return self.settle_channel_reaction(
                &jid,
                &id.0.to_string(),
                reaction.unwrap_or_default(),
            );
        }
        // Dispatch first, the star discipline: the tally
        // move applies only once the command has left.
        self.send(WireCommand::React {
            chat_jid: key.0.clone(),
            message_id: key.1.clone(),
            sender_jid,
            from_me,
            emoji: reaction.unwrap_or_default().to_owned(),
        })?;
        let previous = self.messages[&key].my_reaction.clone();
        push_pending(
            &mut self.pending_reactions,
            key.clone(),
            (previous, reaction.map(str::to_owned)),
        );
        self.apply_reaction_tally(&key, reaction);
        let chat_id = self.ids().chat(&key.0);
        self.pending.push(PortEvent::MessageReactionChanged {
            chat_id,
            message_id: id,
            reaction: reaction.map(str::to_owned),
        });
        Ok(())
    }

    fn draft(&self, chat_id: ChatId) -> BackendResult<String> {
        let jid = self.chat_jid(chat_id)?;
        Ok(self.standing_draft(&jid).unwrap_or_default().to_owned())
    }

    fn drafts(&self) -> BTreeMap<ChatId, String> {
        let ids = self.ids();
        let mut drafts: BTreeMap<ChatId, String> = self
            .drafts
            .iter()
            .filter_map(|(jid, draft)| ids.chats.get(jid).map(|chat_id| (*chat_id, draft.clone())))
            .collect();
        // A restored draft joins the snapshot the moment
        // its chat is named, so the chat list previews it
        // after a restart before the chat is ever opened.
        for (jid, chat_id) in &ids.chats {
            if let Some(draft) = self.restored_drafts.get(&draft_document_key(jid)) {
                drafts.entry(*chat_id).or_insert_with(|| draft.clone());
            }
        }
        drafts
    }

    fn set_draft(&mut self, chat_id: ChatId, draft: &str) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        if self.standing_draft(&jid).unwrap_or_default() == draft {
            return Ok(());
        }
        // The edit supersedes any restored copy: from
        // here the parked map is the whole standing
        // draft, and the document rewrite below carries
        // it (or drops it, when cleared or whitespace).
        self.restored_drafts.remove(&draft_document_key(&jid));
        if draft.is_empty() {
            self.drafts.remove(&jid);
        } else {
            self.drafts.insert(jid, draft.to_owned());
        }
        self.persist_drafts();
        self.pending.push(PortEvent::DraftChanged { chat_id, draft: draft.to_owned() });
        Ok(())
    }

    fn search_messages(&self, query: &str) -> Vec<SearchHit> {
        let query = query.trim();
        if query.is_empty() {
            return Vec::new();
        }
        if let Some(search) = &self.search {
            // The archive answers newest first; the port
            // contract is oldest first, so the bounded newest
            // page is reversed into port order. A failed read
            // answers empty and records its reason.
            return match self.archive_read(search(query, SEARCH_LIMIT)) {
                Some(hits) => self.archive_hits(hits),
                None => Vec::new(),
            };
        }
        // No archive attached: this session's cached messages
        // only. The shell labels the narrower scope through
        // `search_covers_archive`.
        let needle = query.to_lowercase();
        let mut hits: Vec<SearchHit> = self
            .messages
            .iter()
            .filter(|(_, message)| message.body.to_lowercase().contains(&needle))
            .map(|((chat_jid, _), message)| SearchHit {
                chat_id: message.chat_id,
                chat_name: self
                    .chats
                    .get(chat_jid)
                    .map_or_else(String::new, |entry| entry.chat.name.clone()),
                message: message.clone(),
            })
            .collect();
        hits.sort_by_key(|hit| (hit.message.sent_at, hit.message.id));
        hits
    }

    fn search_failure(&self) -> Option<String> {
        self.search_failure.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }

    fn search_covers_archive(&self) -> bool {
        self.search.is_some()
    }

    fn starred_messages(&self) -> Vec<SearchHit> {
        let unstarred: HashSet<MessageId> = self
            .archive_unstarred
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if let Some(starred) = &self.starred_search {
            // The archive's starred rows whole, newest
            // first, merged with any fresher cached star the
            // archive has not settled yet. A failed read
            // answers empty and records its reason.
            let Some(rows) = self.archive_read(starred()) else {
                return Vec::new();
            };
            let mut hits: Vec<SearchHit> = Vec::new();
            let mut seen: HashSet<MessageId> = HashSet::new();
            for (live, flags) in rows {
                // The store's flag bits (FLAG_DELETED,
                // FLAG_PINNED_MESSAGE), restated because the
                // default build carries no store dependency.
                if flags & 4 != 0 {
                    continue;
                }
                let mut ids = self.ids();
                let chat_id = ids.chat(&live.chat_jid);
                let message_id = ids.message(&live.chat_jid, &live.id);
                drop(ids);
                if unstarred.contains(&message_id) || !seen.insert(message_id) {
                    continue;
                }
                self.archive_star_targets
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .insert(
                        message_id,
                        (
                            live.chat_jid.clone(),
                            live.id.clone(),
                            live.sender_jid.clone(),
                            live.from_me,
                        ),
                    );
                let (kind, body) = message_kind_and_body(&live);
                hits.push(SearchHit {
                    chat_id,
                    chat_name: self
                        .chats
                        .get(&live.chat_jid)
                        .map_or_else(|| live.chat_jid.clone(), |entry| entry.chat.name.clone()),
                    message: Message {
                        id: message_id,
                        chat_id,
                        sender: if live.from_me {
                            Sender::Me
                        } else {
                            Sender::Other(
                                live.sender
                                    .clone()
                                    .or_else(|| live.sender_jid.clone())
                                    .unwrap_or_else(|| live.chat_jid.clone()),
                            )
                        },
                        kind,
                        body,
                        sent_at: minutes(live.timestamp),
                        status: if live.from_me {
                            MessageStatus::Sent
                        } else {
                            MessageStatus::Delivered
                        },
                        starred: true,
                        pinned: flags & 16 != 0,
                        forwarded: live.forwarded,
                        forwarding_score: live.forwarding_score,
                        deleted: false,
                        reply_to: None,
                        quoted_sender: None,
                        quoted_body: None,
                        reactions: Vec::new(),
                        my_reaction: None,
                        media_bytes: None,
                        view_once: live.view_once,
                        view_once_opened: false,
                        edited: false,
                        voice_secs: 0,
                        voice_waveform: None,
                        voice_played: false,
                        video_secs: 0,
                        gif_playback: false,
                        video_source: None,
                        video_fetch: crate::model::StatusMediaFetch::Ready,
                        poll: None,
                        contact: None,
                        display_body: None,
                        mention_spans: Vec::new(),
                        document_name: None,
                        document_size_bytes: 0,
                        document_page_count: None,
                        event: None,
                        order: None,
                        link_preview: None,
                        notice: None,
                    },
                });
            }
            for ((chat_jid, _), message) in &self.messages {
                if message.starred && !unstarred.contains(&message.id) && seen.insert(message.id) {
                    hits.push(SearchHit {
                        chat_id: message.chat_id,
                        chat_name: self
                            .chats
                            .get(chat_jid)
                            .map_or_else(String::new, |entry| entry.chat.name.clone()),
                        message: message.clone(),
                    });
                }
            }
            hits.sort_by_key(|hit| std::cmp::Reverse((hit.message.sent_at, hit.message.id)));
            return hits;
        }
        // No archive attached: this session's starred cache.
        let mut hits: Vec<SearchHit> = self
            .messages
            .iter()
            .filter(|(_, message)| message.starred && !unstarred.contains(&message.id))
            .map(|((chat_jid, _), message)| SearchHit {
                chat_id: message.chat_id,
                chat_name: self
                    .chats
                    .get(chat_jid)
                    .map_or_else(String::new, |entry| entry.chat.name.clone()),
                message: message.clone(),
            })
            .collect();
        hits.sort_by_key(|hit| std::cmp::Reverse((hit.message.sent_at, hit.message.id)));
        hits
    }

    fn search_messages_on(&self, query: &str, day: Option<i64>) -> Vec<SearchHit> {
        if !query.trim().is_empty() || day.is_none() {
            // The store search has no date parameter; the
            // day narrows its bounded hit page.
            return self
                .search_messages(query)
                .into_iter()
                .filter(|hit| day.is_none_or(|day| hit.message.sent_at.div_euclid(24 * 60) == day))
                .collect();
        }
        // Jump to date with no query: the archive's whole
        // local day where an archive stands, else this
        // session's cached messages from that day. The
        // shell labels the narrower scope.
        let day = day.unwrap_or_default();
        if let Some(day_search) = &self.day_search {
            let start = unix_from_wall_minutes(day * 24 * 60);
            let end = unix_from_wall_minutes((day + 1) * 24 * 60);
            return match self.archive_read(day_search(start, end, SEARCH_LIMIT)) {
                Some(hits) => self.archive_hits(hits),
                None => Vec::new(),
            };
        }
        let mut hits: Vec<SearchHit> = self
            .messages
            .iter()
            .filter(|(_, message)| message.sent_at.div_euclid(24 * 60) == day)
            .map(|((chat_jid, _), message)| SearchHit {
                chat_id: message.chat_id,
                chat_name: self
                    .chats
                    .get(chat_jid)
                    .map_or_else(String::new, |entry| entry.chat.name.clone()),
                message: message.clone(),
            })
            .collect();
        hits.sort_by_key(|hit| (hit.message.sent_at, hit.message.id));
        hits
    }

    fn broadcast_lists(&self) -> Vec<BroadcastListInfo> {
        // The roster's broadcast chats, most recently
        // active first. No recipient roster stands
        // behind a linked-device list, so recipients stay
        // empty and the count unknown, never invented.
        let mut lists: Vec<BroadcastListInfo> = self
            .chats
            .iter()
            .filter(|(_, entry)| entry.chat.kind == ChatKind::Broadcast)
            .map(|(jid, entry)| BroadcastListInfo {
                id: jid.clone(),
                chat_id: Some(entry.chat.id),
                name: entry.chat.name.clone(),
                recipients: Vec::new(),
                recipient_count: None,
                last_activity: entry.chat.last_activity,
                unread_count: entry.chat.unread_count,
            })
            .collect();
        lists.sort_by_key(|list| std::cmp::Reverse(list.last_activity));
        lists
    }

    fn create_broadcast_list(
        &mut self,
        _name: &str,
        _recipients: &[String],
    ) -> BackendResult<String> {
        // No broadcast create stands in the contract:
        // lists are a phone surface on a linked device.
        Err(BackendError::Unsupported("broadcast lists on linked devices"))
    }

    fn update_broadcast_list(
        &mut self,
        _id: &str,
        _name: &str,
        _recipients: &[String],
    ) -> BackendResult<()> {
        Err(BackendError::Unsupported("broadcast lists on linked devices"))
    }

    fn delete_broadcast_list(&mut self, _id: &str) -> BackendResult<()> {
        Err(BackendError::Unsupported("broadcast lists on linked devices"))
    }

    fn send_broadcast_message(
        &mut self,
        _chat_id: ChatId,
        _body: &str,
    ) -> BackendResult<MessageId> {
        // The backend refuses sends addressed to a
        // broadcast list; refuse here before any echo
        // files under a send the wire will reject.
        Err(BackendError::Unsupported("broadcast lists on linked devices"))
    }

    fn privacy_records(&self) -> Vec<PrivacyRecord> {
        PrivacyCategory::ALL
            .into_iter()
            .filter_map(|category| {
                self.privacy.get(category.wire()).map(|value| PrivacyRecord {
                    category,
                    value: value.clone(),
                    exceptions: self
                        .privacy_exceptions
                        .get(category.wire())
                        .cloned()
                        .unwrap_or_default(),
                })
            })
            .collect()
    }

    fn set_privacy_value(&mut self, category: PrivacyCategory, value: &str) -> BackendResult<()> {
        self.poll();
        // Dispatch first; the mirror moves only once the
        // command left, and the answering PrivacyState
        // re-asserts the confirmed record, the egui rule.
        self.send(WireCommand::SetPrivacy {
            category: category.wire().to_owned(),
            value: value.to_owned(),
        })?;
        self.privacy.insert(category.wire().to_owned(), value.to_owned());
        self.pending.push(PortEvent::PrivacyChanged);
        Ok(())
    }

    fn set_privacy_exceptions(
        &mut self,
        category: PrivacyCategory,
        exceptions: &[String],
    ) -> BackendResult<()> {
        self.poll();
        if !category.has_exceptions() {
            return Err(BackendError::Invalid("that setting has no exception list"));
        }
        self.send(WireCommand::SetPrivacyExceptions {
            category: category.wire().to_owned(),
            jids: exceptions.to_vec(),
        })?;
        self.privacy.insert(category.wire().to_owned(), "contact_blacklist".to_owned());
        self.privacy_exceptions.insert(category.wire().to_owned(), exceptions.to_vec());
        self.pending.push(PortEvent::PrivacyChanged);
        Ok(())
    }

    fn statuses(&self) -> Vec<StatusUpdate> {
        let mut statuses: Vec<StatusUpdate> =
            self.statuses.values().map(|entry| entry.status.clone()).collect();
        statuses.sort_by(|a, b| {
            a.author_muted
                .cmp(&b.author_muted)
                .then_with(|| a.seen.cmp(&b.seen))
                .then_with(|| b.posted_at.cmp(&a.posted_at))
                .then_with(|| a.id.cmp(&b.id))
        });
        statuses
    }

    fn own_statuses(&self) -> Vec<StatusUpdate> {
        let mut own: Vec<StatusUpdate> =
            self.own_statuses.values().map(|entry| entry.status.clone()).collect();
        own.sort_by(|a, b| b.posted_at.cmp(&a.posted_at).then_with(|| a.id.cmp(&b.id)));
        own
    }

    fn unseen_status_count(&self) -> usize {
        self.statuses
            .values()
            .filter(|entry| !entry.status.seen && !entry.status.author_muted)
            .count()
    }

    fn mark_status_seen(&mut self, id: StatusId) -> BackendResult<()> {
        self.poll();
        let wire_id = self
            .ids()
            .status_wire
            .get(&id)
            .cloned()
            .filter(|wire_id| self.statuses.contains_key(wire_id))
            .ok_or(BackendError::UnknownStatus(id))?;
        if self.statuses[&wire_id].status.seen {
            // Once-guard: a second view sends no second receipt.
            return Ok(());
        }
        if self.settings.read_receipts {
            // The receipt leaves before the local mark lands, so
            // a dead channel cannot strand a seen status whose
            // author was never told.
            self.send(WireCommand::MarkAsRead {
                chat_jid: STATUS_BROADCAST_JID.to_owned(),
                sender_jid: Some(self.statuses[&wire_id].author_jid.clone()),
                message_ids: vec![wire_id.clone()],
            })?;
        }
        if let Some(entry) = self.statuses.get_mut(&wire_id) {
            entry.status.seen = true;
        }
        self.pending.push(PortEvent::StatusSeen(id));
        Ok(())
    }

    fn set_status_reaction(&mut self, id: StatusId, reaction: Option<char>) -> BackendResult<()> {
        self.poll();
        let wire_id = self
            .ids()
            .status_wire
            .get(&id)
            .cloned()
            .filter(|wire_id| self.statuses.contains_key(wire_id))
            .ok_or(BackendError::UnknownStatus(id))?;
        if self.statuses[&wire_id].status.my_reaction == reaction {
            return Ok(());
        }
        let author_jid = self.statuses[&wire_id].author_jid.clone();
        self.send(WireCommand::React {
            chat_jid: STATUS_BROADCAST_JID.to_owned(),
            message_id: wire_id.clone(),
            sender_jid: Some(author_jid),
            from_me: false,
            emoji: reaction.map_or_else(String::new, |emoji| emoji.to_string()),
        })?;
        let previous = self.statuses[&wire_id].status.my_reaction;
        self.pending_status_reactions.entry(wire_id.clone()).or_insert(previous);
        if let Some(entry) = self.statuses.get_mut(&wire_id) {
            entry.status.my_reaction = reaction;
        }
        self.pending.push(PortEvent::StatusReactionChanged { status_id: id, reaction });
        Ok(())
    }

    fn reply_to_status(&mut self, id: StatusId, text: &str) -> BackendResult<MessageId> {
        self.poll();
        let text = text.trim();
        if text.is_empty() {
            return Err(BackendError::EmptyMessage);
        }
        let wire_id = self
            .ids()
            .status_wire
            .get(&id)
            .cloned()
            .filter(|wire_id| self.statuses.contains_key(wire_id))
            .ok_or(BackendError::UnknownStatus(id))?;
        let (author_jid, author_name, excerpt) = {
            let entry = &self.statuses[&wire_id];
            (
                entry.author_jid.clone(),
                entry.status.author.clone(),
                entry.status.caption.chars().take(200).collect::<String>(),
            )
        };
        // Dispatch first: a dead channel leaves no echo
        // for a reply that never left, and the viewer
        // keeps the draft behind its failure note.
        let send_id = mint_message_id();
        let ephemeral_secs = self.ephemeral_secs(&author_jid);
        self.send(WireCommand::SendText {
            chat_jid: author_jid.clone(),
            send_id: Some(send_id.clone()),
            body: text.to_owned(),
            mentions: Vec::new(),
            quoted: Some(QuotedRef {
                message_id: wire_id,
                sender_jid: Some(author_jid.clone()),
                excerpt,
                remote_jid: Some(STATUS_BROADCAST_JID.to_owned()),
            }),
            ephemeral_secs,
        })?;
        // An author with no roster chat yet gains the
        // direct chat a reply starts, named from the
        // status itself until the roster upsert lands.
        if !self.chats.contains_key(&author_jid) {
            self.upsert_chat(LiveChat {
                jid: author_jid.clone(),
                title: author_name,
                kind: LiveChatKind::Dm,
                preview: String::new(),
                preview_sender: None,
                timestamp: now_unix_seconds(),
                unread: 0,
                unread_reported: false,
                archived: false,
                locked: false,
                pinned: false,
                ephemeral_secs: 0,
                muted: false,
                mute_until: 0,
                parent_jid: None,
                is_parent: false,
                from_history: false,
            });
        }
        let chat_id = self.ids().chat(&author_jid);
        Ok(self.file_send_echo(
            chat_id,
            &author_jid,
            send_id,
            MessageKind::Text,
            text.to_owned(),
            None,
            false,
            false,
        ))
    }

    fn status_contacts(&self) -> Vec<StatusContactInfo> {
        // The egui picker's set: direct-chat partners in
        // roster order first, resolved to canonical
        // forms and deduplicated by person, then saved
        // contacts the roster does not name, by name.
        let mut contacts: Vec<StatusContactInfo> = Vec::new();
        for (jid, entry) in &self.chats {
            if entry.wire_kind != LiveChatKind::Dm {
                continue;
            }
            let canonical = self.resolve_contact_address(jid);
            if contacts.iter().any(|contact| contact.id == canonical) {
                continue;
            }
            contacts.push(StatusContactInfo {
                id: canonical,
                name: entry.chat.name.clone(),
                chat_id: Some(entry.chat.id),
            });
        }
        let mut extra: Vec<StatusContactInfo> = self
            .saved_contacts
            .iter()
            .filter(|(jid, _)| !contacts.iter().any(|contact| contact.id == **jid))
            .map(|(jid, name)| StatusContactInfo {
                id: jid.clone(),
                name: name.clone(),
                chat_id: self.ids().chats.get(jid).copied(),
            })
            .collect();
        extra.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        contacts.extend(extra);
        contacts
    }

    fn status_audience(&self) -> Option<StatusAudience> {
        self.status_audience.clone()
    }

    fn fetch_status_privacy(&mut self) -> BackendResult<()> {
        self.poll();
        if self.status_audience.is_some() || self.status_privacy_asked {
            return Ok(());
        }
        self.send(WireCommand::FetchStatusPrivacy)?;
        self.status_privacy_asked = true;
        Ok(())
    }

    fn set_status_privacy(
        &mut self,
        mode: StatusAudienceMode,
        list: &[String],
        share_facebook: Option<bool>,
        share_instagram: Option<bool>,
    ) -> BackendResult<()> {
        self.poll();
        let jids: Vec<String> =
            list.iter().map(|address| self.resolve_contact_address(address)).collect();
        // Dispatch first: the mirror records the change
        // only once the command has left, so a dead
        // channel leaves the known audience alone. The
        // backend's answer re-asserts the record it
        // holds, so a rejected change reconciles it.
        self.send(WireCommand::SetStatusPrivacy {
            mode: mode.wire().to_owned(),
            jids: jids.clone(),
            share_to_fb: share_facebook,
            share_to_ig: share_instagram,
        })?;
        let mut audience = self.status_audience.clone().unwrap_or_default();
        audience.mode = mode;
        audience.list = jids;
        if let Some(on) = share_facebook {
            audience.share_facebook = on;
        }
        if let Some(on) = share_instagram {
            audience.share_instagram = on;
        }
        self.status_audience = Some(audience);
        self.status_privacy_asked = true;
        self.pending.push(PortEvent::StatusAudienceChanged);
        Ok(())
    }

    fn post_text_status(
        &mut self,
        text: &str,
        background_argb: u32,
        font: u8,
    ) -> BackendResult<()> {
        self.poll();
        let text = text.trim();
        if text.is_empty() {
            return Err(BackendError::Invalid("Type a status first."));
        }
        let recipients = self.status_recipients();
        if recipients.is_empty() {
            return Err(BackendError::Invalid(
                "Nobody to post to yet. Your status goes to your saved contacts.",
            ));
        }
        let privacy = self
            .status_audience
            .as_ref()
            .map_or(StatusAudienceMode::Contacts, |audience| audience.mode)
            .post_privacy()
            .to_owned();
        self.send(WireCommand::PostTextStatus {
            text: text.to_owned(),
            recipients: recipients.clone(),
            privacy,
            background_argb,
            font,
        })?;
        self.last_status_audience = recipients;
        self.pending_status_bg_argb = background_argb;
        Ok(())
    }

    fn post_media_status(&mut self, media: &OutgoingStatusMedia) -> BackendResult<()> {
        self.poll();
        if media.data.is_empty() {
            return Err(BackendError::Invalid("That file could not be read."));
        }
        let recipients = self.status_recipients();
        if recipients.is_empty() {
            return Err(BackendError::Invalid(
                "Nobody to post to yet. Your status goes to your saved contacts.",
            ));
        }
        let privacy = self
            .status_audience
            .as_ref()
            .map_or(StatusAudienceMode::Contacts, |audience| audience.mode)
            .post_privacy()
            .to_owned();
        self.send(WireCommand::PostMediaStatus {
            kind: if media.video { MediaKind::Video } else { MediaKind::Photo },
            data: media.data.clone(),
            mime: media.mime.clone(),
            caption: media.caption.trim().to_owned(),
            thumbnail: media.thumbnail.clone(),
            seconds: media.seconds,
            recipients: recipients.clone(),
            privacy,
        })?;
        self.last_status_audience = recipients;
        self.pending_status_media = Some(media.clone());
        Ok(())
    }

    fn delete_status(&mut self, id: StatusId) -> BackendResult<()> {
        self.poll();
        let wire_id = self
            .ids()
            .status_wire
            .get(&id)
            .cloned()
            .filter(|wire_id| self.own_statuses.contains_key(wire_id))
            .ok_or(BackendError::UnknownStatus(id))?;
        // The revoke fans out to the audience this post
        // itself used, then the most recent post's, then
        // the current audience for a post made on another
        // device. Nothing leaves the local list until
        // `StatusDeleted` confirms it.
        let recipients = match self.status_post_audiences.get(&wire_id) {
            Some(audience) if !audience.is_empty() => audience.clone(),
            _ if !self.last_status_audience.is_empty() => self.last_status_audience.clone(),
            _ => self.status_recipients(),
        };
        if recipients.is_empty() {
            return Err(BackendError::Invalid(
                "Nobody to post to yet. Your status goes to your saved contacts.",
            ));
        }
        self.send(WireCommand::DeleteStatus { message_id: wire_id, recipients })
    }

    fn set_status_author_muted(&mut self, author_address: &str, muted: bool) -> BackendResult<()> {
        self.poll();
        // Dispatch first, mirror after: a dead channel
        // leaves the feed's muted section alone.
        self.send(WireCommand::SetStatusMute { author_jid: author_address.to_owned(), muted })?;
        if muted {
            self.muted_status_authors.insert(author_address.to_owned());
        } else {
            self.muted_status_authors.remove(author_address);
        }
        for entry in self.statuses.values_mut() {
            if entry.author_jid == author_address {
                entry.status.author_muted = muted;
            }
        }
        self.pending.push(PortEvent::StatusAuthorMuteChanged {
            author_address: author_address.to_owned(),
            muted,
        });
        Ok(())
    }

    fn fetch_status_media(&mut self, id: StatusId, retry: bool) -> BackendResult<()> {
        self.poll();
        let wire_id = self.status_wire_id(id)?;
        let command = {
            let entry = self
                .statuses
                .get_mut(&wire_id)
                .or_else(|| self.own_statuses.get_mut(&wire_id))
                .expect("wire id filtered to a standing status");
            match entry.status.media_fetch {
                // Landed or already in flight: the retry
                // gesture re-arms a failure only, never a
                // second fetch beside the first.
                StatusMediaFetch::Ready | StatusMediaFetch::Loading => return Ok(()),
                StatusMediaFetch::Failed if !retry => return Ok(()),
                _ => {}
            }
            let command = match entry.status.kind {
                StatusKind::Photo => WireCommand::FetchPhoto {
                    chat_jid: STATUS_BROADCAST_JID.to_owned(),
                    message_id: wire_id.clone(),
                    photo_ref: entry.photo_ref.clone(),
                },
                StatusKind::Video { .. } => WireCommand::FetchVideo {
                    chat_jid: STATUS_BROADCAST_JID.to_owned(),
                    message_id: wire_id.clone(),
                    video_ref: entry.video_ref.clone(),
                    view_once: false,
                },
                _ => return Ok(()),
            };
            entry.status.media_fetch = StatusMediaFetch::Loading;
            command
        };
        if let Err(error) = self.send(command) {
            self.settle_status_media_fetch(&wire_id, StatusMediaFetch::Failed);
            return Err(error);
        }
        Ok(())
    }

    fn forward_status(&mut self, id: StatusId, to: ChatId) -> BackendResult<()> {
        self.poll();
        let wire_id = self.status_wire_id(id)?;
        let to_jid = self.chat_jid(to)?;
        // Dispatch only, no optimistic copy: the forward
        // lands from its own upsert in the target chat,
        // and a status the session cache never held (a
        // history-synced post) answers the backend's
        // session-only refusal as the shell's notice.
        self.send(WireCommand::ForwardMessage {
            from_chat_jid: STATUS_BROADCAST_JID.to_owned(),
            message_id: wire_id,
            to_chat_jid: to_jid,
        })
    }

    fn download_status_media(&mut self, id: StatusId) -> BackendResult<()> {
        self.poll();
        let wire_id = self.status_wire_id(id)?;
        let kind = self
            .statuses
            .get(&wire_id)
            .or_else(|| self.own_statuses.get(&wire_id))
            .map(|entry| &entry.status.kind)
            .expect("wire id filtered to a standing status");
        if !matches!(kind, StatusKind::Photo | StatusKind::Video { .. }) {
            return Err(BackendError::Invalid("That status has no photo or video to save."));
        }
        // No archived reference rides this command, so a
        // status from before this session answers through
        // the backend's own failure event rather than a
        // guessed reference, the message download's rule.
        self.send(WireCommand::DownloadMedia {
            chat_jid: STATUS_BROADCAST_JID.to_owned(),
            message_id: wire_id,
            document_ref: None,
        })
    }

    fn channels(&self) -> Vec<Channel> {
        let mut channels: Vec<Channel> =
            self.channels.keys().filter_map(|jid| self.channel_snapshot(jid)).collect();
        channels.sort_by(|a, b| {
            b.last_activity
                .cmp(&a.last_activity)
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.id.cmp(&b.id))
        });
        channels
    }

    fn channel_unread_count(&self) -> u32 {
        self.channels()
            .iter()
            .filter(|channel| !channel.muted)
            .map(|channel| channel.unread_count)
            .sum()
    }

    fn mark_channel_read(&mut self, id: ChannelId) -> BackendResult<()> {
        self.poll();
        let jid = self
            .ids()
            .channel_wire
            .get(&id)
            .cloned()
            .filter(|jid| self.channels.contains_key(jid))
            .ok_or(BackendError::UnknownChannel(id))?;
        // A channel's unread lives on its roster chat row, so
        // marking the channel read is marking that chat read.
        self.send(WireCommand::MarkChatRead { chat_jid: jid.clone() })?;
        if let Some(entry) = self.chats.get_mut(&jid) {
            entry.chat.set_unread_count(0);
        }
        if let Some(entry) = self.channels.get_mut(&jid) {
            entry.channel.unread_count = 0;
        }
        if let Some(snapshot) = self.channel_snapshot(&jid) {
            self.pending.push(PortEvent::ChannelUpdated(snapshot));
        }
        Ok(())
    }

    fn set_channel_muted(&mut self, id: ChannelId, muted: bool) -> BackendResult<()> {
        self.poll();
        let jid = self
            .ids()
            .channel_wire
            .get(&id)
            .cloned()
            .filter(|jid| self.channels.contains_key(jid))
            .ok_or(BackendError::UnknownChannel(id))?;
        let previous = self.channels[&jid].channel.muted;
        if previous == muted {
            return Ok(());
        }
        self.send(WireCommand::SetChannelMuted { jid: jid.clone(), muted })?;
        self.pending_channel_mutes.entry(jid.clone()).or_default().push(previous, muted);
        if let Some(entry) = self.channels.get_mut(&jid) {
            entry.channel.muted = muted;
        }
        if let Some(snapshot) = self.channel_snapshot(&jid) {
            self.pending.push(PortEvent::ChannelUpdated(snapshot));
        }
        Ok(())
    }

    fn set_channel_following(&mut self, id: ChannelId, following: bool) -> BackendResult<()> {
        self.poll();
        let jid = self
            .ids()
            .channel_wire
            .get(&id)
            .cloned()
            .filter(|jid| self.channels.contains_key(jid))
            .ok_or(BackendError::UnknownChannel(id))?;
        if self.channels[&jid].channel.following == following {
            return Ok(());
        }
        if following {
            self.send(WireCommand::FollowChannel { jid: jid.clone() })?;
        } else {
            self.send(WireCommand::UnfollowChannel { jid: jid.clone() })?;
        }
        let previous = self.channels[&jid].channel.following;
        self.pending_channel_follows.entry(jid.clone()).or_insert(previous);
        if let Some(entry) = self.channels.get_mut(&jid) {
            entry.channel.following = following;
            if !entry.channel.role.can_post() {
                entry.channel.role =
                    if following { ChannelRole::Follower } else { ChannelRole::Guest };
            }
        }
        if let Some(snapshot) = self.channel_snapshot(&jid) {
            self.pending.push(PortEvent::ChannelUpdated(snapshot));
        }
        Ok(())
    }

    fn set_channel_reaction(
        &mut self,
        id: ChannelId,
        post_id: &str,
        emoji: &str,
    ) -> BackendResult<()> {
        let jid = self.channel_jid(id)?;
        self.settle_channel_reaction(&jid, post_id, emoji)
    }

    fn set_channel_follower_muted(&mut self, id: ChannelId, muted: bool) -> BackendResult<()> {
        self.poll();
        let jid = self.channel_jid(id)?;
        let previous = self.channels[&jid].channel.follower_muted;
        if previous == muted {
            return Ok(());
        }
        self.send(WireCommand::SetChannelFollowerMuted { jid: jid.clone(), muted })?;
        self.pending_follower_mutes.entry(jid.clone()).or_default().push(previous, muted);
        if let Some(entry) = self.channels.get_mut(&jid) {
            entry.channel.follower_muted = muted;
        }
        if let Some(snapshot) = self.channel_snapshot(&jid) {
            self.pending.push(PortEvent::ChannelUpdated(snapshot));
        }
        Ok(())
    }

    fn set_channel_favorite(&mut self, id: ChannelId, favorite: bool) -> BackendResult<()> {
        self.poll();
        let jid = self.channel_jid(id)?;
        // The favorite flag lives on the roster chat row;
        // a channel whose row has not landed yet cannot
        // carry the write, so refuse instead of settling
        // in a channel-only set.
        let Some(chat_id) =
            self.ids().chats.get(&jid).copied().filter(|_| self.chats.contains_key(&jid))
        else {
            return Err(BackendError::Invalid(
                "That channel is still loading. Try again in a moment.",
            ));
        };
        self.set_favorite(chat_id, favorite)?;
        if let Some(snapshot) = self.channel_snapshot(&jid) {
            self.pending.push(PortEvent::ChannelUpdated(snapshot));
        }
        Ok(())
    }

    fn set_channel_blocked(&mut self, id: ChannelId, blocked: bool) -> BackendResult<()> {
        self.poll();
        let jid = self.channel_jid(id)?;
        let previous = self.blocked_jids.contains(&jid);
        if previous == blocked {
            return Ok(());
        }
        self.send(WireCommand::BlockContact { chat_jid: jid.clone(), block: blocked })?;
        self.pending_blocks.entry(jid.clone()).or_default().push(previous, blocked);
        if blocked {
            self.blocked_jids.insert(jid.clone());
        } else {
            self.blocked_jids.remove(&jid);
        }
        self.update_chat(&jid, |chat| chat.blocked = blocked);
        if let Some(snapshot) = self.channel_snapshot(&jid) {
            self.pending.push(PortEvent::ChannelUpdated(snapshot));
        }
        self.persist_account_sets();
        Ok(())
    }

    fn channel_posts(&self, id: ChannelId) -> Vec<ChannelPost> {
        let Some(jid) = self.ids().channel_wire.get(&id).cloned() else {
            return Vec::new();
        };
        if !self.channels.contains_key(&jid) {
            return Vec::new();
        }
        let mut posts: Vec<ChannelPost> = self
            .messages
            .iter()
            .filter(|((chat_jid, _), _)| chat_jid == &jid)
            .map(|(key, message)| {
                let meta = self.message_meta.get(key);
                let poll = meta.and_then(|meta| meta.poll.clone());
                ChannelPost {
                    id: message.id.0.to_string(),
                    kind: if poll.is_some() {
                        ChannelPostKind::Poll
                    } else {
                        match message.kind {
                            MessageKind::Text => ChannelPostKind::Text,
                            MessageKind::Image => ChannelPostKind::Image,
                            // A channel video post keeps its
                            // kind: the stream tile paints the
                            // poster with its duration, never
                            // as a plain photo.
                            MessageKind::Video => ChannelPostKind::Video,
                            MessageKind::Voice => ChannelPostKind::Voice,
                            MessageKind::Document => ChannelPostKind::Document,
                            MessageKind::Location
                            | MessageKind::Contact
                            | MessageKind::Unsupported
                            | MessageKind::Event
                            | MessageKind::Order
                            | MessageKind::Notice => ChannelPostKind::Unsupported,
                            MessageKind::Poll => ChannelPostKind::Poll,
                        }
                    },
                    body: message.body.clone(),
                    sent_at: message.sent_at,
                    media_bytes: message.media_bytes.clone(),
                    duration_secs: match message.kind {
                        MessageKind::Video => message.video_secs,
                        MessageKind::Voice => message.voice_secs,
                        _ => 0,
                    },
                    document_name: message.document_name.clone(),
                    reactions: meta.map_or_else(Vec::new, |meta| meta.reactions.clone()),
                    my_reaction: meta.and_then(|meta| meta.my_reaction.clone()),
                    poll,
                    views: meta.and_then(|meta| meta.views),
                    edited: message.edited,
                }
            })
            .collect();
        posts.sort_by_key(|post| post.sent_at);
        posts
    }

    fn demote_channel_admin(&mut self, id: ChannelId, user_jid: &str) -> BackendResult<()> {
        self.poll();
        let jid = self.channel_jid(id)?;
        if self.channels[&jid].channel.role != ChannelRole::Owner {
            return Err(BackendError::Invalid("Only the channel owner can demote an admin."));
        }
        if !valid_user_jid(user_jid) {
            return Err(BackendError::Invalid("Enter a valid phone number or address."));
        }
        // Dispatch only: the admin roster is the
        // server's, and `ChannelAdminDemoted` confirms.
        self.send(WireCommand::DemoteChannelAdmin { jid, user_jid: user_jid.trim().to_owned() })
    }

    fn transfer_channel_ownership(&mut self, id: ChannelId, user_jid: &str) -> BackendResult<()> {
        self.poll();
        let jid = self.channel_jid(id)?;
        if self.channels[&jid].channel.role != ChannelRole::Owner {
            return Err(BackendError::Invalid("Only the channel owner can transfer ownership."));
        }
        if !valid_user_jid(user_jid) {
            return Err(BackendError::Invalid("Enter a valid phone number or address."));
        }
        self.send(WireCommand::TransferChannelOwnership {
            jid,
            user_jid: user_jid.trim().to_owned(),
        })
    }

    fn remove_channel_picture(&mut self, id: ChannelId) -> BackendResult<()> {
        self.poll();
        let jid = self.channel_jid(id)?;
        if !self.channels[&jid].channel.role.can_post() {
            return Err(BackendError::Invalid("Only channel admins can remove the channel photo."));
        }
        self.send(WireCommand::SetChannelPicture { jid: jid.clone(), image: None })?;
        self.pending_channel_actions.push(PendingChannelAction {
            kind: ChannelActionKind::SetPicture,
            channel_jid: Some(jid),
            edit_snapshot: None,
        });
        Ok(())
    }

    fn delete_channel_post(&mut self, id: ChannelId, post_id: &str) -> BackendResult<()> {
        self.poll();
        let jid = self.channel_jid(id)?;
        let (_, message_id) = self.channel_post_key(&jid, post_id)?;
        // Dispatch only: the post stands until
        // `ChannelUpdateRevoked` confirms the revoke,
        // the egui rule for a durable local tombstone.
        self.send(WireCommand::RevokeChannelUpdate { jid, message_id })
    }

    fn vote_channel_poll(
        &mut self,
        id: ChannelId,
        post_id: &str,
        option: usize,
    ) -> BackendResult<()> {
        self.poll();
        let jid = self.channel_jid(id)?;
        let key = self.channel_post_key(&jid, post_id)?;
        let (server_id, poll) = {
            let meta = self.message_meta.get(&key);
            match meta.and_then(|meta| meta.server_id.zip(meta.poll.clone())) {
                Some(pair) => pair,
                None => {
                    self.fetch_channel_page(&jid);
                    return Err(BackendError::Invalid(
                        "Loading this channel's updates. Try the vote again in a moment.",
                    ));
                }
            }
        };
        if option >= poll.options.len() {
            return Err(BackendError::Invalid("That poll option is no longer available."));
        }
        // The egui ballot: apply_vote toggles a standing
        // pick off and replaces on single-choice polls;
        // the wire carries the selected option names.
        let options: Vec<(String, u32)> =
            poll.options.iter().map(|option| (option.label.clone(), option.votes)).collect();
        let mine: Vec<usize> = poll
            .options
            .iter()
            .enumerate()
            .filter(|(_, option)| option.selected)
            .map(|(index, _)| index)
            .collect();
        let (new_options, new_mine) =
            core::rich::apply_vote(&options, &mine, poll.multiple, option);
        let names: Vec<String> = new_mine
            .iter()
            .filter_map(|index| new_options.get(*index))
            .map(|(name, _)| name.clone())
            .collect();
        self.send(WireCommand::VoteChannelPoll { jid: jid.clone(), server_id, options: names })?;
        self.pending_channel_votes.entry((jid.clone(), server_id)).or_insert_with(|| poll.clone());
        if let Some(meta) = self.message_meta.get_mut(&key) {
            meta.poll = Some(ChannelPoll {
                question: poll.question.clone(),
                options: new_options
                    .into_iter()
                    .enumerate()
                    .map(|(index, (label, votes))| ChannelPollOption {
                        label,
                        votes,
                        selected: new_mine.contains(&index),
                    })
                    .collect(),
                multiple: poll.multiple,
            });
        }
        self.sync_message_poll(&key);
        if let Some(snapshot) = self.channel_snapshot(&jid) {
            self.pending.push(PortEvent::ChannelUpdated(snapshot));
        }
        self.push_message_changed(&key.0, &key.1);
        Ok(())
    }

    fn create_channel(&mut self, name: &str, description: &str) -> BackendResult<()> {
        self.poll();
        let name = name.trim();
        if name.is_empty() {
            return Err(BackendError::Invalid("Channel name is required."));
        }
        // Dispatch only: the channel stands when
        // `ChannelCreated` lands it, the egui rule; a
        // picked picture is set on it from there.
        self.send(WireCommand::CreateChannel {
            name: name.to_owned(),
            description: description.trim().to_owned(),
        })?;
        self.pending_channel_actions.push(PendingChannelAction {
            kind: ChannelActionKind::Create,
            channel_jid: None,
            edit_snapshot: None,
        });
        Ok(())
    }

    fn update_channel_info(
        &mut self,
        id: ChannelId,
        name: Option<&str>,
        description: Option<&str>,
    ) -> BackendResult<()> {
        self.poll();
        let jid = self.channel_jid(id)?;
        if !self.channels[&jid].channel.role.can_post() {
            return Err(BackendError::Invalid("Only channel admins can edit the channel."));
        }
        if name.is_some_and(|name| name.trim().is_empty()) {
            return Err(BackendError::Invalid("Channel name is required."));
        }
        if name.is_none() && description.is_none() {
            return Ok(());
        }
        // Dispatch only: the refreshed metadata in
        // `ChannelInfoUpdated` is the apply, so a refresh
        // landing mid-edit never reverts an untouched
        // field.
        self.send(WireCommand::UpdateChannelInfo {
            jid: jid.clone(),
            name: name.map(|name| name.trim().to_owned()),
            description: description.map(|description| description.trim().to_owned()),
        })?;
        self.pending_channel_actions.push(PendingChannelAction {
            kind: ChannelActionKind::UpdateInfo,
            channel_jid: Some(jid),
            edit_snapshot: None,
        });
        Ok(())
    }

    fn set_channel_picture(&mut self, id: ChannelId, image: Vec<u8>) -> BackendResult<()> {
        self.poll();
        let jid = self.channel_jid(id)?;
        if !self.channels[&jid].channel.role.can_post() {
            return Err(BackendError::Invalid("Only channel admins can change the channel photo."));
        }
        if image.is_empty() {
            return Err(BackendError::Invalid("That image cannot be used."));
        }
        self.send(WireCommand::SetChannelPicture { jid: jid.clone(), image: Some(image) })?;
        self.pending_channel_actions.push(PendingChannelAction {
            kind: ChannelActionKind::SetPicture,
            channel_jid: Some(jid),
            edit_snapshot: None,
        });
        Ok(())
    }

    fn create_channel_poll(
        &mut self,
        id: ChannelId,
        question: &str,
        options: &[String],
        multiple: bool,
    ) -> BackendResult<()> {
        self.poll();
        let jid = self.channel_jid(id)?;
        if !self.channels[&jid].channel.role.can_post() {
            return Err(BackendError::Invalid("Only channel admins can post to the channel."));
        }
        let options: Vec<String> = options
            .iter()
            .map(|option| option.trim().to_owned())
            .filter(|option| !option.is_empty())
            .collect();
        if question.trim().is_empty() || options.len() < 2 {
            return Err(BackendError::Invalid("A poll needs a question and at least two options."));
        }
        // Dispatch only: the poll lands through the
        // history page `ChannelPollCreated` pulls, no
        // local echo.
        self.send(WireCommand::CreateChannelPoll {
            jid: jid.clone(),
            question: question.trim().to_owned(),
            options,
            multiple,
        })?;
        self.pending_channel_actions.push(PendingChannelAction {
            kind: ChannelActionKind::CreatePoll,
            channel_jid: Some(jid),
            edit_snapshot: None,
        });
        Ok(())
    }

    fn edit_channel_post(&mut self, id: ChannelId, post_id: &str, text: &str) -> BackendResult<()> {
        self.poll();
        let jid = self.channel_jid(id)?;
        if !self.channels[&jid].channel.role.can_post() {
            return Err(BackendError::Invalid("Only channel admins can edit channel updates."));
        }
        if text.trim().is_empty() {
            return Err(BackendError::Invalid("The update cannot be empty."));
        }
        let key = self.channel_post_key(&jid, post_id)?;
        // Dispatch first: the failure event that rolls
        // the local apply back can only answer a command
        // that left.
        self.send(WireCommand::EditChannelUpdate {
            jid: jid.clone(),
            message_id: key.1.clone(),
            text: text.trim().to_owned(),
        })?;
        let previous = self
            .messages
            .get_mut(&key)
            .map(|message| std::mem::replace(&mut message.body, text.trim().to_owned()));
        self.pending_channel_actions.push(PendingChannelAction {
            kind: ChannelActionKind::EditPost,
            channel_jid: Some(jid.clone()),
            edit_snapshot: previous.map(|body| (key, body)),
        });
        if let Some(snapshot) = self.channel_snapshot(&jid) {
            self.pending.push(PortEvent::ChannelUpdated(snapshot));
        }
        Ok(())
    }

    fn create_group(&mut self, name: &str, participants: &[ChatId]) -> BackendResult<()> {
        self.poll();
        let name = name.trim();
        if name.is_empty() {
            return Err(BackendError::Invalid("Group name is required."));
        }
        if participants.is_empty() {
            return Err(BackendError::Invalid("Add at least one participant."));
        }
        // The picks are roster direct chats; their wire
        // addresses are the participants, never display
        // names the backend cannot parse.
        let mut addresses = Vec::new();
        for id in participants {
            let jid = self.chat_jid(*id)?;
            if self.chats[&jid].chat.kind != ChatKind::Direct {
                return Err(BackendError::Invalid("A participant is not a contact chat."));
            }
            addresses.push(jid);
        }
        // Dispatch only: the group stands when its
        // answering upsert lands, the egui rule.
        self.send(WireCommand::CreateGroup { name: name.to_owned(), participants: addresses })?;
        self.pending_group_actions.push(PendingGroupAction {
            kind: GroupActionKind::Create,
            chat_jid: None,
            info: None,
        });
        Ok(())
    }

    fn group_info(&self, chat_id: ChatId) -> Option<GroupInfo> {
        let jid = self.ids().chat_wire.get(&chat_id)?.clone();
        let entry = self.chats.get(&jid)?;
        if !entry.chat.is_group() {
            return None;
        }
        let own = self.own_addresses();
        let members = self
            .group_members
            .get(&jid)
            .map(|rows| {
                rows.iter()
                    .map(|row| {
                        let roster = self.chats.get(&row.address);
                        // Never empty, never a raw address:
                        // the egui member label rule, so a
                        // member nobody named still paints
                        // (and mentions) by number or mask.
                        let label = person_label(
                            roster.map(|entry| entry.chat.name.as_str()),
                            &row.label,
                            &row.address,
                        );
                        GroupMember {
                            address: row.address.clone(),
                            label,
                            admin: row.admin,
                            member_label: row.member_label.clone(),
                            chat_id: roster.map(|entry| entry.chat.id),
                            is_self: own.iter().any(|address| {
                                address == &row.address
                                    || address.split(['@', ':']).next()
                                        == row.address.split(['@', ':']).next()
                            }),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(GroupInfo {
            members_loaded: self.group_members.contains_key(&jid),
            members,
            own_admin: self.group_own_admin.get(&jid).copied().unwrap_or(false),
            own_label: self.group_own_label.get(&jid).cloned().flatten(),
            description: self.group_descriptions.get(&jid).cloned(),
            invite_link: self.group_invite_links.get(&jid).cloned(),
            permissions: self.group_permissions.get(&jid).copied().unwrap_or_default(),
            join_requests: self.group_join_requests.get(&jid).cloned(),
            reported: self.group_reported.get(&jid).cloned(),
            reported_error: self.group_reported_error.get(&jid).cloned(),
            history_retry: self.group_history_retry.contains(&jid),
        })
    }

    fn request_group_info(&mut self, chat_id: ChatId) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        if !self.chats[&jid].chat.is_group() {
            return Err(BackendError::Invalid("Only a group carries group settings."));
        }
        if !self.group_members_requested.contains(&jid) {
            self.send(WireCommand::FetchGroupMembers { chat_jid: jid.clone() })?;
            self.group_members_requested.insert(jid);
        }
        Ok(())
    }

    fn update_group_info(
        &mut self,
        chat_id: ChatId,
        subject: Option<&str>,
        description: Option<&str>,
    ) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        if !self.chats[&jid].chat.is_group() {
            return Err(BackendError::Invalid("Only a group carries group settings."));
        }
        if subject.is_some_and(|subject| subject.trim().is_empty()) {
            return Err(BackendError::Invalid("Group name is required."));
        }
        // An empty description keeps the current one,
        // the egui data-loss guard.
        let subject = subject.map(|subject| subject.trim().to_owned());
        let description =
            description.map(|text| text.trim().to_owned()).filter(|text| !text.is_empty());
        if subject.is_none() && description.is_none() {
            return Err(BackendError::Invalid("Nothing to save."));
        }
        self.send(WireCommand::SetGroupInfo {
            chat_jid: jid.clone(),
            subject: subject.clone(),
            description: description.clone(),
        })?;
        self.pending_group_actions.push(PendingGroupAction {
            kind: GroupActionKind::UpdateInfo,
            chat_jid: Some(jid),
            info: Some((subject, description)),
        });
        Ok(())
    }

    fn add_group_participants(
        &mut self,
        chat_id: ChatId,
        participants: &[ChatId],
    ) -> BackendResult<()> {
        self.poll();
        if participants.is_empty() {
            return Err(BackendError::Invalid("Add at least one participant."));
        }
        let mut addresses = Vec::new();
        for id in participants {
            let jid = self.chat_jid(*id)?;
            if self.chats[&jid].chat.kind != ChatKind::Direct {
                return Err(BackendError::Invalid("A participant is not a contact chat."));
            }
            addresses.push(jid);
        }
        self.group_participant_op(
            chat_id,
            addresses,
            ParticipantOp::Add,
            GroupActionKind::AddParticipants,
        )
    }

    fn remove_group_member(&mut self, chat_id: ChatId, address: &str) -> BackendResult<()> {
        self.poll();
        self.group_participant_op(
            chat_id,
            vec![address.to_owned()],
            ParticipantOp::Remove,
            GroupActionKind::RemoveMember,
        )
    }

    fn set_group_member_admin(
        &mut self,
        chat_id: ChatId,
        address: &str,
        admin: bool,
    ) -> BackendResult<()> {
        self.poll();
        let op = if admin { ParticipantOp::Promote } else { ParticipantOp::Demote };
        self.group_participant_op(
            chat_id,
            vec![address.to_owned()],
            op,
            GroupActionKind::MemberAdmin,
        )
    }

    fn fetch_group_invite(&mut self, chat_id: ChatId, reset: bool) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        if !self.chats[&jid].chat.is_group() {
            return Err(BackendError::Invalid("Only a group carries an invite link."));
        }
        self.send(WireCommand::FetchGroupInviteLink { chat_jid: jid.clone(), reset })?;
        if reset {
            // A revoked link never stays copyable while
            // the fresh one is in flight.
            self.group_invite_links.remove(&jid);
        }
        self.pending_group_actions.push(PendingGroupAction {
            kind: if reset { GroupActionKind::ResetInvite } else { GroupActionKind::FetchInvite },
            chat_jid: Some(jid),
            info: None,
        });
        Ok(())
    }

    fn set_group_approval(&mut self, chat_id: ChatId, enabled: bool) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        self.send(WireCommand::SetMembershipApproval { chat_jid: jid.clone(), enabled })?;
        self.pending_group_actions.push(PendingGroupAction {
            kind: GroupActionKind::SetApproval,
            chat_jid: Some(jid),
            info: None,
        });
        Ok(())
    }

    fn set_group_announce(&mut self, chat_id: ChatId, announce: bool) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        self.send(WireCommand::SetGroupAnnounce { chat_jid: jid.clone(), announce })?;
        self.pending_group_actions.push(PendingGroupAction {
            kind: GroupActionKind::SetAnnounce,
            chat_jid: Some(jid),
            info: None,
        });
        Ok(())
    }

    fn set_group_locked(&mut self, chat_id: ChatId, locked: bool) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        self.send(WireCommand::SetGroupLocked { chat_jid: jid.clone(), locked })?;
        self.pending_group_actions.push(PendingGroupAction {
            kind: GroupActionKind::SetLocked,
            chat_jid: Some(jid),
            info: None,
        });
        Ok(())
    }

    fn set_group_permission(
        &mut self,
        chat_id: ChatId,
        permission: GroupPermission,
        enabled: bool,
    ) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        let command = match permission {
            GroupPermission::MemberAddAdminsOnly => {
                WireCommand::SetGroupMemberAddMode { chat_jid: jid.clone(), admins_only: enabled }
            }
            GroupPermission::MemberLinkAdminsOnly => {
                WireCommand::SetGroupMemberLinkMode { chat_jid: jid.clone(), admins_only: enabled }
            }
            GroupPermission::NoFrequentlyForwarded => WireCommand::SetGroupNoFrequentlyForwarded {
                chat_jid: jid.clone(),
                restrict: enabled,
            },
            GroupPermission::AllowAdminReports => {
                WireCommand::SetGroupAllowAdminReports { chat_jid: jid.clone(), allow: enabled }
            }
            GroupPermission::LimitSharing => {
                WireCommand::SetGroupLimitSharing { chat_jid: jid.clone(), enabled }
            }
        };
        self.send(command)?;
        self.pending_group_actions.push(PendingGroupAction {
            kind: GroupActionKind::SetPermission,
            chat_jid: Some(jid),
            info: None,
        });
        Ok(())
    }

    fn add_group_participants_with_history(
        &mut self,
        chat_id: ChatId,
        participants: &[ChatId],
    ) -> BackendResult<()> {
        self.poll();
        if participants.is_empty() {
            return Err(BackendError::Invalid("Add at least one participant."));
        }
        let jid = self.group_jid(chat_id)?;
        let mut addresses = Vec::new();
        for id in participants {
            let participant = self.chat_jid(*id)?;
            if self.chats[&participant].chat.kind != ChatKind::Direct {
                return Err(BackendError::Invalid("A participant is not a contact chat."));
            }
            addresses.push(participant);
        }
        let history = self.history_records(&jid);
        self.send(WireCommand::AddGroupParticipantsWithHistory {
            chat_jid: jid.clone(),
            participants: addresses,
            history,
        })?;
        // The refreshed member list still lands through
        // its own fetch, the egui second leg.
        self.send(WireCommand::FetchGroupMembers { chat_jid: jid.clone() })?;
        self.pending_group_actions.push(PendingGroupAction {
            kind: GroupActionKind::AddWithHistory,
            chat_jid: Some(jid),
            info: None,
        });
        Ok(())
    }

    fn retry_group_history_share(&mut self, chat_id: ChatId) -> BackendResult<()> {
        self.poll();
        let jid = self.group_jid(chat_id)?;
        self.send(WireCommand::RetryGroupHistoryShare { chat_jid: jid.clone() })?;
        self.pending_group_actions.push(PendingGroupAction {
            kind: GroupActionKind::RetryHistory,
            chat_jid: Some(jid),
            info: None,
        });
        Ok(())
    }

    fn set_own_member_label(&mut self, chat_id: ChatId, label: &str) -> BackendResult<()> {
        self.poll();
        let jid = self.group_jid(chat_id)?;
        self.send(WireCommand::SetOwnMemberLabel {
            chat_jid: jid.clone(),
            label: label.trim().to_owned(),
        })?;
        self.pending_group_actions.push(PendingGroupAction {
            kind: GroupActionKind::SetMemberLabel,
            chat_jid: Some(jid),
            info: None,
        });
        Ok(())
    }

    fn request_join_requests(&mut self, chat_id: ChatId) -> BackendResult<()> {
        self.poll();
        let jid = self.group_jid(chat_id)?;
        self.send(WireCommand::FetchJoinRequests { chat_jid: jid.clone() })?;
        self.pending_group_actions.push(PendingGroupAction {
            kind: GroupActionKind::FetchJoinRequests,
            chat_jid: Some(jid),
            info: None,
        });
        Ok(())
    }

    fn review_join_request(
        &mut self,
        chat_id: ChatId,
        address: &str,
        approve: bool,
    ) -> BackendResult<()> {
        self.poll();
        let jid = self.group_jid(chat_id)?;
        self.send(WireCommand::ReviewJoinRequest {
            chat_jid: jid.clone(),
            participant: address.to_owned(),
            approve,
        })?;
        self.pending_group_actions.push(PendingGroupAction {
            kind: GroupActionKind::ReviewJoinRequest,
            chat_jid: Some(jid),
            info: None,
        });
        Ok(())
    }

    fn request_reported_messages(&mut self, chat_id: ChatId) -> BackendResult<()> {
        self.poll();
        let jid = self.group_jid(chat_id)?;
        self.group_reported_error.remove(&jid);
        self.send(WireCommand::FetchReportedMessages { chat_jid: jid.clone() })?;
        self.pending_group_actions.push(PendingGroupAction {
            kind: GroupActionKind::FetchReported,
            chat_jid: Some(jid),
            info: None,
        });
        Ok(())
    }

    fn report_message_to_admins(
        &mut self,
        chat_id: ChatId,
        message_id: MessageId,
    ) -> BackendResult<()> {
        self.poll();
        let jid = self.group_jid(chat_id)?;
        let (chat_jid, wire_id) = self
            .ids()
            .message_wire
            .get(&message_id)
            .cloned()
            .filter(|(chat_jid, wire_id)| {
                chat_jid == &jid && self.messages.contains_key(&(chat_jid.clone(), wire_id.clone()))
            })
            .ok_or(BackendError::UnknownMessage(message_id))?;
        self.send(WireCommand::ReportMessageToAdmins { chat_jid, message_id: wire_id })?;
        self.pending_group_actions.push(PendingGroupAction {
            kind: GroupActionKind::ReportToAdmins,
            chat_jid: Some(jid),
            info: None,
        });
        Ok(())
    }

    fn set_group_picture(&mut self, chat_id: ChatId, image: Vec<u8>) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        if !self.chats[&jid].chat.is_group() {
            return Err(BackendError::Invalid("Only a group can carry a group photo."));
        }
        if image.is_empty() {
            return Err(BackendError::Invalid("That image cannot be used."));
        }
        // Dispatch only: `GroupPictureChanged` drops the
        // cached picture and the avatar funnel refetches
        // the server's state.
        self.send(WireCommand::SetGroupPicture { chat_jid: jid, image: Some(image) })
    }

    fn remove_group_picture(&mut self, chat_id: ChatId) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        if !self.chats[&jid].chat.is_group() {
            return Err(BackendError::Invalid("Only a group can carry a group photo."));
        }
        self.send(WireCommand::SetGroupPicture { chat_jid: jid, image: None })
    }

    fn report_chat(&mut self, chat_id: ChatId) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        // The dock names no message, so the chat's latest
        // incoming message carries the report, the egui
        // rule. A chat with nothing reportable refuses
        // in the archive's words instead of naming no
        // message.
        let candidate = self
            .messages
            .iter()
            .filter(|((chat_jid, _), _)| chat_jid == &jid)
            .filter(|(key, _)| self.message_meta.get(*key).is_some_and(|meta| !meta.from_me))
            .max_by_key(|(_, message)| (message.sent_at, message.id))
            .map(|(key, _)| key.clone());
        let Some(key) = candidate else {
            return Err(BackendError::Invalid(
                "That message is not in the archive, so it cannot be reported.",
            ));
        };
        let meta = self.message_meta.get(&key);
        let sender_jid = if jid.ends_with("@g.us") {
            meta.and_then(|meta| meta.sender_jid.clone())
        } else {
            None
        };
        let message_timestamp = meta.map_or(0, |meta| meta.timestamp);
        self.send(WireCommand::ReportSpam {
            chat_jid: jid,
            message_id: key.1,
            sender_jid,
            message_timestamp,
        })
    }

    fn communities(&self) -> Vec<Community> {
        let mut communities: Vec<Community> =
            self.communities.keys().filter_map(|jid| self.community_snapshot(jid)).collect();
        communities.sort_by(|a, b| {
            b.last_activity
                .cmp(&a.last_activity)
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.id.cmp(&b.id))
        });
        communities
    }

    fn mark_community_read(&mut self, id: CommunityId) -> BackendResult<()> {
        self.poll();
        let jid = self
            .ids()
            .community_wire
            .get(&id)
            .cloned()
            .filter(|jid| self.communities.contains_key(jid))
            .ok_or(BackendError::UnknownCommunity(id))?;
        // No single wire command marks a community read; its
        // unread is the subgroups', so each unread subgroup is
        // marked read on the wire.
        let unread_subgroups: Vec<String> = self
            .chats
            .iter()
            .filter(|(chat_jid, entry)| {
                entry.parent_jid.as_deref() == Some(jid.as_str())
                    && *chat_jid != &jid
                    && entry.chat.unread_count > 0
            })
            .map(|(chat_jid, _)| chat_jid.clone())
            .collect();
        for subgroup in &unread_subgroups {
            self.send(WireCommand::MarkChatRead { chat_jid: subgroup.clone() })?;
        }
        for subgroup in &unread_subgroups {
            if let Some(entry) = self.chats.get_mut(subgroup) {
                entry.chat.set_unread_count(0);
            }
        }
        if let Some(snapshot) = self.community_snapshot(&jid) {
            self.pending.push(PortEvent::CommunityUpdated(snapshot));
        }
        Ok(())
    }

    fn own_addresses(&self) -> Vec<String> {
        [self.own_jid.clone(), self.own_lid.clone()]
            .into_iter()
            .filter(|address| !address.is_empty())
            .collect()
    }

    fn request_community_details(&mut self, id: CommunityId) -> BackendResult<()> {
        self.poll();
        let jid = self.community_jid(id)?;
        if !self.community_details_requested.contains(&jid) {
            // The query side's per-community fetches, once
            // per community per session; the latch stands
            // only when both sends left, the egui rule.
            let subgroups_sent =
                self.send(WireCommand::FetchCommunitySubgroups { community_jid: jid.clone() });
            let members_sent = self
                .send(WireCommand::FetchCommunityLinkedParticipants { community_jid: jid.clone() });
            if subgroups_sent.is_ok() && members_sent.is_ok() {
                self.community_details_requested.insert(jid.clone());
            } else {
                subgroups_sent?;
                members_sent?;
            }
        }
        // The parent member list names the own-admin role;
        // link candidates need theirs learned the same
        // way, only for groups whose role is unknown.
        let mut member_fetches = vec![jid.clone()];
        member_fetches.extend(
            self.chats
                .iter()
                .filter(|(chat_jid, entry)| {
                    entry.chat.is_group()
                        && entry.parent_jid.is_none()
                        && !entry.is_parent
                        && chat_jid.as_str() != jid
                        && !self.group_own_admin.contains_key(chat_jid.as_str())
                })
                .map(|(chat_jid, _)| chat_jid.clone()),
        );
        for chat_jid in member_fetches {
            if self.group_members_requested.contains(&chat_jid) {
                continue;
            }
            if self.send(WireCommand::FetchGroupMembers { chat_jid: chat_jid.clone() }).is_ok() {
                self.group_members_requested.insert(chat_jid);
            }
        }
        Ok(())
    }

    fn create_community(&mut self, name: &str, description: Option<&str>) -> BackendResult<()> {
        self.poll();
        let name = name.trim();
        if name.is_empty() {
            return Err(BackendError::Invalid("community name is required"));
        }
        let description =
            description.map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned);
        self.send(WireCommand::CreateCommunity {
            name: name.to_owned(),
            description: description.clone(),
        })?;
        self.pending_community_create = Some(description);
        self.pending_community_actions.push(PendingCommunityAction {
            kind: CommunityActionKind::Create,
            community_jid: None,
            exit_snapshot: None,
        });
        Ok(())
    }

    fn create_community_subgroup(&mut self, id: CommunityId, name: &str) -> BackendResult<()> {
        self.poll();
        let name = name.trim();
        if name.is_empty() {
            return Err(BackendError::Invalid("group name is required"));
        }
        let jid = self.community_jid(id)?;
        self.send(WireCommand::CreateCommunitySubgroup {
            community_jid: jid.clone(),
            name: name.to_owned(),
        })?;
        self.pending_community_actions.push(PendingCommunityAction {
            kind: CommunityActionKind::CreateSubgroup,
            community_jid: Some(jid),
            exit_snapshot: None,
        });
        Ok(())
    }

    fn join_community_group(&mut self, id: CommunityId, group: ChatId) -> BackendResult<()> {
        self.poll();
        let jid = self.community_jid(id)?;
        // The joinable subgroup has no roster row yet, so
        // its wire identity comes from the interning map
        // alone, not the roster-filtered lookup.
        let subgroup_jid =
            self.ids().chat_wire.get(&group).cloned().ok_or(BackendError::UnknownChat(group))?;
        self.send(WireCommand::JoinCommunitySubgroup { community_jid: jid.clone(), subgroup_jid })?;
        self.pending_community_actions.push(PendingCommunityAction {
            kind: CommunityActionKind::JoinGroup(group),
            community_jid: Some(jid),
            exit_snapshot: None,
        });
        Ok(())
    }

    fn link_community_group(&mut self, id: CommunityId, group: ChatId) -> BackendResult<()> {
        self.poll();
        let jid = self.community_jid(id)?;
        let group_jid = self.chat_jid(group)?;
        self.send(WireCommand::LinkCommunityGroups {
            community_jid: jid.clone(),
            group_jids: vec![group_jid],
        })?;
        self.pending_community_actions.push(PendingCommunityAction {
            kind: CommunityActionKind::LinkGroup,
            community_jid: Some(jid),
            exit_snapshot: None,
        });
        Ok(())
    }

    fn unlink_community_group(&mut self, id: CommunityId, group: ChatId) -> BackendResult<()> {
        self.poll();
        let jid = self.community_jid(id)?;
        let group_jid = self.chat_jid(group)?;
        self.send(WireCommand::UnlinkCommunityGroups {
            community_jid: jid.clone(),
            group_jids: vec![group_jid],
        })?;
        self.pending_community_actions.push(PendingCommunityAction {
            kind: CommunityActionKind::UnlinkGroup,
            community_jid: Some(jid),
            exit_snapshot: None,
        });
        Ok(())
    }

    fn remove_community_member(&mut self, id: CommunityId, address: &str) -> BackendResult<()> {
        self.poll();
        let jid = self.community_jid(id)?;
        self.send(WireCommand::RemoveCommunityParticipants {
            community_jid: jid.clone(),
            participants: vec![address.to_owned()],
        })?;
        self.pending_community_actions.push(PendingCommunityAction {
            kind: CommunityActionKind::RemoveMember,
            community_jid: Some(jid),
            exit_snapshot: None,
        });
        Ok(())
    }

    fn set_community_member_admin(
        &mut self,
        id: CommunityId,
        address: &str,
        admin: bool,
    ) -> BackendResult<()> {
        self.poll();
        let jid = self.community_jid(id)?;
        let op = if admin { ParticipantOp::Promote } else { ParticipantOp::Demote };
        self.send(WireCommand::GroupParticipants {
            chat_jid: jid.clone(),
            participants: vec![address.to_owned()],
            op,
        })?;
        // The refreshed member list shows the result and
        // settles the action, the egui op's second leg.
        self.send(WireCommand::FetchGroupMembers { chat_jid: jid.clone() })?;
        self.pending_community_actions.push(PendingCommunityAction {
            kind: CommunityActionKind::MemberAdmin,
            community_jid: Some(jid),
            exit_snapshot: None,
        });
        Ok(())
    }

    fn fetch_community_invite(&mut self, id: CommunityId, reset: bool) -> BackendResult<()> {
        self.poll();
        let jid = self.community_jid(id)?;
        self.send(WireCommand::FetchGroupInviteLink { chat_jid: jid.clone(), reset })?;
        if reset {
            // The old link is being revoked: it must not
            // stay copyable while the fresh one is in
            // flight, or after a failure.
            if let Some(community) = self.communities.get_mut(&jid) {
                community.invite_link = None;
            }
            if let Some(snapshot) = self.community_snapshot(&jid) {
                self.pending.push(PortEvent::CommunityUpdated(snapshot));
            }
        }
        self.pending_community_actions.push(PendingCommunityAction {
            kind: if reset {
                CommunityActionKind::ResetInvite
            } else {
                CommunityActionKind::FetchInvite
            },
            community_jid: Some(jid),
            exit_snapshot: None,
        });
        Ok(())
    }

    fn deactivate_community(&mut self, id: CommunityId) -> BackendResult<()> {
        self.poll();
        let jid = self.community_jid(id)?;
        // Nothing changes locally until the answer lands.
        self.send(WireCommand::DeactivateCommunity { community_jid: jid.clone() })?;
        self.pending_community_actions.push(PendingCommunityAction {
            kind: CommunityActionKind::Deactivate,
            community_jid: Some(jid),
            exit_snapshot: None,
        });
        Ok(())
    }

    fn exit_community(&mut self, id: CommunityId) -> BackendResult<()> {
        self.poll();
        let jid = self.community_jid(id)?;
        // Leaving the announcement group is leaving the
        // community, the egui exit rule.
        self.send(WireCommand::LeaveGroup { chat_jid: jid.clone() })?;
        let snapshot = self.communities.remove(&jid);
        let previous = self.chats.get(&jid).is_some_and(|entry| entry.chat.archived);
        self.pending_leave.entry(jid.clone()).or_insert(previous);
        if let Some(entry) = self.chats.get_mut(&jid) {
            entry.chat.archived = true;
        }
        self.push_chat_upsert(&jid);
        self.pending_community_actions.push(PendingCommunityAction {
            kind: CommunityActionKind::Exit,
            community_jid: Some(jid.clone()),
            exit_snapshot: snapshot,
        });
        // No success event stands behind LeaveGroup; the
        // optimistic removal is the settlement the shell
        // closes on, and a failure settlement restores
        // the community whole.
        self.pending.push(PortEvent::CommunityActionSettled {
            community_id: Some(id),
            action: CommunityActionKind::Exit,
            success: true,
            message: None,
        });
        Ok(())
    }

    fn preview_invite_link(&mut self, link: &str) -> BackendResult<()> {
        self.poll();
        let link = link.trim();
        if link.is_empty() {
            return Err(BackendError::Invalid("invite link is required"));
        }
        self.send(WireCommand::FetchGroupInviteInfo { link: link.to_owned() })?;
        self.pending_invite_preview = Some(link.to_owned());
        Ok(())
    }

    fn join_by_invite_link(&mut self, link: &str) -> BackendResult<()> {
        self.poll();
        let link = link.trim();
        if link.is_empty() {
            return Err(BackendError::Invalid("invite link is required"));
        }
        self.send(WireCommand::JoinGroupByLink { link: link.to_owned() })?;
        self.pending_community_actions.push(PendingCommunityAction {
            kind: CommunityActionKind::JoinByLink,
            community_jid: None,
            exit_snapshot: None,
        });
        Ok(())
    }

    fn calls(&self) -> Vec<Call> {
        let mut calls: Vec<Call> = self
            .calls
            .iter()
            .map(|(call_id, call)| {
                let mut call = call.clone();
                if let Some(peer_jid) = self.call_peers.get(call_id) {
                    if let Some(entry) = self.chats.get(peer_jid) {
                        call.peer = entry.chat.name.clone();
                    }
                }
                call
            })
            .collect();
        calls.sort_by(|a, b| b.started_at.cmp(&a.started_at).then_with(|| a.id.cmp(&b.id)));
        calls
    }

    fn missed_call_count(&self) -> usize {
        self.calls.values().filter(|call| call.direction == CallDirection::Missed).count()
    }

    fn request_call_history(&mut self) -> BackendResult<()> {
        self.poll();
        // No wire command fetches call history: records
        // arrive as reports and the archive load at
        // session start stands behind the cache. The
        // retry repaints from the standing history
        // rather than pretending a fetch left.
        self.pending.push(PortEvent::CallHistoryChanged);
        Ok(())
    }

    fn start_call(&mut self, chat_id: ChatId, video: bool) -> BackendResult<()> {
        self.dispatch_call_start(chat_id, video, false)
    }

    fn start_group_call(&mut self, chat_id: ChatId, video: bool) -> BackendResult<()> {
        self.dispatch_call_start(chat_id, video, true)
    }

    fn accept_call(&mut self) -> BackendResult<()> {
        self.poll();
        self.send(WireCommand::AcceptCall)
    }

    fn reject_call(&mut self) -> BackendResult<()> {
        self.poll();
        self.send(WireCommand::RejectCall)?;
        // Declining is an answer: the history entry this
        // call leaves is incoming, never missed.
        if let Some(call) = self.live_call.as_mut() {
            if !call.outgoing {
                call.declined = true;
            }
        }
        Ok(())
    }

    fn end_call(&mut self) -> BackendResult<()> {
        self.poll();
        self.send(WireCommand::EndCall)
    }

    fn set_call_muted(&mut self, muted: bool) -> BackendResult<()> {
        self.poll();
        self.send(WireCommand::SetCallMuted { muted })
    }

    fn set_call_speaker(&mut self, speaker: bool) -> BackendResult<()> {
        self.poll();
        self.send(WireCommand::SetCallSpeaker { speaker })
    }

    fn set_call_video(&mut self, on: bool) -> BackendResult<()> {
        self.poll();
        self.send(WireCommand::SetCallVideo { on })
    }

    fn set_call_hand_raised(&mut self, raised: bool) -> BackendResult<()> {
        self.poll();
        self.send(WireCommand::SetCallHandRaised { raised })
    }

    fn send_call_reaction(&mut self, emoji: Option<&str>) -> BackendResult<()> {
        self.poll();
        self.send(WireCommand::SendCallReaction { emoji: emoji.unwrap_or_default().to_owned() })
    }

    fn invite_call_participant(&mut self, chat_id: ChatId) -> BackendResult<String> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        self.send(WireCommand::InviteCallParticipant { jid: jid.clone() })?;
        Ok(jid)
    }

    fn admit_waiting_user(&mut self, address: &str) -> BackendResult<()> {
        self.poll();
        self.send(WireCommand::AdmitWaitingUser { jid: address.to_owned() })
    }

    fn deny_waiting_user(&mut self, address: &str) -> BackendResult<()> {
        self.poll();
        self.send(WireCommand::DenyWaitingUser { jid: address.to_owned() })
    }

    fn set_call_approval(&mut self, enabled: bool) -> BackendResult<()> {
        self.poll();
        self.send(WireCommand::SetCallApproval { enabled })
    }

    fn create_call_link(&mut self, video: bool) -> BackendResult<()> {
        self.poll();
        self.send(WireCommand::CreateCallLink { video })
    }

    fn preview_call_link(&mut self, link: &str) -> BackendResult<()> {
        self.poll();
        let link = link.trim();
        if link.is_empty() {
            return Err(BackendError::Invalid("Paste a call link first."));
        }
        self.send(WireCommand::PreviewCallLink { link: link.to_owned() })
    }

    fn join_call_link(&mut self, link: &str, video: bool) -> BackendResult<()> {
        self.poll();
        let link = link.trim();
        if link.is_empty() {
            return Err(BackendError::Invalid("Paste a call link first."));
        }
        if self.live_call.is_some() {
            return Err(BackendError::Invalid("A call is already in progress."));
        }
        self.send(WireCommand::JoinCallLink { link: link.to_owned(), video })?;
        // The facts park only when the join actually
        // left: a dead channel would otherwise adopt a
        // later Connecting phase as a link call.
        self.live_call = Some(LiveCall {
            call_id: None,
            chat_jid: String::new(),
            video,
            outgoing: true,
            link: true,
            started_at: now_unix(),
            connected: false,
            declined: false,
        });
        Ok(())
    }

    fn labels(&self) -> Vec<Label> {
        let ids = self.ids();
        let mut labels: Vec<Label> = self
            .labels
            .iter()
            .map(|(id, entry)| Label {
                id: id.clone(),
                name: entry.name.clone(),
                color: entry.color,
                // Associations naming chats the roster has
                // not filed yet stay in the cache and join
                // the row when the chat lands.
                chat_ids: self
                    .chat_labels
                    .iter()
                    .filter(|(_, set)| set.contains(id))
                    .filter_map(|(jid, _)| ids.chats.get(jid).copied())
                    .filter(|chat_id| {
                        ids.chat_wire.get(chat_id).is_some_and(|jid| self.chats.contains_key(jid))
                    })
                    .collect(),
                // Message associations naming messages the
                // window has not filed stay in the cache
                // and join when the message lands, the
                // chat rule.
                message_ids: self
                    .message_labels
                    .iter()
                    .filter(|(_, set)| set.contains(id))
                    .filter_map(|(key, _)| ids.messages.get(key).copied())
                    .collect(),
                predefined_id: entry.predefined_id,
                list_type: entry.list_type,
            })
            .collect();
        drop(ids);
        labels.sort_by(|a, b| {
            a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.name.cmp(&b.name))
        });
        labels
    }

    fn save_label(&mut self, id: Option<&str>, name: &str, color: i32) -> BackendResult<String> {
        self.poll();
        let name = validate_label_name(&self.labels(), id, name)?;
        let (id, previous) = match id {
            Some(id) => {
                let previous = self
                    .labels
                    .get(id)
                    .map(|entry| (entry.name.clone(), entry.color))
                    .ok_or_else(|| BackendError::UnknownLabel(id.to_owned()))?;
                (id.to_owned(), Some(previous))
            }
            None => {
                // The egui minted id: session-unique
                // without a clock read at the call site.
                self.label_id_counter += 1;
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis());
                (format!("label-{stamp}-{}", self.label_id_counter), None)
            }
        };
        // Dispatch first: the optimistic apply below is
        // local state the failure event would roll back,
        // and that event can only answer a command that
        // left.
        self.send(WireCommand::SaveLabel { label_id: id.clone(), name: name.clone(), color })?;
        // Edit in place so the synced classification
        // stands; a create files unclassified, which the
        // custom-list rule reads as a legacy custom list
        // until sync restates it.
        match self.labels.get_mut(&id) {
            Some(entry) => {
                entry.name = name;
                entry.color = color;
            }
            None => {
                self.labels.insert(
                    id.clone(),
                    LabelEntry { name, color, predefined_id: None, list_type: None },
                );
            }
        }
        // The first in-flight save's snapshot stands.
        self.pending_label_saves.entry(id.clone()).or_insert(previous);
        self.pending.push(PortEvent::LabelsChanged);
        Ok(id)
    }

    fn create_list(&mut self, name: &str) -> BackendResult<String> {
        let id = self.save_label(None, name, 5)?;
        // The created entry is a custom list and says so
        // locally at once, the egui stamp; the archive
        // write-through on the sync report then carries
        // the kind with it.
        if let Some(entry) = self.labels.get_mut(&id) {
            entry.list_type = Some(5);
        }
        Ok(id)
    }

    fn delete_label(&mut self, id: &str) -> BackendResult<()> {
        self.poll();
        if !self.labels.contains_key(id) {
            return Err(BackendError::UnknownLabel(id.to_owned()));
        }
        // Dispatch only: `LabelDeleted` applies it.
        self.send(WireCommand::DeleteLabel { label_id: id.to_owned() })
    }

    fn set_chat_label(
        &mut self,
        label_id: &str,
        chat_id: ChatId,
        labeled: bool,
    ) -> BackendResult<()> {
        self.poll();
        if !self.labels.contains_key(label_id) {
            return Err(BackendError::UnknownLabel(label_id.to_owned()));
        }
        let jid = self.chat_jid(chat_id)?;
        let was = self.chat_labels.get(&jid).is_some_and(|set| set.contains(label_id));
        if was == labeled {
            return Ok(());
        }
        self.send(WireCommand::SetChatLabel {
            label_id: label_id.to_owned(),
            chat_jid: jid.clone(),
            labeled,
        })?;
        self.pending_chat_labels.entry((label_id.to_owned(), jid.clone())).or_insert(was);
        self.set_association(&jid, label_id, labeled);
        self.pending.push(PortEvent::LabelsChanged);
        Ok(())
    }

    fn set_message_label(
        &mut self,
        label_id: &str,
        message_id: MessageId,
        labeled: bool,
    ) -> BackendResult<()> {
        self.poll();
        if !self.labels.contains_key(label_id) {
            return Err(BackendError::UnknownLabel(label_id.to_owned()));
        }
        let (chat_jid, proto) = self
            .ids()
            .message_wire
            .get(&message_id)
            .cloned()
            .ok_or(BackendError::UnknownMessage(message_id))?;
        let key = (chat_jid.clone(), proto.clone());
        let was = self.message_labels.get(&key).is_some_and(|set| set.contains(label_id));
        if was == labeled {
            return Ok(());
        }
        self.send(WireCommand::SetMessageLabel {
            label_id: label_id.to_owned(),
            chat_jid: chat_jid.clone(),
            message_id: proto.clone(),
            labeled,
        })?;
        self.pending_message_labels
            .entry((label_id.to_owned(), chat_jid.clone(), proto.clone()))
            .or_insert(was);
        self.set_message_association(&chat_jid, &proto, label_id, labeled);
        self.pending.push(PortEvent::LabelsChanged);
        Ok(())
    }

    fn lookup_contact(&mut self, query: &ContactLookup) -> BackendResult<()> {
        self.poll();
        match query {
            ContactLookup::Phone(digits) => {
                self.send(WireCommand::LookupContact { phone: digits.clone() })
            }
            ContactLookup::Username(handle) => self
                .send(WireCommand::LookupUsername { username: handle.clone(), username_key: None }),
        }
    }

    fn resolve_contact(&mut self, identity: &str) -> BackendResult<()> {
        let identity = identity.trim();
        if let Some(handle) = identity.strip_prefix('@') {
            return self.lookup_contact(&ContactLookup::Username(normalize_handle(handle)));
        }
        // A phone JID resolves by its number; a LID or
        // group address names no lookup the wire offers.
        let number = identity.strip_suffix("@s.whatsapp.net").unwrap_or(identity);
        let digits: String = number.chars().filter(char::is_ascii_digit).collect();
        let phone_shaped = !number.is_empty()
            && number
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '(' | ')' | '.'));
        if !phone_shaped || digits.is_empty() {
            return Err(BackendError::Unsupported("contact lookup"));
        }
        self.lookup_contact(&ContactLookup::Phone(digits))
    }

    fn own_business_profile(&self) -> BusinessProfileState {
        self.own_business_profile.clone()
    }

    fn request_own_business_profile(&mut self, force: bool) -> BackendResult<()> {
        self.poll();
        if self.own_business_fetching
            || (!force
                && matches!(
                    self.own_business_profile,
                    BusinessProfileState::Loaded(_)
                        | BusinessProfileState::NotBusiness
                        | BusinessProfileState::Failed(_)
                ))
        {
            return Ok(());
        }
        match self.send(WireCommand::FetchOwnBusinessProfile) {
            Ok(()) => {
                self.own_business_fetching = true;
                self.own_business_profile = BusinessProfileState::Loading;
                Ok(())
            }
            Err(error) => {
                self.own_business_profile =
                    BusinessProfileState::Failed("Could not load the business profile.".to_owned());
                Err(error)
            }
        }
    }

    fn business_profile(&self, chat_id: ChatId) -> BusinessProfileState {
        let Ok(jid) = self.chat_jid(chat_id) else {
            return BusinessProfileState::Failed("That chat is no longer available.".to_owned());
        };
        self.business_profiles.get(&jid).cloned().unwrap_or(BusinessProfileState::Loading)
    }

    fn request_business_profile(&mut self, chat_id: ChatId, force: bool) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        if self.business_profile_fetching.contains(&jid)
            || (!force && self.business_profiles.contains_key(&jid))
        {
            return Ok(());
        }
        match self.send(WireCommand::FetchBusinessProfile { chat_jid: jid.clone() }) {
            Ok(()) => {
                self.business_profile_fetching.insert(jid);
                Ok(())
            }
            Err(error) => {
                self.business_profiles.insert(
                    jid,
                    BusinessProfileState::Failed("Could not load the business profile.".to_owned()),
                );
                Err(error)
            }
        }
    }

    fn save_own_business_profile(&mut self, update: BusinessProfileUpdate) -> BackendResult<()> {
        self.poll();
        self.send(WireCommand::UpdateOwnBusinessProfile { update: wire_business_update(update) })
    }

    fn business_categories(&self) -> BusinessCategories {
        self.business_categories.clone()
    }

    fn request_business_categories(&mut self) -> BackendResult<()> {
        self.poll();
        if self.business_categories.landed || self.business_categories.loading {
            return Ok(());
        }
        match self.send(WireCommand::FetchBusinessCategories { query: None }) {
            Ok(()) => {
                self.business_categories.loading = true;
                self.business_categories.failed = None;
                Ok(())
            }
            Err(error) => {
                self.business_categories.failed =
                    Some("Could not load the business categories.".to_owned());
                Err(error)
            }
        }
    }

    fn business_catalog(&self, chat_id: Option<ChatId>) -> BusinessCatalog {
        let Ok(Some(jid)) = self.business_jid(chat_id) else {
            // The own JID is not known yet: loading, never
            // a landed empty catalog.
            return BusinessCatalog {
                loading: true,
                collections_loading: true,
                ..Default::default()
            };
        };
        let Some(entry) = self.catalogs.get(&jid) else {
            return BusinessCatalog::default();
        };
        let mut catalog = entry.catalog.clone();
        // Attach landed image bytes on read; the cache
        // keeps the URL-keyed fetch state apart.
        let attach = |product: &mut BusinessProduct| {
            if let Some(url) = &product.image_url {
                if let Some(ProductImage::Ready(bytes)) = self.product_images.get(url) {
                    product.image = Some(bytes.clone());
                }
            }
        };
        catalog.products.iter_mut().for_each(&attach);
        if let Some(collections) = &mut catalog.collections {
            for collection in collections {
                collection.products.iter_mut().for_each(&attach);
            }
        }
        catalog
    }

    fn request_business_catalog(
        &mut self,
        chat_id: Option<ChatId>,
        next: bool,
    ) -> BackendResult<()> {
        self.poll();
        let Some(jid) = self.business_jid(chat_id)? else {
            self.own_catalog_pending = true;
            return Ok(());
        };
        let entry = self.catalogs.entry(jid.clone()).or_default();
        if entry.catalog.loading || (next && entry.after.is_none()) {
            return Ok(());
        }
        if !next && entry.catalog.landed && entry.catalog.failed.is_none() {
            return Ok(());
        }
        let after = if next { entry.after.clone() } else { None };
        match self.send(WireCommand::FetchCatalog { chat_jid: jid.clone(), after }) {
            Ok(()) => {
                let entry = self.catalogs.entry(jid).or_default();
                entry.catalog.loading = true;
                if !next {
                    entry.catalog.failed = None;
                }
                Ok(())
            }
            Err(error) => {
                let entry = self.catalogs.entry(jid).or_default();
                entry.catalog.failed = Some("Could not load the catalog.".to_owned());
                Err(error)
            }
        }
    }

    fn request_business_collections(&mut self, chat_id: Option<ChatId>) -> BackendResult<()> {
        self.poll();
        let Some(jid) = self.business_jid(chat_id)? else {
            self.own_catalog_pending = true;
            return Ok(());
        };
        let entry = self.catalogs.entry(jid.clone()).or_default();
        if entry.catalog.collections_loading
            || (entry.catalog.collections.is_some() && entry.catalog.collections_failed.is_none())
        {
            return Ok(());
        }
        match self.send(WireCommand::FetchCollections { chat_jid: jid.clone() }) {
            Ok(()) => {
                let entry = self.catalogs.entry(jid).or_default();
                entry.catalog.collections_loading = true;
                entry.catalog.collections_failed = None;
                Ok(())
            }
            Err(error) => {
                let entry = self.catalogs.entry(jid).or_default();
                entry.catalog.collections_failed =
                    Some("Could not load the collections.".to_owned());
                Err(error)
            }
        }
    }

    fn quick_replies(&self) -> Vec<QuickReply> {
        self.quick_replies.clone()
    }

    fn save_quick_reply(
        &mut self,
        id: Option<&str>,
        shortcut: &str,
        message: &str,
        keywords: &[String],
    ) -> BackendResult<String> {
        self.poll();
        let (shortcut, message) = validate_quick_reply(shortcut, message)?;
        let (id, previous, count) =
            match id {
                Some(id) => {
                    let previous =
                        self.quick_replies.iter().find(|reply| reply.id == id).cloned().ok_or(
                            BackendError::Invalid("That quick reply is no longer available."),
                        )?;
                    let count = previous.count;
                    (id.to_owned(), Some(previous), count)
                }
                None => {
                    self.quick_reply_counter += 1;
                    let stamp = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_millis());
                    (format!("quick-{stamp}-{}", self.quick_reply_counter), None, 0)
                }
            };
        // Dispatch first: the optimistic apply below is
        // local state the failure event would roll back.
        self.send(WireCommand::SaveQuickReply {
            id: id.clone(),
            shortcut: shortcut.clone(),
            message: message.clone(),
            keywords: keywords.to_vec(),
            count,
        })?;
        let reply =
            QuickReply { id: id.clone(), shortcut, message, keywords: keywords.to_vec(), count };
        match self.quick_replies.iter_mut().find(|standing| standing.id == id) {
            Some(slot) => *slot = reply,
            None => self.quick_replies.push(reply),
        }
        self.pending_quick_saves.entry(id.clone()).or_insert(previous);
        self.pending.push(PortEvent::BusinessChanged);
        Ok(id)
    }

    fn delete_quick_reply(&mut self, id: &str) -> BackendResult<()> {
        self.poll();
        if !self.quick_replies.iter().any(|reply| reply.id == id) {
            return Err(BackendError::Invalid("That quick reply is no longer available."));
        }
        // Dispatch only: `QuickReplyDeleted` applies it.
        self.send(WireCommand::DeleteQuickReply { id: id.to_owned() })
    }

    fn business_orders(&self) -> Vec<BusinessOrderSummary> {
        let mut orders: Vec<BusinessOrderSummary> = self
            .orders
            .iter()
            .map(|((chat_jid, order_id), entry)| BusinessOrderSummary {
                chat_id: entry.chat_id,
                order_id: order_id.clone(),
                peer_name: self
                    .chats
                    .get(chat_jid)
                    .map_or_else(|| chat_jid.clone(), |chat| chat.chat.name.clone()),
                item_count: entry.item_count,
                total_amount_1000: entry.total_amount_1000,
                currency: entry.currency.clone(),
                status: entry.status.clone(),
                placed_minutes: entry.placed_minutes,
            })
            .collect();
        orders.sort_by_key(|order| std::cmp::Reverse(order.placed_minutes));
        orders
    }

    fn business_order_load(&self, chat_id: ChatId, order_id: &str) -> Option<BusinessOrderLoad> {
        let jid = self.chat_jid(chat_id).ok()?;
        self.order_loads.get(&(jid, order_id.to_owned())).cloned()
    }

    fn request_business_order(&mut self, chat_id: ChatId, order_id: &str) -> BackendResult<()> {
        self.poll();
        let jid = self.chat_jid(chat_id)?;
        let key = (jid.clone(), order_id.to_owned());
        let Some(entry) = self.orders.get(&key) else {
            return Err(BackendError::Invalid("That order is no longer available."));
        };
        if matches!(self.order_loads.get(&key), Some(BusinessOrderLoad::Loading)) {
            return Ok(());
        }
        if entry.token.is_empty() {
            // No token, nothing to authorize with: the
            // dialog settles on the summary alone and says
            // why, the egui rule.
            self.order_loads.insert(
                key,
                BusinessOrderLoad::Failed(
                    "Order details are not available for this order.".to_owned(),
                ),
            );
            self.pending.push(PortEvent::BusinessChanged);
            return Ok(());
        }
        let token = entry.token.clone();
        match self.send(WireCommand::FetchOrderDetails {
            chat_jid: jid,
            order_id: order_id.to_owned(),
            token,
        }) {
            Ok(()) => {
                self.order_loads.insert(key, BusinessOrderLoad::Loading);
                self.pending.push(PortEvent::BusinessChanged);
                Ok(())
            }
            Err(error) => {
                self.order_loads
                    .insert(key, BusinessOrderLoad::Failed("Could not load the order.".to_owned()));
                Err(error)
            }
        }
    }

    fn verified_name(&self, chat_id: Option<ChatId>) -> Option<String> {
        let jid = self.business_jid(chat_id).ok()??;
        self.verified_names.get(&jid).cloned().flatten()
    }

    fn request_verified_name(&mut self, chat_id: Option<ChatId>) -> BackendResult<()> {
        self.poll();
        let Some(jid) = self.business_jid(chat_id)? else {
            self.own_verified_pending = true;
            return Ok(());
        };
        if !self.verified_asked.insert(jid.clone()) {
            return Ok(());
        }
        match self.send(WireCommand::FetchVerifiedName { jid: jid.clone() }) {
            Ok(()) => Ok(()),
            Err(error) => {
                self.verified_asked.remove(&jid);
                Err(error)
            }
        }
    }

    fn settings(&self) -> Settings {
        self.settings.clone()
    }

    fn storage_report(&self) -> Option<StorageReport> {
        self.storage_roots.as_ref().map(StorageRoots::measure)
    }

    fn clear_storage(&mut self, target: StorageClear) -> BackendResult<ClearOutcome> {
        let roots =
            self.storage_roots.as_ref().ok_or(BackendError::Unsupported("clear storage"))?;
        Ok(roots.clear(target))
    }

    fn clear_chat_media(&mut self, user_part: &str) -> BackendResult<usize> {
        let roots =
            self.storage_roots.as_ref().ok_or(BackendError::Unsupported("clear chat media"))?;
        Ok(roots.clear_chat_media(user_part))
    }

    fn chat_name_for_user_part(&self, user_part: &str) -> Option<String> {
        self.chats.iter().find_map(|(jid, entry)| {
            let user = jid.split('@').next().unwrap_or(jid);
            let folded: String = user
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
                .collect();
            (folded == user_part).then(|| entry.chat.name.clone())
        })
    }

    fn request_own_profile(&mut self) -> BackendResult<()> {
        self.poll();
        self.send(WireCommand::FetchOwnProfile)
    }

    fn update_settings(&mut self, mut settings: Settings) -> BackendResult<()> {
        self.poll();
        if self.settings == settings {
            return Ok(());
        }
        // The reserved username is read-back only; a
        // settings copy can never rewrite it.
        settings.username = self.settings.username.clone();
        // Account state goes on the wire; the rest of the port
        // settings (theme, notifications, enter to send, keep
        // archived, preview in notifications) are local app
        // preferences the backend contract has no command for.
        // They persist in the slot's settings document when
        // the host attached one, below.
        let name_changed = settings.profile_name != self.settings.profile_name;
        // An emoji or duration change alone is an About
        // save: the read-back carries neither, so the
        // standing text rides along or the server would
        // keep the old pair, the egui about-dirty rule.
        let about_changed = settings.about != self.settings.about
            || settings.about_emoji != self.settings.about_emoji
            || settings.about_expiry_secs != self.settings.about_expiry_secs;
        let photo_changed = settings.own_photo != self.settings.own_photo;
        if (name_changed || about_changed || photo_changed) && self.pending_own_profile.is_some() {
            return Err(BackendError::Unavailable(
                "a profile save is already in progress".to_owned(),
            ));
        }
        if name_changed && settings.profile_name.trim().is_empty() {
            return Err(BackendError::Invalid("Your name cannot be empty."));
        }
        // Wire order, most refusal-prone first: the
        // app-state patches (default timer, link
        // previews) lead, the privacy writes follow,
        // the profile save closes. Every field that
        // actually left is recorded, so a failure
        // partway settles exactly the sent fields
        // into the standing settings and reverts
        // nothing that already reached the account;
        // the shell reseeds its paint from here.
        let mut sent = SentSettings::default();
        let mut dispatch = |live: &mut Self| -> BackendResult<()> {
            if settings.default_ephemeral_secs != live.settings.default_ephemeral_secs {
                live.send(WireCommand::SetDefaultDisappearingTimer {
                    duration_secs: settings.default_ephemeral_secs,
                })?;
                sent.timer = true;
            }
            if settings.link_previews != live.settings.link_previews
                && live.link_previews_synced_once
            {
                // Before the first completed sync the
                // patch cannot land; the marker stays
                // behind the new value and the handover
                // sends it once sync completes, the egui
                // rule.
                live.send(WireCommand::SetLinkPreviews { enabled: settings.link_previews })?;
                sent.link_previews = true;
                live.link_previews_synced = Some(settings.link_previews);
            }
            if settings.last_seen_privacy != live.settings.last_seen_privacy {
                let value = match settings.last_seen_privacy {
                    Privacy::Everyone => "all",
                    Privacy::MyContacts => "contacts",
                    Privacy::Nobody => "none",
                };
                live.send(WireCommand::SetPrivacy {
                    category: "last".to_owned(),
                    value: value.to_owned(),
                })?;
                sent.last_seen = true;
            }
            if settings.read_receipts != live.settings.read_receipts {
                live.send(WireCommand::SetPrivacy {
                    category: "readreceipts".to_owned(),
                    value: if settings.read_receipts { "all" } else { "none" }.to_owned(),
                })?;
                sent.read_receipts = true;
            }
            if name_changed || about_changed || photo_changed {
                let pending = PendingOwnProfile {
                    name: name_changed.then(|| settings.profile_name.clone()),
                    about: about_changed.then(|| settings.about.clone()),
                    about_emoji: about_changed.then(|| settings.about_emoji.trim().to_owned()),
                    about_expiry_secs: about_changed
                        .then_some(settings.about_expiry_secs)
                        .flatten(),
                    photo: photo_changed
                        .then(|| settings.own_photo.as_ref().map(|bytes| bytes.to_vec())),
                };
                live.send(WireCommand::UpdateOwnProfile {
                    name: pending.name.clone(),
                    about: pending.about.clone(),
                    about_emoji: pending.about_emoji.clone().filter(|emoji| !emoji.is_empty()),
                    about_expiry_secs: pending.about_expiry_secs,
                    photo: pending.photo.clone(),
                })?;
                live.pending_own_profile = Some(pending);
                sent.profile = true;
            }
            Ok(())
        };
        if let Err(error) = dispatch(self) {
            if sent.any() {
                sent.apply(&mut self.settings, &settings);
                if sent.timer || sent.link_previews {
                    let _ = self.persist_local_settings();
                }
                let snapshot = self.settings.clone();
                self.pending.push(PortEvent::SettingsChanged(Box::new(snapshot)));
            }
            return Err(error);
        }
        if sent.profile {
            // The standing profile keeps the confirmed
            // values until the backend's read-back settles
            // the save; the editor holds the draft.
            settings.profile_name = self.settings.profile_name.clone();
            settings.about = self.settings.about.clone();
            settings.about_emoji = self.settings.about_emoji.clone();
            settings.about_expiry_secs = self.settings.about_expiry_secs;
            settings.own_photo = self.settings.own_photo.clone();
        }
        let local_changed = local_settings_changed(&settings, &self.settings);
        self.settings = settings;
        let snapshot = self.settings.clone();
        self.pending.push(PortEvent::SettingsChanged(Box::new(snapshot)));
        if local_changed {
            // The in-memory value stands either way, like
            // the egui persist; the error rides back so a
            // caller that changed OS state first (the
            // autostart switch) can roll it back. The
            // paint reseeds from the assigned settings,
            // so a persist failure never reverts a value
            // the wire already took.
            self.persist_local_settings()
                .map_err(|error| BackendError::Unavailable(error.to_string()))?;
        }
        Ok(())
    }

    fn request_contact_details(&mut self, ids: &[ChatId]) -> BackendResult<()> {
        self.poll();
        for id in ids {
            let Ok(jid) = self.chat_jid(*id) else { continue };
            // Mark first, send second, release the mark when
            // the command never left: a dead channel must
            // not strand the fetch-once mark for the session.
            let (ask_about, ask_avatar, community) = {
                let Some(entry) = self.chats.get_mut(&jid) else { continue };
                // About is a direct-chat fact; the photo
                // funnel serves groups and communities too,
                // keyed by the same JID (a community parent
                // is flagged so the backend reads the
                // Community target).
                let ask_about = entry.wire_kind == LiveChatKind::Dm && !entry.about_asked;
                let ask_avatar = !entry.avatar_asked && !entry.avatar_missing;
                if ask_about {
                    entry.about_asked = true;
                }
                if ask_avatar {
                    entry.avatar_asked = true;
                }
                (ask_about, ask_avatar, entry.is_parent)
            };
            if ask_about
                && self.send(WireCommand::FetchContactAbout { chat_jid: jid.clone() }).is_err()
            {
                if let Some(entry) = self.chats.get_mut(&jid) {
                    entry.about_asked = false;
                    entry.avatar_asked = false;
                }
                return Err(BackendError::Unavailable("backend worker is gone".to_owned()));
            }
            if ask_avatar
                && self.send(WireCommand::FetchAvatar { jid: jid.clone(), community }).is_err()
            {
                if let Some(entry) = self.chats.get_mut(&jid) {
                    entry.avatar_asked = false;
                }
                return Err(BackendError::Unavailable("backend worker is gone".to_owned()));
            }
        }
        Ok(())
    }

    fn request_photo_bytes(&mut self, ids: &[MessageId]) -> BackendResult<()> {
        self.fetch_photo_bytes(ids, false)
    }

    fn retry_photo_bytes(&mut self, ids: &[MessageId]) -> BackendResult<()> {
        self.fetch_photo_bytes(ids, true)
    }

    fn qr_payload(&self) -> Option<String> {
        // An expired payload is dead even if no QrExpired
        // landed yet: never hand out a code past its window.
        self.qr
            .as_ref()
            .filter(|(_, deadline)| std::time::Instant::now() < *deadline)
            .map(|(payload, _)| payload.clone())
    }

    fn drain_events(&mut self) -> Vec<PortEvent> {
        self.poll();
        std::mem::take(&mut self.pending)
    }

    fn connect(&mut self) -> BackendResult<()> {
        LiveBackend::connect(self)
    }

    fn can_log_out(&self) -> bool {
        LiveBackend::can_log_out(self)
    }

    fn log_out(&mut self) -> BackendResult<()> {
        LiveBackend::log_out(self)
    }

    fn session_ended(&self) -> bool {
        // The flag only moves in `poll`, which every
        // `drain_events` runs first, so by the time the
        // shell asks behind a drain the answer is current.
        self.events_closed
    }

    fn request_pair_code(&mut self, phone: &str) -> BackendResult<()> {
        LiveBackend::request_pair_code(self, phone)
    }

    fn submit_passkey_assertion(
        &mut self,
        assertion_json: Vec<u8>,
        credential_id: Vec<u8>,
    ) -> BackendResult<()> {
        LiveBackend::submit_passkey_assertion(self, assertion_json, credential_id)
    }

    fn confirm_passkey_link(&mut self) -> BackendResult<()> {
        LiveBackend::confirm_passkey_link(self)
    }

    fn retire_passkey_gate(&mut self) {
        self.passkey_stage = None;
    }

    fn park_session(&mut self) -> BackendResult<()> {
        LiveBackend::park_session(self)
    }

    fn reconnect(&mut self) -> BackendResult<()> {
        LiveBackend::reconnect(self)
    }

    fn account_slots(&self) -> Vec<AccountSlotInfo> {
        LiveBackend::account_slots(self)
    }

    fn current_account_slot(&self) -> Option<String> {
        LiveBackend::current_account_slot(self)
    }

    fn next_account_slot(&self) -> String {
        match &self.storage_roots {
            Some(roots) => next_gpui_slot(&taken_gpui_slots(&roots.data_dir)),
            None => next_gpui_slot(&[]),
        }
    }

    fn request_lists(&mut self) -> BackendResult<()> {
        LiveBackend::request_lists(self)
    }

    fn request_channel_history(&mut self, id: ChannelId) -> BackendResult<()> {
        self.poll();
        let jid = self
            .ids()
            .channel_wire
            .get(&id)
            .cloned()
            .filter(|jid| self.channels.contains_key(jid))
            .ok_or(BackendError::UnknownChannel(id))?;
        let channel_name =
            self.channels.get(&jid).map_or_else(String::new, |entry| entry.channel.name.clone());
        self.send(WireCommand::FetchChannelHistory { jid, channel_name, count: 30, before: None })
    }

    fn request_channel_info(&mut self, id: ChannelId) -> BackendResult<()> {
        self.poll();
        let jid = self
            .ids()
            .channel_wire
            .get(&id)
            .cloned()
            .filter(|jid| self.channels.contains_key(jid))
            .ok_or(BackendError::UnknownChannel(id))?;
        self.send(WireCommand::FetchChannelInfo { jid })
    }

    fn channel_info(&self, id: ChannelId) -> Option<ChannelInfo> {
        let jid = self.ids().channel_wire.get(&id).cloned()?;
        self.channels.get(&jid).and_then(|entry| entry.info.clone())
    }

    fn self_contact(&self) -> Option<(String, String)> {
        let phone = self.own_jid.split('@').next().filter(|user| !user.is_empty())?;
        if !self.own_jid.ends_with("@s.whatsapp.net") {
            return None;
        }
        Some((self.settings.profile_name.clone(), phone.to_owned()))
    }

    fn open_self_chat(&mut self) -> BackendResult<ChatId> {
        self.poll();
        if self.own_jid.is_empty() {
            return Err(BackendError::Unavailable("the own number is not known yet".to_owned()));
        }
        let jid = self.own_jid.clone();
        let id = self.ids().chat(&jid);
        if !self.chats.contains_key(&jid) {
            // The roster has no self row yet; file one
            // under the own identity so the conversation
            // can open and send. A later roster upsert
            // replaces it whole.
            let entry = ChatEntry {
                chat: Chat {
                    id,
                    name: self.settings.profile_name.clone(),
                    kind: ChatKind::Direct,
                    subtitle: String::new(),
                    typing: false,
                    about: None,
                    avatar_seed: avatar_seed(&jid),
                    photo: self.settings.own_photo.clone(),
                    meta_ai: false,
                    verified: false,
                    unread_count: 0,
                    mention_count: 0,
                    pinned: false,
                    archived: false,
                    muted: false,
                    favorite: false,
                    locked: false,
                    blocked: false,
                    disappearing_secs: 0,
                    last_activity: 0,
                },
                preview: String::new(),
                wire_kind: LiveChatKind::Dm,
                parent_jid: None,
                is_parent: false,
                ephemeral_secs: 0,
                mute_until: 0,
                presence: String::new(),
                typing: false,
                typing_until: None,
                about_asked: false,
                avatar_asked: false,
                avatar_missing: false,
                picture_id: None,
            };
            let snapshot = entry.chat.clone();
            self.chats.insert(jid, entry);
            self.pending.push(PortEvent::ChatUpserted(snapshot));
        }
        Ok(id)
    }

    /// The cache assembled on the wall clock, in the same
    /// local whole minutes the wire timestamps map to, so
    /// clock and day labels read the device's local time.
    fn snapshot(&self) -> DemoModel {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0));
        assemble_snapshot(self, Some(minutes(now)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Receiver as MpscReceiver};

    const DM: &str = "10000000001@s.whatsapp.net";
    const GROUP: &str = "120207000000000000@g.us";
    const CHANNEL: &str = "120207111111111111@newsletter";
    const COMMUNITY: &str = "120207222222222222@g.us";

    fn manual() -> (LiveBackend, MpscReceiver<WireCommand>) {
        let (cmd_tx, cmd_rx) = channel();
        let (_evt_tx, evt_rx) = channel();
        (LiveBackend::new(BackendChannels { commands: cmd_tx, events: evt_rx }), cmd_rx)
    }

    fn live_chat(jid: &str, title: &str, kind: LiveChatKind, timestamp: i64) -> LiveChat {
        LiveChat {
            jid: jid.to_owned(),
            title: title.to_owned(),
            kind,
            preview: String::new(),
            preview_sender: None,
            timestamp,
            unread: 0,
            unread_reported: false,
            archived: false,
            locked: false,
            pinned: false,
            ephemeral_secs: 0,
            muted: false,
            mute_until: 0,
            parent_jid: None,
            is_parent: false,
            from_history: false,
        }
    }

    fn seeded() -> (LiveBackend, MpscReceiver<WireCommand>, ChatId) {
        let (mut live, cmd_rx) = manual();
        let mut dm = live_chat(DM, "Sarah Miller", LiveChatKind::Dm, 1_700_000_300);
        dm.unread = 2;
        dm.preview = "Sure, I will send the notes".to_owned();
        live.apply_wire_event(WireEvent::ChatUpsert(dm));
        live.apply_wire_event(WireEvent::MessageUpsert(LiveMessage::text(
            "m1",
            DM,
            Some("Sarah Miller".to_owned()),
            "Sure, I will send the notes",
            1_700_000_300,
            false,
        )));
        let chat_id = live.chats(ChatFilter::All, "")[0].id;
        live.drain_events();
        (live, cmd_rx, chat_id)
    }

    fn community_seeded() -> (LiveBackend, MpscReceiver<WireCommand>, CommunityId) {
        let (mut live, cmd_rx) = manual();
        let mut parent = live_chat(COMMUNITY, "Informatika 26", LiveChatKind::Group, 1_700_000_400);
        parent.is_parent = true;
        parent.parent_jid = Some(COMMUNITY.to_owned());
        parent.preview = "Praktikum pindah lab".to_owned();
        live.apply_wire_event(WireEvent::ChatUpsert(parent));
        let mut subgroup = live_chat(GROUP, "General", LiveChatKind::Group, 1_700_000_200);
        subgroup.parent_jid = Some(COMMUNITY.to_owned());
        live.apply_wire_event(WireEvent::ChatUpsert(subgroup));
        live.apply_wire_event(WireEvent::ParticipatingCommunities {
            communities: vec![CommunityOverview {
                jid: COMMUNITY.to_owned(),
                name: Some("Informatika 26".to_owned()),
                description: Some("Komunitas angkatan".to_owned()),
                participant_count: Some(114),
            }],
        });
        let id = live.communities()[0].id;
        live.drain_events();
        (live, cmd_rx, id)
    }

    #[test]
    fn verified_badge_follows_the_asserted_tier() {
        let (mut live, _cmd_rx, chat_id) = seeded();
        assert!(!live.chat(chat_id).unwrap().verified);
        let envelope = |id: &str, name: Option<&str>, level: Option<&str>| {
            let mut message = LiveMessage::text(
                id,
                DM,
                Some("Sarah Miller".to_owned()),
                "halo",
                1_700_000_400,
                false,
            );
            message.sender_jid = Some(DM.to_owned());
            message.sender_verified_name = name.map(str::to_owned);
            message.sender_verified_level = level.map(str::to_owned);
            WireEvent::MessageUpsert(message)
        };
        // A certified name alone never badges: every
        // business account holds one.
        live.apply_wire_event(envelope("v1", Some("Sarah Studio"), None));
        assert!(!live.chat(chat_id).unwrap().verified);
        assert_eq!(live.verified_name(Some(chat_id)).as_deref(), Some("Sarah Studio"));
        // A lower tier is not the badge either.
        live.apply_wire_event(envelope("v2", None, Some("low")));
        assert!(!live.chat(chat_id).unwrap().verified);
        // The top tier badges, and a roster refresh keeps
        // it from the book.
        live.apply_wire_event(envelope("v3", None, Some("high")));
        assert!(live.chat(chat_id).unwrap().verified);
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            DM,
            "Sarah Miller",
            LiveChatKind::Dm,
            1_700_000_500,
        )));
        assert!(live.chat(chat_id).unwrap().verified);
        // A later lower assertion retracts it.
        live.apply_wire_event(envelope("v4", None, Some("unknown")));
        assert!(!live.chat(chat_id).unwrap().verified);
        // The bot badges from its address alone, and a
        // verified channel badges its archived row.
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            "13135550002@s.whatsapp.net",
            "Meta AI",
            LiveChatKind::Dm,
            1_700_000_600,
        )));
        let mut channel_chat =
            live_chat(CHANNEL, "City News", LiveChatKind::Channel, 1_700_000_600);
        channel_chat.archived = true;
        live.apply_wire_event(WireEvent::ChatUpsert(channel_chat));
        live.apply_wire_event(WireEvent::ChannelsListed {
            channels: vec![LiveChannel {
                jid: CHANNEL.to_owned(),
                name: "City News".to_owned(),
                description: String::new(),
                followers: 10,
                verified: true,
                role: backend::LiveChannelRole::Follower,
                muted: false,
                follower_muted: false,
                invite_code: None,
                created_at: 0,
            }],
        });
        let rows = live.chats(ChatFilter::All, "");
        let bot = rows.iter().find(|chat| chat.meta_ai).expect("bot row");
        assert!(bot.verified);
        let archived = live.chats(ChatFilter::Archived, "");
        let channel = archived.iter().find(|chat| chat.is_channel()).expect("channel row");
        assert!(channel.verified);
        // A group never badges from a member assertion,
        // but the assertion still badges the member's own
        // direct row.
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            GROUP,
            "Studio",
            LiveChatKind::Group,
            1_700_000_700,
        )));
        let mut group_message = LiveMessage::text(
            "v5",
            GROUP,
            Some("Sarah Miller".to_owned()),
            "halo grup",
            1_700_000_700,
            false,
        );
        group_message.sender_jid = Some(DM.to_owned());
        group_message.sender_verified_level = Some("high".to_owned());
        live.apply_wire_event(WireEvent::MessageUpsert(group_message));
        let rows = live.chats(ChatFilter::All, "");
        assert!(!rows.iter().find(|chat| chat.is_group()).unwrap().verified);
        assert!(live.chat(chat_id).unwrap().verified);
    }

    #[test]
    fn community_details_fetch_once_and_structure_derives() {
        let (mut live, cmd_rx, id) = community_seeded();
        live.request_community_details(id).unwrap();
        let sent: Vec<WireCommand> = cmd_rx.try_iter().collect();
        assert!(sent.iter().any(|cmd| matches!(
            cmd,
            WireCommand::FetchCommunitySubgroups { community_jid } if community_jid == COMMUNITY
        )));
        assert!(sent.iter().any(|cmd| matches!(
            cmd,
            WireCommand::FetchCommunityLinkedParticipants { community_jid }
                if community_jid == COMMUNITY
        )));
        assert!(sent.iter().any(|cmd| matches!(
            cmd,
            WireCommand::FetchGroupMembers { chat_jid } if chat_jid == COMMUNITY
        )));
        // Fetch-once: a second ask sends nothing new.
        live.request_community_details(id).unwrap();
        assert!(cmd_rx.try_recv().is_err());

        live.apply_wire_event(WireEvent::CommunitySubgroups {
            community_jid: COMMUNITY.to_owned(),
            subgroups: vec![
                CommunitySubgroupInfo {
                    jid: GROUP.to_owned(),
                    subject: "General".to_owned(),
                    participant_count: Some(40),
                    is_default_sub_group: false,
                    is_general_chat: true,
                    is_hidden_group: false,
                },
                CommunitySubgroupInfo {
                    jid: "120207333333333333@g.us".to_owned(),
                    subject: "Praktikum".to_owned(),
                    participant_count: Some(38),
                    is_default_sub_group: false,
                    is_general_chat: false,
                    is_hidden_group: false,
                },
            ],
        });
        live.apply_wire_event(WireEvent::GroupMembers {
            chat_jid: COMMUNITY.to_owned(),
            members: vec![
                (DM.to_owned(), "Sarah Miller".to_owned(), false, None),
                ("10000000002@s.whatsapp.net".to_owned(), "Bimo".to_owned(), true, None),
            ],
            own_admin: true,
            own_label: None,
        });
        let community = &live.communities()[0];
        assert_eq!(community.description.as_deref(), Some("Komunitas angkatan"));
        assert_eq!(community.announcement, "Praktikum pindah lab");
        assert!(community.announcement_chat.is_some());
        assert_eq!(community.groups.len(), 1);
        assert_eq!(community.other_groups.len(), 1);
        assert_eq!(community.other_groups[0].name, "Praktikum");
        assert_eq!(community.members.len(), 2);
        assert!(community.own_admin);

        // A failed query releases the latch.
        live.apply_wire_event(WireEvent::CommunityQueryFailed {
            community_jid: Some(COMMUNITY.to_owned()),
            message: "query failed".to_owned(),
        });
        live.drain_events();
        live.request_community_details(id).unwrap();
        assert!(cmd_rx
            .try_iter()
            .any(|cmd| matches!(cmd, WireCommand::FetchCommunitySubgroups { .. })));
    }

    #[test]
    fn community_actions_dispatch_and_settle() {
        let (mut live, cmd_rx, id) = community_seeded();
        let other = {
            live.apply_wire_event(WireEvent::CommunitySubgroups {
                community_jid: COMMUNITY.to_owned(),
                subgroups: vec![CommunitySubgroupInfo {
                    jid: "120207333333333333@g.us".to_owned(),
                    subject: "Praktikum".to_owned(),
                    participant_count: Some(38),
                    is_default_sub_group: false,
                    is_general_chat: false,
                    is_hidden_group: false,
                }],
            });
            live.communities()[0].other_groups[0].id
        };
        live.drain_events();

        // Join subgroup: dispatch, approval settlement.
        live.join_community_group(id, other).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::JoinCommunitySubgroup { ref subgroup_jid, .. })
                if subgroup_jid == "120207333333333333@g.us"
        ));
        live.apply_wire_event(WireEvent::CommunitySubgroupJoinApprovalRequired {
            community_jid: COMMUNITY.to_owned(),
            subgroup_jid: "120207333333333333@g.us".to_owned(),
        });
        let events = live.drain_events();
        assert!(events.iter().any(|event| matches!(
            event,
            PortEvent::CommunityActionSettled {
                action: CommunityActionKind::JoinGroup(group),
                success: true,
                message: Some(message),
                ..
            } if *group == other && message.contains("pending approval")
        )));

        // Create subgroup settles on its answer and files
        // the group under the community.
        live.create_community_subgroup(id, "Tugas").unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::CreateCommunitySubgroup { ref name, .. }) if name == "Tugas"
        ));
        let mut created =
            live_chat("120207444444444444@g.us", "Tugas", LiveChatKind::Group, 1_700_000_500);
        created.parent_jid = Some(COMMUNITY.to_owned());
        live.apply_wire_event(WireEvent::CommunitySubgroupCreated {
            community_jid: COMMUNITY.to_owned(),
            group: created,
        });
        assert!(live.communities()[0].groups.len() >= 2);
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::CommunityActionSettled {
                action: CommunityActionKind::CreateSubgroup,
                success: true,
                ..
            }
        )));

        // Invite fetch and reset: reset drops the standing
        // link at dispatch.
        live.fetch_community_invite(id, false).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchGroupInviteLink { reset: false, .. })
        ));
        live.apply_wire_event(WireEvent::GroupInviteLink {
            chat_jid: COMMUNITY.to_owned(),
            link: "https://chat.whatsapp.com/abc".to_owned(),
        });
        assert_eq!(
            live.communities()[0].invite_link.as_deref(),
            Some("https://chat.whatsapp.com/abc")
        );
        live.drain_events();
        live.fetch_community_invite(id, true).unwrap();
        assert!(live.communities()[0].invite_link.is_none());
        let _ = cmd_rx.try_recv();

        // Member admin change dispatches the op plus the
        // member refresh, settles on the refreshed list.
        live.set_community_member_admin(id, DM, true).unwrap();
        let sent: Vec<WireCommand> = cmd_rx.try_iter().collect();
        assert!(sent.iter().any(|cmd| matches!(
            cmd,
            WireCommand::GroupParticipants { op: ParticipantOp::Promote, .. }
        )));
        assert!(sent.iter().any(|cmd| matches!(cmd, WireCommand::FetchGroupMembers { .. })));
        live.apply_wire_event(WireEvent::GroupMembers {
            chat_jid: COMMUNITY.to_owned(),
            members: vec![(DM.to_owned(), "Sarah Miller".to_owned(), true, None)],
            own_admin: true,
            own_label: None,
        });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::CommunityActionSettled {
                action: CommunityActionKind::MemberAdmin,
                success: true,
                ..
            }
        )));

        // A wire error settles the oldest pending action
        // as failed (the invite reset still stands).
        live.apply_wire_event(WireEvent::Error { message: "reset refused".to_owned() });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::CommunityActionSettled {
                action: CommunityActionKind::ResetInvite,
                success: false,
                ..
            }
        )));
    }

    #[test]
    fn community_create_exit_and_deactivate_settle() {
        let (mut live, cmd_rx, id) = community_seeded();

        // Create settles on CommunityCreated and files the
        // pending description.
        live.create_community("Kelas Pagi", Some("Info kelas")).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::CreateCommunity { .. })));
        live.apply_wire_event(WireEvent::CommunityCreated {
            jid: "120207555555555555@g.us".to_owned(),
            name: "Kelas Pagi".to_owned(),
        });
        let created = live
            .communities()
            .into_iter()
            .find(|community| community.name == "Kelas Pagi")
            .unwrap();
        assert_eq!(created.description.as_deref(), Some("Info kelas"));
        assert!(created.own_admin);
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::CommunityActionSettled {
                action: CommunityActionKind::Create,
                success: true,
                ..
            }
        )));

        // Exit removes optimistically; LeaveGroupFailed
        // restores the community whole.
        live.exit_community(id).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::LeaveGroup { ref chat_jid }) if chat_jid == COMMUNITY
        ));
        assert!(!live.communities().iter().any(|community| community.id == id));
        live.drain_events();
        live.apply_wire_event(WireEvent::LeaveGroupFailed {
            chat_jid: COMMUNITY.to_owned(),
            message: "leave refused".to_owned(),
        });
        assert!(live.communities().iter().any(|community| community.id == id));
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::CommunityActionSettled {
                action: CommunityActionKind::Exit,
                success: false,
                ..
            }
        )));

        // Deactivate waits for its answer, then subgroups
        // survive unparented and the parent chat drops.
        live.deactivate_community(id).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::DeactivateCommunity { .. })));
        assert!(live.communities().iter().any(|community| community.id == id));
        live.apply_wire_event(WireEvent::CommunityDeactivated {
            community_jid: COMMUNITY.to_owned(),
        });
        assert!(!live.communities().iter().any(|community| community.id == id));
        assert!(live.chats(ChatFilter::All, "").iter().any(|chat| chat.name == "General"));
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::CommunityActionSettled {
                action: CommunityActionKind::Deactivate,
                success: true,
                community_id: Some(settled),
                ..
            } if *settled == id
        )));
    }

    #[test]
    fn invite_preview_and_join_by_link_settle() {
        let (mut live, cmd_rx, _id) = community_seeded();
        live.preview_invite_link("https://chat.whatsapp.com/abc").unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchGroupInviteInfo { .. })));
        // A stale answer for another link is dropped.
        live.apply_wire_event(WireEvent::GroupInviteInfo {
            link: "https://chat.whatsapp.com/other".to_owned(),
            group_jid: GROUP.to_owned(),
            title: "Other".to_owned(),
            member_count: 3,
            description: None,
            creator_jid: None,
        });
        assert!(live.drain_events().is_empty());
        live.apply_wire_event(WireEvent::GroupInviteInfo {
            link: "https://chat.whatsapp.com/abc".to_owned(),
            group_jid: COMMUNITY.to_owned(),
            title: "Informatika 26".to_owned(),
            member_count: 114,
            description: None,
            creator_jid: None,
        });
        let events = live.drain_events();
        assert!(events.iter().any(|event| matches!(
            event,
            PortEvent::InvitePreviewReady(preview)
                if preview.title == "Informatika 26" && preview.community
        )));

        live.join_by_invite_link("https://chat.whatsapp.com/abc").unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::JoinGroupByLink { .. })));
        live.apply_wire_event(WireEvent::JoinRequestPending);
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::CommunityActionSettled {
                action: CommunityActionKind::JoinByLink,
                success: true,
                message: Some(_),
                ..
            }
        )));
    }

    #[test]
    fn labels_sync_save_toggle_delete_and_roll_back() {
        let (mut live, cmd_rx, chat_id) = seeded();
        // Sync reports file the set and its associations.
        live.apply_wire_event(WireEvent::LabelEdited {
            label_id: "l1".to_owned(),
            name: Some("Work".to_owned()),
            color: Some(2),
            predefined_id: None,
            list_type: None,
            deleted: false,
        });
        live.apply_wire_event(WireEvent::ChatLabelChanged {
            label_id: "l1".to_owned(),
            chat_jid: DM.to_owned(),
            labeled: true,
        });
        assert_eq!(live.labels()[0].chat_ids, vec![chat_id]);
        assert!(live.labels()[0].is_custom_list(), "legacy unclassified reads custom");
        // Message associations file from sync and resolve
        // to the filed message id.
        let message_id = live.snapshot().messages_for(chat_id)[0].id;
        live.apply_wire_event(WireEvent::MessageLabelChanged {
            label_id: "l1".to_owned(),
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            labeled: true,
        });
        assert_eq!(live.labels()[0].message_ids, vec![message_id]);
        // A predefined report restates the classification:
        // the label leaves the custom lists, and an edit
        // save never drops it.
        live.apply_wire_event(WireEvent::LabelEdited {
            label_id: "l1".to_owned(),
            name: Some("Work".to_owned()),
            color: Some(2),
            predefined_id: Some(1),
            list_type: Some(4),
            deleted: false,
        });
        assert!(!live.labels()[0].is_custom_list());
        live.drain_events();
        // Save dispatches exactly and applies at once; a
        // failure rolls the snapshot back.
        live.save_label(Some("l1"), "Studio", 3).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SaveLabel { ref label_id, ref name, color: 3 })
                if label_id == "l1" && name == "Studio"
        ));
        assert_eq!(live.labels()[0].name, "Studio");
        live.apply_wire_event(WireEvent::LabelActionFailed {
            action: LabelAction::Save {
                label_id: "l1".to_owned(),
                name: "Studio".to_owned(),
                color: 3,
            },
            message: "label failed".to_owned(),
        });
        assert_eq!(live.labels()[0].name, "Work");
        assert!(live.drain_events().contains(&PortEvent::ActionFailed("label failed".to_owned())));
        // Create mints an id; duplicate names refuse first.
        assert!(matches!(live.save_label(None, "work", 1), Err(BackendError::Invalid(_))));
        let minted = live.save_label(None, "Travel", 4).unwrap();
        assert!(minted.starts_with("label-"));
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::SaveLabel { .. })));
        // Toggle off dispatches SetChatLabel and applies;
        // its failure restores the association.
        live.set_chat_label("l1", chat_id, false).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetChatLabel { ref label_id, ref chat_jid, labeled: false })
                if label_id == "l1" && chat_jid == DM
        ));
        assert!(live.labels().iter().find(|l| l.id == "l1").unwrap().chat_ids.is_empty());
        live.apply_wire_event(WireEvent::LabelActionFailed {
            action: LabelAction::SetChat {
                label_id: "l1".to_owned(),
                chat_jid: DM.to_owned(),
                labeled: false,
            },
            message: "toggle failed".to_owned(),
        });
        assert_eq!(live.labels().iter().find(|l| l.id == "l1").unwrap().chat_ids, vec![chat_id]);
        assert_eq!(
            live.labels().iter().find(|l| l.id == "l1").unwrap().list_type,
            Some(4),
            "the edit and its rollback keep the synced classification"
        );
        // Message toggle off dispatches SetMessageLabel
        // and applies; its failure restores the tag.
        live.set_message_label("l1", message_id, false).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetMessageLabel { ref label_id, ref chat_jid, ref message_id, labeled: false })
                if label_id == "l1" && chat_jid == DM && message_id == "m1"
        ));
        assert!(live.labels().iter().find(|l| l.id == "l1").unwrap().message_ids.is_empty());
        live.apply_wire_event(WireEvent::LabelActionFailed {
            action: LabelAction::SetMessage {
                label_id: "l1".to_owned(),
                chat_jid: DM.to_owned(),
                message_id: "m1".to_owned(),
                labeled: false,
            },
            message: "message toggle failed".to_owned(),
        });
        assert_eq!(
            live.labels().iter().find(|l| l.id == "l1").unwrap().message_ids,
            vec![message_id]
        );
        // Delete dispatches only; the confirming event
        // removes the label and prunes associations.
        live.delete_label("l1").unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::DeleteLabel { ref label_id }) if label_id == "l1"
        ));
        assert!(live.labels().iter().any(|label| label.id == "l1"));
        live.apply_wire_event(WireEvent::LabelDeleted { label_id: "l1".to_owned() });
        assert!(live.labels().iter().all(|label| label.id != "l1"));
        assert_eq!(live.delete_label("l1"), Err(BackendError::UnknownLabel("l1".to_owned())));
    }

    #[test]
    fn label_archive_seeds_prunes_writes_through_and_tombstones() {
        let (live, _cmd_rx, chat_id) = seeded();
        let writes = Arc::new(Mutex::new(Vec::<String>::new()));
        let capture = |writes: &Arc<Mutex<Vec<String>>>| writes.clone();
        let store = LabelArchiveStore {
            load: Arc::new(|| LabelArchive {
                definitions_loaded: true,
                labels: vec![backend::LiveLabel {
                    id: "l1".to_owned(),
                    name: "Work".to_owned(),
                    color: 2,
                    predefined_id: None,
                    list_type: Some(5),
                }],
                chat_labels: vec![
                    ("l1".to_owned(), DM.to_owned()),
                    ("gone".to_owned(), DM.to_owned()),
                ],
                message_labels: vec![
                    ("l1".to_owned(), DM.to_owned(), "m1".to_owned()),
                    ("gone".to_owned(), DM.to_owned(), "m1".to_owned()),
                ],
            }),
            save_label: {
                let writes = capture(&writes);
                Arc::new(move |label| {
                    writes
                        .lock()
                        .unwrap()
                        .push(format!("save {} {} {:?}", label.id, label.name, label.list_type));
                })
            },
            delete_label: {
                let writes = capture(&writes);
                Arc::new(move |label_id| {
                    writes.lock().unwrap().push(format!("delete {label_id}"));
                })
            },
            set_chat_label: {
                let writes = capture(&writes);
                Arc::new(move |label_id, chat_jid, labeled| {
                    writes.lock().unwrap().push(format!("chat {label_id} {chat_jid} {labeled}"));
                })
            },
            set_message_label: {
                let writes = capture(&writes);
                Arc::new(move |label_id, chat_jid, message_id, labeled| {
                    writes
                        .lock()
                        .unwrap()
                        .push(format!("message {label_id} {chat_jid} {message_id} {labeled}"));
                })
            },
        };
        let mut live = live.with_label_archive(store);
        // The seed paints before any sync replay, and the
        // orphan associations leave the archive with it.
        assert_eq!(live.labels()[0].chat_ids, vec![chat_id]);
        assert_eq!(live.labels()[0].message_ids.len(), 1);
        assert!(live.labels()[0].is_custom_list());
        assert_eq!(
            *writes.lock().unwrap(),
            vec![format!("chat gone {DM} false"), format!("message gone {DM} m1 false"),]
        );
        // An optimistic own save writes nothing through;
        // the sync report that settles it does, with the
        // classification the report omitted still standing.
        live.save_label(Some("l1"), "Studio", 3).unwrap();
        assert_eq!(writes.lock().unwrap().len(), 2);
        live.apply_wire_event(WireEvent::LabelEdited {
            label_id: "l1".to_owned(),
            name: Some("Studio".to_owned()),
            color: Some(3),
            predefined_id: None,
            list_type: None,
            deleted: false,
        });
        assert_eq!(writes.lock().unwrap().last().unwrap(), "save l1 Studio Some(5)");
        // Association reports write through; a deletion
        // tombstones the id against late reports.
        live.apply_wire_event(WireEvent::ChatLabelChanged {
            label_id: "l1".to_owned(),
            chat_jid: DM.to_owned(),
            labeled: false,
        });
        assert_eq!(writes.lock().unwrap().last().unwrap(), &format!("chat l1 {DM} false"));
        live.apply_wire_event(WireEvent::LabelDeleted { label_id: "l1".to_owned() });
        assert_eq!(writes.lock().unwrap().last().unwrap(), "delete l1");
        let settled = writes.lock().unwrap().len();
        live.apply_wire_event(WireEvent::ChatLabelChanged {
            label_id: "l1".to_owned(),
            chat_jid: DM.to_owned(),
            labeled: true,
        });
        live.apply_wire_event(WireEvent::MessageLabelChanged {
            label_id: "l1".to_owned(),
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            labeled: true,
        });
        assert_eq!(writes.lock().unwrap().len(), settled, "late reports write nothing");
        assert!(live.chat_labels.is_empty() && live.message_labels.is_empty());
        // A failed definitions read files the associations
        // unpruned: the empty list says nothing about them.
        let (live, _cmd_rx, _chat_id) = seeded();
        let pruned = Arc::new(Mutex::new(0usize));
        let counter = pruned.clone();
        let store = LabelArchiveStore {
            load: Arc::new(|| LabelArchive {
                definitions_loaded: false,
                labels: Vec::new(),
                chat_labels: vec![("l1".to_owned(), DM.to_owned())],
                message_labels: Vec::new(),
            }),
            save_label: Arc::new(|_| {}),
            delete_label: Arc::new(|_| {}),
            set_chat_label: Arc::new(move |_, _, _| *counter.lock().unwrap() += 1),
            set_message_label: Arc::new(|_, _, _, _| {}),
        };
        let live = live.with_label_archive(store);
        assert_eq!(*pruned.lock().unwrap(), 0);
        assert!(live.chat_labels.get(DM).is_some_and(|set| set.contains("l1")));
    }

    #[test]
    fn quick_reply_archive_seeds_and_writes_through_on_sync_only() {
        let (mut live, _cmd_rx, _chat_id) = seeded();
        // A reply sync already filed this session stands
        // over the archive seed for the same id.
        live.apply_wire_event(WireEvent::QuickReplyEdited {
            id: "q1".to_owned(),
            shortcut: "thanks".to_owned(),
            message: "Synced words".to_owned(),
            keywords: vec![],
            count: 3,
            deleted: false,
        });
        let writes = Arc::new(Mutex::new(Vec::<String>::new()));
        let save_writes = writes.clone();
        let delete_writes = writes.clone();
        let store = QuickReplyArchiveStore {
            load: Arc::new(|| {
                vec![
                    QuickReply {
                        id: "q1".to_owned(),
                        shortcut: "thanks".to_owned(),
                        message: "Archived words".to_owned(),
                        keywords: vec![],
                        count: 1,
                    },
                    QuickReply {
                        id: "q2".to_owned(),
                        shortcut: "hours".to_owned(),
                        message: "Open 9 to 5".to_owned(),
                        keywords: vec!["open".to_owned()],
                        count: 0,
                    },
                ]
            }),
            save_reply: Arc::new(move |reply| {
                save_writes
                    .lock()
                    .unwrap()
                    .push(format!("save {} {} {}", reply.id, reply.message, reply.count));
            }),
            delete_reply: Arc::new(move |id| {
                delete_writes.lock().unwrap().push(format!("delete {id}"));
            }),
        };
        let mut live = live.with_quick_reply_archive(store);
        assert_eq!(live.quick_replies().len(), 2, "the seed joins the synced set");
        assert_eq!(live.quick_replies()[0].message, "Synced words");
        assert_eq!(live.quick_replies()[1].shortcut, "hours");
        // An optimistic own save and its failure rollback
        // write nothing through; the sync report that
        // settles a save does, whole.
        live.save_quick_reply(Some("q2"), "hours", "Open 8 to 5", &[]).unwrap();
        live.apply_wire_event(WireEvent::QuickReplyFailed {
            id: "q2".to_owned(),
            message: "refused".to_owned(),
        });
        assert!(writes.lock().unwrap().is_empty(), "optimistic writes stay out");
        assert_eq!(live.quick_replies()[1].message, "Open 9 to 5");
        live.apply_wire_event(WireEvent::QuickReplyEdited {
            id: "q2".to_owned(),
            shortcut: "hours".to_owned(),
            message: "Open 8 to 5".to_owned(),
            keywords: vec!["open".to_owned()],
            count: 1,
            deleted: false,
        });
        assert_eq!(*writes.lock().unwrap(), vec!["save q2 Open 8 to 5 1"]);
        // A deletion report and the delete ack each file
        // their row away; the dispatch alone does not.
        live.apply_wire_event(WireEvent::QuickReplyEdited {
            id: "q2".to_owned(),
            shortcut: String::new(),
            message: String::new(),
            keywords: vec![],
            count: 0,
            deleted: true,
        });
        live.delete_quick_reply("q1").unwrap();
        assert_eq!(writes.lock().unwrap().len(), 2, "the dispatch writes nothing");
        live.apply_wire_event(WireEvent::QuickReplyDeleted { id: "q1".to_owned() });
        assert_eq!(
            *writes.lock().unwrap(),
            vec!["save q2 Open 8 to 5 1", "delete q2", "delete q1"]
        );
        assert!(live.quick_replies().is_empty());
    }

    #[test]
    fn business_wire_dispatches_and_settles() {
        let (mut live, cmd_rx, chat_id) = seeded();
        // Own profile fetch dispatches once; the failure
        // latches until a forced retry.
        live.request_own_business_profile(false).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchOwnBusinessProfile)));
        live.request_own_business_profile(false).unwrap();
        assert!(cmd_rx.try_recv().is_err());
        live.apply_wire_event(WireEvent::OwnBusinessProfileFetchFailed {
            message: "profile failed".to_owned(),
        });
        assert_eq!(
            live.own_business_profile(),
            BusinessProfileState::Failed("profile failed".to_owned())
        );
        live.request_own_business_profile(false).unwrap();
        assert!(cmd_rx.try_recv().is_err());
        live.request_own_business_profile(true).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchOwnBusinessProfile)));
        let profile = backend::LiveBusinessProfile {
            description: "Roastery".to_owned(),
            email: None,
            websites: vec!["https://shop.example".to_owned()],
            categories: vec![backend::LiveBusinessCategory {
                id: "cat-cafe".to_owned(),
                name: "Cafe".to_owned(),
            }],
            address: None,
            hours_timezone: Some("Asia/Makassar".to_owned()),
            hours: vec![backend::LiveBusinessDayHours {
                day: "monday".to_owned(),
                mode: "specific_hours".to_owned(),
                open_minutes: Some(480),
                close_minutes: Some(1020),
            }],
        };
        live.apply_wire_event(WireEvent::OwnBusinessProfileFetched {
            profile: Some(profile.clone()),
        });
        let BusinessProfileState::Loaded(loaded) = live.own_business_profile() else {
            panic!("own profile loads");
        };
        assert_eq!(loaded.categories[0].id, "cat-cafe");
        assert_eq!(loaded.hours[0].open_minutes, Some(480));
        // A save dispatches the exact delta; settlement
        // re-reads the profile.
        live.save_own_business_profile(BusinessProfileUpdate {
            description: Some(Some("New description".to_owned())),
            hours: Some(crate::backend::BusinessHoursUpdate {
                timezone: Some("Asia/Makassar".to_owned()),
                note: None,
                days: vec![BusinessDayHours {
                    day: "monday".to_owned(),
                    mode: "closed".to_owned(),
                    open_minutes: None,
                    close_minutes: None,
                }],
            }),
            ..BusinessProfileUpdate::default()
        })
        .unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::UpdateOwnBusinessProfile { ref update })
                if update.description == Some(Some("New description".to_owned()))
                    && update.hours.as_ref().is_some_and(|hours| hours.days[0].mode == "closed")
        ));
        live.drain_events();
        live.apply_wire_event(WireEvent::OwnBusinessProfileSaved);
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchOwnBusinessProfile)));
        assert!(live
            .drain_events()
            .contains(&PortEvent::BusinessSaveSettled { success: true, message: None }));
        live.apply_wire_event(WireEvent::OwnBusinessProfileFetched { profile: Some(profile) });
        // Categories fetch once and survive a failed
        // refresh.
        live.request_business_categories().unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchBusinessCategories { query: None })
        ));
        live.apply_wire_event(WireEvent::BusinessCategoriesFetched {
            categories: vec![backend::LiveBusinessCategory {
                id: "cat-cafe".to_owned(),
                name: "Cafe".to_owned(),
            }],
        });
        assert_eq!(live.business_categories().categories.len(), 1);
        // Chat profile and verified name fetch once.
        live.request_business_profile(chat_id, false).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchBusinessProfile { ref chat_jid }) if chat_jid == DM
        ));
        live.apply_wire_event(WireEvent::BusinessProfileFetched {
            chat_jid: DM.to_owned(),
            profile: None,
        });
        assert_eq!(live.business_profile(chat_id), BusinessProfileState::NotBusiness);
        live.request_verified_name(Some(chat_id)).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchVerifiedName { ref jid }) if jid == DM
        ));
        live.request_verified_name(Some(chat_id)).unwrap();
        assert!(cmd_rx.try_recv().is_err());
        live.apply_wire_event(WireEvent::VerifiedNameResult {
            jid: DM.to_owned(),
            name: Some("Sarah Studio".to_owned()),
        });
        assert_eq!(live.verified_name(Some(chat_id)).as_deref(), Some("Sarah Studio"));
        // Catalog pages append deduped, hidden dropped for
        // a browsed catalog, images fetch once per URL.
        live.request_business_catalog(Some(chat_id), false).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchCatalog { ref chat_jid, after: None }) if chat_jid == DM
        ));
        live.request_business_collections(Some(chat_id)).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchCollections { ref chat_jid }) if chat_jid == DM
        ));
        let product = |id: &str, hidden: bool| backend::LiveProduct {
            id: id.to_owned(),
            name: Some(id.to_owned()),
            description: None,
            price_amount_1000: Some(1000),
            sale_amount_1000: None,
            price_currency: Some("IDR".to_owned()),
            availability: Some("IN_STOCK".to_owned()),
            hidden,
            image_url: Some(format!("https://cdn.example/{id}.jpg")),
        };
        live.apply_wire_event(WireEvent::CatalogFetched {
            chat_jid: DM.to_owned(),
            products: vec![product("p1", false), product("p2", true)],
            after_cursor: Some("page-2".to_owned()),
        });
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchProductImage { ref url })
                if url == "https://cdn.example/p1.jpg"
        ));
        let catalog = live.business_catalog(Some(chat_id));
        assert_eq!(catalog.products.len(), 1);
        assert!(catalog.has_next_page);
        live.apply_wire_event(WireEvent::ProductImageBytes {
            url: "https://cdn.example/p1.jpg".to_owned(),
            bytes: vec![0xff, 0xd8, 0xff],
        });
        assert!(live.business_catalog(Some(chat_id)).products[0].image.is_some());
        live.request_business_catalog(Some(chat_id), true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchCatalog { after: Some(ref after), .. }) if after == "page-2"
        ));
        live.apply_wire_event(WireEvent::CatalogFetched {
            chat_jid: DM.to_owned(),
            products: vec![product("p1", false), product("p3", false)],
            after_cursor: None,
        });
        assert_eq!(live.business_catalog(Some(chat_id)).products.len(), 2);
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchProductImage { ref url })
                if url == "https://cdn.example/p3.jpg"
        ));
        live.apply_wire_event(WireEvent::CollectionsFetched {
            chat_jid: DM.to_owned(),
            collections: vec![backend::LiveCollection {
                id: Some("c1".to_owned()),
                name: Some("Kits".to_owned()),
                products: vec![product("p1", false)],
            }],
        });
        assert_eq!(
            live.business_catalog(Some(chat_id)).collections.as_ref().map(Vec::len),
            Some(1)
        );
        // Quick replies sync, save optimistic with
        // rollback, delete on ack.
        live.apply_wire_event(WireEvent::QuickReplyEdited {
            id: "q1".to_owned(),
            shortcut: "thanks".to_owned(),
            message: "Thank you".to_owned(),
            keywords: vec![],
            count: 7,
            deleted: false,
        });
        live.save_quick_reply(Some("q1"), "thanks", "Thanks a lot", &[]).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SaveQuickReply { ref id, count: 7, .. }) if id == "q1"
        ));
        assert_eq!(live.quick_replies()[0].message, "Thanks a lot");
        live.apply_wire_event(WireEvent::QuickReplyFailed {
            id: "q1".to_owned(),
            message: "quick failed".to_owned(),
        });
        assert_eq!(live.quick_replies()[0].message, "Thank you");
        live.delete_quick_reply("q1").unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::DeleteQuickReply { ref id }) if id == "q1"
        ));
        assert_eq!(live.quick_replies().len(), 1);
        live.drain_events();
        live.apply_wire_event(WireEvent::QuickReplyDeleted { id: "q1".to_owned() });
        assert!(live.quick_replies().is_empty());
        assert!(live
            .drain_events()
            .contains(&PortEvent::BusinessSaveSettled { success: true, message: None }));
        // An order message files the summary; details
        // dispatch with the filed token.
        let mut order_message = LiveMessage::text(
            "m-order",
            DM,
            Some("Sarah Miller".to_owned()),
            "Order",
            1_700_000_500,
            false,
        );
        order_message.kind = LiveMessageKind::Order {
            order_id: "order-1".to_owned(),
            token: "order-token".to_owned(),
            item_count: 2,
            total_amount_1000: 2000,
            currency: "IDR".to_owned(),
            status: "INQUIRY".to_owned(),
        };
        live.apply_wire_event(WireEvent::MessageUpsert(order_message));
        // The conversation message itself is an order
        // card, not plain text, with its standing whole.
        let snapshot = live.snapshot();
        let card = snapshot
            .messages_for(chat_id)
            .into_iter()
            .find(|message| message.kind == MessageKind::Order)
            .expect("order message paints as an order card")
            .clone();
        let standing = card.order.expect("order standing");
        assert_eq!(standing.order_id, "order-1");
        assert_eq!(standing.item_count, 2);
        assert_eq!(standing.total_amount_1000, 2000);
        assert_eq!(standing.currency, "IDR");
        assert_eq!(standing.status, "INQUIRY");
        let orders = live.business_orders();
        assert_eq!(orders.len(), 1);
        assert_eq!(orders[0].peer_name, "Sarah Miller");
        live.request_business_order(chat_id, "order-1").unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchOrderDetails { ref order_id, ref token, .. })
                if order_id == "order-1" && token == "order-token"
        ));
        live.apply_wire_event(WireEvent::OrderDetailsFetched {
            chat_jid: DM.to_owned(),
            order_id: "order-1".to_owned(),
            order: backend::LiveOrder {
                items: vec![],
                subtotal_amount_1000: Some(2000),
                total_amount_1000: Some(2000),
                currency: Some("IDR".to_owned()),
            },
        });
        assert!(matches!(
            live.business_order_load(chat_id, "order-1"),
            Some(BusinessOrderLoad::Loaded(_))
        ));
    }

    #[test]
    fn contact_lookup_dispatches_and_answers_through_events() {
        let (mut live, cmd_rx, chat_id) = seeded();
        live.lookup_contact(&ContactLookup::Phone("10000000001".to_owned())).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::LookupContact { ref phone }) if phone == "10000000001"
        ));
        // Resolved under the alt address: the roster chat
        // opens as-is, no second row.
        live.apply_wire_event(WireEvent::ContactResolved {
            chat: live_chat("999@lid", "Sarah", LiveChatKind::Dm, 0),
            alt_jid: Some(DM.to_owned()),
        });
        assert!(live.drain_events().contains(&PortEvent::ContactResolved(chat_id)));
        assert_eq!(live.chats(ChatFilter::All, "").len(), 1);
        // A fresh resolve files the chat and answers its id.
        live.resolve_contact("@Emma.Wilson").unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::LookupUsername { ref username, username_key: None })
                if username == "emma.wilson"
        ));
        live.apply_wire_event(WireEvent::UsernameKeyRequired {
            username: "@emma.wilson".to_owned(),
            server_username: None,
        });
        assert!(live
            .drain_events()
            .contains(&PortEvent::ContactLookupKeyRequired("emma.wilson".to_owned())));
        live.resolve_contact("10000000002@s.whatsapp.net").unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::LookupContact { ref phone }) if phone == "10000000002"
        ));
        live.apply_wire_event(WireEvent::ContactNotFound { phone: "10000000002".to_owned() });
        assert!(live
            .drain_events()
            .contains(&PortEvent::ContactNotFound(ContactLookup::Phone("10000000002".to_owned()))));
        assert_eq!(
            live.resolve_contact("999@lid"),
            Err(BackendError::Unsupported("contact lookup"))
        );
    }

    #[test]
    fn clear_delete_and_leave_dispatch_exactly_and_settle_on_events() {
        let (mut live, cmd_rx, chat_id) = seeded();
        // Clear dispatches only; the message stands until
        // the wire confirms.
        live.clear_chat(chat_id, false).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::ClearChat { ref chat_jid, keep_starred: false }) if chat_jid == DM
        ));
        assert_eq!(live.messages(chat_id).unwrap().len(), 1);
        live.apply_wire_event(WireEvent::ClearChatFailed {
            chat_jid: DM.to_owned(),
            message: "could not clear".to_owned(),
        });
        assert_eq!(live.messages(chat_id).unwrap().len(), 1, "failure clears nothing");
        assert!(live.drain_events().contains(&PortEvent::ChatClearFailed {
            chat_id,
            message: "could not clear".to_owned(),
        }));
        live.apply_wire_event(WireEvent::ChatCleared {
            chat_jid: DM.to_owned(),
            delete_starred: true,
            last_message_timestamp: None,
        });
        assert!(live.messages(chat_id).unwrap().is_empty());
        assert!(live.drain_events().contains(&PortEvent::ChatCleared(chat_id)));

        // Delete likewise waits for its confirmation.
        live.delete_chat(chat_id).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::DeleteChat { ref chat_jid }) if chat_jid == DM
        ));
        assert!(live.chat(chat_id).is_ok());
        live.apply_wire_event(WireEvent::DeleteChatFailed {
            chat_jid: DM.to_owned(),
            message: "could not delete".to_owned(),
        });
        assert!(live.chat(chat_id).is_ok(), "failure deletes nothing");
        assert!(live.drain_events().contains(&PortEvent::ChatDeleteFailed {
            chat_id,
            message: "could not delete".to_owned(),
        }));
        live.apply_wire_event(WireEvent::ChatDeleted { chat_jid: DM.to_owned() });
        assert!(live.chat(chat_id).is_err());
        assert!(live.drain_events().contains(&PortEvent::ChatDeleted(chat_id)));

        // Leave archives optimistically and rolls back on
        // failure; a direct chat refuses before the wire.
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            GROUP,
            "Alice group",
            LiveChatKind::Group,
            1_700_000_300,
        )));
        let group_id =
            live.chats(ChatFilter::All, "").into_iter().find(|chat| chat.is_group()).unwrap().id;
        live.drain_events();
        live.leave_group(group_id).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::LeaveGroup { ref chat_jid }) if chat_jid == GROUP
        ));
        assert!(live.chat(group_id).unwrap().archived);
        live.apply_wire_event(WireEvent::LeaveGroupFailed {
            chat_jid: GROUP.to_owned(),
            message: "still a member".to_owned(),
        });
        assert!(!live.chat(group_id).unwrap().archived, "the row is restored");
        assert!(live
            .drain_events()
            .contains(&PortEvent::ActionFailed("still a member".to_owned())));
    }

    #[test]
    fn contact_details_fetch_once_and_answers_land_on_the_row() {
        let (mut live, cmd_rx, chat_id) = seeded();
        // Seed is the egui JID derivation, stable per identity.
        assert_eq!(live.chat(chat_id).unwrap().avatar_seed, avatar_seed(DM));
        assert!(live.chat(chat_id).unwrap().about.is_none());
        live.request_contact_details(&[chat_id]).unwrap();
        let sent: Vec<WireCommand> = cmd_rx.try_iter().collect();
        assert_eq!(sent.len(), 2, "one About fetch and one avatar fetch: {sent:?}");
        assert!(matches!(&sent[0], WireCommand::FetchContactAbout { chat_jid } if chat_jid == DM));
        assert!(
            matches!(&sent[1], WireCommand::FetchAvatar { jid, community: false } if jid == DM)
        );
        // Fetch-once: a second shown-row ask sends nothing.
        live.request_contact_details(&[chat_id]).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 0);
        live.apply_wire_event(WireEvent::ContactAbout {
            chat_jid: DM.to_owned(),
            about: "  Available (test contact)  ".to_owned(),
        });
        live.apply_wire_event(WireEvent::AvatarBytes {
            jid: DM.to_owned(),
            picture_id: Some("pic-1".to_owned()),
            bytes: vec![0xff, 0xd8, 0xff, 1, 2, 3],
        });
        let chat = live.chat(chat_id).unwrap();
        assert_eq!(chat.about.as_deref(), Some("Available (test contact)"));
        assert_eq!(chat.photo.as_deref(), Some(&[0xff, 0xd8, 0xff, 1, 2, 3][..]));
        // A roster upsert keeps the identity details.
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            DM,
            "Sarah Miller",
            LiveChatKind::Dm,
            1_700_000_400,
        )));
        let chat = live.chat(chat_id).unwrap();
        assert_eq!(chat.about.as_deref(), Some("Available (test contact)"));
        assert!(chat.photo.is_some());
        // AvatarChanged retires the bytes; an identity
        // already asked about refetches at once, and a
        // shown-row ask afterwards sends nothing again.
        live.apply_wire_event(WireEvent::AvatarChanged { jid: DM.to_owned() });
        assert!(live.chat(chat_id).unwrap().photo.is_none());
        let sent: Vec<WireCommand> = cmd_rx.try_iter().collect();
        assert_eq!(sent.len(), 1);
        assert!(matches!(&sent[0], WireCommand::FetchAvatar { .. }));
        live.request_contact_details(&[chat_id]).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 0);
        // A missing answer is a session negative; an
        // unavailable answer is retryable.
        live.apply_wire_event(WireEvent::AvatarMissing { jid: DM.to_owned() });
        live.request_contact_details(&[chat_id]).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 0);
    }

    #[test]
    fn empty_about_and_unavailable_avatar_stay_honest() {
        let (mut live, cmd_rx, chat_id) = seeded();
        live.request_contact_details(&[chat_id]).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 2);
        live.apply_wire_event(WireEvent::ContactAbout {
            chat_jid: DM.to_owned(),
            about: String::new(),
        });
        // Empty is an answer (unset or privacy), not a
        // presence line relabelled as About.
        let chat = live.chat(chat_id).unwrap();
        assert!(chat.about.is_none());
        live.apply_wire_event(WireEvent::AvatarUnavailable { jid: DM.to_owned() });
        live.request_contact_details(&[chat_id]).unwrap();
        let sent: Vec<WireCommand> = cmd_rx.try_iter().collect();
        assert_eq!(sent.len(), 1, "only the avatar retries: {sent:?}");
        assert!(matches!(&sent[0], WireCommand::FetchAvatar { .. }));
    }

    #[test]
    fn meta_ai_flag_comes_from_the_address_not_the_name() {
        let (mut live, _cmd_rx) = manual();
        live.upsert_chat(live_chat("867051314767696@bot", "Renamed Bot", LiveChatKind::Dm, 10));
        live.upsert_chat(live_chat(
            crate::model::META_AI_CLASSIC_JID,
            "Meta AI",
            LiveChatKind::Dm,
            10,
        ));
        // A contact merely named "Meta AI" on a
        // phone-number address is not the bot.
        live.upsert_chat(live_chat(DM, "Meta AI", LiveChatKind::Dm, 10));
        let chats = live.chats(ChatFilter::All, "");
        let flagged: Vec<&str> =
            chats.iter().filter(|chat| chat.meta_ai).map(|chat| chat.name.as_str()).collect();
        assert_eq!(flagged, vec!["Meta AI", "Renamed Bot"]);
    }

    #[test]
    fn qr_payload_is_cached_until_expiry_or_link() {
        let (mut live, _cmd_rx, _chat_id) = seeded();
        assert_eq!(live.qr_payload(), None);
        live.apply_wire_event(WireEvent::QrCode {
            payload: "2@FAKEPAYLOAD".to_owned(),
            valid_for: std::time::Duration::from_secs(60),
        });
        assert_eq!(live.qr_payload().as_deref(), Some("2@FAKEPAYLOAD"));
        live.apply_wire_event(WireEvent::QrExpired);
        assert_eq!(live.qr_payload(), None);
        live.apply_wire_event(WireEvent::QrCode {
            payload: "2@DEAD".to_owned(),
            valid_for: std::time::Duration::ZERO,
        });
        assert_eq!(live.qr_payload(), None, "past its window is dead");
        live.apply_wire_event(WireEvent::QrCode {
            payload: "2@LIVE".to_owned(),
            valid_for: std::time::Duration::from_secs(60),
        });
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        assert_eq!(live.qr_payload(), None, "link retires the payload");
    }

    #[test]
    fn pairing_error_ban_and_qr_expiry_forward_as_port_events() {
        let (mut live, _cmd_rx) = manual();
        // Unlinked: a wire error is the link attempt's
        // answer, forwarded scrubbed.
        live.apply_wire_event(WireEvent::Error {
            message: "pairing refused for 6281234567890".to_owned(),
        });
        let events = live.drain_events();
        assert!(
            events.iter().any(|event| matches!(
                event,
                PortEvent::PairingFailed(message) if !message.contains("6281234567890")
            )),
            "the refused code request forwards scrubbed: {events:?}"
        );
        live.apply_wire_event(WireEvent::TemporaryBan { code: 401 });
        assert!(live.drain_events().contains(&PortEvent::TemporaryBan { code: 401 }));
        // A confirmed restriction forwards whole, never
        // into the wildcard: the shell words its notice.
        live.apply_wire_event(WireEvent::AccountRestricted {
            restriction: backend::AccountRestriction {
                kind: WireRestrictionKind::NewChatCap,
                ends_at: Some(1_800_000_000),
            },
        });
        assert!(live.drain_events().contains(&PortEvent::AccountRestricted {
            kind: AccountRestrictionKind::NewChatCap,
            ends_at: Some(1_800_000_000),
        }));
        live.apply_wire_event(WireEvent::QrExpired);
        assert!(live.drain_events().contains(&PortEvent::QrExpired));
        // QR expiry alone never retires the latch: a
        // standing or outstanding pairing code outlives
        // the QR budget and keeps its gate, so the
        // retire runs only when the shell settles.
        live.apply_wire_event(WireEvent::PasskeyRequired { request_options_json: "{}".to_owned() });
        let _ = live.drain_events();
        assert_eq!(live.passkey_stage, Some(PasskeyLatch::AwaitingAssertion));
        live.apply_wire_event(WireEvent::QrExpired);
        assert_eq!(
            live.passkey_stage,
            Some(PasskeyLatch::AwaitingAssertion),
            "expiry keeps the gate until the shell settles"
        );
        live.retire_passkey_gate();
        assert_eq!(live.passkey_stage, None, "the shell settle retires the gate latch");
        let _ = live.drain_events();
        live.apply_wire_event(WireEvent::PasskeyRequired { request_options_json: "{}".to_owned() });
        let _ = live.drain_events();
        assert_eq!(live.passkey_stage, Some(PasskeyLatch::AwaitingAssertion));
        live.apply_wire_event(WireEvent::Error { message: "pairing refused".to_owned() });
        assert_eq!(live.passkey_stage, None, "the pairing failure retires the gate latch");
        assert!(
            live.drain_events().iter().any(|event| matches!(event, PortEvent::PairingFailed(_))),
            "the failure still forwards"
        );
        // Linked: a wire error settles its action and
        // never forwards as a pairing failure.
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        let _ = live.drain_events();
        live.apply_wire_event(WireEvent::Error { message: "rename refused".to_owned() });
        assert!(
            !live.drain_events().iter().any(|event| matches!(event, PortEvent::PairingFailed(_))),
            "a linked error does not unsettle the link"
        );
    }

    #[test]
    fn failed_passkey_confirm_retires_the_latch() {
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::PasskeyConfirmation {
            code: "123456".to_owned(),
            skip_handoff_ux: true,
        });
        let _ = live.drain_events();
        drop(cmd_rx);
        assert!(live.confirm_passkey_link().is_err(), "the dead channel refuses");
        assert_eq!(live.passkey_stage, None, "the latch retires with the failure");
    }

    #[test]
    fn failed_start_answers_connect_with_its_reason() {
        let mut live = LiveBackend::failed_start("could not unlock".to_owned());
        assert_eq!(
            live.connect().unwrap_err().to_string(),
            "could not unlock",
            "the failed-start words stand whole"
        );
        assert!(live.park_session().is_ok(), "nothing spawned, nothing to park");
    }

    #[test]
    fn log_out_dispatches_disconnect_exactly_once() {
        let (mut live, cmd_rx) = manual();
        // Still pairing: nothing to unlink, nothing sent.
        assert!(!live.can_log_out());
        assert!(live.log_out().is_err());
        assert!(cmd_rx.try_recv().is_err(), "refusal sends nothing");
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        let _ = live.drain_events();
        // Session start alone sends nothing: the
        // link-preview handover waits for app-state sync.
        assert!(cmd_rx.try_recv().is_err());
        assert!(live.can_log_out());
        live.log_out().expect("linked log out dispatches");
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::Disconnect)));
        // Latched: a repeat confirm sends nothing again.
        assert!(!live.can_log_out());
        assert!(live.log_out().is_err());
        assert!(cmd_rx.try_recv().is_err(), "exactly one Disconnect");
        // The backend answer settles it as its own port
        // event, apart from a transport drop, and the
        // account stands down.
        live.apply_wire_event(WireEvent::LoggedOut);
        assert_eq!(live.drain_events(), vec![PortEvent::LoggedOut]);
        assert_eq!(live.account(), None);
        assert!(!live.can_log_out());
        // A transport drop keeps the link, so Log out
        // stands offered again after relinking and losing
        // the connection, the egui Lost rule.
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        live.apply_wire_event(WireEvent::ConnectionLost { reason: "down".to_owned() });
        let _ = live.drain_events();
        assert!(live.can_log_out(), "lost but linked can log out");
    }

    #[test]
    fn session_ends_only_after_the_channel_closes_and_drains() {
        let (cmd_tx, _cmd_rx) = channel();
        let (evt_tx, evt_rx) = channel();
        let mut live = LiveBackend::new(BackendChannels { commands: cmd_tx, events: evt_rx });
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        let _ = live.drain_events();
        // LoggedOut alone does not end the session: what
        // the backend reports behind it (a deregistration
        // failure) must still land before the teardown,
        // the egui order.
        evt_tx.send(WireEvent::LoggedOut).unwrap();
        assert_eq!(live.drain_events(), vec![PortEvent::LoggedOut]);
        assert!(!live.session_ended(), "channel still open, run not over");
        evt_tx.send(WireEvent::Error { message: "deregistration failed".to_owned() }).unwrap();
        drop(evt_tx);
        let _ = live.drain_events();
        assert_eq!(live.last_error(), Some("deregistration failed"));
        assert!(live.session_ended(), "closed and drained ends the session");
    }

    #[test]
    fn a_fresh_adapter_carries_none_of_the_ended_account() {
        // The respawn seam: the shell drops the seeded
        // adapter whole and the factory's fresh one starts
        // with an empty mirror, so no chat, contact or
        // profile of the ended account can paint under
        // the next link.
        let (old, _cmd_rx, _chat_id) = seeded();
        assert_eq!(old.snapshot().chats().len(), 1);
        let (fresh, _fresh_rx) = manual();
        let snapshot = fresh.snapshot();
        assert!(snapshot.chats().is_empty());
        assert!(snapshot.settings.own_photo.is_none());
        assert!(!fresh.can_log_out(), "nothing linked yet to log out");
        assert_eq!(fresh.account(), None);
    }

    #[test]
    fn clearing_persisted_account_state_keeps_local_preferences() {
        let dir =
            std::env::temp_dir().join(format!("whatNext-gpui-relink-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(
            &path,
            serde_json::json!({
                "theme": "Light",
                "lock_salt": "salt",
                "lock_hash": "digest",
                "app_lock_enabled": true,
                "my_about_emoji": "wave",
                "my_about_expiry_secs": 3600,
                "update_last_check": 42,
            })
            .to_string(),
        )
        .unwrap();
        clear_persisted_account_state(&path);
        let doc: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(doc.get("lock_salt").is_none());
        assert!(doc.get("lock_hash").is_none());
        assert_eq!(doc["app_lock_enabled"], false);
        assert!(doc.get("my_about_emoji").is_none());
        assert!(doc.get("my_about_expiry_secs").is_none());
        assert_eq!(doc["theme"], "Light", "device preference stands");
        assert_eq!(doc["update_last_check"], 42);
        // A missing document is already clear.
        clear_persisted_account_state(&dir.join("missing.json"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn own_profile_photo_lands_in_settings() {
        let (mut live, _cmd_rx, _chat_id) = seeded();
        live.apply_wire_event(WireEvent::OwnProfile(backend::OwnProfile {
            name: "Me".to_owned(),
            jid: "10000000000@s.whatsapp.net".to_owned(),
            lid: String::new(),
            about: "Hey".to_owned(),
            username: None,
            photo: Some(vec![0xff, 0xd8, 0xff, 9]),
        }));
        assert_eq!(live.settings().own_photo.as_deref(), Some(&[0xff, 0xd8, 0xff, 9][..]));
    }

    #[test]
    fn mention_badge_derives_from_the_unread_tail() {
        // The egui badge rule: only mentions inside the
        // last `unread` incoming rows count, the count
        // waits for the account's own addresses, and a
        // read change re-derives against the new tail.
        let (mut live, _cmd_rx) = manual();
        let mut group = live_chat(GROUP, "Weekend Plans", LiveChatKind::Group, 1_700_000_300);
        group.unread = 2;
        live.apply_wire_event(WireEvent::ChatUpsert(group));
        for (id, timestamp, mentions_me) in
            [("m1", 1_700_000_100, true), ("m2", 1_700_000_200, true), ("m3", 1_700_000_300, false)]
        {
            let mut message =
                LiveMessage::text(id, GROUP, Some("Bimo".to_owned()), "ping", timestamp, false);
            if mentions_me {
                message.mentions = vec!["10000000000@s.whatsapp.net".to_owned()];
            }
            live.apply_wire_event(WireEvent::MessageUpsert(message));
        }
        let badge = |live: &LiveBackend| live.chats(ChatFilter::All, "")[0].mention_count;
        assert_eq!(badge(&live), 0, "own addresses unknown, nothing guessed");
        live.apply_wire_event(WireEvent::OwnProfile(backend::OwnProfile {
            name: "Me".to_owned(),
            jid: "10000000000@s.whatsapp.net".to_owned(),
            lid: String::new(),
            about: String::new(),
            username: None,
            photo: None,
        }));
        assert_eq!(badge(&live), 1, "one mention inside the two-row tail");
        live.apply_wire_event(WireEvent::ChatReadChanged {
            chat_jid: GROUP.to_owned(),
            read: false,
            unread_count: 1,
        });
        assert_eq!(badge(&live), 0, "the one-row tail holds no mention");
        live.apply_wire_event(WireEvent::ChatReadChanged {
            chat_jid: GROUP.to_owned(),
            read: false,
            unread_count: 3,
        });
        assert_eq!(badge(&live), 2, "the wider tail reaches both mentions");
        live.apply_wire_event(WireEvent::ChatReadChanged {
            chat_jid: GROUP.to_owned(),
            read: true,
            unread_count: 0,
        });
        assert_eq!(badge(&live), 0, "a read clears the circle with the count");
    }

    #[test]
    fn chat_and_message_upserts_map_to_snapshots() {
        let (mut live, _cmd_rx) = manual();
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        let mut dm = live_chat(DM, "Sarah Miller", LiveChatKind::Dm, 1_700_000_300);
        dm.unread = 2;
        dm.pinned = true;
        live.apply_wire_event(WireEvent::ChatUpsert(dm));
        let mut group = live_chat(GROUP, "Weekend Plans", LiveChatKind::Group, 1_700_000_200);
        group.unread = 5;
        group.muted = true;
        live.apply_wire_event(WireEvent::ChatUpsert(group));
        // Broadcast rows never become chats.
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            STATUS_BROADCAST_JID,
            "Status",
            LiveChatKind::Broadcast,
            1_700_000_400,
        )));
        live.apply_wire_event(WireEvent::MessageUpsert(LiveMessage::text(
            "m1",
            DM,
            Some("Sarah Miller".to_owned()),
            "hello there",
            1_700_000_300,
            false,
        )));
        let mut photo = LiveMessage::text("m2", DM, None, "", 1_700_000_360, true);
        photo.kind = LiveMessageKind::Media {
            media: MediaKind::Photo,
            caption: "the slice".to_owned(),
            seconds: 0,
            size_bytes: 10,
        };
        photo.delivery = Some(DeliveryState::Read);
        photo.starred = true;
        live.apply_wire_event(WireEvent::MessageUpsert(photo));

        assert!(live.is_connected());
        assert_eq!(live.account(), Some("me"));
        let chats = live.chats(ChatFilter::All, "");
        assert_eq!(chats.len(), 2);
        // Pinned first, then recent.
        assert_eq!(chats[0].name, "Sarah Miller");
        assert_eq!(chats[0].kind, ChatKind::Direct);
        assert_eq!(chats[0].unread_count, 2);
        // Activity follows the newest message (the photo, a minute
        // after the roster row), in local wall-clock minutes.
        assert_eq!(chats[0].last_activity, minutes(1_700_000_360));
        assert_eq!(chats[1].kind, ChatKind::Group);
        // Muted group unread stays out of the badge.
        assert_eq!(live.unread_badge_count(), 2);
        assert_eq!(live.chats(ChatFilter::Groups, "").len(), 1);
        assert_eq!(live.chats(ChatFilter::All, "sarah").len(), 1);
        assert_eq!(live.chats(ChatFilter::All, "hello").len(), 1);

        let messages = live.messages(chats[0].id).unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].sender, Sender::Other("Sarah Miller".to_owned()));
        assert_eq!(messages[0].status, MessageStatus::Delivered);
        assert_eq!(messages[1].kind, MessageKind::Image);
        assert_eq!(messages[1].body, "the slice");
        assert_eq!(messages[1].status, MessageStatus::Read);
        assert!(messages[1].starred);

        let events = live.drain_events();
        assert_eq!(events[0], PortEvent::Connected);
        // The fixture message is stamped long before this
        // connection came up: history, never a popup.
        assert!(events.iter().any(|e| matches!(e, PortEvent::MessageReceived { live: false, .. })));
        assert!(live.drain_events().is_empty());
    }

    #[test]
    fn message_for_unknown_chat_is_kept_under_its_jid() {
        let (mut live, _cmd_rx) = manual();
        live.apply_wire_event(WireEvent::MessageUpsert(LiveMessage::text(
            "m1",
            DM,
            Some("Sarah".to_owned()),
            "first contact",
            1_700_000_300,
            false,
        )));
        let chats = live.chats(ChatFilter::All, "");
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].name, DM);
        // The roster row later names it, same port id.
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            DM,
            "Sarah Miller",
            LiveChatKind::Dm,
            1_700_000_300,
        )));
        let chats = live.chats(ChatFilter::All, "");
        assert_eq!(chats[0].id, live.chats(ChatFilter::All, "")[0].id);
        assert_eq!(chats[0].name, "Sarah Miller");
    }

    #[test]
    fn receipt_log_files_history_and_group_read_caps_the_ticks() {
        let (mut live, _cmd_rx, _chat_id) = seeded();
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            GROUP,
            "Studio",
            LiveChatKind::Group,
            1_700_000_300,
        )));
        live.apply_wire_event(WireEvent::MessageUpsert(LiveMessage::text(
            "g1",
            GROUP,
            None,
            "group note",
            1_700_000_400,
            true,
        )));
        live.names.insert(DM.to_owned(), "Sarah Miller".to_owned());
        // One member's named Read: the log names her,
        // the ticks stop at Delivered.
        live.apply_wire_event(WireEvent::Receipt {
            chat_jid: GROUP.to_owned(),
            message_ids: vec!["g1".to_owned()],
            kind: ReceiptKind::Read,
            at: 1_700_000_500,
            actor: Some(DM.to_owned()),
        });
        let group_id = live
            .chats(ChatFilter::All, "")
            .into_iter()
            .find(|chat| chat.name == "Studio")
            .map(|chat| chat.id)
            .unwrap();
        let message = live.messages(group_id).unwrap().remove(0);
        assert_eq!(message.status, MessageStatus::Delivered);
        let receipts = live.message_receipts(message.id);
        assert_eq!(receipts.len(), 1);
        assert_eq!(receipts[0].kind, ModelReceiptKind::Read);
        assert_eq!(receipts[0].actor.as_deref(), Some("Sarah Miller"));
        // The aggregate actor-less Read settles Read.
        live.apply_wire_event(WireEvent::Receipt {
            chat_jid: GROUP.to_owned(),
            message_ids: vec!["g1".to_owned()],
            kind: ReceiptKind::Read,
            at: 1_700_000_600,
            actor: None,
        });
        let message = live.messages(group_id).unwrap().remove(0);
        assert_eq!(message.status, MessageStatus::Read);
        assert_eq!(live.message_receipts(message.id).len(), 2);
        // An unknown message has no history, honestly.
        assert!(live.message_receipts(MessageId(999_999)).is_empty());
    }

    #[test]
    fn played_receipt_rises_to_read_and_forget_drops_history() {
        let (mut live, _cmd_rx, chat_id) = seeded();
        live.apply_wire_event(WireEvent::MessageUpsert(LiveMessage::text(
            "note",
            DM,
            None,
            "voice note",
            1_700_000_400,
            true,
        )));
        // A DM Played receipt is past read: the ticks
        // rise to Read, never stop at Delivered.
        live.apply_wire_event(WireEvent::Receipt {
            chat_jid: DM.to_owned(),
            message_ids: vec!["note".to_owned()],
            kind: ReceiptKind::Played,
            at: 1_700_000_500,
            actor: Some(DM.to_owned()),
        });
        let message = live
            .messages(chat_id)
            .unwrap()
            .into_iter()
            .find(|message| message.body == "voice note")
            .unwrap();
        assert_eq!(message.status, MessageStatus::Read);
        assert_eq!(live.message_receipts(message.id).len(), 1);
        // The message leaving the mirror forgets its
        // history whole, log and order together.
        live.apply_wire_event(WireEvent::MessageDeletedForMe {
            chat_jid: DM.to_owned(),
            message_id: "note".to_owned(),
        });
        assert!(live.message_receipts(message.id).is_empty());
        assert!(!live.receipt_log_order.contains(&message.id));
        // PlayedSelf rises the same way on a fresh note.
        live.apply_wire_event(WireEvent::MessageUpsert(LiveMessage::text(
            "note2",
            DM,
            None,
            "second note",
            1_700_000_600,
            true,
        )));
        live.apply_wire_event(WireEvent::Receipt {
            chat_jid: DM.to_owned(),
            message_ids: vec!["note2".to_owned()],
            kind: ReceiptKind::PlayedSelf,
            at: 1_700_000_700,
            actor: None,
        });
        let message = live
            .messages(chat_id)
            .unwrap()
            .into_iter()
            .find(|message| message.body == "second note")
            .unwrap();
        assert_eq!(message.status, MessageStatus::Read);
        // Clearing the chat forgets what it removes.
        live.apply_wire_event(WireEvent::ChatCleared {
            chat_jid: DM.to_owned(),
            delete_starred: true,
            last_message_timestamp: None,
        });
        assert!(live.message_receipts(message.id).is_empty());
        assert!(!live.receipt_log_order.contains(&message.id));
    }

    #[test]
    fn channel_revoke_forgets_an_orphan_receipt_history() {
        // A receipt files before its post ever upserts:
        // the log holds a history with no mirror message
        // beside it. The revoke forgets it without
        // condition, the delete-for-me rule, so a later
        // post reusing the wire id inherits nothing.
        let (mut live, _cmd_rx) = manual();
        live.apply_wire_event(WireEvent::Receipt {
            chat_jid: CHANNEL.to_owned(),
            message_ids: vec!["orphan-post".to_owned()],
            kind: ReceiptKind::Read,
            at: 1_700_000_500,
            actor: None,
        });
        let id = live.ids().message(CHANNEL, "orphan-post");
        assert_eq!(live.message_receipts(id).len(), 1);
        assert!(live.receipt_log_order.contains(&id));
        live.apply_wire_event(WireEvent::ChannelUpdateRevoked {
            jid: CHANNEL.to_owned(),
            message_id: "orphan-post".to_owned(),
        });
        assert!(live.message_receipts(id).is_empty());
        assert!(!live.receipt_log_order.contains(&id));
    }

    #[test]
    fn receipts_reactions_and_message_edits_apply() {
        let (mut live, _cmd_rx, chat_id) = seeded();
        live.apply_wire_event(WireEvent::MessageUpsert(LiveMessage::text(
            "mine",
            DM,
            None,
            "on my way",
            1_700_000_400,
            true,
        )));
        live.apply_wire_event(WireEvent::Receipt {
            chat_jid: DM.to_owned(),
            message_ids: vec!["mine".to_owned()],
            kind: ReceiptKind::Read,
            at: 1_700_000_500,
            actor: None,
        });
        // A stale receipt never moves a message backwards.
        live.apply_wire_event(WireEvent::Receipt {
            chat_jid: DM.to_owned(),
            message_ids: vec!["mine".to_owned()],
            kind: ReceiptKind::Sent,
            at: 1_700_000_600,
            actor: None,
        });
        live.apply_wire_event(WireEvent::ReactionUpdate {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            actor: DM.to_owned(),
            emoji: "❤".to_owned(),
        });
        live.apply_wire_event(WireEvent::StarChanged {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            starred: true,
        });
        live.apply_wire_event(WireEvent::MessageEdited {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            new_body: "edited body".to_owned(),
        });
        let messages = live.messages(chat_id).unwrap();
        assert_eq!(messages[0].body, "edited body");
        assert_eq!(messages[0].reactions, vec![("❤".to_owned(), 1)]);
        assert_eq!(messages[0].my_reaction, None);
        assert!(messages[0].starred);
        assert_eq!(messages[1].status, MessageStatus::Read);

        live.apply_wire_event(WireEvent::PresenceReceived {
            chat_jid: DM.to_owned(),
            online: true,
            last_seen: None,
        });
        assert_eq!(live.chat(chat_id).unwrap().subtitle, "online");
        live.apply_wire_event(WireEvent::TypingReceived { chat_jid: DM.to_owned(), typing: true });
        assert!(live.chat(chat_id).unwrap().typing);
        assert_eq!(live.chat(chat_id).unwrap().subtitle, "online");
        live.apply_wire_event(WireEvent::TypingReceived { chat_jid: DM.to_owned(), typing: false });
        assert!(!live.chat(chat_id).unwrap().typing);
        assert_eq!(live.chat(chat_id).unwrap().subtitle, "online");

        live.apply_wire_event(WireEvent::FavoritesSync { chat_jids: vec![DM.to_owned()] });
        assert!(live.chat(chat_id).unwrap().favorite);
        live.apply_wire_event(WireEvent::MessageDeletedForMe {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
        });
        assert_eq!(live.messages(chat_id).unwrap().len(), 1);
    }

    #[test]
    fn star_and_reaction_writes_send_exact_wire_commands() {
        let (mut live, cmd_rx, chat_id) = seeded();
        let message_id = live.messages(chat_id).unwrap()[0].id;

        live.set_message_starred(message_id, true).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::StarMessage { chat_jid, message_id, sender_jid, from_me, star }) => {
                assert_eq!(chat_jid, DM);
                assert_eq!(message_id, "m1");
                // Direct chat: no participant named, the egui rule.
                assert_eq!(sender_jid, None);
                assert!(!from_me);
                assert!(star);
            }
            other => panic!("expected StarMessage, got {other:?}"),
        }
        assert!(live.messages(chat_id).unwrap()[0].starred);
        assert_eq!(
            live.drain_events(),
            vec![PortEvent::MessageStarChanged { chat_id, message_id, starred: true }]
        );
        // Same value again: no command, no event.
        live.set_message_starred(message_id, true).unwrap();
        assert!(cmd_rx.try_recv().is_err());
        assert!(live.drain_events().is_empty());

        live.set_message_reaction(message_id, Some("\u{2764}")).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::React { chat_jid, message_id, sender_jid, from_me, emoji }) => {
                assert_eq!(chat_jid, DM);
                assert_eq!(message_id, "m1");
                assert_eq!(sender_jid, None);
                assert!(!from_me);
                assert_eq!(emoji, "\u{2764}");
            }
            other => panic!("expected React, got {other:?}"),
        }
        assert_eq!(live.messages(chat_id).unwrap()[0].my_reaction.as_deref(), Some("\u{2764}"));
        live.drain_events();

        // A failed reaction rolls back to the confirmed
        // value (none) and surfaces the wire's words.
        live.apply_wire_event(WireEvent::ReactionFailed {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            message: "reaction refused".to_owned(),
        });
        assert_eq!(live.messages(chat_id).unwrap()[0].my_reaction, None);
        assert!(live.messages(chat_id).unwrap()[0].reactions.is_empty());
        assert_eq!(live.last_error(), Some("reaction refused"));
        assert_eq!(
            live.drain_events(),
            vec![
                PortEvent::MessageReactionChanged { chat_id, message_id, reaction: None },
                PortEvent::ActionFailed("reaction refused".to_owned()),
            ]
        );

        // Clearing sends the empty emoji, the wire's removal.
        live.set_message_reaction(message_id, Some("\u{1f44d}")).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::React { .. })));
        live.apply_wire_event(WireEvent::ReactionUpdate {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            actor: DM.to_owned(),
            emoji: "\u{1f44d}".to_owned(),
        });
        live.set_message_reaction(message_id, None).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::React { emoji, .. }) => assert_eq!(emoji, ""),
            other => panic!("expected React clear, got {other:?}"),
        }
        assert_eq!(
            live.set_message_starred(MessageId(99), true),
            Err(BackendError::UnknownMessage(MessageId(99)))
        );
        assert!(cmd_rx.try_recv().is_err());
    }

    #[test]
    fn reply_send_dispatches_the_exact_quoted_ref() {
        let (mut live, cmd_rx, chat_id) = seeded();
        let target = live.messages(chat_id).unwrap()[0].id;
        let sent = live.send_message(chat_id, "thanks", Some(target), &[]).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::SendText { chat_jid, body, quoted, .. }) => {
                assert_eq!(chat_jid, DM);
                assert_eq!(body, "thanks");
                let quoted = quoted.expect("the quote rides the wire");
                assert_eq!(quoted.message_id, "m1");
                assert_eq!(quoted.excerpt, "Sure, I will send the notes");
                assert_eq!(quoted.remote_jid, None);
            }
            other => panic!("expected quoted SendText, got {other:?}"),
        }
        let echo = live.messages(chat_id).unwrap().into_iter().find(|m| m.id == sent).unwrap();
        assert_eq!(echo.reply_to, Some(target));
        assert_eq!(echo.quoted_sender.as_deref(), Some("Sarah Miller"));
        assert_eq!(echo.quoted_body.as_deref(), Some("Sure, I will send the notes"));
        // A target that left the chat refuses the send
        // whole: nothing dispatches, no echo files.
        assert_eq!(
            live.send_message(chat_id, "gone", Some(MessageId(99)), &[]),
            Err(BackendError::UnknownMessage(MessageId(99)))
        );
        assert!(cmd_rx.try_recv().is_err());
    }

    #[test]
    fn pin_revoke_and_delete_for_me_settle_and_roll_back() {
        let (mut live, cmd_rx, chat_id) = seeded();
        let message_id = live.messages(chat_id).unwrap()[0].id;
        live.set_message_pinned(message_id, true, PinDuration::Days7).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::PinMessage { chat_jid, message_id, pin, duration, .. }) => {
                assert_eq!(chat_jid, DM);
                assert_eq!(message_id, "m1");
                assert!(pin);
                assert_eq!(duration, WirePinDuration::Days7);
            }
            other => panic!("expected PinMessage, got {other:?}"),
        }
        assert!(live.messages(chat_id).unwrap()[0].pinned);
        live.apply_wire_event(WireEvent::PinFailed {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            message: "pin refused".to_owned(),
        });
        assert!(!live.messages(chat_id).unwrap()[0].pinned, "PinFailed rolls back");
        assert!(live.drain_events().contains(&PortEvent::ActionFailed("pin refused".to_owned())));

        // Revoke tombstones optimistically; the failure
        // restores the message whole.
        live.delete_message_for_everyone(message_id).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::RevokeMessage { ref message_id, from_me: false, .. })
                if message_id == "m1"
        ));
        let tombstone = &live.messages(chat_id).unwrap()[0];
        assert!(tombstone.deleted && tombstone.body.is_empty());
        live.apply_wire_event(WireEvent::RevokeMessageFailed {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            message: "revoke refused".to_owned(),
        });
        let restored = &live.messages(chat_id).unwrap()[0];
        assert!(!restored.deleted);
        assert_eq!(restored.body, "Sure, I will send the notes");

        // Delete for me removes at once; its failure
        // files the message back.
        live.delete_message(message_id).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::DeleteMessageForMe { ref message_id, delete_media: true, .. })
                if message_id == "m1"
        ));
        assert!(live.messages(chat_id).unwrap().is_empty());
        live.apply_wire_event(WireEvent::DeleteForMeFailed {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            message: "delete refused".to_owned(),
        });
        assert_eq!(live.messages(chat_id).unwrap().len(), 1, "failure restores the message");
    }

    #[test]
    fn actor_reactions_tally_without_double_counting() {
        let (mut live, _cmd_rx, chat_id) = seeded();
        let react = |actor: &str, emoji: &str| WireEvent::ReactionUpdate {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            actor: actor.to_owned(),
            emoji: emoji.to_owned(),
        };
        live.apply_wire_event(react(DM, "\u{1f44d}"));
        live.apply_wire_event(react("other@s.whatsapp.net", "\u{1f44d}"));
        assert_eq!(live.messages(chat_id).unwrap()[0].reactions, vec![("\u{1f44d}".to_owned(), 2)]);
        // The same actor moving their reaction moves the
        // count; clearing removes it.
        live.apply_wire_event(react(DM, "\u{2764}\u{fe0f}"));
        assert_eq!(
            live.messages(chat_id).unwrap()[0].reactions,
            vec![("\u{1f44d}".to_owned(), 1), ("\u{2764}\u{fe0f}".to_owned(), 1)]
        );
        live.apply_wire_event(react(DM, ""));
        assert_eq!(live.messages(chat_id).unwrap()[0].reactions, vec![("\u{1f44d}".to_owned(), 1)]);
        // My own reaction from another device joins the
        // tally as mine.
        live.apply_wire_event(react("Me", "\u{1f602}"));
        let message = &live.messages(chat_id).unwrap()[0];
        assert_eq!(message.my_reaction.as_deref(), Some("\u{1f602}"));
        assert_eq!(
            message.reactions,
            vec![("\u{1f44d}".to_owned(), 1), ("\u{1f602}".to_owned(), 1)]
        );
    }

    #[test]
    fn reaction_rollback_survives_concurrent_actor_events() {
        let (mut live, _cmd_rx, chat_id) = seeded();
        let message_id = live.messages(chat_id).unwrap()[0].id;
        // My write goes pending; a peer reaction lands
        // before my failure answers. The peer event must
        // not drop my snapshot, and my rollback must not
        // drop the peer count.
        live.set_message_reaction(message_id, Some("\u{2764}")).unwrap();
        live.apply_wire_event(WireEvent::ReactionUpdate {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            actor: "other@s.whatsapp.net".to_owned(),
            emoji: "\u{1f44d}".to_owned(),
        });
        live.apply_wire_event(WireEvent::ReactionFailed {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            message: "refused".to_owned(),
        });
        let message = &live.messages(chat_id).unwrap()[0];
        assert_eq!(message.my_reaction, None);
        assert_eq!(message.reactions, vec![("\u{1f44d}".to_owned(), 1)]);

        // Two writes queue before either settles: each
        // failure rolls back to its own confirmed value,
        // in dispatch order.
        live.set_message_reaction(message_id, Some("\u{2764}")).unwrap();
        live.set_message_reaction(message_id, Some("\u{1f602}")).unwrap();
        live.apply_wire_event(WireEvent::ReactionFailed {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            message: "first refused".to_owned(),
        });
        // The newer optimistic standing is not clobbered.
        assert_eq!(live.messages(chat_id).unwrap()[0].my_reaction.as_deref(), Some("\u{1f602}"));
        live.apply_wire_event(WireEvent::ReactionFailed {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            message: "second refused".to_owned(),
        });
        let message = &live.messages(chat_id).unwrap()[0];
        assert_eq!(message.my_reaction, None, "the chain restores the first confirmed value");
        assert_eq!(message.reactions, vec![("\u{1f44d}".to_owned(), 1)]);
    }

    #[test]
    fn revoke_and_delete_rollbacks_restore_fields_and_meta_whole() {
        let (mut live, _cmd_rx, chat_id) = seeded();
        let message_id = live.messages(chat_id).unwrap()[0].id;
        // Star and a peer reaction land while my revoke
        // is pending; the failure restores the cleared
        // fields and keeps both.
        live.delete_message_for_everyone(message_id).unwrap();
        live.apply_wire_event(WireEvent::StarChanged {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            starred: true,
        });
        live.apply_wire_event(WireEvent::ReactionUpdate {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            actor: "other@s.whatsapp.net".to_owned(),
            emoji: "\u{1f44d}".to_owned(),
        });
        live.apply_wire_event(WireEvent::RevokeMessageFailed {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            message: "refused".to_owned(),
        });
        let message = &live.messages(chat_id).unwrap()[0];
        assert!(!message.deleted);
        assert_eq!(message.body, "Sure, I will send the notes");
        assert!(message.starred, "concurrent star survives revoke rollback");
        assert_eq!(message.reactions, vec![("\u{1f44d}".to_owned(), 1)]);

        // Delete-for-me failure files message and meta
        // back whole: server ID, views and the per-actor
        // map included.
        let key = (DM.to_owned(), "m1".to_owned());
        if let Some(meta) = live.message_meta.get_mut(&key) {
            meta.server_id = Some(42);
            meta.views = Some(7);
        }
        live.delete_message(message_id).unwrap();
        assert!(live.messages(chat_id).unwrap().is_empty());
        live.apply_wire_event(WireEvent::DeleteForMeFailed {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            message: "refused".to_owned(),
        });
        assert_eq!(live.messages(chat_id).unwrap().len(), 1);
        let meta = live.message_meta.get(&key).expect("meta restored");
        assert_eq!(meta.server_id, Some(42));
        assert_eq!(meta.views, Some(7));
        assert_eq!(
            meta.reaction_actors.get("other@s.whatsapp.net").map(String::as_str),
            Some("\u{1f44d}")
        );
    }

    #[test]
    fn channel_reaction_routes_by_server_id_without_a_second_snapshot() {
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            CHANNEL,
            "whatNext Updates",
            LiveChatKind::Channel,
            1_700_000_300,
        )));
        let mut post =
            LiveMessage::text("p1", CHANNEL, None, "release notes", 1_700_000_300, false);
        post.server_id = Some(101);
        live.apply_wire_event(WireEvent::MessageUpsert(post));
        // The channel stands in the roster, never the
        // chat list, so its id resolves by JID.
        assert!(live.chats(ChatFilter::All, "").is_empty());
        let chat_id = live.chat_id_for_jid(CHANNEL).expect("channel roster row");
        let message_id = live.messages(chat_id).unwrap()[0].id;
        live.drain_events();
        live.set_message_reaction(message_id, Some("\u{2764}")).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::ReactToChannelUpdate { jid, server_id, emoji }) => {
                assert_eq!(jid, CHANNEL);
                assert_eq!(server_id, 101);
                assert_eq!(emoji, "\u{2764}");
            }
            other => panic!("expected ReactToChannelUpdate, got {other:?}"),
        }
        // No msgmenu pending snapshot for channel posts:
        // settlement is the channel lane's alone.
        assert!(live.pending_reactions.is_empty());
        assert_eq!(live.pending_channel_reactions.len(), 1);
        assert_eq!(live.messages(chat_id).unwrap()[0].my_reaction.as_deref(), Some("\u{2764}"));
        // The message route delegates to the same channel
        // route instead of queueing its own snapshot.
        live.set_message_reaction(message_id, None).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::ReactToChannelUpdate { server_id: 101, ref emoji, .. }) if emoji.is_empty()
        ));
        assert!(live.pending_reactions.is_empty());
    }

    #[test]
    fn tombstone_refuses_reaction_pin_and_second_revoke() {
        let (mut live, cmd_rx, chat_id) = seeded();
        let message_id = live.messages(chat_id).unwrap()[0].id;
        live.apply_wire_event(WireEvent::MessageRevoked {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
        });
        assert!(live.set_message_reaction(message_id, Some("\u{2764}")).is_err());
        assert!(live.set_message_pinned(message_id, true, PinDuration::Days7).is_err());
        assert!(live.delete_message_for_everyone(message_id).is_err());
        assert!(cmd_rx.try_recv().is_err(), "nothing dispatched for a tombstone");
    }

    #[test]
    fn quote_excerpt_drops_when_the_loaded_original_is_deleted() {
        let (mut live, _cmd_rx, chat_id) = seeded();
        live.apply_wire_event(WireEvent::MessageRevoked {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
        });
        let mut reply = LiveMessage::text(
            "m2",
            DM,
            Some("Sarah Miller".to_owned()),
            "agreed",
            1_700_000_400,
            false,
        );
        reply.quoted_id = Some("m1".to_owned());
        reply.quoted_body = Some("Sure, I will send the notes".to_owned());
        live.apply_wire_event(WireEvent::MessageUpsert(reply));
        let messages = live.messages(chat_id).unwrap();
        let reply = messages.iter().find(|message| message.body == "agreed").unwrap();
        assert_eq!(reply.quoted_body, None, "deleted original states no excerpt");
    }

    #[test]
    fn group_star_and_reaction_name_the_author() {
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            GROUP,
            "Studio",
            LiveChatKind::Group,
            1_700_000_300,
        )));
        let mut group_message = LiveMessage::text(
            "g1",
            GROUP,
            Some("Sarah Miller".to_owned()),
            "group note",
            1_700_000_300,
            false,
        );
        group_message.sender_jid = Some(DM.to_owned());
        live.apply_wire_event(WireEvent::MessageUpsert(group_message));
        let chat_id = live.chats(ChatFilter::All, "")[0].id;
        let message_id = live.messages(chat_id).unwrap()[0].id;
        live.drain_events();

        live.set_message_starred(message_id, true).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::StarMessage { chat_jid, sender_jid, from_me, star, .. }) => {
                assert_eq!(chat_jid, GROUP);
                assert_eq!(sender_jid.as_deref(), Some(DM));
                assert!(!from_me);
                assert!(star);
            }
            other => panic!("expected group StarMessage, got {other:?}"),
        }
        // A failed star rolls back to unstarred.
        live.apply_wire_event(WireEvent::StarFailed {
            chat_jid: GROUP.to_owned(),
            message_id: "g1".to_owned(),
            message: "star refused".to_owned(),
        });
        assert!(!live.messages(chat_id).unwrap()[0].starred);
        assert_eq!(live.last_error(), Some("star refused"));
    }

    #[test]
    fn timed_mute_sends_mute_until_and_rolls_back() {
        let (mut live, cmd_rx, chat_id) = seeded();
        live.mute_chat_for(chat_id, crate::rowmenu::MuteChoice::Hours8).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::ChatAction { chat_jid, action: ChatAction::MuteUntil(until_ms) }) => {
                assert_eq!(chat_jid, DM);
                let now_ms = now_unix_seconds() * 1000;
                assert!(
                    until_ms > now_ms + 7 * 3_600_000 && until_ms <= now_ms + 8 * 3_600_000,
                    "the wire end is eight hours out: {until_ms} against {now_ms}"
                );
            }
            other => panic!("expected MuteUntil, got {other:?}"),
        }
        assert!(live.chat(chat_id).unwrap().muted);
        // A refused timed mute restores the standing flag.
        live.apply_wire_event(WireEvent::ChatActionFailed {
            chat_jid: DM.to_owned(),
            action: ChatAction::MuteUntil(0),
            message: "mute refused".to_owned(),
        });
        assert!(!live.chat(chat_id).unwrap().muted);
        assert_eq!(live.chats[DM].mute_until, 0, "the refused end clears with the flag");
        // A refused unmute restores the timed mute whole:
        // flag and end together, the egui snapshot rule.
        live.mute_chat_for(chat_id, crate::rowmenu::MuteChoice::Hours8).unwrap();
        let _ = cmd_rx.try_recv();
        let end = live.chats[DM].mute_until;
        assert!(end > now_unix_seconds());
        live.apply_wire_event(WireEvent::MuteChanged {
            chat_jid: DM.to_owned(),
            muted: true,
            mute_until: end,
        });
        live.set_muted(chat_id, false).unwrap();
        let _ = cmd_rx.try_recv();
        live.apply_wire_event(WireEvent::ChatActionFailed {
            chat_jid: DM.to_owned(),
            action: ChatAction::Unmute,
            message: "unmute refused".to_owned(),
        });
        assert!(live.chat(chat_id).unwrap().muted);
        assert_eq!(live.chats[DM].mute_until, end, "the timed end survives the refusal");
        live.set_muted(chat_id, false).unwrap();
        let _ = cmd_rx.try_recv();
        // A timed mute whose end passed lifts on the poll,
        // with no wire event and nothing sent.
        live.mute_chat_for(chat_id, crate::rowmenu::MuteChoice::Hours8).unwrap();
        let _ = cmd_rx.try_recv();
        live.chats.get_mut(DM).unwrap().mute_until = now_unix_seconds() - 1;
        live.poll();
        assert!(!live.chat(chat_id).unwrap().muted, "the lapsed mute lifts locally");
        assert!(cmd_rx.try_recv().is_err(), "the lift sends nothing");
        // Always rides the indefinite action.
        live.mute_chat_for(chat_id, crate::rowmenu::MuteChoice::Always).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::ChatAction { action: ChatAction::Mute, .. })
        ));
        assert!(live.chat(chat_id).unwrap().muted);
    }

    #[test]
    fn roster_upsert_protects_the_known_mute_pair() {
        let now = 1_000_000;
        let end = now + 28_800;
        // An arrival upsert reporting unmuted with no end
        // keeps the timed mute whole.
        assert_eq!(LiveBackend::protect_mute((false, 0), Some((true, end)), now), (true, end));
        // One reporting muted with no end keeps the end,
        // never turning the timed mute indefinite.
        assert_eq!(LiveBackend::protect_mute((true, 0), Some((true, end)), now), (true, end));
        // A spent timed mute carries as unmuted.
        assert_eq!(LiveBackend::protect_mute((false, 0), Some((true, now - 1)), now), (false, 0));
        // An indefinite known mute survives; a fresh chat
        // takes the report as it stands.
        assert_eq!(LiveBackend::protect_mute((false, 0), Some((true, 0)), now), (true, 0));
        assert_eq!(LiveBackend::protect_mute((false, 0), None, now), (false, 0));
        assert_eq!(LiveBackend::protect_mute((true, end), None, now), (true, end));
    }

    #[test]
    fn drafts_park_in_the_adapter_without_wire_commands() {
        let (mut live, cmd_rx, chat_id) = seeded();
        assert_eq!(live.draft(chat_id).unwrap(), "");
        live.set_draft(chat_id, "typed but unsent").unwrap();
        // Drafts are local state: nothing leaves on the wire.
        assert!(cmd_rx.try_recv().is_err());
        assert_eq!(
            live.drain_events(),
            vec![PortEvent::DraftChanged { chat_id, draft: "typed but unsent".to_owned() }]
        );
        assert_eq!(live.draft(chat_id).unwrap(), "typed but unsent");
        // The snapshot paints the native draft preview.
        let snapshot = live.snapshot();
        assert_eq!(snapshot.draft_preview(chat_id), Some("typed but unsent"));
        // Same value again: no event.
        live.set_draft(chat_id, "typed but unsent").unwrap();
        assert!(live.drain_events().is_empty());
        // Sending clears the parked draft.
        live.send_message(chat_id, "typed but unsent", None, &[]).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::SendText { .. })));
        assert_eq!(live.draft(chat_id).unwrap(), "");
        assert!(live
            .drain_events()
            .contains(&PortEvent::DraftChanged { chat_id, draft: String::new() }));
        assert_eq!(live.draft(ChatId(99)), Err(BackendError::UnknownChat(ChatId(99))));
        assert_eq!(live.set_draft(ChatId(99), "ghost"), Err(BackendError::UnknownChat(ChatId(99))));
    }

    #[test]
    fn drafts_persist_across_restart_through_the_settings_document() {
        // The document key is the egui chat id itself, so
        // a document either shell wrote reads whole in
        // the other.
        assert_eq!(draft_document_key(DM), 1_850_788_331_805_432_543);
        let dir =
            std::env::temp_dir().join(format!("whatnext-gpui-drafts-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("doc");
        let dm_key = draft_document_key(DM).to_string();
        let group_key = draft_document_key(GROUP).to_string();
        std::fs::write(
            &path,
            format!(
                "{{\"theme\":\"Light\",\"future_key\":7,\"drafts\":{{\"{dm_key}\":\"restored words\",\"{group_key}\":\"group words\",\"42\":\"   \",\"ghost\":\"boo\"}},\"draft_comment_targets\":{{\"{dm_key}\":[7,\"Sarah\",\"excerpt\"]}}}}"
            ),
        )
        .unwrap();
        let read_doc = |path: &std::path::Path| -> serde_json::Value {
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
        };

        // A fresh adapter over the document restores the
        // draft the moment the roster names its chat, and
        // the snapshot previews it before any open.
        let (live, _cmd_rx) = manual();
        let mut live = live.with_settings_file(path.clone());
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            DM,
            "Sarah Miller",
            LiveChatKind::Dm,
            1_700_000_300,
        )));
        let chat_id = live.chats(ChatFilter::All, "")[0].id;
        live.drain_events();
        assert_eq!(live.draft(chat_id).unwrap(), "restored words");
        assert_eq!(live.snapshot().draft_preview(chat_id), Some("restored words"));
        assert_eq!(live.drafts().get(&chat_id).map(String::as_str), Some("restored words"));

        // Typing rewrites the document: the edited draft
        // stands under its egui key, the group draft
        // whose chat has not loaded yet stands untouched,
        // the whitespace and malformed entries the load
        // skipped are gone, and every other key survives
        // the merge, comment targets included.
        live.set_draft(chat_id, "edited words").unwrap();
        let doc = read_doc(&path);
        assert_eq!(doc["drafts"][&dm_key], "edited words");
        assert_eq!(doc["drafts"][&group_key], "group words");
        assert!(doc["drafts"].get("42").is_none());
        assert!(doc["drafts"].get("ghost").is_none());
        assert_eq!(doc["draft_comment_targets"][&dm_key][1], "Sarah");
        assert_eq!(doc["theme"], "Light");
        assert_eq!(doc["future_key"], 7);

        // The restart round trip: a fresh adapter reads
        // both drafts back as their chats are named.
        let (fresh, _fresh_rx) = manual();
        let mut fresh = fresh.with_settings_file(path.clone());
        fresh.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            GROUP,
            "General",
            LiveChatKind::Group,
            1_700_000_200,
        )));
        fresh.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            DM,
            "Sarah Miller",
            LiveChatKind::Dm,
            1_700_000_300,
        )));
        let rows = fresh.chats(ChatFilter::All, "");
        let group_id = rows.iter().find(|chat| chat.name == "General").unwrap().id;
        let dm_id = rows.iter().find(|chat| chat.name == "Sarah Miller").unwrap().id;
        assert_eq!(fresh.draft(group_id).unwrap(), "group words");
        assert_eq!(fresh.draft(dm_id).unwrap(), "edited words");

        // A whitespace-only draft persists nothing, the
        // egui writer rule.
        fresh.set_draft(dm_id, "   ").unwrap();
        let doc = read_doc(&path);
        assert!(doc["drafts"].get(&dm_key).is_none());
        assert_eq!(doc["drafts"][&group_key], "group words");

        // Sending clears the persisted draft with the
        // send, and deleting the chat takes its draft
        // out of the document with it.
        fresh.set_draft(dm_id, "send me").unwrap();
        assert_eq!(read_doc(&path)["drafts"][&dm_key], "send me");
        fresh.send_message(dm_id, "send me", None, &[]).unwrap();
        assert!(read_doc(&path)["drafts"].get(&dm_key).is_none());
        fresh.apply_wire_event(WireEvent::ChatDeleted { chat_jid: GROUP.to_owned() });
        assert_eq!(read_doc(&path)["drafts"], serde_json::json!({}));

        // The relink teardown clears the ended account's
        // drafts and comment targets and keeps the
        // device preferences standing.
        std::fs::write(
            &path,
            format!(
                "{{\"theme\":\"Light\",\"drafts\":{{\"{dm_key}\":\"unsent\"}},\"draft_comment_targets\":{{\"{dm_key}\":[7,\"Sarah\",\"excerpt\"]}}}}"
            ),
        )
        .unwrap();
        clear_persisted_account_state(&path);
        let doc = read_doc(&path);
        assert!(doc.get("drafts").is_none());
        assert!(doc.get("draft_comment_targets").is_none());
        assert_eq!(doc["theme"], "Light");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn chat_mutations_send_exact_wire_commands() {
        let (mut live, cmd_rx, chat_id) = seeded();

        live.set_archived(chat_id, true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::ChatAction { ref chat_jid, action: ChatAction::Archive })
                if chat_jid == DM
        ));
        assert!(live.chat(chat_id).unwrap().archived);
        assert_eq!(live.archived_count(), 1);
        // Same value again: no command, no event.
        live.drain_events();
        live.set_archived(chat_id, true).unwrap();
        assert!(cmd_rx.try_recv().is_err());
        assert!(live.drain_events().is_empty());

        live.set_muted(chat_id, true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::ChatAction { action: ChatAction::Mute, .. })
        ));
        live.set_pinned(chat_id, true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::ChatAction { action: ChatAction::Pin, .. })
        ));
        live.set_favorite(chat_id, true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::ChatAction { action: ChatAction::Favorite, .. })
        ));
        live.set_locked(chat_id, true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::ChatAction { action: ChatAction::Lock, .. })
        ));
        assert!(live.chat(chat_id).unwrap().locked);
        assert!(
            live.chats(ChatFilter::All, "").iter().all(|chat| chat.id != chat_id),
            "a locked chat leaves the ordinary list"
        );
        // The confirming report from another device
        // adopts the same flag.
        live.apply_wire_event(WireEvent::LockChanged { chat_jid: DM.to_owned(), locked: false });
        assert!(!live.chat(chat_id).unwrap().locked);

        live.mark_read(chat_id).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::MarkChatRead { .. })));
        match cmd_rx.try_recv() {
            Ok(WireCommand::MarkAsRead { chat_jid, message_ids, .. }) => {
                assert_eq!(chat_jid, DM);
                assert_eq!(message_ids, vec!["m1".to_owned()]);
            }
            other => panic!("expected MarkAsRead, got {other:?}"),
        }
        assert_eq!(live.chat(chat_id).unwrap().unread_count, 0);
        assert_eq!(live.messages(chat_id).unwrap()[0].status, MessageStatus::Read);

        live.mark_unread(chat_id).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::MarkChatUnread { .. })));
        assert_eq!(live.chat(chat_id).unwrap().unread_count, 1);

        assert_eq!(live.set_muted(ChatId(99), true), Err(BackendError::UnknownChat(ChatId(99))));
        assert!(cmd_rx.try_recv().is_err());
    }

    #[test]
    fn pin_limit_is_enforced_before_the_wire() {
        let (mut live, cmd_rx) = manual();
        for index in 0..4 {
            let jid = format!("1000000000{index}@s.whatsapp.net");
            live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
                &jid,
                &format!("Chat {index}"),
                LiveChatKind::Dm,
                1_700_000_000 + index,
            )));
        }
        let ids: Vec<ChatId> = live.chats(ChatFilter::All, "").iter().map(|chat| chat.id).collect();
        for id in &ids[..3] {
            live.set_pinned(*id, true).unwrap();
        }
        assert_eq!(live.set_pinned(ids[3], true), Err(BackendError::PinLimitReached));
        // Three pin commands left, the refused fourth did not.
        let mut commands = 0;
        while cmd_rx.try_recv().is_ok() {
            commands += 1;
        }
        assert_eq!(commands, 3);
    }

    #[test]
    fn send_and_delete_translate_with_minted_ids() {
        let (mut live, cmd_rx, chat_id) = seeded();
        assert_eq!(live.send_message(chat_id, "   ", None, &[]), Err(BackendError::EmptyMessage));
        assert!(cmd_rx.try_recv().is_err());

        let id = live.send_message(chat_id, "  hello wire  ", None, &[]).unwrap();
        let wire_id = match cmd_rx.try_recv() {
            Ok(WireCommand::SendText { chat_jid, send_id, body, .. }) => {
                assert_eq!(chat_jid, DM);
                assert_eq!(body, "hello wire");
                send_id.expect("adapter mints the send id")
            }
            other => panic!("expected SendText, got {other:?}"),
        };
        assert_eq!(wire_id.len(), 22);
        let messages = live.messages(chat_id).unwrap();
        let sent = messages.iter().find(|message| message.id == id).unwrap();
        assert_eq!(sent.body, "hello wire");
        assert_eq!(sent.sender, Sender::Me);
        assert_eq!(live.chat(chat_id).unwrap().unread_count, 0);

        // The wire echo upserts under the same id, no duplicate.
        live.apply_wire_event(WireEvent::MessageUpsert(LiveMessage::text(
            wire_id,
            DM,
            None,
            "hello wire",
            1_700_000_700,
            true,
        )));
        assert_eq!(
            live.messages(chat_id).unwrap().iter().filter(|m| m.body == "hello wire").count(),
            1
        );

        live.delete_message(id).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::DeleteMessageForMe { ref chat_jid, from_me: true, .. })
                if chat_jid == DM
        ));
        assert!(live.messages(chat_id).unwrap().iter().all(|m| m.id != id));
        assert_eq!(live.delete_message(id), Err(BackendError::UnknownMessage(id)));
    }

    #[test]
    fn send_carries_mentions_to_the_wire_and_the_echo() {
        // A picked mention rides SendText as its wire
        // address and the echo paints it resolved at
        // once, never the raw number until the wire echo.
        let (mut live, cmd_rx, chat_id) = seeded();
        let mentions = vec!["628111111111@s.whatsapp.net".to_owned()];
        let id = live.send_message(chat_id, "hi @628111111111", None, &mentions).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::SendText { mentions: sent, body, .. }) => {
                assert_eq!(sent, mentions);
                assert_eq!(body, "hi @628111111111");
            }
            other => panic!("expected SendText, got {other:?}"),
        }
        let echo = live.messages(chat_id).unwrap().into_iter().find(|m| m.id == id).unwrap();
        assert_eq!(echo.display_body.as_deref(), Some("hi @+628111111111"));
        assert_eq!(echo.mention_spans.len(), 1);
        assert_eq!(echo.mention_spans[0].text, "@+628111111111");
    }

    #[test]
    fn channel_and_broadcast_kinds_map_whole() {
        let (mut live, _cmd_rx) = manual();
        let mut channel =
            live_chat(CHANNEL, "whatNext Updates", LiveChatKind::Channel, 1_700_000_300);
        channel.unread = 3;
        live.apply_wire_event(WireEvent::ChatUpsert(channel));
        let mut broadcast = live_chat(
            "1234567890@broadcast",
            "Family list",
            LiveChatKind::Broadcast,
            1_700_000_400,
        );
        broadcast.unread = 1;
        live.apply_wire_event(WireEvent::ChatUpsert(broadcast));
        // The status address is never a chat row.
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            STATUS_BROADCAST_JID,
            "Status",
            LiveChatKind::Broadcast,
            1_700_000_500,
        )));

        // The channel lives in the Channels list, never
        // the chat list, the egui filter rule: only the
        // broadcast list rides All.
        let chats = live.chats(ChatFilter::All, "");
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].kind, ChatKind::Broadcast);
        // Neither joins the Groups chip.
        assert!(live.chats(ChatFilter::Groups, "").is_empty());
        // The rail badge excludes the channel (its own
        // badge counts it) and keeps the broadcast list.
        assert_eq!(live.unread_badge_count(), 1);
        // Clear and delete refuse a channel whole: no
        // wire command leaves for one.
        let channel_id = live.chat_id_for_jid(CHANNEL).expect("channel roster row");
        assert!(live.clear_chat(channel_id, false).is_err());
        assert!(live.delete_chat(channel_id).is_err());
        assert!(_cmd_rx.try_recv().is_err(), "no wire command for a channel");
    }

    #[test]
    fn sending_rung_holds_until_the_wire_confirms() {
        let (mut live, cmd_rx, chat_id) = seeded();
        // A wire echo still in flight reads Sending, the
        // core Delivery rung, never a premature Sent.
        let mut pending = LiveMessage::text("pending", DM, None, "in flight", 1_700_000_400, true);
        pending.delivery = Some(DeliveryState::Sending);
        live.apply_wire_event(WireEvent::MessageUpsert(pending));
        let status_of = |live: &LiveBackend, body: &str| {
            live.messages(chat_id)
                .unwrap()
                .into_iter()
                .find(|message| message.body == body)
                .unwrap()
                .status
        };
        assert_eq!(status_of(&live, "in flight"), MessageStatus::Sending);
        // The sent receipt moves it one rung forward.
        live.apply_wire_event(WireEvent::Receipt {
            chat_jid: DM.to_owned(),
            message_ids: vec!["pending".to_owned()],
            kind: ReceiptKind::Sent,
            at: 1_700_000_500,
            actor: None,
        });
        assert_eq!(status_of(&live, "in flight"), MessageStatus::Sent);

        // A port send echoes as Sending until MessageSent.
        let id = live.send_message(chat_id, "echo", None, &[]).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::SendText { .. })));
        assert_eq!(status_of(&live, "echo"), MessageStatus::Sending);
        let wire_id = live.ids().message_wire[&id].1.clone();
        live.apply_wire_event(WireEvent::MessageSent {
            chat_jid: DM.to_owned(),
            message_id: wire_id,
            echo_id: None,
            link_preview: None,
        });
        assert_eq!(status_of(&live, "echo"), MessageStatus::Sent);
    }

    #[test]
    fn notice_and_link_preview_ride_the_upsert_whole() {
        let (mut live, _cmd_rx, chat_id) = seeded();
        // A stub notice files as its own kind with the
        // notice standing, and never notifies.
        let mut notice = LiveMessage::text(
            "n1",
            DM,
            None,
            "This chat is with a business account.",
            1_700_000_400,
            false,
        );
        notice.kind = LiveMessageKind::Notice(LiveNoticeKind::Business);
        live.apply_wire_event(WireEvent::MessageUpsert(notice));
        assert!(
            live.drain_events()
                .iter()
                .all(|event| !matches!(event, PortEvent::MessageReceived { .. })),
            "a stub notice never notifies"
        );
        // A carried link preview lands whole, thumbnail
        // bytes included, and a bare re-upsert keeps it.
        let mut link = LiveMessage::text(
            "l1",
            DM,
            Some("Sarah Miller".to_owned()),
            "Read this: https://example.com/guide",
            1_700_000_500,
            false,
        );
        link.link_preview = Some(LivePreview {
            title: "Guide".to_owned(),
            description: "The complete guide.".to_owned(),
            url: "https://example.com/guide".to_owned(),
            thumbnail: Some(vec![0xff, 0xd8, 0xff, 0xe0]),
        });
        live.apply_wire_event(WireEvent::MessageUpsert(link));
        let bare = LiveMessage::text(
            "l1",
            DM,
            Some("Sarah Miller".to_owned()),
            "Read this: https://example.com/guide",
            1_700_000_500,
            false,
        );
        live.apply_wire_event(WireEvent::MessageUpsert(bare));
        let messages = live.messages(chat_id).unwrap();
        let notice = messages.iter().find(|m| m.kind == MessageKind::Notice).unwrap();
        assert_eq!(notice.notice, Some(NoticeKind::Business));
        let link = messages.iter().find(|m| m.body.contains("guide")).unwrap();
        let preview = link.link_preview.as_ref().expect("the preview stands");
        assert_eq!(preview.title, "Guide");
        assert_eq!(preview.url, "https://example.com/guide");
        assert_eq!(preview.thumbnail.as_deref(), Some(&[0xff, 0xd8, 0xff, 0xe0][..]));
        // The sent confirmation stamps the preview the
        // send attached onto the bound echo.
        let id = live.send_message(chat_id, "see https://example.com/guide", None, &[]).unwrap();
        let wire_id = live.ids().message_wire[&id].1.clone();
        live.apply_wire_event(WireEvent::MessageSent {
            chat_jid: DM.to_owned(),
            message_id: wire_id,
            echo_id: None,
            link_preview: Some(LivePreview {
                title: "Guide".to_owned(),
                description: String::new(),
                url: "https://example.com/guide".to_owned(),
                thumbnail: None,
            }),
        });
        let echo = live.messages(chat_id).unwrap().into_iter().find(|m| m.id == id).unwrap();
        assert_eq!(echo.link_preview.map(|preview| preview.title), Some("Guide".to_owned()));
    }

    #[test]
    fn self_chat_opens_from_the_own_profile_and_channel_refresh_dispatches() {
        let (mut live, cmd_rx) = manual();
        assert_eq!(live.self_contact(), None);
        assert!(live.open_self_chat().is_err(), "no own number, no invented self");
        live.apply_wire_event(WireEvent::OwnProfile(backend::OwnProfile {
            name: "Rifan T".to_owned(),
            jid: "10000000000@s.whatsapp.net".to_owned(),
            lid: String::new(),
            about: String::new(),
            username: None,
            photo: None,
        }));
        assert_eq!(live.self_contact(), Some(("Rifan T".to_owned(), "10000000000".to_owned())));
        let id = live.open_self_chat().unwrap();
        assert_eq!(live.chat(id).unwrap().name, "Rifan T");
        // Opening again answers the same row.
        assert_eq!(live.open_self_chat().unwrap(), id);

        live.apply_wire_event(WireEvent::ChannelsListed {
            channels: vec![LiveChannel {
                jid: CHANNEL.to_owned(),
                name: "City News".to_owned(),
                description: String::new(),
                followers: 10,
                verified: false,
                role: backend::LiveChannelRole::Follower,
                muted: false,
                follower_muted: false,
                invite_code: None,
                created_at: 0,
            }],
        });
        let channel_id = live.channels()[0].id;
        live.request_channel_history(channel_id).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::FetchChannelHistory { jid, channel_name, count, before }) => {
                assert_eq!(jid, CHANNEL);
                assert_eq!(channel_name, "City News");
                assert_eq!(count, 30);
                assert_eq!(before, None);
            }
            other => panic!("expected channel history fetch, got {other:?}"),
        }
        live.request_channel_info(channel_id).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchChannelInfo { ref jid }) if jid == CHANNEL
        ));
    }

    /// The info fetch's payload tail files beside the
    /// metadata, the egui `channel_infos` parity: the
    /// admin count, the follower sample and the creation
    /// day reach the info page, and a later list refresh
    /// carrying none of them blanks none of them.
    #[test]
    fn channel_info_fetch_files_admin_count_followers_and_creation_day() {
        let (mut live, _cmd_rx) = manual();
        let listed = |created_at: i64| LiveChannel {
            jid: CHANNEL.to_owned(),
            name: "City News".to_owned(),
            description: String::new(),
            followers: 10,
            verified: false,
            role: backend::LiveChannelRole::Owner,
            muted: false,
            follower_muted: false,
            invite_code: None,
            created_at,
        };
        live.apply_wire_event(WireEvent::ChannelsListed { channels: vec![listed(0)] });
        let channel_id = live.channels()[0].id;
        assert_eq!(live.channel_info(channel_id), None, "nothing fetched, nothing invented");
        assert_eq!(live.channels()[0].created_at, 0);

        live.apply_wire_event(WireEvent::ChannelInfoFetched {
            info: backend::LiveChannelInfo {
                channel: listed(1_700_000_000),
                admin_count: Some(3),
                follower_names: vec!["Alya".to_owned(), "  ".to_owned(), "Bimo".to_owned()],
            },
        });
        let info = live.channel_info(channel_id).expect("the fetch filed its record");
        assert_eq!(info.admin_count, Some(3));
        assert_eq!(info.follower_names, vec!["Alya", "  ", "Bimo"]);
        assert_eq!(live.channels()[0].created_at, minutes(1_700_000_000));

        // A list refresh reports no creation day and
        // carries no info tail: both stand.
        live.apply_wire_event(WireEvent::ChannelsListed { channels: vec![listed(0)] });
        assert_eq!(live.channel_info(channel_id), Some(info));
        assert_eq!(live.channels()[0].created_at, minutes(1_700_000_000));
    }

    #[test]
    fn voice_and_edit_dispatch_exactly_and_settle() {
        let (mut live, cmd_rx, chat_id) = seeded();
        // An incoming voice note files its length,
        // waveform and reference beside the bubble.
        let mut note =
            LiveMessage::text("v1", DM, Some("Sarah Miller".to_owned()), "", 1_700_000_400, false);
        note.kind = LiveMessageKind::Media {
            media: MediaKind::Voice,
            caption: String::new(),
            seconds: 42,
            size_bytes: 9000,
        };
        note.voice_waveform = Some(vec![10, 60, 100]);
        live.apply_wire_event(WireEvent::MessageUpsert(note));
        let filed = live.messages(chat_id).unwrap().pop().unwrap();
        assert_eq!(filed.kind, MessageKind::Voice);
        assert_eq!(filed.voice_secs, 42);
        assert_eq!(filed.voice_waveform.as_deref(), Some([10, 60, 100].as_slice()));
        assert!(!filed.voice_played);
        // Playback starting records played locally and
        // dispatches the receipt, unnamed in a DM.
        live.mark_voice_played(filed.id).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::MarkAsPlayed { ref chat_jid, sender_jid: None, ref message_ids })
                if chat_jid == DM && message_ids == &vec!["v1".to_owned()]
        ));
        assert!(live.messages(chat_id).unwrap().pop().unwrap().voice_played);
        // The fetch names the note; bytes answer as a
        // port event in memory only.
        live.fetch_voice(filed.id).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchVoice { ref chat_jid, ref message_id, voice_ref: None })
                if chat_jid == DM && message_id == "v1"
        ));
        live.apply_wire_event(WireEvent::VoiceBytes {
            chat_jid: DM.to_owned(),
            message_id: "v1".to_owned(),
            bytes: vec![9, 8, 7],
        });
        assert!(live
            .drain_events()
            .contains(&PortEvent::VoiceBytes { message_id: filed.id, bytes: vec![9, 8, 7] }));
        // Recording state rides SetRecording both ways.
        live.set_recording(chat_id, true).unwrap();
        live.set_recording(chat_id, false).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetRecording { ref chat_jid, recording: true }) if chat_jid == DM
        ));
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetRecording { ref chat_jid, recording: false }) if chat_jid == DM
        ));
        // A recorded note sends as SendMedia voice kind
        // with the Opus mime, and the echo states its
        // length and waveform.
        let outgoing = OutgoingMedia {
            kind: OutgoingMediaKind::Voice,
            data: vec![1, 2, 3],
            mime: "audio/ogg; codecs=opus".to_owned(),
            caption: String::new(),
            file_name: None,
            seconds: 7,
            view_once: false,
            waveform: Some(vec![20, 80]),
        };
        let echo = live.send_media(chat_id, &outgoing).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::SendMedia {
                chat_jid,
                kind,
                mime,
                caption,
                file_name,
                gif_playback,
                seconds,
                view_once,
                ..
            }) => {
                assert_eq!(chat_jid, DM);
                assert_eq!(kind, MediaKind::Voice);
                assert_eq!(mime, "audio/ogg; codecs=opus");
                assert!(caption.is_empty());
                assert_eq!(file_name, None);
                assert!(!gif_playback && !view_once);
                assert_eq!(seconds, 7);
            }
            other => panic!("expected voice send media, got {other:?}"),
        }
        let filed = live.messages(chat_id).unwrap().pop().unwrap();
        assert_eq!(filed.id, echo);
        assert_eq!(filed.kind, MessageKind::Voice);
        assert_eq!(filed.voice_secs, 7);
        assert_eq!(filed.voice_waveform.as_deref(), Some([20, 80].as_slice()));
        // Own notes earn no played receipt.
        live.mark_voice_played(echo).unwrap();
        assert!(cmd_rx.try_recv().is_err());
        // Edit dispatches first, applies optimistically
        // with the mark, and a failure restores both.
        let own = LiveMessage::text("m9", DM, None, "before", 1_700_000_500, true);
        live.apply_wire_event(WireEvent::MessageUpsert(own));
        let own_id = live
            .messages(chat_id)
            .unwrap()
            .into_iter()
            .find(|message| message.body == "before")
            .unwrap()
            .id;
        live.drain_events();
        live.edit_message(own_id, "after").unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::EditMessage { ref chat_jid, ref message_id, ref new_body })
                if chat_jid == DM && message_id == "m9" && new_body == "after"
        ));
        let edited = live
            .messages(chat_id)
            .unwrap()
            .into_iter()
            .find(|message| message.id == own_id)
            .unwrap();
        assert_eq!(edited.body, "after");
        assert!(edited.edited);
        live.apply_wire_event(WireEvent::EditMessageFailed {
            chat_jid: DM.to_owned(),
            message_id: "m9".to_owned(),
            message: "Editing failed: connection lost".to_owned(),
        });
        let restored = live
            .messages(chat_id)
            .unwrap()
            .into_iter()
            .find(|message| message.id == own_id)
            .unwrap();
        assert_eq!(restored.body, "before");
        assert!(!restored.edited);
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::ActionFailed(message) if message == "Editing failed: connection lost"
        )));
        // A confirmed edit settles and keeps the mark.
        live.edit_message(own_id, "final").unwrap();
        assert!(cmd_rx.try_recv().is_ok());
        live.apply_wire_event(WireEvent::MessageEdited {
            chat_jid: DM.to_owned(),
            message_id: "m9".to_owned(),
            new_body: "final".to_owned(),
        });
        let settled = live
            .messages(chat_id)
            .unwrap()
            .into_iter()
            .find(|message| message.id == own_id)
            .unwrap();
        assert_eq!(settled.body, "final");
        assert!(settled.edited);
    }

    #[test]
    fn poll_and_event_dispatch_exactly() {
        let (mut live, cmd_rx, chat_id) = seeded();
        live.send_poll(
            chat_id,
            "  Lunch?  ",
            &[" Sushi ".to_owned(), String::new(), "Ramen".to_owned()],
            true,
        )
        .unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::CreatePoll { chat_jid, question, options, multiple, correct }) => {
                assert_eq!(chat_jid, DM);
                assert_eq!(question, "Lunch?");
                assert_eq!(options, vec!["Sushi".to_owned(), "Ramen".to_owned()]);
                assert!(multiple);
                assert_eq!(correct, None);
            }
            other => panic!("expected create poll, got {other:?}"),
        }
        // Under two filled options refuses before the wire.
        assert!(live.send_poll(chat_id, "Q", &["only".to_owned()], false).is_err());
        assert!(cmd_rx.try_recv().is_err());

        let fields = EventDraftFields {
            name: "  Demo day ".to_owned(),
            description: "bring notes".to_owned(),
            start_wall_minutes: 29_000_000,
            end_wall_minutes: Some(29_000_060),
            location: "Lab".to_owned(),
            link: String::new(),
            extra_guests: true,
        };
        live.create_event(chat_id, &fields).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::CreateEvent {
                chat_jid,
                name,
                start_time,
                end_time,
                scheduled_call,
                extra_guests,
                ..
            }) => {
                assert_eq!(chat_jid, DM);
                assert_eq!(name, "Demo day");
                // Wall minutes cross to the instant they
                // name locally, an hour apart either way.
                assert_eq!(minutes(start_time), 29_000_000);
                assert_eq!(end_time - start_time, 3600);
                assert!(!scheduled_call);
                assert!(extra_guests);
            }
            other => panic!("expected create event, got {other:?}"),
        }
    }

    #[test]
    fn media_location_contact_forward_and_download_dispatch_exactly() {
        let (mut live, cmd_rx, chat_id) = seeded();
        // A GIF rides as looping video with a minted id
        // and a Sending echo.
        let gif = OutgoingMedia {
            kind: OutgoingMediaKind::Gif,
            data: vec![7, 8],
            mime: "image/gif".to_owned(),
            caption: String::new(),
            file_name: Some("loop.gif".to_owned()),
            seconds: 3,
            view_once: false,
            waveform: None,
        };
        let echo = live.send_media(chat_id, &gif).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::SendMedia {
                chat_jid, send_id, kind, gif_playback, seconds, ..
            }) => {
                assert_eq!(chat_jid, DM);
                assert!(send_id.is_some_and(|id| !id.is_empty()));
                assert_eq!(kind, MediaKind::Video);
                assert!(gif_playback);
                assert_eq!(seconds, 3);
            }
            other => panic!("expected send media, got {other:?}"),
        }
        let filed = live.messages(chat_id).unwrap().pop().unwrap();
        assert_eq!(filed.id, echo);
        assert_eq!(filed.status, MessageStatus::Sending);
        let empty = OutgoingMedia { data: Vec::new(), ..gif };
        assert!(live.send_media(chat_id, &empty).is_err());
        assert!(cmd_rx.try_recv().is_err());

        live.send_location(chat_id, "Campus", -1.2, 116.8).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SendLocation { ref name, latitude, longitude, .. })
                if name == "Campus" && latitude == -1.2 && longitude == 116.8
        ));
        assert!(live.send_location(chat_id, "Nowhere", 91.0, 0.0).is_err());
        assert!(cmd_rx.try_recv().is_err());

        // Contacts: the seeded DM carries its number.
        let contacts = live.contacts();
        assert_eq!(contacts.len(), 1);
        assert_eq!(contacts[0].name, "Sarah Miller");
        assert_eq!(contacts[0].phone, "10000000001");
        live.send_contact(chat_id, &contacts[0].name, &contacts[0].phone).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SendContact { ref name, ref phone, .. })
                if name == "Sarah Miller" && phone == "10000000001"
        ));
        let echo = live.messages(chat_id).unwrap().pop().unwrap();
        assert_eq!(echo.kind, MessageKind::Contact);
        assert_eq!(
            echo.contact.as_ref().map(|contact| contact.phone.as_str()),
            Some("10000000001"),
            "the echo paints the card with its number"
        );

        // Forward and download name the seeded message
        // by its wire identity, dispatch only.
        let seeded_id = live.messages(chat_id).unwrap()[0].id;
        live.forward_message(seeded_id, chat_id).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::ForwardMessage { ref from_chat_jid, ref message_id, ref to_chat_jid })
                if from_chat_jid == DM && message_id == "m1" && to_chat_jid == DM
        ));
        live.download_media(seeded_id).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::DownloadMedia { ref chat_jid, ref message_id, document_ref: None })
                if chat_jid == DM && message_id == "m1"
        ));
        live.apply_wire_event(WireEvent::MediaSaved {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            path: "/tmp/notes.pdf".to_owned(),
        });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::MediaSaved { message_id, path }
                if *message_id == seeded_id && path == "/tmp/notes.pdf"
        )));
        live.apply_wire_event(WireEvent::MediaDownloadFailed {
            chat_jid: DM.to_owned(),
            message_id: "m1".to_owned(),
            message: "gone".to_owned(),
        });
        // The failure names its message, so the shell
        // retires that download's in-flight mark alone
        // instead of reading a bare action failure.
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::MediaDownloadFailed { message_id, message }
                if *message_id == seeded_id && message == "gone"
        )));
        // A save settled at the broadcast address names
        // its status, never a chat message, so the
        // shell retires the status save's own mark.
        live.apply_wire_event(WireEvent::MediaSaved {
            chat_jid: STATUS_BROADCAST_JID.to_owned(),
            message_id: "st-save".to_owned(),
            path: "/tmp/status.jpg".to_owned(),
        });
        let events = live.drain_events();
        assert!(events.iter().any(|event| matches!(
            event,
            PortEvent::StatusMediaSaved { path, .. } if path == "/tmp/status.jpg"
        )));
        assert!(!events.iter().any(|event| matches!(event, PortEvent::MediaSaved { .. })));
        live.apply_wire_event(WireEvent::MediaDownloadFailed {
            chat_jid: STATUS_BROADCAST_JID.to_owned(),
            message_id: "st-save".to_owned(),
            message: "expired".to_owned(),
        });
        let events = live.drain_events();
        assert!(events.iter().any(|event| matches!(
            event,
            PortEvent::StatusMediaDownloadFailed { message, .. } if message == "expired"
        )));
        assert!(!events.iter().any(|event| matches!(event, PortEvent::MediaDownloadFailed { .. })));
    }

    #[test]
    fn status_reaction_and_channel_follow_dispatch_exactly_and_roll_back() {
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::StatusReceived {
            status: Box::new(LiveStatus {
                id: "st1".to_owned(),
                author_jid: DM.to_owned(),
                author_name: Some("Sarah Miller".to_owned()),
                body: "studio light".to_owned(),
                timestamp: 1_700_000_300,
                from_me: false,
                kind: LiveMessageKind::Text,
                background_argb: None,
                reactions: Vec::new(),
                my_reaction: None,
                photo_ref: None,
                photo_thumbnail: None,
                video_ref: None,
                video_thumbnail: None,
                poster_ref: None,
                video_width: None,
                video_height: None,
            }),
        });
        let status_id = live.statuses()[0].id;
        live.drain_events();
        live.set_status_reaction(status_id, Some('\u{2764}')).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::React { chat_jid, message_id, sender_jid, from_me, emoji }) => {
                assert_eq!(chat_jid, STATUS_BROADCAST_JID);
                assert_eq!(message_id, "st1");
                assert_eq!(sender_jid.as_deref(), Some(DM));
                assert!(!from_me);
                assert_eq!(emoji, "\u{2764}");
            }
            other => panic!("expected status react, got {other:?}"),
        }
        assert_eq!(live.statuses()[0].my_reaction, Some('\u{2764}'));
        live.apply_wire_event(WireEvent::ReactionFailed {
            chat_jid: STATUS_BROADCAST_JID.to_owned(),
            message_id: "st1".to_owned(),
            message: "refused".to_owned(),
        });
        assert_eq!(live.statuses()[0].my_reaction, None, "the heart rolls back");

        live.apply_wire_event(WireEvent::ChannelsListed {
            channels: vec![LiveChannel {
                jid: CHANNEL.to_owned(),
                name: "City News".to_owned(),
                description: String::new(),
                followers: 10,
                verified: false,
                role: backend::LiveChannelRole::Guest,
                muted: false,
                follower_muted: false,
                invite_code: None,
                created_at: 0,
            }],
        });
        let channel_id = live.channels()[0].id;
        assert!(!live.channels()[0].following);
        live.set_channel_following(channel_id, true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FollowChannel { ref jid }) if jid == CHANNEL
        ));
        assert!(live.channels()[0].following);
        live.apply_wire_event(WireEvent::ChannelFollowFailed {
            jid: CHANNEL.to_owned(),
            message: "cannot follow".to_owned(),
        });
        assert!(!live.channels()[0].following, "the follow rolls back");
        assert!(live.drain_events().contains(&PortEvent::ActionFailed("cannot follow".to_owned())));
        // Unfollow keeps the guest row standing.
        live.set_channel_following(channel_id, true).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FollowChannel { .. })));
        live.apply_wire_event(WireEvent::ChannelFollowed {
            channel: LiveChannel {
                jid: CHANNEL.to_owned(),
                name: "City News".to_owned(),
                description: String::new(),
                followers: 11,
                verified: false,
                role: backend::LiveChannelRole::Follower,
                muted: false,
                follower_muted: false,
                invite_code: None,
                created_at: 0,
            },
        });
        live.set_channel_following(channel_id, false).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::UnfollowChannel { ref jid }) if jid == CHANNEL
        ));
        live.apply_wire_event(WireEvent::ChannelUnfollowed { jid: CHANNEL.to_owned() });
        assert_eq!(live.channels().len(), 1, "the guest row stands");
        assert!(!live.channels()[0].following);
    }

    #[test]
    fn channel_admin_and_post_writes_dispatch_and_settle() {
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            CHANNEL,
            "City News",
            LiveChatKind::Channel,
            1_700_000_100,
        )));
        live.apply_wire_event(WireEvent::ChannelsListed {
            channels: vec![LiveChannel {
                jid: CHANNEL.to_owned(),
                name: "City News".to_owned(),
                description: "Local news".to_owned(),
                followers: 10,
                verified: false,
                role: backend::LiveChannelRole::Owner,
                muted: false,
                follower_muted: true,
                invite_code: Some("0029VbExample".to_owned()),
                created_at: 0,
            }],
        });
        let channel = live.channels()[0].clone();
        assert_eq!(channel.role, ChannelRole::Owner);
        assert_eq!(channel.invite_code.as_deref(), Some("0029VbExample"));
        assert!(channel.follower_muted);
        assert!(channel.chat_id.is_some(), "the roster row links by JID");
        let channel_id = channel.id;

        // A poll post and a text post land as channel
        // posts with their standing whole.
        let mut poll = LiveMessage::text(
            "poll1",
            CHANNEL,
            Some("City News".to_owned()),
            "Weekend?",
            1_700_000_200,
            false,
        );
        poll.server_id = Some(104);
        poll.kind = LiveMessageKind::Poll {
            question: "Weekend?".to_owned(),
            options: vec![("Saturday".to_owned(), 2), ("Sunday".to_owned(), 1)],
            multiple: false,
            my_votes: Vec::new(),
            correct: None,
        };
        live.apply_wire_event(WireEvent::MessageUpsert(poll));
        live.apply_wire_event(WireEvent::MessageUpsert(LiveMessage::text(
            "post1",
            CHANNEL,
            Some("City News".to_owned()),
            "Hello",
            1_700_000_300,
            true,
        )));
        let posts = live.channel_posts(channel_id);
        assert_eq!(posts.len(), 2);
        assert_eq!(posts[0].kind, ChannelPostKind::Poll);
        let poll_post = posts[0].id.clone();
        let text_post = posts[1].id.clone();

        // Media posts keep their kind and standing: a
        // video is not a photo, durations ride along, and
        // a document keeps its file name beside its caption.
        let mut video = LiveMessage::text(
            "video1",
            CHANNEL,
            Some("City News".to_owned()),
            "",
            1_700_000_400,
            false,
        );
        video.kind = LiveMessageKind::Media {
            media: MediaKind::Video,
            caption: "Launch".to_owned(),
            seconds: 95,
            size_bytes: 10,
        };
        live.apply_wire_event(WireEvent::MessageUpsert(video));
        let mut voice = LiveMessage::text(
            "voice1",
            CHANNEL,
            Some("City News".to_owned()),
            "",
            1_700_000_500,
            false,
        );
        voice.kind = LiveMessageKind::Media {
            media: MediaKind::Voice,
            caption: String::new(),
            seconds: 42,
            size_bytes: 10,
        };
        live.apply_wire_event(WireEvent::MessageUpsert(voice));
        let mut document = LiveMessage::text(
            "doc1",
            CHANNEL,
            Some("City News".to_owned()),
            "",
            1_700_000_600,
            false,
        );
        document.kind = LiveMessageKind::Media {
            media: MediaKind::Document,
            caption: "Read this".to_owned(),
            seconds: 0,
            size_bytes: 10,
        };
        document.document_name = Some("brief".to_owned());
        live.apply_wire_event(WireEvent::MessageUpsert(document));
        let posts = live.channel_posts(channel_id);
        assert_eq!(posts.len(), 5);
        assert_eq!(posts[2].kind, ChannelPostKind::Video);
        assert_eq!(posts[2].duration_secs, 95);
        assert_eq!(posts[2].body, "Launch");
        assert_eq!(posts[3].kind, ChannelPostKind::Voice);
        assert_eq!(posts[3].duration_secs, 42);
        assert_eq!(posts[4].kind, ChannelPostKind::Document);
        assert_eq!(posts[4].document_name.as_deref(), Some("brief"));
        assert_eq!(posts[4].body, "Read this");

        // Demote, transfer, and picture removal dispatch
        // exactly and change nothing before confirmation.
        live.demote_channel_admin(channel_id, "10000000001@s.whatsapp.net").unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::DemoteChannelAdmin { jid, user_jid }) => {
                assert_eq!(jid, CHANNEL);
                assert_eq!(user_jid, "10000000001@s.whatsapp.net");
            }
            other => panic!("expected demote, got {other:?}"),
        }
        assert!(live.demote_channel_admin(channel_id, "not-an-address").is_err());
        assert!(cmd_rx.try_recv().is_err());
        live.transfer_channel_ownership(channel_id, "10000000002@s.whatsapp.net").unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::TransferChannelOwnership { ref jid, ref user_jid })
                if jid == CHANNEL && user_jid == "10000000002@s.whatsapp.net"
        ));
        assert_eq!(live.channels()[0].role, ChannelRole::Owner, "no apply before confirm");
        live.apply_wire_event(WireEvent::ChannelOwnershipTransferred {
            jid: CHANNEL.to_owned(),
            user_jid: "10000000002@s.whatsapp.net".to_owned(),
        });
        assert_eq!(live.channels()[0].role, ChannelRole::Admin, "owner stays on as admin");
        // The transfer refetches the info record, the
        // egui rule, so the admin count reads the
        // server's view of the new roles.
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchChannelInfo { ref jid }) if jid == CHANNEL
        ));
        // A plain admin cannot demote or transfer.
        assert!(live.demote_channel_admin(channel_id, "10000000001@s.whatsapp.net").is_err());
        assert!(cmd_rx.try_recv().is_err());

        live.remove_channel_picture(channel_id).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetChannelPicture { ref jid, image: None }) if jid == CHANNEL
        ));
        live.apply_wire_event(WireEvent::ChannelPictureFailed {
            jid: CHANNEL.to_owned(),
            message: "picture refused".to_owned(),
        });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::ChannelActionSettled {
                action: ChannelActionKind::SetPicture,
                success: false,
                message: Some(message),
                ..
            } if message == "picture refused"
        )));

        // The vote sends the selected option names keyed
        // on the server id and applies optimistically;
        // failure rolls the standing back.
        live.vote_channel_poll(channel_id, &poll_post, 1).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::VoteChannelPoll { jid, server_id, options }) => {
                assert_eq!(jid, CHANNEL);
                assert_eq!(server_id, 104);
                assert_eq!(options, vec!["Sunday".to_owned()]);
            }
            other => panic!("expected channel poll vote, got {other:?}"),
        }
        let standing = live.channel_posts(channel_id)[0].poll.clone().unwrap();
        assert!(standing.options[1].selected);
        assert_eq!(standing.options[1].votes, 2);
        live.apply_wire_event(WireEvent::ChannelPollVoteFailed {
            jid: CHANNEL.to_owned(),
            server_id: 104,
            message: "vote refused".to_owned(),
        });
        let standing = live.channel_posts(channel_id)[0].poll.clone().unwrap();
        assert!(!standing.options[1].selected, "the vote rolls back");
        assert_eq!(standing.options[1].votes, 1);

        // Delete dispatches the revoke and the post
        // stands until the confirming event removes it.
        live.delete_channel_post(channel_id, &text_post).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::RevokeChannelUpdate { jid, message_id }) => {
                assert_eq!(jid, CHANNEL);
                assert_eq!(message_id, "post1");
            }
            other => panic!("expected revoke, got {other:?}"),
        }
        assert_eq!(live.channel_posts(channel_id).len(), 5, "no apply before confirm");
        live.apply_wire_event(WireEvent::ChannelUpdateRevoked {
            jid: CHANNEL.to_owned(),
            message_id: "post1".to_owned(),
        });
        assert_eq!(live.channel_posts(channel_id).len(), 4);
        assert!(live.delete_channel_post(channel_id, &text_post).is_err());
    }

    #[test]
    fn channel_create_edit_picture_poll_post_report_dispatch_and_settle() {
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            CHANNEL,
            "City News",
            LiveChatKind::Channel,
            1_700_000_100,
        )));
        live.apply_wire_event(WireEvent::ChannelsListed {
            channels: vec![LiveChannel {
                jid: CHANNEL.to_owned(),
                name: "City News".to_owned(),
                description: "Local news".to_owned(),
                followers: 10,
                verified: false,
                role: backend::LiveChannelRole::Owner,
                muted: false,
                follower_muted: false,
                invite_code: None,
                created_at: 0,
            }],
        });
        let channel_id = live.channels()[0].id;
        live.apply_wire_event(WireEvent::MessageUpsert(LiveMessage::text(
            "post1",
            CHANNEL,
            Some("City News".to_owned()),
            "Hello",
            1_700_000_300,
            true,
        )));
        let post_id = live.channel_posts(channel_id)[0].id.clone();
        live.drain_events();

        // Create dispatches exactly and files nothing
        // until the created event lands the new channel.
        assert!(live.create_channel("  ", "").is_err());
        live.create_channel("Kelas Pagi", "Info kelas").unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::CreateChannel { ref name, ref description })
                if name == "Kelas Pagi" && description == "Info kelas"
        ));
        assert_eq!(live.channels().len(), 1, "no apply before confirm");
        live.apply_wire_event(WireEvent::ChannelCreateFailed { message: "name taken".to_owned() });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::ChannelActionSettled {
                channel_id: None,
                action: ChannelActionKind::Create,
                success: false,
                message: Some(message),
            } if message == "name taken"
        )));
        live.create_channel("Kelas Pagi", "Info kelas").unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::CreateChannel { .. })));
        live.apply_wire_event(WireEvent::ChannelCreated {
            channel: LiveChannel {
                jid: "120207222222222222@newsletter".to_owned(),
                name: "Kelas Pagi".to_owned(),
                description: "Info kelas".to_owned(),
                followers: 0,
                verified: false,
                role: backend::LiveChannelRole::Owner,
                muted: true,
                follower_muted: false,
                invite_code: None,
                created_at: 0,
            },
        });
        assert_eq!(live.channels().len(), 2);
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::ChannelActionSettled {
                channel_id: Some(_),
                action: ChannelActionKind::Create,
                success: true,
                ..
            }
        )));

        // Edit sends the delta only; the refreshed
        // metadata in the answer is the apply.
        live.update_channel_info(channel_id, None, Some("City and region")).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::UpdateChannelInfo { ref jid, name: None, description: Some(ref text) })
                if jid == CHANNEL && text == "City and region"
        ));
        assert_eq!(live.channels()[0].description, "Local news", "no apply before confirm");
        live.apply_wire_event(WireEvent::ChannelInfoUpdateFailed {
            jid: CHANNEL.to_owned(),
            message: "edit refused".to_owned(),
        });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::ChannelActionSettled {
                action: ChannelActionKind::UpdateInfo,
                success: false,
                ..
            }
        )));

        // Picture set dispatches the bytes whole.
        assert!(live.set_channel_picture(channel_id, Vec::new()).is_err());
        live.set_channel_picture(channel_id, vec![0xff, 0xd8, 0xff, 1]).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetChannelPicture { ref jid, image: Some(ref bytes) })
                if jid == CHANNEL && bytes == &[0xff, 0xd8, 0xff, 1]
        ));
        live.apply_wire_event(WireEvent::ChannelPictureChanged { jid: CHANNEL.to_owned() });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::ChannelActionSettled {
                action: ChannelActionKind::SetPicture,
                success: true,
                ..
            }
        )));

        // Poll create dispatches; the confirming event
        // pulls the newest history page and settles.
        assert!(live
            .create_channel_poll(channel_id, "Weekend?", &["Saturday".to_owned()], false)
            .is_err());
        live.create_channel_poll(
            channel_id,
            "Weekend?",
            &["Saturday".to_owned(), "Sunday".to_owned()],
            true,
        )
        .unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::CreateChannelPoll { ref jid, ref question, ref options, multiple: true })
                if jid == CHANNEL && question == "Weekend?" && options.len() == 2
        ));
        live.apply_wire_event(WireEvent::ChannelPollCreated { jid: CHANNEL.to_owned() });
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchChannelHistory { ref jid, count: 30, before: None, .. })
                if jid == CHANNEL
        ));
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::ChannelActionSettled {
                action: ChannelActionKind::CreatePoll,
                success: true,
                ..
            }
        )));

        // The composer poll builder on the channel roster
        // chat routes to the channel contract.
        let roster = live.channels()[0].chat_id.expect("roster chat");
        live.send_poll(roster, "Lunch?", &["Yes".to_owned(), "No".to_owned()], false).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::CreateChannelPoll { ref jid, .. }) if jid == CHANNEL
        ));
        live.apply_wire_event(WireEvent::ChannelPollFailed {
            jid: CHANNEL.to_owned(),
            message: "poll refused".to_owned(),
        });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::ChannelActionSettled {
                action: ChannelActionKind::CreatePoll,
                success: false,
                ..
            }
        )));

        // Post edit applies optimistically keyed on the
        // protocol id; failure restores the previous body.
        live.edit_channel_post(channel_id, &post_id, "Hello again").unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::EditChannelUpdate { ref jid, ref message_id, ref text })
                if jid == CHANNEL && message_id == "post1" && text == "Hello again"
        ));
        assert_eq!(live.channel_posts(channel_id)[0].body, "Hello again");
        live.apply_wire_event(WireEvent::ChannelUpdateEditFailed {
            jid: CHANNEL.to_owned(),
            message_id: "post1".to_owned(),
            message: "edit refused".to_owned(),
        });
        assert_eq!(live.channel_posts(channel_id)[0].body, "Hello", "the edit rolls back");
        live.drain_events();

        // Group picture dispatches on the group chat and
        // refuses a direct chat.
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            GROUP,
            "Studio",
            LiveChatKind::Group,
            1_700_000_100,
        )));
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            DM,
            "Sarah Miller",
            LiveChatKind::Dm,
            1_700_000_100,
        )));
        let group_id = live.chats(ChatFilter::All, "").into_iter().find(|chat| chat.is_group());
        let group_id = group_id.expect("group row").id;
        let dm_id = live
            .chats(ChatFilter::All, "")
            .into_iter()
            .find(|chat| !chat.is_group() && !chat.is_channel())
            .expect("dm row")
            .id;
        assert!(live.set_group_picture(dm_id, vec![0xff, 0xd8, 0xff]).is_err());
        live.set_group_picture(group_id, vec![0xff, 0xd8, 0xff, 2]).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetGroupPicture { ref chat_jid, image: Some(ref bytes) })
                if chat_jid == GROUP && bytes == &[0xff, 0xd8, 0xff, 2]
        ));
        live.apply_wire_event(WireEvent::GroupPictureFailed {
            chat_jid: GROUP.to_owned(),
            message: "picture refused".to_owned(),
        });
        assert!(live
            .drain_events()
            .contains(&PortEvent::ActionFailed("picture refused".to_owned())));

        // Report names the latest incoming message; a
        // chat with none refuses and sends nothing.
        assert!(live.report_chat(dm_id).is_err());
        assert!(cmd_rx.try_recv().is_err());
        live.apply_wire_event(WireEvent::MessageUpsert(LiveMessage::text(
            "spam1",
            DM,
            Some("Sarah Miller".to_owned()),
            "Buy now",
            1_700_000_400,
            false,
        )));
        live.report_chat(dm_id).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::ReportSpam {
                ref chat_jid,
                ref message_id,
                sender_jid: None,
                message_timestamp: 1_700_000_400,
            }) if chat_jid == DM && message_id == "spam1"
        ));
        live.apply_wire_event(WireEvent::SpamReported { chat_jid: DM.to_owned() });
        assert!(live.drain_events().contains(&PortEvent::ChatReported { chat_id: dm_id }));
        live.apply_wire_event(WireEvent::SpamReportFailed { message: "report refused".to_owned() });
        assert!(live
            .drain_events()
            .contains(&PortEvent::ActionFailed("report refused".to_owned())));
    }

    #[test]
    fn group_create_dispatches_and_settles_on_the_upsert() {
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            DM,
            "Sarah Miller",
            LiveChatKind::Dm,
            1_700_000_100,
        )));
        let dm_id = live.chats(ChatFilter::All, "")[0].id;
        live.drain_events();
        assert!(live.create_group("  ", &[dm_id]).is_err());
        assert!(live.create_group("Baru", &[]).is_err());
        assert!(cmd_rx.try_recv().is_err());

        live.create_group("Kelas Baru", &[dm_id]).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::CreateGroup { ref name, ref participants })
                if name == "Kelas Baru" && participants == &[DM.to_owned()]
        ));
        // A direct-chat upsert never claims the create;
        // the answering group upsert settles it.
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            DM,
            "Sarah Miller",
            LiveChatKind::Dm,
            1_700_000_200,
        )));
        assert!(!live
            .drain_events()
            .iter()
            .any(|event| matches!(event, PortEvent::GroupActionSettled { .. })));
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            GROUP,
            "Kelas Baru",
            LiveChatKind::Group,
            1_700_000_300,
        )));
        let group_id = live
            .chats(ChatFilter::All, "")
            .into_iter()
            .find(|chat| chat.is_group())
            .expect("group row")
            .id;
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::GroupActionSettled {
                chat_id: Some(id),
                action: GroupActionKind::Create,
                success: true,
                ..
            } if *id == group_id
        )));

        // A wire error settles a second create failed,
        // naming no group.
        live.create_group("Gagal", &[dm_id]).unwrap();
        let _ = cmd_rx.try_recv();
        live.apply_wire_event(WireEvent::Error {
            message: "Creating the group failed: refused".to_owned(),
        });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::GroupActionSettled {
                chat_id: None,
                action: GroupActionKind::Create,
                success: false,
                message: Some(message),
            } if message.contains("refused")
        )));
    }

    #[test]
    fn group_management_dispatches_and_settles() {
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            GROUP,
            "Studio",
            LiveChatKind::Group,
            1_700_000_100,
        )));
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            DM,
            "Sarah Miller",
            LiveChatKind::Dm,
            1_700_000_100,
        )));
        let group_id = live
            .chats(ChatFilter::All, "")
            .into_iter()
            .find(|chat| chat.is_group())
            .expect("group row")
            .id;
        let dm_id = live
            .chats(ChatFilter::All, "")
            .into_iter()
            .find(|chat| !chat.is_group())
            .expect("dm row")
            .id;
        live.drain_events();

        // Info request fetches once; the answers file
        // members, own role and permission standings.
        live.request_group_info(group_id).unwrap();
        live.request_group_info(group_id).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchGroupMembers { ref chat_jid }) if chat_jid == GROUP
        ));
        assert!(cmd_rx.try_recv().is_err());
        live.apply_wire_event(WireEvent::GroupMembers {
            chat_jid: GROUP.to_owned(),
            members: vec![
                (DM.to_owned(), String::new(), true, None),
                ("10000000002@s.whatsapp.net".to_owned(), "Bimo".to_owned(), false, None),
            ],
            own_admin: true,
            own_label: Some("Ketua".to_owned()),
        });
        live.apply_wire_event(WireEvent::GroupApprovalState {
            chat_jid: GROUP.to_owned(),
            enabled: true,
        });
        live.apply_wire_event(WireEvent::GroupModesState {
            chat_jid: GROUP.to_owned(),
            announce: true,
            locked: false,
        });
        live.apply_wire_event(WireEvent::GroupPermissionsState {
            chat_jid: GROUP.to_owned(),
            member_add_admins_only: true,
            member_link_admins_only: false,
            no_frequently_forwarded: true,
            allow_admin_reports: false,
            limit_sharing: true,
        });
        let info = live.group_info(group_id).expect("group info");
        assert!(info.members_loaded && info.own_admin);
        assert_eq!(info.own_label.as_deref(), Some("Ketua"));
        assert_eq!(info.members[0].label, "Sarah Miller");
        assert_eq!(info.members[0].chat_id, Some(dm_id));
        assert_eq!(info.permissions.approval, Some(true));
        assert_eq!(info.permissions.announce, Some(true));
        assert_eq!(info.permissions.member_add_admins_only, Some(true));
        assert_eq!(info.permissions.limit_sharing, Some(true));
        live.drain_events();

        // Info save applies only on its answer.
        live.update_group_info(group_id, Some("Studio Baru"), Some("Info")).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetGroupInfo { ref subject, ref description, .. })
                if subject.as_deref() == Some("Studio Baru")
                    && description.as_deref() == Some("Info")
        ));
        assert_eq!(live.chat(group_id).unwrap().name, "Studio");
        live.apply_wire_event(WireEvent::GroupInfoSaved { chat_jid: GROUP.to_owned() });
        assert_eq!(live.chat(group_id).unwrap().name, "Studio Baru");
        assert_eq!(live.group_info(group_id).unwrap().description.as_deref(), Some("Info"));
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::GroupActionSettled {
                action: GroupActionKind::UpdateInfo,
                success: true,
                ..
            }
        )));

        // Participant writes dispatch plus the refresh
        // that settles them.
        live.set_group_member_admin(group_id, "10000000002@s.whatsapp.net", true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::GroupParticipants { op: ParticipantOp::Promote, .. })
        ));
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchGroupMembers { .. })));
        live.apply_wire_event(WireEvent::GroupMembers {
            chat_jid: GROUP.to_owned(),
            members: vec![(DM.to_owned(), String::new(), true, None)],
            own_admin: true,
            own_label: None,
        });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::GroupActionSettled {
                action: GroupActionKind::MemberAdmin,
                success: true,
                ..
            }
        )));
        live.add_group_participants(group_id, &[dm_id]).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::GroupParticipants { op: ParticipantOp::Add, ref participants, .. })
                if participants == &[DM.to_owned()]
        ));
        let _ = cmd_rx.try_recv();
        live.remove_group_member(group_id, DM).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::GroupParticipants { op: ParticipantOp::Remove, .. })
        ));
        let _ = cmd_rx.try_recv();

        // Invite fetch and reset; a reset drops the
        // standing link until the answer lands.
        live.fetch_group_invite(group_id, false).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchGroupInviteLink { reset: false, .. })
        ));
        live.apply_wire_event(WireEvent::GroupInviteLink {
            chat_jid: GROUP.to_owned(),
            link: "https://chat.whatsapp.com/abc".to_owned(),
        });
        assert_eq!(
            live.group_info(group_id).unwrap().invite_link.as_deref(),
            Some("https://chat.whatsapp.com/abc")
        );
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::GroupActionSettled {
                action: GroupActionKind::FetchInvite,
                success: true,
                ..
            }
        )));
        live.fetch_group_invite(group_id, true).unwrap();
        assert!(live.group_info(group_id).unwrap().invite_link.is_none());
        let _ = cmd_rx.try_recv();
        live.drain_events();

        // Permission setters dispatch their wire commands
        // and settle on the state answers.
        live.set_group_approval(group_id, false).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetMembershipApproval { enabled: false, .. })
        ));
        live.apply_wire_event(WireEvent::GroupApprovalState {
            chat_jid: GROUP.to_owned(),
            enabled: false,
        });
        live.set_group_announce(group_id, false).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::SetGroupAnnounce { .. })));
        live.set_group_locked(group_id, true).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::SetGroupLocked { .. })));
        live.apply_wire_event(WireEvent::GroupModesState {
            chat_jid: GROUP.to_owned(),
            announce: false,
            locked: true,
        });
        live.set_group_permission(group_id, GroupPermission::MemberLinkAdminsOnly, true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetGroupMemberLinkMode { admins_only: true, .. })
        ));
        let events = live.drain_events();
        for kind in
            [GroupActionKind::SetApproval, GroupActionKind::SetAnnounce, GroupActionKind::SetLocked]
        {
            assert!(
                events.iter().any(|event| matches!(
                    event,
                    PortEvent::GroupActionSettled { action, success: true, .. }
                        if *action == kind
                )),
                "settled {kind:?}"
            );
        }
    }

    #[test]
    fn group_requests_reported_label_and_history_dispatch_and_settle() {
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            GROUP,
            "Studio",
            LiveChatKind::Group,
            1_700_000_100,
        )));
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            DM,
            "Sarah Miller",
            LiveChatKind::Dm,
            1_700_000_100,
        )));
        let group_id = live
            .chats(ChatFilter::All, "")
            .into_iter()
            .find(|chat| chat.is_group())
            .expect("group row")
            .id;
        let dm_id = live
            .chats(ChatFilter::All, "")
            .into_iter()
            .find(|chat| !chat.is_group())
            .expect("dm row")
            .id;
        live.drain_events();

        // Requests fetch and review; labels resolve from
        // the roster or mask, never the raw address.
        live.request_join_requests(group_id).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchJoinRequests { .. })));
        live.apply_wire_event(WireEvent::JoinRequests {
            chat_jid: GROUP.to_owned(),
            requests: vec![
                (DM.to_owned(), String::new()),
                ("123456789012345@lid".to_owned(), String::new()),
            ],
        });
        let requests = live.group_info(group_id).unwrap().join_requests.expect("requests");
        assert_eq!(requests[0].label, "Sarah Miller");
        assert!(!requests[1].label.contains('@'));
        live.review_join_request(group_id, DM, true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::ReviewJoinRequest { approve: true, ref participant, .. })
                if participant == DM
        ));
        live.apply_wire_event(WireEvent::JoinRequests {
            chat_jid: GROUP.to_owned(),
            requests: Vec::new(),
        });
        // The review answer refreshes the member list.
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchGroupMembers { .. })));
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::GroupActionSettled {
                action: GroupActionKind::ReviewJoinRequest,
                success: true,
                ..
            }
        )));

        // Own label settles only on its answer; a change
        // from another device follows the member row.
        live.set_own_member_label(group_id, "Ketua").unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetOwnMemberLabel { ref label, .. }) if label == "Ketua"
        ));
        assert_eq!(live.group_info(group_id).unwrap().own_label, None);
        live.apply_wire_event(WireEvent::MemberLabelSet {
            chat_jid: GROUP.to_owned(),
            label: "Ketua".to_owned(),
        });
        assert_eq!(live.group_info(group_id).unwrap().own_label.as_deref(), Some("Ketua"));

        // Add with history carries the loaded text
        // records and settles in parts; a retryable
        // failure stands until the retry lands.
        live.add_group_participants_with_history(group_id, &[dm_id]).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::AddGroupParticipantsWithHistory { ref participants, .. })
                if participants == &[DM.to_owned()]
        ));
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchGroupMembers { .. })));
        live.apply_wire_event(WireEvent::GroupHistoryReported {
            chat_jid: GROUP.to_owned(),
            added: vec![DM.to_owned()],
            refused: Vec::new(),
            report: HistoryShareReport::Failed {
                error: "sharing failed".to_owned(),
                retryable: true,
            },
        });
        assert!(live.group_info(group_id).unwrap().history_retry);
        live.retry_group_history_share(group_id).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::RetryGroupHistoryShare { .. })));
        live.apply_wire_event(WireEvent::GroupHistoryReported {
            chat_jid: GROUP.to_owned(),
            added: Vec::new(),
            refused: Vec::new(),
            report: HistoryShareReport::Shared { messages: 3 },
        });
        assert!(!live.group_info(group_id).unwrap().history_retry);
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::GroupActionSettled {
                action: GroupActionKind::RetryHistory,
                success: true,
                message: Some(message),
                ..
            } if message.contains("Shared 3")
        )));

        // Reported fetch files rows with resolved
        // reporters; its failure stands on the record.
        live.request_reported_messages(group_id).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchReportedMessages { .. })));
        live.apply_wire_event(WireEvent::ReportedMessages {
            chat_jid: GROUP.to_owned(),
            reports: vec![backend::ReportedMessageEntry {
                message_id: "missing".to_owned(),
                reporters: vec![DM.to_owned()],
            }],
        });
        let reported = live.group_info(group_id).unwrap().reported.expect("reported");
        assert_eq!(reported[0].snippet, None);
        assert_eq!(reported[0].reporters, ["Sarah Miller"]);
        live.request_reported_messages(group_id).unwrap();
        let _ = cmd_rx.try_recv();
        live.apply_wire_event(WireEvent::ReportedMessagesFailed {
            chat_jid: GROUP.to_owned(),
            message: "load failed".to_owned(),
        });
        assert_eq!(
            live.group_info(group_id).unwrap().reported_error.as_deref(),
            Some("load failed")
        );
    }

    #[test]
    fn status_channel_community_and_call_mapping() {
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::StatusReceived {
            status: Box::new(LiveStatus {
                id: "st1".to_owned(),
                author_jid: DM.to_owned(),
                author_name: Some("Sarah Miller".to_owned()),
                body: "studio light".to_owned(),
                timestamp: 1_700_000_300,
                from_me: false,
                kind: LiveMessageKind::Text,
                background_argb: None,
                reactions: Vec::new(),
                my_reaction: None,
                photo_ref: None,
                photo_thumbnail: None,
                video_ref: None,
                video_thumbnail: None,
                poster_ref: None,
                video_width: None,
                video_height: None,
            }),
        });
        // Own status stays out of the feed list.
        live.apply_wire_event(WireEvent::StatusReceived {
            status: Box::new(LiveStatus {
                id: "mine".to_owned(),
                author_jid: "10000000000@s.whatsapp.net".to_owned(),
                author_name: None,
                body: "my day".to_owned(),
                timestamp: 1_700_000_400,
                from_me: true,
                kind: LiveMessageKind::Text,
                background_argb: None,
                reactions: Vec::new(),
                my_reaction: None,
                photo_ref: None,
                photo_thumbnail: None,
                video_ref: None,
                video_thumbnail: None,
                poster_ref: None,
                video_width: None,
                video_height: None,
            }),
        });
        assert_eq!(live.statuses().len(), 1);
        assert_eq!(live.unseen_status_count(), 1);
        let status_id = live.statuses()[0].id;
        live.mark_status_seen(status_id).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::MarkAsRead { chat_jid, sender_jid, message_ids }) => {
                assert_eq!(chat_jid, STATUS_BROADCAST_JID);
                assert_eq!(sender_jid.as_deref(), Some(DM));
                assert_eq!(message_ids, vec!["st1".to_owned()]);
            }
            other => panic!("expected status receipt, got {other:?}"),
        }
        assert_eq!(live.unseen_status_count(), 0);
        // Once-guard: no second receipt.
        live.mark_status_seen(status_id).unwrap();
        assert!(cmd_rx.try_recv().is_err());

        // Channel facts merge with the roster row.
        let mut roster = live_chat(CHANNEL, "City News", LiveChatKind::Channel, 1_700_000_100);
        roster.unread = 4;
        roster.preview = "Announcement".to_owned();
        live.apply_wire_event(WireEvent::ChatUpsert(roster));
        live.apply_wire_event(WireEvent::ChannelsListed {
            channels: vec![LiveChannel {
                jid: CHANNEL.to_owned(),
                name: "City News".to_owned(),
                description: "Local news".to_owned(),
                followers: 12_480,
                verified: true,
                role: backend::LiveChannelRole::Follower,
                muted: false,
                follower_muted: false,
                invite_code: None,
                created_at: 1_600_000_000,
            }],
        });
        let channels = live.channels();
        assert_eq!(channels.len(), 1);
        assert_eq!(channels[0].unread_count, 4);
        assert_eq!(channels[0].last_post, "Announcement");
        assert_eq!(channels[0].followers, 12_480);
        assert_eq!(live.channel_unread_count(), 4);
        // Channel unread is not double-counted in the chat badge.
        assert_eq!(live.unread_badge_count(), 0);
        live.set_channel_muted(channels[0].id, true).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::SetChannelMuted { muted: true, .. })));
        assert_eq!(live.channel_unread_count(), 0);
        live.mark_channel_read(channels[0].id).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::MarkChatRead { .. })));
        assert_eq!(live.channels()[0].unread_count, 0);

        // Community unread derives from subgroup chats.
        live.apply_wire_event(WireEvent::ParticipatingCommunities {
            communities: vec![CommunityOverview {
                jid: COMMUNITY.to_owned(),
                name: Some("Informatika 26".to_owned()),
                description: Some("Announcements".to_owned()),
                participant_count: Some(114),
            }],
        });
        let mut subgroup = live_chat(GROUP, "General", LiveChatKind::Group, 1_700_000_200);
        subgroup.unread = 3;
        subgroup.parent_jid = Some(COMMUNITY.to_owned());
        live.apply_wire_event(WireEvent::ChatUpsert(subgroup));
        let communities = live.communities();
        assert_eq!(communities.len(), 1);
        assert_eq!(communities[0].member_count, 114);
        assert_eq!(communities[0].unread_count, 3);
        live.mark_community_read(communities[0].id).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::MarkChatRead { ref chat_jid }) if chat_jid == GROUP
        ));
        assert_eq!(live.communities()[0].unread_count, 0);

        // Calls: history record plus a missed signal, peer named
        // from the roster.
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            DM,
            "Sarah Miller",
            LiveChatKind::Dm,
            1_700_000_300,
        )));
        live.apply_wire_event(WireEvent::CallHistoryRecord {
            record: CallRecord {
                id: 7,
                call_id: "call-1".to_owned(),
                chat_jid: DM.to_owned(),
                video: true,
                outgoing: false,
                missed: false,
                duration_secs: 754,
                started_at: 1_700_000_000,
            },
        });
        live.apply_wire_event(WireEvent::CallMissed {
            call_id: "call-2".to_owned(),
            chat_jid: DM.to_owned(),
            at: 1_700_000_100,
        });
        let calls = live.calls();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].direction, CallDirection::Missed);
        assert_eq!(calls[0].duration_seconds, None);
        assert_eq!(calls[1].peer, "Sarah Miller");
        assert_eq!(calls[1].kind, CallKind::Video);
        assert_eq!(calls[1].duration_seconds, Some(754));
        assert_eq!(live.missed_call_count(), 1);
    }

    #[test]
    fn call_start_controls_and_end_dispatch_and_settle() {
        let (mut live, cmd_rx, chat_id) = seeded();

        // Start dispatches the wire command exactly and
        // paints nothing until the backend confirms.
        live.start_call(chat_id, true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::StartCall { ref chat_jid, video: true }) if chat_jid == DM
        ));
        assert!(live.drain_events().is_empty(), "dispatch alone adopts no stage");
        // A second start while one stands refuses before
        // anything leaves.
        assert!(live.start_call(chat_id, false).is_err());
        assert!(cmd_rx.try_recv().is_err());

        live.apply_wire_event(WireEvent::CallChanged {
            call_id: "call-9".to_owned(),
            chat_jid: DM.to_owned(),
            phase: WireCallPhase::Ringing,
            seconds: 0,
            reason: None,
        });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::CallPhaseChanged { phase: CallPhase::Ringing, chat_id: Some(id), .. }
                if *id == chat_id
        )));

        // Every in-call control dispatches its wire twin.
        live.set_call_muted(true).unwrap();
        live.set_call_speaker(true).unwrap();
        live.set_call_video(false).unwrap();
        live.set_call_hand_raised(true).unwrap();
        live.send_call_reaction(Some("\u{1f44d}")).unwrap();
        live.send_call_reaction(None).unwrap();
        let sent: Vec<WireCommand> = cmd_rx.try_iter().collect();
        assert!(matches!(sent[0], WireCommand::SetCallMuted { muted: true }));
        assert!(matches!(sent[1], WireCommand::SetCallSpeaker { speaker: true }));
        assert!(matches!(sent[2], WireCommand::SetCallVideo { on: false }));
        assert!(matches!(sent[3], WireCommand::SetCallHandRaised { raised: true }));
        assert!(matches!(
            sent[4],
            WireCommand::SendCallReaction { ref emoji } if emoji == "\u{1f44d}"
        ));
        assert!(matches!(
            sent[5],
            WireCommand::SendCallReaction { ref emoji } if emoji.is_empty()
        ));

        // Confirmations and typed failures translate
        // whole, naming exactly the control that failed.
        live.apply_wire_event(WireEvent::CallAudioState { muted: Some(true), speaker: None });
        live.apply_wire_event(WireEvent::CallAudioFailed {
            control: WireCallAudioControl::Speaker,
            message: "speaker refused".to_owned(),
        });
        live.apply_wire_event(WireEvent::CallControlFailed {
            control: WireCallControl::Hand,
            message: "hand refused".to_owned(),
        });
        live.apply_wire_event(WireEvent::CallVideoState {
            local_on: false,
            remote_on: true,
            local_note: None,
        });
        let events = live.drain_events();
        assert!(events.contains(&PortEvent::CallAudioState { muted: Some(true), speaker: None }));
        assert!(events.iter().any(|event| matches!(
            event,
            PortEvent::CallControlFailed { control: CallControlKind::Speaker, .. }
        )));
        assert!(events.iter().any(|event| matches!(
            event,
            PortEvent::CallControlFailed { control: CallControlKind::Hand, .. }
        )));
        assert!(events.contains(&PortEvent::CallVideoState {
            local_on: false,
            remote_on: true,
            local_note: None,
        }));

        // Active then Ended files the history record
        // from the tracked facts: outgoing video with
        // its talk duration.
        live.apply_wire_event(WireEvent::CallChanged {
            call_id: "call-9".to_owned(),
            chat_jid: DM.to_owned(),
            phase: WireCallPhase::Active,
            seconds: 3,
            reason: None,
        });
        live.end_call().unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::EndCall)));
        live.apply_wire_event(WireEvent::CallChanged {
            call_id: "call-9".to_owned(),
            chat_jid: DM.to_owned(),
            phase: WireCallPhase::Ended,
            seconds: 65,
            reason: None,
        });
        let calls = live.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].peer, "Sarah Miller");
        assert_eq!(calls[0].kind, CallKind::Video);
        assert_eq!(calls[0].direction, CallDirection::Outgoing);
        assert_eq!(calls[0].duration_seconds, Some(65));
        assert!(live
            .drain_events()
            .iter()
            .any(|event| matches!(event, PortEvent::CallHistoryChanged)));

        // A start the backend refuses on the generic
        // error answers ActionFailed and drops the
        // pending adoption.
        live.start_call(chat_id, false).unwrap();
        let _ = cmd_rx.try_recv();
        live.apply_wire_event(WireEvent::Error {
            message: "A call is already in progress.".to_owned(),
        });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::ActionFailed(message) if message.contains("already in progress")
        )));
        live.start_call(chat_id, false).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::StartCall { video: false, .. })));
    }

    #[test]
    fn group_link_and_waiting_room_calls_dispatch_and_settle() {
        let (mut live, cmd_rx, chat_id) = seeded();
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            GROUP,
            "Kelas",
            LiveChatKind::Group,
            1_700_000_400,
        )));
        let group_id =
            live.chats(ChatFilter::All, "").into_iter().find(|chat| chat.is_group()).unwrap().id;
        live.drain_events();

        // Group start, roster, invite, waiting room.
        live.start_group_call(group_id, false).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::StartGroupCall { ref chat_jid, video: false }) if chat_jid == GROUP
        ));
        live.apply_wire_event(WireEvent::CallChanged {
            call_id: "call-g".to_owned(),
            chat_jid: GROUP.to_owned(),
            phase: WireCallPhase::Ringing,
            seconds: 0,
            reason: None,
        });
        live.apply_wire_event(WireEvent::CallParticipants {
            participants: vec![backend::CallParticipant {
                jid: DM.to_owned(),
                state: "connected".to_owned(),
                hand_raised: true,
                sharing: false,
            }],
        });
        let events = live.drain_events();
        assert!(events.iter().any(|event| matches!(
            event,
            PortEvent::CallParticipants(roster)
                if roster.len() == 1
                    && roster[0].name.as_deref() == Some("Sarah Miller")
                    && roster[0].chat_id == Some(chat_id)
                    && roster[0].hand_raised
        )));
        let address = live.invite_call_participant(chat_id).unwrap();
        assert_eq!(address, DM);
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::InviteCallParticipant { ref jid }) if jid == DM
        ));
        live.apply_wire_event(WireEvent::CallWaitingRoom {
            is_admin: true,
            approval_required: true,
            users: vec![backend::CallWaitingUser {
                jid: "10000000002@s.whatsapp.net".to_owned(),
                phone: Some("10000000002".to_owned()),
            }],
        });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::CallWaitingRoom { is_admin: true, approval_required: true, users }
                if users.len() == 1 && users[0].phone.as_deref() == Some("10000000002")
        )));
        live.admit_waiting_user("10000000002@s.whatsapp.net").unwrap();
        live.deny_waiting_user("10000000003@s.whatsapp.net").unwrap();
        live.set_call_approval(false).unwrap();
        let sent: Vec<WireCommand> = cmd_rx.try_iter().collect();
        assert!(matches!(sent[0], WireCommand::AdmitWaitingUser { .. }));
        assert!(matches!(sent[1], WireCommand::DenyWaitingUser { .. }));
        assert!(matches!(sent[2], WireCommand::SetCallApproval { enabled: false }));
        live.apply_wire_event(WireEvent::CallChanged {
            call_id: "call-g".to_owned(),
            chat_jid: GROUP.to_owned(),
            phase: WireCallPhase::Ended,
            seconds: 0,
            reason: None,
        });
        live.drain_events();

        // Link create, preview and join dispatch and
        // settle; the creator name resolves through the
        // roster, never the raw address.
        live.create_call_link(true).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::CreateCallLink { video: true })));
        live.apply_wire_event(WireEvent::CallLinkCreated {
            url: "https://call.whatsapp.com/video/abc".to_owned(),
            video: true,
        });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::CallLinkCreated { url, video: true } if url.ends_with("/abc")
        )));
        live.preview_call_link("https://call.whatsapp.com/video/abc").unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::PreviewCallLink { .. })));
        live.apply_wire_event(WireEvent::CallLinkPreview {
            url: "https://call.whatsapp.com/video/abc".to_owned(),
            creator_jid: DM.to_owned(),
            video: true,
            waiting_room: true,
        });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::CallLinkPreview(preview)
                if preview.creator_name.as_deref() == Some("Sarah Miller")
                    && preview.video
                    && preview.waiting_room
        )));
        live.join_call_link("https://call.whatsapp.com/video/abc", true).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::JoinCallLink { video: true, .. })));
        live.apply_wire_event(WireEvent::CallChanged {
            call_id: "call-l".to_owned(),
            chat_jid: String::new(),
            phase: WireCallPhase::Connecting,
            seconds: 0,
            reason: None,
        });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::CallPhaseChanged { phase: CallPhase::Connecting, chat_id: None, .. }
        )));
        // A link call files no history record.
        let before = live.calls().len();
        live.apply_wire_event(WireEvent::CallChanged {
            call_id: "call-l".to_owned(),
            chat_jid: String::new(),
            phase: WireCallPhase::Ended,
            seconds: 0,
            reason: Some("The host did not let you in.".to_owned()),
        });
        assert_eq!(live.calls().len(), before);
        live.drain_events();

        // Incoming, decline: the entry is incoming,
        // never missed.
        live.apply_wire_event(WireEvent::IncomingCall {
            call_id: "call-i".to_owned(),
            chat_jid: DM.to_owned(),
            video: false,
            group_jid: None,
        });
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::IncomingCall { chat_id: id, video: false, group: false, .. }
                if *id == chat_id
        )));
        live.reject_call().unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::RejectCall)));
        live.apply_wire_event(WireEvent::CallChanged {
            call_id: "call-i".to_owned(),
            chat_jid: DM.to_owned(),
            phase: WireCallPhase::Ended,
            seconds: 0,
            reason: None,
        });
        let declined = live.calls().into_iter().find(|call| call.peer == "Sarah Miller").unwrap();
        assert_eq!(declined.direction, CallDirection::Incoming);
        assert_eq!(live.missed_call_count(), 0);
        live.drain_events();

        // Answered elsewhere while ringing: incoming,
        // not missed, and the stage event forwards.
        live.apply_wire_event(WireEvent::IncomingCall {
            call_id: "call-e".to_owned(),
            chat_jid: DM.to_owned(),
            video: true,
            group_jid: None,
        });
        live.drain_events();
        live.apply_wire_event(WireEvent::CallEndedElsewhere {
            call_id: "call-e".to_owned(),
            chat_jid: DM.to_owned(),
            answered: true,
            at: 1_700_000_900,
        });
        assert!(live
            .drain_events()
            .iter()
            .any(|event| matches!(event, PortEvent::CallEndedElsewhere { answered: true, .. })));
        assert_eq!(live.missed_call_count(), 0);

        // The history retry repaints from the standing
        // history; no wire fetch exists to dispatch.
        live.request_call_history().unwrap();
        assert!(cmd_rx.try_recv().is_err());
        assert!(live
            .drain_events()
            .iter()
            .any(|event| matches!(event, PortEvent::CallHistoryChanged)));
    }

    #[test]
    fn new_status_post_signal_separates_history_redelivery_media_and_seen() {
        let (mut live, _cmd_rx) = manual();
        live.connected_at = Some(1_700_000_000);
        let status = |id: &str, timestamp: i64, from_me: bool| WireEvent::StatusReceived {
            status: Box::new(LiveStatus {
                id: id.to_owned(),
                author_jid: DM.to_owned(),
                author_name: Some("Sarah Miller".to_owned()),
                body: "studio light".to_owned(),
                timestamp,
                from_me,
                kind: LiveMessageKind::Text,
                background_argb: None,
                reactions: Vec::new(),
                my_reaction: None,
                photo_ref: None,
                photo_thumbnail: None,
                video_ref: None,
                video_thumbnail: None,
                poster_ref: None,
                video_width: None,
                video_height: None,
            }),
        };
        let received = |live: &mut LiveBackend| {
            live.drain_events()
                .into_iter()
                .filter_map(|event| match event {
                    PortEvent::StatusReceived { status, live } => Some((status.caption, live)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        // Catch-up stamped before the connection is a new
        // held post but never live news.
        live.apply_wire_event(status("old1", 1_699_999_900, false));
        assert_eq!(received(&mut live), vec![("studio light".to_owned(), false)]);
        // A post stamped at or after the connection is live.
        live.apply_wire_event(status("new1", 1_700_000_300, false));
        assert_eq!(received(&mut live), vec![("studio light".to_owned(), true)]);
        // A redelivery of a held id is not a new post.
        live.apply_wire_event(status("new1", 1_700_000_300, false));
        assert!(received(&mut live).is_empty());
        // Media bytes landing and a seen receipt ride
        // their own events, never the new-post signal.
        live.apply_wire_event(WireEvent::PhotoBytes {
            chat_jid: STATUS_BROADCAST_JID.to_owned(),
            message_id: "new1".to_owned(),
            bytes: vec![0xff, 0xd8, 1],
        });
        live.apply_wire_event(WireEvent::Receipt {
            chat_jid: STATUS_BROADCAST_JID.to_owned(),
            message_ids: vec!["new1".to_owned()],
            kind: ReceiptKind::ReadSelf,
            at: 1_700_000_400,
            actor: None,
        });
        let events = live.drain_events();
        assert!(events.iter().any(|event| matches!(event, PortEvent::StatusChanged(_))));
        assert!(events.iter().any(|event| matches!(event, PortEvent::StatusSeen(_))));
        assert!(
            !events.iter().any(|event| matches!(event, PortEvent::StatusReceived { .. })),
            "media and seen never read as a new post"
        );
        // An own post is never feed news.
        live.apply_wire_event(status("mine1", 1_700_000_500, true));
        assert!(received(&mut live).is_empty());
    }

    #[test]
    fn own_status_files_apart_from_the_feed() {
        let (mut live, cmd_rx) = manual();
        let own_status = |id: &str, body: &str, timestamp: i64| WireEvent::StatusReceived {
            status: Box::new(LiveStatus {
                id: id.to_owned(),
                author_jid: "10000000000@s.whatsapp.net".to_owned(),
                author_name: None,
                body: body.to_owned(),
                timestamp,
                from_me: true,
                kind: LiveMessageKind::Text,
                background_argb: None,
                reactions: Vec::new(),
                my_reaction: None,
                photo_ref: None,
                photo_thumbnail: None,
                video_ref: None,
                video_thumbnail: None,
                poster_ref: None,
                video_width: None,
                video_height: None,
            }),
        };
        live.apply_wire_event(own_status("mine1", "first", 1_700_000_300));
        live.apply_wire_event(own_status("mine2", "second", 1_700_000_400));

        assert!(live.statuses().is_empty());
        assert_eq!(live.unseen_status_count(), 0);
        let own = live.own_statuses();
        assert_eq!(own.len(), 2);
        // Newest first, flagged own, authored by this account.
        assert_eq!(own[0].caption, "second");
        assert!(own.iter().all(|status| status.own && status.author == "You"));
        assert!(live
            .drain_events()
            .iter()
            .all(|event| matches!(event, PortEvent::OwnStatusChanged(_))));
        // The snapshot carries own statuses beside the feed.
        assert_eq!(live.snapshot().own_statuses().len(), 2);
        assert!(live.snapshot().statuses().is_empty());
        // Marking an own status seen is not a feed receipt.
        assert_eq!(live.mark_status_seen(own[0].id), Err(BackendError::UnknownStatus(own[0].id)));
        assert!(cmd_rx.try_recv().is_err());
        // Deleting an own status removes only it, with its event.
        live.apply_wire_event(WireEvent::StatusDeleted { message_id: "mine2".to_owned() });
        assert_eq!(live.own_statuses().len(), 1);
        assert_eq!(live.drain_events(), vec![PortEvent::OwnStatusDeleted(own[0].id)]);
    }

    #[test]
    fn status_reply_viewers_and_tallies_wire_through_the_broadcast() {
        const BIMO: &str = "10000000002@s.whatsapp.net";
        let (mut live, cmd_rx, chat_id) = seeded();
        let status =
            |id: &str, author: &str, name: Option<&str>, from_me: bool| WireEvent::StatusReceived {
                status: Box::new(LiveStatus {
                    id: id.to_owned(),
                    author_jid: author.to_owned(),
                    author_name: name.map(str::to_owned),
                    body: "studio light".to_owned(),
                    timestamp: 1_700_000_300,
                    from_me,
                    kind: LiveMessageKind::Text,
                    background_argb: None,
                    reactions: Vec::new(),
                    my_reaction: None,
                    photo_ref: None,
                    photo_thumbnail: None,
                    video_ref: None,
                    video_thumbnail: None,
                    poster_ref: None,
                    video_width: None,
                    video_height: None,
                }),
            };
        live.apply_wire_event(status("st1", DM, Some("Sarah Miller"), false));
        live.apply_wire_event(status("mine1", "10000000000@s.whatsapp.net", None, true));
        let feed_id = live.statuses()[0].id;
        live.drain_events();

        // The reply dispatches a cross-chat quoted send
        // to the author and files the Sending echo there.
        let echo_id = live.reply_to_status(feed_id, "  nice  ").unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::SendText { chat_jid, send_id, body, quoted, .. }) => {
                assert_eq!(chat_jid, DM);
                assert!(send_id.is_some());
                assert_eq!(body, "nice");
                let quoted = quoted.unwrap();
                assert_eq!(quoted.message_id, "st1");
                assert_eq!(quoted.sender_jid.as_deref(), Some(DM));
                assert_eq!(quoted.excerpt, "studio light");
                assert_eq!(quoted.remote_jid.as_deref(), Some(STATUS_BROADCAST_JID));
            }
            other => panic!("expected quoted status reply, got {other:?}"),
        }
        let landed = live.messages(chat_id).unwrap();
        assert_eq!(landed.last().unwrap().id, echo_id);
        assert_eq!(landed.last().unwrap().status, MessageStatus::Sending);
        assert_eq!(live.reply_to_status(feed_id, " "), Err(BackendError::EmptyMessage));
        assert!(cmd_rx.try_recv().is_err());

        // A broadcast read receipt names a viewer of my
        // status; a repeat refreshes, an older replay
        // never moves the time back, and no chat receipt
        // leaks from the broadcast.
        let receipt =
            |kind: ReceiptKind, actor: Option<&str>, at: i64, id: &str| WireEvent::Receipt {
                chat_jid: STATUS_BROADCAST_JID.to_owned(),
                message_ids: vec![id.to_owned()],
                kind,
                at,
                actor: actor.map(str::to_owned),
            };
        live.apply_wire_event(receipt(ReceiptKind::Read, Some(DM), 1_700_000_600, "mine1"));
        live.apply_wire_event(receipt(ReceiptKind::Read, Some(BIMO), 1_700_000_660, "mine1"));
        live.apply_wire_event(receipt(ReceiptKind::Read, Some(DM), 1_700_000_540, "mine1"));
        live.apply_wire_event(receipt(ReceiptKind::Delivered, Some(DM), 1_700_000_720, "mine1"));
        let own = live.own_statuses();
        assert_eq!(own[0].viewers.len(), 2);
        assert_eq!(own[0].viewers[0].address, DM);
        assert_eq!(own[0].viewers[0].viewed_at, minutes(1_700_000_600));
        assert!(live
            .drain_events()
            .iter()
            .any(|event| matches!(event, PortEvent::OwnStatusChanged(_))));

        // Other actors' reactions tally per actor: a
        // change replaces, an empty emoji clears, and my
        // own heart never enters the tally.
        let react = |actor: &str, emoji: &str| WireEvent::ReactionUpdate {
            chat_jid: STATUS_BROADCAST_JID.to_owned(),
            message_id: "mine1".to_owned(),
            actor: actor.to_owned(),
            emoji: emoji.to_owned(),
        };
        live.apply_wire_event(react(DM, "\u{2764}"));
        live.apply_wire_event(react(BIMO, "\u{2764}"));
        live.apply_wire_event(react(BIMO, "\u{1f525}"));
        assert_eq!(
            live.own_statuses()[0].reactions,
            vec![("\u{2764}".to_owned(), 1), ("\u{1f525}".to_owned(), 1)]
        );
        live.apply_wire_event(react(DM, ""));
        assert_eq!(live.own_statuses()[0].reactions, vec![("\u{1f525}".to_owned(), 1)]);

        // A read-self receipt is my view from another
        // device: the feed status counts as seen and the
        // once-guard sends no second receipt.
        assert_eq!(live.unseen_status_count(), 1);
        live.apply_wire_event(receipt(ReceiptKind::ReadSelf, None, 1_700_000_780, "st1"));
        assert_eq!(live.unseen_status_count(), 0);
        assert!(live.drain_events().contains(&PortEvent::StatusSeen(feed_id)));
        live.mark_status_seen(feed_id).unwrap();
        assert!(cmd_rx.try_recv().is_err());
    }

    #[test]
    fn status_post_privacy_mute_delete_and_media_fetch_dispatch_exactly() {
        const BIMO: &str = "10000000002@s.whatsapp.net";
        let (mut live, cmd_rx, _chat_id) = seeded();
        live.apply_wire_event(WireEvent::SavedContacts {
            contacts: vec![
                backend::SavedContact {
                    jid: DM.to_owned(),
                    name: "Sarah Miller".to_owned(),
                    alt_jids: vec!["999@lid".to_owned()],
                },
                backend::SavedContact {
                    jid: BIMO.to_owned(),
                    name: "Bimo".to_owned(),
                    alt_jids: Vec::new(),
                },
            ],
        });
        // Picker set: the DM partner first, the saved
        // contact the roster does not name after.
        let contacts = live.status_contacts();
        assert_eq!(contacts.len(), 2);
        assert_eq!(contacts[0].id, DM);
        assert!(contacts[0].chat_id.is_some());
        assert_eq!(contacts[1].id, BIMO);
        assert!(contacts[1].chat_id.is_none());
        live.drain_events();

        // A privacy state without the audience keys asks
        // once; the answer adopts the record, its list
        // resolved from the LID form to the person.
        live.apply_wire_event(WireEvent::PrivacyState(BTreeMap::new()));
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchStatusPrivacy)));
        live.apply_wire_event(WireEvent::PrivacyState(BTreeMap::new()));
        assert!(cmd_rx.try_recv().is_err(), "fetch-once, never a loop");
        let mut state = BTreeMap::new();
        state.insert("statusprivacy".to_owned(), "except".to_owned());
        state.insert("statusprivacy_list".to_owned(), "999@lid".to_owned());
        state.insert("statusprivacy_share_fb".to_owned(), "true".to_owned());
        live.apply_wire_event(WireEvent::PrivacyState(state));
        let record = live.status_audience().unwrap();
        assert_eq!(record.mode, StatusAudienceMode::Except);
        assert_eq!(record.list, vec![DM.to_owned()]);
        assert!(record.share_facebook);
        live.drain_events();

        // Text post: audience is the saved contacts minus
        // the exception, privacy spelling denylist.
        live.post_text_status("  Halo  ", 0xff21_c063, 2).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::PostTextStatus {
                text,
                recipients,
                privacy,
                background_argb,
                font,
            }) => {
                assert_eq!(text, "Halo");
                assert_eq!(recipients, vec![BIMO.to_owned()]);
                assert_eq!(privacy, "denylist");
                assert_eq!(background_argb, 0xff21_c063);
                assert_eq!(font, 2);
            }
            other => panic!("expected PostTextStatus, got {other:?}"),
        }
        assert!(live.own_statuses().is_empty(), "nothing files before the answer");
        live.apply_wire_event(WireEvent::StatusPosted {
            text: "Halo".to_owned(),
            message_id: "post1".to_owned(),
        });
        let own = live.own_statuses();
        assert_eq!(own.len(), 1);
        assert_eq!(own[0].kind, StatusKind::Text { background_argb: Some(0xff21_c063), font: 0 });
        assert!(live.drain_events().iter().any(
            |event| matches!(event, PortEvent::StatusPosted(status) if status.caption == "Halo")
        ));

        // Delete fans out to the post's own audience and
        // removes nothing until confirmed.
        live.delete_status(own[0].id).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::DeleteStatus { message_id, recipients }) => {
                assert_eq!(message_id, "post1");
                assert_eq!(recipients, vec![BIMO.to_owned()]);
            }
            other => panic!("expected DeleteStatus, got {other:?}"),
        }
        assert_eq!(live.own_statuses().len(), 1);
        live.apply_wire_event(WireEvent::StatusDeleteFailed {
            message_id: "post1".to_owned(),
            message: "could not delete".to_owned(),
        });
        assert_eq!(live.own_statuses().len(), 1, "failure keeps the update");
        assert!(live.drain_events().iter().any(|event| matches!(
            event,
            PortEvent::StatusDeleteFailed { message, .. } if message == "could not delete"
        )));
        live.delete_status(own[0].id).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::DeleteStatus { .. })));
        live.apply_wire_event(WireEvent::StatusDeleted { message_id: "post1".to_owned() });
        assert!(live.own_statuses().is_empty());
        live.drain_events();

        // Privacy write: dispatch first, list resolved,
        // the unnamed cross-post flag preserved as None.
        live.set_status_privacy(
            StatusAudienceMode::ShareWith,
            &["999@lid".to_owned()],
            None,
            Some(true),
        )
        .unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::SetStatusPrivacy { mode, jids, share_to_fb, share_to_ig }) => {
                assert_eq!(mode, "share_with");
                assert_eq!(jids, vec![DM.to_owned()]);
                assert_eq!(share_to_fb, None);
                assert_eq!(share_to_ig, Some(true));
            }
            other => panic!("expected SetStatusPrivacy, got {other:?}"),
        }
        let record = live.status_audience().unwrap();
        assert_eq!(record.mode, StatusAudienceMode::ShareWith);
        assert!(record.share_facebook, "the standing flag survives");
        assert!(record.share_instagram);
        live.drain_events();

        // Media post to the share list, allowlist spelling,
        // bytes and thumbnail exact.
        live.post_media_status(&OutgoingStatusMedia {
            video: false,
            data: vec![0xff, 0xd8, 0xff, 1],
            mime: "image/jpeg".to_owned(),
            caption: "Foto".to_owned(),
            thumbnail: vec![0xff, 0xd8, 0xff, 2],
            seconds: 0,
        })
        .unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::PostMediaStatus {
                kind,
                data,
                mime,
                caption,
                thumbnail,
                seconds,
                recipients,
                privacy,
            }) => {
                assert_eq!(kind, MediaKind::Photo);
                assert_eq!(data, vec![0xff, 0xd8, 0xff, 1]);
                assert_eq!(mime, "image/jpeg");
                assert_eq!(caption, "Foto");
                assert_eq!(thumbnail, vec![0xff, 0xd8, 0xff, 2]);
                assert_eq!(seconds, 0);
                assert_eq!(recipients, vec![DM.to_owned()]);
                assert_eq!(privacy, "allowlist");
            }
            other => panic!("expected PostMediaStatus, got {other:?}"),
        }
        live.apply_wire_event(WireEvent::StatusMediaPosted {
            status: Box::new(LiveStatus {
                id: "post2".to_owned(),
                author_jid: "10000000000@s.whatsapp.net".to_owned(),
                author_name: None,
                body: "Foto".to_owned(),
                timestamp: 1_700_000_500,
                from_me: true,
                kind: LiveMessageKind::Media {
                    media: MediaKind::Photo,
                    caption: "Foto".to_owned(),
                    seconds: 0,
                    size_bytes: 4,
                },
                background_argb: None,
                reactions: Vec::new(),
                my_reaction: None,
                photo_ref: None,
                photo_thumbnail: Some(vec![0xff, 0xd8, 0xff, 2]),
                video_ref: None,
                video_thumbnail: None,
                poster_ref: None,
                video_width: None,
                video_height: None,
            }),
        });
        let own = live.own_statuses();
        assert_eq!(own.len(), 1);
        assert_eq!(own[0].kind, StatusKind::Photo);
        assert_eq!(
            own[0].media_bytes.as_deref(),
            Some(&[0xff, 0xd8, 0xff, 1][..]),
            "the posted bytes are the local copy"
        );
        live.drain_events();

        // A refused post settles as its own event.
        live.apply_wire_event(WireEvent::StatusPostFailed { message: "post refused".to_owned() });
        assert!(live
            .drain_events()
            .contains(&PortEvent::StatusPostFailed("post refused".to_owned())));

        // Feed photo: mute dispatch and mirror, media
        // fetch, failure, retry-only re-ask, bytes land.
        live.apply_wire_event(WireEvent::StatusReceived {
            status: Box::new(LiveStatus {
                id: "st-photo".to_owned(),
                author_jid: BIMO.to_owned(),
                author_name: Some("Bimo".to_owned()),
                body: String::new(),
                timestamp: 1_700_000_600,
                from_me: false,
                kind: LiveMessageKind::Media {
                    media: MediaKind::Photo,
                    caption: "trail".to_owned(),
                    seconds: 0,
                    size_bytes: 10,
                },
                background_argb: None,
                reactions: Vec::new(),
                my_reaction: None,
                photo_ref: None,
                photo_thumbnail: Some(vec![0xff, 0xd8, 0xff, 3]),
                video_ref: None,
                video_thumbnail: None,
                poster_ref: None,
                video_width: None,
                video_height: None,
            }),
        });
        let feed = live.statuses();
        assert_eq!(feed.len(), 1);
        assert_eq!(feed[0].author_address, BIMO);
        assert_eq!(feed[0].media_fetch, StatusMediaFetch::Idle);
        live.set_status_author_muted(BIMO, true).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::SetStatusMute { author_jid, muted }) => {
                assert_eq!(author_jid, BIMO);
                assert!(muted);
            }
            other => panic!("expected SetStatusMute, got {other:?}"),
        }
        assert!(live.statuses()[0].author_muted);
        live.drain_events();

        live.fetch_status_media(feed[0].id, false).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::FetchPhoto { chat_jid, message_id, photo_ref }) => {
                assert_eq!(chat_jid, STATUS_BROADCAST_JID);
                assert_eq!(message_id, "st-photo");
                assert!(photo_ref.is_none());
            }
            other => panic!("expected FetchPhoto, got {other:?}"),
        }
        live.fetch_status_media(feed[0].id, false).unwrap();
        assert!(cmd_rx.try_recv().is_err(), "in flight asks nothing again");
        live.apply_wire_event(WireEvent::PhotoFetchFailed {
            chat_jid: STATUS_BROADCAST_JID.to_owned(),
            message_id: "st-photo".to_owned(),
            message: "gone".to_owned(),
        });
        assert_eq!(live.statuses()[0].media_fetch, StatusMediaFetch::Failed);
        live.fetch_status_media(feed[0].id, false).unwrap();
        assert!(cmd_rx.try_recv().is_err(), "only the retry gesture re-asks");
        live.fetch_status_media(feed[0].id, true).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchPhoto { .. })));
        live.apply_wire_event(WireEvent::PhotoBytes {
            chat_jid: STATUS_BROADCAST_JID.to_owned(),
            message_id: "st-photo".to_owned(),
            bytes: vec![0xff, 0xd8, 0xff, 9],
        });
        let feed = live.statuses();
        assert_eq!(feed[0].media_fetch, StatusMediaFetch::Ready);
        assert_eq!(feed[0].media_bytes.as_deref(), Some(&[0xff, 0xd8, 0xff, 9][..]));

        // Forward and download dispatch from the
        // broadcast address, dispatch only: no local copy
        // files here, the upsert and the saved notice
        // settle them.
        let target = live.status_contacts()[0].chat_id.unwrap();
        live.forward_status(feed[0].id, target).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::ForwardMessage { from_chat_jid, message_id, to_chat_jid }) => {
                assert_eq!(from_chat_jid, STATUS_BROADCAST_JID);
                assert_eq!(message_id, "st-photo");
                assert_eq!(to_chat_jid, DM);
            }
            other => panic!("expected ForwardMessage, got {other:?}"),
        }
        live.download_status_media(feed[0].id).unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::DownloadMedia { chat_jid, message_id, document_ref }) => {
                assert_eq!(chat_jid, STATUS_BROADCAST_JID);
                assert_eq!(message_id, "st-photo");
                assert!(document_ref.is_none());
            }
            other => panic!("expected DownloadMedia, got {other:?}"),
        }
        // Unknown status and unknown chat refuse with
        // nothing on the wire.
        assert!(live.forward_status(StatusId(99), target).is_err());
        assert!(live.download_status_media(StatusId(99)).is_err());
        assert!(cmd_rx.try_recv().is_err(), "refusals send nothing");
    }

    #[test]
    fn privacy_broadcast_and_date_search_dispatch_exactly() {
        let (mut live, cmd_rx) = manual();
        // Privacy state with a confirmed exception list.
        let mut state = BTreeMap::new();
        state.insert("last".to_owned(), "contact_blacklist".to_owned());
        state.insert("last_exceptions".to_owned(), "111@s.whatsapp.net".to_owned());
        state.insert("profile".to_owned(), "contacts".to_owned());
        live.apply_wire_event(WireEvent::PrivacyState(state));
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchStatusPrivacy)));
        let records = live.privacy_records();
        let last = records.iter().find(|r| r.category == PrivacyCategory::LastSeen).unwrap();
        assert_eq!(last.value, "contact_blacklist");
        assert_eq!(last.exceptions, vec!["111@s.whatsapp.net".to_owned()]);
        assert!(live.drain_events().contains(&PortEvent::PrivacyChanged));

        // Plain audience write dispatches SetPrivacy first.
        live.set_privacy_value(PrivacyCategory::ProfilePhoto, "all").unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetPrivacy { ref category, ref value })
                if category == "profile" && value == "all"
        ));
        // Exception toggle dispatches the whole list.
        live.set_privacy_exceptions(
            PrivacyCategory::LastSeen,
            &["111@s.whatsapp.net".to_owned(), "222@s.whatsapp.net".to_owned()],
        )
        .unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::SetPrivacyExceptions { category, jids }) => {
                assert_eq!(category, "last");
                assert_eq!(jids.len(), 2);
            }
            other => panic!("expected SetPrivacyExceptions, got {other:?}"),
        }
        assert!(live.set_privacy_exceptions(PrivacyCategory::Calls, &[]).is_err());
        assert!(cmd_rx.try_recv().is_err(), "refused category sends nothing");

        // Broadcast: the roster list reads whole, every
        // write refuses with nothing on the wire.
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            "1234567890@broadcast",
            "Family list",
            LiveChatKind::Broadcast,
            1_700_000_000,
        )));
        let lists = live.broadcast_lists();
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0].name, "Family list");
        assert_eq!(lists[0].recipient_count, None);
        let chat_id = lists[0].chat_id.unwrap();
        assert!(live.create_broadcast_list("A", &["1".to_owned()]).is_err());
        assert!(live.update_broadcast_list(&lists[0].id, "A", &["1".to_owned()]).is_err());
        assert!(live.delete_broadcast_list(&lists[0].id).is_err());
        assert!(live.send_broadcast_message(chat_id, "halo").is_err());
        assert!(cmd_rx.try_recv().is_err(), "broadcast writes send nothing");

        // Date search over the session cache.
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            "111@s.whatsapp.net",
            "Alya",
            LiveChatKind::Dm,
            1_700_000_000,
        )));
        let day = minutes(1_700_000_000).div_euclid(24 * 60);
        assert!(live.search_messages_on("", Some(day)).is_empty());
        assert!(live.search_messages_on("halo", Some(day)).is_empty());
    }

    #[test]
    fn settings_round_trip_through_profile_and_privacy() {
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::OwnProfile(backend::OwnProfile {
            name: "Rifan".to_owned(),
            jid: "10000000000@s.whatsapp.net".to_owned(),
            lid: String::new(),
            about: "Hey there".to_owned(),
            username: None,
            photo: None,
        }));
        let mut privacy = BTreeMap::new();
        privacy.insert("last".to_owned(), "contacts".to_owned());
        privacy.insert("readreceipts".to_owned(), "none".to_owned());
        live.apply_wire_event(WireEvent::PrivacyState(privacy));
        // No audience keys in that state: the status
        // privacy fetch asks once.
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchStatusPrivacy)));
        let settings = live.settings();
        assert_eq!(settings.profile_name, "Rifan");
        assert_eq!(settings.about, "Hey there");
        assert_eq!(settings.last_seen_privacy, Privacy::MyContacts);
        assert!(!settings.read_receipts);

        let mut changed = settings;
        changed.profile_name = "Rifan T".to_owned();
        changed.last_seen_privacy = Privacy::Nobody;
        changed.read_receipts = true;
        changed.theme = crate::model::Theme::Light;
        live.update_settings(changed).unwrap();
        // Privacy writes lead the profile save: the
        // app-state and privacy fields settle before
        // the profile dispatch closes the write.
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetPrivacy { ref category, ref value })
                if category == "last" && value == "none"
        ));
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetPrivacy { ref category, ref value })
                if category == "readreceipts" && value == "all"
        ));
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::UpdateOwnProfile { name: Some(ref name), .. }) if name == "Rifan T"
        ));
        // Theme is a local preference: stored, no wire command.
        assert_eq!(live.settings().theme, crate::model::Theme::Light);
        assert!(cmd_rx.try_recv().is_err());
    }

    #[test]
    fn local_settings_persist_through_the_slot_document() {
        let dir = std::env::temp_dir()
            .join(format!("whatnext-gpui-settings-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(
            &path,
            r#"{"theme":"Light","enter_sends":false,"animated_autoplay":false,"keep_archived":false,"notify_preview":true,"notify_status":true,"notifications_enabled":false,"update_last_check":12345,"update_auto_check":false,"auto_download_photos":"never","future_key":7}"#,
        )
        .unwrap();
        let (live, cmd_rx) = manual();
        let mut live = live.with_settings_file(path.clone());
        let settings = live.settings();
        assert_eq!(settings.theme, crate::model::Theme::Light);
        assert!(!settings.enter_to_send);
        assert!(!settings.animated_autoplay, "a stored autoplay choice wins");
        assert!(Settings::default().animated_autoplay, "an absent key defaults on");
        assert!(!settings.keep_chats_archived);
        assert!(settings.message_preview_in_notifications);
        assert!(settings.notify_status);
        // Absent keys take the egui fallbacks. A stored
        // retired master value gates nothing: the
        // category switches stand as written.
        assert!(settings.notify_messages);
        assert_eq!(settings.update_last_check, 12345);
        assert_eq!(settings.auto_download_photos, MediaAutoDownload::Never);
        assert!(!settings.update_auto_check);
        // Tray residence rests on, autostart rests off.
        assert!(settings.tray_residence);
        assert!(!settings.autostart);

        let mut changed = settings;
        changed.theme = crate::model::Theme::Dark;
        changed.enter_to_send = true;
        changed.animated_autoplay = true;
        changed.notify_groups = false;
        changed.update_last_check = 67890;
        changed.update_auto_check = true;
        changed.auto_download_photos = MediaAutoDownload::WifiAndMobile;
        changed.tray_residence = false;
        changed.autostart = true;
        changed.custom_theme = core::theme::CustomTheme {
            enabled: true,
            accent: core::theme::AccentChoice::Purple,
            gradient_enabled: true,
            gradient_from: "#7C3AED".to_owned(),
            gradient_to: "#DB2777".to_owned(),
            radius_scale_x100: 150,
            ..core::theme::CustomTheme::default()
        };
        changed.chat_wallpaper = "photo".to_owned();
        changed.wallpaper_photo = Some(std::sync::Arc::from(vec![0xff, 0xd8, 0xff]));
        live.update_settings(changed).unwrap();
        // Local preferences never ride the wire.
        assert!(cmd_rx.try_recv().is_err());
        let doc: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(doc["theme"], "Dark");
        assert_eq!(doc["enter_sends"], true);
        assert_eq!(doc["animated_autoplay"], true);
        assert_eq!(doc["notify_groups"], false);
        assert!(doc.get("notifications_enabled").is_none(), "the retired master key leaves");
        assert_eq!(doc["keep_archived"], false);
        assert_eq!(doc["update_last_check"], 67890);
        assert_eq!(doc["update_auto_check"], true);
        assert_eq!(doc["auto_download_photos"], "wifi_and_mobile");
        assert_eq!(doc["tray_residence"], false);
        assert_eq!(doc["autostart"], true);
        assert_eq!(doc["custom_theme"]["gradient_from"], "#7C3AED");
        assert_eq!(doc["custom_theme"]["radius_scale_x100"], 150);
        assert_eq!(doc["chat_wallpaper"], "photo");
        // The photo bytes ride beside the document, not in it.
        assert_eq!(std::fs::read(dir.join("wallpaper.jpg")).unwrap(), vec![0xff, 0xd8, 0xff]);
        // A newer build's key survives the merge.
        assert_eq!(doc["future_key"], 7);

        // The lock code verifier persists as salt and
        // digest only, never the code, and app lock
        // needs the verifier to count.
        let mut locked = live.settings();
        locked.lock_code = core::lockcode::LockCode::try_new("2468");
        locked.app_lock_enabled = true;
        live.update_settings(locked).unwrap();
        assert!(cmd_rx.try_recv().is_err(), "the verifier never rides the wire");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("2468"), "the code itself is never stored");
        let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(doc["app_lock_enabled"], true);
        assert!(doc["lock_salt"].as_str().is_some_and(|salt| salt.len() == 32));
        assert!(doc["lock_hash"].as_str().is_some_and(|hash| hash.len() == 64));

        // A fresh adapter over the same document reads
        // the standing values back.
        let (fresh, _cmd_rx) = manual();
        let fresh = fresh.with_settings_file(path);
        assert_eq!(fresh.settings().theme, crate::model::Theme::Dark);
        assert!(!fresh.settings().keep_chats_archived, "the keep-archived choice round-trips");
        assert!(!fresh.settings().notify_groups);
        assert!(fresh.settings().animated_autoplay);
        assert_eq!(fresh.settings().update_last_check, 67890);
        assert!(fresh.settings().update_auto_check);
        assert_eq!(fresh.settings().auto_download_photos, MediaAutoDownload::WifiAndMobile);
        assert!(fresh.settings().app_lock_enabled);
        assert!(fresh.settings().custom_theme.enabled);
        assert_eq!(fresh.settings().custom_theme.gradient_to, "#DB2777");
        assert_eq!(fresh.settings().chat_wallpaper, "photo");
        assert_eq!(
            fresh.settings().wallpaper_photo.as_deref(),
            Some([0xff, 0xd8, 0xff].as_slice())
        );
        assert!(!fresh.settings().tray_residence, "a stored tray choice wins");
        assert!(fresh.settings().autostart);
        assert!(
            fresh.settings().lock_code.as_ref().is_some_and(|code| code.verify("2468")),
            "the standing verifier reads back and verifies"
        );
        assert!(
            fresh.settings().lock_code.as_ref().is_some_and(|code| !code.verify("0000")),
            "a wrong code does not verify"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn batch28_settings_wire_persist_and_adopt() {
        let dir = std::env::temp_dir()
            .join(format!("whatnext-gpui-settings28-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(
            &path,
            r#"{"theme":"Auto","link_previews":false,"default_ephemeral_secs":604800,"chat_doodle":false,"font_size":18,"replace_emoticons":false,"spell_check":false,"spell_personal":["whatNext"],"notify_outgoing_sound":true,"language":"id","advanced_render_scale":125,"advanced_frame_cap":60,"advanced_animations":false,"advanced_debug":true,"advanced_media_cap":2048,"advanced_cache_scale":200,"auto_download_audio":"never","auto_download_videos":"wifi","auto_download_documents":"wifi_and_mobile"}"#,
        )
        .unwrap();
        let (live, cmd_rx) = manual();
        let mut live = live.with_settings_file(path.clone());
        let settings = live.settings();
        assert!(settings.theme_system, "the egui Auto spelling loads as system");
        assert!(!settings.link_previews);
        assert_eq!(settings.default_ephemeral_secs, 604_800);
        assert!(!settings.chat_doodle);
        assert_eq!(settings.font_size_points, 18);
        assert!(!settings.replace_emoticons);
        assert!(!settings.spell_check);
        assert_eq!(settings.spell_personal, ["whatNext"]);
        assert!(settings.notify_outgoing_sound);
        assert_eq!(settings.language, Some(crate::i18n::Locale::Id));
        assert_eq!(settings.advanced_render_scale, 125);
        assert_eq!(settings.advanced_frame_cap, 60);
        assert!(!settings.advanced_animations);
        assert!(settings.advanced_debug);
        assert_eq!(settings.advanced_media_cap, 2048);
        assert_eq!(settings.advanced_cache_scale, 200);
        assert_eq!(settings.auto_download_audio, MediaAutoDownload::Never);
        assert_eq!(settings.auto_download_videos, MediaAutoDownload::Wifi);
        assert_eq!(settings.auto_download_documents, MediaAutoDownload::WifiAndMobile);

        // Session start alone sends nothing: the
        // persisted preview choice hands over only
        // once the first sync completes, the egui
        // linked-and-synced gate. A privacy state is
        // not that evidence.
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        assert!(cmd_rx.try_recv().is_err(), "no handover before sync");
        live.apply_wire_event(WireEvent::PrivacyState(BTreeMap::new()));
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchStatusPrivacy)));
        assert!(cmd_rx.try_recv().is_err(), "privacy state is not sync evidence");
        live.apply_wire_event(WireEvent::SyncCompleted);
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::SetLinkPreviews { enabled: false })));
        let mut changed = live.settings();
        changed.link_previews = true;
        changed.default_ephemeral_secs = 86_400;
        changed.chat_doodle = true;
        live.update_settings(changed).unwrap();
        // App-state patches lead, timer before previews.
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetDefaultDisappearingTimer { duration_secs: 86_400 })
        ));
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::SetLinkPreviews { enabled: true })));
        let doc: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(doc["theme"], "Auto");
        assert_eq!(doc["link_previews"], true);
        assert_eq!(doc["default_ephemeral_secs"], 86_400);
        assert_eq!(doc["chat_doodle"], true);
        assert_eq!(doc["font_size"], 18);
        assert_eq!(doc["language"], "id");
        assert_eq!(doc["advanced_render_scale"], 125);
        assert_eq!(doc["advanced_frame_cap"], 60);
        assert_eq!(doc["advanced_animations"], false);
        assert_eq!(doc["advanced_cache_scale"], 200);

        // Remote sync adopts both account values and
        // persists them; the marker takes the adopted
        // value and nothing sends back, the egui
        // adoption.
        live.apply_wire_event(WireEvent::LinkPreviewsChanged { enabled: false });
        live.apply_wire_event(WireEvent::DefaultDisappearingTimerChanged {
            duration_secs: 7_776_000,
        });
        assert!(!live.settings().link_previews);
        assert_eq!(live.settings().default_ephemeral_secs, 7_776_000);
        assert!(cmd_rx.try_recv().is_err(), "adoption sends nothing back");
        live.poll();
        assert!(cmd_rx.try_recv().is_err(), "the marker stands on the adopted value");
        let doc: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(doc["link_previews"], false);
        assert_eq!(doc["default_ephemeral_secs"], 7_776_000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keep_chats_archived_off_unarchives_on_incoming() {
        let (mut live, _cmd_rx) = manual();
        let mut dm = live_chat(DM, "Sarah Miller", LiveChatKind::Dm, 1_700_000_300);
        dm.archived = true;
        live.apply_wire_event(WireEvent::ChatUpsert(dm));
        let incoming = |id: &str, from_me: bool| {
            WireEvent::MessageUpsert(LiveMessage::text(
                id,
                DM,
                Some("Sarah Miller".to_owned()),
                "hello",
                1_700_000_400,
                from_me,
            ))
        };
        // The default keeps the chat archived, and an
        // own message never unarchives through here.
        assert!(live.settings().keep_chats_archived);
        live.apply_wire_event(incoming("m1", false));
        assert_eq!(live.archived_count(), 1, "kept archived by default");
        let mut changed = live.settings();
        changed.keep_chats_archived = false;
        live.update_settings(changed).unwrap();
        live.apply_wire_event(incoming("m2", true));
        assert_eq!(live.archived_count(), 1, "own message stands");
        live.drain_events();
        live.apply_wire_event(incoming("m3", false));
        assert_eq!(live.archived_count(), 0, "incoming unarchives when off");
        assert_eq!(live.chats(ChatFilter::All, "").len(), 1, "back in the main list");
        assert!(
            live.drain_events()
                .iter()
                .any(|event| matches!(event, PortEvent::ChatUpserted(chat) if !chat.archived)),
            "the unarchive reaches the shell as a chat upsert"
        );
    }

    #[test]
    fn batch28_wire_failure_settles_nothing() {
        let (mut live, cmd_rx) = manual();
        drop(cmd_rx);
        let mut changed = live.settings();
        changed.link_previews = false;
        changed.default_ephemeral_secs = 86_400;
        changed.chat_doodle = false;
        assert!(live.update_settings(changed).is_err());
        let standing = live.settings();
        assert!(standing.link_previews, "a dead channel keeps the standing choice");
        assert_eq!(standing.default_ephemeral_secs, 0);
        assert!(standing.chat_doodle, "local rows ride the same refused write");
    }

    #[test]
    fn settings_dispatch_order_and_partial_settle() {
        // Order: timer, link previews, last seen, read
        // receipts, profile last.
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        live.apply_wire_event(WireEvent::SyncCompleted);
        while cmd_rx.try_recv().is_ok() {}
        let mut changed = live.settings();
        changed.default_ephemeral_secs = 86_400;
        changed.link_previews = false;
        changed.last_seen_privacy = Privacy::Nobody;
        changed.read_receipts = false;
        changed.profile_name = "Rifan T".to_owned();
        live.update_settings(changed).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetDefaultDisappearingTimer { duration_secs: 86_400 })
        ));
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::SetLinkPreviews { enabled: false })));
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetPrivacy { ref category, .. }) if category == "last"
        ));
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetPrivacy { ref category, .. }) if category == "readreceipts"
        ));
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::UpdateOwnProfile { .. })));

        // Partial settle folds exactly the sent fields:
        // a timer that left stands, receipts that never
        // left keep the standing value.
        let mut standing = Settings::default();
        let mut attempted = standing.clone();
        attempted.default_ephemeral_secs = 604_800;
        attempted.read_receipts = false;
        attempted.link_previews = false;
        let sent = SentSettings { timer: true, ..SentSettings::default() };
        sent.apply(&mut standing, &attempted);
        assert_eq!(standing.default_ephemeral_secs, 604_800);
        assert!(standing.read_receipts, "unsent receipts never revert or advance");
        assert!(standing.link_previews);

        // The same settle through the real dispatch:
        // the channel dies after the timer and preview
        // patches leave, before last seen. Exactly the
        // sent fields stand; privacy, profile and the
        // local doodle row keep the standing values.
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        live.apply_wire_event(WireEvent::SyncCompleted);
        while cmd_rx.try_recv().is_ok() {}
        live.fail_sends_after.set(Some(2));
        let mut changed = live.settings();
        changed.default_ephemeral_secs = 86_400;
        changed.link_previews = false;
        changed.last_seen_privacy = Privacy::Nobody;
        changed.read_receipts = false;
        changed.profile_name = "Rifan T".to_owned();
        changed.chat_doodle = false;
        assert!(live.update_settings(changed).is_err(), "the third dispatch refuses");
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetDefaultDisappearingTimer { duration_secs: 86_400 })
        ));
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::SetLinkPreviews { enabled: false })));
        assert!(cmd_rx.try_recv().is_err(), "nothing past the refusal left");
        let standing = live.settings();
        assert_eq!(standing.default_ephemeral_secs, 86_400, "sent timer stands");
        assert!(!standing.link_previews, "sent previews stand");
        assert_ne!(standing.last_seen_privacy, Privacy::Nobody, "unsent last seen stands");
        assert!(standing.read_receipts, "unsent receipts stand");
        assert_ne!(standing.profile_name, "Rifan T", "unsent profile stands");
        assert!(standing.chat_doodle, "local rows never assigned on a refused write");
    }

    #[test]
    fn persist_failure_keeps_assigned_settings() {
        // The settings document's parent is a file, so
        // the persist fails after the wire dispatch and
        // the assignment: the standing settings keep
        // the new values, never reverting under them.
        let dir =
            std::env::temp_dir().join(format!("whatnext-gpui-persist-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, b"x").unwrap();
        let (live, _cmd_rx) = manual();
        let mut live = live.with_settings_file(blocker.join("settings.json"));
        let mut changed = live.settings();
        changed.chat_doodle = false;
        changed.font_size_points = 18;
        assert!(live.update_settings(changed).is_err());
        assert!(!live.settings().chat_doodle, "assigned values stand");
        assert_eq!(live.settings().font_size_points, 18);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn link_previews_handover_waits_for_sync_and_retries() {
        let (mut live, cmd_rx) = manual();
        let mut changed = live.settings();
        changed.link_previews = false;
        live.update_settings(changed).unwrap();
        assert!(cmd_rx.try_recv().is_err(), "no session, no handover attempt");
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        live.poll();
        assert!(cmd_rx.try_recv().is_err(), "connected alone is not synced");
        // Neither a privacy state nor an account
        // adoption is bootstrap evidence.
        live.apply_wire_event(WireEvent::PrivacyState(BTreeMap::new()));
        while cmd_rx.try_recv().is_ok() {}
        live.apply_wire_event(WireEvent::DefaultDisappearingTimerChanged { duration_secs: 0 });
        live.poll();
        assert!(cmd_rx.try_recv().is_err(), "adoption is not sync evidence");
        // SyncCompleted alone latches, and the standing
        // value hands over.
        live.apply_wire_event(WireEvent::SyncCompleted);
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::SetLinkPreviews { enabled: false })));
        live.poll();
        assert!(cmd_rx.try_recv().is_err(), "marker set, no resend");
        // A reconnect re-arms the marker; the sync
        // latch stands, so the handover leaves on the
        // first poll after the link returns.
        live.apply_wire_event(WireEvent::ConnectionLost { reason: "gone".to_owned() });
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        live.poll();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::SetLinkPreviews { enabled: false })));

        // SyncCompleted before Connected still latches:
        // the library can deliver it first, and the
        // connect must not clear it.
        let (mut live, cmd_rx) = manual();
        let mut changed = live.settings();
        changed.link_previews = false;
        live.update_settings(changed).unwrap();
        live.apply_wire_event(WireEvent::SyncCompleted);
        assert!(cmd_rx.try_recv().is_err(), "synced but not linked yet");
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        live.poll();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::SetLinkPreviews { enabled: false })));

        // Adoption before sync: the marker takes the
        // adopted value, nothing sends back, and the
        // later SyncCompleted does not re-send it.
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        live.apply_wire_event(WireEvent::LinkPreviewsChanged { enabled: false });
        live.apply_wire_event(WireEvent::SyncCompleted);
        live.poll();
        assert!(!live.settings().link_previews);
        assert!(cmd_rx.try_recv().is_err(), "adopted value never sends back");
    }

    #[test]
    fn spell_names_cover_the_session_directory() {
        let (mut live, _cmd_rx, _chat_id) = seeded();
        // Sender push name, group member, saved
        // contact, own profile: the egui session names
        // beside the chat titles the shell adds.
        live.apply_wire_event(WireEvent::SenderNamed {
            sender_jid: "10000000002@s.whatsapp.net".to_owned(),
            name: "Bima Pushname".to_owned(),
        });
        live.apply_wire_event(WireEvent::GroupMembers {
            chat_jid: GROUP.to_owned(),
            members: vec![(
                "10000000003@s.whatsapp.net".to_owned(),
                "Citra Member".to_owned(),
                false,
                None,
            )],
            own_admin: false,
            own_label: None,
        });
        live.apply_wire_event(WireEvent::SavedContacts {
            contacts: vec![backend::SavedContact {
                jid: "10000000004@s.whatsapp.net".to_owned(),
                name: "Dewi Saved".to_owned(),
                alt_jids: Vec::new(),
            }],
        });
        live.apply_wire_event(WireEvent::OwnProfile(backend::OwnProfile {
            name: "Rifan Owner".to_owned(),
            jid: "10000000000@s.whatsapp.net".to_owned(),
            lid: String::new(),
            about: String::new(),
            username: None,
            photo: None,
        }));
        // Unresolved labels never enter the directory.
        live.apply_wire_event(WireEvent::SenderNamed {
            sender_jid: "10000000005@s.whatsapp.net".to_owned(),
            name: "+62 851-9651-9731".to_owned(),
        });
        let names = live.spell_names();
        for expected in
            ["Sarah Miller", "Bima Pushname", "Citra Member", "Dewi Saved", "Rifan Owner"]
        {
            assert!(names.iter().any(|name| name == expected), "{expected} in {names:?}");
        }
        assert!(!names.iter().any(|name| name.contains("851")), "phone labels stay out: {names:?}");
    }

    #[test]
    fn voice_prefetch_asks_once_and_tap_retries() {
        let (mut live, cmd_rx, chat_id) = seeded();
        while cmd_rx.try_recv().is_ok() {}
        live.apply_wire_event(WireEvent::MessageUpsert(media_message(
            "v1",
            MediaKind::Voice,
            1_700_000_760,
        )));
        let note = live.messages(chat_id).unwrap().pop().unwrap().id;
        assert!(live.prefetch_voice(note).unwrap(), "idle dispatch reports true");
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchVoice { .. })));
        assert!(!live.prefetch_voice(note).unwrap(), "loading is a no-op");
        assert!(cmd_rx.try_recv().is_err(), "loading prefetches once");
        live.apply_wire_event(WireEvent::VoiceFetchFailed {
            chat_jid: DM.to_owned(),
            message_id: "v1".to_owned(),
            message: "gone".to_owned(),
        });
        assert!(!live.prefetch_voice(note).unwrap(), "failed is a no-op, tap stays live");
        assert!(cmd_rx.try_recv().is_err(), "failed prefetch never retries itself");
        // The user's tap retries the failed note.
        live.fetch_voice(note).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchVoice { .. })));
        live.apply_wire_event(WireEvent::VoiceBytes {
            chat_jid: DM.to_owned(),
            message_id: "v1".to_owned(),
            bytes: vec![1, 2, 3],
        });
        assert!(!live.prefetch_voice(note).unwrap(), "landed is a no-op");
        assert!(cmd_rx.try_recv().is_err(), "landed notes never prefetch again");
        assert!(!live.prefetch_voice(MessageId(999_999)).unwrap(), "unknown note is a no-op");

        // A fetch dispatched over a link that dies
        // never lands and must not strand the note:
        // connection loss settles it failed (tap
        // retries), a worker crash settles it idle
        // (prefetch asks the restarted worker).
        live.apply_wire_event(WireEvent::MessageUpsert(media_message(
            "v2",
            MediaKind::Voice,
            1_700_000_820,
        )));
        let second = live.messages(chat_id).unwrap().pop().unwrap().id;
        assert!(live.prefetch_voice(second).unwrap());
        while cmd_rx.try_recv().is_ok() {}
        live.apply_wire_event(WireEvent::ConnectionLost { reason: "gone".to_owned() });
        assert!(!live.prefetch_voice(second).unwrap(), "failed after loss, tap stays live");
        live.fetch_voice(second).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchVoice { .. })));
        live.apply_wire_event(WireEvent::Crashed { summary: "boom".to_owned(), restarted: true });
        assert!(live.prefetch_voice(second).unwrap(), "idle after crash, prefetch redispatches");
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchVoice { .. })));
    }
    #[test]
    fn own_profile_photo_and_about_land_in_settings() {
        let (mut live, cmd_rx) = manual();
        live.request_lists().unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchChannels)));
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchParticipatingCommunities)));
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchOwnProfile)));
        live.apply_wire_event(WireEvent::OwnProfile(backend::OwnProfile {
            name: "Rifan".to_owned(),
            jid: "10000000000@s.whatsapp.net".to_owned(),
            lid: String::new(),
            about: "Building whatNext".to_owned(),
            username: None,
            photo: Some(vec![0xff, 0xd8, 0xff]),
        }));
        let settings = live.settings();
        assert_eq!(settings.about, "Building whatNext");
        assert_eq!(settings.own_photo.as_deref(), Some(&[0xff, 0xd8, 0xff][..]));

        // A photo-only edit sends exactly the photo field.
        let mut changed = settings;
        changed.own_photo = None;
        live.update_settings(changed).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::UpdateOwnProfile { name: None, about: None, photo: Some(None), .. })
        ));
    }

    #[test]
    fn own_profile_save_settles_only_on_the_backend_answer() {
        let (mut live, cmd_rx) = manual();
        let profile = |name: &str, about: &str| {
            WireEvent::OwnProfile(backend::OwnProfile {
                name: name.to_owned(),
                jid: "10000000000@s.whatsapp.net".to_owned(),
                lid: String::new(),
                about: about.to_owned(),
                username: Some("rifan".to_owned()),
                photo: None,
            })
        };
        live.apply_wire_event(profile("Rifan", "Hey there"));
        live.drain_events();
        assert_eq!(live.settings().username.as_deref(), Some("rifan"));

        // Dispatch: the wire carries the change, the
        // standing settings keep the confirmed values, and
        // a second save is refused while one is in flight.
        let mut changed = live.settings();
        changed.profile_name = "Rifan T".to_owned();
        live.update_settings(changed.clone()).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::UpdateOwnProfile { name: Some(ref name), .. }) if name == "Rifan T"
        ));
        assert_eq!(live.settings().profile_name, "Rifan", "no optimistic rename");
        assert!(live.update_settings(changed).is_err(), "second save refused");
        assert!(cmd_rx.try_recv().is_err());

        // A stale fetch answer with the old values settles
        // nothing.
        live.apply_wire_event(profile("Rifan", "Hey there"));
        assert!(
            !live
                .drain_events()
                .iter()
                .any(|event| matches!(event, PortEvent::OwnProfileSaveSettled { .. })),
            "a stale read must not settle the save"
        );

        // The failure settles it, and the reconciling
        // read-back after it cannot resurrect a success.
        live.apply_wire_event(WireEvent::OwnProfileSaveFailed {
            message: "Profile change failed: connection lost.".to_owned(),
        });
        assert!(live.drain_events().contains(&PortEvent::OwnProfileSaveSettled {
            success: false,
            message: Some("Profile change failed: connection lost.".to_owned()),
        }));
        live.apply_wire_event(profile("Rifan", "Hey there"));
        assert!(
            !live
                .drain_events()
                .iter()
                .any(|event| matches!(event, PortEvent::OwnProfileSaveSettled { .. })),
            "the reconciling read must not complete a failed save"
        );
        assert_eq!(live.settings().profile_name, "Rifan");

        // A fresh save settles success on the read-back
        // carrying its fields, and only then do the
        // standing values move.
        let mut changed = live.settings();
        changed.about = "Building whatNext".to_owned();
        live.update_settings(changed).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::UpdateOwnProfile { about: Some(ref about), .. })
                if about == "Building whatNext"
        ));
        assert_eq!(live.settings().about, "Hey there");
        live.apply_wire_event(profile("Rifan", "Building whatNext"));
        let events = live.drain_events();
        assert!(events.contains(&PortEvent::OwnProfileSaveSettled { success: true, message: None }));
        assert_eq!(live.settings().about, "Building whatNext");

        // An emoji and duration change alone rides an
        // About save carrying the standing text, and the
        // pair stands only once the read-back settles it.
        let mut changed = live.settings();
        changed.about_emoji = "\u{1f525}".to_owned();
        changed.about_expiry_secs = Some(3_600);
        live.update_settings(changed).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::UpdateOwnProfile {
                about: Some(ref about),
                about_emoji: Some(ref emoji),
                about_expiry_secs: Some(3_600),
                ..
            }) if about == "Building whatNext" && emoji == "\u{1f525}"
        ));
        assert_eq!(live.settings().about_emoji, "", "no optimistic emoji");
        assert_eq!(live.settings().about_expiry_secs, None);
        live.apply_wire_event(profile("Rifan", "Building whatNext"));
        assert!(live
            .drain_events()
            .contains(&PortEvent::OwnProfileSaveSettled { success: true, message: None }));
        assert_eq!(live.settings().about_emoji, "\u{1f525}");
        assert_eq!(live.settings().about_expiry_secs, Some(3_600));

        // Clearing the emoji sends none on the wire and
        // clears the standing pair on settle; a refused
        // clear keeps the standing pair whole.
        let mut changed = live.settings();
        changed.about_emoji = String::new();
        changed.about_expiry_secs = None;
        live.update_settings(changed).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::UpdateOwnProfile { about_emoji: None, about_expiry_secs: None, .. })
        ));
        live.apply_wire_event(WireEvent::OwnProfileSaveFailed {
            message: "Profile change failed: connection lost.".to_owned(),
        });
        live.drain_events();
        assert_eq!(live.settings().about_emoji, "\u{1f525}", "refusal keeps the pair");
        assert_eq!(live.settings().about_expiry_secs, Some(3_600));

        // The editor-open refresh asks the wire.
        live.request_own_profile().unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchOwnProfile)));
    }

    #[test]
    fn contact_details_fetch_once_and_land_about_and_photo() {
        let (mut live, cmd_rx, chat_id) = seeded();
        live.request_contact_details(&[chat_id]).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchContactAbout { ref chat_jid }) if chat_jid == DM
        ));
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchAvatar { ref jid, community: false }) if jid == DM
        ));
        // Second display asks nothing again.
        live.request_contact_details(&[chat_id]).unwrap();
        assert!(cmd_rx.try_recv().is_err());

        live.apply_wire_event(WireEvent::ContactAbout {
            chat_jid: DM.to_owned(),
            about: "Available".to_owned(),
        });
        live.apply_wire_event(WireEvent::AvatarBytes {
            jid: DM.to_owned(),
            picture_id: Some("pic-1".to_owned()),
            bytes: vec![1, 2, 3],
        });
        let chat = live.chat(chat_id).unwrap();
        assert_eq!(chat.about.as_deref(), Some("Available"));
        assert_eq!(chat.photo.as_deref(), Some(&[1, 2, 3][..]));

        // A roster upsert keeps the fetched facts.
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            DM,
            "Sarah Miller",
            LiveChatKind::Dm,
            1_700_000_900,
        )));
        let chat = live.chat(chat_id).unwrap();
        assert_eq!(chat.about.as_deref(), Some("Available"));
        assert!(chat.photo.is_some());

        // A change on the wire drops the stale photo and
        // refetches because the identity was requested.
        live.apply_wire_event(WireEvent::AvatarChanged { jid: DM.to_owned() });
        assert!(live.chat(chat_id).unwrap().photo.is_none());
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::FetchAvatar { ref jid, .. }) if jid == DM
        ));
        // An unanswerable lookup clears the mark for a retry.
        live.apply_wire_event(WireEvent::AvatarUnavailable { jid: DM.to_owned() });
        live.request_contact_details(&[chat_id]).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::FetchAvatar { .. })));
    }

    #[test]
    fn search_falls_back_to_cache_without_archive() {
        let (live, _cmd_rx, chat_id) = seeded();
        let hits = live.search_messages("notes");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].chat_id, chat_id);
        assert_eq!(hits[0].chat_name, "Sarah Miller");
        assert!(live.search_messages("  ").is_empty());
        assert!(live.search_messages("absent").is_empty());
    }

    #[test]
    fn search_uses_archive_closure_and_interns_hits() {
        let (live, _cmd_rx, chat_id) = seeded();
        let live = live.with_search(Arc::new(|query, limit| {
            assert_eq!(query, "notes");
            assert_eq!(limit, SEARCH_LIMIT);
            // Newest first, as the store answers.
            Ok(vec![
                ArchiveHit {
                    chat_jid: GROUP.to_owned(),
                    message_id: "g9".to_owned(),
                    sender: "Mike".to_owned(),
                    body: "newer notes".to_owned(),
                    timestamp: 1_700_001_000,
                    from_me: false,
                },
                ArchiveHit {
                    chat_jid: DM.to_owned(),
                    message_id: "m1".to_owned(),
                    sender: "Sarah Miller".to_owned(),
                    body: "older notes".to_owned(),
                    timestamp: 1_700_000_300,
                    from_me: false,
                },
            ])
        }));
        let hits = live.search_messages("notes");
        assert_eq!(hits.len(), 2);
        // Port order is oldest first.
        assert_eq!(hits[0].message.body, "older notes");
        assert_eq!(hits[0].chat_id, chat_id);
        assert_eq!(hits[0].chat_name, "Sarah Miller");
        // A chat the roster has not named yet still gets a
        // stable id and its JID as the honest name.
        assert_eq!(hits[1].chat_name, GROUP);
        let again = live.search_messages("notes");
        assert_eq!(again[1].chat_id, hits[1].chat_id);
        assert_eq!(again[1].message.id, hits[1].message.id);
    }

    #[cfg(feature = "archive")]
    #[test]
    fn search_reads_a_real_in_memory_store() {
        let store = Arc::new(std::sync::Mutex::new(store::Store::open_in_memory().unwrap()));
        store
            .lock()
            .unwrap()
            .upsert_chat(&live_chat(DM, "Sarah Miller", LiveChatKind::Dm, 1_700_000_300))
            .unwrap();
        store
            .lock()
            .unwrap()
            .upsert_message(
                &LiveMessage::text(
                    "m1",
                    DM,
                    Some("Sarah Miller".to_owned()),
                    "archived notes here",
                    1_700_000_300,
                    false,
                ),
                0,
            )
            .unwrap();
        let (mut live, _cmd_rx) = manual();
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            DM,
            "Sarah Miller",
            LiveChatKind::Dm,
            1_700_000_300,
        )));
        let live = live.with_search(store_search(store));
        let hits = live.search_messages("archived");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].chat_name, "Sarah Miller");
        assert_eq!(hits[0].message.body, "archived notes here");
        assert!(live.search_messages("absent").is_empty());
    }

    #[test]
    fn archive_failure_records_its_reason_and_clears_on_success() {
        let (live, _cmd_rx, _chat_id) = seeded();
        assert!(!live.search_covers_archive(), "no archive attached yet");
        let live = live.with_search(Arc::new(|query, _limit| {
            if query == "boom" {
                Err("archive is locked".to_owned())
            } else {
                Ok(Vec::new())
            }
        }));
        assert!(live.search_covers_archive());
        assert!(live.search_messages("boom").is_empty());
        assert_eq!(live.search_failure().as_deref(), Some("archive is locked"));
        assert!(live.search_messages("quiet").is_empty());
        assert_eq!(live.search_failure(), None, "success clears the failure");
    }

    #[test]
    fn starred_and_day_reads_stand_on_the_archive() {
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            DM,
            "Sarah Miller",
            LiveChatKind::Dm,
            1_700_000_300,
        )));
        let access = ArchiveAccess {
            search: Arc::new(|_query, _limit| Ok(Vec::new())),
            day: Arc::new(|start, end, limit| {
                assert!(end > start);
                assert_eq!(limit, SEARCH_LIMIT);
                Ok(vec![ArchiveHit {
                    chat_jid: DM.to_owned(),
                    message_id: "day1".to_owned(),
                    sender: "Sarah Miller".to_owned(),
                    body: "that day".to_owned(),
                    timestamp: start + 60,
                    from_me: false,
                }])
            }),
            starred: Arc::new(|| {
                Ok(vec![(
                    LiveMessage::text(
                        "star1",
                        DM,
                        Some("Sarah Miller".to_owned()),
                        "kept forever",
                        1_700_000_300,
                        false,
                    ),
                    8,
                )])
            }),
            page: Arc::new(|_chat_jid, _before_ts, _before_id, _limit| Ok(Vec::new())),
        };
        let mut live = live.with_archive(access);
        let starred = live.starred_messages();
        assert_eq!(starred.len(), 1, "the archive star stands past the cache");
        assert_eq!(starred[0].message.body, "kept forever");
        assert!(starred[0].message.starred);
        assert_eq!(starred[0].chat_name, "Sarah Miller");
        // Jump to date reads the archive day whole.
        let day = minutes(1_700_000_300).div_euclid(24 * 60);
        let hits = live.search_messages_on("", Some(day));
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].message.body, "that day");
        // Unstarring the archive-only star dispatches and
        // hides the row at once.
        live.set_message_starred(starred[0].message.id, false).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::StarMessage { ref message_id, star: false, .. })
                if message_id == "star1"
        ));
        assert!(live.starred_messages().is_empty());
    }

    #[test]
    fn a_jump_pages_the_whole_archive_in_without_notifying() {
        let (mut live, _cmd_rx, chat_id) = seeded();
        // The chat stands archived with keep-archived
        // off: an archive filing must never unarchive
        // it the way a live incoming message would.
        live.settings.keep_chats_archived = false;
        live.chats.get_mut(DM).unwrap().chat.archived = true;
        // 201 archived rows older than the cached one:
        // two pages at the egui page size, the oldest
        // row starred and pinned in its flags alone.
        let rows: Vec<(LiveMessage, i64)> = (0..=200)
            .map(|i| {
                let flags = if i == 0 {
                    8 | 16
                } else if i == 1 {
                    4
                } else {
                    0
                };
                (
                    LiveMessage::text(
                        format!("old{i}"),
                        DM,
                        Some("Sarah Miller".to_owned()),
                        format!("archived {i}"),
                        1_700_000_000 + i,
                        false,
                    ),
                    flags,
                )
            })
            .collect();
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let page_calls = calls.clone();
        let access = ArchiveAccess {
            search: Arc::new(|_query, _limit| Ok(Vec::new())),
            day: Arc::new(|_start, _end, _limit| Ok(Vec::new())),
            starred: Arc::new(|| Ok(Vec::new())),
            page: Arc::new(move |chat_jid, before_ts, before_id, limit| {
                assert_eq!(chat_jid, DM);
                assert_eq!(limit, ARCHIVE_PAGE);
                page_calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let mut page: Vec<(LiveMessage, i64)> = rows
                    .iter()
                    .filter(|(live, _)| (live.timestamp, live.id.as_str()) < (before_ts, before_id))
                    .cloned()
                    .collect();
                if page.len() > limit {
                    page.drain(..page.len() - limit);
                }
                Ok(page)
            }),
        };
        let mut live = live.with_archive(access);
        assert!(live.page_chat_fully(chat_id), "the archive rows file in");
        let messages = live.messages(chat_id).unwrap();
        assert_eq!(messages.len(), 202, "the whole archive stands behind the rows");
        assert_eq!(messages[0].body, "archived 0", "the oldest row pages in too");
        assert!(messages[0].starred && messages[0].pinned, "the flags state the marks");
        assert!(messages[1].deleted, "the deleted flag states the tombstone");
        assert_eq!(messages[201].body, "Sure, I will send the notes");
        assert!(live.pending.is_empty(), "an archive filing never notifies");
        assert!(live.chat(chat_id).unwrap().archived, "nor unarchives the chat");
        // Exhaustion latches: a target the archive does
        // not hold costs no second read.
        assert!(!live.page_chat_fully(chat_id));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    #[test]
    fn a_failed_archive_page_retries_on_the_next_jump() {
        let (live, _cmd_rx, chat_id) = seeded();
        let attempts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let page_attempts = attempts.clone();
        let access = ArchiveAccess {
            search: Arc::new(|_query, _limit| Ok(Vec::new())),
            day: Arc::new(|_start, _end, _limit| Ok(Vec::new())),
            starred: Arc::new(|| Ok(Vec::new())),
            page: Arc::new(move |_chat_jid, _before_ts, _before_id, _limit| {
                if page_attempts.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                    Err("archive is locked".to_owned())
                } else {
                    Ok(vec![(
                        LiveMessage::text(
                            "old0",
                            DM,
                            Some("Sarah Miller".to_owned()),
                            "archived 0",
                            1_700_000_000,
                            false,
                        ),
                        0,
                    )])
                }
            }),
        };
        let mut live = live.with_archive(access);
        assert!(!live.page_chat_fully(chat_id), "the failed page files nothing");
        assert_eq!(live.search_failure().as_deref(), Some("archive is locked"));
        assert!(live.page_chat_fully(chat_id), "the next jump retries the page");
        assert_eq!(live.search_failure(), None, "success clears the failure");
        assert_eq!(live.messages(chat_id).unwrap().len(), 2);
    }

    #[test]
    fn snapshot_assembles_the_cache_on_the_wall_clock() {
        let (live, _cmd_rx, chat_id) = seeded();
        let snapshot = live.snapshot();
        assert_eq!(snapshot.chats().len(), 1);
        assert_eq!(snapshot.chats()[0].name, "Sarah Miller");
        assert_eq!(snapshot.messages_for(chat_id).len(), 1);
        assert_eq!(snapshot.unread_badge_count(), 2);
        // Wall-clock minutes, far past the 2023 fixture rows.
        assert!(snapshot.now_minutes() > 1_700_000_300 / 60);
        assert_eq!(snapshot.selected_chat(), None);
    }

    #[test]
    fn clock_labels_read_the_local_offset_not_utc() {
        // 14 November 2023, 22:18:20 UTC.
        let at = 1_700_000_300;
        // No resolved zone falls back to UTC, the egui
        // app's fallback and this adapter's old reading.
        assert_eq!(format_clock(minutes_in_zone(at, None)), "22:18");
        // Ahead of UTC the label crosses midnight: the
        // same instant is 06:18 on the 15th in Makassar
        // (UTC+8) and 03:48 on the 15th in Kolkata
        // (UTC+5:30, so the offset is minutes, not hours).
        let makassar = tzdb::tz_by_name("Asia/Makassar");
        assert_eq!(format_clock(minutes_in_zone(at, makassar)), "06:18");
        let kolkata = tzdb::tz_by_name("Asia/Kolkata");
        assert_eq!(format_clock(minutes_in_zone(at, kolkata)), "03:48");
        // Behind UTC it stays on the 14th: 17:18 in New
        // York on standard time (UTC-5), and the July
        // reading of the same UTC clock is 18:18 under
        // daylight time (UTC-4).
        let new_york = tzdb::tz_by_name("America/New_York");
        assert_eq!(format_clock(minutes_in_zone(at, new_york)), "17:18");
        assert_eq!(format_clock(minutes_in_zone(1_689_373_100, new_york)), "18:18");
    }

    #[test]
    fn day_labels_follow_the_local_day_boundary() {
        let makassar = tzdb::tz_by_name("Asia/Makassar");
        // Now: 15 November 2023, 01:00 UTC, which is
        // 09:00 on the 15th in Makassar.
        let now = minutes_in_zone(1_700_010_000, makassar);
        // 17:30 UTC on the 14th is 01:30 on the 15th in
        // Makassar: today locally, yesterday on the UTC
        // grid the labels used to read.
        let early = minutes_in_zone(1_699_983_000, makassar);
        assert_eq!(crate::model::format_day_label(early, now), "Today");
        assert_eq!(format_clock(early), "01:30");
        // 15:30 UTC on the 14th is 23:30 on the 14th in
        // Makassar: yesterday, two hours before `early`
        // across the local midnight.
        let late = minutes_in_zone(1_699_975_800, makassar);
        assert_eq!(crate::model::format_day_label(late, now), "Yesterday");
        assert_eq!(format_clock(late), "23:30");
    }

    #[test]
    fn business_hours_read_the_profile_zone_not_the_device_zone() {
        // 1 December 2026 is a Tuesday; 10:00 UTC that
        // day, on a device standing on UTC (no resolved
        // local zone, the adapter fallback).
        let wall = 1_796_119_200 / 60;
        // A Makassar business reads 18:00 the same day,
        // a New York one 05:00 on standard time, and
        // the July reading of the same UTC clock is
        // 06:00 under daylight time.
        assert_eq!(profile_zone_minutes_in(wall, None, Some("Asia/Makassar")), wall + 8 * 60);
        assert_eq!(profile_zone_minutes_in(wall, None, Some("America/New_York")), wall - 5 * 60);
        let july = wall + 212 * 24 * 60;
        assert_eq!(profile_zone_minutes_in(july, None, Some("America/New_York")), july - 4 * 60);
        // The device offset never counts twice: on a
        // Makassar device the wall grid already reads
        // 18:00, so a Makassar profile stands still and
        // a UTC profile reads back to 10:00.
        let makassar = tzdb::tz_by_name("Asia/Makassar");
        assert_eq!(
            profile_zone_minutes_in(wall + 8 * 60, makassar, Some("Asia/Makassar")),
            wall + 8 * 60
        );
        assert_eq!(profile_zone_minutes_in(wall + 8 * 60, makassar, Some("UTC")), wall);
        // No zone or an unknown one falls back to the
        // device reading, the egui rule, never a guess.
        assert_eq!(profile_zone_minutes_in(wall + 8 * 60, makassar, None), wall + 8 * 60);
        assert_eq!(
            profile_zone_minutes_in(wall + 8 * 60, makassar, Some("Nope/Zone")),
            wall + 8 * 60
        );
        // Crossing midnight moves the day with the
        // clock: Tuesday 20:00 UTC is Wednesday 04:00
        // in Makassar.
        let evening = wall + 10 * 60;
        assert_eq!(profile_zone_minutes_in(evening, None, Some("Asia/Makassar")), evening + 8 * 60);
        assert_eq!(format_clock(evening + 8 * 60), "04:00");
    }

    fn media_message(id: &str, media: MediaKind, timestamp: i64) -> LiveMessage {
        let mut message = LiveMessage::text(id, DM, None, "", timestamp, false);
        message.kind =
            LiveMessageKind::Media { media, caption: String::new(), seconds: 0, size_bytes: 0 };
        message
    }

    fn photo_ref() -> PhotoRef {
        PhotoRef {
            direct_path: "/v/photo".to_owned(),
            media_key: vec![1; 32],
            file_sha256: vec![2; 32],
            file_enc_sha256: vec![3; 32],
            file_length: 10,
        }
    }

    #[test]
    fn forwarded_metadata_lands_on_the_message() {
        let (mut live, _cmd_rx, chat_id) = seeded();
        let mut forwarded = LiveMessage::text("f1", DM, None, "pass it on", 1_700_000_400, false);
        forwarded.forwarded = true;
        forwarded.forwarding_score = 5;
        live.apply_wire_event(WireEvent::MessageUpsert(forwarded));
        let message = live.messages(chat_id).unwrap().pop().unwrap();
        assert!(message.forwarded);
        assert_eq!(message.forwarding_score, 5);
        assert_eq!(
            message.forwarded_label(crate::i18n::Locale::default()),
            Some(("Forwarded many times", true))
        );
    }

    #[test]
    fn a_received_contact_card_keeps_name_and_number() {
        let (mut live, _cmd_rx, chat_id) = seeded();
        let mut card = LiveMessage::text("c1", DM, None, "", 1_700_000_400, false);
        card.kind =
            LiveMessageKind::Contact { name: "Alya".to_owned(), phone: "628123456789".to_owned() };
        live.apply_wire_event(WireEvent::MessageUpsert(card));
        let message = live.messages(chat_id).unwrap().pop().unwrap();
        assert_eq!(message.kind, MessageKind::Contact);
        assert_eq!(message.body, "Alya");
        assert_eq!(
            message.contact.as_ref().map(|contact| contact.phone.as_str()),
            Some("628123456789"),
            "the number stands for the card rows, not dropped to text"
        );
    }

    #[test]
    fn a_live_location_files_as_unsupported_not_text() {
        let (mut live, _cmd_rx, chat_id) = seeded();
        let mut share = LiveMessage::text("u1", DM, None, "", 1_700_000_400, false);
        share.kind = LiveMessageKind::Unsupported("Live location".to_owned());
        live.apply_wire_event(WireEvent::MessageUpsert(share));
        let message = live.messages(chat_id).unwrap().pop().unwrap();
        assert_eq!(message.kind, MessageKind::Unsupported);
        assert_eq!(message.body, "Live location", "the label stays for preview and search");
    }

    #[test]
    fn wire_thumbnails_land_on_the_message_per_kind() {
        let (mut live, _cmd_rx, chat_id) = seeded();
        let mut photo = media_message("p1", MediaKind::Photo, 1_700_000_400);
        photo.photo_thumbnail = Some(vec![0xff, 0xd8, 1]);
        live.apply_wire_event(WireEvent::MessageUpsert(photo));
        let mut video = media_message("v1", MediaKind::Video, 1_700_000_460);
        video.video_thumbnail = Some(vec![0xff, 0xd8, 2]);
        live.apply_wire_event(WireEvent::MessageUpsert(video));
        let mut sticker = media_message("s1", MediaKind::Sticker, 1_700_000_520);
        sticker.sticker_thumbnail = Some(vec![0x89, 0x50, 3]);
        live.apply_wire_event(WireEvent::MessageUpsert(sticker));
        let mut document = media_message("d1", MediaKind::Document, 1_700_000_580);
        document.document_thumbnail = Some(vec![0xff, 0xd8, 4]);
        live.apply_wire_event(WireEvent::MessageUpsert(document));
        let mut location = LiveMessage::text("l1", DM, None, "", 1_700_000_640, false);
        location.kind =
            LiveMessageKind::Location { name: "Studio".to_owned(), latitude: 0.0, longitude: 0.0 };
        location.location_thumbnail = Some(vec![0xff, 0xd8, 5]);
        live.apply_wire_event(WireEvent::MessageUpsert(location));
        // A photo with an empty thumbnail payload and a
        // voice note carry no bytes: honest placeholders.
        let mut bare = media_message("p2", MediaKind::Photo, 1_700_000_700);
        bare.photo_thumbnail = Some(Vec::new());
        live.apply_wire_event(WireEvent::MessageUpsert(bare));
        live.apply_wire_event(WireEvent::MessageUpsert(media_message(
            "a1",
            MediaKind::Voice,
            1_700_000_760,
        )));

        let messages = live.messages(chat_id).unwrap();
        let bytes: Vec<Option<&[u8]>> =
            messages.iter().map(|message| message.media_bytes.as_deref()).collect();
        assert_eq!(
            bytes,
            vec![
                None,
                Some(&[0xff, 0xd8, 1][..]),
                Some(&[0xff, 0xd8, 2][..]),
                Some(&[0x89, 0x50, 3][..]),
                Some(&[0xff, 0xd8, 4][..]),
                Some(&[0xff, 0xd8, 5][..]),
                None,
                None,
            ]
        );
        // Video carries its own kind with the poster as
        // its preview bytes; document and location keep
        // their own kinds with theirs.
        assert_eq!(messages[2].kind, MessageKind::Video);
        assert_eq!(messages[4].kind, MessageKind::Document);
        assert_eq!(messages[5].kind, MessageKind::Location);
    }

    #[test]
    fn view_once_bytes_and_reference_are_never_stored_or_fetched() {
        let (mut live, cmd_rx, chat_id) = seeded();
        let mut once = media_message("once", MediaKind::Photo, 1_700_000_400);
        once.view_once = true;
        once.photo_thumbnail = Some(vec![0xff, 0xd8, 9]);
        once.photo_ref = Some(photo_ref());
        live.apply_wire_event(WireEvent::MessageUpsert(once));
        let message = live.messages(chat_id).unwrap().pop().unwrap();
        assert!(message.view_once);
        assert!(message.media_bytes.is_none(), "thumbnail dropped at the boundary");
        assert!(message.paintable_media_bytes().is_none());
        // Neither the shown-row ask nor the retry gesture
        // ever sends a fetch for it.
        live.request_photo_bytes(&[message.id]).unwrap();
        live.retry_photo_bytes(&[message.id]).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 0);
        // Bytes that arrive anyway are dropped unread.
        live.apply_wire_event(WireEvent::PhotoBytes {
            chat_jid: DM.to_owned(),
            message_id: "once".to_owned(),
            bytes: vec![0xff, 0xd8, 9, 9],
        });
        let message = live.messages(chat_id).unwrap().pop().unwrap();
        assert!(message.media_bytes.is_none());
        // A view-once voice note is the same seal: its
        // reference is dropped at the boundary, the
        // fetch refuses before any dispatch, and bytes
        // that arrive anyway never reach the shell.
        let mut note = media_message("once-voice", MediaKind::Voice, 1_700_000_460);
        note.view_once = true;
        note.voice_waveform = Some(vec![10, 60, 100]);
        live.apply_wire_event(WireEvent::MessageUpsert(note));
        let note = live
            .messages(chat_id)
            .unwrap()
            .into_iter()
            .find(|message| message.kind == MessageKind::Voice)
            .unwrap();
        assert!(note.view_once);
        live.drain_events();
        let refused = live.fetch_voice(note.id).unwrap_err();
        assert!(
            refused.to_string().contains("opens only on your phone"),
            "the specific view-once reason, got {refused}"
        );
        assert_eq!(cmd_rx.try_iter().count(), 0, "no FetchVoice dispatched");
        live.apply_wire_event(WireEvent::VoiceBytes {
            chat_jid: DM.to_owned(),
            message_id: "once-voice".to_owned(),
            bytes: vec![9, 8, 7],
        });
        assert!(
            !live.drain_events().iter().any(|event| matches!(event, PortEvent::VoiceBytes { .. })),
            "view-once voice bytes dropped at the boundary"
        );
    }

    #[test]
    fn played_receipt_opens_view_once_and_read_receipt_does_not() {
        let (mut live, _cmd_rx, chat_id) = seeded();
        let receipt = |live: &mut LiveBackend, id: &str, kind: ReceiptKind| {
            live.apply_wire_event(WireEvent::Receipt {
                chat_jid: DM.to_owned(),
                message_ids: vec![id.to_owned()],
                kind,
                at: 1_700_000_500,
                actor: None,
            });
        };
        let opened = |live: &LiveBackend, id: &str| {
            let port_id = live.ids().message(DM, id);
            live.messages(chat_id)
                .unwrap()
                .into_iter()
                .find(|message| message.id == port_id)
                .is_some_and(|message| message.view_once_opened)
        };
        // A view-once photo, video and voice note land
        // sealed, and a read receipt (the chat was seen)
        // spends none of them.
        for (id, media) in [
            ("once-photo", MediaKind::Photo),
            ("once-video", MediaKind::Video),
            ("once-voice", MediaKind::Voice),
        ] {
            let mut once = media_message(id, media, 1_700_000_400);
            once.view_once = true;
            live.apply_wire_event(WireEvent::MessageUpsert(once));
            receipt(&mut live, id, ReceiptKind::ReadSelf);
            assert!(!opened(&live, id), "read-self does not open {id}");
        }
        // The phone-side view reports as played-self for
        // the account's own devices and as played to the
        // sender; both spend the view, for every kind.
        receipt(&mut live, "once-photo", ReceiptKind::PlayedSelf);
        receipt(&mut live, "once-video", ReceiptKind::Played);
        receipt(&mut live, "once-voice", ReceiptKind::PlayedSelf);
        for id in ["once-photo", "once-video", "once-voice"] {
            assert!(opened(&live, id), "played receipt opens {id}");
        }
        // A re-upsert carries no opened state and must not
        // unopen what the receipt spent.
        let mut again = media_message("once-photo", MediaKind::Photo, 1_700_000_400);
        again.view_once = true;
        live.apply_wire_event(WireEvent::MessageUpsert(again));
        assert!(opened(&live, "once-photo"), "opened survives a re-upsert");
        // A played receipt on ordinary media is just a
        // played receipt, never an opened state.
        let plain = media_message("plain-voice", MediaKind::Voice, 1_700_000_460);
        live.apply_wire_event(WireEvent::MessageUpsert(plain));
        receipt(&mut live, "plain-voice", ReceiptKind::PlayedSelf);
        assert!(!opened(&live, "plain-voice"));
    }

    #[test]
    fn video_fetch_lands_source_and_view_once_video_stays_sealed() {
        let (mut live, cmd_rx, chat_id) = seeded();
        let mut video = media_message("v1", MediaKind::Video, 1_700_000_400);
        video.kind = LiveMessageKind::Media {
            media: MediaKind::Video,
            caption: "clip".to_owned(),
            seconds: 42,
            size_bytes: 0,
        };
        video.video_thumbnail = Some(vec![0xff, 0xd8, 2]);
        video.video_ref = Some(VideoRef {
            direct_path: "/v/video".to_owned(),
            media_key: vec![1; 32],
            file_sha256: vec![2; 32],
            file_enc_sha256: vec![3; 32],
            file_length: 10,
        });
        live.apply_wire_event(WireEvent::MessageUpsert(video));
        let message = live.messages(chat_id).unwrap().pop().unwrap();
        assert_eq!(message.kind, MessageKind::Video);
        assert_eq!(message.video_secs, 42);
        assert_eq!(message.preview(), "Video: clip");
        // The poster already paints, so no poster fetch.
        live.request_video_posters(&[message.id]).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 0);
        // Playback fetch dispatches once with the
        // archived reference; a second ask in flight is
        // a no-op.
        live.fetch_video(message.id).unwrap();
        live.fetch_video(message.id).unwrap();
        let sent: Vec<WireCommand> = cmd_rx.try_iter().collect();
        assert_eq!(sent.len(), 1, "one FetchVideo: {sent:?}");
        assert!(matches!(
            &sent[0],
            WireCommand::FetchVideo { chat_jid, message_id, video_ref: Some(_), view_once: false }
                if chat_jid == DM && message_id == "v1"
        ));
        live.drain_events();
        live.apply_wire_event(WireEvent::VideoReady {
            chat_jid: DM.to_owned(),
            message_id: "v1".to_owned(),
            path: "/cache/v1.mp4".to_owned(),
        });
        let message = live.messages(chat_id).unwrap().pop().unwrap();
        assert_eq!(
            message.video_source,
            Some(crate::model::FetchedVideoSource::File(std::path::PathBuf::from("/cache/v1.mp4")))
        );
        assert!(
            live.drain_events().iter().any(|event| matches!(event, PortEvent::VideoReady { .. })),
            "the waiting viewer is told"
        );
        // Landed: asking again answers from the model.
        live.fetch_video(message.id).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 0);

        // View-once video: sealed at the boundary, fetch
        // refused before dispatch, a source arriving
        // anyway dropped unread.
        let mut once = media_message("once-video", MediaKind::Video, 1_700_000_460);
        once.view_once = true;
        once.video_thumbnail = Some(vec![0xff, 0xd8, 9]);
        live.apply_wire_event(WireEvent::MessageUpsert(once));
        let once =
            live.messages(chat_id).unwrap().into_iter().find(|message| message.view_once).unwrap();
        assert_eq!(once.kind, MessageKind::Video);
        assert!(once.media_bytes.is_none());
        let refused = live.fetch_video(once.id).unwrap_err();
        assert!(refused.to_string().contains("opens only on your phone"), "{refused}");
        live.request_video_posters(&[once.id]).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 0, "nothing dispatched for view-once");
        live.apply_wire_event(WireEvent::VideoBytes {
            chat_jid: DM.to_owned(),
            message_id: "once-video".to_owned(),
            bytes: vec![1, 2, 3],
        });
        let once =
            live.messages(chat_id).unwrap().into_iter().find(|message| message.view_once).unwrap();
        assert!(once.video_source.is_none(), "sealed source dropped");
    }

    #[test]
    fn fetched_poster_survives_reupsert_and_non_video_fetch_refuses() {
        let (mut live, cmd_rx, chat_id) = seeded();
        // A video whose payload carried no thumbnail asks
        // for its hosted poster once.
        let video = media_message("v1", MediaKind::Video, 1_700_000_400);
        live.apply_wire_event(WireEvent::MessageUpsert(video));
        let message = live.messages(chat_id).unwrap().pop().unwrap();
        assert!(message.media_bytes.is_none());
        live.request_video_posters(&[message.id]).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 1, "one FetchVideoPoster");
        live.apply_wire_event(WireEvent::VideoPosterBytes {
            chat_jid: DM.to_owned(),
            message_id: "v1".to_owned(),
            bytes: vec![0xff, 0xd8, 7, 7],
        });
        let message = live.messages(chat_id).unwrap().pop().unwrap();
        assert_eq!(message.media_bytes.as_deref(), Some(&[0xff, 0xd8, 7, 7][..]));
        // A re-upsert with no thumbnail in its payload (a
        // reaction or receipt landing) keeps the fetched
        // poster instead of blanking the tile for good.
        let mut again = media_message("v1", MediaKind::Video, 1_700_000_400);
        again.my_reaction = Some("\u{2764}".to_owned());
        live.apply_wire_event(WireEvent::MessageUpsert(again));
        let message = live.messages(chat_id).unwrap().pop().unwrap();
        assert_eq!(
            message.media_bytes.as_deref(),
            Some(&[0xff, 0xd8, 7, 7][..]),
            "poster survives the re-upsert"
        );
        // The settled poster is not asked for again.
        live.request_video_posters(&[message.id]).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 0);

        // fetch_video on a non-video refuses before any
        // dispatch, whatever the caller asked.
        let photo = media_message("p1", MediaKind::Photo, 1_700_000_460);
        live.apply_wire_event(WireEvent::MessageUpsert(photo));
        let photo = live
            .messages(chat_id)
            .unwrap()
            .into_iter()
            .find(|message| message.kind == MessageKind::Image)
            .unwrap();
        let refused = live.fetch_video(photo.id).unwrap_err();
        assert!(refused.to_string().contains("not a video"), "{refused}");
        assert_eq!(cmd_rx.try_iter().count(), 0, "no FetchVideo dispatched");
    }

    #[test]
    fn photo_fetch_dedupes_upgrades_and_never_downgrades() {
        let (mut live, cmd_rx, chat_id) = seeded();
        let mut photo = media_message("p1", MediaKind::Photo, 1_700_000_400);
        photo.photo_thumbnail = Some(vec![0xff, 0xd8, 1]);
        photo.photo_ref = Some(photo_ref());
        live.apply_wire_event(WireEvent::MessageUpsert(photo));
        // A video never enters the photo fetch; it has
        // its own command.
        let mut video = media_message("v1", MediaKind::Video, 1_700_000_460);
        video.video_thumbnail = Some(vec![0xff, 0xd8, 2]);
        live.apply_wire_event(WireEvent::MessageUpsert(video));
        let messages = live.messages(chat_id).unwrap();
        let (photo_id, video_id) = (messages[1].id, messages[2].id);

        live.request_photo_bytes(&[photo_id, video_id]).unwrap();
        let sent: Vec<WireCommand> = cmd_rx.try_iter().collect();
        assert_eq!(sent.len(), 1, "one FetchPhoto for the photo only: {sent:?}");
        assert!(matches!(
            &sent[0],
            WireCommand::FetchPhoto { chat_jid, message_id, photo_ref: Some(_) }
                if chat_jid == DM && message_id == "p1"
        ));
        // In flight: a second shown-row ask sends nothing.
        live.request_photo_bytes(&[photo_id]).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 0);

        live.drain_events();
        live.apply_wire_event(WireEvent::PhotoBytes {
            chat_jid: DM.to_owned(),
            message_id: "p1".to_owned(),
            bytes: vec![0xff, 0xd8, 1, 2, 3, 4],
        });
        let messages = live.messages(chat_id).unwrap();
        assert_eq!(messages[1].media_bytes.as_deref(), Some(&[0xff, 0xd8, 1, 2, 3, 4][..]));
        // The repaint signal rides the port events.
        assert!(
            live.drain_events().iter().any(|e| matches!(e, PortEvent::ChatUpserted(_))),
            "photo landing queues a snapshot refresh"
        );
        // Landed: never asked again, retry included.
        live.request_photo_bytes(&[photo_id]).unwrap();
        live.retry_photo_bytes(&[photo_id]).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 0);
        // A re-upsert with the thumbnail does not downgrade
        // the full pixels back to preview fidelity.
        let mut again = media_message("p1", MediaKind::Photo, 1_700_000_400);
        again.photo_thumbnail = Some(vec![0xff, 0xd8, 1]);
        live.apply_wire_event(WireEvent::MessageUpsert(again));
        let messages = live.messages(chat_id).unwrap();
        assert_eq!(messages[1].media_bytes.as_deref(), Some(&[0xff, 0xd8, 1, 2, 3, 4][..]));
    }

    #[test]
    fn failed_photo_fetch_waits_for_the_retry_gesture() {
        let (mut live, cmd_rx, chat_id) = seeded();
        let mut photo = media_message("p1", MediaKind::Photo, 1_700_000_400);
        photo.photo_thumbnail = Some(vec![0xff, 0xd8, 1]);
        live.apply_wire_event(WireEvent::MessageUpsert(photo));
        let photo_id = live.messages(chat_id).unwrap()[1].id;

        live.request_photo_bytes(&[photo_id]).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 1);
        live.apply_wire_event(WireEvent::PhotoFetchFailed {
            chat_jid: DM.to_owned(),
            message_id: "p1".to_owned(),
            message: "gone".to_owned(),
        });
        // The thumbnail keeps painting; the failure is per
        // message, not a global error.
        assert_eq!(
            live.messages(chat_id).unwrap()[1].media_bytes.as_deref(),
            Some(&[0xff, 0xd8, 1][..])
        );
        assert!(live.last_error().is_none());
        // Shown rows do not re-ask a failed fetch per paint.
        live.request_photo_bytes(&[photo_id]).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 0);
        // The retry gesture re-arms exactly one fetch.
        live.retry_photo_bytes(&[photo_id]).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 1);
        // A late failure after the pixels landed is ignored.
        live.apply_wire_event(WireEvent::PhotoBytes {
            chat_jid: DM.to_owned(),
            message_id: "p1".to_owned(),
            bytes: vec![0xff, 0xd8, 7],
        });
        live.apply_wire_event(WireEvent::PhotoFetchFailed {
            chat_jid: DM.to_owned(),
            message_id: "p1".to_owned(),
            message: "late".to_owned(),
        });
        live.retry_photo_bytes(&[photo_id]).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 0);
        assert_eq!(
            live.messages(chat_id).unwrap()[1].media_bytes.as_deref(),
            Some(&[0xff, 0xd8, 7][..])
        );
    }

    #[test]
    fn revoked_photo_drops_its_bytes_and_reference() {
        let (mut live, cmd_rx, chat_id) = seeded();
        let mut photo = media_message("p1", MediaKind::Photo, 1_700_000_400);
        photo.photo_thumbnail = Some(vec![0xff, 0xd8, 1]);
        photo.photo_ref = Some(photo_ref());
        live.apply_wire_event(WireEvent::MessageUpsert(photo));
        let photo_id = live.messages(chat_id).unwrap()[1].id;
        live.apply_wire_event(WireEvent::MessageRevoked {
            chat_jid: DM.to_owned(),
            message_id: "p1".to_owned(),
        });
        let message = live.messages(chat_id).unwrap().pop().unwrap();
        assert!(message.body.is_empty());
        assert!(message.media_bytes.is_none(), "revoked photo paints nothing");
        // And it is no longer a fetch candidate at all.
        live.request_photo_bytes(&[photo_id]).unwrap();
        live.retry_photo_bytes(&[photo_id]).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 0);
    }

    #[test]
    fn storage_report_and_clears_stand_on_the_attached_roots() {
        let (live, _cmd_rx) = manual();
        assert!(live.storage_report().is_none(), "no roots, no invented figures");
        let dir = std::env::temp_dir()
            .join(format!("whatnext-gpui-storage-live-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let slot = dir.join("accounts").join("gpui");
        std::fs::create_dir_all(&slot).unwrap();
        std::fs::create_dir_all(dir.join("downloads")).unwrap();
        std::fs::create_dir_all(dir.join("video-cache")).unwrap();
        std::fs::write(slot.join("archive.db"), vec![0u8; 64]).unwrap();
        std::fs::write(dir.join("downloads/62812-AAA.jpg"), vec![0u8; 10]).unwrap();
        std::fs::write(dir.join("video-cache/62812-BBB.mp4"), vec![0u8; 20]).unwrap();
        let mut live =
            live.with_storage_roots(StorageRoots { data_dir: dir.clone(), slot_dir: slot });
        let report = live.storage_report().expect("roots attached");
        assert_eq!(report.chats_bytes, 64);
        assert_eq!(report.downloads_bytes, 10);
        assert_eq!(report.video_cache_bytes, 20);
        assert_eq!(report.per_chat.len(), 1);
        assert_eq!(live.clear_chat_media("62812").unwrap(), 2);
        assert_eq!(live.storage_report().unwrap().total(), 64);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fake_backend_drives_the_adapter_end_to_end() {
        let config = backend::BackendConfig {
            data_dir: std::env::temp_dir().join("whatnext-gpui-live-test"),
            account_id: "test".to_owned(),
            db_key: [0; 32],
        };
        let channels = backend::spawn_backend(
            || Box::new(backend::FakeBackend::auto()),
            config,
            Arc::new(|| {}),
        );
        let mut live = LiveBackend::new(channels);
        live.connect().unwrap();

        // The fake links and plays its roster immediately; poll
        // with a bound instead of sleeping a fixed amount.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while live.chats(ChatFilter::All, "").is_empty() {
            live.poll();
            assert!(std::time::Instant::now() < deadline, "fake roster never arrived");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(live.is_connected());
        let chats = live.chats(ChatFilter::All, "");
        let sarah = chats
            .iter()
            .find(|chat| chat.name.contains("Sarah Miller"))
            .expect("scripted DM is in the roster")
            .clone();
        assert!(!live.messages(sarah.id).unwrap().is_empty());
        assert!(!live.statuses().is_empty(), "scripted statuses arrived");

        live.request_lists().unwrap();
        while live.channels().is_empty() || live.communities().is_empty() {
            live.poll();
            assert!(std::time::Instant::now() < deadline, "channel/community lists never arrived");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        let sent_id =
            live.send_message(sarah.id, "hello from the gpui adapter", None, &[]).unwrap();
        while !live
            .messages(sarah.id)
            .unwrap()
            .iter()
            .any(|message| message.id == sent_id && message.status == MessageStatus::Delivered)
        {
            live.poll();
            assert!(std::time::Instant::now() < deadline, "send receipt never arrived");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // Dropping the adapter closes the command channel and
        // the supervised worker ends cleanly.
        drop(live);
    }

    #[test]
    fn block_and_timer_dispatch_seed_and_roll_back() {
        let (mut live, cmd_rx, chat_id) = seeded();
        // The connect seed replaces the set wholesale.
        live.apply_wire_event(WireEvent::Blocklist(vec![DM.to_owned()]));
        assert!(live.chat(chat_id).unwrap().blocked);
        live.apply_wire_event(WireEvent::Blocklist(Vec::new()));
        assert!(!live.chat(chat_id).unwrap().blocked);
        live.drain_events();

        live.set_blocked(chat_id, true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::BlockContact { ref chat_jid, block: true }) if chat_jid == DM
        ));
        assert!(live.chat(chat_id).unwrap().blocked);
        // Same value again: no command.
        live.set_blocked(chat_id, true).unwrap();
        assert!(cmd_rx.try_recv().is_err());
        // A refused block rolls back and speaks.
        live.apply_wire_event(WireEvent::BlockFailed {
            chat_jid: DM.to_owned(),
            message: "block refused".to_owned(),
        });
        assert!(!live.chat(chat_id).unwrap().blocked);
        assert!(live.drain_events().contains(&PortEvent::ActionFailed("block refused".to_owned())));

        live.set_disappearing_timer(chat_id, 86_400).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetDisappearingTimer { ref chat_jid, duration_secs: 86_400 })
                if chat_jid == DM
        ));
        assert_eq!(live.chat(chat_id).unwrap().disappearing_secs, 86_400);
        live.apply_wire_event(WireEvent::DisappearingTimerFailed {
            chat_jid: DM.to_owned(),
            message: "timer refused".to_owned(),
        });
        assert_eq!(live.chat(chat_id).unwrap().disappearing_secs, 0);
        // A remote change adopts through the same field.
        live.apply_wire_event(WireEvent::DisappearingChanged {
            chat_jid: DM.to_owned(),
            duration_secs: 604_800,
        });
        assert_eq!(live.chat(chat_id).unwrap().disappearing_secs, 604_800);
        assert_eq!(live.ephemeral_secs(DM), 604_800);
    }

    #[test]
    fn channel_reaction_follower_mute_favorite_and_block_settle() {
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            CHANNEL,
            "City News",
            LiveChatKind::Channel,
            1_700_000_100,
        )));
        live.apply_wire_event(WireEvent::ChannelsListed {
            channels: vec![LiveChannel {
                jid: CHANNEL.to_owned(),
                name: "City News".to_owned(),
                description: String::new(),
                followers: 10,
                verified: false,
                role: backend::LiveChannelRole::Owner,
                muted: false,
                follower_muted: false,
                invite_code: None,
                created_at: 0,
            }],
        });
        let channel_id = live.channels()[0].id;
        let mut post = LiveMessage::text(
            "post1",
            CHANNEL,
            Some("City News".to_owned()),
            "Hello",
            1_700_000_300,
            false,
        );
        post.server_id = Some(101);
        live.apply_wire_event(WireEvent::MessageUpsert(post));
        let post_id = live.channel_posts(channel_id)[0].id.clone();
        live.drain_events();

        live.set_channel_reaction(channel_id, &post_id, "\u{2764}\u{fe0f}").unwrap();
        match cmd_rx.try_recv() {
            Ok(WireCommand::ReactToChannelUpdate { jid, server_id, emoji }) => {
                assert_eq!(jid, CHANNEL);
                assert_eq!(server_id, 101);
                assert_eq!(emoji, "\u{2764}\u{fe0f}");
            }
            other => panic!("expected channel reaction, got {other:?}"),
        }
        assert_eq!(
            live.channel_posts(channel_id)[0].my_reaction.as_deref(),
            Some("\u{2764}\u{fe0f}")
        );
        live.apply_wire_event(WireEvent::ChannelReactionFailed {
            jid: CHANNEL.to_owned(),
            server_id: 101,
            message: "reaction refused".to_owned(),
        });
        assert_eq!(live.channel_posts(channel_id)[0].my_reaction, None);
        assert!(live.channel_posts(channel_id)[0].reactions.is_empty());
        // A confirmed reaction settles; clearing sends the
        // empty emoji.
        live.set_channel_reaction(channel_id, &post_id, "\u{1f44d}").unwrap();
        assert!(cmd_rx.try_recv().is_ok());
        live.apply_wire_event(WireEvent::ChannelReactionSet {
            jid: CHANNEL.to_owned(),
            server_id: 101,
            emoji: "\u{1f44d}".to_owned(),
        });
        live.set_channel_reaction(channel_id, &post_id, "").unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::ReactToChannelUpdate { ref emoji, .. }) if emoji.is_empty()
        ));

        live.set_channel_follower_muted(channel_id, true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetChannelFollowerMuted { ref jid, muted: true }) if jid == CHANNEL
        ));
        assert!(live.channels()[0].follower_muted);
        live.apply_wire_event(WireEvent::ChannelFollowerMuteFailed {
            jid: CHANNEL.to_owned(),
            message: "mute refused".to_owned(),
        });
        assert!(!live.channels()[0].follower_muted);

        // Favorite rides the roster chat row's write and
        // rolls back on its failure; the sync seed adopts.
        live.set_channel_favorite(channel_id, true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::ChatAction { ref chat_jid, action: ChatAction::Favorite })
                if chat_jid == CHANNEL
        ));
        assert!(live.channels()[0].favorite);
        live.apply_wire_event(WireEvent::ChatActionFailed {
            chat_jid: CHANNEL.to_owned(),
            action: ChatAction::Favorite,
            message: "favorite refused".to_owned(),
        });
        assert!(!live.channels()[0].favorite);
        live.apply_wire_event(WireEvent::FavoritesSync { chat_jids: vec![CHANNEL.to_owned()] });
        assert!(live.channels()[0].favorite);

        // Block rides the JID-generic command and the
        // Blocklist seed names the channel too.
        live.set_channel_blocked(channel_id, true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::BlockContact { ref chat_jid, block: true }) if chat_jid == CHANNEL
        ));
        assert!(live.channels()[0].blocked);
        live.apply_wire_event(WireEvent::BlockFailed {
            chat_jid: CHANNEL.to_owned(),
            message: "block refused".to_owned(),
        });
        assert!(!live.channels()[0].blocked);
        live.apply_wire_event(WireEvent::Blocklist(vec![CHANNEL.to_owned()]));
        assert!(live.channels()[0].blocked);
    }

    #[test]
    fn typing_presence_and_subscription_send_on_change_only() {
        let (mut live, cmd_rx, chat_id) = seeded();
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            GROUP,
            "Studio",
            LiveChatKind::Group,
            1_700_000_400,
        )));
        let group_id =
            live.chats(ChatFilter::All, "").into_iter().find(|chat| chat.is_group()).unwrap().id;
        live.drain_events();

        live.set_typing(chat_id, true).unwrap();
        live.set_typing(chat_id, true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetTyping { ref chat_jid, typing: true }) if chat_jid == DM
        ));
        assert!(cmd_rx.try_recv().is_err(), "no per-keystroke spam");
        // Switching chats pauses the old one first.
        live.set_typing(group_id, true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetTyping { ref chat_jid, typing: false }) if chat_jid == DM
        ));
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetTyping { ref chat_jid, typing: true }) if chat_jid == GROUP
        ));
        live.set_typing(group_id, false).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetTyping { ref chat_jid, typing: false }) if chat_jid == GROUP
        ));
        live.set_typing(group_id, false).unwrap();
        assert!(cmd_rx.try_recv().is_err());

        // Own presence waits for the link and dedupes.
        live.set_own_presence(true).unwrap();
        assert!(cmd_rx.try_recv().is_err());
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        live.set_own_presence(false).unwrap();
        assert!(cmd_rx.try_recv().is_err(), "nothing announced, nothing to withdraw");
        live.set_own_presence(true).unwrap();
        live.set_own_presence(true).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::SetOwnPresence { available: true })));
        assert!(cmd_rx.try_recv().is_err());
        live.set_own_presence(false).unwrap();
        assert!(matches!(cmd_rx.try_recv(), Ok(WireCommand::SetOwnPresence { available: false })));

        // The watch holds one direct chat; a group is
        // never watched and moving unsubscribes first.
        live.set_presence_watch(Some(chat_id)).unwrap();
        live.set_presence_watch(Some(chat_id)).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetPresenceSubscription { ref chat_jid, subscribed: true })
                if chat_jid == DM
        ));
        assert!(cmd_rx.try_recv().is_err());
        live.set_presence_watch(Some(group_id)).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetPresenceSubscription { ref chat_jid, subscribed: false })
                if chat_jid == DM
        ));
        assert!(cmd_rx.try_recv().is_err());
        live.set_presence_watch(None).unwrap();
        assert!(cmd_rx.try_recv().is_err());
    }

    #[test]
    fn sticker_favorites_adopt_sync_and_persist_local() {
        let (mut live, _cmd_rx, _chat_id) = seeded();
        assert!(live.synced_sticker_favorites().is_empty());
        live.apply_wire_event(WireEvent::StickerFavoriteChanged {
            filehash: "hash-a".to_owned(),
            favorite: true,
        });
        live.apply_wire_event(WireEvent::StickerFavoriteChanged {
            filehash: "hash-b".to_owned(),
            favorite: true,
        });
        live.apply_wire_event(WireEvent::StickerFavoriteChanged {
            filehash: "hash-a".to_owned(),
            favorite: false,
        });
        assert_eq!(live.synced_sticker_favorites(), vec!["hash-b".to_owned()]);
        assert!(live.drain_events().contains(&PortEvent::StickerFavoritesChanged));

        live.set_local_sticker_favorite(7, true).unwrap();
        live.set_local_sticker_favorite(7, true).unwrap();
        assert_eq!(live.local_sticker_favorites(), vec![7]);
        live.set_local_sticker_favorite(7, false).unwrap();
        assert!(live.local_sticker_favorites().is_empty());
    }

    #[test]
    fn blocked_and_sticker_sets_survive_a_relaunch() {
        let dir =
            std::env::temp_dir().join(format!("whatnext-gpui-localsettle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let (mut live, _cmd_rx, chat_id) = seeded();
        // Rebuild over the same manual channels shape with
        // the document attached, then write through it.
        let (cmd_tx, _cmd_rx2) = channel();
        let (_evt_tx, evt_rx) = channel();
        let mut first = LiveBackend::new(BackendChannels { commands: cmd_tx, events: evt_rx })
            .with_settings_file(path.clone());
        first.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            DM,
            "Sarah Miller",
            LiveChatKind::Dm,
            1_700_000_300,
        )));
        let first_chat = first.chats(ChatFilter::All, "")[0].id;
        first.set_blocked(first_chat, true).unwrap();
        first.set_local_sticker_favorite(9, true).unwrap();
        first.apply_wire_event(WireEvent::StickerFavoriteChanged {
            filehash: "hash-z".to_owned(),
            favorite: true,
        });
        drop(first);
        let _ = live.set_blocked(chat_id, false);

        let (cmd_tx, _cmd_rx3) = channel();
        let (_evt_tx, evt_rx) = channel();
        let mut second = LiveBackend::new(BackendChannels { commands: cmd_tx, events: evt_rx })
            .with_settings_file(path.clone());
        second.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            DM,
            "Sarah Miller",
            LiveChatKind::Dm,
            1_700_000_300,
        )));
        assert!(second.chats(ChatFilter::All, "")[0].blocked);
        assert_eq!(second.local_sticker_favorites(), vec![9]);
        assert_eq!(second.synced_sticker_favorites(), vec!["hash-z".to_owned()]);
        // The seed still wins over the persisted copy.
        second.apply_wire_event(WireEvent::Blocklist(Vec::new()));
        assert!(!second.chats(ChatFilter::All, "")[0].blocked);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn double_block_toggle_rolls_back_in_either_order() {
        // Block then unblock quickly; the unblock
        // fails, so the server still holds the block
        // and the row must return to blocked, not to
        // the state before the first toggle.
        let (mut live, cmd_rx, chat_id) = seeded();
        live.set_blocked(chat_id, true).unwrap();
        live.set_blocked(chat_id, false).unwrap();
        assert_eq!(cmd_rx.try_iter().count(), 2);
        // The block confirms through the reported list.
        live.apply_wire_event(WireEvent::Blocklist(vec![DM.to_owned()]));
        assert!(!live.chat(chat_id).unwrap().blocked, "the unblock intent still paints");
        live.apply_wire_event(WireEvent::BlockFailed {
            chat_jid: DM.to_owned(),
            message: "unblock refused".to_owned(),
        });
        assert!(live.chat(chat_id).unwrap().blocked, "failed unblock restores the block");

        // The other order: the block fails first, the
        // unblock then confirms. The failure must not
        // resurrect a block the unblock removed.
        let (mut live, _cmd_rx, chat_id) = seeded();
        live.set_blocked(chat_id, true).unwrap();
        live.set_blocked(chat_id, false).unwrap();
        live.apply_wire_event(WireEvent::BlockFailed {
            chat_jid: DM.to_owned(),
            message: "block refused".to_owned(),
        });
        assert!(!live.chat(chat_id).unwrap().blocked, "the unblock intent still paints");
        live.apply_wire_event(WireEvent::Blocklist(Vec::new()));
        assert!(!live.chat(chat_id).unwrap().blocked);
        assert!(live.blocked_contacts().is_empty());

        // A stale connect seed fetched before the block
        // landed neither settles nor overwrites it.
        let (mut live, _cmd_rx, chat_id) = seeded();
        live.set_blocked(chat_id, true).unwrap();
        live.apply_wire_event(WireEvent::Blocklist(Vec::new()));
        assert!(live.chat(chat_id).unwrap().blocked, "stale seed keeps the pending block");
        live.apply_wire_event(WireEvent::BlockFailed {
            chat_jid: DM.to_owned(),
            message: "block refused".to_owned(),
        });
        assert!(!live.chat(chat_id).unwrap().blocked, "the snapshot survived the seed");
    }

    #[test]
    fn archive_mute_pin_and_channel_mute_roll_back() {
        let (mut live, _cmd_rx, chat_id) = seeded();
        live.set_archived(chat_id, true).unwrap();
        live.set_muted(chat_id, true).unwrap();
        live.set_pinned(chat_id, true).unwrap();
        let chat = live.chat(chat_id).unwrap();
        assert!(chat.archived && chat.muted && chat.pinned);
        for action in [ChatAction::Archive, ChatAction::Mute, ChatAction::Pin] {
            live.apply_wire_event(WireEvent::ChatActionFailed {
                chat_jid: DM.to_owned(),
                action,
                message: "refused".to_owned(),
            });
        }
        let chat = live.chat(chat_id).unwrap();
        assert!(!chat.archived && !chat.muted && !chat.pinned, "every flag restored");

        // A confirmed flag settles; a later failure
        // names only the write still in flight.
        live.set_archived(chat_id, true).unwrap();
        live.apply_wire_event(WireEvent::ArchiveChanged {
            chat_jid: DM.to_owned(),
            archived: true,
        });
        live.set_archived(chat_id, false).unwrap();
        live.apply_wire_event(WireEvent::ChatActionFailed {
            chat_jid: DM.to_owned(),
            action: ChatAction::Unarchive,
            message: "refused".to_owned(),
        });
        assert!(live.chat(chat_id).unwrap().archived);

        // Channel mute carries the same snapshot.
        live.apply_wire_event(WireEvent::ChannelsListed {
            channels: vec![LiveChannel {
                jid: CHANNEL.to_owned(),
                name: "City News".to_owned(),
                description: String::new(),
                followers: 10,
                verified: false,
                role: backend::LiveChannelRole::Follower,
                muted: false,
                follower_muted: false,
                invite_code: None,
                created_at: 0,
            }],
        });
        let channel_id = live.channels()[0].id;
        live.set_channel_muted(channel_id, true).unwrap();
        assert!(live.channels()[0].muted);
        live.apply_wire_event(WireEvent::ChannelMuteFailed {
            jid: CHANNEL.to_owned(),
            message: "mute refused".to_owned(),
        });
        assert!(!live.channels()[0].muted, "channel mute restored");
    }

    #[test]
    fn crash_and_disconnect_forget_typing_and_presence_markers() {
        let (mut live, cmd_rx, chat_id) = seeded();
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        live.set_typing(chat_id, true).unwrap();
        live.set_own_presence(true).unwrap();
        live.set_presence_watch(Some(chat_id)).unwrap();
        let _ = cmd_rx.try_iter().count();
        // Crash-restart inside one drain: the markers
        // die with the link, so the same states send
        // again on the new one.
        live.apply_wire_event(WireEvent::Crashed {
            summary: "worker died".to_owned(),
            restarted: true,
        });
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        live.set_typing(chat_id, true).unwrap();
        live.set_own_presence(true).unwrap();
        live.set_presence_watch(Some(chat_id)).unwrap();
        let sent: Vec<WireCommand> = cmd_rx.try_iter().collect();
        assert_eq!(sent.len(), 3, "typing, presence and watch re-send after a crash: {sent:?}");
        // A plain disconnect forgets typing the same
        // way, so typing after a reconnect sends.
        live.apply_wire_event(WireEvent::ConnectionLost { reason: "dropped".to_owned() });
        live.apply_wire_event(WireEvent::Connected { account: "me".to_owned() });
        live.set_typing(chat_id, true).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::SetTyping { ref chat_jid, typing: true }) if chat_jid == DM
        ));
    }

    #[test]
    fn blocked_contacts_list_non_roster_and_skip_channels() {
        let (mut live, cmd_rx, _chat_id) = seeded();
        // Blocked from the phone: no roster row, plus a
        // blocked channel that must not list here.
        live.apply_wire_event(WireEvent::Blocklist(vec![
            "10000000002@s.whatsapp.net".to_owned(),
            CHANNEL.to_owned(),
            DM.to_owned(),
        ]));
        let contacts = live.blocked_contacts();
        assert_eq!(contacts.len(), 2, "direct addresses only: {contacts:?}");
        let non_roster =
            contacts.iter().find(|contact| contact.name == "+10000000002").expect("non-roster row");
        assert!(contacts.iter().any(|contact| contact.name == "Sarah Miller"));
        // The non-roster contact unblocks through the
        // same verb, dispatch first.
        live.set_blocked(non_roster.chat_id, false).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::BlockContact { ref chat_jid, block: false })
                if chat_jid == "10000000002@s.whatsapp.net"
        ));
        assert_eq!(live.blocked_contacts().len(), 1);
    }

    #[test]
    fn account_sets_persist_encrypted_and_local_favorites_survive_relink() {
        let dir =
            std::env::temp_dir().join(format!("whatnext-gpui-account-sets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        // A document written before the archive stood
        // behind the sets: plaintext blocked JIDs.
        std::fs::write(
            &path,
            r#"{"blocked_jids":["10000000002@s.whatsapp.net"],"sticker_favorites":["hash-a"],"local_sticker_favorites":[9]}"#,
        )
        .unwrap();
        let held = Arc::new(std::sync::Mutex::new(AccountSets::default()));
        let load_held = held.clone();
        let save_held = held.clone();
        let store = AccountSetsStore {
            load: Arc::new(move || load_held.lock().unwrap().clone()),
            save: Arc::new(move |sets| {
                *save_held.lock().unwrap() = sets.clone();
                true
            }),
        };
        let (cmd_tx, _cmd_rx) = channel();
        let (_evt_tx, evt_rx) = channel();
        let mut live = LiveBackend::new(BackendChannels { commands: cmd_tx, events: evt_rx })
            .with_settings_file(path.clone())
            .with_account_sets(store);
        // Migrated into the archive store and scrubbed
        // from the plaintext document.
        assert_eq!(held.lock().unwrap().blocked_jids, vec!["10000000002@s.whatsapp.net"]);
        assert_eq!(held.lock().unwrap().sticker_favorites, vec!["hash-a"]);
        let doc = std::fs::read_to_string(&path).unwrap();
        assert!(!doc.contains("10000000002"), "no blocked number in plaintext: {doc}");
        assert!(!doc.contains("hash-a"), "no synced hash in plaintext: {doc}");
        assert!(doc.contains("local_sticker_favorites"), "device-local set stands: {doc}");
        // A later write goes to the archive only.
        live.apply_wire_event(WireEvent::Blocklist(vec![DM.to_owned()]));
        assert_eq!(held.lock().unwrap().blocked_jids, vec![DM]);
        let doc = std::fs::read_to_string(&path).unwrap();
        assert!(!doc.contains(DM), "seed persists encrypted only: {doc}");
        // Relink teardown keeps the device-local pack
        // favorites.
        clear_persisted_account_state(&path);
        let doc = std::fs::read_to_string(&path).unwrap();
        assert!(doc.contains("local_sticker_favorites"), "local favorites survive: {doc}");
        assert!(doc.contains('9'), "the favorite itself survives: {doc}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remote_access_units_ride_through_and_a_keyframe_supersedes_the_queue() {
        let (mut live, _cmd_rx) = manual();
        let au = |keyframe: bool, byte: u8| WireEvent::CallVideoAu {
            sender: Some(DM.to_owned()),
            data: vec![0, 0, 0, 1, byte],
            keyframe,
            orientation: 0,
        };
        // Inter units keep their chain: each references
        // the last, so none may drop while queued.
        live.apply_wire_event(au(true, 5));
        live.apply_wire_event(au(false, 1));
        live.apply_wire_event(au(false, 1));
        let events = live.drain_events();
        assert_eq!(events.len(), 3);
        assert!(matches!(
            &events[0],
            PortEvent::CallRemoteAu { sender: Some(sender), keyframe: true, .. } if sender == DM
        ));
        // A keyframe supersedes every unit still queued:
        // the decoder resyncs from it and the stale chain
        // is worthless.
        live.apply_wire_event(au(false, 1));
        live.apply_wire_event(au(false, 1));
        live.apply_wire_event(au(true, 5));
        live.apply_wire_event(au(false, 1));
        let events = live.drain_events();
        assert_eq!(events.len(), 2, "only the keyframe and its chain stand");
        assert!(matches!(&events[0], PortEvent::CallRemoteAu { keyframe: true, .. }));
        assert!(matches!(&events[1], PortEvent::CallRemoteAu { keyframe: false, .. }));
    }

    #[test]
    fn a_keyframe_supersedes_only_its_own_senders_chain() {
        let (mut live, _cmd_rx) = manual();
        let au = |sender: &str, keyframe: bool| WireEvent::CallVideoAu {
            sender: Some(sender.to_owned()),
            data: vec![0, 0, 0, 1, if keyframe { 5 } else { 1 }],
            keyframe,
            orientation: 0,
        };
        // Two group senders interleave; Bima's keyframe must
        // not cut Alya's queued chain.
        live.apply_wire_event(au("a", true));
        live.apply_wire_event(au("a", false));
        live.apply_wire_event(au("b", true));
        live.apply_wire_event(au("b", false));
        live.apply_wire_event(au("b", true));
        let events = live.drain_events();
        let senders: Vec<(&str, bool)> = events
            .iter()
            .map(|event| match event {
                PortEvent::CallRemoteAu { sender: Some(sender), keyframe, .. } => {
                    (sender.as_str(), *keyframe)
                }
                other => panic!("unexpected event {other:?}"),
            })
            .collect();
        assert_eq!(senders, [("a", true), ("a", false), ("b", true)]);
    }

    #[test]
    fn queue_overflow_drops_the_chain_and_resyncs_at_a_keyframe() {
        let (mut live, _cmd_rx) = manual();
        let au = |keyframe: bool, bytes: usize| WireEvent::CallVideoAu {
            sender: Some(DM.to_owned()),
            data: vec![1; bytes],
            keyframe,
            orientation: 0,
        };
        // Fill past the unit cap: the chain drops whole
        // rather than losing its newest unit into a hole,
        // and inter units keep dropping until a keyframe.
        live.apply_wire_event(au(true, 5));
        for _ in 0..120 {
            live.apply_wire_event(au(false, 5));
        }
        assert!(live.drain_events().is_empty(), "the overflowed chain dropped whole");
        live.apply_wire_event(au(false, 5));
        assert!(live.drain_events().is_empty(), "inter units wait for resync");
        live.apply_wire_event(au(true, 5));
        live.apply_wire_event(au(false, 5));
        assert_eq!(live.drain_events().len(), 2, "the keyframe starts a whole chain");
        // Byte bounds: one unit past the per-unit cap is
        // refused and breaks its chain the same way, and
        // units that would pass the total byte cap drop
        // the chain instead of queueing past it.
        live.apply_wire_event(au(true, 5));
        live.apply_wire_event(au(false, 2 * 1024 * 1024 + 1));
        assert!(live.drain_events().is_empty(), "an oversize unit drops its chain");
        live.apply_wire_event(au(true, 1024 * 1024));
        for _ in 0..10 {
            live.apply_wire_event(au(false, 1024 * 1024));
        }
        assert!(live.drain_events().is_empty(), "the byte cap drops the chain whole");
        live.apply_wire_event(au(true, 5));
        assert_eq!(live.drain_events().len(), 1, "resync after the byte cap");
    }
    fn poll_message(id: &str, from_me: bool) -> LiveMessage {
        let mut message = LiveMessage::text(
            id,
            GROUP,
            Some("Bimo".to_owned()),
            "Ship it?",
            1_700_000_300,
            from_me,
        );
        message.kind = LiveMessageKind::Poll {
            question: "Ship it?".to_owned(),
            options: vec![("Yes".to_owned(), 1), ("No".to_owned(), 0)],
            multiple: false,
            my_votes: Vec::new(),
            correct: None,
        };
        message.poll_secret = Some(vec![7; 32]);
        message.poll_creator = Some(DM.to_owned());
        message.poll_ballots = vec![(DM.to_owned(), vec![0])];
        message
    }

    fn event_message(id: &str, from_me: bool) -> LiveMessage {
        let mut message =
            LiveMessage::text(id, GROUP, Some("Bimo".to_owned()), "Review", 1_700_000_300, from_me);
        message.kind = LiveMessageKind::Event {
            name: "Review".to_owned(),
            description: "Bring slices".to_owned(),
            start_time: 1_700_100_000,
            end_time: 1_700_107_200,
            location: "Studio".to_owned(),
            join_link: String::new(),
            scheduled_call: false,
            extra_guests: true,
            canceled: false,
            my_rsvp: None,
            going: 1,
            maybe: 0,
            not_going: 0,
        };
        message.event_secret = Some(vec![9; 32]);
        message.event_creator = Some(DM.to_owned());
        message.event_ballots = vec![(DM.to_owned(), WireRsvp::Going)];
        message
    }

    fn rich_seeded() -> (LiveBackend, MpscReceiver<WireCommand>, ChatId) {
        let (mut live, cmd_rx) = manual();
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            GROUP,
            "Studio",
            LiveChatKind::Group,
            1_700_000_300,
        )));
        live.apply_wire_event(WireEvent::MessageUpsert(poll_message("p1", false)));
        live.apply_wire_event(WireEvent::MessageUpsert(event_message("e1", true)));
        let chat_id = live.chats(ChatFilter::All, "")[0].id;
        (live, cmd_rx, chat_id)
    }

    #[test]
    fn received_poll_and_event_keep_their_kind_and_register_secrets() {
        let (mut live, cmd_rx, chat_id) = rich_seeded();
        let messages = live.messages(chat_id).unwrap();
        assert_eq!(messages.len(), 2);
        let poll = messages.iter().find(|m| m.kind == MessageKind::Poll).unwrap();
        assert_eq!(poll.body, "Ship it?");
        let standing = poll.poll.clone().unwrap();
        assert_eq!(standing.options, vec![("Yes".to_owned(), 1), ("No".to_owned(), 0)]);
        assert_eq!(standing.voters.len(), 1);
        let event = messages.iter().find(|m| m.kind == MessageKind::Event).unwrap();
        assert_eq!(event.body, "Review");
        assert_eq!(event.event.as_ref().unwrap().going, 1);
        // Both creation secrets registered exactly once.
        let sent: Vec<WireCommand> = cmd_rx.try_iter().collect();
        assert_eq!(
            sent.iter().filter(|cmd| matches!(cmd, WireCommand::RegisterPollSecret { .. })).count(),
            1
        );
        assert_eq!(
            sent.iter()
                .filter(|cmd| matches!(cmd, WireCommand::RegisterEventSecret { .. }))
                .count(),
            1
        );
        live.apply_wire_event(WireEvent::MessageUpsert(poll_message("p1", false)));
        assert!(cmd_rx.try_recv().is_err(), "no second registration");
        live.drain_events();
    }

    #[test]
    fn own_ballot_never_doubles_and_a_bare_reupsert_keeps_the_tally() {
        let (mut live, _cmd_rx) = manual();
        live.own_jid = "10000000009@s.whatsapp.net".to_owned();
        live.own_lid = "10000000009@lid".to_owned();
        live.apply_wire_event(WireEvent::ChatUpsert(live_chat(
            GROUP,
            "Studio",
            LiveChatKind::Group,
            1_700_000_300,
        )));
        let chat_id = live.chats(ChatFilter::All, "")[0].id;
        // Archive tables carrying my own phone address and
        // LID beside a peer: my ballot stands in my_votes
        // and my_rsvp alone, never in the voter lists.
        let mut poll = poll_message("p1", false);
        if let LiveMessageKind::Poll { options, my_votes, .. } = &mut poll.kind {
            *options = vec![("Yes".to_owned(), 2), ("No".to_owned(), 1)];
            *my_votes = vec![0];
        }
        poll.poll_ballots = vec![
            (live.own_jid.clone(), vec![0]),
            (live.own_lid.clone(), vec![0]),
            (DM.to_owned(), vec![1]),
        ];
        live.apply_wire_event(WireEvent::MessageUpsert(poll));
        let mut event = event_message("e1", false);
        if let LiveMessageKind::Event { my_rsvp, going, maybe, .. } = &mut event.kind {
            *my_rsvp = Some(WireRsvp::Going);
            *going = 2;
            *maybe = 1;
        }
        event.event_ballots = vec![
            (live.own_jid.clone(), WireRsvp::Going),
            (live.own_lid.clone(), WireRsvp::Going),
            (DM.to_owned(), WireRsvp::Maybe),
        ];
        live.apply_wire_event(WireEvent::MessageUpsert(event));
        let messages = live.messages(chat_id).unwrap();
        let standing =
            messages.iter().find(|m| m.kind == MessageKind::Poll).unwrap().poll.clone().unwrap();
        assert_eq!(standing.my_votes, vec![0]);
        assert_eq!(standing.voters.len(), 1, "only the peer lists as a voter");
        let key = (GROUP.to_owned(), "e1".to_owned());
        assert_eq!(
            live.message_meta[&key].event_ballots,
            vec![(DM.to_owned(), WireRsvp::Maybe)],
            "only the peer lists as a responder"
        );
        // A bare creation re-upsert states no tally and no
        // own answer: the standing counts and answers keep.
        let mut bare_poll = poll_message("p1", false);
        if let LiveMessageKind::Poll { options, .. } = &mut bare_poll.kind {
            *options = vec![("Yes".to_owned(), 0), ("No".to_owned(), 0)];
        }
        bare_poll.poll_ballots = Vec::new();
        live.apply_wire_event(WireEvent::MessageUpsert(bare_poll));
        let mut bare_event = event_message("e1", false);
        if let LiveMessageKind::Event { going, .. } = &mut bare_event.kind {
            *going = 0;
        }
        bare_event.event_ballots = Vec::new();
        live.apply_wire_event(WireEvent::MessageUpsert(bare_event));
        let messages = live.messages(chat_id).unwrap();
        let standing =
            messages.iter().find(|m| m.kind == MessageKind::Poll).unwrap().poll.clone().unwrap();
        assert_eq!(standing.options, vec![("Yes".to_owned(), 2), ("No".to_owned(), 1)]);
        assert_eq!(standing.my_votes, vec![0]);
        assert_eq!(standing.voters.len(), 1);
        let event =
            messages.iter().find(|m| m.kind == MessageKind::Event).unwrap().event.clone().unwrap();
        assert_eq!((event.going, event.maybe, event.not_going), (2, 1, 0));
        assert_eq!(event.my_rsvp, Some(EventRsvp::Going));
        assert_eq!(live.message_meta[&key].event_ballots, vec![(DM.to_owned(), WireRsvp::Maybe)]);
        live.drain_events();
    }

    #[test]
    fn poll_vote_dispatches_settles_and_rolls_back_whole() {
        let (mut live, cmd_rx, chat_id) = rich_seeded();
        let _ = cmd_rx.try_iter().count();
        live.drain_events();
        let poll_id = live
            .messages(chat_id)
            .unwrap()
            .iter()
            .find(|m| m.kind == MessageKind::Poll)
            .map(|m| m.id)
            .unwrap();
        live.vote_poll(poll_id, 1).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::VotePoll { ref message_id, ref options, .. })
                if message_id == "p1" && options == &vec![1]
        ));
        let standing = live.messages(chat_id).unwrap()[0].poll.clone().unwrap();
        assert_eq!(standing.my_votes, vec![1]);
        assert_eq!(standing.options[1].1, 1);
        // A peer vote lands beside mine; my failure then
        // rolls only my ballot back, the peer stands.
        live.apply_wire_event(WireEvent::PollVote {
            chat_jid: GROUP.to_owned(),
            message_id: "p1".to_owned(),
            voter_jid: "10000000002@s.whatsapp.net".to_owned(),
            from_me: false,
            selected: vec![1],
        });
        live.apply_wire_event(WireEvent::PollVoteFailed {
            chat_jid: GROUP.to_owned(),
            message_id: "p1".to_owned(),
            message: "vote failed".to_owned(),
        });
        let standing = live.messages(chat_id).unwrap()[0].poll.clone().unwrap();
        assert!(standing.my_votes.is_empty());
        assert_eq!(standing.options, vec![("Yes".to_owned(), 1), ("No".to_owned(), 1)]);
        assert!(live.drain_events().contains(&PortEvent::ActionFailed("vote failed".to_owned())));
        // A settled vote keeps its standing.
        live.vote_poll(poll_id, 0).unwrap();
        let _ = cmd_rx.try_recv();
        live.apply_wire_event(WireEvent::PollVote {
            chat_jid: GROUP.to_owned(),
            message_id: "p1".to_owned(),
            voter_jid: "10000000009@s.whatsapp.net".to_owned(),
            from_me: true,
            selected: vec![0],
        });
        let standing = live.messages(chat_id).unwrap()[0].poll.clone().unwrap();
        assert_eq!(standing.my_votes, vec![0]);
        assert_eq!(standing.options[0].1, 2);
    }

    #[test]
    fn event_answer_dispatches_and_failure_restores_previous() {
        let (mut live, cmd_rx, chat_id) = rich_seeded();
        let _ = cmd_rx.try_iter().count();
        live.drain_events();
        let event_id = live
            .messages(chat_id)
            .unwrap()
            .iter()
            .find(|m| m.kind == MessageKind::Event)
            .map(|m| m.id)
            .unwrap();
        live.respond_event(event_id, EventRsvp::Going, 2).unwrap();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::RespondEvent {
                response: WireRsvp::Going,
                extra_guest_count: Some(2),
                ..
            })
        ));
        let standing = live.messages(chat_id).unwrap()[1].event.clone().unwrap();
        assert_eq!((standing.going, standing.my_guests), (2, 2));
        // Failure with no previous answer retracts whole.
        live.apply_wire_event(WireEvent::EventRespondFailed {
            chat_jid: GROUP.to_owned(),
            message_id: "e1".to_owned(),
            message: "answer failed".to_owned(),
        });
        let standing = live.messages(chat_id).unwrap()[1].event.clone().unwrap();
        assert_eq!(standing.my_rsvp, None);
        assert_eq!((standing.going, standing.my_guests), (1, 0));
        // A peer answer moves the tally; mine settles.
        live.apply_wire_event(WireEvent::EventResponse {
            chat_jid: GROUP.to_owned(),
            message_id: "e1".to_owned(),
            responder_jid: "10000000002@s.whatsapp.net".to_owned(),
            from_me: false,
            response: WireRsvp::Maybe,
            extra_guest_count: None,
        });
        live.respond_event(event_id, EventRsvp::NotGoing, 0).unwrap();
        let _ = cmd_rx.try_recv();
        live.apply_wire_event(WireEvent::EventResponse {
            chat_jid: GROUP.to_owned(),
            message_id: "e1".to_owned(),
            responder_jid: "10000000009@s.whatsapp.net".to_owned(),
            from_me: true,
            response: WireRsvp::NotGoing,
            extra_guest_count: Some(0),
        });
        let standing = live.messages(chat_id).unwrap()[1].event.clone().unwrap();
        assert_eq!((standing.going, standing.maybe, standing.not_going), (1, 1, 1));
        assert_eq!(standing.my_rsvp, Some(EventRsvp::NotGoing));
    }

    #[test]
    fn event_edit_dispatches_and_failure_rolls_back() {
        let (mut live, cmd_rx, chat_id) = rich_seeded();
        let _ = cmd_rx.try_iter().count();
        live.drain_events();
        let event_id = live
            .messages(chat_id)
            .unwrap()
            .iter()
            .find(|m| m.kind == MessageKind::Event)
            .map(|m| m.id)
            .unwrap();
        let standing = live.messages(chat_id).unwrap()[1].event.clone().unwrap();
        let fields = EventDraftFields {
            name: "Review moved".to_owned(),
            description: standing.description.clone(),
            start_wall_minutes: standing.start_wall_minutes,
            end_wall_minutes: Some(standing.end_wall_minutes),
            location: standing.location.clone(),
            link: String::new(),
            extra_guests: true,
        };
        live.edit_event(event_id, &fields, false).unwrap();
        // The untouched times keep their exact wire
        // instants.
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(WireCommand::EditEvent { ref name, start_time: 1_700_100_000, end_time: 1_700_107_200, canceled: false, .. })
                if name == "Review moved"
        ));
        assert_eq!(live.messages(chat_id).unwrap()[1].body, "Review moved");
        live.apply_wire_event(WireEvent::EventEditFailed {
            chat_jid: GROUP.to_owned(),
            message_id: "e1".to_owned(),
            message: "edit failed".to_owned(),
        });
        assert_eq!(live.messages(chat_id).unwrap()[1].body, "Review");
        // A peer edit lands whole, tallies standing.
        live.apply_wire_event(WireEvent::EventEdited {
            chat_jid: GROUP.to_owned(),
            message_id: "e1".to_owned(),
            name: "Review canceled".to_owned(),
            description: String::new(),
            start_time: 1_700_100_000,
            end_time: 0,
            location: String::new(),
            join_link: String::new(),
            scheduled_call: false,
            extra_guests: false,
            canceled: true,
        });
        let standing = live.messages(chat_id).unwrap()[1].event.clone().unwrap();
        assert!(standing.canceled);
        assert_eq!(standing.going, 1);
    }

    #[test]
    fn session_end_releases_pending_rich_state_and_secrets() {
        let (mut live, cmd_rx, chat_id) = rich_seeded();
        let _ = cmd_rx.try_iter().count();
        live.drain_events();
        let messages = live.messages(chat_id).unwrap();
        let poll_id = messages.iter().find(|m| m.kind == MessageKind::Poll).unwrap().id;
        let event_id = messages.iter().find(|m| m.kind == MessageKind::Event).unwrap().id;
        // One write of each kind stands unsettled, plus
        // a channel vote snapshot.
        live.vote_poll(poll_id, 1).unwrap();
        live.respond_event(event_id, EventRsvp::Going, 0).unwrap();
        let standing = live.messages(chat_id).unwrap()[1].event.clone().unwrap();
        let fields = EventDraftFields {
            name: "Review moved".to_owned(),
            description: standing.description.clone(),
            start_wall_minutes: standing.start_wall_minutes,
            end_wall_minutes: Some(standing.end_wall_minutes),
            location: standing.location.clone(),
            link: String::new(),
            extra_guests: true,
        };
        live.edit_event(event_id, &fields, false).unwrap();
        live.pending_channel_votes.insert(
            (GROUP.to_owned(), 7),
            ChannelPoll { question: "Ship it?".to_owned(), options: Vec::new(), multiple: false },
        );
        assert!(!live.pending_poll_votes.is_empty());
        assert!(!live.pending_event_rsvps.is_empty());
        assert!(!live.pending_event_edits.is_empty());
        assert!(!live.registered_secrets.is_empty());
        // Logout mid-vote: every snapshot and the
        // secret ledger go with the session, so no
        // later failure spends a dead snapshot and a
        // restarted backend hears the secrets again.
        live.apply_wire_event(WireEvent::LoggedOut);
        assert!(live.pending_poll_votes.is_empty());
        assert!(live.pending_event_rsvps.is_empty());
        assert!(live.pending_event_edits.is_empty());
        assert!(live.pending_channel_votes.is_empty());
        assert!(live.registered_secrets.is_empty());
        let _ = cmd_rx.try_iter().count();
        live.apply_wire_event(WireEvent::MessageUpsert(poll_message("p1", false)));
        assert!(
            cmd_rx.try_iter().any(|cmd| matches!(cmd, WireCommand::RegisterPollSecret { .. })),
            "the next session registers the archive secret again"
        );
        live.drain_events();
    }

    #[test]
    fn connection_lost_keeps_the_pending_vote_for_its_failure() {
        let (mut live, cmd_rx, chat_id) = rich_seeded();
        let _ = cmd_rx.try_iter().count();
        live.drain_events();
        let poll_id = live
            .messages(chat_id)
            .unwrap()
            .iter()
            .find(|m| m.kind == MessageKind::Poll)
            .map(|m| m.id)
            .unwrap();
        live.vote_poll(poll_id, 1).unwrap();
        let _ = cmd_rx.try_recv();
        let standing = live.messages(chat_id).unwrap()[0].poll.clone().unwrap();
        assert_eq!(standing.my_votes, vec![1]);
        // The drop is not the end of the session: the
        // backend reconnects and the vote dispatched
        // before it still answers, so the snapshot and
        // the secret ledger stand.
        live.apply_wire_event(WireEvent::ConnectionLost { reason: "dropped".to_owned() });
        assert!(!live.pending_poll_votes.is_empty());
        assert!(!live.registered_secrets.is_empty());
        // The failure after the drop spends the kept
        // snapshot and rolls the ballot back whole.
        live.apply_wire_event(WireEvent::PollVoteFailed {
            chat_jid: GROUP.to_owned(),
            message_id: "p1".to_owned(),
            message: "vote failed".to_owned(),
        });
        let standing = live.messages(chat_id).unwrap()[0].poll.clone().unwrap();
        assert!(standing.my_votes.is_empty());
        assert_eq!(standing.options, vec![("Yes".to_owned(), 1), ("No".to_owned(), 0)]);
        live.drain_events();
    }

    #[test]
    fn stated_tally_without_me_is_my_retraction_not_a_hybrid() {
        let (mut live, _cmd_rx, chat_id) = rich_seeded();
        live.drain_events();
        // I stand voted and going, counted in both
        // tallies.
        let mut poll = poll_message("p1", false);
        if let LiveMessageKind::Poll { options, my_votes, .. } = &mut poll.kind {
            *options = vec![("Yes".to_owned(), 2), ("No".to_owned(), 0)];
            *my_votes = vec![0];
        }
        poll.poll_ballots = vec![(DM.to_owned(), vec![0])];
        live.apply_wire_event(WireEvent::MessageUpsert(poll));
        let mut event = event_message("e1", true);
        if let LiveMessageKind::Event { my_rsvp, going, .. } = &mut event.kind {
            *my_rsvp = Some(WireRsvp::Going);
            *going = 2;
        }
        event.event_ballots = vec![(DM.to_owned(), WireRsvp::Going)];
        live.apply_wire_event(WireEvent::MessageUpsert(event));
        // The archive states both tallies again without
        // me: I retracted from another device. My
        // ballot and answer clear with the tally
        // instead of standing beside a count that no
        // longer includes me.
        let mut poll = poll_message("p1", false);
        if let LiveMessageKind::Poll { options, .. } = &mut poll.kind {
            *options = vec![("Yes".to_owned(), 1), ("No".to_owned(), 0)];
        }
        poll.poll_ballots = vec![(DM.to_owned(), vec![0])];
        live.apply_wire_event(WireEvent::MessageUpsert(poll));
        let mut event = event_message("e1", true);
        if let LiveMessageKind::Event { going, .. } = &mut event.kind {
            *going = 1;
        }
        event.event_ballots = vec![(DM.to_owned(), WireRsvp::Going)];
        live.apply_wire_event(WireEvent::MessageUpsert(event));
        let messages = live.messages(chat_id).unwrap();
        let standing =
            messages.iter().find(|m| m.kind == MessageKind::Poll).unwrap().poll.clone().unwrap();
        assert_eq!(standing.options, vec![("Yes".to_owned(), 1), ("No".to_owned(), 0)]);
        assert!(standing.my_votes.is_empty(), "retracted ballot does not revive");
        let event =
            messages.iter().find(|m| m.kind == MessageKind::Event).unwrap().event.clone().unwrap();
        assert_eq!(event.going, 1);
        assert_eq!(event.my_rsvp, None, "retracted answer does not revive");
        live.drain_events();
    }

    #[test]
    fn mention_substitution_takes_whole_tokens_only() {
        let replacements = vec![("628111".to_owned(), "@Alex Example".to_owned())];
        let (display, spans) = substitute_mentions("hi @628111 and @6281112", &replacements);
        assert_eq!(display, "hi @Alex Example and @6281112");
        assert_eq!(spans.len(), 1);
        assert_eq!(&display[spans[0].range.clone()], "@Alex Example");
        // Every glued shape stands as typed, no span.
        for body in
            ["@628111abc", "@628111_foo", "foo@628111", "@@628111", "x_@628111", "no tag here"]
        {
            let (display, spans) = substitute_mentions(body, &replacements);
            assert_eq!(display, body, "glued token in {body:?}");
            assert!(spans.is_empty(), "no span in {body:?}");
        }
        // Punctuation boundaries land, each occurrence its
        // own range, and a typed lookalike gains no span.
        let body = "(@628111), @628111. @Alex Example typed";
        let (display, spans) = substitute_mentions(body, &replacements);
        assert_eq!(display, "(@Alex Example), @Alex Example. @Alex Example typed");
        assert_eq!(spans.len(), 2);
        for span in &spans {
            assert_eq!(&display[span.range.clone()], "@Alex Example");
        }
        // The longer user wins whole.
        let replacements = vec![
            ("628111".to_owned(), "@Alex".to_owned()),
            ("6281112".to_owned(), "@Sam".to_owned()),
        ];
        let (display, spans) = substitute_mentions("@6281112 and @628111", &replacements);
        assert_eq!(display, "@Sam and @Alex");
        assert_eq!(spans.len(), 2);
    }
}

//! Backend adapter contract for the GPUI spike.
//!
//! Surfaces talk to a [`BackendPort`], never to a data source directly.
//! The shape mirrors the real crates so a live adapter is a translation
//! exercise, not a redesign:
//!
//! * `crates/backend` owns the protocol boundary: a `Backend` worker
//!   thread receives `BackendCommand`s (send text, chat action, status
//!   mute, channel mute, privacy, profile) and answers with
//!   `BackendEvent`s (`ChatUpsert`, `MessageUpsert`, `MessageSent`,
//!   `Receipt`, `StatusReceived`, `ChannelsListed`, and friends)
//!   carrying `LiveChat`, `LiveMessage`, `LiveStatus`, and
//!   `LiveChannel` payloads keyed by JID.
//! * `crates/core` owns the presentation model the app renders
//!   (`Chat`, `Message` with `Delivery`, `CallEntry`, `Community`).
//! * `crates/store` owns the archive, including global search
//!   (`SearchHit`, newest first over visible text).
//!
//! This spike crate deliberately has no workspace dependencies, so the
//! port speaks in [`crate::model`] types and the mapping is:
//!
//! | port type | real counterpart |
//! |---|---|
//! | [`Chat`] | `LiveChat` / core `Chat` (JID becomes [`ChatId`], title, unread, pinned, muted, archived, favorite carry over) |
//! | [`Message`] | `LiveMessage` / core `Message` (`MessageStatus` is core `Delivery` without `Sending`) |
//! | [`StatusUpdate`] | `LiveStatus` |
//! | [`Channel`] | `LiveChannel` |
//! | [`Community`] | core `Community` / `CommunityOverview` |
//! | [`Call`] | `CallRecord` / core `CallEntry` (missed is a flag there, a direction here) |
//! | [`Settings`] | own profile plus privacy commands |
//! | [`SearchHit`] | store `SearchHit` |
//!
//! Two deliberate differences from the real boundary. First, reads are
//! synchronous snapshots: a GPUI entity renders from owned state each
//! frame, so the port hands back clones the surface may keep, and a
//! live adapter serves them from its local cache of upserts. Second,
//! mutations return a typed [`BackendError`] immediately and queue a
//! [`BackendEvent`] for anything the rest of the shell must react to,
//! where the real backend confirms asynchronously over its channel.
//! [`BackendPort::drain_events`] is that channel, drained once per
//! frame by the shell.

use std::fmt;

use crate::model::{
    Call, Channel, ChannelId, Chat, ChatFilter, ChatId, Community, CommunityId, DemoModel,
    Message, MessageId, Settings, StatusId, StatusUpdate, MAX_PINNED_CHATS,
};

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Why a port operation was refused. Refusals never mutate state, the
/// same rule the real backends apply to commands they reject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendError {
    UnknownChat(ChatId),
    UnknownMessage(MessageId),
    UnknownStatus(StatusId),
    UnknownChannel(ChannelId),
    UnknownCommunity(CommunityId),
    /// A send whose body is empty after trimming.
    EmptyMessage,
    /// Pinning beyond [`MAX_PINNED_CHATS`], the native limit.
    PinLimitReached,
    /// The operation exists in the contract but this backend cannot
    /// perform it (for example a live-only action on the demo data).
    Unsupported(&'static str),
    /// The backend is not connected, so the operation cannot run.
    /// Carries the human-readable reason for the shell to surface.
    Unavailable(String),
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownChat(id) => write!(f, "unknown chat {}", id.0),
            Self::UnknownMessage(id) => write!(f, "unknown message {}", id.0),
            Self::UnknownStatus(id) => write!(f, "unknown status {}", id.0),
            Self::UnknownChannel(id) => write!(f, "unknown channel {}", id.0),
            Self::UnknownCommunity(id) => write!(f, "unknown community {}", id.0),
            Self::EmptyMessage => write!(f, "message body is empty"),
            Self::PinLimitReached => {
                write!(f, "at most {MAX_PINNED_CHATS} chats can be pinned")
            }
            Self::Unsupported(what) => write!(f, "{what} is not supported by this backend"),
            Self::Unavailable(reason) => write!(f, "backend unavailable: {reason}"),
        }
    }
}

impl std::error::Error for BackendError {}

pub type BackendResult<T> = Result<T, BackendError>;

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

/// Something changed that surfaces other than the caller may render.
/// Payloads are full snapshots, like the real `ChatUpsert` and
/// `MessageUpsert`, so a consumer never has to read back to converge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendEvent {
    /// The account is linked and data may be read.
    Connected,
    /// The session ended (logout or transport loss); reads may keep
    /// serving the last snapshot, sends will fail as unavailable.
    Disconnected,
    /// A chat appeared or any of its rendered fields changed: flags,
    /// unread count, preview activity, archive or mute state.
    ChatUpserted(Chat),
    /// An incoming message landed in a chat.
    MessageReceived(Message),
    /// An outgoing message was accepted. The matching
    /// [`BackendEvent::ChatUpserted`] carries the new preview state.
    MessageSent { chat_id: ChatId, message_id: MessageId },
    /// A message was deleted from a chat.
    MessageDeleted { chat_id: ChatId, message_id: MessageId },
    /// A status update was marked seen.
    StatusSeen(StatusId),
    /// A channel's unread or mute state changed.
    ChannelUpdated(Channel),
    /// A community's unread state changed.
    CommunityUpdated(Community),
    /// Settings were replaced; theme and privacy readers re-render.
    SettingsChanged(Settings),
}

/// One global-search hit: the matched message plus the chat context
/// the result list renders, mirroring the store's `SearchHit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub chat_id: ChatId,
    pub chat_name: String,
    pub message: Message,
}

// ---------------------------------------------------------------------------
// Port
// ---------------------------------------------------------------------------

/// The contract every GPUI surface is sliced against.
///
/// Reads return owned snapshots in render order (chat list pinned
/// first then most recent, messages oldest first, statuses unseen
/// first with muted authors last, calls most recent first), matching
/// the ordering [`DemoModel`] already defines. Mutations validate
/// first, mutate once, and queue the events that describe the change.
pub trait BackendPort {
    // -- chats -----------------------------------------------------------

    /// Chats passing `filter` and the search `query` (name or message
    /// body, case-insensitive), in chat-list order.
    fn chats(&self, filter: ChatFilter, query: &str) -> Vec<Chat>;

    fn chat(&self, id: ChatId) -> BackendResult<Chat>;

    /// Rail badge count: unread outside the archive, muted excluded.
    fn unread_badge_count(&self) -> u32;

    fn archived_count(&self) -> usize;

    fn mark_read(&mut self, id: ChatId) -> BackendResult<()>;
    fn mark_unread(&mut self, id: ChatId) -> BackendResult<()>;

    /// Archiving is a flag, not a deletion; archived chats stay
    /// readable and searchable.
    fn set_archived(&mut self, id: ChatId, archived: bool) -> BackendResult<()>;
    fn set_muted(&mut self, id: ChatId, muted: bool) -> BackendResult<()>;
    fn set_pinned(&mut self, id: ChatId, pinned: bool) -> BackendResult<()>;
    fn set_favorite(&mut self, id: ChatId, favorite: bool) -> BackendResult<()>;

    // -- messages ----------------------------------------------------------

    /// Messages of one chat, oldest first.
    fn messages(&self, chat_id: ChatId) -> BackendResult<Vec<Message>>;

    /// Sends a text message. Sending unarchives the chat and clears
    /// its unread count, matching native behaviour.
    fn send_message(&mut self, chat_id: ChatId, body: &str) -> BackendResult<MessageId>;

    fn delete_message(&mut self, id: MessageId) -> BackendResult<()>;

    /// Global search across every chat, oldest first. A blank query
    /// matches nothing rather than everything.
    fn search_messages(&self, query: &str) -> Vec<SearchHit>;

    // -- status, channels, communities, calls ------------------------------

    fn statuses(&self) -> Vec<StatusUpdate>;
    fn unseen_status_count(&self) -> usize;
    fn mark_status_seen(&mut self, id: StatusId) -> BackendResult<()>;

    fn channels(&self) -> Vec<Channel>;
    fn channel_unread_count(&self) -> u32;
    fn mark_channel_read(&mut self, id: ChannelId) -> BackendResult<()>;
    fn set_channel_muted(&mut self, id: ChannelId, muted: bool) -> BackendResult<()>;

    fn communities(&self) -> Vec<Community>;
    fn mark_community_read(&mut self, id: CommunityId) -> BackendResult<()>;

    fn calls(&self) -> Vec<Call>;
    fn missed_call_count(&self) -> usize;

    // -- settings and events -------------------------------------------------

    fn settings(&self) -> Settings;

    /// Replaces settings wholesale; the settings surface edits a copy
    /// and commits it, so partial updates never interleave.
    fn update_settings(&mut self, settings: Settings) -> BackendResult<()>;

    /// Takes every queued event, oldest first. The shell drains once
    /// per frame and routes each event to the surfaces it touches.
    fn drain_events(&mut self) -> Vec<BackendEvent>;
}

// ---------------------------------------------------------------------------
// Demo backend
// ---------------------------------------------------------------------------

/// [`BackendPort`] over the deterministic [`DemoModel`].
///
/// This is the spike's stand-in for the real session plus archive: the
/// same dataset every surface was sliced against, now behind the
/// contract a live adapter will implement. It starts connected and
/// queues [`BackendEvent::Connected`] so the shell's event routing is
/// exercised from the first frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemoBackend {
    model: DemoModel,
    events: Vec<BackendEvent>,
}

impl Default for DemoBackend {
    fn default() -> Self {
        Self::demo()
    }
}

impl DemoBackend {
    #[must_use]
    pub fn demo() -> Self {
        Self::from_model(DemoModel::demo())
    }

    #[must_use]
    pub fn from_model(model: DemoModel) -> Self {
        Self { model, events: vec![BackendEvent::Connected] }
    }

    /// Read-only view of the underlying model for surfaces that have
    /// not moved to the port yet. New code goes through the trait;
    /// this exists so migration can happen surface by surface.
    #[must_use]
    pub fn model(&self) -> &DemoModel {
        &self.model
    }

    /// Hands the model back, for example when the shell still owns
    /// selection and draft state that the port does not model.
    #[must_use]
    pub fn into_model(self) -> DemoModel {
        self.model
    }

    /// Simulates an incoming message, the demo counterpart of a
    /// `MessageUpsert` arriving from the session. Unread grows unless
    /// the chat is open in the model, exactly as the model defines.
    pub fn simulate_incoming(
        &mut self,
        chat_id: ChatId,
        sender: &str,
        body: &str,
    ) -> BackendResult<MessageId> {
        self.require_chat(chat_id)?;
        if body.trim().is_empty() {
            return Err(BackendError::EmptyMessage);
        }
        let id = self
            .model
            .receive_message(chat_id, sender, body)
            .ok_or(BackendError::EmptyMessage)?;
        if let Some(message) = self.model.last_message(chat_id) {
            self.events.push(BackendEvent::MessageReceived(message.clone()));
        }
        self.push_chat_upsert(chat_id);
        Ok(id)
    }

    fn require_chat(&self, id: ChatId) -> BackendResult<&Chat> {
        self.model.chat(id).ok_or(BackendError::UnknownChat(id))
    }

    fn push_chat_upsert(&mut self, id: ChatId) {
        if let Some(chat) = self.model.chat(id) {
            self.events.push(BackendEvent::ChatUpserted(chat.clone()));
        }
    }
}

impl BackendPort for DemoBackend {
    fn chats(&self, filter: ChatFilter, query: &str) -> Vec<Chat> {
        // Same predicate and ordering as DemoModel::visible_chats, but
        // parameterised: the port must not mutate the model's own
        // filter and search state to answer a read.
        let query = query.trim().to_lowercase();
        let body_hits: Vec<ChatId> = if query.is_empty() {
            Vec::new()
        } else {
            self.model.search_messages(&query).iter().map(|m| m.chat_id).collect()
        };
        let mut visible: Vec<Chat> = self
            .model
            .chats()
            .iter()
            .filter(|chat| filter.matches(chat))
            .filter(|chat| {
                query.is_empty()
                    || chat.name.to_lowercase().contains(&query)
                    || body_hits.contains(&chat.id)
            })
            .cloned()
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
        self.require_chat(id).cloned()
    }

    fn unread_badge_count(&self) -> u32 {
        self.model.unread_badge_count()
    }

    fn archived_count(&self) -> usize {
        self.model.archived_count()
    }

    fn mark_read(&mut self, id: ChatId) -> BackendResult<()> {
        self.require_chat(id)?;
        self.model.mark_read(id);
        self.push_chat_upsert(id);
        Ok(())
    }

    fn mark_unread(&mut self, id: ChatId) -> BackendResult<()> {
        self.require_chat(id)?;
        self.model.mark_unread(id);
        self.push_chat_upsert(id);
        Ok(())
    }

    fn set_archived(&mut self, id: ChatId, archived: bool) -> BackendResult<()> {
        if self.require_chat(id)?.archived == archived {
            return Ok(());
        }
        self.model.set_archived(id, archived);
        self.push_chat_upsert(id);
        Ok(())
    }

    fn set_muted(&mut self, id: ChatId, muted: bool) -> BackendResult<()> {
        if self.require_chat(id)?.muted == muted {
            return Ok(());
        }
        self.model.set_muted(id, muted);
        self.push_chat_upsert(id);
        Ok(())
    }

    fn set_pinned(&mut self, id: ChatId, pinned: bool) -> BackendResult<()> {
        if self.require_chat(id)?.pinned == pinned {
            return Ok(());
        }
        if pinned
            && self.model.chats().iter().filter(|chat| chat.pinned).count() >= MAX_PINNED_CHATS
        {
            return Err(BackendError::PinLimitReached);
        }
        self.model.toggle_pinned(id);
        self.push_chat_upsert(id);
        Ok(())
    }

    fn set_favorite(&mut self, id: ChatId, favorite: bool) -> BackendResult<()> {
        if self.require_chat(id)?.favorite == favorite {
            return Ok(());
        }
        self.model.toggle_favorite(id);
        self.push_chat_upsert(id);
        Ok(())
    }

    fn messages(&self, chat_id: ChatId) -> BackendResult<Vec<Message>> {
        self.require_chat(chat_id)?;
        Ok(self.model.messages_for(chat_id).into_iter().cloned().collect())
    }

    fn send_message(&mut self, chat_id: ChatId, body: &str) -> BackendResult<MessageId> {
        self.require_chat(chat_id)?;
        if body.trim().is_empty() {
            return Err(BackendError::EmptyMessage);
        }
        let id = self
            .model
            .send_message_to(chat_id, body)
            .ok_or(BackendError::EmptyMessage)?;
        self.events.push(BackendEvent::MessageSent { chat_id, message_id: id });
        self.push_chat_upsert(chat_id);
        Ok(id)
    }

    fn delete_message(&mut self, id: MessageId) -> BackendResult<()> {
        let chat_id = self
            .model
            .chats()
            .iter()
            .find_map(|chat| {
                self.model
                    .messages_for(chat.id)
                    .iter()
                    .find(|message| message.id == id)
                    .map(|message| message.chat_id)
            })
            .ok_or(BackendError::UnknownMessage(id))?;
        self.model.delete_message(id);
        self.events.push(BackendEvent::MessageDeleted { chat_id, message_id: id });
        self.push_chat_upsert(chat_id);
        Ok(())
    }

    fn search_messages(&self, query: &str) -> Vec<SearchHit> {
        self.model
            .search_messages(query)
            .into_iter()
            .map(|message| SearchHit {
                chat_id: message.chat_id,
                chat_name: self
                    .model
                    .chat(message.chat_id)
                    .map_or_else(String::new, |chat| chat.name.clone()),
                message: message.clone(),
            })
            .collect()
    }

    fn statuses(&self) -> Vec<StatusUpdate> {
        self.model.statuses().into_iter().cloned().collect()
    }

    fn unseen_status_count(&self) -> usize {
        self.model.unseen_status_count()
    }

    fn mark_status_seen(&mut self, id: StatusId) -> BackendResult<()> {
        if !self.model.mark_status_seen(id) {
            return Err(BackendError::UnknownStatus(id));
        }
        self.events.push(BackendEvent::StatusSeen(id));
        Ok(())
    }

    fn channels(&self) -> Vec<Channel> {
        self.model.channels().to_vec()
    }

    fn channel_unread_count(&self) -> u32 {
        self.model.channel_unread_count()
    }

    fn mark_channel_read(&mut self, id: ChannelId) -> BackendResult<()> {
        if !self.model.mark_channel_read(id) {
            return Err(BackendError::UnknownChannel(id));
        }
        self.push_channel_update(id);
        Ok(())
    }

    fn set_channel_muted(&mut self, id: ChannelId, muted: bool) -> BackendResult<()> {
        let channel = self
            .model
            .channels()
            .iter()
            .find(|channel| channel.id == id)
            .ok_or(BackendError::UnknownChannel(id))?;
        if channel.muted == muted {
            return Ok(());
        }
        self.model.toggle_channel_muted(id);
        self.push_channel_update(id);
        Ok(())
    }

    fn communities(&self) -> Vec<Community> {
        self.model.communities().to_vec()
    }

    fn mark_community_read(&mut self, id: CommunityId) -> BackendResult<()> {
        if !self.model.mark_community_read(id) {
            return Err(BackendError::UnknownCommunity(id));
        }
        if let Some(community) =
            self.model.communities().iter().find(|community| community.id == id)
        {
            self.events.push(BackendEvent::CommunityUpdated(community.clone()));
        }
        Ok(())
    }

    fn calls(&self) -> Vec<Call> {
        self.model.calls().into_iter().cloned().collect()
    }

    fn missed_call_count(&self) -> usize {
        self.model.missed_call_count()
    }

    fn settings(&self) -> Settings {
        self.model.settings.clone()
    }

    fn update_settings(&mut self, settings: Settings) -> BackendResult<()> {
        if self.model.settings == settings {
            return Ok(());
        }
        self.model.settings = settings;
        self.events.push(BackendEvent::SettingsChanged(self.model.settings.clone()));
        Ok(())
    }

    fn drain_events(&mut self) -> Vec<BackendEvent> {
        std::mem::take(&mut self.events)
    }
}

impl DemoBackend {
    fn push_channel_update(&mut self, id: ChannelId) {
        if let Some(channel) = self.model.channels().iter().find(|channel| channel.id == id) {
            self.events.push(BackendEvent::ChannelUpdated(channel.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MessageStatus, Sender, Theme};

    fn chat_ids(chats: &[Chat]) -> Vec<u32> {
        chats.iter().map(|chat| chat.id.0).collect()
    }

    #[test]
    fn demo_backend_starts_connected_and_drain_clears() {
        let mut backend = DemoBackend::demo();
        assert_eq!(backend.drain_events(), vec![BackendEvent::Connected]);
        assert!(backend.drain_events().is_empty());
        assert_eq!(DemoBackend::default().model(), &DemoModel::demo());
    }

    #[test]
    fn chats_match_model_order_filter_and_search() {
        let backend = DemoBackend::demo();
        // Parity with DemoModel::visible_chats for the default view:
        // pinned first, then recent, archived hidden.
        let model_ids: Vec<u32> =
            backend.model().visible_chats().iter().map(|chat| chat.id.0).collect();
        assert_eq!(chat_ids(&backend.chats(ChatFilter::All, "")), model_ids);
        assert_eq!(chat_ids(&backend.chats(ChatFilter::All, "")), vec![1, 2, 3, 4, 5, 7]);
        assert_eq!(chat_ids(&backend.chats(ChatFilter::Archived, "")), vec![6]);
        assert_eq!(chat_ids(&backend.chats(ChatFilter::Groups, "")), vec![2, 5]);
        // Name search and message-body search, case-insensitive.
        assert_eq!(chat_ids(&backend.chats(ChatFilter::All, " ALYA ")), vec![1]);
        assert_eq!(chat_ids(&backend.chats(ChatFilter::All, "virtual list")), vec![2]);
        assert!(backend.chats(ChatFilter::All, "no such text").is_empty());
        // A read never disturbs the model's own filter or query.
        assert_eq!(backend.model().filter(), ChatFilter::All);
        assert_eq!(backend.model().search_query(), "");
    }

    #[test]
    fn chat_reads_and_badge_counts() {
        let backend = DemoBackend::demo();
        assert_eq!(backend.chat(ChatId(1)).unwrap().name, "Alya Prameswari");
        assert_eq!(backend.chat(ChatId(99)), Err(BackendError::UnknownChat(ChatId(99))));
        assert_eq!(backend.unread_badge_count(), 8);
        assert_eq!(backend.archived_count(), 1);
    }

    #[test]
    fn messages_are_oldest_first_and_unknown_chat_errors() {
        let backend = DemoBackend::demo();
        let messages = backend.messages(ChatId(1)).unwrap();
        assert_eq!(messages.len(), 5);
        assert!(messages.windows(2).all(|pair| pair[0].sent_at <= pair[1].sent_at));
        assert_eq!(
            backend.messages(ChatId(99)),
            Err(BackendError::UnknownChat(ChatId(99)))
        );
    }

    #[test]
    fn send_message_emits_events_and_unarchives() {
        let mut backend = DemoBackend::demo();
        backend.drain_events();
        let id = backend.send_message(ChatId(6), "  Back again.  ").unwrap();
        let events = backend.drain_events();
        assert_eq!(
            events[0],
            BackendEvent::MessageSent { chat_id: ChatId(6), message_id: id }
        );
        match &events[1] {
            BackendEvent::ChatUpserted(chat) => {
                assert_eq!(chat.id, ChatId(6));
                assert!(!chat.archived);
                assert_eq!(chat.unread_count, 0);
            }
            other => panic!("expected chat upsert, got {other:?}"),
        }
        let last = backend.messages(ChatId(6)).unwrap().pop().unwrap();
        assert_eq!(last.body, "Back again.");
        assert_eq!(last.sender, Sender::Me);
        assert_eq!(last.status, MessageStatus::Sent);
    }

    #[test]
    fn send_refusals_do_not_mutate_or_emit() {
        let mut backend = DemoBackend::demo();
        backend.drain_events();
        assert_eq!(backend.send_message(ChatId(1), "   "), Err(BackendError::EmptyMessage));
        assert_eq!(
            backend.send_message(ChatId(99), "hello"),
            Err(BackendError::UnknownChat(ChatId(99)))
        );
        assert!(backend.drain_events().is_empty());
        assert_eq!(backend.model(), &DemoModel::demo());
    }

    #[test]
    fn archive_mute_favorite_and_read_flags() {
        let mut backend = DemoBackend::demo();
        backend.drain_events();

        backend.set_archived(ChatId(3), true).unwrap();
        assert!(!chat_ids(&backend.chats(ChatFilter::All, "")).contains(&3));
        // Setting the same value again is a no-op, not an event.
        backend.set_archived(ChatId(3), true).unwrap();
        assert_eq!(backend.drain_events().len(), 1);
        backend.set_archived(ChatId(3), false).unwrap();

        backend.set_muted(ChatId(1), true).unwrap();
        assert_eq!(backend.unread_badge_count(), 6);
        backend.mark_read(ChatId(1)).unwrap();
        assert_eq!(backend.chat(ChatId(1)).unwrap().unread_count, 0);
        backend.mark_unread(ChatId(1)).unwrap();
        assert_eq!(backend.chat(ChatId(1)).unwrap().unread_count, 1);

        backend.set_favorite(ChatId(4), true).unwrap();
        assert!(chat_ids(&backend.chats(ChatFilter::Favorites, "")).contains(&4));

        assert_eq!(
            backend.set_muted(ChatId(99), true),
            Err(BackendError::UnknownChat(ChatId(99)))
        );
        assert_eq!(
            backend.mark_read(ChatId(99)),
            Err(BackendError::UnknownChat(ChatId(99)))
        );
    }

    #[test]
    fn pin_limit_is_a_typed_error() {
        let mut backend = DemoBackend::demo();
        backend.set_pinned(ChatId(3), true).unwrap(); // third pin
        assert_eq!(backend.set_pinned(ChatId(4), true), Err(BackendError::PinLimitReached));
        assert!(!backend.chat(ChatId(4)).unwrap().pinned);
        backend.set_pinned(ChatId(3), false).unwrap();
        backend.set_pinned(ChatId(4), true).unwrap();
        assert_eq!(chat_ids(&backend.chats(ChatFilter::All, ""))[..3], [1, 2, 4]);
    }

    #[test]
    fn delete_message_emits_and_unknown_errors() {
        let mut backend = DemoBackend::demo();
        backend.drain_events();
        backend.delete_message(MessageId(5)).unwrap();
        let events = backend.drain_events();
        assert_eq!(
            events[0],
            BackendEvent::MessageDeleted { chat_id: ChatId(1), message_id: MessageId(5) }
        );
        assert!(matches!(events[1], BackendEvent::ChatUpserted(_)));
        assert_eq!(backend.messages(ChatId(1)).unwrap().len(), 4);
        assert_eq!(
            backend.delete_message(MessageId(5)),
            Err(BackendError::UnknownMessage(MessageId(5)))
        );
    }

    #[test]
    fn search_hits_carry_chat_context() {
        let backend = DemoBackend::demo();
        let hits = backend.search_messages("studio");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].chat_id, ChatId(6));
        assert_eq!(hits[0].chat_name, "Dimas Saputra");
        assert!(backend.search_messages("  ").is_empty());
    }

    #[test]
    fn simulate_incoming_grows_unread_and_emits() {
        let mut backend = DemoBackend::demo();
        backend.drain_events();
        let id = backend.simulate_incoming(ChatId(3), "Bimo Aditama", "Ping.").unwrap();
        assert_eq!(backend.chat(ChatId(3)).unwrap().unread_count, 1);
        let events = backend.drain_events();
        match &events[0] {
            BackendEvent::MessageReceived(message) => {
                assert_eq!(message.id, id);
                assert_eq!(message.body, "Ping.");
            }
            other => panic!("expected message received, got {other:?}"),
        }
        assert!(matches!(events[1], BackendEvent::ChatUpserted(_)));
        assert_eq!(
            backend.simulate_incoming(ChatId(99), "Ghost", "Boo."),
            Err(BackendError::UnknownChat(ChatId(99)))
        );
        assert_eq!(
            backend.simulate_incoming(ChatId(3), "Bimo Aditama", " "),
            Err(BackendError::EmptyMessage)
        );
    }

    #[test]
    fn status_channels_communities_and_calls() {
        let mut backend = DemoBackend::demo();
        backend.drain_events();

        assert_eq!(backend.unseen_status_count(), 2);
        backend.mark_status_seen(StatusId(1)).unwrap();
        assert_eq!(backend.unseen_status_count(), 1);
        assert_eq!(backend.statuses()[0].id, StatusId(2));
        assert_eq!(
            backend.mark_status_seen(StatusId(99)),
            Err(BackendError::UnknownStatus(StatusId(99)))
        );

        assert_eq!(backend.channel_unread_count(), 2);
        backend.set_channel_muted(ChannelId(1), true).unwrap();
        assert_eq!(backend.channel_unread_count(), 0);
        backend.mark_channel_read(ChannelId(1)).unwrap();
        backend.set_channel_muted(ChannelId(1), false).unwrap();
        assert_eq!(backend.channel_unread_count(), 0);
        assert_eq!(
            backend.mark_channel_read(ChannelId(99)),
            Err(BackendError::UnknownChannel(ChannelId(99)))
        );

        assert_eq!(backend.communities()[0].unread_count, 4);
        backend.mark_community_read(CommunityId(1)).unwrap();
        assert_eq!(backend.communities()[0].unread_count, 0);
        assert_eq!(
            backend.mark_community_read(CommunityId(99)),
            Err(BackendError::UnknownCommunity(CommunityId(99)))
        );

        let calls = backend.calls();
        assert_eq!(calls.len(), 3);
        assert!(calls.windows(2).all(|pair| pair[0].started_at >= pair[1].started_at));
        assert_eq!(backend.missed_call_count(), 1);

        let events = backend.drain_events();
        assert!(events.contains(&BackendEvent::StatusSeen(StatusId(1))));
        assert!(events.iter().any(|e| matches!(e, BackendEvent::ChannelUpdated(_))));
        assert!(events.iter().any(|e| matches!(e, BackendEvent::CommunityUpdated(_))));
    }

    #[test]
    fn settings_round_trip_emits_only_on_change() {
        let mut backend = DemoBackend::demo();
        backend.drain_events();
        let mut settings = backend.settings();
        assert_eq!(settings.theme, Theme::Dark);
        backend.update_settings(settings.clone()).unwrap();
        assert!(backend.drain_events().is_empty());

        settings.theme = Theme::Light;
        settings.profile_name = "Rifan".to_owned();
        backend.update_settings(settings).unwrap();
        assert_eq!(backend.settings().theme, Theme::Light);
        match &backend.drain_events()[..] {
            [BackendEvent::SettingsChanged(changed)] => {
                assert_eq!(changed.profile_name, "Rifan");
            }
            other => panic!("expected one settings event, got {other:?}"),
        }
    }

    #[test]
    fn port_is_usable_as_a_trait_object() {
        let mut backend: Box<dyn BackendPort> = Box::new(DemoBackend::demo());
        assert_eq!(backend.chats(ChatFilter::All, "").len(), 6);
        assert!(backend.send_message(ChatId(1), "via the port").is_ok());
        assert!(!backend.drain_events().is_empty());
    }

    #[test]
    fn error_display_is_human_readable() {
        assert_eq!(BackendError::EmptyMessage.to_string(), "message body is empty");
        assert_eq!(
            BackendError::UnknownChat(ChatId(7)).to_string(),
            "unknown chat 7"
        );
        assert!(BackendError::PinLimitReached.to_string().contains('3'));
    }
}

//! Deterministic demo model for the GPUI spike.
//!
//! This module owns state and state transitions only. It has no GPUI,
//! backend, or persistence dependency, so every surface (chat list,
//! conversation, status, channels, communities, calls, settings) can be
//! sliced and tested against the same contract before real data is wired in.
//!
//! Time is modelled as whole minutes on a wall-clock grid: the demo
//! dataset counts from a fixed demo epoch, and the live adapter maps
//! wire timestamps onto the device's local wall clock, so clock and
//! day labels read local time. The demo clock only moves when a
//! message is sent or received, which keeps ordering, previews, and
//! tests fully deterministic.

use std::collections::BTreeMap;
use std::sync::Arc;

pub const MAX_PINNED_CHATS: usize = 3;
const MINUTES_PER_DAY: i64 = 24 * 60;
/// Day 3 of the demo epoch, 18:42.
const DEMO_NOW_MINUTES: i64 = 3 * MINUTES_PER_DAY + 18 * 60 + 42;

/// Demo-only profile photo (a generated 48x48 PNG, not a
/// real person's picture) so the demo dataset exercises
/// the same encoded-bytes photo path live `AvatarBytes`
/// answers take. Never used outside the demo dataset.
pub const DEMO_PHOTO_PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 48, 0, 0, 0, 48, 8, 6,
    0, 0, 0, 87, 2, 249, 135, 0, 0, 0, 136, 73, 68, 65, 84, 120, 156, 237, 215, 177, 17, 128, 32,
    20, 4, 81, 106, 160, 3, 59, 50, 38, 181, 49, 75, 49, 180, 28, 59, 144, 18, 16, 254, 141, 135,
    206, 6, 23, 10, 251, 50, 76, 185, 172, 247, 151, 151, 220, 1, 0, 220, 1, 0, 220, 1, 0, 220, 1,
    0, 220, 1, 0, 212, 7, 94, 231, 222, 220, 180, 128, 39, 241, 106, 132, 4, 208, 19, 174, 134, 0,
    136, 196, 43, 16, 33, 128, 34, 62, 138, 0, 0, 0, 0, 0, 0, 0, 134, 63, 86, 33, 34, 247, 243, 22,
    250, 5, 96, 4, 162, 186, 147, 63, 50, 247, 0, 184, 215, 5, 88, 142, 237, 181, 1, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 48, 63, 160, 2, 123, 2, 86, 19, 214, 225, 31, 188, 0, 0, 0, 0, 73, 69, 78, 68,
    174, 66, 96, 130,
];

// ---------------------------------------------------------------------------
// Identifiers
// ---------------------------------------------------------------------------

macro_rules! id_type {
    ($name:ident, $inner:ty) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub $inner);
    };
}

id_type!(ChatId, u32);
id_type!(MessageId, u64);
id_type!(StatusId, u32);
id_type!(ChannelId, u32);
id_type!(CommunityId, u32);
id_type!(CallId, u32);

// ---------------------------------------------------------------------------
// Chats and messages
// ---------------------------------------------------------------------------

/// Which kind of conversation a chat is, the wire
/// `LiveChatKind` vocabulary whole: a channel roster row
/// and a broadcast list are their own kinds, never
/// relabelled direct or group. (Core's `ChatKind` folds
/// broadcast into its direct shape; the port model keeps
/// the wire distinction so surfaces can slice the native
/// broadcast row instead of guessing from the address.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatKind {
    Direct,
    Group,
    /// A channel / newsletter (`@newsletter`).
    Channel,
    /// A broadcast list (`<id>@broadcast`, never the
    /// status address): one-to-many, sent by this
    /// account, its preview naming the author.
    Broadcast,
}

/// Encoded profile-photo bytes (JPEG as the server serves
/// them) shared by reference: snapshots clone chats every
/// frame, so the bytes ride behind an `Arc` and a clone is
/// a refcount, never a copy of the picture.
pub type PhotoBytes = Arc<[u8]>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chat {
    pub id: ChatId,
    pub name: String,
    pub kind: ChatKind,
    /// Presence line for direct chats, member summary for groups.
    pub subtitle: String,
    /// Last-message preview text as the roster row states
    /// it, the egui core `Chat.preview`: the row paints it
    /// when no cached message stands behind the chat yet,
    /// and the chat-list search matches it. Empty when the
    /// roster states none; a cached last message paints
    /// and matches through its own preview instead.
    pub preview: String,
    /// Who sent the preview message (groups), as the
    /// roster row states it, the egui core
    /// `Chat.preview_sender`: the row prefixes it on a
    /// group preview line and the chat-list search
    /// matches it. `None` for an own or unnamed preview.
    pub preview_sender: Option<String>,
    /// Someone is typing in this chat right now, from the
    /// live typing event. Its own fact, never folded into
    /// `subtitle`: the chat row and the conversation header
    /// paint the localized typing line over the preview and
    /// the presence line, and the presence survives under it.
    pub typing: bool,
    /// The contact's About (text status), when a backend
    /// answer carried one. `None` means unknown or unset:
    /// presence in `subtitle` is never relabelled as About.
    pub about: Option<String>,
    /// Avatar tint seed, the core model's `avatar_seed`
    /// space (0..251). The wire `LiveChat` carries no seed;
    /// the live adapter derives it from the JID exactly as
    /// the egui app does, and the demo data seeds by id.
    pub avatar_seed: u8,
    /// Encoded profile photo bytes (JPEG as served), when
    /// the backend delivered a picture. Shared, so snapshot
    /// clones never copy the bytes.
    pub photo: Option<PhotoBytes>,
    /// The Meta AI bot chat. Set from the chat address
    /// alone by the live adapter ([`is_meta_ai_jid`]: a
    /// `@bot` address or the classic assistant number, the
    /// egui `is_bot_chat` rule), never guessed from the
    /// display name: a contact merely named "Meta AI" on a
    /// phone-number address is not the bot. The demo
    /// dataset carries one labelled fixture with the flag
    /// set so the flower row and header paint through the
    /// same path a live bot chat takes.
    pub meta_ai: bool,
    /// The verified badge beside the name: the envelope's
    /// asserted top tier for a business identity, the
    /// channel record's server flag for a channel, and the
    /// bot flag for Meta AI, the egui `chat.verified`
    /// sources whole. A certified business name alone
    /// never sets it.
    pub verified: bool,
    pub unread_count: u32,
    /// Unread messages in the tail that mention the
    /// account, the core model's `mentions`: the row
    /// paints the native @ circle beside the count pill
    /// while this stands. Never past `unread_count`;
    /// [`Chat::set_unread_count`] keeps the cap, so a
    /// read clears the circle with the count.
    pub mention_count: u32,
    pub pinned: bool,
    pub archived: bool,
    pub muted: bool,
    pub favorite: bool,
    /// In the locked-chats folder: hidden from every
    /// ordinary list until the folder gate opens.
    pub locked: bool,
    /// Blocked on the account: the wire `Blocklist` seed and
    /// `BlockContact` writes own this, never shell-local state.
    pub blocked: bool,
    /// In the account's saved contacts: the identity book's
    /// saved-contacts report owns this, read under the chat's
    /// own address form or its canonical form, the egui
    /// safety-card read. A verified business name or a roster
    /// title never stands in for it. The demo dataset labels
    /// its named direct partners saved except the demo
    /// business chat, the fake backend's saved-set rule.
    pub saved: bool,
    /// The account's own self chat: a direct chat addressed
    /// to the account itself, under either address form
    /// (phone JID or LID, device part ignored), the egui
    /// `is_self_chat` address rule. Stamped by the live
    /// adapter from the own-profile read-back, never
    /// guessed from the display name: a contact saved
    /// under the account's own name never sets it, and
    /// before any read-back lands it stays false. The row
    /// paints the own name with the localized "(You)"
    /// suffix and the neutral own avatar form.
    pub own: bool,
    /// Disappearing-messages timer in seconds, 0 is off: the
    /// roster row's `ephemeral_secs`, moved by
    /// `SetDisappearingTimer` and its `DisappearingChanged`
    /// echo.
    pub disappearing_secs: u32,
    /// Minutes since the demo epoch; drives list ordering.
    pub last_activity: i64,
}

impl Chat {
    fn new(id: u32, name: &str, kind: ChatKind, subtitle: &str, last_activity: i64) -> Self {
        Self {
            id: ChatId(id),
            name: name.to_owned(),
            kind,
            subtitle: subtitle.to_owned(),
            preview: String::new(),
            preview_sender: None,
            typing: false,
            about: None,
            avatar_seed: ((id.wrapping_mul(53)) % 251) as u8,
            photo: None,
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
            saved: false,
            own: false,
            disappearing_secs: 0,
            last_activity,
        }
    }

    /// Sets the unread count and caps the mention
    /// count at it: the mention circle counts a share
    /// of the unread tail, so an adopted smaller tail
    /// (a read on another device) cannot leave the
    /// circle counting messages no longer unread, the
    /// egui read-change rule.
    pub fn set_unread_count(&mut self, unread: u32) {
        self.unread_count = unread;
        self.mention_count = self.mention_count.min(unread);
    }

    #[must_use]
    pub fn is_group(&self) -> bool {
        self.kind == ChatKind::Group
    }

    #[must_use]
    pub fn is_channel(&self) -> bool {
        self.kind == ChatKind::Channel
    }

    #[must_use]
    pub fn is_broadcast(&self) -> bool {
        self.kind == ChatKind::Broadcast
    }
}

/// The assistant's legacy phone-number address, the egui
/// `META_AI_CLASSIC_JID`: a Meta AI conversation created
/// before the bot JID migration lives under it, and native
/// clients treat the number and the bot address as the
/// same contact.
pub const META_AI_CLASSIC_JID: &str = "13135550002@s.whatsapp.net";

/// Whether a chat address is the Meta AI bot: a bot-server
/// (`@bot`) address or the classic assistant address. The
/// flag comes from the address alone, the egui
/// `is_bot_chat` rule: the backend only ever surfaces bots
/// the server's directory offers this account, so a `@bot`
/// chat in the roster is the assistant, never a lookalike
/// contact merely named "Meta AI".
#[must_use]
pub fn is_meta_ai_jid(jid: &str) -> bool {
    jid.ends_with("@bot") || jid == META_AI_CLASSIC_JID
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sender {
    Me,
    Other(String),
}

/// Delivery rung of an outgoing message, core
/// `Delivery` whole. `Sending` is the pending echo
/// before the server confirms: surfaces paint the
/// native clock there, never a sent tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageStatus {
    Sending,
    Sent,
    Delivered,
    Read,
    Failed,
}

/// One receipt event against an outgoing message, the
/// wire `ReceiptKind` whole: the Message info panel's
/// per-person sections derive from these, never from the
/// aggregate [`MessageStatus`] alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiptKind {
    /// Server accepted the message (single tick).
    Sent,
    /// Delivered to the recipient's device.
    Delivered,
    /// Read by the recipient.
    Read,
    /// Voice or video message played.
    Played,
    /// Read by the account holder on another device.
    ReadSelf,
    /// Played by the account holder on another device.
    PlayedSelf,
}

/// One entry of a message's receipt history as the port
/// answers it: the kind, when it landed on the model's
/// wall-minute grid (the `sent_at` unit), and the actor's
/// display label when the receipt named one. The live
/// adapter resolves the wire actor address to a label at
/// this boundary, never a raw JID; `None` is an actor-less
/// receipt, which only a direct chat may name after its
/// one other person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageReceipt {
    pub kind: ReceiptKind,
    pub at_minutes: i64,
    pub actor: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageKind {
    Text,
    Image,
    /// A video clip (or a GIF, `gif_playback` on the
    /// message): the poster frame rides `media_bytes`,
    /// the moving picture stands in `video_source` once
    /// its fetch lands.
    Video,
    Voice,
    Document,
    Location,
    /// A shared contact card; the standing rides
    /// [`Message::contact`].
    Contact,
    /// A poll; the standing rides [`Message::poll`].
    Poll,
    /// An event invitation; the standing rides
    /// [`Message::event`].
    Event,
    /// An order placed with a business; the standing
    /// rides [`Message::order`], the core `Order` kind
    /// whole. The card opens the order details, the
    /// egui order bubble.
    Order,
    /// A message whose content this client cannot
    /// render (a live location share above all): one
    /// quiet centered system line carrying the
    /// not-supported notice, never a participant
    /// bubble, the core `Unsupported` kind whole. The
    /// body holds the payload kind's label for
    /// previews, search and export.
    Unsupported,
    /// An official notice the service placed in the
    /// conversation; which one rides [`Message::notice`]
    /// and the body carries its own text. Never a
    /// participant bubble, the core `Notice` kind whole.
    Notice,
}

/// Which official notice a [`MessageKind::Notice`]
/// message carries: the card tone and icon follow the
/// kind, the core `NoticeKind` set whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    /// The end-to-end encryption notice: the
    /// yellow-toned card with the padlock.
    Encryption,
    /// The business-platform disclosure: the
    /// mint-toned card.
    Business,
    /// The Meta AI disclosure: the neutral system
    /// card with the AI glyph.
    MetaAi,
    /// The one-time passcode notice: an
    /// incoming-shaped bubble with the key glyph and
    /// italic text, not a centred card.
    OneTimeCode,
}

/// A link preview the sender's client attached to a
/// text message, the wire `LivePreview` whole: the
/// card paints above the body and a tap opens `url`
/// through the external allowlist. The thumbnail is
/// the picture the sender embedded; this client
/// never fetches one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkPreview {
    /// Page title.
    pub title: String,
    /// Page description (may be empty).
    pub description: String,
    /// The URL the preview describes.
    pub url: String,
    /// The embedded preview picture bytes, when the
    /// wire carried any.
    pub thumbnail: Option<PhotoBytes>,
}

/// One person's answer to an event invitation, core
/// `EventRsvp` whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventRsvp {
    Going,
    Maybe,
    NotGoing,
}

/// A poll message's standing, the wire
/// `LiveMessageKind::Poll` whole plus the voter rows the
/// View votes expansion paints. `voters` is every other
/// voter's latest ballot as a display label with their
/// picks, in first-seen order; my own ballot lives in
/// `my_votes` alone, the egui split, and the surface
/// builds my row from it. Labels are resolved where the
/// ballot lands (the adapter's person label, the demo
/// fixture's name), never a raw address.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PollMessage {
    pub question: String,
    /// (label, votes) pairs, in poll order.
    pub options: Vec<(String, u32)>,
    /// Whether several options may be selected.
    pub multiple: bool,
    /// Indices I voted for.
    pub my_votes: Vec<usize>,
    /// Quiz: the correct option index, when known.
    pub correct: Option<usize>,
    /// Other voters' latest ballots, display label and
    /// picks; empty when no ballot was exposed, in which
    /// case the expanded View votes area invents no rows.
    pub voters: Vec<(String, Vec<usize>)>,
}

impl PollMessage {
    /// Total votes across options, widened: the backend
    /// clamps each option count to `u32::MAX` on its
    /// own, so a plain u32 sum could overflow.
    #[must_use]
    pub fn total_votes(&self) -> u64 {
        self.options.iter().map(|(_, votes)| u64::from(*votes)).sum()
    }

    /// Whether a quiz's correct answer is revealed to
    /// this viewer: the creator always sees it, everyone
    /// else only after voting, the egui `quiz_reveal`.
    #[must_use]
    pub fn quiz_revealed(&self, mine: bool) -> bool {
        self.correct.is_some() && (mine || !self.my_votes.is_empty())
    }
}

/// A shared contact card's standing, the wire
/// `LiveMessageKind::Contact` whole: the display name
/// the card paints (also the message body, for
/// previews, quotes and search) and the phone label
/// under it, which the card's Message and Add rows
/// act on. The core `Contact { name, phone }` kind
/// whole.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContactMessage {
    pub name: String,
    pub phone: String,
}

/// An event message's standing, the wire
/// `LiveMessageKind::Event` whole. Start and end ride
/// twice: the unix instants the wire stated (0 end when
/// the event has none, 0 start when the payload stated
/// none) and the same instants on the model's wall-clock
/// minute grid, which the card's when line, calendar
/// tile and edit form read. Keeping the unix pair lets
/// an untouched edit dispatch the exact instant back,
/// the egui fold-hour rule.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EventMessage {
    pub name: String,
    pub description: String,
    /// Start, unix seconds (0 when none was stated).
    pub start_time: i64,
    /// End, unix seconds (0 when the event has no end).
    pub end_time: i64,
    /// Start on the wall-minute grid.
    pub start_wall_minutes: i64,
    /// End on the wall-minute grid; meaningful only
    /// while `end_time` stands.
    pub end_wall_minutes: i64,
    /// Place label the payload states (may be empty).
    pub location: String,
    /// Join/call link (may be empty).
    pub join_link: String,
    /// The event is a scheduled call.
    pub scheduled_call: bool,
    /// Extra guests are allowed.
    pub extra_guests: bool,
    /// The organizer cancelled the event.
    pub canceled: bool,
    /// My current response, when I have answered.
    pub my_rsvp: Option<EventRsvp>,
    /// Extra guests I am bringing, the stepper's count.
    pub my_guests: i32,
    /// Responses counted Going.
    pub going: u32,
    /// Responses counted Maybe.
    pub maybe: u32,
    /// Responses counted Not going.
    pub not_going: u32,
}

impl EventMessage {
    /// Whether the card shows the guest stepper: the
    /// event allows extra guests, I am going, and it is
    /// not canceled, the egui `event_show_guests`.
    #[must_use]
    pub fn shows_guests(&self) -> bool {
        self.extra_guests && self.my_rsvp == Some(EventRsvp::Going) && !self.canceled
    }
}

/// An order message's standing, the wire
/// `LiveMessageKind::Order` whole minus its token: the
/// token is the details fetch's capability and stays in
/// the live adapter's orders table, never on the model
/// surfaces paint. The body carries the order summary
/// text the payload stated, for previews and search.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OrderMessage {
    /// Order id from the payload.
    pub order_id: String,
    /// Number of items the payload states.
    pub item_count: u32,
    /// Total in thousandths of the currency unit.
    pub total_amount_1000: i64,
    /// ISO 4217 currency code of the total.
    pub currency: String,
    /// Order status, wire spelling; empty when unstated.
    pub status: String,
}

/// One resolved mention standing in a display body: the
/// exact text and the byte range it occupies there. The
/// range is what makes the paint occurrence-aware: only
/// that occurrence paints, never a typed lookalike.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MentionSpan {
    pub text: String,
    pub range: std::ops::Range<usize>,
}

impl MentionSpan {
    pub fn new(text: String, range: std::ops::Range<usize>) -> Self {
        Self { text, range }
    }

    /// The same span after `offset` bytes of label were
    /// prefixed to the body it stands in.
    #[must_use]
    pub fn shifted(&self, offset: usize) -> Self {
        Self { text: self.text.clone(), range: self.range.start + offset..self.range.end + offset }
    }
}

/// The forwarding score at which WhatsApp labels a
/// message forwarded many times, the backend
/// `FORWARDED_MANY_TIMES_THRESHOLD` whole.
pub const FORWARDED_MANY_TIMES_THRESHOLD: u32 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub id: MessageId,
    pub chat_id: ChatId,
    pub sender: Sender,
    pub kind: MessageKind,
    pub body: String,
    /// The body as WhatsApp paints it when the wire's
    /// mentioned JIDs resolve to display names: `@628...`
    /// in `body` reads `@Alex Example` here, and
    /// `mention_spans` carries the exact substituted texts.
    /// `None` when the message mentions nobody, so surfaces
    /// paint `body` itself. Copy and search keep reading
    /// the raw `body`.
    pub display_body: Option<String>,
    /// The resolved mentions standing in `display_body`,
    /// each at its exact byte range. Only those occurrences
    /// paint as mentions; a bare `@word` or a typed
    /// lookalike is plain ink.
    pub mention_spans: Vec<MentionSpan>,
    /// A document message's file name, apart from its
    /// caption in `body`, so the tile paints the name and
    /// the caption paints rich under it. `None` for every
    /// other kind and for a document the wire did not name.
    pub document_name: Option<String>,
    /// A document message's announced size in bytes,
    /// the wire media size; 0 when the wire stated
    /// none or the kind is not a document. The card's
    /// sub-line states it honestly instead of the
    /// kind label alone, the egui document card.
    pub document_size_bytes: u64,
    /// A document message's page count when the
    /// sender's client stated one (the wire
    /// `document_page_count`); `None` states no
    /// count rather than an invented one.
    pub document_page_count: Option<u32>,
    pub sent_at: i64,
    /// Only meaningful for outgoing messages; incoming ones stay `Read`
    /// once seen and `Delivered` before that.
    pub status: MessageStatus,
    pub starred: bool,
    /// Pinned in the chat by someone, the wire
    /// `LiveMessage.pinned` / core `Message.pinned`.
    pub pinned: bool,
    /// The message arrived as a forward, the wire
    /// `LiveMessage.forwarded` / core `Message.forwarded`:
    /// the bubble head carries the forwarded line.
    pub forwarded: bool,
    /// How many chats the message was forwarded through
    /// before it arrived, the wire `forwarding_score`.
    /// At [`FORWARDED_MANY_TIMES_THRESHOLD`] and above
    /// the head line reads forwarded many times, the
    /// backend threshold whole. `0` for a message that
    /// is not a forward.
    pub forwarding_score: u32,
    /// Deleted for everyone: the tombstone stands, the
    /// body and media are gone, the core `deleted` flag.
    pub deleted: bool,
    pub reply_to: Option<MessageId>,
    /// Quoted sender display name as the wire stated it
    /// (`quoted_sender`); `None` when the quote names
    /// nobody or there is no quote. Surfaces resolve the
    /// loaded original first and fall back to this pair,
    /// so a quote whose original left the window still
    /// paints its real excerpt instead of a placeholder.
    pub quoted_sender: Option<String>,
    /// Quoted excerpt as the wire stated it
    /// (`quoted_body`), filtered at the backend boundary:
    /// a view-once or revoke payload in the quoted slot
    /// carries no excerpt here, and the live adapter
    /// drops the excerpt when the loaded original stands
    /// deleted or view-once. A quote whose original was
    /// deleted elsewhere and never loaded here can still
    /// state its old excerpt, the egui fallback rule.
    pub quoted_body: Option<String>,
    /// (emoji, count) reaction summary, core
    /// `Message.reactions` whole: every actor's standing
    /// reaction counts here, not only mine.
    pub reactions: Vec<(String, u32)>,
    /// My own standing reaction, when I reacted.
    pub my_reaction: Option<String>,
    /// Encoded media preview bytes the message itself
    /// carries: the wire thumbnail for an image (photo,
    /// video poster frame, or sticker still), document,
    /// or location map snapshot, upgraded in place to the
    /// fetched full photo pixels when that fetch lands.
    /// Shared behind an `Arc`, so snapshot clones are a
    /// refcount, never a copy of the picture. `None` for
    /// text and voice, for media whose payload carried no
    /// thumbnail, and always for view-once media, whose
    /// bytes are never stored on this model.
    pub media_bytes: Option<PhotoBytes>,
    /// View-once media. Its bytes are never stored,
    /// fetched, or painted from this model; surfaces show
    /// the labelled tile only.
    pub view_once: bool,
    /// The opened receipt for a view-once message has
    /// landed: the wire `played` or `played-self` receipt
    /// naming it, which is how the phone reports a
    /// view-once view to the sender and to the account's
    /// own linked devices. Only meaningful with
    /// `view_once`; the sealed row paints the faint
    /// opened receipt instead of the phone sentence, and
    /// no bytes ever stand behind either state.
    pub view_once_opened: bool,
    /// The sender edited this message; the bubble meta
    /// carries the native edited mark beside the time.
    pub edited: bool,
    /// Voice-note length in whole seconds; 0 when the
    /// wire stated none. Only meaningful for
    /// [`MessageKind::Voice`].
    pub voice_secs: u32,
    /// Voice-note waveform preview bytes as the wire
    /// carried them (one level per bar), or the levels a
    /// local recording measured. `None` paints flat bars;
    /// a waveform is never invented for a note that
    /// carried none.
    pub voice_waveform: Option<Arc<[u8]>>,
    /// An incoming voice note already played in this
    /// client: the unplayed dot leaves and the waveform
    /// fills, the egui played record.
    pub voice_played: bool,
    /// Video length in whole seconds; 0 when the wire
    /// stated none. Only meaningful for
    /// [`MessageKind::Video`].
    pub video_secs: u32,
    /// The sender marked the clip as a GIF: it loops
    /// and wears the GIF badge, the wire `gifPlayback`.
    pub gif_playback: bool,
    /// Where the video's moving picture stands once its
    /// fetch lands; `None` while the poster is all the
    /// tile holds. Always `None` for view-once video,
    /// whose bytes a linked device is never served.
    pub video_source: Option<FetchedVideoSource>,
    /// Where the video fetch stands, for the viewer's
    /// loading and retry states.
    pub video_fetch: StatusMediaFetch,
    /// The poll standing; `Some` exactly for
    /// [`MessageKind::Poll`], whose body carries the
    /// question for previews, quotes and search.
    pub poll: Option<PollMessage>,
    /// The contact standing; `Some` exactly for
    /// [`MessageKind::Contact`], whose body carries
    /// the name for previews, quotes and search.
    pub contact: Option<ContactMessage>,
    /// The event standing; `Some` exactly for
    /// [`MessageKind::Event`], whose body carries the
    /// name for previews, quotes and search.
    pub event: Option<EventMessage>,
    /// The order standing; `Some` exactly for
    /// [`MessageKind::Order`].
    pub order: Option<OrderMessage>,
    /// The link preview the sender attached, when
    /// the wire carried one; `None` paints the body
    /// alone and nothing is fetched to fill it.
    pub link_preview: Option<LinkPreview>,
    /// Which official notice this is; `Some` exactly
    /// for [`MessageKind::Notice`].
    pub notice: Option<NoticeKind>,
}

impl Message {
    pub(crate) fn outgoing(id: u64, chat_id: u32, body: &str, sent_at: i64) -> Self {
        Self {
            id: MessageId(id),
            chat_id: ChatId(chat_id),
            sender: Sender::Me,
            kind: MessageKind::Text,
            body: body.to_owned(),
            display_body: None,
            mention_spans: Vec::new(),
            document_name: None,
            document_size_bytes: 0,
            document_page_count: None,
            sent_at,
            status: MessageStatus::Read,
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
            video_fetch: StatusMediaFetch::Ready,
            poll: None,
            contact: None,
            event: None,
            order: None,
            link_preview: None,
            notice: None,
        }
    }

    fn incoming(id: u64, chat_id: u32, sender: &str, body: &str, sent_at: i64) -> Self {
        Self {
            sender: Sender::Other(sender.to_owned()),
            status: MessageStatus::Delivered,
            ..Self::outgoing(id, chat_id, body, sent_at)
        }
    }

    #[must_use]
    pub fn is_outgoing(&self) -> bool {
        self.sender == Sender::Me
    }

    /// The forwarded line the bubble head carries, and
    /// whether it is the many-times variant: driven by
    /// the message's own forward metadata, the plain
    /// label for a forwarded message and the many-times
    /// label once the forwarding score reaches the
    /// threshold, the egui `forwarded_label`. `None`
    /// when the message was not forwarded.
    #[must_use]
    pub fn forwarded_label(&self, locale: crate::i18n::Locale) -> Option<(&'static str, bool)> {
        if !self.forwarded {
            return None;
        }
        if self.forwarding_score >= FORWARDED_MANY_TIMES_THRESHOLD {
            Some((crate::i18n::t("message.forwarded_many", locale), true))
        } else {
            Some((crate::i18n::t("message.forwarded", locale), false))
        }
    }

    /// The text surfaces paint: the mention-resolved
    /// display body when one stands, else the raw body.
    #[must_use]
    pub fn display_text(&self) -> &str {
        self.display_body.as_deref().unwrap_or(&self.body)
    }

    /// The media bytes a surface may paint for this
    /// message, or `None` when it must stand on its
    /// labelled tile. View-once media never paints from
    /// the model, even if bytes were attached by mistake:
    /// this is the one gate every tile reads through.
    #[must_use]
    pub fn paintable_media_bytes(&self) -> Option<&PhotoBytes> {
        if self.view_once {
            None
        } else {
            self.media_bytes.as_ref()
        }
    }

    /// One-line preview used by the chat list, with a media label when the
    /// body alone would not describe the message. Kind labels read in
    /// `locale`; surfaces with a locale call this, internal excerpts
    /// keep the source-locale [`Message::preview`].
    #[must_use]
    pub fn preview_in(&self, locale: crate::i18n::Locale) -> String {
        let label = |key: &'static str| -> &'static str { crate::i18n::t(key, locale) };
        if self.deleted {
            return label("message.deleted").to_owned();
        }
        if self.view_once {
            // Sealed media previews by kind alone: the
            // caption is sealed content and never rides a
            // chat-list row, a quote or a search snippet.
            return match self.kind {
                MessageKind::Image => label("message.photo").to_owned(),
                MessageKind::Video => label("message.video").to_owned(),
                MessageKind::Voice => label("voice.record_label").to_owned(),
                MessageKind::Document => label("message.document").to_owned(),
                MessageKind::Text
                | MessageKind::Location
                | MessageKind::Contact
                | MessageKind::Unsupported
                | MessageKind::Poll
                | MessageKind::Event
                | MessageKind::Order
                | MessageKind::Notice => label("view_once.label").to_owned(),
            };
        }
        // Previews read the painted text: mention display
        // names in place of wire numbers, rich markers
        // dropped the way WhatsApp drops them in a snippet.
        let painted = crate::rich_text::plain_text(self.display_text(), &self.mention_spans);
        match self.kind {
            MessageKind::Text => painted,
            MessageKind::Image => labelled(label("message.photo"), &painted),
            MessageKind::Video => labelled(label("message.video"), &painted),
            MessageKind::Voice => {
                if self.voice_secs > 0 {
                    labelled(label("voice.record_label"), &voice_duration_label(self.voice_secs))
                } else {
                    labelled(label("voice.record_label"), &painted)
                }
            }
            MessageKind::Document => labelled(
                label("message.document"),
                if painted.is_empty() {
                    self.document_name.as_deref().unwrap_or("")
                } else {
                    &painted
                },
            ),
            MessageKind::Location => labelled(label("attach.location"), &painted),
            // The body carries the question and the name,
            // the egui preview for both kinds.
            MessageKind::Contact
            | MessageKind::Unsupported
            | MessageKind::Poll
            | MessageKind::Event
            | MessageKind::Order
            | MessageKind::Notice => painted,
        }
    }

    /// [`Message::preview_in`] in the source locale, for
    /// internal excerpts that never paint as UI text.
    #[must_use]
    pub fn preview(&self) -> String {
        self.preview_in(crate::i18n::Locale::En)
    }
}

/// A voice note's length the way the bubble states it:
/// minutes, then two-digit seconds.
#[must_use]
pub fn voice_duration_label(secs: u32) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// How long a pin lasts, the wire `PinDuration` set the
/// native pin sheet offers, in sheet order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinDuration {
    Hours24,
    Days7,
    Days30,
}

/// The six quick reactions at the message menu's top, the
/// native strip set the egui `QUICK_REACTIONS` carries.
pub const QUICK_REACTIONS: [&str; 6] =
    ["\u{1f44d}", "\u{2764}\u{fe0f}", "\u{1f602}", "\u{1f62e}", "\u{1f622}", "\u{1f64f}"];

fn adjust_tally(out: &mut Vec<(String, u32)>, emoji: &str, delta: i64) {
    if let Some(entry) = out.iter_mut().find(|(e, _)| e == emoji) {
        entry.1 = (i64::from(entry.1) + delta).clamp(0, i64::from(u32::MAX)) as u32;
    } else if delta > 0 {
        out.push((emoji.to_owned(), delta as u32));
    }
    out.retain(|(_, n)| *n > 0);
}

/// My tap on a reaction against the standing tally, the
/// core `rich::apply_my_reaction` rule: tapping my
/// standing emoji clears it, tapping another moves my
/// count. Returns the new tally and my new standing.
#[must_use]
pub fn apply_my_reaction(
    reactions: &[(String, u32)],
    current_mine: Option<&str>,
    tapped: &str,
) -> (Vec<(String, u32)>, Option<String>) {
    let mut out: Vec<(String, u32)> = reactions.to_vec();
    if current_mine == Some(tapped) {
        adjust_tally(&mut out, tapped, -1);
        return (out, None);
    }
    if let Some(old) = current_mine {
        adjust_tally(&mut out, old, -1);
    }
    adjust_tally(&mut out, tapped, 1);
    (out, Some(tapped.to_owned()))
}

/// One other actor's reaction change against the tally:
/// their previous standing (when this session knows it)
/// leaves, the new one (empty clears) joins. An actor
/// whose previous standing is unknown only adds, which
/// is the history-snapshot boundary the egui accounting
/// shares: the snapshot tally already counts them, so a
/// first-seen change from a known tally can over-count
/// until the next upsert re-states it.
#[must_use]
pub fn apply_actor_reaction(
    reactions: &[(String, u32)],
    previous: Option<&str>,
    next: &str,
) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = reactions.to_vec();
    if previous == Some(next) {
        return out;
    }
    if let Some(old) = previous {
        adjust_tally(&mut out, old, -1);
    }
    if !next.is_empty() {
        adjust_tally(&mut out, next, 1);
    }
    out
}

fn labelled(label: &str, body: &str) -> String {
    if body.is_empty() {
        label.to_owned()
    } else {
        format!("{label}: {body}")
    }
}

/// Chat list filter chips, mirroring the native set plus the archive view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChatFilter {
    #[default]
    All,
    Unread,
    Favorites,
    Groups,
    Archived,
}

impl ChatFilter {
    #[must_use]
    pub fn matches(self, chat: &Chat) -> bool {
        // Locked chats stand in no ordinary list, the
        // egui folder rule; the folder itself lists them
        // through its own gate, never a filter chip.
        if chat.locked {
            return false;
        }
        // Channels live in the Channels list, not in the
        // chat lists, the egui filter rule: a channel
        // passes only the Archived destination, where an
        // archived channel lands in its state folder.
        if chat.is_channel() {
            return self == Self::Archived && chat.archived;
        }
        match self {
            Self::All => !chat.archived,
            Self::Unread => !chat.archived && chat.unread_count > 0,
            Self::Favorites => !chat.archived && chat.favorite,
            Self::Groups => !chat.archived && chat.is_group(),
            Self::Archived => chat.archived,
        }
    }

    /// Whether a chat stands in this filter's list under
    /// a chat-list search: [`ChatFilter::matches`], plus
    /// the WA Web rule the egui `filter_chats` carries. A
    /// typed query on the plain (All) list also matches
    /// an archived chat, because the Archived panel
    /// carries no search control and the plain search is
    /// the one path that finds an archived chat by
    /// title; the unsearched list still hides it and a
    /// kind-filtered search still does. Locked chats
    /// and channels never surface here: locked chats
    /// live behind the lock code, and channels live
    /// under their own preset.
    #[must_use]
    pub(crate) fn matches_search(self, chat: &Chat, searching: bool) -> bool {
        self.matches(chat)
            || (self == Self::All
                && searching
                && chat.archived
                && !chat.locked
                && !chat.is_channel())
    }
}

/// The words of one chat-list search query, lowercased:
/// the egui `filter_chats` token rule, a multi-word
/// query matching word by word in any order, each word
/// against any searchable field, so "johnson mike" and
/// a name plus a word from the preview both find the
/// chat the way the native search does.
#[must_use]
pub(crate) fn search_tokens(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

/// Whether every search token stands in at least one
/// of `fields`, case-insensitively: the token half of
/// the egui `filter_chats` rule over the fields a
/// caller can state honestly (title, preview, preview
/// sender, message bodies). An empty token set matches
/// everything, the resting list.
#[must_use]
pub(crate) fn tokens_match_fields(tokens: &[String], fields: &[String]) -> bool {
    let folded: Vec<String> = fields.iter().map(|field| field.to_lowercase()).collect();
    tokens.iter().all(|token| folded.iter().any(|field| field.contains(token.as_str())))
}

// ---------------------------------------------------------------------------
// Status, channels, communities, calls
// ---------------------------------------------------------------------------

/// What one status update carries, the wire
/// `LiveStatus.kind` facts the status surfaces paint:
/// text on its picked background, photo and video with
/// their caption in [`StatusUpdate::caption`], voice by
/// length, anything else by its typed label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusKind {
    Text {
        /// The stage background the author picked, as an
        /// ARGB word; `None` rests on the accent.
        background_argb: Option<u32>,
        /// Protocol font value; the wire status carries
        /// none back, so a received text status rests at
        /// the default font and only a post made here
        /// states its pick.
        font: u8,
    },
    Photo,
    Video {
        /// Recorded length in seconds; 0 unknown.
        seconds: u32,
    },
    Voice {
        /// Recorded length in seconds; 0 unknown.
        seconds: u32,
    },
    /// A payload the viewer cannot present, by the typed
    /// label the backend recorded.
    Other(String),
}

impl Default for StatusKind {
    fn default() -> Self {
        Self::Text { background_argb: None, font: 0 }
    }
}

/// Where one status update's media bytes stand, so the
/// viewer paints loading, the picture, or the failure
/// with its retry, never a fabricated image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusMediaFetch {
    /// Bytes are here, or the kind carries none.
    #[default]
    Ready,
    /// No bytes yet and no fetch asked: a shown item
    /// asks once.
    Idle,
    /// The fetch is in flight.
    Loading,
    /// The fetch failed; only the retry gesture re-asks.
    Failed,
}

/// Who can see my status: the four native audiences, in
/// the account record's own spellings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum StatusAudienceMode {
    /// Every saved contact.
    #[default]
    Contacts,
    /// My contacts except the list.
    Except,
    /// Only the list.
    ShareWith,
    /// Close friends: the list, its own native row.
    CloseFriends,
}

impl StatusAudienceMode {
    /// The account record's spelling (`SetStatusPrivacy`).
    #[must_use]
    pub const fn wire(self) -> &'static str {
        match self {
            Self::Contacts => "contacts",
            Self::Except => "except",
            Self::ShareWith => "share_with",
            Self::CloseFriends => "close_friends",
        }
    }

    /// Parses the record's spelling; unknown rests at
    /// contacts, the protocol default.
    #[must_use]
    pub fn from_wire(value: &str) -> Self {
        match value {
            "except" => Self::Except,
            "share_with" => Self::ShareWith,
            "close_friends" => Self::CloseFriends,
            _ => Self::Contacts,
        }
    }

    /// The per-post privacy spelling the library takes.
    /// It has no close-friends value: the allow list is
    /// its faithful form, because the recipient list
    /// already names exactly the close friends.
    #[must_use]
    pub const fn post_privacy(self) -> &'static str {
        match self {
            Self::Contacts => "contacts",
            Self::Except => "denylist",
            Self::ShareWith | Self::CloseFriends => "allowlist",
        }
    }
}

/// The account's status-privacy record: audience, its
/// list of contact addresses, and the cross-post flags.
/// The same record the phone edits; a post's recipient
/// list is computed from it at post time.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StatusAudience {
    pub mode: StatusAudienceMode,
    /// The list audience's contact addresses.
    pub list: Vec<String>,
    /// Also share to Facebook.
    pub share_facebook: bool,
    /// Also share to Instagram.
    pub share_instagram: bool,
}

impl StatusAudience {
    /// The recipient list this audience computes from the
    /// account's status contacts: contacts takes everyone,
    /// except takes everyone minus the list, share-with
    /// and close friends take exactly the list in its own
    /// order with duplicates dropped. The egui
    /// `status_audience` rule whole.
    #[must_use]
    pub fn recipients(&self, contacts: &[String]) -> Vec<String> {
        match self.mode {
            StatusAudienceMode::Except => {
                contacts.iter().filter(|id| !self.list.contains(id)).cloned().collect()
            }
            StatusAudienceMode::ShareWith | StatusAudienceMode::CloseFriends => {
                let mut out: Vec<String> = Vec::new();
                for id in &self.list {
                    if !out.contains(id) {
                        out.push(id.clone());
                    }
                }
                out
            }
            StatusAudienceMode::Contacts => contacts.to_vec(),
        }
    }
}

/// One viewer of one of my own status updates, from the
/// read receipt the broadcast carried: the viewer's
/// address identity (the wire JID live, the demo roster
/// name in demo) and when they viewed it, in the model's
/// minute clock like [`StatusUpdate::posted_at`]. The
/// surface resolves the display name; the raw address
/// never paints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusViewer {
    pub address: String,
    pub viewed_at: i64,
}

/// Where a video's moving picture stands once its fetch
/// lands: the cache file a regular video streams to, or
/// memory for bytes that never touch disk. The shell
/// hands it to the shared video player as-is. A status
/// update and a conversation message carry the same
/// shape, so they share the type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchedVideoSource {
    /// A fetched cache file.
    File(std::path::PathBuf),
    /// Bytes held in memory.
    Bytes(PhotoBytes),
}

/// The status surface's name for [`FetchedVideoSource`].
pub type StatusVideoSource = FetchedVideoSource;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusUpdate {
    pub id: StatusId,
    pub author: String,
    /// The author's address identity: the wire JID live,
    /// the demo roster name in demo. Grouping, muting and
    /// the audience list key on it, never the display
    /// name alone.
    pub author_address: String,
    /// What the update carries.
    pub kind: StatusKind,
    /// The text body, or a media caption; empty when the
    /// post carries no words.
    pub caption: String,
    /// Fetched media bytes (a photo's pixels, an own
    /// post's local copy), shared like message media.
    pub media_bytes: Option<PhotoBytes>,
    /// The embedded preview (a photo at preview fidelity,
    /// a video's poster frame), painted until the full
    /// bytes land.
    pub thumbnail: Option<PhotoBytes>,
    /// Where the media bytes stand.
    pub media_fetch: StatusMediaFetch,
    /// A video status's fetched source, once it lands;
    /// `None` while the poster is all the stage holds.
    pub video_source: Option<StatusVideoSource>,
    /// Reaction tallies on an own update, emoji and count.
    pub reactions: Vec<(String, u32)>,
    /// Who viewed an own update, oldest view first, from
    /// broadcast read receipts. Feed updates carry none:
    /// only the author is told.
    pub viewers: Vec<StatusViewer>,
    pub posted_at: i64,
    pub seen: bool,
    pub author_muted: bool,
    /// This account posted it. Own updates live apart
    /// from the feed (`DemoModel::own_statuses`, the
    /// native My status row), never inside it: they carry
    /// no seen state of their own and never count toward
    /// the unseen badge.
    pub own: bool,
    /// My reaction on this update, when one stands. The
    /// wire `LiveStatus.my_reaction`, first glyph; the
    /// viewer's heart paints active from it.
    pub my_reaction: Option<char>,
}

/// This account's standing in one channel, the wire
/// `LiveChannelRole` whole. Guest is the only unfollowed
/// standing; admin and owner keep the admin surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChannelRole {
    #[default]
    Guest,
    Follower,
    Admin,
    Owner,
}

impl ChannelRole {
    #[must_use]
    pub const fn can_post(self) -> bool {
        matches!(self, Self::Admin | Self::Owner)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub id: ChannelId,
    pub name: String,
    pub description: String,
    /// Whether this account follows the channel, kept in
    /// step with `role` (guest is the only unfollowed
    /// standing) for the roster readers.
    pub following: bool,
    pub role: ChannelRole,
    pub followers: u64,
    pub verified: bool,
    pub unread_count: u32,
    pub muted: bool,
    /// Follower-activity notifications muted (admins and
    /// owners only, the wire `follower_muted`).
    pub follower_muted: bool,
    /// Favorite on the account: the roster chat row's
    /// favorite flag, which `FavoritesSync` seeds and the
    /// `ChatAction` favorite write moves, the egui rule.
    pub favorite: bool,
    /// Blocked on the account: the same `Blocklist` set the
    /// contact rows read, keyed by the newsletter JID.
    pub blocked: bool,
    /// The invite code (`whatsapp.com/channel/<code>`),
    /// when the server reports one; sharing copies the
    /// link built from it and invents none without it.
    pub invite_code: Option<String>,
    /// The roster chat row carrying this channel's posts,
    /// when the backend has filed one. The channel and
    /// chat id spaces are separate, so the link is data,
    /// never an id equality guess.
    pub chat_id: Option<ChatId>,
    /// Wall minutes the channel was created, on the
    /// model's local grid like `last_activity`; 0 while
    /// the server has not reported one, and the info
    /// page then paints no creation row (the egui dock
    /// rule).
    pub created_at: i64,
    pub last_post: String,
    pub last_activity: i64,
}

/// One channel's info-fetch payload beyond the plain
/// metadata: the facts the wire `FetchChannelInfo`
/// answers for the info page, the port spelling of the
/// backend's `LiveChannelInfo` tail. Only admins and
/// owners are answered either fact; everyone else keeps
/// the empty record and the page paints neither row.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChannelInfo {
    /// How many admins the channel has, when answered.
    pub admin_count: Option<u32>,
    /// A sample of follower display names, one bounded
    /// server page; blank names ride along and the
    /// surface skips them, the egui dock rule.
    pub follower_names: Vec<String>,
}

/// What one channel post carries, the port vocabulary
/// behind the channels stream. Poll posts carry their
/// standing in [`ChannelPost::poll`]; media posts carry
/// preview bytes when the backend holds them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChannelPostKind {
    #[default]
    Text,
    Image,
    Video,
    Voice,
    Document,
    Poll,
    Unsupported,
}

/// One poll option's standing on a channel poll post.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelPollOption {
    pub label: String,
    pub votes: u32,
    pub selected: bool,
}

/// A channel poll post's standing, caller-resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelPoll {
    pub question: String,
    pub options: Vec<ChannelPollOption>,
    pub multiple: bool,
}

/// One channel update as the port reports it. The id is
/// opaque to surfaces: the demo backend names its one
/// standing post, the live adapter names the interned
/// message, and only the backend that minted it resolves
/// it back for a vote or a revoke.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelPost {
    pub id: String,
    pub kind: ChannelPostKind,
    pub body: String,
    pub sent_at: i64,
    pub media_bytes: Option<PhotoBytes>,
    /// Video or voice length in whole seconds; 0 when the
    /// wire stated none or the kind carries no duration.
    /// The stream tile states it like the egui bubble.
    pub duration_secs: u32,
    /// A document post's file name, apart from its caption
    /// in `body`; `None` for other kinds and unnamed files.
    pub document_name: Option<String>,
    pub reactions: Vec<(String, u32)>,
    pub my_reaction: Option<String>,
    pub poll: Option<ChannelPoll>,
    pub views: Option<u64>,
    /// The post was edited after posting.
    pub edited: bool,
}

/// One member of a community's parent group, as the
/// linked-participants report (or the parent member list
/// fallback) carries them: address, display label, admin
/// flag and the member's own label. The egui `MemberRow`
/// shape minus photo and detail, which the port does not
/// carry yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommunityMember {
    pub address: String,
    pub label: String,
    pub admin: bool,
    pub member_label: Option<String>,
}

/// A subgroup of a community this account has not joined:
/// no roster chat stands behind it, so the row carries
/// its own title and reported member count. Its id is
/// interned like a chat id so joining files the roster
/// row under the same identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommunityOtherGroup {
    pub id: ChatId,
    pub name: String,
    pub member_count: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Community {
    pub id: CommunityId,
    pub name: String,
    /// The community description, when reported. Never
    /// the announcement preview relabelled.
    pub description: Option<String>,
    pub member_count: u32,
    pub unread_count: u32,
    /// The announcement group's latest preview text, empty
    /// when none is known.
    pub announcement: String,
    /// The announcement (parent) group's chat, when the
    /// roster carries it. `None` in the seeded demo data,
    /// whose announcement row has no chat behind it.
    pub announcement_chat: Option<ChatId>,
    /// Joined subgroups, as roster chat ids.
    pub groups: Vec<ChatId>,
    /// Subgroups this account can still join.
    pub other_groups: Vec<CommunityOtherGroup>,
    /// The parent group's members; empty until fetched
    /// (and in surfaces that never asked).
    pub members: Vec<CommunityMember>,
    /// Whether this account admins the community. Gates
    /// every management control, the egui rule.
    pub own_admin: bool,
    /// The community invite link, once fetched. A reset
    /// dispatch clears it at once so a revoked link never
    /// stays copyable.
    pub invite_link: Option<String>,
    /// Groups that could be linked in: own-admin groups
    /// carrying no community of their own.
    pub link_candidates: Vec<ChatId>,
    pub last_activity: i64,
}

impl Community {
    /// A community with no structure learned yet: the
    /// shape a fresh overview or a demo create starts
    /// from, filled in as answers land.
    #[must_use]
    pub fn bare(id: CommunityId, name: String) -> Self {
        Self {
            id,
            name,
            description: None,
            member_count: 0,
            unread_count: 0,
            announcement: String::new(),
            announcement_chat: None,
            groups: Vec::new(),
            other_groups: Vec::new(),
            members: Vec::new(),
            own_admin: false,
            invite_link: None,
            link_candidates: Vec::new(),
            last_activity: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallKind {
    Audio,
    Video,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallDirection {
    Incoming,
    Outgoing,
    Missed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub id: CallId,
    pub peer: String,
    pub kind: CallKind,
    pub direction: CallDirection,
    pub started_at: i64,
    /// `None` for missed calls.
    pub duration_seconds: Option<u32>,
}

/// One label definition with the chats and messages
/// carrying it, the wire `LiveLabel` plus its associations
/// folded into one row: labels are synced account state
/// keyed by an opaque id, the color is the synced palette
/// index, and `chat_ids` names only chats the roster knows.
/// `predefined_id` and `list_type` are the wire
/// classification the sync carried (`LabelEdited`), kept
/// whole so the filter dropdown can tell a custom list
/// from a built-in kind or a predefined business label,
/// the egui `is_custom_list` rule; neither is ever guessed
/// from the name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub id: String,
    pub name: String,
    pub color: i32,
    pub chat_ids: Vec<ChatId>,
    /// Messages carrying this label, for the bubble tag
    /// strip (the egui `message_tags` rule).
    pub message_ids: Vec<MessageId>,
    pub predefined_id: Option<i32>,
    pub list_type: Option<i32>,
}

impl Label {
    /// Whether this label is a custom list: the protocol's
    /// own classification, the egui `is_custom_list` rule
    /// whole. A modern custom list carries `list_type` 5, a
    /// legacy one omits the kind and has no predefined id,
    /// and every other kind is a built-in or predefined
    /// business label, never a list the user made.
    #[must_use]
    pub fn is_custom_list(&self) -> bool {
        match self.list_type {
            Some(5) => true,
            None | Some(0) => self.predefined_id.is_none(),
            Some(_) => false,
        }
    }
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    Light,
    #[default]
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Privacy {
    Everyone,
    MyContacts,
    Nobody,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub profile_name: String,
    pub about: String,
    /// Emoji riding the About, empty for none. The wire
    /// `UpdateOwnProfile` carries it beside the About
    /// text; the read-back carries neither it nor the
    /// duration, so the live adapter persists both in
    /// the slot settings document under the egui
    /// `my_about_emoji` / `my_about_expiry_secs` keys.
    pub about_emoji: String,
    /// About lifetime in seconds from the save; `None`
    /// is "until I change it", the native last choice.
    pub about_expiry_secs: Option<u64>,
    /// The own account's encoded profile photo bytes, when
    /// the backend read one back (`OwnProfile.photo`).
    pub own_photo: Option<PhotoBytes>,
    /// The account's reserved @username without the `@`,
    /// as the backend read it back (`OwnProfile.username`).
    /// Read-only in this client: the backend contract
    /// carries no username edit command, so the profile
    /// page displays it and never offers to change it.
    pub username: Option<String>,
    pub theme: Theme,
    /// The granular local notification switches
    /// (Settings > Notifications), the egui
    /// `notify_messages` family. Local app preferences:
    /// no wire command carries them, the live adapter
    /// persists them beside the session (see live.rs).
    pub notify_messages: bool,
    pub notify_groups: bool,
    pub notify_status: bool,
    pub notify_calls: bool,
    pub notification_sound: bool,
    pub message_preview_in_notifications: bool,
    pub enter_to_send: bool,
    /// Play animated images (GIFs) on sight and loop
    /// them, in the tile and the viewer (egui
    /// `animated_autoplay`, default on). Local
    /// preference: no wire command carries it, the live
    /// adapter persists it beside the session.
    pub animated_autoplay: bool,
    pub keep_chats_archived: bool,
    pub read_receipts: bool,
    pub last_seen_privacy: Privacy,
    /// Unix seconds of the last completed update check,
    /// 0 when none completed yet. Local preference: the
    /// live adapter persists it in the slot settings
    /// document under the egui `update_last_check` key,
    /// stamped only on a completed check so a failure
    /// never suppresses the next daily auto-check.
    pub update_last_check: u64,
    /// Whether the silent once-a-day update check runs
    /// on launch (egui `update_auto_check`, default on).
    pub update_auto_check: bool,
    /// Keep whatNext in the system tray: closing the
    /// window hides it to the tray instead of quitting,
    /// while a tray host is running (egui
    /// `tray_residence`, on by default). Local preference:
    /// the live adapter persists it in the slot settings
    /// document.
    pub tray_residence: bool,
    /// Start at login (egui `autostart`, off by default:
    /// autostart is opt-in, unlike tray residence). The
    /// stored half only; the OS registration is written by
    /// `desktop::sync_autostart` when the switch flips and
    /// reconciled at startup.
    pub autostart: bool,
    /// App lock standing state. Only counts with a
    /// verifier below: enabled with no code is no gate,
    /// the egui loader rule.
    pub app_lock_enabled: bool,
    /// The local lock code verifier (salted iterated
    /// digest, `core::lockcode`): gates the window when
    /// app lock is on and the locked-chats folder
    /// always. The code itself is never stored; the
    /// live adapter persists only salt and digest in
    /// the slot settings document.
    pub lock_code: Option<core::lockcode::LockCode>,
    /// When shown photos fetch their full bytes on their
    /// own (Settings > Storage and data). Local
    /// preference: no wire command carries it, the live
    /// adapter persists it beside the session.
    pub auto_download_photos: MediaAutoDownload,
    /// Auto-download choices for the other media kinds
    /// (Settings > Storage and data), persisted beside
    /// the photos choice. Audio prefetches voice bytes
    /// and videos fetch posters on sight when allowed;
    /// documents have no bytes cache in this shell and
    /// download on the tap that saves them, which the
    /// page states instead of offering a dead choice.
    pub auto_download_audio: MediaAutoDownload,
    pub auto_download_videos: MediaAutoDownload,
    pub auto_download_documents: MediaAutoDownload,
    /// Generate link previews for outgoing messages
    /// (egui `link_previews`, default on; the Privacy
    /// page paints the inverse switch). Wire-owned:
    /// `SetLinkPreviews` carries changes and the
    /// account sync adopts remote ones.
    pub link_previews: bool,
    /// Account-wide default disappearing timer in
    /// seconds, 0 off (egui `default_ephemeral_secs`).
    /// Wire-owned like link previews.
    pub default_ephemeral_secs: u32,
    /// Paint the WhatsApp doodle tile behind messages
    /// (egui `chat_doodle`, default on).
    pub chat_doodle: bool,
    /// Chat font size step in points, 14, 16 or 18
    /// (the native Small, Medium and Large; persisted
    /// as `font_size`). Scales conversation body text.
    pub font_size_points: u32,
    /// Replace completed emoticons with emoji while
    /// typing (egui `replace_emoticons`, default on).
    pub replace_emoticons: bool,
    /// Underline misspellings in the composer (egui
    /// `spell_check`, default on) over the shared
    /// English and Indonesian dictionaries.
    pub spell_check: bool,
    /// The user's personal dictionary words (egui
    /// `spell_personal`), never flagged.
    pub spell_personal: Vec<String>,
    /// Play the sent-message chirp when a send settles
    /// (egui `notify_outgoing_sound`, default off).
    pub notify_outgoing_sound: bool,
    /// App language choice: `None` follows the system
    /// locale (egui `language`, null for system).
    pub language: Option<crate::i18n::Locale>,
    /// Theme follows the system appearance. The
    /// standing scheme in `theme` is the resolved
    /// value; this records the choice itself so the
    /// picker and the document (`theme: "Auto"`, the
    /// egui spelling) round-trip it.
    pub theme_system: bool,
    /// Interface scale percent, 75, 90, 100, 110, 125
    /// or 150 (egui `advanced_render_scale`).
    pub advanced_render_scale: u32,
    /// Frame rate cap, 0, 30, 60 or 120 (egui
    /// `advanced_frame_cap`; 0 is unlimited).
    pub advanced_frame_cap: u32,
    /// Interface motion switch (egui
    /// `advanced_animations`, default on).
    pub advanced_animations: bool,
    /// Verbose local logs on the next launch (egui
    /// `advanced_debug`, default off).
    pub advanced_debug: bool,
    /// Display photo ceiling in pixels, 512, 1024 or
    /// 2048 (egui `advanced_media_cap`).
    pub advanced_media_cap: u32,
    /// Image cache size percent, 50, 100, 200 or 400
    /// (egui `advanced_cache_scale`).
    pub advanced_cache_scale: u32,
    /// The whatNext custom theme choice (accent, gradient
    /// stops, radius), the egui `custom_theme` document
    /// value. Local preference: no wire command carries
    /// it, the live adapter persists it beside the
    /// session and the shell overlays its accent on the
    /// native tokens while it stands enabled.
    pub custom_theme: core::theme::CustomTheme,
    /// Chat wallpaper ground choice, by its stable key
    /// (`default`, `solid_panel`, `solid_raised`,
    /// `accent_wash`, `bubble_wash`, `photo`). Local
    /// preference persisted beside the session; the
    /// settings page owns the typed choice.
    pub chat_wallpaper: String,
    /// The picked wallpaper photo's encoded JPEG bytes,
    /// when the wallpaper choice is `photo`. The live
    /// adapter keeps them in a file beside the slot
    /// settings document, never inside it.
    pub wallpaper_photo: Option<PhotoBytes>,
}

/// When media downloads itself. Desktop cannot tell
/// Wi-Fi from a metered link, so the two allowing
/// choices behave alike here; the distinction is kept
/// because the native page offers it and the stored
/// value must round-trip honestly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MediaAutoDownload {
    /// Never download automatically.
    Never,
    /// On Wi-Fi only.
    #[default]
    Wifi,
    /// On Wi-Fi and mobile data.
    WifiAndMobile,
}

impl MediaAutoDownload {
    /// Whether this choice lets media fetch itself on
    /// sight on this device, which cannot tell Wi-Fi
    /// from a metered link: both allowing choices do.
    #[must_use]
    pub const fn allows(self) -> bool {
        !matches!(self, Self::Never)
    }

    /// The settings document spelling.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Wifi => "wifi",
            Self::WifiAndMobile => "wifi_and_mobile",
        }
    }

    /// The choice a document spelling names; anything
    /// else is the Wi-Fi default, the loader fallback.
    #[must_use]
    pub fn from_key(key: Option<&str>) -> Self {
        match key {
            Some("never") => Self::Never,
            Some("wifi_and_mobile") => Self::WifiAndMobile,
            _ => Self::Wifi,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            profile_name: "You".to_owned(),
            about: "Hey there! I am using whatNext.".to_owned(),
            about_emoji: String::new(),
            about_expiry_secs: None,
            own_photo: None,
            username: None,
            theme: Theme::Dark,
            notify_messages: true,
            notify_groups: true,
            notify_status: false,
            notify_calls: true,
            notification_sound: true,
            // The egui defaults: message text in OS
            // notifications is the privacy-sensitive
            // behaviour, so preview rests off, and chats
            // stay archived under the native rule.
            message_preview_in_notifications: false,
            enter_to_send: true,
            animated_autoplay: true,
            keep_chats_archived: true,
            read_receipts: true,
            last_seen_privacy: Privacy::Everyone,
            update_last_check: 0,
            update_auto_check: true,
            tray_residence: true,
            autostart: false,
            app_lock_enabled: false,
            lock_code: None,
            auto_download_photos: MediaAutoDownload::default(),
            auto_download_audio: MediaAutoDownload::default(),
            auto_download_videos: MediaAutoDownload::Never,
            auto_download_documents: MediaAutoDownload::default(),
            link_previews: true,
            default_ephemeral_secs: 0,
            chat_doodle: true,
            font_size_points: 16,
            replace_emoticons: true,
            spell_check: true,
            spell_personal: Vec::new(),
            notify_outgoing_sound: false,
            language: None,
            theme_system: true,
            advanced_render_scale: 100,
            advanced_frame_cap: 0,
            advanced_animations: true,
            advanced_debug: false,
            advanced_media_cap: 1024,
            advanced_cache_scale: 100,
            custom_theme: core::theme::CustomTheme::default(),
            chat_wallpaper: "default".to_owned(),
            wallpaper_photo: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Model
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemoModel {
    chats: Vec<Chat>,
    messages: Vec<Message>,
    statuses: Vec<StatusUpdate>,
    own_statuses: Vec<StatusUpdate>,
    status_audience: StatusAudience,
    channels: Vec<Channel>,
    communities: Vec<Community>,
    calls: Vec<Call>,
    labels: Vec<Label>,
    pub settings: Settings,
    selected_chat: Option<ChatId>,
    search_query: String,
    filter: ChatFilter,
    label_filter: Option<String>,
    drafts: BTreeMap<ChatId, String>,
    now_minutes: i64,
    next_message_id: u64,
}

impl Default for DemoModel {
    fn default() -> Self {
        Self::demo()
    }
}

impl DemoModel {
    /// The fixed demo dataset. Calling this twice yields equal models.
    #[must_use]
    pub fn demo() -> Self {
        let day = MINUTES_PER_DAY;
        let at = |days: i64, hour: i64, minute: i64| days * day + hour * 60 + minute;

        let mut alya = Chat::new(1, "Alya Prameswari", ChatKind::Direct, "online", at(3, 18, 40));
        // Demo About lines and one demo photo, labelled as
        // demo data: they stand in the same fields the live
        // adapter fills from ContactAbout and AvatarBytes,
        // so surfaces paint demo and live through one path.
        alya.about = Some("Slicing interfaces, one panel at a time.".to_owned());
        alya.photo = Some(Arc::from(DEMO_PHOTO_PNG));
        alya.pinned = true;
        alya.favorite = true;
        alya.unread_count = 2;

        let mut studio =
            Chat::new(2, "Studio Slicing", ChatKind::Group, "Alya, Bimo, Citra, You", at(3, 17, 5));
        studio.pinned = true;
        studio.unread_count = 5;
        // One of the unread tail mentions the account,
        // the labelled demo share the live adapter
        // derives from the tail, so the @ circle paints
        // through the one row path.
        studio.mention_count = 1;

        let mut bimo = Chat::new(
            3,
            "Bimo Aditama",
            ChatKind::Direct,
            "last seen today at 16:12",
            at(3, 16, 12),
        );
        bimo.about = Some("Trail run on Sunday, siapa ikut?".to_owned());
        bimo.favorite = true;
        // The named demo partners are saved contacts,
        // except Alya: the demo business profile stands
        // behind her chat, and a business the holder has
        // not saved is the safety card's whole case, the
        // fake backend's saved-set rule.
        bimo.saved = true;

        let mut citra = Chat::new(4, "Citra Lestari", ChatKind::Direct, "online", at(3, 9, 31));
        citra.about = Some("New sketchbook, same studio.".to_owned());
        citra.unread_count = 1;
        citra.saved = true;

        let mut family =
            Chat::new(5, "Keluarga", ChatKind::Group, "Ibu, Ayah, Dimas, You", at(2, 20, 14));
        family.muted = true;
        family.unread_count = 12;

        let mut dimas = Chat::new(
            6,
            "Dimas Saputra",
            ChatKind::Direct,
            "last seen yesterday at 21:03",
            at(2, 21, 3),
        );
        dimas.archived = true;
        dimas.saved = true;

        let mut sinta = Chat::new(7, "Sinta Maharani", ChatKind::Direct, "online", at(1, 13, 48));
        sinta.muted = true;
        sinta.unread_count = 3;
        sinta.saved = true;

        // Labelled demo fixture for the Meta AI row and
        // header: the same `meta_ai` flag the live adapter
        // sets from a bot address, with no canned assistant
        // reply and no invented preview, so the gradient
        // flower paints through the one live path and
        // nothing here pretends to be a real bot
        // conversation.
        let mut meta_ai = Chat::new(8, "Meta AI", ChatKind::Direct, "", at(3, 18, 41));
        meta_ai.meta_ai = true;
        // The bot carries the verified badge in the
        // reference client, the egui convert rule.
        meta_ai.verified = true;

        let chats = vec![alya, studio, meta_ai, bimo, citra, family, dimas, sinta];

        let mut photo =
            Message::incoming(4, 1, "Alya Prameswari", "the new hero slice", at(3, 18, 39));
        photo.kind = MessageKind::Image;
        // Labelled demo bytes in the same field the live
        // adapter fills from the wire thumbnail, so the
        // demo tile, drawer gallery, and media gallery
        // paint through the one live path.
        photo.media_bytes = Some(Arc::from(DEMO_PHOTO_PNG));
        // Labelled demo video: the poster rides the
        // same field the live wire thumbnail fills, and
        // no source stands behind it, so the viewer
        // fetch refuses in test mode instead of faking
        // playback.
        let mut video =
            Message::incoming(13, 1, "Alya Prameswari", "the walkthrough clip", at(3, 18, 41));
        video.kind = MessageKind::Video;
        video.video_secs = 65;
        video.media_bytes = Some(Arc::from(DEMO_PHOTO_PNG));
        let mut voice = Message::incoming(9, 4, "Citra Lestari", "", at(3, 9, 31));
        voice.kind = MessageKind::Voice;
        voice.voice_secs = 42;
        let mut starred =
            Message::outgoing(2, 1, "Rail 64, list 440, bubble radius 8.", at(3, 18, 35));
        starred.starred = true;
        starred.pinned = true;
        let mut reacted = Message::incoming(
            3,
            1,
            "Alya Prameswari",
            "And the pixel values stay exact.",
            at(3, 18, 37),
        );
        reacted.reactions = vec![("\u{2764}\u{fe0f}".to_owned(), 2), ("\u{1f44d}".to_owned(), 1)];
        reacted.my_reaction = Some("\u{2764}\u{fe0f}".to_owned());
        let mut reply = Message::incoming(
            5,
            1,
            "Alya Prameswari",
            "Ship it behind the spike flag first.",
            at(3, 18, 40),
        );
        reply.reply_to = Some(MessageId(2));
        reply.quoted_sender = Some("You".to_owned());
        reply.quoted_body = Some("Rail 64, list 440, bubble radius 8.".to_owned());
        // Labelled demo poll and event in the same fields
        // the live adapter fills from the wire kinds and
        // their ballots, so the cards, View votes and the
        // RSVP row paint demo and live through one path.
        let mut poll =
            Message::incoming(14, 2, "Bimo Aditama", "Ship the poll card this week?", at(3, 17, 3));
        poll.kind = MessageKind::Poll;
        poll.poll = Some(PollMessage {
            question: "Ship the poll card this week?".to_owned(),
            options: vec![("Yes".to_owned(), 2), ("Not yet".to_owned(), 1)],
            multiple: false,
            my_votes: vec![0],
            correct: None,
            voters: vec![
                ("Bimo Aditama".to_owned(), vec![0]),
                ("Citra Lestari".to_owned(), vec![1]),
            ],
        });
        let mut event = Message::outgoing(15, 2, "Slice review", at(3, 17, 4));
        event.kind = MessageKind::Event;
        event.event = Some(EventMessage {
            name: "Slice review".to_owned(),
            description: "Bring the latest slices.".to_owned(),
            start_time: at(5, 19, 0) * 60,
            end_time: at(5, 21, 0) * 60,
            start_wall_minutes: at(5, 19, 0),
            end_wall_minutes: at(5, 21, 0),
            location: "Lab".to_owned(),
            join_link: String::new(),
            scheduled_call: false,
            extra_guests: true,
            canceled: false,
            my_rsvp: Some(EventRsvp::Going),
            my_guests: 0,
            going: 2,
            maybe: 1,
            not_going: 0,
        });

        let messages = vec![
            Message::incoming(
                1,
                1,
                "Alya Prameswari",
                "Slicing this in GPUI feels like Tailwind.",
                at(3, 18, 33),
            ),
            starred,
            reacted,
            photo,
            reply,
            video,
            Message::incoming(
                6,
                2,
                "Bimo Aditama",
                "Menu primitive is next on the list.",
                at(3, 16, 58),
            ),
            poll,
            event,
            Message::incoming(
                7,
                2,
                "Citra Lestari",
                "Virtual list holds at ten thousand rows.",
                at(3, 17, 5),
            ),
            Message::outgoing(8, 3, "That sounds good, thanks.", at(3, 16, 12)),
            voice,
            Message::incoming(10, 5, "Ibu", "Jangan lupa makan malam.", at(2, 20, 14)),
            Message::outgoing(11, 6, "See you at the studio tonight.", at(2, 21, 3)),
            Message::incoming(
                12,
                7,
                "Sinta Maharani",
                "The mock is in the shared drive.",
                at(1, 13, 48),
            ),
        ];
        let next_message_id = messages.iter().map(|m| m.id.0).max().unwrap_or(0) + 1;

        let statuses = vec![
            StatusUpdate {
                id: StatusId(1),
                author: "Alya Prameswari".to_owned(),
                author_address: "Alya Prameswari".to_owned(),
                kind: StatusKind::default(),
                media_bytes: None,
                thumbnail: None,
                media_fetch: StatusMediaFetch::Ready,
                video_source: None,
                reactions: Vec::new(),
                viewers: Vec::new(),
                caption: "Studio light, no filter".to_owned(),
                posted_at: at(3, 17, 50),
                seen: false,
                author_muted: false,
                own: false,
                my_reaction: None,
            },
            StatusUpdate {
                id: StatusId(2),
                author: "Bimo Aditama".to_owned(),
                author_address: "Bimo Aditama".to_owned(),
                kind: StatusKind::default(),
                media_bytes: None,
                thumbnail: None,
                media_fetch: StatusMediaFetch::Ready,
                video_source: None,
                reactions: Vec::new(),
                viewers: Vec::new(),
                caption: "Trail run done".to_owned(),
                posted_at: at(3, 15, 20),
                seen: false,
                author_muted: false,
                own: false,
                my_reaction: None,
            },
            StatusUpdate {
                id: StatusId(3),
                author: "Citra Lestari".to_owned(),
                author_address: "Citra Lestari".to_owned(),
                kind: StatusKind::default(),
                media_bytes: None,
                thumbnail: None,
                media_fetch: StatusMediaFetch::Ready,
                video_source: None,
                reactions: Vec::new(),
                viewers: Vec::new(),
                caption: "New sketchbook".to_owned(),
                posted_at: at(3, 8, 5),
                seen: true,
                author_muted: false,
                own: false,
                my_reaction: None,
            },
            StatusUpdate {
                id: StatusId(4),
                author: "Sinta Maharani".to_owned(),
                author_address: "Sinta Maharani".to_owned(),
                kind: StatusKind::default(),
                media_bytes: None,
                thumbnail: None,
                media_fetch: StatusMediaFetch::Ready,
                video_source: None,
                reactions: Vec::new(),
                viewers: Vec::new(),
                caption: "Promo of the week".to_owned(),
                posted_at: at(2, 19, 0),
                seen: false,
                author_muted: true,
                own: false,
                my_reaction: None,
            },
        ];

        // Labelled demo fixture for the My status row:
        // one own update, apart from the feed above, in
        // the same shape the live adapter files a
        // `from_me` wire status under.
        let own_statuses = vec![StatusUpdate {
            id: StatusId(5),
            author: "You".to_owned(),
            author_address: "You".to_owned(),
            kind: StatusKind::default(),
            media_bytes: None,
            thumbnail: None,
            media_fetch: StatusMediaFetch::Ready,
            video_source: None,
            // Labelled demo viewers and tally in the same
            // fields broadcast read receipts and reaction
            // updates fill live, so the viewers sheet
            // paints demo and live through one path.
            reactions: vec![("\u{2764}".to_owned(), 1)],
            viewers: vec![
                StatusViewer { address: "Alya Prameswari".to_owned(), viewed_at: at(3, 16, 20) },
                StatusViewer { address: "Bimo Aditama".to_owned(), viewed_at: at(3, 16, 45) },
            ],
            caption: "GPUI vocabulary, one rung at a time".to_owned(),
            posted_at: at(3, 16, 0),
            seen: true,
            author_muted: false,
            own: true,
            my_reaction: None,
        }];

        let channels = vec![
            Channel {
                id: ChannelId(1),
                name: "whatNext Updates".to_owned(),
                description: String::new(),
                following: true,
                role: ChannelRole::Follower,
                followers: 12_480,
                verified: true,
                unread_count: 2,
                muted: false,
                follower_muted: false,
                favorite: false,
                blocked: false,
                invite_code: None,
                chat_id: None,
                created_at: 0,
                last_post: "GPUI spike: shell measurements are in.".to_owned(),
                last_activity: at(3, 12, 0),
            },
            Channel {
                id: ChannelId(2),
                name: "Rust Weekly".to_owned(),
                description: String::new(),
                following: true,
                role: ChannelRole::Follower,
                followers: 98_200,
                verified: true,
                unread_count: 0,
                muted: true,
                follower_muted: false,
                favorite: false,
                blocked: false,
                invite_code: None,
                chat_id: None,
                created_at: 0,
                last_post: "This week in Rust, issue 612.".to_owned(),
                last_activity: at(2, 7, 30),
            },
        ];

        // Labelled demo fixtures in the same shape the live
        // adapter derives: Informatika 26 is admined by this
        // account with Studio Slicing linked in, a joinable
        // subgroup and a member list, so the management
        // surface paints in demo; Rust Indonesia is a plain
        // membership. The invite link starts unfetched, the
        // native order.
        let communities = vec![
            Community {
                description: Some("Komunitas mahasiswa Informatika angkatan 26.".to_owned()),
                member_count: 114,
                unread_count: 4,
                announcement: "Praktikum minggu ini pindah ke lab 3.".to_owned(),
                groups: vec![ChatId(2)],
                other_groups: vec![CommunityOtherGroup {
                    id: ChatId(201),
                    name: "Praktikum Fisika".to_owned(),
                    member_count: Some(38),
                }],
                members: vec![
                    CommunityMember {
                        address: "you@s.whatsapp.net".to_owned(),
                        label: "You".to_owned(),
                        admin: true,
                        member_label: None,
                    },
                    CommunityMember {
                        address: "alya@s.whatsapp.net".to_owned(),
                        label: "Alya Prameswari".to_owned(),
                        admin: true,
                        member_label: None,
                    },
                    CommunityMember {
                        address: "bimo@s.whatsapp.net".to_owned(),
                        label: "Bimo Aditama".to_owned(),
                        admin: false,
                        member_label: None,
                    },
                    CommunityMember {
                        address: "citra@s.whatsapp.net".to_owned(),
                        label: "Citra Lestari".to_owned(),
                        admin: false,
                        member_label: None,
                    },
                ],
                own_admin: true,
                link_candidates: vec![ChatId(5)],
                last_activity: at(3, 10, 15),
                ..Community::bare(CommunityId(1), "Informatika 26".to_owned())
            },
            Community {
                description: Some("Komunitas Rust Indonesia.".to_owned()),
                member_count: 2_340,
                announcement: "Meetup bulan depan di Jakarta.".to_owned(),
                last_activity: at(1, 19, 45),
                ..Community::bare(CommunityId(2), "Rust Indonesia".to_owned())
            },
        ];

        let calls = vec![
            Call {
                id: CallId(1),
                peer: "Alya Prameswari".to_owned(),
                kind: CallKind::Video,
                direction: CallDirection::Incoming,
                started_at: at(3, 14, 2),
                duration_seconds: Some(754),
            },
            Call {
                id: CallId(2),
                peer: "Bimo Aditama".to_owned(),
                kind: CallKind::Audio,
                direction: CallDirection::Outgoing,
                started_at: at(3, 11, 26),
                duration_seconds: Some(183),
            },
            Call {
                id: CallId(3),
                peer: "Citra Lestari".to_owned(),
                kind: CallKind::Audio,
                direction: CallDirection::Missed,
                started_at: at(2, 22, 41),
                duration_seconds: None,
            },
        ];

        // Labelled demo fixtures in the shape the live
        // adapter files from `LabelEdited`,
        // `ChatLabelChanged` and `MessageLabelChanged`, so
        // the labels pages and the bubble tag strip paint
        // demo and live through one path. Both stand as
        // custom lists (no predefined id, no list kind),
        // the legacy classification.
        let labels = vec![
            Label {
                id: "demo-label-work".to_owned(),
                name: "Work".to_owned(),
                color: 2,
                chat_ids: vec![ChatId(1), ChatId(2)],
                message_ids: vec![MessageId(3)],
                predefined_id: None,
                list_type: None,
            },
            Label {
                id: "demo-label-family".to_owned(),
                name: "Family".to_owned(),
                color: 5,
                chat_ids: vec![ChatId(5)],
                message_ids: Vec::new(),
                predefined_id: None,
                list_type: None,
            },
        ];

        Self {
            chats,
            messages,
            statuses,
            own_statuses,
            status_audience: StatusAudience::default(),
            channels,
            communities,
            calls,
            labels,
            settings: Settings::default(),
            selected_chat: Some(ChatId(1)),
            search_query: String::new(),
            filter: ChatFilter::All,
            label_filter: None,
            drafts: BTreeMap::new(),
            now_minutes: DEMO_NOW_MINUTES,
            next_message_id,
        }
    }

    /// Builds a model from port snapshot rows. The shell renders
    /// from this shape whichever backend stands behind the port,
    /// so a live snapshot and the demo dataset share one render
    /// contract. Per-chat drafts ride along as port data, so a
    /// snapshot's chat list paints the native draft preview
    /// without the shell stamping anything in. Selection,
    /// filter and search start empty: those stay shell-local
    /// state the shell stamps in after taking the snapshot.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn from_parts(
        chats: Vec<Chat>,
        messages: Vec<Message>,
        statuses: Vec<StatusUpdate>,
        own_statuses: Vec<StatusUpdate>,
        channels: Vec<Channel>,
        communities: Vec<Community>,
        calls: Vec<Call>,
        labels: Vec<Label>,
        settings: Settings,
        drafts: BTreeMap<ChatId, String>,
        now_minutes: i64,
    ) -> Self {
        let next_message_id = messages.iter().map(|m| m.id.0).max().unwrap_or(0) + 1;
        Self {
            chats,
            messages,
            statuses,
            own_statuses,
            status_audience: StatusAudience::default(),
            channels,
            communities,
            calls,
            labels,
            settings,
            selected_chat: None,
            search_query: String::new(),
            filter: ChatFilter::All,
            label_filter: None,
            drafts: drafts.into_iter().filter(|(_, draft)| !draft.is_empty()).collect(),
            now_minutes,
            next_message_id,
        }
    }

    // -- clock -------------------------------------------------------------

    #[must_use]
    pub fn now_minutes(&self) -> i64 {
        self.now_minutes
    }

    /// Advances the demo clock. Negative amounts are ignored so message
    /// ordering can never go backwards.
    pub fn advance_minutes(&mut self, minutes: i64) {
        if minutes > 0 {
            self.now_minutes += minutes;
        }
    }

    fn tick(&mut self) -> i64 {
        self.now_minutes += 1;
        self.now_minutes
    }

    // -- chat list -----------------------------------------------------------

    #[must_use]
    pub fn chats(&self) -> &[Chat] {
        &self.chats
    }

    #[must_use]
    pub fn chat(&self, id: ChatId) -> Option<&Chat> {
        self.chats.iter().find(|chat| chat.id == id)
    }

    fn chat_mut(&mut self, id: ChatId) -> Option<&mut Chat> {
        self.chats.iter_mut().find(|chat| chat.id == id)
    }

    /// Files picture bytes on one chat row, the demo
    /// counterpart of a confirmed group picture write.
    /// `false` for an unknown chat.
    /// Clears one chat row's picture, the demo
    /// counterpart of a confirmed picture removal.
    pub fn clear_chat_photo(&mut self, id: ChatId) -> bool {
        match self.chat_mut(id) {
            Some(chat) => {
                chat.photo = None;
                true
            }
            None => false,
        }
    }

    pub fn set_chat_photo(&mut self, id: ChatId, photo: PhotoBytes) -> bool {
        match self.chat_mut(id) {
            Some(chat) => {
                chat.photo = Some(photo);
                true
            }
            None => false,
        }
    }

    #[must_use]
    pub fn filter(&self) -> ChatFilter {
        self.filter
    }

    pub fn set_filter(&mut self, filter: ChatFilter) {
        self.filter = filter;
    }

    /// The label narrowing the chat list, if one stands:
    /// a label is a filter chip beside the built-in chips,
    /// never a second narrowing over them (the egui Lists
    /// construction).
    #[must_use]
    pub fn label_filter(&self) -> Option<&str> {
        self.label_filter.as_deref()
    }

    pub fn set_label_filter(&mut self, label_id: Option<String>) {
        self.label_filter = label_id;
    }

    /// The label the filter names, resolved against the
    /// standing set; a deleted label resolves to `None`
    /// so callers clear the filter instead of naming a
    /// label that no longer exists.
    #[must_use]
    pub fn label_filter_label(&self) -> Option<&Label> {
        let id = self.label_filter.as_deref()?;
        self.labels.iter().find(|label| label.id == id)
    }

    /// Up to two tags for one chat, in label-name order,
    /// for the chat row's snippet line (the egui
    /// `chat_tags` rule).
    #[must_use]
    pub fn chat_tags(&self, chat_id: ChatId) -> Vec<&Label> {
        let mut tags: Vec<&Label> =
            self.labels().into_iter().filter(|label| label.chat_ids.contains(&chat_id)).collect();
        tags.truncate(2);
        tags
    }

    /// Every tag for one message, in label-name order,
    /// for the bubble's strip line (the egui
    /// `message_tags` rule: no truncation, the strip wraps
    /// inside the bubble).
    #[must_use]
    pub fn message_tags(&self, message_id: MessageId) -> Vec<&Label> {
        self.labels().into_iter().filter(|label| label.message_ids.contains(&message_id)).collect()
    }

    #[must_use]
    pub fn search_query(&self) -> &str {
        &self.search_query
    }

    pub fn set_search_query(&mut self, query: &str) {
        self.search_query = query.trim().to_owned();
    }

    pub fn clear_search(&mut self) {
        self.search_query.clear();
    }

    /// Chats passing the active filter and search query, pinned first and
    /// then by most recent activity. Ties break by name, then id, so the
    /// order is stable across runs. A typed query on the
    /// plain list also surfaces an archived chat, the
    /// egui `filter_chats` rule in
    /// [`ChatFilter::matches_search`]; the label filter
    /// still narrows over it, the egui order.
    #[must_use]
    pub fn visible_chats(&self) -> Vec<&Chat> {
        let tokens = search_tokens(&self.search_query);
        let mut visible: Vec<&Chat> = self
            .chats
            .iter()
            .filter(|chat| self.filter.matches_search(chat, !tokens.is_empty()))
            .filter(|chat| match self.label_filter_label() {
                Some(label) => label.chat_ids.contains(&chat.id),
                // No label filter, or its label was deleted
                // under it: the list stands unnarrowed
                // until the caller clears the stale id.
                None => true,
            })
            .filter(|chat| tokens.is_empty() || self.chat_matches_search(chat, &tokens))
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

    /// Whether one chat answers a tokenised chat-list
    /// search: every token stands in the title, the
    /// roster preview or its sender, the cached last
    /// message's preview (both catalog locales, so the
    /// painted media word finds its row in either) or
    /// its sender, or a message body, the egui
    /// `filter_chats` fields over this model's facts.
    /// A deleted message and a view-once caption are
    /// sealed content and never match, the egui
    /// `visible_text` rule; the raw body stands for
    /// every other kind, the mention rule search
    /// already reads by.
    pub(crate) fn chat_matches_search(&self, chat: &Chat, tokens: &[String]) -> bool {
        let last = self.last_message(chat.id);
        // The roster preview stands as a search field
        // only while it can still name the newest
        // activity: no cached message behind it, the
        // cached last message's own preview, or an
        // activity past the cache (history not filled
        // yet). A preview an edit, revoke or delete
        // left behind matches nothing, so sealed or
        // gone text never surfaces a row.
        let preview_stands = last.is_none_or(|message| {
            chat.preview == message.preview() || chat.last_activity > message.sent_at
        });
        let mut fields = vec![chat.name.clone()];
        if preview_stands {
            fields.push(chat.preview.clone());
            if let Some(sender) = &chat.preview_sender {
                fields.push(sender.clone());
            }
        }
        if let Some(last) = last {
            fields.push(last.preview());
            fields.push(last.preview_in(crate::i18n::Locale::Id));
            if let Sender::Other(sender) = &last.sender {
                fields.push(sender.clone());
            }
        }
        fields.extend(
            self.messages
                .iter()
                .filter(|message| {
                    message.chat_id == chat.id && !message.deleted && !message.view_once
                })
                .map(|message| message.body.clone()),
        );
        tokens_match_fields(tokens, &fields)
    }

    /// Messages matching `query` across every chat, oldest first.
    #[must_use]
    pub fn search_messages(&self, query: &str) -> Vec<&Message> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<&Message> = self
            .messages
            .iter()
            .filter(|message| message.body.to_lowercase().contains(&query))
            .collect();
        hits.sort_by_key(|message| (message.sent_at, message.id));
        hits
    }

    /// Badge count: unread messages outside the archive, muted chats,
    /// locked chats and channels excluded, matching the native rail
    /// badge: channel unread posts belong to the Channels surface,
    /// and a locked chat's unread stays behind the folder gate
    /// instead of leaking its count onto the rail, the egui
    /// roster-total rule.
    #[must_use]
    pub fn unread_badge_count(&self) -> u32 {
        self.chats
            .iter()
            .filter(|chat| !chat.archived && !chat.muted && !chat.locked && !chat.is_channel())
            .map(|chat| chat.unread_count)
            .sum()
    }

    /// Chats the Archived destination lists, counted by
    /// that destination's own filter: a chat both archived
    /// and locked belongs to the locked folder, so the
    /// entry row never counts it and never stands for an
    /// empty destination, the egui roster-count rule.
    #[must_use]
    pub fn archived_count(&self) -> usize {
        self.chats.iter().filter(|chat| ChatFilter::Archived.matches(chat)).count()
    }

    // -- selection and per-chat transitions --------------------------------

    #[must_use]
    pub fn selected_chat(&self) -> Option<ChatId> {
        self.selected_chat
    }

    /// Stamps the selection without the read transition, for
    /// a shell rebuilding its snapshot from a backend that
    /// already owns the read state.
    pub fn set_selected_chat(&mut self, id: Option<ChatId>) {
        self.selected_chat = id.filter(|id| self.chat(*id).is_some());
    }

    /// Opens a chat and marks it read, like tapping a row natively.
    /// Returns `false` for an unknown id and leaves state untouched.
    pub fn select_chat(&mut self, id: ChatId) -> bool {
        if self.chat(id).is_none() {
            return false;
        }
        self.selected_chat = Some(id);
        self.mark_read(id)
    }

    pub fn mark_read(&mut self, id: ChatId) -> bool {
        let Some(chat) = self.chat_mut(id) else {
            return false;
        };
        chat.set_unread_count(0);
        for message in self
            .messages
            .iter_mut()
            .filter(|message| message.chat_id == id && !message.is_outgoing())
        {
            message.status = MessageStatus::Read;
        }
        true
    }

    /// Marks a chat unread with at least one unread message, without
    /// inventing a count the user never saw.
    pub fn mark_unread(&mut self, id: ChatId) -> bool {
        let Some(chat) = self.chat_mut(id) else {
            return false;
        };
        chat.set_unread_count(chat.unread_count.max(1));
        true
    }

    /// Archiving the open chat clears the selection so the conversation
    /// pane never points at a row the list no longer shows.
    pub fn set_archived(&mut self, id: ChatId, archived: bool) -> bool {
        let Some(chat) = self.chat_mut(id) else {
            return false;
        };
        chat.archived = archived;
        if archived && self.selected_chat == Some(id) {
            self.selected_chat = None;
        }
        true
    }

    pub fn toggle_archived(&mut self, id: ChatId) -> bool {
        match self.chat(id) {
            Some(chat) => self.set_archived(id, !chat.archived),
            None => false,
        }
    }

    pub fn set_muted(&mut self, id: ChatId, muted: bool) -> bool {
        match self.chat_mut(id) {
            Some(chat) => {
                chat.muted = muted;
                true
            }
            None => false,
        }
    }

    pub fn set_locked(&mut self, id: ChatId, locked: bool) -> bool {
        match self.chat_mut(id) {
            Some(chat) => {
                chat.locked = locked;
                true
            }
            None => false,
        }
    }

    pub fn set_blocked(&mut self, id: ChatId, blocked: bool) -> bool {
        match self.chat_mut(id) {
            Some(chat) => {
                chat.blocked = blocked;
                true
            }
            None => false,
        }
    }

    pub fn set_disappearing_secs(&mut self, id: ChatId, secs: u32) -> bool {
        match self.chat_mut(id) {
            Some(chat) => {
                chat.disappearing_secs = secs;
                true
            }
            None => false,
        }
    }

    pub fn toggle_muted(&mut self, id: ChatId) -> bool {
        match self.chat(id) {
            Some(chat) => self.set_muted(id, !chat.muted),
            None => false,
        }
    }

    pub fn toggle_favorite(&mut self, id: ChatId) -> bool {
        match self.chat_mut(id) {
            Some(chat) => {
                chat.favorite = !chat.favorite;
                true
            }
            None => false,
        }
    }

    /// Pins or unpins a chat. Pinning beyond [`MAX_PINNED_CHATS`] is
    /// refused and leaves state untouched, matching the native limit.
    pub fn toggle_pinned(&mut self, id: ChatId) -> bool {
        let Some(chat) = self.chat(id) else {
            return false;
        };
        if !chat.pinned && self.chats.iter().filter(|c| c.pinned).count() >= MAX_PINNED_CHATS {
            return false;
        }
        if let Some(chat) = self.chat_mut(id) {
            chat.pinned = !chat.pinned;
        }
        true
    }

    // -- messages ------------------------------------------------------------

    /// Messages of one chat, oldest first.
    #[must_use]
    pub fn messages_for(&self, chat_id: ChatId) -> Vec<&Message> {
        let mut messages: Vec<&Message> =
            self.messages.iter().filter(|message| message.chat_id == chat_id).collect();
        messages.sort_by_key(|message| (message.sent_at, message.id));
        messages
    }

    /// Whether the loaded window of one chat carries
    /// an outgoing message, the safety card's
    /// already-replied read: a linear scan with no
    /// sort or allocation, since the card gate reads
    /// it on the render path.
    #[must_use]
    pub fn has_outgoing(&self, chat_id: ChatId) -> bool {
        self.messages.iter().any(|message| message.chat_id == chat_id && message.is_outgoing())
    }

    #[must_use]
    pub fn last_message(&self, chat_id: ChatId) -> Option<&Message> {
        self.messages
            .iter()
            .filter(|message| message.chat_id == chat_id)
            .max_by_key(|message| (message.sent_at, message.id))
    }

    #[must_use]
    pub fn chat_preview(&self, chat_id: ChatId) -> Option<String> {
        self.chat_preview_in(chat_id, crate::i18n::Locale::En)
    }

    #[must_use]
    pub fn chat_preview_in(&self, chat_id: ChatId, locale: crate::i18n::Locale) -> Option<String> {
        self.last_message(chat_id).map(|message| message.preview_in(locale))
    }

    #[must_use]
    pub fn draft(&self, chat_id: ChatId) -> &str {
        self.drafts.get(&chat_id).map_or("", String::as_str)
    }

    /// Every standing per-chat draft, keyed by chat. The
    /// map only ever holds real text: an empty draft is
    /// removed, never stored.
    #[must_use]
    pub fn drafts(&self) -> &BTreeMap<ChatId, String> {
        &self.drafts
    }

    /// The draft text a chat row previews in place of the
    /// last-message snippet, the native draft row: the
    /// accent "Draft: " prefix is the surface's, this is
    /// the text after it. `None` when no draft stands or
    /// the draft is blank, the egui row-state rule, so a
    /// whitespace-only composer never replaces a preview.
    #[must_use]
    pub fn draft_preview(&self, chat_id: ChatId) -> Option<&str> {
        let draft = self.draft(chat_id);
        (!draft.trim().is_empty()).then_some(draft)
    }

    /// Stores a composer draft per chat; an empty draft is removed so the
    /// map only ever holds real text.
    pub fn set_draft(&mut self, chat_id: ChatId, draft: &str) {
        if draft.is_empty() {
            self.drafts.remove(&chat_id);
        } else {
            self.drafts.insert(chat_id, draft.to_owned());
        }
    }

    /// Sends the selected chat's draft. Returns the new message id, or
    /// `None` when nothing is selected or the draft is blank.
    pub fn send_draft(&mut self) -> Option<MessageId> {
        let chat_id = self.selected_chat?;
        let draft = self.draft(chat_id).to_owned();
        self.send_message_to(chat_id, &draft)
    }

    pub fn send_message(&mut self, body: &str) -> Option<MessageId> {
        let chat_id = self.selected_chat?;
        self.send_message_to(chat_id, body)
    }

    /// Appends an outgoing message, clears that chat's draft, marks the
    /// chat read, and unarchives it, matching native send behaviour.
    /// Blank bodies and unknown chats are rejected without side effects.
    pub fn send_message_to(&mut self, chat_id: ChatId, body: &str) -> Option<MessageId> {
        self.send_reply_to(chat_id, body, None)
    }

    /// [`DemoModel::send_message_to`] carrying a reply
    /// quote: the target must stand in the same chat (a
    /// foreign quote never rides), and the echo stamps
    /// the quote pair resolved at send time, so a target
    /// deleted since the reply was armed quotes its
    /// placeholder and a view-once target quotes its
    /// kind label alone, never sealed content.
    pub fn send_reply_to(
        &mut self,
        chat_id: ChatId,
        body: &str,
        reply_to: Option<MessageId>,
    ) -> Option<MessageId> {
        let body = body.trim();
        if body.is_empty() {
            return None;
        }
        let quote = match reply_to {
            Some(target) => {
                let original = self.message(target)?;
                if original.chat_id != chat_id {
                    return None;
                }
                Some((
                    target,
                    match &original.sender {
                        Sender::Me => "You".to_owned(),
                        Sender::Other(name) => name.clone(),
                    },
                    original.preview(),
                ))
            }
            None => None,
        };
        let id = self.send_typed_to(chat_id, MessageKind::Text, body, None, false)?;
        if let (Some((target, sender, excerpt)), Some(message)) =
            (quote, self.messages.iter_mut().find(|m| m.id == id))
        {
            message.reply_to = Some(target);
            message.quoted_sender = Some(sender);
            message.quoted_body = Some(excerpt);
        }
        Some(id)
    }

    /// Appends an outgoing message of a named kind: the
    /// media, location and contact sends file through here
    /// the way text files through
    /// [`DemoModel::send_message_to`], with the same draft
    /// clearing, read marking and unarchiving. The body is
    /// the caption or label the kind carries; an empty body
    /// stands for a captionless media send, so only an
    /// unknown chat refuses. View-once bytes are never
    /// stored, the model-wide rule.
    pub fn send_typed_to(
        &mut self,
        chat_id: ChatId,
        kind: MessageKind,
        body: &str,
        media_bytes: Option<PhotoBytes>,
        view_once: bool,
    ) -> Option<MessageId> {
        self.chat(chat_id)?;
        let sent_at = self.tick();
        let id = MessageId(self.next_message_id);
        self.next_message_id += 1;
        let mut message = Message::outgoing(id.0, chat_id.0, body, sent_at);
        message.kind = kind;
        message.status = MessageStatus::Sent;
        message.view_once = view_once;
        message.media_bytes = if view_once { None } else { media_bytes };
        // The roster preview follows the sent message,
        // sealed-safe through its own preview, and an
        // own preview names no sender, the egui send
        // settlement.
        let preview = message.preview();
        self.messages.push(message);
        self.drafts.remove(&chat_id);
        if let Some(chat) = self.chat_mut(chat_id) {
            chat.last_activity = sent_at;
            chat.set_unread_count(0);
            chat.archived = false;
            chat.preview = preview;
            chat.preview_sender = None;
        }
        Some(id)
    }

    /// Files a forwarded copy of one message into another
    /// chat, the demo forward: kind, body and paintable
    /// bytes carry over, the copy is mine and sent, and
    /// star and reaction stay behind with the original.
    /// View-once media refuses, in demo as on the wire.
    pub fn forward_message_to(&mut self, id: MessageId, target: ChatId) -> Option<MessageId> {
        let original = self.message(id)?;
        if original.view_once || original.deleted || self.chat(target).is_none() {
            return None;
        }
        let (kind, body, bytes, secs, waveform, video) = (
            original.kind,
            original.body.clone(),
            original.media_bytes.clone(),
            original.voice_secs,
            original.voice_waveform.clone(),
            (original.video_secs, original.gif_playback, original.video_source.clone()),
        );
        // The copy joins the forwarding chain: marked
        // forwarded, one more hop when the original was
        // itself a forward, the egui demo forward.
        let forwarding_score = if original.forwarded {
            original.forwarding_score.saturating_add(1)
        } else {
            original.forwarding_score
        };
        // A forwarded poll or event is a fresh one in
        // the target chat: its shape carries, its votes
        // and answers stay behind with the original.
        let poll = original.poll.as_ref().map(|poll| PollMessage {
            question: poll.question.clone(),
            options: poll.options.iter().map(|(label, _)| (label.clone(), 0)).collect(),
            multiple: poll.multiple,
            my_votes: Vec::new(),
            correct: poll.correct,
            voters: Vec::new(),
        });
        let contact = original.contact.clone();
        let event = original.event.as_ref().map(|event| EventMessage {
            canceled: false,
            my_rsvp: None,
            my_guests: 0,
            going: 0,
            maybe: 0,
            not_going: 0,
            ..event.clone()
        });
        let id = self.send_typed_to(target, kind, &body, bytes, false)?;
        if let Some(copy) = self.messages.iter_mut().find(|m| m.id == id) {
            copy.voice_secs = secs;
            copy.voice_waveform = waveform;
            copy.video_secs = video.0;
            copy.gif_playback = video.1;
            copy.video_source = video.2;
            copy.poll = poll;
            copy.contact = contact;
            copy.event = event;
            copy.forwarded = true;
            copy.forwarding_score = forwarding_score;
        }
        Some(id)
    }

    /// Files a forwarded copy of one status update into
    /// another chat, the demo half of the status forward:
    /// the words and the paintable bytes carry over under
    /// the message kind the chat surface paints them as,
    /// mine and sent. A
    /// payload the viewer cannot present refuses, the same
    /// gate the viewer menu paints.
    pub fn forward_status_to(&mut self, id: StatusId, target: ChatId) -> Option<MessageId> {
        self.chat(target)?;
        let status =
            self.statuses.iter().chain(&self.own_statuses).find(|status| status.id == id)?;
        let (kind, secs) = match status.kind {
            StatusKind::Text { .. } => (MessageKind::Text, 0),
            StatusKind::Photo => (MessageKind::Image, 0),
            StatusKind::Video { seconds } => (MessageKind::Video, seconds),
            StatusKind::Voice { seconds } => (MessageKind::Voice, seconds),
            StatusKind::Other(_) => return None,
        };
        let body = status.caption.clone();
        let bytes = status.media_bytes.clone().or_else(|| status.thumbnail.clone());
        let source = status.video_source.clone();
        let id = self.send_typed_to(target, kind, &body, bytes, false)?;
        if let Some(copy) = self.messages.iter_mut().find(|m| m.id == id) {
            copy.voice_secs = secs;
            copy.video_secs = secs;
            copy.video_source = source;
        }
        Some(id)
    }

    /// Appends an incoming message. Unread grows unless the chat is open;
    /// an archived chat stays archived only when the user asked to keep
    /// chats archived in settings.
    pub fn receive_message(
        &mut self,
        chat_id: ChatId,
        sender: &str,
        body: &str,
    ) -> Option<MessageId> {
        let body = body.trim();
        if body.is_empty() || self.chat(chat_id).is_none() {
            return None;
        }
        let sent_at = self.tick();
        let id = MessageId(self.next_message_id);
        self.next_message_id += 1;
        let mut message = Message::incoming(id.0, chat_id.0, sender, body, sent_at);
        let is_open = self.selected_chat == Some(chat_id);
        if is_open {
            message.status = MessageStatus::Read;
        }
        let preview = message.preview();
        self.messages.push(message);
        let keep_archived = self.settings.keep_chats_archived;
        if let Some(chat) = self.chat_mut(chat_id) {
            chat.last_activity = sent_at;
            chat.preview = preview;
            chat.preview_sender = Some(sender.to_owned());
            if !is_open {
                chat.unread_count = chat.unread_count.saturating_add(1);
            }
            if !keep_archived {
                chat.archived = false;
            }
        }
        Some(id)
    }

    /// One message by id, whichever chat it lives in.
    #[must_use]
    pub fn message(&self, id: MessageId) -> Option<&Message> {
        self.messages.iter().find(|message| message.id == id)
    }

    /// One message by id, for the writes that stamp
    /// facts onto a filed message (a sent video's local
    /// source and length).
    pub fn message_mut(&mut self, id: MessageId) -> Option<&mut Message> {
        self.messages.iter_mut().find(|message| message.id == id)
    }

    /// Stars or unstars a message, the write the port's
    /// star vocabulary carries. Returns `false` for an
    /// unknown id and leaves state untouched.
    pub fn set_starred(&mut self, id: MessageId, starred: bool) -> bool {
        match self.messages.iter_mut().find(|m| m.id == id) {
            Some(message) => {
                message.starred = starred;
                true
            }
            None => false,
        }
    }

    pub fn toggle_starred(&mut self, id: MessageId) -> bool {
        match self.message(id) {
            Some(message) => self.set_starred(id, !message.starred),
            None => false,
        }
    }

    /// Sets my reaction on a message, or clears it with
    /// `None`, the write the port's reaction vocabulary
    /// carries (the wire `React` command's empty emoji).
    /// Returns `false` for an unknown id.
    pub fn set_reaction(&mut self, id: MessageId, reaction: Option<&str>) -> bool {
        match self.messages.iter_mut().find(|m| m.id == id) {
            Some(message) => {
                // The tally moves with my standing, never
                // beside it: clear, set and move all run
                // through the one accounting.
                let (tally, mine) = match reaction {
                    Some(emoji) if message.my_reaction.as_deref() != Some(emoji) => {
                        apply_my_reaction(&message.reactions, message.my_reaction.as_deref(), emoji)
                    }
                    Some(emoji) => (message.reactions.clone(), Some(emoji.to_owned())),
                    None => match message.my_reaction.clone() {
                        Some(old) => apply_my_reaction(&message.reactions, Some(&old), &old),
                        None => (message.reactions.clone(), None),
                    },
                };
                message.reactions = tally;
                message.my_reaction = mine;
                true
            }
            None => false,
        }
    }

    /// Sets a reaction, or clears it when the same one is chosen again.
    pub fn toggle_reaction(&mut self, id: MessageId, reaction: &str) -> bool {
        match self.messages.iter_mut().find(|m| m.id == id) {
            Some(message) => {
                let (tally, mine) =
                    apply_my_reaction(&message.reactions, message.my_reaction.as_deref(), reaction);
                message.reactions = tally;
                message.my_reaction = mine;
                true
            }
            None => false,
        }
    }

    /// Pins or unpins a message in its chat. Returns
    /// `false` for an unknown id.
    pub fn set_pinned(&mut self, id: MessageId, pinned: bool) -> bool {
        match self.messages.iter_mut().find(|m| m.id == id) {
            Some(message) => {
                message.pinned = pinned;
                true
            }
            None => false,
        }
    }

    /// Deletes a message for everyone: the tombstone
    /// stands with body, media and reactions gone, the
    /// egui local apply. `false` for an unknown id.
    pub fn delete_for_everyone(&mut self, id: MessageId) -> bool {
        match self.messages.iter_mut().find(|m| m.id == id) {
            Some(message) => {
                message.deleted = true;
                message.body.clear();
                message.contact = None;
                message.media_bytes = None;
                message.video_source = None;
                message.reactions.clear();
                message.my_reaction = None;
                true
            }
            None => false,
        }
    }

    /// Applies an edit to one message: the new body and
    /// the edited mark land together, the egui local
    /// apply. `false` for an unknown id.
    pub fn edit_message(&mut self, id: MessageId, new_body: &str) -> bool {
        match self.messages.iter_mut().find(|m| m.id == id) {
            Some(message) => {
                message.body = new_body.to_owned();
                message.edited = true;
                true
            }
            None => false,
        }
    }

    /// Files an outgoing contact card with its
    /// standing, the demo send; the body carries the
    /// name, the egui demo contact echo.
    pub fn send_contact_to(
        &mut self,
        chat_id: ChatId,
        name: &str,
        phone: &str,
    ) -> Option<MessageId> {
        let id = self.send_typed_to(chat_id, MessageKind::Contact, name.trim(), None, false)?;
        if let Some(message) = self.messages.iter_mut().find(|m| m.id == id) {
            message.contact =
                Some(ContactMessage { name: name.trim().to_owned(), phone: phone.to_owned() });
        }
        Some(id)
    }

    /// Files an outgoing poll with its standing, the
    /// demo send; the body carries the question.
    pub fn send_poll_to(
        &mut self,
        chat_id: ChatId,
        question: &str,
        options: &[String],
        multiple: bool,
    ) -> Option<MessageId> {
        let id = self.send_typed_to(chat_id, MessageKind::Poll, question.trim(), None, false)?;
        if let Some(message) = self.messages.iter_mut().find(|m| m.id == id) {
            message.poll = Some(PollMessage {
                question: question.trim().to_owned(),
                options: options.iter().map(|label| (label.clone(), 0)).collect(),
                multiple,
                my_votes: Vec::new(),
                correct: None,
                voters: Vec::new(),
            });
        }
        Some(id)
    }

    /// Files an outgoing event with its standing, the
    /// demo send; the body carries the name.
    pub fn send_event_to(&mut self, chat_id: ChatId, event: EventMessage) -> Option<MessageId> {
        let id = self.send_typed_to(chat_id, MessageKind::Event, &event.name, None, false)?;
        if let Some(message) = self.messages.iter_mut().find(|m| m.id == id) {
            message.event = Some(event);
        }
        Some(id)
    }

    /// Casts or changes my vote on a poll, the core
    /// `apply_vote` rule whole (single-choice moves or
    /// retracts, multiple toggles). `false` for an
    /// unknown id, a non-poll, or an option the poll
    /// does not carry.
    pub fn vote_poll(&mut self, id: MessageId, option: usize) -> bool {
        let Some(message) = self.messages.iter_mut().find(|m| m.id == id) else {
            return false;
        };
        let Some(poll) = &mut message.poll else {
            return false;
        };
        if option >= poll.options.len() {
            return false;
        }
        let (options, my_votes) =
            core::rich::apply_vote(&poll.options, &poll.my_votes, poll.multiple, option);
        poll.options = options;
        poll.my_votes = my_votes;
        true
    }

    /// Answers an event, or updates my guest count with
    /// a Going answer: my old answer leaves its bucket,
    /// the new one joins, the egui local apply. `false`
    /// for an unknown id or a non-event.
    pub fn respond_event(&mut self, id: MessageId, response: EventRsvp, guests: i32) -> bool {
        let Some(message) = self.messages.iter_mut().find(|m| m.id == id) else {
            return false;
        };
        let Some(event) = &mut message.event else {
            return false;
        };
        if event.canceled {
            return false;
        }
        match event.my_rsvp {
            Some(EventRsvp::Going) => event.going = event.going.saturating_sub(1),
            Some(EventRsvp::Maybe) => event.maybe = event.maybe.saturating_sub(1),
            Some(EventRsvp::NotGoing) => {
                event.not_going = event.not_going.saturating_sub(1);
            }
            None => {}
        }
        match response {
            EventRsvp::Going => event.going += 1,
            EventRsvp::Maybe => event.maybe += 1,
            EventRsvp::NotGoing => event.not_going += 1,
        }
        event.my_rsvp = Some(response);
        event.my_guests = guests.max(0);
        true
    }

    /// Replaces an event's fields whole (an edit or a
    /// cancellation), keeping my answer, guest count and
    /// the tallies the ballots already earned, the egui
    /// `apply_event_edit` keep rule. `false` for an
    /// unknown id or a non-event.
    pub fn edit_event(&mut self, id: MessageId, fields: EventMessage) -> bool {
        let Some(message) = self.messages.iter_mut().find(|m| m.id == id) else {
            return false;
        };
        let Some(event) = &mut message.event else {
            return false;
        };
        let kept = (event.my_rsvp, event.my_guests, event.going, event.maybe, event.not_going);
        *event = fields;
        (event.my_rsvp, event.my_guests, event.going, event.maybe, event.not_going) = kept;
        message.body = event.name.clone();
        true
    }

    /// Records an incoming voice note as played here.
    /// `false` for an unknown id.
    pub fn mark_voice_played(&mut self, id: MessageId) -> bool {
        match self.messages.iter_mut().find(|m| m.id == id) {
            Some(message) => {
                message.voice_played = true;
                true
            }
            None => false,
        }
    }

    /// Files an outgoing voice note with the length and
    /// waveform the recording measured, the demo send.
    pub fn send_voice_to(
        &mut self,
        chat_id: ChatId,
        secs: u32,
        waveform: Option<Arc<[u8]>>,
    ) -> Option<MessageId> {
        let id = self.send_typed_to(chat_id, MessageKind::Voice, "", None, false)?;
        if let Some(message) = self.messages.iter_mut().find(|m| m.id == id) {
            message.voice_secs = secs;
            message.voice_waveform = waveform;
        }
        Some(id)
    }

    /// Deletes a message and recomputes the chat's activity from what
    /// remains, so list order and preview never point at a ghost.
    pub fn delete_message(&mut self, id: MessageId) -> bool {
        let Some(position) = self.messages.iter().position(|m| m.id == id) else {
            return false;
        };
        let chat_id = self.messages[position].chat_id;
        self.messages.remove(position);
        // Activity and the roster preview recompute
        // from what remains, so neither points at the
        // deleted ghost; nothing remaining clears the
        // preview whole.
        let last = self.last_message(chat_id).map(|message| {
            (
                message.sent_at,
                message.preview(),
                match &message.sender {
                    Sender::Other(sender) => Some(sender.clone()),
                    Sender::Me => None,
                },
            )
        });
        if let Some(chat) = self.chat_mut(chat_id) {
            match last {
                Some((sent_at, preview, sender)) => {
                    chat.last_activity = sent_at;
                    chat.preview = preview;
                    chat.preview_sender = sender;
                }
                None => {
                    chat.preview.clear();
                    chat.preview_sender = None;
                }
            }
        }
        true
    }

    /// Clears one chat's messages, keeping starred ones
    /// when `keep_starred` stands, the clear confirmation's
    /// checkbox rule. The chat row, its settings and its
    /// draft stay. `false` for an unknown chat.
    pub fn clear_chat(&mut self, id: ChatId, keep_starred: bool) -> bool {
        if self.chat(id).is_none() {
            return false;
        }
        self.messages.retain(|m| m.chat_id != id || (keep_starred && m.starred));
        // The roster preview leaves with the cleared
        // messages, the egui demo clear settlement,
        // even when a starred survivor stays.
        if let Some(chat) = self.chat_mut(id) {
            chat.preview.clear();
            chat.preview_sender = None;
        }
        true
    }

    /// Deletes one chat whole: row, messages, draft and
    /// selection. `false` for an unknown chat.
    pub fn delete_chat(&mut self, id: ChatId) -> bool {
        if self.chat(id).is_none() {
            return false;
        }
        let gone: Vec<MessageId> =
            self.messages.iter().filter(|m| m.chat_id == id).map(|m| m.id).collect();
        self.chats.retain(|chat| chat.id != id);
        self.messages.retain(|m| m.chat_id != id);
        self.drafts.remove(&id);
        for label in &mut self.labels {
            label.chat_ids.retain(|chat_id| *chat_id != id);
            label.message_ids.retain(|message_id| !gone.contains(message_id));
        }
        if self.selected_chat == Some(id) {
            self.selected_chat = None;
        }
        true
    }

    /// Adds one broadcast-list chat row, the demo
    /// counterpart of a list the phone created. The name
    /// stands as given; an empty name adds nothing.
    pub fn add_broadcast_chat(&mut self, name: &str) -> Option<ChatId> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let id = ChatId(self.chats.iter().map(|chat| chat.id.0).max().unwrap_or(0) + 1);
        let at = self.tick();
        self.chats.push(Chat::new(id.0, name, ChatKind::Broadcast, "", at));
        Some(id)
    }

    /// Renames one chat row in place. `false` for an
    /// unknown chat or an empty name.
    pub fn rename_chat(&mut self, id: ChatId, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        match self.chats.iter_mut().find(|chat| chat.id == id) {
            Some(chat) => {
                chat.name = name.to_owned();
                true
            }
            None => false,
        }
    }

    /// Every message sent on one epoch day, oldest first:
    /// the date-filtered search's day half, query or not.
    #[must_use]
    pub fn messages_on_day(&self, day: i64) -> Vec<&Message> {
        let mut hits: Vec<&Message> = self
            .messages
            .iter()
            .filter(|message| message.sent_at.div_euclid(MINUTES_PER_DAY) == day)
            .collect();
        hits.sort_by_key(|message| (message.sent_at, message.id));
        hits
    }

    // -- status --------------------------------------------------------------

    /// Unseen first, muted authors last, newest first within each group.
    #[must_use]
    pub fn statuses(&self) -> Vec<&StatusUpdate> {
        let mut statuses: Vec<&StatusUpdate> = self.statuses.iter().collect();
        statuses.sort_by(|a, b| {
            a.author_muted
                .cmp(&b.author_muted)
                .then_with(|| a.seen.cmp(&b.seen))
                .then_with(|| b.posted_at.cmp(&a.posted_at))
                .then_with(|| a.id.cmp(&b.id))
        });
        statuses
    }

    /// This account's own status updates, newest first,
    /// apart from the feed: the native My status surface
    /// reads these, the feed never contains them.
    #[must_use]
    pub fn own_statuses(&self) -> Vec<&StatusUpdate> {
        let mut own: Vec<&StatusUpdate> = self.own_statuses.iter().collect();
        own.sort_by(|a, b| b.posted_at.cmp(&a.posted_at).then_with(|| a.id.cmp(&b.id)));
        own
    }

    #[must_use]
    pub fn unseen_status_count(&self) -> usize {
        self.statuses.iter().filter(|status| !status.seen && !status.author_muted).count()
    }

    pub fn mark_status_seen(&mut self, id: StatusId) -> bool {
        match self.statuses.iter_mut().find(|s| s.id == id) {
            Some(status) => {
                status.seen = true;
                true
            }
            None => false,
        }
    }

    // -- channels and communities -------------------------------------------

    #[must_use]
    /// Sets or clears my reaction on one feed status.
    /// `false` for an unknown id or an own update, which
    /// native never reacts to.
    pub fn set_status_reaction(&mut self, id: StatusId, reaction: Option<char>) -> bool {
        match self.statuses.iter_mut().find(|status| status.id == id) {
            Some(status) => {
                status.my_reaction = reaction;
                true
            }
            None => false,
        }
    }

    /// Replies to one feed status: the outgoing text
    /// lands in the author's direct chat, the local echo
    /// the egui demo reply files. An author with no chat
    /// yet gains the direct chat a reply starts, the way
    /// the real client opens one. `None` for an unknown
    /// or own status, or a blank reply.
    pub fn reply_to_status(&mut self, id: StatusId, body: &str) -> Option<(ChatId, MessageId)> {
        let body = body.trim();
        if body.is_empty() {
            return None;
        }
        let author = self
            .statuses
            .iter()
            .find(|status| status.id == id)
            .map(|status| status.author.clone())?;
        let chat_id = match self
            .chats
            .iter()
            .find(|chat| chat.kind == ChatKind::Direct && chat.name == author)
        {
            Some(chat) => chat.id,
            None => {
                let chat_id = self.next_chat_id();
                let at = self.tick();
                self.chats.push(Chat::new(chat_id.0, &author, ChatKind::Direct, "", at));
                chat_id
            }
        };
        let message_id = self.send_message_to(chat_id, body)?;
        Some((chat_id, message_id))
    }

    /// The standing status-privacy record.
    #[must_use]
    pub fn status_audience(&self) -> &StatusAudience {
        &self.status_audience
    }

    /// Writes the status-privacy record: mode and list
    /// whole, each cross-post flag only when named, so an
    /// audience edit never resets cross-posting.
    pub fn set_status_audience(
        &mut self,
        mode: StatusAudienceMode,
        list: Vec<String>,
        share_facebook: Option<bool>,
        share_instagram: Option<bool>,
    ) {
        self.status_audience.mode = mode;
        self.status_audience.list = list;
        if let Some(on) = share_facebook {
            self.status_audience.share_facebook = on;
        }
        if let Some(on) = share_instagram {
            self.status_audience.share_instagram = on;
        }
    }

    /// Mutes or unmutes one author's status updates by
    /// address. `false` when no feed status names that
    /// author, so the caller refuses instead of filing a
    /// mute nobody stands behind.
    pub fn set_status_author_muted(&mut self, author_address: &str, muted: bool) -> bool {
        let mut known = false;
        for status in &mut self.statuses {
            if status.author_address == author_address {
                status.author_muted = muted;
                known = true;
            }
        }
        known
    }

    /// Posts one of my own status updates at the demo
    /// clock and answers it whole, the local post the
    /// egui demo composer files. The id is fresh past
    /// every standing status, feed and mine alike.
    pub fn post_own_status(
        &mut self,
        kind: StatusKind,
        caption: String,
        media_bytes: Option<PhotoBytes>,
        thumbnail: Option<PhotoBytes>,
    ) -> StatusUpdate {
        let id = self
            .statuses
            .iter()
            .chain(&self.own_statuses)
            .map(|status| status.id.0)
            .max()
            .unwrap_or(0)
            + 1;
        let posted_at = self.tick();
        let video_source = match (&kind, &media_bytes) {
            (StatusKind::Video { .. }, Some(bytes)) => {
                Some(StatusVideoSource::Bytes(bytes.clone()))
            }
            _ => None,
        };
        let status = StatusUpdate {
            id: StatusId(id),
            author: "You".to_owned(),
            author_address: "You".to_owned(),
            kind,
            caption,
            media_bytes,
            thumbnail,
            media_fetch: StatusMediaFetch::Ready,
            video_source,
            reactions: Vec::new(),
            viewers: Vec::new(),
            posted_at,
            seen: true,
            author_muted: false,
            own: true,
            my_reaction: None,
        };
        self.own_statuses.push(status.clone());
        status
    }

    /// Deletes one of my own status updates. `false` for
    /// an id no own update carries: a feed status is
    /// never deletable here.
    pub fn delete_own_status(&mut self, id: StatusId) -> bool {
        let before = self.own_statuses.len();
        self.own_statuses.retain(|status| status.id != id);
        self.own_statuses.len() != before
    }

    pub fn channels(&self) -> &[Channel] {
        &self.channels
    }

    #[must_use]
    pub fn channel_unread_count(&self) -> u32 {
        self.channels
            .iter()
            .filter(|channel| !channel.muted)
            .map(|channel| channel.unread_count)
            .sum()
    }

    pub fn mark_channel_read(&mut self, id: ChannelId) -> bool {
        match self.channels.iter_mut().find(|c| c.id == id) {
            Some(channel) => {
                channel.unread_count = 0;
                true
            }
            None => false,
        }
    }

    pub fn toggle_channel_muted(&mut self, id: ChannelId) -> bool {
        match self.channels.iter_mut().find(|c| c.id == id) {
            Some(channel) => {
                channel.muted = !channel.muted;
                true
            }
            None => false,
        }
    }

    #[must_use]
    /// Follows or unfollows one channel. `false` for an
    /// unknown id.
    pub fn set_channel_following(&mut self, id: ChannelId, following: bool) -> bool {
        match self.channels.iter_mut().find(|channel| channel.id == id) {
            Some(channel) => {
                channel.following = following;
                // Admin and owner standings survive a follow
                // write; only the guest/follower line moves.
                if !channel.role.can_post() {
                    channel.role =
                        if following { ChannelRole::Follower } else { ChannelRole::Guest };
                }
                true
            }
            None => false,
        }
    }

    /// Mutable channel rows, for the backend adapter
    /// applying a confirmed channel write to its model.
    pub fn channels_mut(&mut self) -> &mut [Channel] {
        &mut self.channels
    }

    /// The channel's standing posts. The demo model
    /// carries the last post only, so the stream is that
    /// one post, never an invented history behind it; an
    /// unknown or post-less channel reads empty.
    #[must_use]
    pub fn channel_posts(&self, id: ChannelId) -> Vec<ChannelPost> {
        let Some(channel) = self.channels.iter().find(|channel| channel.id == id) else {
            return Vec::new();
        };
        if channel.last_post.is_empty() {
            return Vec::new();
        }
        vec![ChannelPost {
            id: format!("{}-post", channel.id.0),
            kind: ChannelPostKind::Text,
            body: channel.last_post.clone(),
            sent_at: channel.last_activity,
            media_bytes: None,
            duration_secs: 0,
            document_name: None,
            // My reaction and its tally live in the demo
            // backend's one channel record, folded in by
            // its `channel_posts`; the model carries none.
            reactions: Vec::new(),
            my_reaction: None,
            poll: None,
            views: None,
            edited: false,
        }]
    }

    /// Creates a channel locally, the demo counterpart of
    /// the wire `CreateChannel`: this account owns it, the
    /// row lands at the head of the list muted like the
    /// egui demo create files it, and no post stands behind
    /// it yet. `None` for a blank name.
    pub fn create_channel(&mut self, name: &str, description: &str) -> Option<ChannelId> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let id = ChannelId(self.channels.iter().map(|channel| channel.id.0).max().unwrap_or(0) + 1);
        let at = self.tick();
        self.channels.insert(
            0,
            Channel {
                id,
                name: name.to_owned(),
                description: description.trim().to_owned(),
                following: true,
                role: ChannelRole::Owner,
                followers: 0,
                verified: false,
                unread_count: 0,
                muted: true,
                follower_muted: false,
                favorite: false,
                blocked: false,
                invite_code: None,
                chat_id: None,
                created_at: at,
                last_post: String::new(),
                last_activity: at,
            },
        );
        Some(id)
    }

    /// Rewrites the standing post named by `post_id`, the
    /// demo counterpart of the wire `EditChannelUpdate`.
    /// `false` for an unknown channel or post.
    pub fn edit_channel_post(&mut self, id: ChannelId, post_id: &str, text: &str) -> bool {
        match self.channels.iter_mut().find(|channel| channel.id == id) {
            Some(channel)
                if !channel.last_post.is_empty() && post_id == format!("{}-post", channel.id.0) =>
            {
                channel.last_post = text.to_owned();
                true
            }
            _ => false,
        }
    }

    /// Deletes the standing post named by `post_id`
    /// (the id [`DemoModel::channel_posts`] minted).
    /// `false` for an unknown channel or post.
    pub fn delete_channel_post(&mut self, id: ChannelId, post_id: &str) -> bool {
        match self.channels.iter_mut().find(|channel| channel.id == id) {
            Some(channel)
                if !channel.last_post.is_empty() && post_id == format!("{}-post", channel.id.0) =>
            {
                channel.last_post.clear();
                true
            }
            _ => false,
        }
    }

    pub fn communities(&self) -> &[Community] {
        &self.communities
    }

    pub fn mark_community_read(&mut self, id: CommunityId) -> bool {
        match self.communities.iter_mut().find(|c| c.id == id) {
            Some(community) => {
                community.unread_count = 0;
                true
            }
            None => false,
        }
    }

    fn community_mut(&mut self, id: CommunityId) -> Option<&mut Community> {
        self.communities.iter_mut().find(|c| c.id == id)
    }

    fn next_chat_id(&self) -> ChatId {
        let from_chats = self.chats.iter().map(|chat| chat.id.0).max().unwrap_or(0);
        let from_other = self
            .communities
            .iter()
            .flat_map(|community| community.other_groups.iter().map(|group| group.id.0))
            .max()
            .unwrap_or(0);
        ChatId(from_chats.max(from_other) + 1)
    }

    /// Creates a community locally, the demo counterpart of
    /// the wire `CreateCommunity`: the announcement group
    /// is a real roster chat under the community's name,
    /// this account admins it, and the community lands at
    /// the head of the list. `None` for a blank name.
    pub fn create_community(
        &mut self,
        name: &str,
        description: Option<&str>,
    ) -> Option<CommunityId> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let chat_id = self.next_chat_id();
        let at = self.tick();
        let mut announcement = Chat::new(chat_id.0, name, ChatKind::Group, "", at);
        announcement.subtitle = "Announcements".to_owned();
        self.chats.push(announcement);
        let id = CommunityId(
            self.communities.iter().map(|community| community.id.0).max().unwrap_or(0) + 1,
        );
        let mut community = Community::bare(id, name.to_owned());
        community.description =
            description.map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned);
        community.member_count = 1;
        community.announcement_chat = Some(chat_id);
        community.own_admin = true;
        community.last_activity = at;
        self.communities.insert(0, community);
        Some(id)
    }

    /// Creates a subgroup inside a community: a real group
    /// chat filed under it. `None` for an unknown
    /// community or a blank name.
    pub fn create_community_subgroup(&mut self, id: CommunityId, name: &str) -> Option<ChatId> {
        let name = name.trim();
        if name.is_empty() || self.community_mut(id).is_none() {
            return None;
        }
        let chat_id = self.next_chat_id();
        let at = self.tick();
        self.chats.push(Chat::new(chat_id.0, name, ChatKind::Group, "", at));
        if let Some(community) = self.community_mut(id) {
            community.groups.push(chat_id);
            community.last_activity = at;
        }
        Some(chat_id)
    }

    /// Creates a group chat from picked direct chats: the
    /// subtitle names the participants and You, the seeded
    /// groups' form. `None` for a blank subject or a pick
    /// that is not a direct chat.
    pub fn create_group(&mut self, name: &str, participants: &[ChatId]) -> Option<ChatId> {
        let name = name.trim();
        if name.is_empty() || participants.is_empty() {
            return None;
        }
        let mut names = Vec::new();
        for id in participants {
            let chat = self.chat(*id)?;
            if chat.kind != ChatKind::Direct {
                return None;
            }
            names.push(chat.name.clone());
        }
        names.push("You".to_owned());
        let chat_id = self.next_chat_id();
        let at = self.tick();
        let mut chat = Chat::new(chat_id.0, name, ChatKind::Group, &names.join(", "), at);
        chat.last_activity = at;
        self.chats.push(chat);
        Some(chat_id)
    }

    /// Joins a not-yet-joined subgroup: it becomes a roster
    /// group chat under the community. `false` when the
    /// group is not joinable here.
    pub fn join_community_group(&mut self, id: CommunityId, group: ChatId) -> bool {
        let Some(community) = self.community_mut(id) else {
            return false;
        };
        let Some(at) = community.other_groups.iter().position(|other| other.id == group) else {
            return false;
        };
        let other = community.other_groups.remove(at);
        community.groups.push(group);
        let at = self.tick();
        let mut chat = Chat::new(group.0, &other.name, ChatKind::Group, "", at);
        chat.last_activity = at;
        self.chats.push(chat);
        true
    }

    /// Links an existing group into a community. `false`
    /// for an unknown community, a non-group chat, or a
    /// group already filed under a community.
    pub fn link_community_group(&mut self, id: CommunityId, group: ChatId) -> bool {
        let is_group = self.chat(group).is_some_and(|chat| chat.is_group());
        let filed = self.communities.iter().any(|community| {
            community.groups.contains(&group) || community.announcement_chat == Some(group)
        });
        if !is_group || filed {
            return false;
        }
        let Some(community) = self.community_mut(id) else {
            return false;
        };
        community.groups.push(group);
        community.link_candidates.retain(|candidate| *candidate != group);
        true
    }

    /// Unlinks a subgroup; the group survives standalone.
    pub fn unlink_community_group(&mut self, id: CommunityId, group: ChatId) -> bool {
        let Some(community) = self.community_mut(id) else {
            return false;
        };
        let before = community.groups.len();
        community.groups.retain(|filed| *filed != group);
        if community.groups.len() == before {
            return false;
        }
        if !community.link_candidates.contains(&group) {
            community.link_candidates.push(group);
        }
        true
    }

    /// Removes a member from the whole community.
    pub fn remove_community_member(&mut self, id: CommunityId, address: &str) -> bool {
        let Some(community) = self.community_mut(id) else {
            return false;
        };
        let before = community.members.len();
        community.members.retain(|member| member.address != address);
        if community.members.len() == before {
            return false;
        }
        community.member_count = community.member_count.saturating_sub(1);
        true
    }

    /// Promotes or demotes a community member.
    pub fn set_community_member_admin(
        &mut self,
        id: CommunityId,
        address: &str,
        admin: bool,
    ) -> bool {
        let Some(community) = self.community_mut(id) else {
            return false;
        };
        match community.members.iter_mut().find(|member| member.address == address) {
            Some(member) => {
                member.admin = admin;
                true
            }
            None => false,
        }
    }

    /// Fetches (or resets) the demo invite link. The link
    /// is a labelled demo fixture, never a real invite:
    /// it names the demo community and a reset generation.
    pub fn fetch_community_invite(&mut self, id: CommunityId, reset: bool) -> Option<String> {
        let community = self.community_mut(id)?;
        if reset || community.invite_link.is_none() {
            let generation = community
                .invite_link
                .as_deref()
                .and_then(|link| link.rsplit('-').next())
                .and_then(|tail| tail.parse::<u32>().ok())
                .map_or(1, |generation| generation + 1);
            community.invite_link =
                Some(format!("https://chat.whatsapp.com/demo-community-{}-{generation}", id.0));
        }
        community.invite_link.clone()
    }

    /// Deactivates a community: subgroups survive as
    /// ordinary groups, the announcement chat goes away.
    pub fn deactivate_community(&mut self, id: CommunityId) -> bool {
        let Some(at) = self.communities.iter().position(|community| community.id == id) else {
            return false;
        };
        let community = self.communities.remove(at);
        if let Some(chat_id) = community.announcement_chat {
            self.chats.retain(|chat| chat.id != chat_id);
            self.messages.retain(|message| message.chat_id != chat_id);
            if self.selected_chat == Some(chat_id) {
                self.selected_chat = None;
            }
        }
        true
    }

    /// Leaves a community: it drops out of the list and
    /// its announcement chat is archived, the leave-group
    /// rule applied to the parent group.
    pub fn exit_community(&mut self, id: CommunityId) -> bool {
        let Some(at) = self.communities.iter().position(|community| community.id == id) else {
            return false;
        };
        let community = self.communities.remove(at);
        if let Some(chat_id) = community.announcement_chat {
            let _ = self.set_archived(chat_id, true);
        }
        true
    }

    // -- calls ---------------------------------------------------------------

    /// Most recent call first.
    #[must_use]
    pub fn calls(&self) -> Vec<&Call> {
        let mut calls: Vec<&Call> = self.calls.iter().collect();
        calls.sort_by(|a, b| b.started_at.cmp(&a.started_at).then_with(|| a.id.cmp(&b.id)));
        calls
    }

    #[must_use]
    pub fn missed_call_count(&self) -> usize {
        self.calls.iter().filter(|call| call.direction == CallDirection::Missed).count()
    }

    // -- labels --------------------------------------------------------------

    /// Labels by name, case-folded with the raw name
    /// breaking ties, the egui list order.
    #[must_use]
    pub fn labels(&self) -> Vec<&Label> {
        let mut labels: Vec<&Label> = self.labels.iter().collect();
        labels.sort_by(|a, b| {
            a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.name.cmp(&b.name))
        });
        labels
    }

    /// Creates or renames/recolors one label, associations
    /// untouched. An existing id edits in place; a new id
    /// files with no chats yet.
    pub fn save_label(&mut self, id: &str, name: &str, color: i32) {
        match self.labels.iter_mut().find(|label| label.id == id) {
            Some(label) => {
                label.name = name.to_owned();
                label.color = color;
            }
            None => self.labels.push(Label {
                id: id.to_owned(),
                name: name.to_owned(),
                color,
                chat_ids: Vec::new(),
                message_ids: Vec::new(),
                predefined_id: None,
                list_type: None,
            }),
        }
    }

    /// Stamps one label a custom list (`list_type` 5),
    /// the egui lists-create local stamp: the wire save
    /// carries no kind, so the created entry says so
    /// itself until a sync echo classifies it.
    pub fn stamp_custom_list(&mut self, id: &str) {
        if let Some(label) = self.labels.iter_mut().find(|label| label.id == id) {
            label.list_type = Some(5);
        }
    }

    /// Deletes one label and its associations; the chats
    /// keep existing. `false` for an unknown id.
    pub fn delete_label(&mut self, id: &str) -> bool {
        let before = self.labels.len();
        self.labels.retain(|label| label.id != id);
        if self.label_filter.as_deref() == Some(id) {
            self.label_filter = None;
        }
        self.labels.len() != before
    }

    /// Adds or removes one chat association. `false` for
    /// an unknown label or chat; setting the standing
    /// value still answers `true`.
    pub fn set_chat_label(&mut self, label_id: &str, chat_id: ChatId, labeled: bool) -> bool {
        if self.chat(chat_id).is_none() {
            return false;
        }
        let Some(label) = self.labels.iter_mut().find(|label| label.id == label_id) else {
            return false;
        };
        if labeled {
            if !label.chat_ids.contains(&chat_id) {
                label.chat_ids.push(chat_id);
            }
        } else {
            label.chat_ids.retain(|id| *id != chat_id);
        }
        true
    }

    /// Adds or removes one message association. `false`
    /// for an unknown label or message; setting the
    /// standing value still answers `true`.
    pub fn set_message_label(
        &mut self,
        label_id: &str,
        message_id: MessageId,
        labeled: bool,
    ) -> bool {
        if self.message(message_id).is_none() {
            return false;
        }
        let Some(label) = self.labels.iter_mut().find(|label| label.id == label_id) else {
            return false;
        };
        if labeled {
            if !label.message_ids.contains(&message_id) {
                label.message_ids.push(message_id);
            }
        } else {
            label.message_ids.retain(|id| *id != message_id);
        }
        true
    }

    // -- settings --------------------------------------------------------------

    pub fn toggle_theme(&mut self) {
        self.settings.theme = match self.settings.theme {
            Theme::Dark => Theme::Light,
            Theme::Light => Theme::Dark,
        };
    }
}

/// `HH:MM` clock label for a wall-clock minute value.
#[must_use]
pub fn format_clock(minutes: i64) -> String {
    let minute_of_day = minutes.rem_euclid(MINUTES_PER_DAY);
    format!("{:02}:{:02}", minute_of_day / 60, minute_of_day % 60)
}

/// Civil date (year, month, day) for a wall-minute
/// value, Hinnant's civil-from-days on the model's
/// local grid: the event card's calendar tile and when
/// line and the edit form's date fields read it.
#[must_use]
pub fn civil_from_wall_minutes(minutes: i64) -> (i64, u32, u32) {
    let z = minutes.div_euclid(MINUTES_PER_DAY) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// The event form's strict text fields for one
/// wall-minute instant, `YYYY-MM-DD` and `HH:MM`, the
/// egui `fmt_event_form_fields` on the model grid.
#[must_use]
pub fn event_form_fields(wall_minutes: i64) -> (String, String) {
    let (y, m, d) = civil_from_wall_minutes(wall_minutes);
    (format!("{y:04}-{m:02}-{d:02}"), format_clock(wall_minutes))
}

/// Relative day label against `now`, for chat rows and date dividers.
#[must_use]
pub fn format_day_label(minutes: i64, now: i64) -> String {
    let days_ago = now.div_euclid(MINUTES_PER_DAY) - minutes.div_euclid(MINUTES_PER_DAY);
    match days_ago {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        _ => format!("Day {}", minutes.div_euclid(MINUTES_PER_DAY)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visible_ids(model: &DemoModel) -> Vec<u32> {
        model.visible_chats().iter().map(|chat| chat.id.0).collect()
    }

    #[test]
    fn demo_is_deterministic() {
        assert_eq!(DemoModel::demo(), DemoModel::demo());
        assert_eq!(DemoModel::default(), DemoModel::demo());
    }

    #[test]
    fn meta_ai_flag_comes_from_the_address_not_the_name() {
        assert!(is_meta_ai_jid("867051314767696@bot"));
        assert!(is_meta_ai_jid(META_AI_CLASSIC_JID));
        // A lookalike contact and the classic number's
        // neighbour are ordinary direct chats.
        assert!(!is_meta_ai_jid("10000000001@s.whatsapp.net"));
        assert!(!is_meta_ai_jid("13135550003@s.whatsapp.net"));
        assert!(!is_meta_ai_jid("120207000000000000@g.us"));
        // Only the labelled demo fixture carries the flag.
        let model = DemoModel::demo();
        let flagged: Vec<u32> =
            model.chats().iter().filter(|chat| chat.meta_ai).map(|chat| chat.id.0).collect();
        assert_eq!(flagged, vec![8]);
    }

    #[test]
    fn visible_chats_pin_first_then_recent_and_hide_archived() {
        let model = DemoModel::demo();
        // Pinned: Alya (18:40), Studio (17:05). Then the demo
        // Meta AI fixture (18:41), Bimo, Citra, Keluarga,
        // Sinta by activity. Dimas is archived and hidden.
        assert_eq!(visible_ids(&model), vec![1, 2, 8, 3, 4, 5, 7]);
        assert_eq!(model.archived_count(), 1);
    }

    #[test]
    fn channel_and_broadcast_are_their_own_kinds() {
        let channel = Chat::new(20, "Updates", ChatKind::Channel, "", 0);
        let broadcast = Chat::new(21, "Family list", ChatKind::Broadcast, "", 0);
        assert!(channel.is_channel() && !channel.is_group() && !channel.is_broadcast());
        assert!(broadcast.is_broadcast() && !broadcast.is_group() && !broadcast.is_channel());
        // The Groups chip is groups only, the native set:
        // neither a channel nor a broadcast list joins it.
        // The broadcast list still rides the All list; the
        // channel lives in the Channels list and passes
        // no chat-list filter, the egui rule, until it
        // stands archived in its state folder.
        assert!(!ChatFilter::Groups.matches(&channel));
        assert!(!ChatFilter::Groups.matches(&broadcast));
        assert!(!ChatFilter::All.matches(&channel));
        assert!(!ChatFilter::Unread.matches(&channel));
        assert!(!ChatFilter::Favorites.matches(&channel));
        assert!(!ChatFilter::Archived.matches(&channel));
        assert!(ChatFilter::All.matches(&broadcast));
        let mut archived_channel = channel.clone();
        archived_channel.archived = true;
        assert!(ChatFilter::Archived.matches(&archived_channel));
        assert!(!ChatFilter::All.matches(&archived_channel));
    }

    #[test]
    fn archived_count_counts_the_destination_not_the_locked_folder() {
        // The count is the size of the list it labels:
        // the archived demo chat counts while it stands
        // in the destination and stops counting once it
        // joins the locked folder, which owns it then.
        let mut model = DemoModel::demo();
        model.set_filter(ChatFilter::Archived);
        assert_eq!(model.archived_count(), model.visible_chats().len());
        assert!(model.set_locked(ChatId(6), true));
        assert_eq!(model.archived_count(), 0);
        assert!(model.visible_chats().is_empty());
        assert!(model.set_locked(ChatId(6), false));
        assert_eq!(model.archived_count(), 1);
    }

    #[test]
    fn filters_match_native_chips() {
        let mut model = DemoModel::demo();
        model.set_filter(ChatFilter::Unread);
        assert_eq!(visible_ids(&model), vec![1, 2, 4, 5, 7]);
        model.set_filter(ChatFilter::Favorites);
        assert_eq!(visible_ids(&model), vec![1, 3]);
        model.set_filter(ChatFilter::Groups);
        assert_eq!(visible_ids(&model), vec![2, 5]);
        model.set_filter(ChatFilter::Archived);
        assert_eq!(visible_ids(&model), vec![6]);
    }

    #[test]
    fn search_matches_name_and_message_body_case_insensitively() {
        let mut model = DemoModel::demo();
        model.set_search_query("  ALYA ");
        assert_eq!(visible_ids(&model), vec![1]);
        model.set_search_query("virtual list");
        assert_eq!(visible_ids(&model), vec![2]);
        model.set_search_query("no such text");
        assert!(model.visible_chats().is_empty());
        model.clear_search();
        assert_eq!(visible_ids(&model).len(), 7);
    }

    #[test]
    fn plain_search_surfaces_archived_and_matches_word_by_word() {
        // The egui `filter_chats` rule whole: a typed
        // query on the plain list finds the archived
        // chat by title (the Archived panel carries no
        // search control), word by word in any order
        // across title, preview and preview sender,
        // while the unsearched list and a kind-filtered
        // search still hide it, and a locked or channel
        // row never surfaces here.
        let mut model = DemoModel::demo();
        model.set_search_query("saputra dimas");
        assert_eq!(visible_ids(&model), vec![6], "archived title, reversed words");
        model.set_search_query("dimas studio");
        assert_eq!(visible_ids(&model), vec![6], "title plus preview word");
        model.set_filter(ChatFilter::Unread);
        model.set_search_query("dimas");
        assert!(model.visible_chats().is_empty(), "a kind-filtered search hides archived");
        model.set_filter(ChatFilter::All);
        assert!(model.set_locked(ChatId(6), true));
        assert!(model.visible_chats().is_empty(), "locked stays behind the folder");
        assert!(model.set_locked(ChatId(6), false));
        assert_eq!(visible_ids(&model), vec![6]);
        model.clear_search();
        assert!(!visible_ids(&model).contains(&6), "unsearched All hides archived");
        // The preview sender is a search field: the
        // group preview names Citra, and a name plus a
        // preview word narrows to the one row.
        model.set_search_query("citra virtual");
        assert_eq!(visible_ids(&model), vec![2]);
        model.set_search_query("citra slicing");
        assert_eq!(visible_ids(&model), vec![2], "sender plus title word");
        // Sealed content never matches: a deleted or
        // view-once body is not a search field.
        let mut sealed = DemoModel::demo();
        let photo = sealed.messages.iter_mut().find(|m| m.id == MessageId(4)).unwrap();
        photo.view_once = true;
        sealed.set_search_query("hero slice");
        assert!(sealed.visible_chats().is_empty(), "view-once caption stays sealed");
        let reply = sealed.messages.iter_mut().find(|m| m.id == MessageId(5)).unwrap();
        reply.deleted = true;
        sealed.set_search_query("spike flag");
        assert!(sealed.visible_chats().is_empty(), "deleted body never matches");
    }

    #[test]
    fn search_messages_spans_chats_oldest_first() {
        let model = DemoModel::demo();
        let hits = model.search_messages("studio");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].chat_id, ChatId(6));
        assert!(model.search_messages("  ").is_empty());
    }

    #[test]
    fn select_chat_marks_read_and_rejects_unknown() {
        let mut model = DemoModel::demo();
        assert!(model.select_chat(ChatId(2)));
        assert_eq!(model.selected_chat(), Some(ChatId(2)));
        assert_eq!(model.chat(ChatId(2)).unwrap().unread_count, 0);
        assert!(!model.select_chat(ChatId(99)));
        assert_eq!(model.selected_chat(), Some(ChatId(2)));
    }

    #[test]
    fn mark_unread_keeps_existing_count() {
        let mut model = DemoModel::demo();
        assert!(model.mark_unread(ChatId(3)));
        assert_eq!(model.chat(ChatId(3)).unwrap().unread_count, 1);
        assert!(model.mark_unread(ChatId(5)));
        assert_eq!(model.chat(ChatId(5)).unwrap().unread_count, 12);
        assert!(!model.mark_unread(ChatId(99)));
    }

    #[test]
    fn badge_excludes_archived_muted_and_locked() {
        let mut model = DemoModel::demo();
        // Alya 2 + Studio 5 + Citra 1; Keluarga and Sinta are muted.
        assert_eq!(model.unread_badge_count(), 8);
        assert!(model.set_muted(ChatId(1), true));
        assert_eq!(model.unread_badge_count(), 6);
        assert!(model.toggle_muted(ChatId(1)));
        assert_eq!(model.unread_badge_count(), 8);
        assert!(!model.set_muted(ChatId(99), true));
        // A locked chat's unread stays behind the folder
        // gate instead of leaking onto the rail badge.
        assert!(model.set_locked(ChatId(2), true));
        assert_eq!(model.unread_badge_count(), 3);
    }

    #[test]
    fn archiving_selected_chat_clears_selection() {
        let mut model = DemoModel::demo();
        assert_eq!(model.selected_chat(), Some(ChatId(1)));
        assert!(model.toggle_archived(ChatId(1)));
        assert_eq!(model.selected_chat(), None);
        assert!(!visible_ids(&model).contains(&1));
        assert!(model.toggle_archived(ChatId(1)));
        assert!(visible_ids(&model).contains(&1));
    }

    #[test]
    fn pin_limit_is_enforced() {
        let mut model = DemoModel::demo();
        assert!(model.toggle_pinned(ChatId(3))); // third pin
        assert!(!model.toggle_pinned(ChatId(4))); // beyond the limit
        assert!(!model.chat(ChatId(4)).unwrap().pinned);
        assert!(model.toggle_pinned(ChatId(3))); // unpin frees a slot
        assert!(model.toggle_pinned(ChatId(4)));
        assert_eq!(visible_ids(&model)[..3], [1, 2, 4]);
    }

    #[test]
    fn send_message_trims_updates_preview_and_order() {
        let mut model = DemoModel::demo();
        let id = model.send_message_to(ChatId(7), "  On my way.  ").unwrap();
        let message = model.last_message(ChatId(7)).unwrap();
        assert_eq!(message.id, id);
        assert_eq!(message.body, "On my way.");
        assert_eq!(message.status, MessageStatus::Sent);
        assert_eq!(model.chat_preview(ChatId(7)).as_deref(), Some("On my way."));
        // Sinta is muted but not pinned, so she leads the unpinned rows.
        assert_eq!(visible_ids(&model), vec![1, 2, 7, 8, 3, 4, 5]);
        assert_eq!(model.chat(ChatId(7)).unwrap().unread_count, 0);
    }

    #[test]
    fn send_rejects_blank_unknown_and_unarchives() {
        let mut model = DemoModel::demo();
        assert_eq!(model.send_message_to(ChatId(1), "   "), None);
        assert_eq!(model.send_message_to(ChatId(99), "hello"), None);
        assert!(model.send_message_to(ChatId(6), "Back again.").is_some());
        assert!(!model.chat(ChatId(6)).unwrap().archived);
    }

    #[test]
    fn draft_round_trip_and_send_draft() {
        let mut model = DemoModel::demo();
        model.set_draft(ChatId(1), "half typed");
        model.set_draft(ChatId(3), "other chat");
        assert_eq!(model.draft(ChatId(1)), "half typed");
        assert!(model.send_draft().is_some());
        assert_eq!(model.draft(ChatId(1)), "");
        assert_eq!(model.draft(ChatId(3)), "other chat");
        assert_eq!(model.send_draft(), None);
        model.set_draft(ChatId(3), "");
        assert_eq!(model.draft(ChatId(3)), "");
    }

    #[test]
    fn receive_message_unread_only_when_not_open() {
        let mut model = DemoModel::demo();
        assert!(model.receive_message(ChatId(3), "Bimo Aditama", "Ping.").is_some());
        assert_eq!(model.chat(ChatId(3)).unwrap().unread_count, 1);
        // Alya is the open chat: no unread growth, message lands read.
        assert!(model.receive_message(ChatId(1), "Alya Prameswari", "Here.").is_some());
        assert_eq!(model.chat(ChatId(1)).unwrap().unread_count, 2);
        assert_eq!(model.last_message(ChatId(1)).unwrap().status, MessageStatus::Read);
        assert_eq!(model.receive_message(ChatId(99), "Ghost", "Boo."), None);
        assert_eq!(model.receive_message(ChatId(3), "Bimo Aditama", " "), None);
    }

    #[test]
    fn receive_respects_keep_archived_setting() {
        let mut model = DemoModel::demo();
        model.settings.keep_chats_archived = false;
        assert!(model.receive_message(ChatId(6), "Dimas Saputra", "Hi.").is_some());
        assert!(!model.chat(ChatId(6)).unwrap().archived);

        let mut model = DemoModel::demo();
        model.settings.keep_chats_archived = true;
        assert!(model.receive_message(ChatId(6), "Dimas Saputra", "Hi.").is_some());
        assert!(model.chat(ChatId(6)).unwrap().archived);
    }

    #[test]
    fn message_ids_stay_unique_and_clock_only_moves_forward() {
        let mut model = DemoModel::demo();
        let first = model.send_message("one").unwrap();
        let second = model.send_message("two").unwrap();
        assert!(second.0 > first.0);
        let now = model.now_minutes();
        model.advance_minutes(-30);
        assert_eq!(model.now_minutes(), now);
        model.advance_minutes(15);
        assert_eq!(model.now_minutes(), now + 15);
    }

    #[test]
    fn star_reaction_and_delete_transitions() {
        let mut model = DemoModel::demo();
        assert!(model.toggle_starred(MessageId(1)));
        assert!(model.messages_for(ChatId(1))[0].starred);
        // The demo tally stands at heart 2 (mine among
        // them) and thumbs up 1: clearing mine leaves
        // the other heart, picking thumbs up joins it.
        assert!(model.toggle_reaction(MessageId(3), "\u{2764}\u{fe0f}"));
        let cleared = &model.messages_for(ChatId(1))[2];
        assert_eq!(cleared.my_reaction, None);
        assert_eq!(
            cleared.reactions,
            vec![("\u{2764}\u{fe0f}".to_owned(), 1), ("\u{1f44d}".to_owned(), 1)]
        );
        assert!(model.toggle_reaction(MessageId(3), "\u{1f44d}"));
        let picked = &model.messages_for(ChatId(1))[2];
        assert_eq!(picked.my_reaction.as_deref(), Some("\u{1f44d}"));
        assert_eq!(
            picked.reactions,
            vec![("\u{2764}\u{fe0f}".to_owned(), 1), ("\u{1f44d}".to_owned(), 2)]
        );
        assert!(!model.toggle_starred(MessageId(99)));

        assert_eq!(model.chat_preview(ChatId(1)).as_deref(), Some("Video: the walkthrough clip"));
        assert!(model.delete_message(MessageId(13)));
        assert_eq!(
            model.chat_preview(ChatId(1)).as_deref(),
            Some("Ship it behind the spike flag first.")
        );
        assert!(model.delete_message(MessageId(5)));
        assert_eq!(model.chat_preview(ChatId(1)).as_deref(), Some("Photo: the new hero slice"));
        assert!(!model.delete_message(MessageId(5)));
    }

    #[test]
    fn reply_send_stamps_quote_and_refuses_foreign_target() {
        let mut model = DemoModel::demo();
        let id = model.send_reply_to(ChatId(1), "on it", Some(MessageId(3))).unwrap();
        let sent = model.message(id).unwrap();
        assert_eq!(sent.reply_to, Some(MessageId(3)));
        assert_eq!(sent.quoted_sender.as_deref(), Some("Alya Prameswari"));
        assert_eq!(sent.quoted_body.as_deref(), Some("And the pixel values stay exact."));
        // A target in another chat never rides, and the
        // refusal files nothing.
        let before = model.messages_for(ChatId(1)).len();
        assert_eq!(model.send_reply_to(ChatId(1), "wrong chat", Some(MessageId(6))), None);
        assert_eq!(model.messages_for(ChatId(1)).len(), before);
        assert_eq!(model.send_reply_to(ChatId(1), "gone", Some(MessageId(99))), None);
    }

    #[test]
    fn reply_quote_never_leaks_sealed_or_deleted_content() {
        let mut model = DemoModel::demo();
        // A view-once photo quotes by kind label alone,
        // its caption stays sealed.
        if let Some(photo) = model.message_mut(MessageId(4)) {
            photo.view_once = true;
            photo.body = "sealed caption".to_owned();
        }
        let id = model.send_reply_to(ChatId(1), "saw it", Some(MessageId(4))).unwrap();
        assert_eq!(model.message(id).unwrap().quoted_body.as_deref(), Some("Photo"));
        // A target deleted for everyone quotes the
        // placeholder, never the wiped body.
        assert!(model.delete_for_everyone(MessageId(3)));
        let id = model.send_reply_to(ChatId(1), "noted", Some(MessageId(3))).unwrap();
        assert_eq!(
            model.message(id).unwrap().quoted_body.as_deref(),
            Some("This message was deleted")
        );
        let tombstone = model.message(MessageId(3)).unwrap();
        assert!(tombstone.deleted && tombstone.body.is_empty() && tombstone.reactions.is_empty());
    }

    #[test]
    fn actor_reaction_tally_moves_and_clears() {
        let tally = vec![("\u{1f44d}".to_owned(), 2)];
        let moved = apply_actor_reaction(&tally, Some("\u{1f44d}"), "\u{1f602}");
        assert_eq!(moved, vec![("\u{1f44d}".to_owned(), 1), ("\u{1f602}".to_owned(), 1)]);
        let cleared = apply_actor_reaction(&moved, Some("\u{1f602}"), "");
        assert_eq!(cleared, vec![("\u{1f44d}".to_owned(), 1)]);
        assert_eq!(apply_actor_reaction(&tally, Some("\u{1f44d}"), "\u{1f44d}"), tally);
    }

    #[test]
    fn media_bytes_ride_the_message_and_view_once_never_paints() {
        let model = DemoModel::demo();
        let photo = model
            .messages_for(ChatId(1))
            .into_iter()
            .find(|message| message.kind == MessageKind::Image)
            .expect("demo dataset carries a photo");
        // The labelled demo bytes stand in the field the
        // live adapter fills from the wire thumbnail.
        assert_eq!(photo.paintable_media_bytes().map(|bytes| &bytes[..]), Some(DEMO_PHOTO_PNG));
        assert!(!photo.view_once);
        // Text carries no media bytes.
        let text = model.messages_for(ChatId(1))[0];
        assert!(text.media_bytes.is_none());
        assert!(text.paintable_media_bytes().is_none());
        // View-once never paints, even with bytes attached
        // by mistake: the gate, not the caller, decides.
        let mut once = photo.clone();
        once.view_once = true;
        assert!(once.media_bytes.is_some());
        assert!(once.paintable_media_bytes().is_none());
    }

    #[test]
    fn media_preview_labels() {
        let model = DemoModel::demo();
        assert_eq!(model.chat_preview(ChatId(4)).as_deref(), Some("Voice message: 0:42"));
        assert_eq!(model.chat_preview(ChatId(99)), None);
    }

    #[test]
    fn statuses_unseen_first_muted_last() {
        let mut model = DemoModel::demo();
        let order: Vec<u32> = model.statuses().iter().map(|s| s.id.0).collect();
        assert_eq!(order, vec![1, 2, 3, 4]);
        assert_eq!(model.unseen_status_count(), 2);
        assert!(model.mark_status_seen(StatusId(1)));
        assert_eq!(model.unseen_status_count(), 1);
        let order: Vec<u32> = model.statuses().iter().map(|s| s.id.0).collect();
        assert_eq!(order, vec![2, 1, 3, 4]);
        assert!(!model.mark_status_seen(StatusId(99)));
    }

    #[test]
    fn channels_communities_and_calls() {
        let mut model = DemoModel::demo();
        assert_eq!(model.channel_unread_count(), 2);
        assert!(model.toggle_channel_muted(ChannelId(1)));
        assert_eq!(model.channel_unread_count(), 0);
        assert!(model.mark_channel_read(ChannelId(1)));
        assert!(model.toggle_channel_muted(ChannelId(1)));
        assert_eq!(model.channel_unread_count(), 0);
        assert!(!model.mark_channel_read(ChannelId(99)));

        assert_eq!(model.communities()[0].unread_count, 4);
        assert!(model.mark_community_read(CommunityId(1)));
        assert_eq!(model.communities()[0].unread_count, 0);

        let order: Vec<u32> = model.calls().iter().map(|c| c.id.0).collect();
        assert_eq!(order, vec![1, 2, 3]);
        assert_eq!(model.missed_call_count(), 1);
    }

    #[test]
    fn community_actions_mutate_the_demo_structure() {
        let mut model = DemoModel::demo();
        // Create: announcement chat stands, creator admins.
        let id = model.create_community("Kelas Pagi", Some("Info kelas")).unwrap();
        let created = &model.communities()[0];
        assert_eq!(created.id, id);
        assert!(created.own_admin);
        let announcement = created.announcement_chat.unwrap();
        assert!(model.chat(announcement).is_some());
        assert!(model.create_community("  ", None).is_none());

        // Subgroup, link, unlink.
        let subgroup = model.create_community_subgroup(id, "Tugas").unwrap();
        assert!(model.communities()[0].groups.contains(&subgroup));
        assert!(model.link_community_group(CommunityId(1), ChatId(5)));
        assert!(!model.link_community_group(CommunityId(1), ChatId(5)));
        assert!(model.unlink_community_group(CommunityId(1), ChatId(5)));
        assert!(model
            .communities()
            .iter()
            .find(|community| community.id == CommunityId(1))
            .unwrap()
            .link_candidates
            .contains(&ChatId(5)));

        // Join a joinable subgroup of the seeded community.
        assert!(model.join_community_group(CommunityId(1), ChatId(201)));
        assert!(model.chat(ChatId(201)).is_some());
        assert!(!model.join_community_group(CommunityId(1), ChatId(201)));

        // Member admin change and removal.
        assert!(model.set_community_member_admin(CommunityId(1), "bimo@s.whatsapp.net", true));
        assert!(
            model
                .communities()
                .iter()
                .find(|community| community.id == CommunityId(1))
                .unwrap()
                .members
                .iter()
                .find(|member| member.address == "bimo@s.whatsapp.net")
                .unwrap()
                .admin
        );
        assert!(model.remove_community_member(CommunityId(1), "bimo@s.whatsapp.net"));
        assert!(!model.remove_community_member(CommunityId(1), "bimo@s.whatsapp.net"));

        // Invite fetch stands, reset mints a new generation.
        let first = model.fetch_community_invite(CommunityId(1), false).unwrap();
        assert_eq!(model.fetch_community_invite(CommunityId(1), false).unwrap(), first);
        let reset = model.fetch_community_invite(CommunityId(1), true).unwrap();
        assert_ne!(reset, first);

        // Deactivate drops the community and its
        // announcement chat; subgroups survive.
        assert!(model.deactivate_community(id));
        assert!(model.chat(announcement).is_none());
        assert!(model.chat(subgroup).is_some());

        // Exit drops the community.
        assert!(model.exit_community(CommunityId(2)));
        assert_eq!(model.communities().len(), 1);
    }

    #[test]
    fn settings_defaults_and_theme_toggle() {
        let mut model = DemoModel::demo();
        assert_eq!(model.settings.theme, Theme::Dark);
        assert!(model.settings.notify_messages);
        assert!(model.settings.notify_groups);
        assert!(model.settings.notify_calls);
        assert!(model.settings.keep_chats_archived);
        assert!(!model.settings.message_preview_in_notifications);
        assert!(!model.settings.notify_status);
        model.toggle_theme();
        assert_eq!(model.settings.theme, Theme::Light);
        model.toggle_theme();
        assert_eq!(model.settings.theme, Theme::Dark);
    }

    #[test]
    fn labels_save_associate_and_delete() {
        let mut model = DemoModel::demo();
        let names: Vec<&str> = model.labels().iter().map(|label| label.name.as_str()).collect();
        assert_eq!(names, vec!["Family", "Work"]);
        // Rename keeps the associations.
        model.save_label("demo-label-work", "Studio", 3);
        let work = model.labels().into_iter().find(|label| label.id == "demo-label-work").unwrap();
        assert_eq!(work.chat_ids, vec![ChatId(1), ChatId(2)]);
        assert!(model.set_chat_label("demo-label-work", ChatId(3), true));
        assert!(model.set_chat_label("demo-label-work", ChatId(1), false));
        assert!(!model.set_chat_label("missing", ChatId(1), true));
        assert!(!model.set_chat_label("demo-label-work", ChatId(99), true));
        // Deleting a chat prunes its associations.
        assert!(model.delete_chat(ChatId(2)));
        let work = model.labels().into_iter().find(|label| label.id == "demo-label-work").unwrap();
        assert_eq!(work.chat_ids, vec![ChatId(3)]);
        assert!(model.delete_label("demo-label-work"));
        assert!(!model.delete_label("demo-label-work"));
    }

    #[test]
    fn message_tags_and_custom_list_classification() {
        let mut model = DemoModel::demo();
        // The demo Work label tags message 3; Family
        // joins it and name order leads.
        let tags: Vec<&str> =
            model.message_tags(MessageId(3)).iter().map(|l| l.name.as_str()).collect();
        assert_eq!(tags, vec!["Work"]);
        assert!(model.set_message_label("demo-label-family", MessageId(3), true));
        let tags: Vec<&str> =
            model.message_tags(MessageId(3)).iter().map(|l| l.name.as_str()).collect();
        assert_eq!(tags, vec!["Family", "Work"]);
        assert!(!model.set_message_label("missing", MessageId(3), true));
        assert!(!model.set_message_label("demo-label-work", MessageId(99), true));
        assert!(model.set_message_label("demo-label-work", MessageId(3), false));
        let tags: Vec<&str> =
            model.message_tags(MessageId(3)).iter().map(|l| l.name.as_str()).collect();
        assert_eq!(tags, vec!["Family"]);
        // The custom-list split is the wire classification
        // alone, the egui rule: modern custom 5, legacy
        // unclassified, everything else never a list.
        let label = |predefined_id, list_type| Label {
            id: "x".to_owned(),
            name: "X".to_owned(),
            color: 0,
            chat_ids: Vec::new(),
            message_ids: Vec::new(),
            predefined_id,
            list_type,
        };
        assert!(label(None, Some(5)).is_custom_list());
        assert!(label(None, None).is_custom_list());
        assert!(label(None, Some(0)).is_custom_list());
        assert!(!label(Some(1), None).is_custom_list());
        assert!(!label(Some(1), Some(4)).is_custom_list());
        assert!(!label(None, Some(1)).is_custom_list(), "built-in unread is no list");
        assert!(!label(None, Some(3)).is_custom_list(), "built-in favorites is no list");
    }

    #[test]
    fn label_filter_narrows_the_list_and_tags_lead_in_name_order() {
        let mut model = DemoModel::demo();
        // Work tags chats 1 and 2; Family tags chat 5.
        let tags: Vec<&str> = model.chat_tags(ChatId(1)).iter().map(|l| l.name.as_str()).collect();
        assert_eq!(tags, vec!["Work"]);
        assert!(model.set_chat_label("demo-label-family", ChatId(1), true));
        let tags: Vec<&str> = model.chat_tags(ChatId(1)).iter().map(|l| l.name.as_str()).collect();
        assert_eq!(tags, vec!["Family", "Work"], "name order, capped at two");
        model.set_label_filter(Some("demo-label-work".to_owned()));
        let visible: Vec<u32> = model.visible_chats().iter().map(|chat| chat.id.0).collect();
        assert_eq!(visible.len(), 2);
        assert!(visible.contains(&1) && visible.contains(&2));
        // Deleting the filtering label clears the filter.
        assert!(model.delete_label("demo-label-work"));
        assert_eq!(model.label_filter(), None);
        assert!(model.visible_chats().len() > 2);
    }

    #[test]
    fn time_labels() {
        let model = DemoModel::demo();
        assert_eq!(format_clock(model.now_minutes()), "18:42");
        assert_eq!(format_clock(0), "00:00");
        assert_eq!(format_day_label(model.now_minutes(), model.now_minutes()), "Today");
        assert_eq!(
            format_day_label(model.now_minutes() - MINUTES_PER_DAY, model.now_minutes()),
            "Yesterday"
        );
    }

    #[test]
    fn poll_vote_moves_toggles_and_retracts() {
        let mut model = DemoModel::demo();
        // The labelled demo poll: my pick stands on Yes.
        let poll = model.message(MessageId(14)).unwrap().poll.clone().unwrap();
        assert_eq!(poll.my_votes, vec![0]);
        assert_eq!(poll.total_votes(), 3);
        // Single choice: picking the other option moves
        // the vote, counts follow.
        assert!(model.vote_poll(MessageId(14), 1));
        let poll = model.message(MessageId(14)).unwrap().poll.clone().unwrap();
        assert_eq!(poll.my_votes, vec![1]);
        assert_eq!(poll.options, vec![("Yes".to_owned(), 1), ("Not yet".to_owned(), 2)]);
        // Picking the standing option retracts it.
        assert!(model.vote_poll(MessageId(14), 1));
        let poll = model.message(MessageId(14)).unwrap().poll.clone().unwrap();
        assert!(poll.my_votes.is_empty());
        assert_eq!(poll.options[1].1, 1);
        // Out of range and non-poll refuse.
        assert!(!model.vote_poll(MessageId(14), 9));
        assert!(!model.vote_poll(MessageId(1), 0));
    }

    #[test]
    fn event_rsvp_moves_buckets_and_edit_keeps_tallies() {
        let mut model = DemoModel::demo();
        let event = model.message(MessageId(15)).unwrap().event.clone().unwrap();
        assert_eq!(event.my_rsvp, Some(EventRsvp::Going));
        assert!(event.shows_guests());
        assert!(model.respond_event(MessageId(15), EventRsvp::Maybe, 0));
        let event = model.message(MessageId(15)).unwrap().event.clone().unwrap();
        assert_eq!((event.going, event.maybe, event.not_going), (1, 2, 0));
        assert!(!event.shows_guests());
        // Edit keeps the answers standing.
        let mut fields = event.clone();
        fields.name = "Slice review moved".to_owned();
        fields.canceled = true;
        assert!(model.edit_event(MessageId(15), fields));
        let message = model.message(MessageId(15)).unwrap();
        assert_eq!(message.body, "Slice review moved");
        let event = message.event.clone().unwrap();
        assert!(event.canceled);
        assert_eq!((event.going, event.maybe), (1, 2));
        // A canceled event takes no answer.
        assert!(!model.respond_event(MessageId(15), EventRsvp::Going, 0));
    }

    #[test]
    fn civil_grid_round_trips_form_fields() {
        // 29 November 2026, 19:05 on the wall grid.
        let minutes = crate::media::event_minutes("2026-11-29", "19:05").unwrap();
        assert_eq!(civil_from_wall_minutes(minutes), (2026, 11, 29));
        assert_eq!(event_form_fields(minutes), ("2026-11-29".to_owned(), "19:05".to_owned()));
        assert_eq!(civil_from_wall_minutes(0), (1970, 1, 1));
        assert_eq!(crate::media::event_minutes("2026-02-31", "10:00"), None);
    }

    #[test]
    fn forwarded_poll_and_event_start_fresh() {
        let mut model = DemoModel::demo();
        let poll_id = model.forward_message_to(MessageId(14), ChatId(1)).unwrap();
        let poll = model.message(poll_id).unwrap().poll.clone().unwrap();
        assert_eq!(poll.options, vec![("Yes".to_owned(), 0), ("Not yet".to_owned(), 0)]);
        assert!(poll.my_votes.is_empty() && poll.voters.is_empty());
        // A canceled original forwards as a fresh,
        // uncanceled event: the copy is a new event,
        // not the canceled one reposted.
        if let Some(original) =
            model.messages.iter_mut().find(|m| m.id == MessageId(15)).and_then(|m| m.event.as_mut())
        {
            original.canceled = true;
        }
        let event_id = model.forward_message_to(MessageId(15), ChatId(1)).unwrap();
        let event = model.message(event_id).unwrap().event.clone().unwrap();
        assert_eq!((event.going, event.maybe, event.not_going), (0, 0, 0));
        assert_eq!(event.my_rsvp, None);
        assert!(!event.canceled, "the forwarded copy starts uncanceled");
    }

    #[test]
    fn forwarded_label_follows_the_forward_metadata() {
        let locale = crate::i18n::Locale::default();
        let mut message = Message::outgoing(1, 1, "hello", 0);
        assert_eq!(message.forwarded_label(locale), None);
        message.forwarded = true;
        message.forwarding_score = 1;
        assert_eq!(message.forwarded_label(locale), Some(("Forwarded", false)));
        message.forwarding_score = FORWARDED_MANY_TIMES_THRESHOLD - 1;
        assert_eq!(message.forwarded_label(locale), Some(("Forwarded", false)));
        message.forwarding_score = FORWARDED_MANY_TIMES_THRESHOLD;
        assert_eq!(message.forwarded_label(locale), Some(("Forwarded many times", true)));
        // The demo forward joins the chain: the copy is
        // marked forwarded and counts one more hop.
        let mut model = DemoModel::demo();
        if let Some(original) = model.messages.iter_mut().find(|m| m.id == MessageId(14)) {
            original.forwarded = true;
            original.forwarding_score = FORWARDED_MANY_TIMES_THRESHOLD - 1;
        }
        let copy_id = model.forward_message_to(MessageId(14), ChatId(1)).unwrap();
        let copy = model.message(copy_id).unwrap();
        assert!(copy.forwarded);
        assert_eq!(copy.forwarding_score, FORWARDED_MANY_TIMES_THRESHOLD);
        assert_eq!(copy.forwarded_label(locale), Some(("Forwarded many times", true)));
    }

    #[test]
    fn quiz_reveal_follows_the_egui_rule() {
        let mut poll = PollMessage {
            question: "Quiz".to_owned(),
            options: vec![("A".to_owned(), 0), ("B".to_owned(), 0)],
            multiple: false,
            my_votes: Vec::new(),
            correct: Some(1),
            voters: Vec::new(),
        };
        assert!(!poll.quiz_revealed(false));
        assert!(poll.quiz_revealed(true));
        poll.my_votes = vec![0];
        assert!(poll.quiz_revealed(false));
        poll.correct = None;
        assert!(!poll.quiz_revealed(true));
    }

    #[test]
    fn media_auto_download_keys_round_trip() {
        for choice in
            [MediaAutoDownload::Never, MediaAutoDownload::Wifi, MediaAutoDownload::WifiAndMobile]
        {
            assert_eq!(MediaAutoDownload::from_key(Some(choice.key())), choice);
        }
        assert_eq!(MediaAutoDownload::from_key(None), MediaAutoDownload::Wifi);
        assert_eq!(MediaAutoDownload::from_key(Some("junk")), MediaAutoDownload::Wifi);
        assert!(!MediaAutoDownload::Never.allows());
        assert!(MediaAutoDownload::Wifi.allows());
        assert!(MediaAutoDownload::WifiAndMobile.allows());
    }

    #[test]
    fn preview_reads_painted_text_without_markers() {
        let mut message = Message::outgoing(1, 1, "*hi* @6281111111111", 0);
        message.display_body = Some("*hi* @Alex Example".to_owned());
        message.mention_spans = vec![MentionSpan::new("@Alex Example".to_owned(), 5..18)];
        assert_eq!(message.preview(), "hi @Alex Example");
        let document = Message {
            kind: MessageKind::Document,
            body: "the *caption*".to_owned(),
            document_name: Some("report.pdf".to_owned()),
            ..Message::outgoing(2, 1, "", 0)
        };
        assert_eq!(document.preview(), "Document: the caption");
        assert_eq!(document.preview_in(crate::i18n::Locale::Id), "Dokumen: the caption");
    }
}

//! Search and the list destinations search drills into: global
//! search over chats and messages, in-chat search with match
//! highlighting and stepping, starred messages, labels and the
//! chats under one label, blocked contacts, and the archived
//! list in depth (its own search, selection, bulk unarchive).
//!
//! Anatomy follows the native client the way the settled egui
//! shell slices it. Global search replaces the chat list in
//! place: the 40 pt search pill on top, the chat-list filter
//! chips under it (All, Unread, Favorites, Groups, the same
//! counted set `chat_list` paints), then results in two
//! sections, chats first and messages under them, each message
//! row carrying its chat name, its date, and the matched term
//! highlighted in the snippet. With no query standing, the
//! panel shows recent searches (tap to run again, the disc to
//! forget one, one row to clear them all) over the caller's
//! recent chats, never a fabricated history. Archived chats
//! stay searchable and wear their Archived tag in the results,
//! the way the archive is a flag and not a deletion. In-chat
//! search is the bar that replaces the conversation header:
//! pill, match counter, previous and next steppers that rest
//! disabled at the ends, and the close disc; the bubble side is
//! [`render_highlighted_text`], which paints every match in
//! the selection wash and the standing match stronger, so the
//! conversation only has to say which occurrence is current.
//!
//! Starred, labels, blocked and archived are destinations,
//! not chips: a back chevron and title header, their own
//! search pill where the native page searches itself, then
//! rows. Wording resolves through [`Strings`]: fields that
//! name a catalog key (the starred and labels empty
//! states, the blocked caption, the label delete title,
//! the starred kind labels) look it up in the central
//! `i18n` catalog, so no copy here can drift from the
//! catalogs, and the rest carry WhatsApp's own wording in
//! both locales. Label colors resolve through
//! `business::label_color`, the one palette table, and a label
//! row's chat count goes through the catalog's plural pair.
//!
//! Stateless, like `business` and `settings_deep`: the caller
//! entity owns [`SearchState`] plus the resolved data in
//! [`SearchProps`] and receives one [`SearchAction`] per tap
//! through a plain function pointer wired with
//! `Context::listener`. [`SearchState::apply`] settles what
//! this module can settle itself (page moves, filter and kind
//! picks, recent-search bookkeeping, in-chat stepping,
//! archived selection, opening and cancelling a confirmation)
//! and returns `false` for what only the caller can run
//! (opening a chat or jumping to a message, unblocking,
//! unarchiving, unstarring, editing or deleting a label,
//! focusing a text field, retrying a failed load), so no tap
//! is silently swallowed. Text entry belongs to the caller's
//! text field: every pill paints the query the state holds
//! and asks for focus, it never edits. The caller feeds typed
//! text back through the `set_*_query` methods and, for
//! in-chat search, the match list its archive found.
//!
//! No fake final data anywhere: every list is caller-supplied,
//! a load in flight renders loading rows and never the empty
//! text, a failure says so with its retry, and each empty
//! state is the native one for its page, distinct from the
//! no-match state a query with no hits earns. Icons are the
//! real `icons` assets (WDS SVG where WhatsApp ships one,
//! Material glyph otherwise), selected state paints the
//! filled asset, and every control carries its `a11y` node:
//! search inputs by role with value and placeholder, chips as
//! pressed toggles, rows as list items with position, the
//! match counter as a polite status, confirmations as alert
//! dialogs. Light and dark paint through the one [`Theme`]
//! token set; the only derived fills are the row hover wash
//! (the `chat_list` derivation) and the match highlight,
//! which rests on the theme's selection wash because the
//! token table carries no dedicated highlight rung
//! (UNVERIFIED against a native capture, like the row wash).

use std::ops::Range;

use std::rc::Rc;

use gpui::{div, prelude::*, px, uniform_list, AnyElement, Context, Div, FontWeight, Stateful};

use crate::a11y;
use crate::business::{label_color, Label};
use crate::i18n::{self, Locale};
use crate::icons::{self, Icon};
use crate::model::{ChatFilter, ChatId, MessageId};
use crate::theme::{Color, Theme};

// ----------------------------------------------------------------
// Geometry
// ----------------------------------------------------------------

/// Panel width in points: the native list width these pages
/// replace (`Layout::chat_list`). The caller places the
/// panel; this module never positions itself. The in-chat bar
/// is the exception: it spans the conversation column.
pub const WIDTH: f32 = 440.0;
/// Result and destination row height: the chat-list row, so a
/// search result sits on the same rhythm as the list it
/// replaces (`chat_list::ROW_H`).
pub const ROW_H: f32 = 72.0;
/// Filter chip height (ui-kit `CHIP_HEIGHT`, the chat list's).
pub const CHIP_H: f32 = 28.0;
/// Header action disc diameter (back, new label, kebab).
pub const HEADER_DISC: f32 = 40.0;
/// Unread badge height and minimum width (ui-kit
/// `BADGE_HEIGHT`).
pub const BADGE_H: f32 = 20.0;
/// Most recent searches kept. The native list is a short
/// memory, not a history page; older terms fall off the end.
pub const MAX_RECENT_SEARCHES: usize = 10;
/// Snippet window in characters around the first match, so a
/// long message still shows the term it matched on.
pub const SNIPPET_CHARS: usize = 96;

// ----------------------------------------------------------------
// Pages and filters
// ----------------------------------------------------------------

/// Which search-family page stands open. `Global` is the
/// search panel itself; the rest are the destinations the
/// chat-list kebab and the rail drill into, each with its own
/// back step to wherever the caller opened it from (the
/// caller intercepts `Back` first when it opened a page from
/// somewhere other than the list).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum SearchPage {
    /// Global search: pill, chips, recent, results.
    #[default]
    Global,
    /// Starred messages across every chat.
    Starred,
    /// The labels list.
    Labels,
    /// The chats carrying one label, by label id.
    LabelChats(String),
    /// Blocked contacts.
    Blocked,
    /// Archived chats, with search and selection.
    Archived,
}

impl SearchPage {
    /// The page `Back` lands on inside this module, when one
    /// does. `None` means the caller owns the exit (close the
    /// panel, return to the list or to settings).
    #[must_use]
    pub fn parent(&self) -> Option<SearchPage> {
        match self {
            SearchPage::LabelChats(_) => Some(SearchPage::Labels),
            _ => None,
        }
    }

    /// Whether this page searches itself with its own pill.
    /// Global search is its pill; labels and blocked filter
    /// their short lists in place; starred and archived
    /// search their rows the same way.
    #[must_use]
    pub const fn has_search_pill(&self) -> bool {
        true
    }
}

/// The global-search filter chips: the chat list's counted
/// set, because global search narrows the same chats. The
/// archive is not a chip here either; archived hits stay in
/// the results wearing their tag, and the Archived page is
/// the destination for the archive itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SearchFilter {
    /// Every chat, archived included and tagged.
    #[default]
    All,
    /// Chats with unread messages.
    Unread,
    /// Favorite chats.
    Favorites,
    /// Group chats.
    Groups,
}

impl SearchFilter {
    /// Every chip, in native order.
    pub const ALL: [SearchFilter; 4] =
        [SearchFilter::All, SearchFilter::Unread, SearchFilter::Favorites, SearchFilter::Groups];

    /// The chat-list filter this chip narrows by. `All` maps
    /// to the list's `All` for counting, but search keeps
    /// archived chats in scope, so [`SearchFilter::matches`]
    /// is the authority for result rows, not this mapping.
    #[must_use]
    pub const fn chat_filter(self) -> ChatFilter {
        match self {
            SearchFilter::All => ChatFilter::All,
            SearchFilter::Unread => ChatFilter::Unread,
            SearchFilter::Favorites => ChatFilter::Favorites,
            SearchFilter::Groups => ChatFilter::Groups,
        }
    }

    /// Whether a chat hit stands under this chip. Archived
    /// chats match every chip their flags earn; the tag on
    /// the row is what tells the user where the chat lives.
    #[must_use]
    pub fn matches(self, hit: &ChatHit) -> bool {
        match self {
            SearchFilter::All => true,
            SearchFilter::Unread => hit.unread_count > 0,
            SearchFilter::Favorites => hit.favorite,
            SearchFilter::Groups => hit.group,
        }
    }

    /// Whether a message hit stands under this chip, by the
    /// flags of the chat it lives in.
    #[must_use]
    pub fn matches_message(self, hit: &MessageHit) -> bool {
        match self {
            SearchFilter::All => true,
            SearchFilter::Unread => hit.chat_unread_count > 0,
            SearchFilter::Favorites => hit.chat_favorite,
            SearchFilter::Groups => hit.chat_group,
        }
    }

    /// The chip's catalog key.
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            SearchFilter::All => "chats.filter_all",
            SearchFilter::Unread => "chats.filter_unread",
            SearchFilter::Favorites => "chats.filter_favorites",
            SearchFilter::Groups => "chats.filter_groups",
        }
    }
}

/// The kind narrowing under the filter chips: message results
/// by what the message is, the media-type row native search
/// offers. `All` is the resting state and paints no chip:
/// the filter row already carries the one selected "All",
/// and a second selected "All" in this row read as two
/// dimensions standing at once. Tapping the standing kind
/// chip again returns here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum KindFilter {
    /// Every kind.
    #[default]
    All,
    /// Photos and videos.
    Media,
    /// Messages carrying a link.
    Links,
    /// Documents.
    Documents,
    /// Voice and audio messages.
    Audio,
}

impl KindFilter {
    /// Every painted kind chip, in row order. The resting
    /// `All` state is absent on purpose: no chip stands
    /// selected while every kind is in scope.
    pub const CHIPS: [KindFilter; 4] =
        [KindFilter::Media, KindFilter::Links, KindFilter::Documents, KindFilter::Audio];

    /// Whether a message hit stands under this chip. Chat
    /// hits are not kind-filtered: a name match is a name
    /// match whatever media the chat holds.
    #[must_use]
    pub fn matches(self, hit: &MessageHit) -> bool {
        match self {
            KindFilter::All => true,
            KindFilter::Media => matches!(hit.kind, HitKind::Photo | HitKind::Video),
            KindFilter::Links => hit.kind == HitKind::Link,
            KindFilter::Documents => hit.kind == HitKind::Document,
            KindFilter::Audio => matches!(hit.kind, HitKind::Voice | HitKind::Audio),
        }
    }

    /// The chip's label. The catalogs carry no kind-chip
    /// keys yet, so these rest in [`Strings`] as local
    /// wording.
    #[must_use]
    pub fn label(self, strings: &Strings) -> &'static str {
        match self {
            KindFilter::All => strings.kind_all,
            KindFilter::Media => strings.kind_media,
            KindFilter::Links => strings.kind_links,
            KindFilter::Documents => strings.kind_documents,
            KindFilter::Audio => strings.kind_audio,
        }
    }
}

/// What a matched or starred message is, for its row icon and
/// kind label. Mirrors the starred page's kind strings in the
/// catalogs (`starred.kind_*`) plus text and link, which the
/// search rows need and the starred page folds into the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum HitKind {
    /// Plain text; no kind icon, the snippet speaks.
    #[default]
    Text,
    /// Photo.
    Photo,
    /// Video.
    Video,
    /// Voice message.
    Voice,
    /// Audio file.
    Audio,
    /// Document.
    Document,
    /// A message carrying a link.
    Link,
    /// Shared location.
    Location,
    /// Poll.
    Poll,
    /// Sticker.
    Sticker,
    /// Event.
    Event,
    /// Shared contact card.
    Contact,
}

impl HitKind {
    /// The row icon, `None` for plain text.
    #[must_use]
    pub const fn icon(self) -> Option<Icon> {
        match self {
            HitKind::Text => None,
            HitKind::Photo => Some(Icon::Image),
            HitKind::Video => Some(Icon::Videocam),
            HitKind::Voice => Some(Icon::Mic),
            HitKind::Audio => Some(Icon::Headphones),
            HitKind::Document => Some(Icon::Document),
            HitKind::Link => Some(Icon::Link),
            HitKind::Location => Some(Icon::LocationOn),
            HitKind::Poll => Some(Icon::Poll),
            HitKind::Sticker => Some(Icon::Sticker),
            HitKind::Event => Some(Icon::CalendarMonth),
            HitKind::Contact => Some(Icon::Person),
        }
    }

    /// The kind label key where the central catalog
    /// carries one, else `None` and [`Strings`] supplies
    /// the value.
    #[must_use]
    pub const fn label_key(self) -> Option<&'static str> {
        match self {
            HitKind::Text => None,
            HitKind::Photo => Some("message.photo"),
            HitKind::Video => Some("message.video"),
            HitKind::Document => Some("message.document"),
            HitKind::Audio => Some("message.audio_file"),
            _ => None,
        }
    }

    /// The kind label in `locale`, `None` for plain text.
    #[must_use]
    pub fn label(self, locale: Locale, strings: &Strings) -> Option<&'static str> {
        if let Some(key) = self.label_key() {
            return Some(i18n::t(key, locale));
        }
        match self {
            HitKind::Text => None,
            HitKind::Voice => Some(strings.kind_voice),
            HitKind::Link => Some(strings.kind_link),
            HitKind::Location => Some(strings.kind_location),
            HitKind::Poll => Some(strings.kind_poll),
            HitKind::Sticker => Some(strings.kind_sticker),
            HitKind::Event => Some(strings.kind_event),
            _ => None,
        }
    }
}

/// Where a page's data stands. Loading and failure are their
/// own renders, never the empty state: an empty list that is
/// still loading must not tell the user nothing exists.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LoadState {
    /// Data is in; rows or the true empty state paint.
    #[default]
    Ready,
    /// A fetch is in flight; skeleton-free loading rows paint
    /// (native has no skeleton, the rows rest blank).
    Loading,
    /// The fetch failed; the caller's reason and a retry.
    Failed(String),
}

// ----------------------------------------------------------------
// Caller data
// ----------------------------------------------------------------

/// One chat in the global results, or in the recent-chats
/// section under an empty query. The caller resolves the
/// preview and time label; flags drive the chips, the badge
/// and the row icons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatHit {
    /// The chat this row opens.
    pub chat_id: ChatId,
    /// Display name; the query highlights inside it.
    pub name: String,
    /// Last-message preview line, caller-formatted.
    pub preview: String,
    /// Time label at the row's right edge, caller-formatted.
    pub time_label: String,
    /// Unread count; zero paints no badge.
    pub unread_count: u32,
    /// An unread mention stands: the @ circle paints
    /// beside the badge, the chat row rule.
    pub mentioned: bool,
    /// Pinned chats wear the pin glyph.
    pub pinned: bool,
    /// Muted chats wear the muted glyph and a quiet badge.
    pub muted: bool,
    /// Archived chats wear the Archived tag in results.
    pub archived: bool,
    /// Favorite chats stand under the Favorites chip.
    pub favorite: bool,
    /// Group chats stand under the Groups chip and wear the
    /// group avatar seat.
    pub group: bool,
}

impl ChatHit {
    /// A plain direct-chat hit; flags start off and the
    /// caller raises the ones the chat carries.
    #[must_use]
    pub fn new(chat_id: ChatId, name: impl Into<String>, preview: impl Into<String>) -> Self {
        Self {
            chat_id,
            name: name.into(),
            preview: preview.into(),
            time_label: String::new(),
            unread_count: 0,
            mentioned: false,
            pinned: false,
            muted: false,
            archived: false,
            favorite: false,
            group: false,
        }
    }
}

/// One message in the global results. The snippet is the
/// message body (or its media caption); the module windows
/// and highlights it. Chat flags ride along so the filter
/// chips narrow message results by the chat they live in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageHit {
    /// The chat the jump lands in.
    pub chat_id: ChatId,
    /// The message the jump lands on.
    pub message_id: MessageId,
    /// Chat display name, the row's title line.
    pub chat_name: String,
    /// Sender name in a group, `None` in a direct chat where
    /// the chat name already says who spoke. Outgoing hits
    /// carry the catalog's you-label from the caller.
    pub sender_label: Option<String>,
    /// Message body or caption; highlighted in place.
    pub snippet: String,
    /// Date label at the row's right edge, caller-formatted.
    pub date_label: String,
    /// Epoch day the message was sent on, the date
    /// filter's comparison; `None` when the caller only
    /// has the label, and the label compares instead.
    pub sent_day: Option<i64>,
    /// What the message is.
    pub kind: HitKind,
    /// Starred hits wear the star glyph.
    pub starred: bool,
    /// The chat is archived; the row wears the tag.
    pub chat_archived: bool,
    /// The chat's unread count, for the Unread chip.
    pub chat_unread_count: u32,
    /// The chat is a favorite, for the Favorites chip.
    pub chat_favorite: bool,
    /// The chat is a group, for the Groups chip.
    pub chat_group: bool,
}

impl MessageHit {
    /// A plain text hit in a direct chat; the caller raises
    /// the flags the message and its chat carry.
    #[must_use]
    pub fn new(
        chat_id: ChatId,
        message_id: MessageId,
        chat_name: impl Into<String>,
        snippet: impl Into<String>,
    ) -> Self {
        Self {
            chat_id,
            message_id,
            chat_name: chat_name.into(),
            sender_label: None,
            snippet: snippet.into(),
            date_label: String::new(),
            sent_day: None,
            kind: HitKind::Text,
            starred: false,
            chat_archived: false,
            chat_unread_count: 0,
            chat_favorite: false,
            chat_group: false,
        }
    }
}

/// One starred message. The row is the native starred card:
/// chat name and date on the title line, the body under it,
/// the unstar control at the edge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StarredItem {
    /// The chat the jump lands in.
    pub chat_id: ChatId,
    /// The starred message.
    pub message_id: MessageId,
    /// Chat display name.
    pub chat_name: String,
    /// Sender name in a group, `None` otherwise.
    pub sender_label: Option<String>,
    /// Message body or caption; the page query highlights it.
    pub body: String,
    /// Date label, caller-formatted.
    pub date_label: String,
    /// What the message is.
    pub kind: HitKind,
    /// Outgoing starred messages rest on the outgoing rung.
    pub outgoing: bool,
}

/// One chat under a label, on the label's own page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelChat {
    /// The chat this row opens.
    pub chat_id: ChatId,
    /// Display name.
    pub name: String,
    /// Last-message preview line, caller-formatted.
    pub preview: String,
    /// Time label, caller-formatted.
    pub time_label: String,
    /// Unread count; zero paints no badge.
    pub unread_count: u32,
    /// An unread mention stands, the chat row rule.
    pub mentioned: bool,
    /// Muted chats wear the muted glyph.
    pub muted: bool,
    /// Pinned chats wear the pin glyph.
    pub pinned: bool,
    /// Group chats wear the group avatar seat.
    pub group: bool,
}

/// One blocked contact. The id is opaque to this module; the
/// caller maps it back to the contact for the unblock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedItem {
    /// Opaque contact id, echoed back on unblock.
    pub id: String,
    /// Display name, or the number when unnamed.
    pub name: String,
    /// Phone or username line under the name, when the name
    /// is not already the number.
    pub detail: Option<String>,
}

/// One archived chat on the Archived page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivedItem {
    /// The chat this row opens.
    pub chat_id: ChatId,
    /// Display name; the page query highlights inside it.
    pub name: String,
    /// Last-message preview line, caller-formatted.
    pub preview: String,
    /// Time label, caller-formatted.
    pub time_label: String,
    /// Unread count; zero paints no badge.
    pub unread_count: u32,
    /// An unread mention stands, the chat row rule.
    pub mentioned: bool,
    /// Muted chats wear the muted glyph.
    pub muted: bool,
    /// Pinned chats wear the pin glyph.
    pub pinned: bool,
    /// Group chats wear the group avatar seat.
    pub group: bool,
}

/// Everything the pages paint, resolved by the caller per
/// frame. Lists arrive in render order (chats pinned first
/// then recent, message hits newest first, starred newest
/// first, labels by name, blocked and archived by name or
/// recency as the caller keeps them); this module filters
/// and highlights but never re-sorts caller truth.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SearchProps {
    /// Global results: chats matching the query.
    pub chat_hits: Vec<ChatHit>,
    /// Global results: messages matching the query.
    pub message_hits: Vec<MessageHit>,
    /// Recent chats under an empty global query.
    pub recent_chats: Vec<ChatHit>,
    /// Starred messages, newest first.
    pub starred: Vec<StarredItem>,
    /// Labels by name; `business::sort_labels_by_name` is the
    /// caller's ordering helper.
    pub labels: Vec<Label>,
    /// Chats under the open label, when a label page stands.
    pub label_chats: Vec<LabelChat>,
    /// Blocked contacts.
    pub blocked: Vec<BlockedItem>,
    /// Archived chats.
    pub archived: Vec<ArchivedItem>,
    /// Where the open page's data stands.
    pub load: LoadState,
    /// Search and starred cover this session only, with no
    /// archive behind them: the pages label the narrower
    /// scope instead of claiming the whole history.
    pub session_only: bool,
}

impl SearchProps {
    /// The label the open label page stands on, resolved
    /// from the labels list; `None` when the caller has not
    /// supplied it (the page then paints its empty state
    /// rather than inventing a name).
    #[must_use]
    pub fn open_label<'a>(&'a self, page: &SearchPage) -> Option<&'a Label> {
        let SearchPage::LabelChats(id) = page else { return None };
        self.labels.iter().find(|label| &label.id == id)
    }
}

// ----------------------------------------------------------------
// Strings
// ----------------------------------------------------------------

/// Page wording in one locale. Catalog-backed fields name
/// their key and resolve through the central `i18n`
/// catalog in [`Strings::for_locale`]. The rest (kind
/// chips, section titles, recent-search rows) have no
/// catalog key yet: they carry WhatsApp's own English and
/// Indonesian wording for the same rows and are marked as
/// such, so the eventual catalog copy is a move, not a
/// re-translation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Strings {
    /// `starred.empty`.
    pub starred_empty: &'static str,
    /// `starred.empty_caption`.
    pub starred_empty_caption: &'static str,
    /// `labels.empty`.
    pub labels_empty: &'static str,
    /// `labels.empty_caption`.
    pub labels_empty_caption: &'static str,
    /// `labels.edit`.
    pub labels_edit: &'static str,
    /// `labels.delete_title`.
    pub labels_delete_title: &'static str,
    /// `privacy.blocked_none_caption`.
    pub blocked_empty_caption: &'static str,
    /// `starred.kind_voice`.
    pub kind_voice: &'static str,
    /// `starred.kind_poll`.
    pub kind_poll: &'static str,
    /// `starred.kind_sticker`.
    pub kind_sticker: &'static str,
    /// `starred.kind_event`.
    pub kind_event: &'static str,
    /// No catalog key yet: the link kind label.
    pub kind_link: &'static str,
    /// No catalog key yet: the location kind label.
    pub kind_location: &'static str,
    /// No catalog key yet: kind chip, resting.
    pub kind_all: &'static str,
    /// No catalog key yet: kind chip.
    pub kind_media: &'static str,
    /// No catalog key yet: kind chip.
    pub kind_links: &'static str,
    /// No catalog key yet: kind chip.
    pub kind_documents: &'static str,
    /// No catalog key yet: kind chip.
    pub kind_audio: &'static str,
    /// No catalog key yet: global results section title.
    pub section_chats: &'static str,
    /// No catalog key yet: global results section title.
    pub section_messages: &'static str,
    /// No catalog key yet: recent searches section title.
    pub recent_searches: &'static str,
    /// No catalog key yet: forget every recent search.
    pub clear_recent: &'static str,
    /// No catalog key yet: recent chats section title.
    pub recent_chats: &'static str,
    /// No catalog key yet: remove one recent search, the
    /// disc's accessible name.
    pub remove_recent: &'static str,
    /// No catalog key yet: the date-filter chip's name.
    pub search_by_date: &'static str,
    /// No catalog key yet: the date picker's previous
    /// month disc's accessible name.
    pub prev_month: &'static str,
    /// No catalog key yet: the date picker's next month
    /// disc's accessible name.
    pub next_month: &'static str,
    /// No catalog key yet: archived selection bar verb.
    pub unarchive_selected: &'static str,
    /// No catalog key yet: select-mode entry on Archived.
    pub select: &'static str,
    /// No catalog key yet: remove a chat from its label.
    pub remove_from_label: &'static str,
    /// No catalog key yet: a label page with no chats.
    pub label_no_chats: &'static str,
    /// `chats.archived_empty`.
    pub archived_empty: &'static str,
    /// No catalog key yet: loading rows' status line.
    pub loading: &'static str,
    /// No catalog key yet: the failed load's retry verb.
    pub retry: &'static str,
    /// No catalog key yet: the session-only scope caption
    /// over global results.
    pub session_only_search: &'static str,
    /// No catalog key yet: the session-only scope caption
    /// over the starred page.
    pub session_only_starred: &'static str,
}

impl Strings {
    /// The table for a locale: catalog fields resolve
    /// through their keys, the rest pick between the
    /// two wordings below.
    #[must_use]
    pub fn for_locale(locale: Locale) -> Self {
        Self {
            starred_empty: i18n::t("starred.empty", locale),
            starred_empty_caption: i18n::t("starred.empty_caption", locale),
            labels_empty: i18n::t("labels.empty", locale),
            labels_empty_caption: i18n::t("labels.empty_caption", locale),
            labels_edit: i18n::t("labels.edit", locale),
            labels_delete_title: i18n::t("labels.delete_title", locale),
            blocked_empty_caption: i18n::t("privacy.blocked_none_caption", locale),
            kind_voice: i18n::t("starred.kind_voice", locale),
            kind_poll: i18n::t("starred.kind_poll", locale),
            kind_sticker: i18n::t("starred.kind_sticker", locale),
            kind_event: i18n::t("starred.kind_event", locale),
            kind_link: pick(locale, "Link", "Tautan"),
            kind_location: pick(locale, "Location", "Lokasi"),
            kind_all: pick(locale, "All", "Semua"),
            kind_media: pick(locale, "Photos & videos", "Foto & video"),
            kind_links: pick(locale, "Links", "Tautan"),
            kind_documents: pick(locale, "Documents", "Dokumen"),
            kind_audio: pick(locale, "Audio", "Audio"),
            section_chats: pick(locale, "Chats", "Chat"),
            section_messages: pick(locale, "Messages", "Pesan"),
            recent_searches: pick(locale, "Recent searches", "Pencarian terakhir"),
            clear_recent: pick(locale, "Clear recent searches", "Hapus pencarian terakhir"),
            recent_chats: pick(locale, "Recent chats", "Chat terbaru"),
            remove_recent: pick(locale, "Remove recent search", "Hapus pencarian terakhir"),
            search_by_date: pick(locale, "Search by date", "Cari berdasarkan tanggal"),
            prev_month: pick(locale, "Previous month", "Bulan sebelumnya"),
            next_month: pick(locale, "Next month", "Bulan berikutnya"),
            unarchive_selected: pick(locale, "Unarchive", "Buka arsip"),
            select: pick(locale, "Select", "Pilih"),
            remove_from_label: pick(locale, "Remove from label", "Hapus dari label"),
            label_no_chats: pick(
                locale,
                "No chats with this label",
                "Tidak ada chat dengan label ini",
            ),
            archived_empty: i18n::t("chats.archived_empty", locale),
            loading: pick(locale, "Loading…", "Memuat…"),
            retry: pick(locale, "Retry", "Coba lagi"),
            session_only_search: pick(
                locale,
                "Searching this session only. Older messages are not included.",
                "Hanya mencari di sesi ini. Pesan lama tidak termasuk.",
            ),
            session_only_starred: pick(
                locale,
                "Showing this session only. Older starred messages are not included.",
                "Hanya menampilkan sesi ini. Pesan berbintang lama tidak termasuk.",
            ),
        }
    }
}

/// One line with no catalog key yet, in the locale
/// asked for: WhatsApp's own wording in both, kept
/// side by side so the pair cannot drift apart.
fn pick(locale: Locale, en: &'static str, id: &'static str) -> &'static str {
    match locale {
        Locale::En => en,
        Locale::Id => id,
    }
}

// ----------------------------------------------------------------
// Match finding and highlighting (pure)
// ----------------------------------------------------------------

/// Byte ranges of every non-overlapping match of `query` in
/// `text`, case-folded per character so a fold that changes
/// byte length (the dotted capital I folds to two chars)
/// still maps back onto the original text. A blank query
/// matches nothing rather than everything, the same contract
/// as the backend's global search. A multi-word query marks
/// every word in whichever order the words appear, the egui
/// chat-list highlight rule: the search that surfaced the
/// row matched word by word, so the mark does too.
#[must_use]
pub fn match_ranges(text: &str, query: &str) -> Vec<Range<usize>> {
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for token in query.split_whitespace() {
        ranges.extend(phrase_ranges(text, token));
    }
    ranges.sort_by_key(|range| range.start);
    // Overlapping word matches form one marked run, so a
    // query whose words share letters paints as a single
    // highlight, the egui span rule. Adjacent matches stay
    // apart: repeated matches of one word stand as their
    // own runs.
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        if let Some(last) = merged.last_mut().filter(|last| range.start < last.end) {
            last.end = last.end.max(range.end);
        } else {
            merged.push(range);
        }
    }
    merged
}

/// Byte ranges of every non-overlapping match of one query
/// word in `text`, case-folded per character.
fn phrase_ranges(text: &str, query: &str) -> Vec<Range<usize>> {
    let needle: Vec<char> = query.trim().chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return Vec::new();
    }
    // Folded haystack chars, each carrying the byte span of
    // the original char it came from.
    let mut folded: Vec<(char, usize, usize)> = Vec::with_capacity(text.len());
    for (start, ch) in text.char_indices() {
        for lower in ch.to_lowercase() {
            folded.push((lower, start, start + ch.len_utf8()));
        }
    }
    let mut ranges = Vec::new();
    let mut i = 0;
    while i + needle.len() <= folded.len() {
        if folded[i..i + needle.len()].iter().map(|(c, _, _)| *c).eq(needle.iter().copied()) {
            let start = folded[i].1;
            let end = folded[i + needle.len() - 1].2;
            // A match that starts inside one original char's
            // fold and ends inside another's still covers both
            // whole chars; merging keeps ranges disjoint.
            if let Some(last) = ranges.last_mut() {
                let last: &mut Range<usize> = last;
                if start < last.end {
                    last.end = last.end.max(end);
                    i += needle.len();
                    continue;
                }
            }
            ranges.push(start..end);
            i += needle.len();
        } else {
            i += 1;
        }
    }
    ranges
}

/// Whether `text` contains every word of `query`,
/// case-folded, in any order: the egui chat-list search
/// rule, so a two-word query narrows instead of widening.
/// The page filters (starred, labels, blocked, archived)
/// narrow their caller rows with this, so every search in
/// the module folds the same way. A blank query contains
/// everything, the resting list.
#[must_use]
pub fn contains_folded(text: &str, query: &str) -> bool {
    query.split_whitespace().all(|token| !phrase_ranges(text, token).is_empty())
}

/// `text` split into `(segment, is_match)` runs for
/// painting. Adjacent runs alternate, no run is empty, and
/// the segments concatenate back to `text` exactly.
#[must_use]
pub fn highlight_segments(text: &str, query: &str) -> Vec<(String, bool)> {
    let ranges = match_ranges(text, query);
    if ranges.is_empty() {
        return if text.is_empty() { Vec::new() } else { vec![(text.to_owned(), false)] };
    }
    let mut segments = Vec::with_capacity(ranges.len() * 2 + 1);
    let mut cursor = 0;
    for range in ranges {
        if cursor < range.start {
            segments.push((text[cursor..range.start].to_owned(), false));
        }
        segments.push((text[range.clone()].to_owned(), true));
        cursor = range.end;
    }
    if cursor < text.len() {
        segments.push((text[cursor..].to_owned(), false));
    }
    segments
}

/// A one-line snippet windowed around the first match, as
/// highlight segments with ellipses where text was cut. A
/// text that fits `max_chars` paints whole; a text with no
/// match windows from its start. The window keeps the match
/// and roughly a third of the room before it, so the term
/// never sits flush against the row's left edge.
#[must_use]
pub fn snippet_segments(text: &str, query: &str, max_chars: usize) -> Vec<(String, bool)> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    if chars.len() <= max_chars {
        return highlight_segments(text, query);
    }
    let ranges = match_ranges(text, query);
    let match_char = ranges
        .first()
        .map_or(0, |range| chars.iter().take_while(|(byte, _)| *byte < range.start).count());
    let lead = max_chars / 3;
    let mut start_char = match_char.saturating_sub(lead);
    if start_char + max_chars > chars.len() {
        start_char = chars.len() - max_chars;
    }
    let end_char = start_char + max_chars;
    let start_byte = chars[start_char].0;
    let end_byte = if end_char < chars.len() { chars[end_char].0 } else { text.len() };
    let window = &text[start_byte..end_byte];
    let mut segments = highlight_segments(window, query);
    if start_char > 0 {
        segments.insert(0, ("…".to_owned(), false));
    }
    if end_char < chars.len() {
        segments.push(("…".to_owned(), false));
    }
    segments
}

// ----------------------------------------------------------------
// In-chat search state
// ----------------------------------------------------------------

/// In-chat search over one conversation: the query, the
/// match list the caller's archive found (oldest first, the
/// order stepping walks), and which match stands current.
/// Stepping clamps at both ends, the egui strip's rule: the
/// arrow at its end rests disabled instead of wrapping, so
/// the ends of the match list feel like ends.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InChatState {
    /// Whether the search bar replaces the header.
    pub open: bool,
    /// The chat being searched; `None` while closed.
    pub chat_id: Option<ChatId>,
    /// Query as typed, untrimmed (the pill paints it raw).
    pub query: String,
    /// Matching messages, oldest first, caller-supplied.
    pub matches: Vec<MessageId>,
    /// Index into `matches` of the standing match.
    pub current: Option<usize>,
    /// The archive read behind the standing query failed:
    /// the counter says so instead of no results.
    pub failed: bool,
}

impl InChatState {
    /// Open the bar on a chat with an empty query.
    pub fn open(&mut self, chat_id: ChatId) {
        *self = Self { open: true, chat_id: Some(chat_id), ..Self::default() };
    }

    /// Close the bar and forget the search. Reopening starts
    /// clean, the way native drops the query on close.
    pub fn close(&mut self) {
        *self = Self::default();
    }

    /// Feed typed text. The match list is the caller's to
    /// refresh; until it does, the counter rests at the old
    /// matches only while the query is unchanged in spirit,
    /// so this clears matches the moment the query moves and
    /// the counter never claims hits for text not searched.
    pub fn set_query(&mut self, query: impl Into<String>) {
        let query = query.into();
        if query != self.query {
            self.query = query;
            self.matches.clear();
            self.current = None;
            self.failed = false;
        }
    }

    /// Hand over the archive's matches for the standing
    /// query. The standing match becomes the newest, where
    /// native lands first (the conversation already rests at
    /// its end), and stepping up walks into history.
    pub fn set_matches(&mut self, matches: Vec<MessageId>) {
        self.current = matches.len().checked_sub(1);
        self.matches = matches;
    }

    /// The standing match, if any.
    #[must_use]
    pub fn current_match(&self) -> Option<MessageId> {
        self.current.and_then(|index| self.matches.get(index).copied())
    }

    /// Step to the next (newer) match, clamped at the
    /// newest. Returns the match to scroll to, `None` when
    /// there is nothing to step through.
    pub fn step_next(&mut self) -> Option<MessageId> {
        self.step(1)
    }

    /// Step to the previous (older) match, clamped at the
    /// oldest.
    pub fn step_previous(&mut self) -> Option<MessageId> {
        self.step(-1)
    }

    fn step(&mut self, delta: i64) -> Option<MessageId> {
        if self.matches.is_empty() {
            self.current = None;
            return None;
        }
        // No standing match steps from the newest, where a
        // fresh query lands; the clamp keeps both ends
        // standing instead of wrapping to the far end.
        let len = self.matches.len() as i64;
        let from = self.current.map_or(len - 1, |index| index as i64);
        let next = (from + delta).clamp(0, len - 1);
        self.current = usize::try_from(next).ok();
        self.current_match()
    }

    /// Jump the standing match to a message the user tapped
    /// in a results list. `false` when the message is not a
    /// standing match.
    pub fn jump_to(&mut self, message_id: MessageId) -> bool {
        match self.matches.iter().position(|id| *id == message_id) {
            Some(index) => {
                self.current = Some(index);
                true
            }
            None => false,
        }
    }

    /// The counter the bar paints: `3/12` while matches
    /// stand, empty while the query is blank, and the
    /// catalog's no-results line once a query found nothing.
    /// The caller passes the locale so the line localizes.
    #[must_use]
    pub fn counter_label(&self, locale: Locale) -> String {
        if self.query.trim().is_empty() {
            String::new()
        } else if self.failed {
            pick(locale, "Search failed", "Pencarian gagal").to_owned()
        } else if self.matches.is_empty() {
            i18n::t("search.no_results", locale).to_owned()
        } else {
            format!("{}/{}", self.current.map_or(0, |index| index + 1), self.matches.len())
        }
    }

    /// Whether the previous (older) stepper answers: a step
    /// would move, so it rests disabled on the oldest match
    /// and with no matches at all.
    #[must_use]
    pub fn can_step_previous(&self) -> bool {
        self.can_step(-1)
    }

    /// Whether the next (newer) stepper answers, the mirror
    /// of [`InChatState::can_step_previous`] at the newest.
    #[must_use]
    pub fn can_step_next(&self) -> bool {
        self.can_step(1)
    }

    fn can_step(&self, delta: i64) -> bool {
        if self.matches.is_empty() {
            return false;
        }
        let len = self.matches.len() as i64;
        let from = self.current.map_or(len - 1, |index| index as i64);
        (from + delta).clamp(0, len - 1) != from
    }
}

// ----------------------------------------------------------------
// Confirmations
// ----------------------------------------------------------------

/// A destructive or one-way step waiting on the alert
/// dialog. The dialog paints from this alone; confirming
/// reports [`SearchAction::Confirm`] and the caller runs
/// the step the variant names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirm {
    /// Unblock one contact, by opaque id and display name.
    Unblock { id: String, name: String },
    /// Delete one label, by id and name. Chats keep living;
    /// only the label goes.
    DeleteLabel { id: String, name: String },
    /// Forget every recent search.
    ClearRecent,
    /// Unarchive every selected archived chat.
    UnarchiveSelected { count: usize },
}

// ----------------------------------------------------------------
// State
// ----------------------------------------------------------------

/// Caller-owned state for the whole search family. One
/// query per page, so leaving a page and returning finds
/// the search as it was left; the global query is the one
/// that feeds recent searches.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SearchState {
    /// The open page.
    pub page: SearchPage,
    /// Global query as typed.
    pub global_query: String,
    /// The standing filter chip.
    pub filter: SearchFilter,
    /// The standing kind chip.
    pub kind_filter: KindFilter,
    /// The standing date filter's label; `None` searches
    /// all dates. Kept beside [`SearchState::date_day`]
    /// for the chip and for hits that carry only a label.
    pub date_filter: Option<String>,
    /// The standing date filter as an epoch day.
    pub date_day: Option<i64>,
    /// The calendar picker stands open over the panel.
    pub date_picker_open: bool,
    /// The calendar's shown month, `(year, month)`.
    pub date_shown: (i64, u32),
    /// Today as an epoch day, stamped by the caller from
    /// its snapshot clock before the picker opens; days
    /// after it cannot be picked.
    pub today_day: i64,
    /// Recent searches, newest first, capped and deduped.
    pub recent: Vec<String>,
    /// Starred page query.
    pub starred_query: String,
    /// Labels page query.
    pub labels_query: String,
    /// Label-chats page query.
    pub label_chats_query: String,
    /// Blocked page query.
    pub blocked_query: String,
    /// Archived page query.
    pub archived_query: String,
    /// Archived selection mode: rows toggle instead of open.
    pub archived_selecting: bool,
    /// Archived chats ticked for the bulk unarchive.
    pub archived_selected: Vec<ChatId>,
    /// In-chat search, independent of the panel pages.
    pub in_chat: InChatState,
    /// The confirmation standing over the panel, if any.
    pub confirm: Option<Confirm>,
    /// Scroll positions of the virtualized flat pages
    /// (labels, one label's chats, blocked, archived),
    /// kept across frames for `uniform_list`.
    pub labels_scroll: crate::r#virtual::ListScroll,
    /// One label's chats list scroll position.
    pub label_chats_scroll: crate::r#virtual::ListScroll,
    /// Blocked list scroll position.
    pub blocked_scroll: crate::r#virtual::ListScroll,
    /// Archived list scroll position.
    pub archived_scroll: crate::r#virtual::ListScroll,
}

impl SearchState {
    /// A fresh state on the global page.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The query the open page's pill paints.
    #[must_use]
    pub fn page_query(&self) -> &str {
        match self.page {
            SearchPage::Global => &self.global_query,
            SearchPage::Starred => &self.starred_query,
            SearchPage::Labels => &self.labels_query,
            SearchPage::LabelChats(_) => &self.label_chats_query,
            SearchPage::Blocked => &self.blocked_query,
            SearchPage::Archived => &self.archived_query,
        }
    }

    /// Feed typed text to the open page's query. The caller
    /// re-runs its search off the new value; this module
    /// only holds and paints it.
    pub fn set_page_query(&mut self, query: impl Into<String>) {
        let query = query.into();
        match self.page {
            SearchPage::Global => self.global_query = query,
            SearchPage::Starred => self.starred_query = query,
            SearchPage::Labels => self.labels_query = query,
            SearchPage::LabelChats(_) => self.label_chats_query = query,
            SearchPage::Blocked => self.blocked_query = query,
            SearchPage::Archived => self.archived_query = query,
        }
    }

    /// Clear the open page's query (the pill's clear disc).
    pub fn clear_page_query(&mut self) {
        self.set_page_query(String::new());
    }

    /// Remember a submitted global search: trimmed, deduped
    /// case-folded (the newest spelling wins), newest first,
    /// capped at [`MAX_RECENT_SEARCHES`]. A blank term is
    /// not a search and is not remembered.
    pub fn push_recent(&mut self, term: &str) {
        let term = term.trim();
        if term.is_empty() {
            return;
        }
        self.recent.retain(|standing| !standing.eq_ignore_ascii_case(term));
        self.recent.insert(0, term.to_owned());
        self.recent.truncate(MAX_RECENT_SEARCHES);
    }

    /// Forget one recent search by its exact term.
    pub fn remove_recent(&mut self, term: &str) {
        self.recent.retain(|standing| standing != term);
    }

    /// Chat hits standing under the chips, in caller order.
    #[must_use]
    pub fn visible_chat_hits<'a>(&self, props: &'a SearchProps) -> Vec<&'a ChatHit> {
        props.chat_hits.iter().filter(|hit| self.filter.matches(hit)).collect()
    }

    /// Message hits standing under the chips and the date
    /// filter, in caller order.
    #[must_use]
    pub fn visible_message_hits<'a>(&self, props: &'a SearchProps) -> Vec<&'a MessageHit> {
        props
            .message_hits
            .iter()
            .filter(|hit| self.filter.matches_message(hit))
            .filter(|hit| self.kind_filter.matches(hit))
            .filter(|hit| match (self.date_day, hit.sent_day) {
                (Some(day), Some(sent)) => sent == day,
                (Some(_), None) | (None, _) => {
                    self.date_filter.as_deref().is_none_or(|date| hit.date_label == date)
                }
            })
            .collect()
    }

    /// Starred rows the page query leaves standing, matched
    /// on body and chat name.
    #[must_use]
    pub fn visible_starred<'a>(&self, props: &'a SearchProps) -> Vec<&'a StarredItem> {
        props
            .starred
            .iter()
            .filter(|item| {
                contains_folded(&item.body, &self.starred_query)
                    || contains_folded(&item.chat_name, &self.starred_query)
            })
            .collect()
    }

    /// Labels the page query leaves standing.
    #[must_use]
    pub fn visible_labels<'a>(&self, props: &'a SearchProps) -> Vec<&'a Label> {
        props
            .labels
            .iter()
            .filter(|label| contains_folded(&label.name, &self.labels_query))
            .collect()
    }

    /// Label chats the page query leaves standing.
    #[must_use]
    pub fn visible_label_chats<'a>(&self, props: &'a SearchProps) -> Vec<&'a LabelChat> {
        props
            .label_chats
            .iter()
            .filter(|chat| contains_folded(&chat.name, &self.label_chats_query))
            .collect()
    }

    /// Blocked contacts the page query leaves standing,
    /// matched on name and detail line.
    #[must_use]
    pub fn visible_blocked<'a>(&self, props: &'a SearchProps) -> Vec<&'a BlockedItem> {
        props
            .blocked
            .iter()
            .filter(|item| {
                contains_folded(&item.name, &self.blocked_query)
                    || item
                        .detail
                        .as_deref()
                        .is_some_and(|detail| contains_folded(detail, &self.blocked_query))
            })
            .collect()
    }

    /// Archived chats the page query leaves standing.
    #[must_use]
    pub fn visible_archived<'a>(&self, props: &'a SearchProps) -> Vec<&'a ArchivedItem> {
        props
            .archived
            .iter()
            .filter(|item| contains_folded(&item.name, &self.archived_query))
            .collect()
    }

    /// Whether an archived chat is ticked.
    #[must_use]
    pub fn archived_is_selected(&self, chat_id: ChatId) -> bool {
        self.archived_selected.contains(&chat_id)
    }

    /// Tick or untick one archived chat.
    pub fn toggle_archived_selected(&mut self, chat_id: ChatId) {
        if let Some(index) = self.archived_selected.iter().position(|id| *id == chat_id) {
            self.archived_selected.remove(index);
        } else {
            self.archived_selected.push(chat_id);
        }
    }

    /// Leave archived selection mode and drop the ticks.
    pub fn end_archived_selection(&mut self) {
        self.archived_selecting = false;
        self.archived_selected.clear();
    }
}

// ----------------------------------------------------------------
// Actions
// ----------------------------------------------------------------

/// Everything the surfaces can ask their owner to do. The
/// owner runs [`SearchState::apply`] first; what it settles
/// needs nothing more, and what it refuses (`false`) is the
/// caller's to run against the backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchAction {
    /// Back chevron. Settles inside the module only from a
    /// label page to the labels list; elsewhere the caller
    /// owns the exit.
    Back,
    /// Open a destination page (kebab, rail, settings rows).
    OpenPage(SearchPage),
    /// A search pill was pressed; focus the caller's editor
    /// for the open page.
    FocusSearch,
    /// The pill's clear disc, or a no-match state's link.
    ClearSearch,
    /// Pick a filter chip.
    SelectFilter(SearchFilter),
    /// Pick a kind chip; picking the standing one clears
    /// the kind narrowing back to every kind.
    SelectKindFilter(KindFilter),
    /// The calendar chip: open the date picker.
    OpenDateFilter,
    /// The date chip's clear disc.
    ClearDateFilter,
    /// Close the calendar without picking.
    CloseDateFilter,
    /// Calendar: show the previous month.
    DatePrevMonth,
    /// Calendar: show the next month, never past today.
    DateNextMonth,
    /// Calendar: pick one epoch day; the picker closes
    /// and the results narrow to that day.
    PickDate(i64),
    /// Run a recent search again.
    RunRecent(String),
    /// Forget one recent search.
    RemoveRecent(String),
    /// Ask to forget every recent search (confirmation).
    AskClearRecent,
    /// Open a chat from results, recent, label or archived.
    OpenChat(ChatId),
    /// Jump to a message from global or starred results.
    OpenMessage { chat_id: ChatId, message_id: MessageId },
    /// Unstar one starred message.
    Unstar { chat_id: ChatId, message_id: MessageId },
    /// Create a label (the labels page's new row and disc).
    NewLabel,
    /// Edit one label.
    EditLabel(String),
    /// Ask to delete one label (confirmation).
    AskDeleteLabel { id: String, name: String },
    /// Remove one chat from the open label.
    RemoveFromLabel { label_id: String, chat_id: ChatId },
    /// Block a contact (the blocked page's add row).
    BlockContact,
    /// Ask to unblock one contact (confirmation).
    AskUnblock { id: String, name: String },
    /// Unarchive one archived chat.
    Unarchive(ChatId),
    /// Enter archived selection mode.
    StartArchivedSelection,
    /// Leave archived selection mode, dropping the ticks.
    EndArchivedSelection,
    /// Tick or untick one archived chat.
    ToggleArchivedSelected(ChatId),
    /// Ask to unarchive every ticked chat (confirmation).
    AskUnarchiveSelected,
    /// The failed load's retry.
    Retry,
    /// Confirm the standing dialog; the caller runs the step
    /// the [`Confirm`] variant names.
    Confirm,
    /// Cancel the standing dialog.
    CancelConfirm,
    /// In-chat bar: focus the caller's editor.
    FocusInChatSearch,
    /// In-chat bar: clear the query.
    ClearInChatSearch,
    /// In-chat bar: step to the next match. Settles the
    /// index; the caller scrolls to the new standing match.
    InChatNext,
    /// In-chat bar: step to the previous match.
    InChatPrevious,
    /// In-chat bar: close it.
    CloseInChatSearch,
}

/// Callback into the caller entity, a plain function pointer
/// so the render helpers stay stateless.
pub type SearchHandler<T> = fn(&mut T, SearchAction, &mut Context<T>);

impl SearchState {
    /// The pure transition for one action. Returns `true`
    /// when this module settled it and the caller only has
    /// to notify; `false` when the caller must run it
    /// (backend steps, focus, exits, scrolling). State is
    /// never half-moved on a refused action, except the
    /// documented pairs: confirming closes the dialog while
    /// the caller runs the step, stepping moves the index
    /// while the caller scrolls, and opening a global
    /// result remembers its term in recent searches.
    pub fn apply(&mut self, action: &SearchAction) -> bool {
        match action {
            SearchAction::Back if self.date_picker_open => {
                self.date_picker_open = false;
                true
            }
            SearchAction::Back => match self.page.parent() {
                Some(parent) => {
                    self.page = parent;
                    true
                }
                None => false,
            },
            SearchAction::OpenPage(page) => {
                self.page = page.clone();
                if !matches!(self.page, SearchPage::Archived) {
                    self.end_archived_selection();
                }
                true
            }
            SearchAction::FocusSearch | SearchAction::FocusInChatSearch => false,
            SearchAction::ClearSearch => {
                self.clear_page_query();
                true
            }
            SearchAction::SelectFilter(filter) => {
                self.filter = *filter;
                true
            }
            SearchAction::SelectKindFilter(kind) => {
                // The kind row has no All chip to return to,
                // so the standing chip toggles back to the
                // resting state; any other chip replaces it.
                self.kind_filter = if self.kind_filter == *kind { KindFilter::All } else { *kind };
                true
            }
            SearchAction::OpenDateFilter => {
                let (year, month, _) = civil_from_days(self.date_day.unwrap_or(self.today_day));
                self.date_shown = (year, month);
                self.date_picker_open = true;
                true
            }
            SearchAction::ClearDateFilter => {
                self.date_filter = None;
                self.date_day = None;
                self.date_picker_open = false;
                true
            }
            SearchAction::CloseDateFilter => {
                self.date_picker_open = false;
                true
            }
            SearchAction::DatePrevMonth => {
                if let Some(shown) = shift_month(self.date_shown, -1) {
                    self.date_shown = shown;
                }
                true
            }
            SearchAction::DateNextMonth => {
                let (year, month, _) = civil_from_days(self.today_day);
                if self.date_shown < (year, month) {
                    if let Some(shown) = shift_month(self.date_shown, 1) {
                        self.date_shown = shown;
                    }
                }
                true
            }
            SearchAction::PickDate(day) => {
                if *day <= self.today_day {
                    self.date_day = Some(*day);
                    self.date_filter = Some(date_label_en(*day));
                    self.date_picker_open = false;
                }
                true
            }
            SearchAction::RunRecent(term) => {
                self.global_query = term.clone();
                self.push_recent(term);
                true
            }
            SearchAction::RemoveRecent(term) => {
                self.remove_recent(term);
                true
            }
            SearchAction::AskClearRecent => {
                self.confirm = Some(Confirm::ClearRecent);
                true
            }
            SearchAction::OpenChat(_) | SearchAction::OpenMessage { .. } => {
                // Opening a global result is the search
                // submitted, the native recent rule: the
                // term is remembered even when Enter never
                // stood. The caller still opens the chat,
                // the documented refused pair.
                if self.page == SearchPage::Global {
                    let query = self.global_query.clone();
                    self.push_recent(&query);
                }
                false
            }
            SearchAction::Unstar { .. } => false,
            SearchAction::NewLabel | SearchAction::EditLabel(_) => false,
            SearchAction::AskDeleteLabel { id, name } => {
                self.confirm = Some(Confirm::DeleteLabel { id: id.clone(), name: name.clone() });
                true
            }
            SearchAction::RemoveFromLabel { .. } => false,
            SearchAction::BlockContact => false,
            SearchAction::AskUnblock { id, name } => {
                self.confirm = Some(Confirm::Unblock { id: id.clone(), name: name.clone() });
                true
            }
            SearchAction::Unarchive(_) => false,
            SearchAction::StartArchivedSelection => {
                self.archived_selecting = true;
                true
            }
            SearchAction::EndArchivedSelection => {
                self.end_archived_selection();
                true
            }
            SearchAction::ToggleArchivedSelected(chat_id) => {
                self.toggle_archived_selected(*chat_id);
                true
            }
            SearchAction::AskUnarchiveSelected => {
                if self.archived_selected.is_empty() {
                    return true;
                }
                self.confirm =
                    Some(Confirm::UnarchiveSelected { count: self.archived_selected.len() });
                true
            }
            SearchAction::Retry => false,
            SearchAction::Confirm => {
                // The dialog closes here. Clearing recents is
                // the one step this module owns outright and
                // settles; every other confirmation hands its
                // step back, and the caller reads the variant
                // off `confirm` before applying.
                match self.confirm.take() {
                    Some(Confirm::ClearRecent) => {
                        self.recent.clear();
                        true
                    }
                    Some(_) => false,
                    None => true,
                }
            }
            SearchAction::CancelConfirm => {
                self.confirm = None;
                true
            }
            SearchAction::ClearInChatSearch => {
                self.in_chat.set_query(String::new());
                true
            }
            SearchAction::InChatNext => {
                self.in_chat.step_next();
                false
            }
            SearchAction::InChatPrevious => {
                self.in_chat.step_previous();
                false
            }
            SearchAction::CloseInChatSearch => {
                self.in_chat.close();
                true
            }
        }
    }
}

// ----------------------------------------------------------------
// Render helpers
// ----------------------------------------------------------------

/// Row hover wash: the panel mixed toward the search rung,
/// the `chat_list` derivation (the theme table carries no
/// dedicated row-wash token, UNVERIFIED against a capture).
fn row_hover(theme: Theme) -> Color {
    theme.colors.bg_panel.mix(theme.colors.bg_search, 0.55)
}

/// A pressable row or control: id, a11y node, hover wash,
/// one action. The caller adds geometry and children.
fn pressable<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    node: a11y::A11y,
    action: SearchAction,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Stateful<Div> {
    let hover = row_hover(theme);
    node.apply(div().id(id).cursor_pointer().hover(move |style| style.bg(hover.gpui()))).on_click(
        cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }),
    )
}

/// A round icon control: hit target, hover wash, one action,
/// the real icon asset inside. `selected` paints the filled
/// asset, for toggles that stand on.
#[allow(clippy::too_many_arguments)]
fn icon_button<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    icon: Icon,
    label: String,
    ink: Color,
    selected: bool,
    action: SearchAction,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Stateful<Div> {
    // Icon controls nest inside pressable rows (unstar in
    // the starred card, edit and delete in a label row, the
    // clear disc in the pill): the tap stops here so the
    // row under it never also opens.
    a11y::button(label)
        .apply(div().id(id).cursor_pointer().hover(move |style| style.bg(row_hover(theme).gpui())))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            cx.stop_propagation();
            on_action(this, action.clone(), cx);
        }))
        .size(px(theme.layout.hit_target_min))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .child(icons::element(icon, icons::SIZE_CONTROL, ink, selected))
}

/// A disabled icon control: same seat, faint ink, no click,
/// so a stepper with no matches looks as inert as it is.
fn icon_button_disabled(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    icon: Icon,
    label: String,
) -> Stateful<Div> {
    a11y::button(label)
        .with_disabled(true)
        .apply(div().id(id))
        .size(px(theme.layout.hit_target_min))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .child(icons::element_resting(icon, icons::SIZE_CONTROL, theme.colors.text_faint))
}

/// Avatar seat through the shared facade: the native
/// default form until this surface's model carries photos.
fn avatar(theme: Theme, name: &str, group: bool) -> AnyElement {
    let kind =
        if group { crate::avatar::AvatarKind::Group } else { crate::avatar::AvatarKind::Person };
    crate::avatar::element(theme, name, kind, None, theme.layout.avatar_list)
}

/// Unread badge: the native green disc, quiet on muted
/// chats, capped the way the chat list caps it.
/// The mention circle beside the count pill, the chat
/// list badge stack on the search row: badge fill and
/// ink at the pill's height, never greyed by mute.
fn mention_badge(theme: Theme) -> Div {
    let colors = theme.colors;
    div()
        .size(px(BADGE_H))
        .flex_none()
        .rounded_full()
        .bg(colors.badge_bg.gpui())
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(theme.type_scale.caption))
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors.badge_text.gpui())
        .child("@")
}

fn unread_badge(theme: Theme, unread: u32, muted: bool) -> Div {
    let colors = theme.colors;
    let (fill, ink) = if muted {
        (colors.bg_search, colors.text_secondary)
    } else {
        (colors.badge_bg, colors.badge_text)
    };
    div()
        .min_w(px(BADGE_H))
        .h(px(BADGE_H))
        .px(px(theme.spacing.s1_5))
        .flex_none()
        .rounded_full()
        .bg(fill.gpui())
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(theme.type_scale.caption))
        .font_weight(FontWeight::MEDIUM)
        .text_color(ink.gpui())
        .child(if unread > 99 { "99+".to_owned() } else { unread.to_string() })
}

/// The Archived tag a result row wears when its chat lives
/// in the archive.
fn archived_tag(theme: Theme, locale: Locale) -> Div {
    let colors = theme.colors;
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(theme.spacing.s1))
        .px(px(theme.spacing.s2))
        .py(px(theme.spacing.half))
        .rounded_full()
        .bg(colors.bg_search.gpui())
        .text_size(px(theme.type_scale.caption))
        .text_color(colors.text_secondary.gpui())
        .child(icons::element_resting(Icon::Archive, icons::SIZE_BADGE, colors.text_secondary))
        .child(i18n::t("chats.filter_archived", locale).to_owned())
}

/// Text with the query's matches highlighted: the selection
/// wash and semibold on every match, the standing occurrence
/// (in-chat search) one step stronger. `current` counts
/// matches inside this text only; `None` highlights all
/// alike, the global-results paint. Segments wrap as words
/// only where the caller gives the div room; row snippets
/// window first through [`snippet_segments`].
#[must_use]
pub fn render_highlighted_text(
    theme: Theme,
    text: &str,
    query: &str,
    current: Option<usize>,
) -> Div {
    let segments: Vec<(String, bool)> = highlight_segments(text, query);
    highlighted_segments(theme, &segments, current)
}

/// [`render_highlighted_text`] over pre-windowed segments,
/// for snippets that cut around the first match.
fn highlighted_segments(theme: Theme, segments: &[(String, bool)], current: Option<usize>) -> Div {
    let colors = theme.colors;
    let mut match_index = 0usize;
    let spans: Vec<Div> = segments
        .iter()
        .map(|(segment, is_match)| {
            let span = div().child(segment.clone());
            if !is_match {
                return span;
            }
            let standing = current == Some(match_index);
            match_index += 1;
            let wash =
                if standing { colors.accent.mix(colors.bg_panel, 0.45) } else { colors.selection };
            span.bg(wash.gpui())
                .rounded(px(theme.radius.tiny))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary.gpui())
        })
        .collect();
    div().flex().flex_wrap().children(spans)
}

/// One search pill: search glyph, query or placeholder, the
/// clear disc while a query stands. Editing is the caller's
/// text field; the pill reports focus and clear.
#[allow(clippy::too_many_arguments)]
fn search_pill<T: 'static>(
    theme: Theme,
    locale: Locale,
    id: &'static str,
    query: &str,
    placeholder: &str,
    focus_action: SearchAction,
    clear_action: SearchAction,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let empty = query.is_empty();
    let node = a11y::search_input(placeholder.to_owned(), query.to_owned(), placeholder.to_owned());
    let mut pill = node
        .apply(div().id(id))
        .h(px(theme.layout.search_pill))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .rounded_full()
        .bg(colors.bg_search.gpui())
        .cursor_pointer()
        .child(icons::element_resting(Icon::Search, icons::SIZE_CONTROL, colors.text_faint))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.dialog_body))
                .text_color(if empty { colors.text_secondary } else { colors.text_primary }.gpui())
                .child(if empty { placeholder.to_owned() } else { query.to_owned() }),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, focus_action.clone(), cx);
        }));
    if !empty {
        pill = pill.child(icon_button(
            theme,
            (id, 1usize),
            Icon::X,
            i18n::t("search.clear", locale).to_owned(),
            colors.text_secondary,
            false,
            clear_action,
            cx,
            on_action,
        ));
    }
    pill
}

/// One filter chip: the chat list's chip anatomy, selected
/// on the chip-active rung with accent ink, counted where
/// the native chip counts.
#[allow(clippy::too_many_arguments)]
fn chip<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    label: String,
    selected: bool,
    action: SearchAction,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let ring = colors.bg_panel.mix(colors.text_primary, if theme.is_dark() { 0.10 } else { 0.20 });
    let (fill, ink) = if selected {
        (colors.chip_active, colors.accent)
    } else {
        (colors.bg_panel, colors.text_secondary)
    };
    a11y::toggle_button(label.clone(), selected)
        .apply(div().id(id))
        .h(px(CHIP_H))
        .flex_none()
        .px(px(theme.spacing.s3))
        .rounded_full()
        .flex()
        .items_center()
        .gap(px(theme.spacing.s1_5))
        .bg(fill.gpui())
        .border_1()
        .border_color(ring.gpui())
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .text_color(ink.gpui())
        .cursor_pointer()
        .child(label)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }))
}

/// A section title over a results or recent list: the quiet
/// caption voice, heading role for skimming.
fn section_title(theme: Theme, label: &str, index: usize) -> Stateful<Div> {
    a11y::heading(label.to_owned(), 2)
        .apply(div().id(("search-section", index)))
        .px(px(theme.spacing.s4))
        .pt(px(theme.spacing.s4))
        .pb(px(theme.spacing.s1_5))
        .text_size(px(theme.type_scale.caption))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.text_secondary.gpui())
        .child(label.to_owned())
}

/// The native empty state: glyph disc, title, caption, and
/// the one recovery action where the page offers one. No
/// illustration is invented; the disc carries the page icon.
#[allow(clippy::too_many_arguments)]
fn empty_state<T: 'static>(
    theme: Theme,
    icon: Icon,
    title: &str,
    caption: Option<&str>,
    action: Option<(String, SearchAction)>,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    let colors = theme.colors;
    let mut col = div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s3))
        .px(px(theme.spacing.s6))
        .child(
            div()
                .size(px(72.0))
                .rounded_full()
                .bg(colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(icon, icons::SIZE_DISPLAY, colors.text_faint)),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.body))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary.gpui())
                .child(title.to_owned()),
        );
    if let Some(caption) = caption {
        col = col.child(
            div()
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(caption.to_owned()),
        );
    }
    if let Some((label, action)) = action {
        col = col.child(
            pressable(
                theme,
                "search-empty-action",
                a11y::button(label.clone()),
                action,
                cx,
                on_action,
            )
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s2))
            .rounded(px(theme.radius.button_medium))
            .text_size(px(theme.type_scale.body2))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.accent.gpui())
            .child(label),
        );
    }
    col
}

/// Loading rows: blank rungs at row height under a polite
/// status line. Native has no skeleton shimmer, so nothing
/// pulses; the rows simply rest until data lands.
fn loading_state(theme: Theme, strings: &Strings) -> Div {
    let colors = theme.colors;
    let rows: Vec<Div> = (0..5)
        .map(|_| {
            div()
                .h(px(ROW_H))
                .mx(px(theme.spacing.s4))
                .my(px(theme.spacing.s1))
                .rounded(px(theme.radius.small))
                .bg(colors.bg_tile.gpui())
        })
        .collect();
    div()
        .flex_1()
        .flex()
        .flex_col()
        .pt(px(theme.spacing.s3))
        .child(
            a11y::status(strings.loading.to_owned())
                .apply(div().id("search-loading"))
                .px(px(theme.spacing.s4))
                .pb(px(theme.spacing.s2))
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(strings.loading.to_owned()),
        )
        .children(rows)
}

/// The failed load: the caller's reason as an alert, with
/// the retry the honesty rule requires.
fn failed_state<T: 'static>(
    theme: Theme,
    strings: &Strings,
    reason: &str,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    empty_state(
        theme,
        Icon::Info,
        reason,
        None,
        Some((strings.retry.to_owned(), SearchAction::Retry)),
        cx,
        on_action,
    )
}

/// The no-match state a query with no hits earns, distinct
/// from every page's true empty state, with the clear link
/// the chat list's empty state offers.
fn no_match_state<T: 'static>(
    theme: Theme,
    locale: Locale,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    empty_state(
        theme,
        Icon::Search,
        i18n::t("search.no_results", locale),
        Some(i18n::t("chats.no_match_caption", locale)),
        Some((i18n::t("search.clear", locale).to_owned(), SearchAction::ClearSearch)),
        cx,
        on_action,
    )
}

// ----------------------------------------------------------------
// Header and rows
// ----------------------------------------------------------------

/// Destination header: back chevron, semibold title, and the
/// page's trailing discs. Global search wears the same
/// header over its pill, the way the archived destination
/// swaps the chat-list header.
fn header<T: 'static>(
    theme: Theme,
    locale: Locale,
    title: String,
    subtitle: Option<String>,
    trailing: Vec<AnyElement>,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    let colors = theme.colors;
    let mut title_col = div().flex_1().overflow_hidden().flex().flex_col().child(
        div()
            .overflow_hidden()
            .truncate()
            .text_size(px(theme.type_scale.heading))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text_primary.gpui())
            .child(title),
    );
    if let Some(subtitle) = subtitle {
        title_col = title_col.child(
            div()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(subtitle),
        );
    }
    div()
        .h(px(theme.layout.header))
        .flex_none()
        .px(px(theme.spacing.s2))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s1))
        .child(icon_button(
            theme,
            "search-back",
            Icon::ArrowBack,
            i18n::t("common.back", locale).to_owned(),
            colors.text_secondary,
            false,
            SearchAction::Back,
            cx,
            on_action,
        ))
        .child(title_col)
        .children(trailing)
}

/// One chat row, the chat-list anatomy: avatar seat, name
/// with the query highlighted, preview under it, time and
/// badge at the right edge, pin and mute glyphs beside the
/// badge, the Archived tag where the chat is archived.
#[allow(clippy::too_many_arguments)]
fn chat_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    hit: &ChatHit,
    query: &str,
    position: usize,
    size: usize,
    action: SearchAction,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let label = a11y::chat_row_label(
        &hit.name,
        hit.unread_count,
        hit.mentioned,
        hit.muted,
        hit.pinned,
        locale,
    );
    let mut name_row = div().flex().items_center().gap(px(theme.spacing.s2)).child(
        div()
            .flex_1()
            .overflow_hidden()
            .text_size(px(theme.type_scale.body))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.text_primary.gpui())
            .child(render_highlighted_text(theme, &hit.name, query, None)),
    );
    if hit.archived {
        name_row = name_row.child(archived_tag(theme, locale));
    }
    let mut meta = div().flex_none().flex().flex_col().items_end().gap(px(theme.spacing.s1)).child(
        div()
            .text_size(px(theme.type_scale.caption))
            .text_color(
                if hit.unread_count > 0 && !hit.muted { colors.accent } else { colors.text_faint }
                    .gpui(),
            )
            .child(hit.time_label.clone()),
    );
    let mut glyphs = div().flex().items_center().gap(px(theme.spacing.s1_5));
    if hit.muted {
        glyphs =
            glyphs.child(icons::element_resting(Icon::BellOff, icons::SIZE_ROW, colors.text_faint));
    }
    if hit.pinned {
        glyphs = glyphs.child(icons::element(Icon::Pin, icons::SIZE_ROW, colors.text_faint, true));
    }
    if hit.mentioned {
        glyphs = glyphs.child(mention_badge(theme));
    }
    if hit.unread_count > 0 {
        glyphs = glyphs.child(unread_badge(theme, hit.unread_count, hit.muted));
    }
    meta = meta.child(glyphs);
    pressable(
        theme,
        ("search-chat", hit.chat_id.0 as usize),
        a11y::list_item(label, false, position, size),
        action,
        cx,
        on_action,
    )
    .min_h(px(ROW_H))
    .px(px(theme.spacing.s4))
    .py(px(theme.spacing.s2_5))
    .flex()
    .items_center()
    .gap(px(theme.spacing.s3))
    .child(avatar(theme, &hit.name, hit.group))
    .child(
        div()
            .flex_1()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(px(theme.spacing.half))
            .child(name_row)
            .child(
                div()
                    .overflow_hidden()
                    .truncate()
                    .text_size(px(theme.type_scale.body2))
                    .text_color(colors.text_secondary.gpui())
                    .child(hit.preview.clone()),
            ),
    )
    .child(meta)
}

/// One message result row: chat name and date on the title
/// line, sender and kind under it where they apply, and the
/// snippet windowed around its first match with every match
/// highlighted.
#[allow(clippy::too_many_arguments)]
fn message_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    hit: &MessageHit,
    query: &str,
    position: usize,
    size: usize,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let label = format!("{}, {}", hit.chat_name, hit.snippet);
    let mut title_row = div().flex().items_center().gap(px(theme.spacing.s2)).child(
        div()
            .flex_1()
            .overflow_hidden()
            .truncate()
            .text_size(px(theme.type_scale.body))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.text_primary.gpui())
            .child(hit.chat_name.clone()),
    );
    if hit.starred {
        title_row = title_row.child(icons::element(
            Icon::Star,
            icons::SIZE_ROW,
            colors.text_secondary,
            true,
        ));
    }
    if hit.chat_archived {
        title_row = title_row.child(archived_tag(theme, locale));
    }
    title_row = title_row.child(
        div()
            .flex_none()
            .text_size(px(theme.type_scale.caption))
            .text_color(colors.text_faint.gpui())
            .child(hit.date_label.clone()),
    );
    let mut snippet_row = div()
        .flex()
        .items_center()
        .gap(px(theme.spacing.s1_5))
        .text_size(px(theme.type_scale.body2))
        .text_color(colors.text_secondary.gpui());
    if let Some(icon) = hit.kind.icon() {
        snippet_row =
            snippet_row.child(icons::element_resting(icon, icons::SIZE_ROW, colors.text_secondary));
    }
    if let Some(sender) = &hit.sender_label {
        snippet_row = snippet_row
            .child(div().flex_none().font_weight(FontWeight::MEDIUM).child(format!("{sender}:")));
    }
    if hit.snippet.is_empty() {
        if let Some(kind_label) = hit.kind.label(locale, strings) {
            snippet_row = snippet_row.child(div().child(kind_label.to_owned()));
        }
    } else {
        snippet_row =
            snippet_row.child(div().flex_1().overflow_hidden().child(highlighted_segments(
                theme,
                &snippet_segments(&hit.snippet, query, SNIPPET_CHARS),
                None,
            )));
    }
    pressable(
        theme,
        ("search-message", hit.message_id.0 as usize),
        a11y::list_item(label, false, position, size),
        SearchAction::OpenMessage { chat_id: hit.chat_id, message_id: hit.message_id },
        cx,
        on_action,
    )
    .min_h(px(ROW_H))
    .px(px(theme.spacing.s4))
    .py(px(theme.spacing.s2_5))
    .flex()
    .items_center()
    .gap(px(theme.spacing.s3))
    .child(avatar(theme, &hit.chat_name, hit.chat_group))
    .child(
        div()
            .flex_1()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(px(theme.spacing.half))
            .child(title_row)
            .child(snippet_row),
    )
}

// ----------------------------------------------------------------
// Global search page
// ----------------------------------------------------------------

/// The chip rows under the global pill: the counted filter
/// chips, then the kind chips and the date chip. Counts
/// rest on the caller hits before narrowing, so a chip
/// never promises rows its own narrowing would hide.
fn global_chips<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &SearchState,
    props: &SearchProps,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    let filter_chips: Vec<AnyElement> = SearchFilter::ALL
        .iter()
        .enumerate()
        .map(|(index, filter)| {
            let count = props.chat_hits.iter().filter(|hit| filter.matches(hit)).count();
            let name = i18n::t(filter.label_key(), locale);
            let label = if *filter != SearchFilter::All && count > 0 {
                format!("{name} {count}")
            } else {
                name.to_owned()
            };
            chip(
                theme,
                ("search-filter", index),
                label,
                state.filter == *filter,
                SearchAction::SelectFilter(*filter),
                cx,
                on_action,
            )
            .into_any_element()
        })
        .collect();
    let mut kind_chips: Vec<AnyElement> = KindFilter::CHIPS
        .iter()
        .enumerate()
        .map(|(index, kind)| {
            chip(
                theme,
                ("search-kind", index),
                kind.label(strings).to_owned(),
                state.kind_filter == *kind,
                SearchAction::SelectKindFilter(*kind),
                cx,
                on_action,
            )
            .into_any_element()
        })
        .collect();
    // The date chip: the calendar seat while no date stands,
    // the standing date with its clear disc once one does.
    match &state.date_filter {
        None => kind_chips.push(
            pressable(
                theme,
                "search-date",
                a11y::button(strings.search_by_date.to_owned()),
                SearchAction::OpenDateFilter,
                cx,
                on_action,
            )
            .h(px(CHIP_H))
            .flex_none()
            .px(px(theme.spacing.s3))
            .rounded_full()
            .flex()
            .items_center()
            .gap(px(theme.spacing.s1_5))
            .border_1()
            .border_color(
                theme
                    .colors
                    .bg_panel
                    .mix(theme.colors.text_primary, if theme.is_dark() { 0.10 } else { 0.20 })
                    .gpui(),
            )
            .text_size(px(theme.type_scale.body2))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.colors.text_secondary.gpui())
            .child(icons::element_resting(
                Icon::CalendarSearch,
                icons::SIZE_ROW,
                theme.colors.text_secondary,
            ))
            .child(strings.search_by_date.to_owned())
            .into_any_element(),
        ),
        Some(date) => kind_chips.push(
            chip(
                theme,
                "search-date-standing",
                state.date_day.map_or_else(|| date.clone(), |day| date_label(day, locale)),
                true,
                SearchAction::ClearDateFilter,
                cx,
                on_action,
            )
            .into_any_element(),
        ),
    }
    // Both rows wrap inside the panel inset. The kind row
    // plus the date chip is wider than the 440 panel, so a
    // single clipped row cut a chip at the right edge
    // (batch 8 critic); wrapping keeps every chip whole
    // and reachable, the native search filter behavior at
    // panel width.
    div()
        .flex_none()
        .px(px(theme.spacing.s4))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s2))
        .child(chip_row(theme, filter_chips))
        .child(chip_row(theme, kind_chips))
}

/// One wrapping chip row: chips keep their native size
/// and flow onto the next line instead of clipping.
fn chip_row(theme: Theme, chips: Vec<AnyElement>) -> Div {
    div().w_full().flex().flex_wrap().items_center().gap(px(theme.spacing.s2)).children(chips)
}

/// Recent searches and recent chats, the panel an empty
/// query paints. Either section stands alone when the other
/// is empty; both empty is the true empty state, not a
/// fabricated history.
fn recent_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &SearchState,
    props: &SearchProps,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    let colors = theme.colors;
    if state.recent.is_empty() && props.recent_chats.is_empty() {
        return empty_state(
            theme,
            Icon::Search,
            i18n::t("chats.search_hint", locale),
            Some(i18n::t("chats.search_name_number_username", locale)),
            None,
            cx,
            on_action,
        );
    }
    let mut body = div()
        .id("search-recent-scroll")
        .flex_1()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pb(px(theme.spacing.s4));
    if !state.recent.is_empty() {
        body = body.child(section_title(theme, strings.recent_searches, 0));
        let rows: Vec<AnyElement> = state
            .recent
            .iter()
            .enumerate()
            .map(|(index, term)| {
                let row = pressable(
                    theme,
                    ("search-recent", index),
                    a11y::list_item(term.clone(), false, index + 1, state.recent.len()),
                    SearchAction::RunRecent(term.clone()),
                    cx,
                    on_action,
                )
                .min_h(px(48.0))
                .px(px(theme.spacing.s4))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(icons::element_resting(
                    Icon::Schedule,
                    icons::SIZE_CONTROL,
                    colors.text_faint,
                ))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body))
                        .text_color(colors.text_primary.gpui())
                        .child(term.clone()),
                )
                .child(icon_button(
                    theme,
                    ("search-recent-remove", index),
                    Icon::X,
                    strings.remove_recent.to_owned(),
                    colors.text_faint,
                    false,
                    SearchAction::RemoveRecent(term.clone()),
                    cx,
                    on_action,
                ));
                row.into_any_element()
            })
            .collect();
        body = body.children(rows).child(
            pressable(
                theme,
                "search-clear-recent",
                a11y::button(strings.clear_recent.to_owned()),
                SearchAction::AskClearRecent,
                cx,
                on_action,
            )
            .min_h(px(48.0))
            .px(px(theme.spacing.s4))
            .flex()
            .items_center()
            .text_size(px(theme.type_scale.body2))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.accent.gpui())
            .child(strings.clear_recent.to_owned()),
        );
    }
    if !props.recent_chats.is_empty() {
        body = body.child(section_title(theme, strings.recent_chats, 1));
        let size = props.recent_chats.len();
        let rows: Vec<AnyElement> = props
            .recent_chats
            .iter()
            .enumerate()
            .map(|(index, hit)| {
                chat_row(
                    theme,
                    locale,
                    hit,
                    "",
                    index + 1,
                    size,
                    SearchAction::OpenChat(hit.chat_id),
                    cx,
                    on_action,
                )
                .into_any_element()
            })
            .collect();
        body = body.children(rows);
    }
    div().flex_1().flex().flex_col().child(body)
}

/// The session-only scope caption: the honest bound over
/// results no archive stands behind, in the explainer voice
/// the archived page uses.
fn session_only_caption(theme: Theme, text: &str) -> Div {
    div()
        .flex_none()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2))
        .text_size(px(theme.type_scale.caption))
        .text_color(theme.colors.text_secondary.gpui())
        .child(text.to_owned())
}

/// The global page body under the pill and chips: recent
/// while the query is blank, else the two result sections,
/// loading and failure standing in for both.
fn global_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &SearchState,
    props: &SearchProps,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    match &props.load {
        LoadState::Loading => return loading_state(theme, strings),
        LoadState::Failed(reason) => return failed_state(theme, strings, reason, cx, on_action),
        LoadState::Ready => {}
    }
    if props.session_only && (!state.global_query.trim().is_empty() || state.date_day.is_some()) {
        let body = global_results_body(theme, locale, strings, state, props, cx, on_action);
        return div()
            .flex_1()
            .flex()
            .flex_col()
            .child(session_only_caption(theme, strings.session_only_search))
            .child(body);
    }
    global_results_body(theme, locale, strings, state, props, cx, on_action)
}

/// Global results under the scope caption, or whole when an
/// archive stands behind them.
#[allow(clippy::too_many_arguments)]
fn global_results_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &SearchState,
    props: &SearchProps,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    if state.global_query.trim().is_empty() && state.date_day.is_none() {
        return recent_body(theme, locale, strings, state, props, cx, on_action);
    }
    let chats = state.visible_chat_hits(props);
    let messages = state.visible_message_hits(props);
    if chats.is_empty() && messages.is_empty() {
        return no_match_state(theme, locale, cx, on_action);
    }
    let mut body = div()
        .id("search-global-scroll")
        .flex_1()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pb(px(theme.spacing.s4));
    if !chats.is_empty() {
        body = body.child(section_title(theme, strings.section_chats, 0));
        let size = chats.len();
        let rows: Vec<AnyElement> = chats
            .iter()
            .enumerate()
            .map(|(index, hit)| {
                chat_row(
                    theme,
                    locale,
                    hit,
                    &state.global_query,
                    index + 1,
                    size,
                    SearchAction::OpenChat(hit.chat_id),
                    cx,
                    on_action,
                )
                .into_any_element()
            })
            .collect();
        body = body.children(rows);
    }
    if !messages.is_empty() {
        body = body.child(section_title(theme, strings.section_messages, 1));
        let size = messages.len();
        let rows: Vec<AnyElement> = messages
            .iter()
            .enumerate()
            .map(|(index, hit)| {
                message_row(
                    theme,
                    locale,
                    strings,
                    hit,
                    &state.global_query,
                    index + 1,
                    size,
                    cx,
                    on_action,
                )
                .into_any_element()
            })
            .collect();
        body = body.children(rows);
    }
    div().flex_1().flex().flex_col().child(body)
}

// ----------------------------------------------------------------
// Destination pages
// ----------------------------------------------------------------

/// The pill row every destination page carries under its
/// header, in the panel inset.
fn page_pill<T: 'static>(
    theme: Theme,
    locale: Locale,
    state: &SearchState,
    placeholder: &str,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    div().flex_none().px(px(theme.spacing.s4)).pb(px(theme.spacing.s2)).child(search_pill(
        theme,
        locale,
        "search-page-pill",
        state.page_query(),
        placeholder,
        SearchAction::FocusSearch,
        SearchAction::ClearSearch,
        cx,
        on_action,
    ))
}

/// Starred messages: search pill, then the starred cards.
/// The card rests on the bubble rung of its direction, the
/// chat name and date on its title line, the body under it
/// with the page query highlighted, unstar at the edge.
fn starred_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &SearchState,
    props: &SearchProps,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    match &props.load {
        LoadState::Loading => return loading_state(theme, strings),
        LoadState::Failed(reason) => return failed_state(theme, strings, reason, cx, on_action),
        LoadState::Ready => {}
    }
    if props.session_only {
        let body = starred_rows_body(theme, locale, strings, state, props, cx, on_action);
        return div()
            .flex_1()
            .flex()
            .flex_col()
            .child(session_only_caption(theme, strings.session_only_starred))
            .child(body);
    }
    starred_rows_body(theme, locale, strings, state, props, cx, on_action)
}

/// Starred rows under the scope caption, or whole when an
/// archive stands behind them.
#[allow(clippy::too_many_arguments)]
fn starred_rows_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &SearchState,
    props: &SearchProps,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    let colors = theme.colors;
    if props.starred.is_empty() {
        return empty_state(
            theme,
            Icon::Star,
            strings.starred_empty,
            Some(strings.starred_empty_caption),
            None,
            cx,
            on_action,
        );
    }
    let visible = state.visible_starred(props);
    if visible.is_empty() {
        return no_match_state(theme, locale, cx, on_action);
    }
    let size = visible.len();
    let rows: Vec<AnyElement> = visible
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let label = format!("{}, {}", item.chat_name, item.body);
            let mut title_row = div()
                .flex()
                .items_center()
                .gap(px(theme.spacing.s2))
                .child(icons::element(Icon::Star, icons::SIZE_ROW, colors.text_secondary, true))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body2))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary.gpui())
                        .child(item.chat_name.clone()),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_faint.gpui())
                        .child(item.date_label.clone()),
                );
            if let Some(sender) = &item.sender_label {
                title_row = title_row.child(
                    div()
                        .flex_none()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_secondary.gpui())
                        .child(sender.clone()),
                );
            }
            let mut body_row = div()
                .flex()
                .items_center()
                .gap(px(theme.spacing.s1_5))
                .text_size(px(theme.type_scale.body))
                .text_color(colors.text_primary.gpui());
            if let Some(icon) = item.kind.icon() {
                body_row = body_row.child(icons::element_resting(
                    icon,
                    icons::SIZE_ROW,
                    colors.text_secondary,
                ));
            }
            if item.body.is_empty() {
                if let Some(kind_label) = item.kind.label(locale, strings) {
                    body_row = body_row.child(div().child(kind_label.to_owned()));
                }
            } else {
                body_row =
                    body_row.child(div().flex_1().overflow_hidden().child(
                        render_highlighted_text(theme, &item.body, &state.starred_query, None),
                    ));
            }
            let card = pressable(
                theme,
                ("search-starred", item.message_id.0 as usize),
                a11y::list_item(label, false, index + 1, size),
                SearchAction::OpenMessage { chat_id: item.chat_id, message_id: item.message_id },
                cx,
                on_action,
            )
            .mx(px(theme.spacing.s4))
            .my(px(theme.spacing.s1))
            .px(px(theme.spacing.s3_5))
            .py(px(theme.spacing.s3))
            .rounded(px(theme.radius.bubble))
            .bg(if item.outgoing { colors.bubble_out } else { colors.bubble_in }.gpui())
            .flex()
            .items_center()
            .gap(px(theme.spacing.s2))
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing.s1))
                    .child(title_row)
                    .child(body_row),
            )
            .child(icon_button(
                theme,
                ("search-unstar", item.message_id.0 as usize),
                Icon::Star,
                i18n::t("menu.unstar", locale).to_owned(),
                colors.text_secondary,
                true,
                SearchAction::Unstar { chat_id: item.chat_id, message_id: item.message_id },
                cx,
                on_action,
            ));
            card.into_any_element()
        })
        .collect();
    div().flex_1().flex().flex_col().child(
        div()
            .id("search-starred-scroll")
            .flex_1()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .py(px(theme.spacing.s2))
            .children(rows),
    )
}

/// Labels: the new-label row, then one row per label, its
/// color seat, name, counted chats, edit and delete at the
/// edge. Tapping the row drills into the label's chats.
fn labels_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &SearchState,
    props: &SearchProps,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    let colors = theme.colors;
    match &props.load {
        LoadState::Loading => return loading_state(theme, strings),
        LoadState::Failed(reason) => return failed_state(theme, strings, reason, cx, on_action),
        LoadState::Ready => {}
    }
    if props.labels.is_empty() {
        return empty_state(
            theme,
            Icon::Label,
            strings.labels_empty,
            Some(strings.labels_empty_caption),
            Some((i18n::t("labels.new", locale).to_owned(), SearchAction::NewLabel)),
            cx,
            on_action,
        );
    }
    let visible = state.visible_labels(props);
    if visible.is_empty() {
        return no_match_state(theme, locale, cx, on_action);
    }
    let size = visible.len();
    let rows: Vec<AnyElement> = vec![pressable(
        theme,
        "search-new-label",
        a11y::button(i18n::t("labels.new", locale).to_owned()),
        SearchAction::NewLabel,
        cx,
        on_action,
    )
    .min_h(px(ROW_H))
    .px(px(theme.spacing.s4))
    .flex()
    .items_center()
    .gap(px(theme.spacing.s3))
    .child(
        div()
            .size(px(theme.layout.avatar_list))
            .flex_none()
            .rounded_full()
            .bg(colors.accent.gpui())
            .flex()
            .items_center()
            .justify_center()
            .child(icons::element_resting(Icon::Plus, icons::SIZE_CONTROL, colors.on_accent)),
    )
    .child(
        div()
            .flex_1()
            .text_size(px(theme.type_scale.body))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.text_primary.gpui())
            .child(i18n::t("labels.new", locale).to_owned()),
    )
    .into_any_element()];
    let new_label = rows.into_iter().next().expect("new label row stands first");
    let snapshot: Rc<[Label]> = visible.into_iter().cloned().collect::<Vec<_>>().into();
    let (strings, query) = (*strings, state.labels_query.clone());
    div().flex_1().min_h(px(0.0)).flex().flex_col().child(new_label).child(
        div().flex_1().min_h(px(0.0)).pb(px(theme.spacing.s4)).child(
            uniform_list(
                "search-labels-scroll",
                size,
                cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                    range
                        .map(|index| {
                            search_label_row(
                                theme,
                                locale,
                                &strings,
                                &query,
                                &snapshot[index],
                                index,
                                size,
                                cx,
                                on_action,
                            )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(state.labels_scroll.handle())
            .size_full(),
        ),
    )
}

/// One label row on the search labels page.
#[allow(clippy::too_many_arguments)]
fn search_label_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    query: &str,
    label: &Label,
    index: usize,
    size: usize,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let count_label = i18n::plural(
        "labels.chat_count_one",
        "labels.chat_count_many",
        label.chat_count as u64,
        locale,
    );
    pressable(
        theme,
        ("search-label", index),
        a11y::list_item(format!("{}, {count_label}", label.name), false, index + 1, size),
        SearchAction::OpenPage(SearchPage::LabelChats(label.id.clone())),
        cx,
        on_action,
    )
    .min_h(px(ROW_H))
    .px(px(theme.spacing.s4))
    .py(px(theme.spacing.s2_5))
    .flex()
    .items_center()
    .gap(px(theme.spacing.s3))
    .child(
        div()
            .size(px(theme.layout.avatar_list))
            .flex_none()
            .rounded_full()
            .bg(colors.bg_search.gpui())
            .flex()
            .items_center()
            .justify_center()
            .child(icons::element(Icon::Label, icons::SIZE_LARGE, label_color(label.color), true)),
    )
    .child(
        div()
            .flex_1()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(px(theme.spacing.half))
            .child(
                div()
                    .overflow_hidden()
                    .truncate()
                    .text_size(px(theme.type_scale.body))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.text_primary.gpui())
                    .child(render_highlighted_text(theme, &label.name, query, None)),
            )
            .child(
                div()
                    .text_size(px(theme.type_scale.body2))
                    .text_color(colors.text_secondary.gpui())
                    .child(count_label),
            ),
    )
    .child(icon_button(
        theme,
        ("search-label-edit", index),
        Icon::Edit,
        strings.labels_edit.to_owned(),
        colors.text_secondary,
        false,
        SearchAction::EditLabel(label.id.clone()),
        cx,
        on_action,
    ))
    .child(icon_button(
        theme,
        ("search-label-delete", index),
        Icon::Delete,
        i18n::t("common.delete", locale).to_owned(),
        colors.text_secondary,
        false,
        SearchAction::AskDeleteLabel { id: label.id.clone(), name: label.name.clone() },
        cx,
        on_action,
    ))
}

/// The chats under one label: chat rows with the remove
/// control at the edge, the label's color in the header
/// seat the caller paints from [`SearchProps::open_label`].
fn label_chats_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &SearchState,
    props: &SearchProps,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    let _colors = theme.colors;
    // Keyed per label and query: another label's chats
    // or a new search opens at the top, recorded even
    // while loading or empty.
    let standing_label = match &state.page {
        SearchPage::LabelChats(id) => id.as_str(),
        _ => "",
    };
    state.label_chats_scroll.reset_for((standing_label, state.label_chats_query.as_str()));
    match &props.load {
        LoadState::Loading => return loading_state(theme, strings),
        LoadState::Failed(reason) => return failed_state(theme, strings, reason, cx, on_action),
        LoadState::Ready => {}
    }
    if props.label_chats.is_empty() {
        return empty_state(theme, Icon::Label, strings.label_no_chats, None, None, cx, on_action);
    }
    let visible = state.visible_label_chats(props);
    if visible.is_empty() {
        return no_match_state(theme, locale, cx, on_action);
    }
    let label_id = match &state.page {
        SearchPage::LabelChats(id) => id.clone(),
        _ => String::new(),
    };
    let size = visible.len();
    let snapshot: Rc<[LabelChat]> = visible.into_iter().cloned().collect::<Vec<_>>().into();
    let (strings, query) = (*strings, state.label_chats_query.clone());
    div().flex_1().min_h(px(0.0)).flex().flex_col().child(
        div().flex_1().min_h(px(0.0)).pb(px(theme.spacing.s4)).child(
            uniform_list(
                "search-label-chats-scroll",
                size,
                cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                    range
                        .map(|index| {
                            search_label_chat_row(
                                theme,
                                locale,
                                &strings,
                                &query,
                                &label_id,
                                &snapshot[index],
                                index,
                                size,
                                cx,
                                on_action,
                            )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(state.label_chats_scroll.handle())
            .size_full(),
        ),
    )
}

/// One chat row on a label's page in search, remove
/// control at the edge.
#[allow(clippy::too_many_arguments)]
fn search_label_chat_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    query: &str,
    label_id: &str,
    chat: &LabelChat,
    index: usize,
    size: usize,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    let hit = ChatHit {
        chat_id: chat.chat_id,
        name: chat.name.clone(),
        preview: chat.preview.clone(),
        time_label: chat.time_label.clone(),
        unread_count: chat.unread_count,
        mentioned: chat.mentioned,
        pinned: chat.pinned,
        muted: chat.muted,
        archived: false,
        favorite: false,
        group: chat.group,
    };
    div()
        .flex()
        .items_center()
        .child(div().flex_1().overflow_hidden().child(chat_row(
            theme,
            locale,
            &hit,
            query,
            index + 1,
            size,
            SearchAction::OpenChat(chat.chat_id),
            cx,
            on_action,
        )))
        .child(icon_button(
            theme,
            ("search-label-remove", index),
            Icon::RemoveCircleOutline,
            strings.remove_from_label.to_owned(),
            theme.colors.text_secondary,
            false,
            SearchAction::RemoveFromLabel { label_id: label_id.to_owned(), chat_id: chat.chat_id },
            cx,
            on_action,
        ))
}

/// Blocked contacts: the block-a-contact row, then one row
/// per blocked contact with its unblock control. Unblocking
/// asks first; the confirmation names the contact.
fn blocked_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &SearchState,
    props: &SearchProps,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    let colors = theme.colors;
    match &props.load {
        LoadState::Loading => return loading_state(theme, strings),
        LoadState::Failed(reason) => return failed_state(theme, strings, reason, cx, on_action),
        LoadState::Ready => {}
    }
    if props.blocked.is_empty() {
        return empty_state(
            theme,
            Icon::Block,
            i18n::t("privacy.blocked_none", locale),
            Some(strings.blocked_empty_caption),
            Some((i18n::t("privacy.block_contact", locale).to_owned(), SearchAction::BlockContact)),
            cx,
            on_action,
        );
    }
    let visible = state.visible_blocked(props);
    if visible.is_empty() {
        return no_match_state(theme, locale, cx, on_action);
    }
    let size = visible.len();
    let block_contact = pressable(
        theme,
        "search-block-contact",
        a11y::button(i18n::t("privacy.block_contact", locale).to_owned()),
        SearchAction::BlockContact,
        cx,
        on_action,
    )
    .min_h(px(ROW_H))
    .px(px(theme.spacing.s4))
    .flex()
    .items_center()
    .gap(px(theme.spacing.s3))
    .child(
        div()
            .size(px(theme.layout.avatar_list))
            .flex_none()
            .rounded_full()
            .bg(colors.accent.gpui())
            .flex()
            .items_center()
            .justify_center()
            .child(icons::element_resting(Icon::PersonAdd, icons::SIZE_CONTROL, colors.on_accent)),
    )
    .child(
        div()
            .flex_1()
            .text_size(px(theme.type_scale.body))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.text_primary.gpui())
            .child(i18n::t("privacy.block_contact", locale).to_owned()),
    );
    let snapshot: Rc<[BlockedItem]> = visible.into_iter().cloned().collect::<Vec<_>>().into();
    let query = state.blocked_query.clone();
    div().flex_1().min_h(px(0.0)).flex().flex_col().child(block_contact).child(
        div().flex_1().min_h(px(0.0)).pb(px(theme.spacing.s4)).child(
            uniform_list(
                "search-blocked-scroll",
                size,
                cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                    range
                        .map(|index| {
                            search_blocked_row(
                                theme,
                                locale,
                                &query,
                                &snapshot[index],
                                index,
                                size,
                                cx,
                                on_action,
                            )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(state.blocked_scroll.handle())
            .size_full(),
        ),
    )
}

/// One blocked-contact row in search with its unblock
/// control.
#[allow(clippy::too_many_arguments)]
fn search_blocked_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    query: &str,
    item: &BlockedItem,
    index: usize,
    size: usize,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let mut text_col =
        div().flex_1().overflow_hidden().flex().flex_col().gap(px(theme.spacing.half)).child(
            div()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary.gpui())
                .child(render_highlighted_text(theme, &item.name, query, None)),
        );
    if let Some(detail) = &item.detail {
        text_col = text_col.child(
            div()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(detail.clone()),
        );
    }
    let label = match &item.detail {
        Some(detail) => format!("{}, {detail}, {}", item.name, i18n::t("common.unblock", locale)),
        None => format!("{}, {}", item.name, i18n::t("common.unblock", locale)),
    };
    pressable(
        theme,
        ("search-blocked", index),
        a11y::list_item(label, false, index + 1, size),
        SearchAction::AskUnblock { id: item.id.clone(), name: item.name.clone() },
        cx,
        on_action,
    )
    .min_h(px(ROW_H))
    .px(px(theme.spacing.s4))
    .py(px(theme.spacing.s2_5))
    .flex()
    .items_center()
    .gap(px(theme.spacing.s3))
    .child(avatar(theme, &item.name, false))
    .child(text_col)
    .child(
        div()
            .flex_none()
            .px(px(theme.spacing.s3))
            .py(px(theme.spacing.s1_5))
            .rounded(px(theme.radius.button_medium))
            .border_1()
            .border_color(colors.hairline.gpui())
            .text_size(px(theme.type_scale.body2))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.accent.gpui())
            .child(i18n::t("common.unblock", locale).to_owned()),
    )
}

/// Archived in depth: the explainer the chat list stands
/// over its archived rows, the page's own search, rows with
/// unarchive at the edge, and selection mode with its bulk
/// bar. Rows open normally and tick while selecting.
fn archived_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &SearchState,
    props: &SearchProps,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    let colors = theme.colors;
    match &props.load {
        LoadState::Loading => return loading_state(theme, strings),
        LoadState::Failed(reason) => return failed_state(theme, strings, reason, cx, on_action),
        LoadState::Ready => {}
    }
    if props.archived.is_empty() {
        return empty_state(
            theme,
            Icon::Archive,
            strings.archived_empty,
            None,
            None,
            cx,
            on_action,
        );
    }
    let visible = state.visible_archived(props);
    if visible.is_empty() {
        return no_match_state(theme, locale, cx, on_action);
    }
    let size = visible.len();
    let snapshot: Rc<[ArchivedItem]> = visible.into_iter().cloned().collect::<Vec<_>>().into();
    let (query, selecting, selected) =
        (state.archived_query.clone(), state.archived_selecting, state.archived_selected.clone());
    let mut body = div().flex_1().min_h(px(0.0)).flex().flex_col();
    body = body.child(
        div()
            .flex_none()
            .px(px(theme.spacing.s4))
            .pb(px(theme.spacing.s3))
            .text_size(px(theme.type_scale.body2))
            .text_color(colors.text_secondary.gpui())
            .child(i18n::t("chats.archived_explainer", locale).to_owned()),
    );
    body = body.child(
        div().flex_1().min_h(px(0.0)).pb(px(theme.spacing.s4)).child(
            uniform_list(
                "search-archived-scroll",
                size,
                cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                    range
                        .map(|index| {
                            let item = &snapshot[index];
                            search_archived_row(
                                theme,
                                locale,
                                &query,
                                item,
                                selecting,
                                selected.contains(&item.chat_id),
                                index,
                                size,
                                cx,
                                on_action,
                            )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(state.archived_scroll.handle())
            .size_full(),
        ),
    );
    if state.archived_selecting {
        let count = state.archived_selected.len();
        body = body.child(
            div()
                .flex_none()
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s3))
                .border_t_1()
                .border_color(colors.border.gpui())
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(theme.type_scale.body2))
                        .text_color(colors.text_secondary.gpui())
                        .child(i18n::tf(
                            "conversation.selected_count",
                            locale,
                            &[("count", &count.to_string())],
                        )),
                )
                .child(
                    pressable(
                        theme,
                        "search-unarchive-selected",
                        a11y::button(strings.unarchive_selected.to_owned()),
                        SearchAction::AskUnarchiveSelected,
                        cx,
                        on_action,
                    )
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s2))
                    .rounded(px(theme.radius.button_medium))
                    .bg(if count > 0 { colors.accent } else { colors.bg_search }.gpui())
                    .text_size(px(theme.type_scale.body2))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if count > 0 { colors.on_accent } else { colors.text_faint }.gpui())
                    .child(strings.unarchive_selected.to_owned()),
                ),
        );
    }
    body
}

/// One archived row: selection disc while selecting,
/// the chat row, unarchive at the edge otherwise.
#[allow(clippy::too_many_arguments)]
fn search_archived_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    query: &str,
    item: &ArchivedItem,
    selecting: bool,
    selected: bool,
    index: usize,
    size: usize,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    let colors = theme.colors;
    let hit = ChatHit {
        chat_id: item.chat_id,
        name: item.name.clone(),
        preview: item.preview.clone(),
        time_label: item.time_label.clone(),
        unread_count: item.unread_count,
        mentioned: item.mentioned,
        pinned: item.pinned,
        muted: item.muted,
        archived: false,
        favorite: false,
        group: item.group,
    };
    let action = if selecting {
        SearchAction::ToggleArchivedSelected(item.chat_id)
    } else {
        SearchAction::OpenChat(item.chat_id)
    };
    let mut row = div().flex().items_center();
    if selecting {
        row = row.child(
            div().pl(px(theme.spacing.s4)).flex_none().child(
                div()
                    .size(px(24.0))
                    .rounded_full()
                    .border_1()
                    .border_color(if selected { colors.accent } else { colors.text_faint }.gpui())
                    .bg(if selected { colors.accent } else { colors.bg_panel }.gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(selected, |disc| {
                        disc.child(icons::element_resting(
                            Icon::Check,
                            icons::SIZE_ROW,
                            colors.on_accent,
                        ))
                    }),
            ),
        );
    }
    row = row.child(div().flex_1().overflow_hidden().child(chat_row(
        theme,
        locale,
        &hit,
        query,
        index + 1,
        size,
        action,
        cx,
        on_action,
    )));
    if !selecting {
        row = row.child(icon_button(
            theme,
            ("search-unarchive", index),
            Icon::Archive,
            i18n::t("chats.unarchive_chat", locale).to_owned(),
            colors.text_secondary,
            false,
            SearchAction::Unarchive(item.chat_id),
            cx,
            on_action,
        ));
    }
    row
}

// ----------------------------------------------------------------
// Confirmation dialog
// ----------------------------------------------------------------

/// The alert dialog over the panel: WDS scrim, radius 32,
/// the safe action first and the confirming action last,
/// danger only where the step destroys (label delete).
/// Titles and verbs are the catalog's; the body names what
/// the step touches so the tap is never blind.
fn confirm_overlay<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    confirm: &Confirm,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    let colors = theme.colors;
    let (title, body, verb, danger) = match confirm {
        Confirm::Unblock { name, .. } => (
            format!("{} {name}?", i18n::t("common.unblock", locale)),
            name.clone(),
            i18n::t("common.unblock", locale).to_owned(),
            false,
        ),
        Confirm::DeleteLabel { name, .. } => (
            strings.labels_delete_title.to_owned(),
            name.clone(),
            i18n::t("common.delete", locale).to_owned(),
            true,
        ),
        Confirm::ClearRecent => (
            strings.clear_recent.to_owned(),
            strings.recent_searches.to_owned(),
            i18n::t("common.delete", locale).to_owned(),
            true,
        ),
        Confirm::UnarchiveSelected { count } => (
            strings.unarchive_selected.to_owned(),
            i18n::tf("conversation.selected_count", locale, &[("count", &count.to_string())]),
            strings.unarchive_selected.to_owned(),
            false,
        ),
    };
    let confirm_bg = if danger { colors.danger } else { colors.accent };
    let confirm_ink = if danger { colors.on_danger } else { colors.on_accent };
    let card = a11y::alert_dialog(title.clone())
        .apply(div().id("search-confirm"))
        .w(px(400.0))
        .p(px(theme.layout.dialog_padding))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s3))
        .bg(colors.popup.gpui())
        .border_1()
        .border_color(colors.hairline.gpui())
        .rounded(px(theme.radius.dialog))
        .shadow_lg()
        .child(
            div()
                .text_size(px(theme.type_scale.dialog_title))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary.gpui())
                .child(title),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.dialog_body))
                .text_color(colors.text_secondary.gpui())
                .child(body),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(theme.spacing.s2))
                .pt(px(theme.spacing.s3))
                .child(
                    pressable(
                        theme,
                        "search-confirm-cancel",
                        a11y::button(i18n::t("common.cancel", locale).to_owned()),
                        SearchAction::CancelConfirm,
                        cx,
                        on_action,
                    )
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s2))
                    .rounded(px(theme.radius.button_medium))
                    .border_1()
                    .border_color(colors.hairline.gpui())
                    .text_size(px(theme.type_scale.body2))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.text_primary.gpui())
                    .child(i18n::t("common.cancel", locale).to_owned()),
                )
                .child(
                    pressable(
                        theme,
                        "search-confirm-ok",
                        a11y::default_button(verb.clone()),
                        SearchAction::Confirm,
                        cx,
                        on_action,
                    )
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s2))
                    .rounded(px(theme.radius.button_medium))
                    .bg(confirm_bg.gpui())
                    .text_size(px(theme.type_scale.body2))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(confirm_ink.gpui())
                    .child(verb),
                ),
        );
    div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(colors.modal_backdrop.gpui())
        .child(card)
}

// ----------------------------------------------------------------
// In-chat search bar
// ----------------------------------------------------------------

/// The in-chat search bar, spanning the conversation column
/// where the header stood: pill, match counter as a polite
/// status, previous and next steppers (each inert at its
/// end of the match list), and the close disc. Stepping
/// clamps; the caller
/// scrolls to [`InChatState::current_match`] after applying
/// the step action.
pub fn render_in_chat_bar<T: 'static>(
    theme: Theme,
    locale: Locale,
    state: &InChatState,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    let colors = theme.colors;
    let counter = state.counter_label(locale);
    let mut bar = div()
        .h(px(theme.layout.header))
        .flex_none()
        .px(px(theme.spacing.s3))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2))
        .bg(colors.bg_panel.gpui())
        .border_b_1()
        .border_color(colors.border.gpui())
        .child(div().flex_1().overflow_hidden().child(search_pill(
            theme,
            locale,
            "search-in-chat-pill",
            &state.query,
            i18n::t("search.in_chat_hint", locale),
            SearchAction::FocusInChatSearch,
            SearchAction::ClearInChatSearch,
            cx,
            on_action,
        )));
    if !counter.is_empty() {
        bar = bar.child(
            a11y::status(counter.clone())
                .apply(div().id("search-in-chat-counter"))
                .flex_none()
                .min_w(px(48.0))
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(counter),
        );
    }
    bar = if state.can_step_previous() {
        bar.child(icon_button(
            theme,
            "search-in-chat-previous",
            Icon::ChevronUp,
            i18n::t("search.previous_match", locale).to_owned(),
            colors.text_secondary,
            false,
            SearchAction::InChatPrevious,
            cx,
            on_action,
        ))
    } else {
        bar.child(icon_button_disabled(
            theme,
            "search-in-chat-previous-disabled",
            Icon::ChevronUp,
            i18n::t("search.previous_match", locale).to_owned(),
        ))
    };
    bar = if state.can_step_next() {
        bar.child(icon_button(
            theme,
            "search-in-chat-next",
            Icon::ChevronDown,
            i18n::t("search.next_match", locale).to_owned(),
            colors.text_secondary,
            false,
            SearchAction::InChatNext,
            cx,
            on_action,
        ))
    } else {
        bar.child(icon_button_disabled(
            theme,
            "search-in-chat-next-disabled",
            Icon::ChevronDown,
            i18n::t("search.next_match", locale).to_owned(),
        ))
    };
    bar.child(icon_button(
        theme,
        "search-in-chat-close",
        Icon::X,
        i18n::t("common.close", locale).to_owned(),
        colors.text_secondary,
        false,
        SearchAction::CloseInChatSearch,
        cx,
        on_action,
    ))
}

// ----------------------------------------------------------------
// Panel render
// ----------------------------------------------------------------

/// Render the open page at the theme's fixed list width.
/// The caller owns state, props, scheme and locale; this
/// builds a fresh tree per frame and reports one action per
/// tap. A standing confirmation paints over the page.
/// Epoch day of a civil date (Howard Hinnant's
/// algorithm, the core `rich` calendar's arithmetic).
#[must_use]
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if month > 2 { i64::from(month) - 3 } else { i64::from(month) + 9 };
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date of an epoch day, inverse of
/// [`days_from_civil`].
#[must_use]
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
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

fn shift_month((year, month): (i64, u32), delta: i64) -> Option<(i64, u32)> {
    let total = year.checked_mul(12)?.checked_add(i64::from(month) - 1)?.checked_add(delta)?;
    let (year, month) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
    (1..=9999).contains(&year).then_some((year, month))
}

/// One month's grid shape: blank cells before the 1st in
/// a Monday-first grid, and the month's day count.
#[must_use]
pub fn month_shape(year: i64, month: u32) -> (u32, u32) {
    // Epoch day 0 was a Thursday, index 3 Monday-first.
    let leading = (days_from_civil(year, month, 1) + 3).rem_euclid(7) as u32;
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
        [(month.clamp(1, 12) - 1) as usize];
    (leading, days)
}

const MONTHS_SHORT_EN: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// A picked day's chip label in `locale`: `10 Dec 2026`.
#[must_use]
pub fn date_label(day: i64, locale: Locale) -> String {
    let (year, month, date) = civil_from_days(day);
    let name = match locale {
        Locale::En => MONTHS_SHORT_EN[(month - 1) as usize],
        Locale::Id => i18n::month_name(locale, month),
    };
    format!("{date} {name} {year}")
}

fn date_label_en(day: i64) -> String {
    date_label(day, Locale::En)
}

/// The calendar date picker over the global panel: the
/// native search-by-date sheet. Month navigation never
/// passes today, future days stand disabled, picking a
/// day closes and narrows the results to it, and the
/// standing filter clears from the sheet's own verb.
fn date_picker_overlay<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &SearchState,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    let colors = theme.colors;
    let (year, month) = state.date_shown;
    let (leading, days) = month_shape(year, month);
    let month_name = i18n::month_name(locale, month);
    let weekdays: [&str; 7] = match locale {
        Locale::En => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
        Locale::Id => ["Sen", "Sel", "Rab", "Kam", "Jum", "Sab", "Min"],
    };
    let first = days_from_civil(year, month, 1);
    let mut cells: Vec<AnyElement> = Vec::new();
    for blank in 0..leading {
        cells.push(
            div().id(("search-date-blank", blank as usize)).size(px(40.0)).into_any_element(),
        );
    }
    for date in 1..=days {
        let day = first + i64::from(date) - 1;
        let future = day > state.today_day;
        let selected = state.date_day == Some(day);
        let today = day == state.today_day;
        let label = date_label(day, locale);
        if future {
            cells.push(
                a11y::button(label)
                    .with_disabled(true)
                    .apply(div().id(("search-date-day", date as usize)))
                    .size(px(40.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .text_size(px(theme.type_scale.body2))
                    .text_color(colors.text_faint.gpui())
                    .child(date.to_string())
                    .into_any_element(),
            );
        } else {
            cells.push(
                pressable(
                    theme,
                    ("search-date-day", date as usize),
                    a11y::toggle_button(label, selected),
                    SearchAction::PickDate(day),
                    cx,
                    on_action,
                )
                .size(px(40.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .when(selected, |cell| cell.bg(colors.accent.gpui()))
                .when(today && !selected, |cell| cell.border_1().border_color(colors.accent.gpui()))
                .text_size(px(theme.type_scale.body2))
                .font_weight(if selected || today {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if selected { colors.on_accent } else { colors.text_primary }.gpui())
                .child(date.to_string())
                .into_any_element(),
            );
        }
    }
    let (today_year, today_month, _) = civil_from_days(state.today_day);
    let mut footer = div().flex().justify_end().gap(px(theme.spacing.s2)).pt(px(theme.spacing.s2));
    if state.date_day.is_some() {
        footer = footer.child(
            pressable(
                theme,
                "search-date-clear",
                a11y::button(i18n::t("search.clear", locale).to_owned()),
                SearchAction::ClearDateFilter,
                cx,
                on_action,
            )
            .px(px(theme.spacing.s3))
            .py(px(theme.spacing.s2))
            .rounded(px(theme.radius.button_medium))
            .text_size(px(theme.type_scale.body2))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.accent.gpui())
            .child(i18n::t("search.clear", locale).to_owned()),
        );
    }
    footer = footer.child(
        pressable(
            theme,
            "search-date-cancel",
            a11y::button(i18n::t("common.cancel", locale).to_owned()),
            SearchAction::CloseDateFilter,
            cx,
            on_action,
        )
        .px(px(theme.spacing.s3))
        .py(px(theme.spacing.s2))
        .rounded(px(theme.radius.button_medium))
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors.text_secondary.gpui())
        .child(i18n::t("common.cancel", locale).to_owned()),
    );
    let card = a11y::dialog(strings.search_by_date.to_owned())
        .apply(div().id("search-date-picker"))
        .w(px(360.0))
        .p(px(theme.layout.dialog_padding))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s2))
        .bg(colors.popup.gpui())
        .border_1()
        .border_color(colors.hairline.gpui())
        .rounded(px(theme.radius.dialog))
        .shadow_lg()
        .child(
            div()
                .text_size(px(theme.type_scale.dialog_title))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary.gpui())
                .child(strings.search_by_date.to_owned()),
        )
        .child(
            div()
                .flex()
                .items_center()
                .child(icon_button(
                    theme,
                    "search-date-prev",
                    Icon::ChevronLeft,
                    strings.prev_month.to_owned(),
                    colors.text_secondary,
                    false,
                    SearchAction::DatePrevMonth,
                    cx,
                    on_action,
                ))
                .child(
                    div()
                        .flex_1()
                        .text_center()
                        .text_size(px(theme.type_scale.body))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary.gpui())
                        .child(format!("{month_name} {year}")),
                )
                .child(if (year, month) < (today_year, today_month) {
                    icon_button(
                        theme,
                        "search-date-next",
                        Icon::ChevronRight,
                        strings.next_month.to_owned(),
                        colors.text_secondary,
                        false,
                        SearchAction::DateNextMonth,
                        cx,
                        on_action,
                    )
                    .into_any_element()
                } else {
                    icon_button_disabled(
                        theme,
                        "search-date-next",
                        Icon::ChevronRight,
                        strings.next_month.to_owned(),
                    )
                    .into_any_element()
                }),
        )
        .child(div().flex().children(weekdays.into_iter().map(|name| {
            div()
                .w(px(40.0))
                .text_center()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_faint.gpui())
                .child(name.to_owned())
                .into_any_element()
        })))
        .child(div().flex().flex_wrap().w(px(280.0)).children(cells))
        .child(footer);
    div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(colors.modal_backdrop.gpui())
        .child(card)
}

pub fn render<T: 'static>(
    theme: Theme,
    locale: Locale,
    state: &SearchState,
    props: &SearchProps,
    cx: &mut Context<T>,
    on_action: SearchHandler<T>,
) -> Div {
    let strings = Strings::for_locale(locale);
    let colors = theme.colors;
    let mut panel = div()
        .relative()
        .w(px(theme.layout.chat_list))
        .h_full()
        .flex()
        .flex_col()
        .bg(colors.bg_panel.gpui())
        .border_r_1()
        .border_color(colors.border.gpui())
        .text_color(colors.text_primary.gpui());
    panel = match &state.page {
        SearchPage::Global => panel
            .child(header(
                theme,
                locale,
                i18n::t("profile.search", locale).to_owned(),
                None,
                Vec::new(),
                cx,
                on_action,
            ))
            .child(page_pill(
                theme,
                locale,
                state,
                i18n::t("chats.search_hint", locale),
                cx,
                on_action,
            ))
            .child(global_chips(theme, locale, &strings, state, props, cx, on_action))
            .child(global_body(theme, locale, &strings, state, props, cx, on_action)),
        SearchPage::Starred => panel
            .child(header(
                theme,
                locale,
                i18n::t("profile.starred_messages", locale).to_owned(),
                None,
                Vec::new(),
                cx,
                on_action,
            ))
            .child(page_pill(
                theme,
                locale,
                state,
                i18n::t("profile.search", locale),
                cx,
                on_action,
            ))
            .child(starred_body(theme, locale, &strings, state, props, cx, on_action)),
        SearchPage::Labels => panel
            .child(header(
                theme,
                locale,
                i18n::t("labels.title", locale).to_owned(),
                None,
                vec![icon_button(
                    theme,
                    "search-labels-new",
                    Icon::Plus,
                    i18n::t("labels.new", locale).to_owned(),
                    colors.text_secondary,
                    false,
                    SearchAction::NewLabel,
                    cx,
                    on_action,
                )
                .into_any_element()],
                cx,
                on_action,
            ))
            .child(page_pill(
                theme,
                locale,
                state,
                i18n::t("profile.search", locale),
                cx,
                on_action,
            ))
            .child(labels_body(theme, locale, &strings, state, props, cx, on_action)),
        SearchPage::LabelChats(_) => {
            let label = props.open_label(&state.page);
            let title = label.map_or_else(
                || i18n::t("labels.title", locale).to_owned(),
                |label| label.name.clone(),
            );
            let subtitle = label.map(|label| {
                i18n::plural(
                    "labels.chat_count_one",
                    "labels.chat_count_many",
                    label.chat_count as u64,
                    locale,
                )
            });
            panel
                .child(header(theme, locale, title, subtitle, Vec::new(), cx, on_action))
                .child(page_pill(
                    theme,
                    locale,
                    state,
                    i18n::t("profile.search", locale),
                    cx,
                    on_action,
                ))
                .child(label_chats_body(theme, locale, &strings, state, props, cx, on_action))
        }
        SearchPage::Blocked => panel
            .child(header(
                theme,
                locale,
                i18n::t("privacy.blocked", locale).to_owned(),
                Some(if props.blocked.is_empty() {
                    i18n::t("privacy.blocked_none", locale).to_owned()
                } else {
                    i18n::tf(
                        "privacy.blocked_count",
                        locale,
                        &[("count", &props.blocked.len().to_string())],
                    )
                }),
                Vec::new(),
                cx,
                on_action,
            ))
            .child(page_pill(
                theme,
                locale,
                state,
                i18n::t("profile.search", locale),
                cx,
                on_action,
            ))
            .child(blocked_body(theme, locale, &strings, state, props, cx, on_action)),
        SearchPage::Archived => {
            let trailing: Vec<AnyElement> = if state.archived_selecting {
                vec![icon_button(
                    theme,
                    "search-archived-done",
                    Icon::Check,
                    i18n::t("common.done", locale).to_owned(),
                    colors.accent,
                    true,
                    SearchAction::EndArchivedSelection,
                    cx,
                    on_action,
                )
                .into_any_element()]
            } else if props.archived.is_empty() {
                Vec::new()
            } else {
                vec![pressable(
                    theme,
                    "search-archived-select",
                    a11y::button(strings.select.to_owned()),
                    SearchAction::StartArchivedSelection,
                    cx,
                    on_action,
                )
                .px(px(theme.spacing.s3))
                .py(px(theme.spacing.s2))
                .rounded(px(theme.radius.button_medium))
                .text_size(px(theme.type_scale.body2))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.accent.gpui())
                .child(strings.select.to_owned())
                .into_any_element()]
            };
            panel
                .child(header(
                    theme,
                    locale,
                    i18n::t("nav.archived", locale).to_owned(),
                    None,
                    trailing,
                    cx,
                    on_action,
                ))
                .child(page_pill(
                    theme,
                    locale,
                    state,
                    i18n::t("profile.search", locale),
                    cx,
                    on_action,
                ))
                .child(archived_body(theme, locale, &strings, state, props, cx, on_action))
        }
    };
    if state.date_picker_open {
        panel = panel.child(date_picker_overlay(theme, locale, &strings, state, cx, on_action));
    }
    if let Some(confirm) = &state.confirm {
        panel = panel.child(confirm_overlay(theme, locale, &strings, confirm, cx, on_action));
    }
    panel
}

// ----------------------------------------------------------------
// Tests
// ----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Scheme;

    fn chat_hit(id: u32, name: &str) -> ChatHit {
        ChatHit::new(ChatId(id), name, "preview")
    }

    fn message_hit(id: u64, snippet: &str) -> MessageHit {
        MessageHit::new(ChatId(1), MessageId(id), "Alya", snippet)
    }

    #[test]
    fn label_chats_scroll_resets_per_label_and_query() {
        // The label chats body keys its scroll on the
        // label id and the page query: another label or
        // a new search opens at the top, the standing
        // list keeps its position.
        let state = SearchState::default();
        assert!(!state.label_chats_scroll.reset_for(("label-a", "")));
        assert!(!state.label_chats_scroll.reset_for(("label-a", "")));
        assert!(state.label_chats_scroll.reset_for(("label-b", "")));
        assert!(state.label_chats_scroll.reset_for(("label-b", "aly")));
        assert!(!state.label_chats_scroll.reset_for(("label-b", "aly")));
    }

    #[test]
    fn only_one_all_chip_stands_selected() {
        // The painted kind row carries no All chip, so at
        // rest the filter row's All is the only selected
        // chip across both dimensions.
        assert!(!KindFilter::CHIPS.contains(&KindFilter::All));
        let mut state = SearchState::new();
        assert_eq!(state.filter, SearchFilter::All);
        assert_eq!(state.kind_filter, KindFilter::All);
        assert!(KindFilter::CHIPS.iter().all(|kind| state.kind_filter != *kind));
        // A kind chip stands alone in its row and leaves
        // the filter dimension untouched.
        assert!(state.apply(&SearchAction::SelectKindFilter(KindFilter::Media)));
        assert_eq!(state.kind_filter, KindFilter::Media);
        assert_eq!(state.filter, SearchFilter::All);
        // Another kind replaces it; tapping the standing
        // chip returns to rest with nothing selected.
        assert!(state.apply(&SearchAction::SelectKindFilter(KindFilter::Links)));
        assert_eq!(state.kind_filter, KindFilter::Links);
        assert!(state.apply(&SearchAction::SelectKindFilter(KindFilter::Links)));
        assert_eq!(state.kind_filter, KindFilter::All);
        assert!(KindFilter::CHIPS.iter().all(|kind| state.kind_filter != *kind));
    }

    #[test]
    fn kind_chip_row_is_wider_than_the_panel_and_must_wrap() {
        // Lower bound per chip: label at a conservative
        // 6 pt per character plus the s3 padding both
        // sides, gaps between chips. The kind row plus
        // the date chip exceeds the inset panel width in
        // both locales, which is why chip_row wraps; each
        // single chip still fits one line.
        let theme = Theme::dark();
        let inset = WIDTH - 2.0 * theme.spacing.s4;
        for strings in [Strings::for_locale(Locale::En), Strings::for_locale(Locale::Id)] {
            let labels: Vec<&str> = KindFilter::CHIPS
                .iter()
                .map(|kind| kind.label(&strings))
                .chain([strings.search_by_date])
                .collect();
            let widths: Vec<f32> = labels
                .iter()
                .map(|label| label.chars().count() as f32 * 6.0 + 2.0 * theme.spacing.s3)
                .collect();
            let total: f32 =
                widths.iter().sum::<f32>() + theme.spacing.s2 * (widths.len() - 1) as f32;
            assert!(total > inset, "kind row {total} must exceed inset {inset}");
            assert!(widths.iter().all(|width| *width < inset));
        }
    }

    #[test]
    fn match_ranges_fold_case_and_skip_blanks() {
        assert_eq!(match_ranges("Studio studio STUDIO", "studio"), vec![0..6, 7..13, 14..20]);
        assert!(match_ranges("anything", "  ").is_empty());
        assert!(match_ranges("", "x").is_empty());
        // Non-overlapping: the second match starts past the first.
        assert_eq!(match_ranges("aaaa", "aa"), vec![0..2, 2..4]);
        assert!(contains_folded("Keluarga", "KELU"));
        assert!(!contains_folded("Keluarga", "studio"));
        assert!(contains_folded("Keluarga", ""));
    }

    #[test]
    fn match_ranges_mark_every_query_word_in_text_order() {
        // The egui highlight rule: words mark in text order
        // whichever order the query typed them, and words
        // sharing letters merge into one run.
        assert_eq!(match_ranges("Mike Johnson", "johnson mike"), vec![0..4, 5..12]);
        assert_eq!(match_ranges("Emma", "em mma"), vec![0..4]);
        // Narrowing stays conjunctive: one word standing
        // alone does not contain the two-word query.
        assert!(contains_folded("Mike Johnson", "johnson mike"));
        assert!(!contains_folded("Mike", "johnson mike"));
    }

    #[test]
    fn opening_a_global_result_remembers_the_search() {
        let mut state = SearchState::new();
        state.global_query = "studio".to_owned();
        assert!(!state.apply(&SearchAction::OpenChat(ChatId(1))), "caller opens");
        assert_eq!(state.recent, vec!["studio".to_owned()]);
        state.global_query = "rail".to_owned();
        assert!(!state.apply(&SearchAction::OpenMessage {
            chat_id: ChatId(1),
            message_id: MessageId(2),
        }));
        assert_eq!(state.recent[0], "rail");
        // A destination page opening a chat is not a
        // global search and remembers nothing.
        state.page = SearchPage::Archived;
        state.global_query = "ghost".to_owned();
        assert!(!state.apply(&SearchAction::OpenChat(ChatId(1))));
        assert!(!state.recent.iter().any(|term| term == "ghost"));
    }

    #[test]
    fn match_ranges_map_folds_back_to_original_bytes() {
        // The dotted capital I folds to two chars; the range
        // still covers the one original char.
        let text = "İstanbul";
        let ranges = match_ranges(text, "i");
        assert_eq!(ranges, vec![0..2]);
        assert_eq!(&text[ranges[0].clone()], "İ");
        // Multi-byte text before the match keeps offsets true.
        let text = "héllo studio";
        assert_eq!(match_ranges(text, "STUDIO"), vec![7..13]);
    }

    #[test]
    fn highlight_segments_round_trip() {
        let segments = highlight_segments("the studio slice", "studio");
        assert_eq!(
            segments,
            vec![
                ("the ".to_owned(), false),
                ("studio".to_owned(), true),
                (" slice".to_owned(), false),
            ]
        );
        let joined: String = segments.iter().map(|(s, _)| s.as_str()).collect();
        assert_eq!(joined, "the studio slice");
        assert_eq!(highlight_segments("plain", "absent"), vec![("plain".to_owned(), false)]);
        assert!(highlight_segments("", "x").is_empty());
    }

    #[test]
    fn snippet_windows_around_the_first_match() {
        let text = format!("{}needle{}", "a".repeat(80), "b".repeat(80));
        let segments = snippet_segments(&text, "needle", 30);
        assert_eq!(segments.first(), Some(&("…".to_owned(), false)));
        assert_eq!(segments.last(), Some(&("…".to_owned(), false)));
        assert!(segments.iter().any(|(s, m)| *m && s == "needle"));
        let painted: usize = segments.iter().map(|(s, _)| s.chars().count()).sum();
        assert!(painted <= 32, "window plus two ellipses, got {painted}");
        // Short text paints whole, no ellipses.
        let short = snippet_segments("a needle here", "needle", 96);
        assert!(!short.iter().any(|(s, _)| s == "…"));
        // No match windows from the start.
        let head = snippet_segments(&text, "absent", 10);
        assert_eq!(head.first().map(|(s, _)| s.as_str()), Some("aaaaaaaaaa"));
    }

    #[test]
    fn recent_searches_dedupe_cap_and_forget() {
        let mut state = SearchState::new();
        state.push_recent("  studio ");
        state.push_recent("rail");
        state.push_recent("STUDIO");
        assert_eq!(state.recent, vec!["STUDIO".to_owned(), "rail".to_owned()]);
        state.push_recent("   ");
        assert_eq!(state.recent.len(), 2);
        for i in 0..20 {
            state.push_recent(&format!("term {i}"));
        }
        assert_eq!(state.recent.len(), MAX_RECENT_SEARCHES);
        assert_eq!(state.recent[0], "term 19");
        state.remove_recent("term 19");
        assert_eq!(state.recent[0], "term 18");
        assert!(state.apply(&SearchAction::AskClearRecent));
        assert_eq!(state.confirm, Some(Confirm::ClearRecent));
        assert!(state.apply(&SearchAction::Confirm));
        assert!(state.recent.is_empty());
        assert!(state.confirm.is_none());
    }

    #[test]
    fn run_recent_sets_the_query_and_refreshes_order() {
        let mut state = SearchState::new();
        state.push_recent("studio");
        state.push_recent("rail");
        assert!(state.apply(&SearchAction::RunRecent("studio".to_owned())));
        assert_eq!(state.global_query, "studio");
        assert_eq!(state.recent[0], "studio");
    }

    #[test]
    fn filters_narrow_chats_and_messages_by_chat_flags() {
        let mut unread = chat_hit(1, "Alya");
        unread.unread_count = 2;
        let mut group = chat_hit(2, "Studio");
        group.group = true;
        group.archived = true;
        let mut favorite = chat_hit(3, "Bimo");
        favorite.favorite = true;
        let mut photo = message_hit(1, "the slice");
        photo.kind = HitKind::Photo;
        photo.chat_group = true;
        photo.date_label = "10 Dec 2026".to_owned();
        let mut link = message_hit(2, "see the slice");
        link.kind = HitKind::Link;
        link.chat_unread_count = 1;
        let props = SearchProps {
            chat_hits: vec![unread, group, favorite],
            message_hits: vec![photo, link],
            ..SearchProps::default()
        };
        let mut state = SearchState::new();
        // Archived chats stay in global results.
        assert_eq!(state.visible_chat_hits(&props).len(), 3);
        state.filter = SearchFilter::Unread;
        assert_eq!(state.visible_chat_hits(&props).len(), 1);
        assert_eq!(state.visible_message_hits(&props).len(), 1);
        state.filter = SearchFilter::Groups;
        assert_eq!(state.visible_chat_hits(&props)[0].name, "Studio");
        state.filter = SearchFilter::All;
        state.kind_filter = KindFilter::Media;
        assert_eq!(state.visible_message_hits(&props).len(), 1);
        state.kind_filter = KindFilter::All;
        state.date_filter = Some("10 Dec 2026".to_owned());
        assert_eq!(state.visible_message_hits(&props).len(), 1);
        assert!(state.apply(&SearchAction::ClearDateFilter));
        assert_eq!(state.visible_message_hits(&props).len(), 2);
        // Kind narrowing never hides a chat name match.
        state.kind_filter = KindFilter::Links;
        assert_eq!(state.visible_chat_hits(&props).len(), 3);
    }

    #[test]
    fn page_queries_are_kept_per_page() {
        let mut state = SearchState::new();
        state.set_page_query("global term");
        assert!(state.apply(&SearchAction::OpenPage(SearchPage::Starred)));
        state.set_page_query("starred term");
        assert!(state.apply(&SearchAction::OpenPage(SearchPage::Global)));
        assert_eq!(state.page_query(), "global term");
        assert!(state.apply(&SearchAction::ClearSearch));
        assert_eq!(state.page_query(), "");
        assert_eq!(state.starred_query, "starred term");
    }

    #[test]
    fn back_settles_only_inside_the_module() {
        let mut state = SearchState::new();
        assert!(!state.apply(&SearchAction::Back), "global exit is the caller's");
        state.page = SearchPage::LabelChats("l1".to_owned());
        assert!(state.apply(&SearchAction::Back));
        assert_eq!(state.page, SearchPage::Labels);
        assert!(!state.apply(&SearchAction::Back));
    }

    #[test]
    fn in_chat_counter_names_a_failed_archive_read() {
        let mut search = InChatState::default();
        search.open(ChatId(1));
        search.set_query("slice");
        search.failed = true;
        assert_eq!(search.counter_label(Locale::En), "Search failed");
        assert_eq!(search.counter_label(Locale::Id), "Pencarian gagal");
        search.set_query("other");
        assert!(!search.failed, "a new query drops the old failure");
    }

    #[test]
    fn in_chat_steps_clamp_at_both_ends_and_count() {
        let mut search = InChatState::default();
        search.open(ChatId(1));
        assert_eq!(search.counter_label(Locale::En), "");
        search.set_query("slice");
        assert_eq!(search.counter_label(Locale::En), "No results");
        assert_eq!(search.counter_label(Locale::Id), "Tidak ada hasil");
        assert!(!search.can_step_previous());
        assert!(!search.can_step_next());
        assert_eq!(search.step_next(), None);
        search.set_matches(vec![MessageId(1), MessageId(2), MessageId(3)]);
        // Lands on the newest first.
        assert_eq!(search.current_match(), Some(MessageId(3)));
        assert_eq!(search.counter_label(Locale::En), "3/3");
        // Next rests on the newest instead of wrapping to
        // the oldest, and its stepper stands disabled there
        // while previous still answers.
        assert!(!search.can_step_next());
        assert!(search.can_step_previous());
        assert_eq!(search.step_next(), Some(MessageId(3)));
        assert_eq!(search.counter_label(Locale::En), "3/3");
        assert_eq!(search.step_previous(), Some(MessageId(2)));
        assert_eq!(search.step_previous(), Some(MessageId(1)));
        // The oldest end mirrors it: previous rests disabled
        // and stepping stays, next answers again.
        assert!(!search.can_step_previous());
        assert!(search.can_step_next());
        assert_eq!(search.step_previous(), Some(MessageId(1)));
        assert_eq!(search.counter_label(Locale::En), "1/3");
        assert!(search.jump_to(MessageId(1)));
        assert!(!search.jump_to(MessageId(99)));
        // A query change drops stale matches at once.
        search.set_query("other");
        assert!(search.matches.is_empty());
        assert_eq!(search.current_match(), None);
        search.close();
        assert!(!search.open);
        assert!(search.query.is_empty());
    }

    #[test]
    fn in_chat_actions_settle_index_but_hand_back_scrolling() {
        let mut state = SearchState::new();
        state.in_chat.open(ChatId(1));
        state.in_chat.set_query("slice");
        state.in_chat.set_matches(vec![MessageId(1), MessageId(2)]);
        assert!(!state.apply(&SearchAction::InChatPrevious));
        assert_eq!(state.in_chat.current_match(), Some(MessageId(1)));
        assert!(!state.apply(&SearchAction::InChatNext));
        assert_eq!(state.in_chat.current_match(), Some(MessageId(2)));
        assert!(state.apply(&SearchAction::ClearInChatSearch));
        assert!(state.in_chat.query.is_empty());
        assert!(state.apply(&SearchAction::CloseInChatSearch));
        assert!(!state.in_chat.open);
    }

    #[test]
    fn archived_selection_ticks_and_bulk_asks() {
        let mut state = SearchState::new();
        state.page = SearchPage::Archived;
        assert!(state.apply(&SearchAction::StartArchivedSelection));
        assert!(state.apply(&SearchAction::AskUnarchiveSelected));
        assert!(state.confirm.is_none(), "nothing ticked, nothing to ask");
        assert!(state.apply(&SearchAction::ToggleArchivedSelected(ChatId(6))));
        assert!(state.apply(&SearchAction::ToggleArchivedSelected(ChatId(7))));
        assert!(state.apply(&SearchAction::ToggleArchivedSelected(ChatId(6))));
        assert_eq!(state.archived_selected, vec![ChatId(7)]);
        assert!(state.apply(&SearchAction::AskUnarchiveSelected));
        assert_eq!(state.confirm, Some(Confirm::UnarchiveSelected { count: 1 }));
        // Confirming hands the unarchive to the caller and
        // closes the dialog; cancelling keeps the ticks.
        assert!(state.apply(&SearchAction::CancelConfirm));
        assert_eq!(state.archived_selected, vec![ChatId(7)]);
        assert!(state.apply(&SearchAction::AskUnarchiveSelected));
        assert!(!state.apply(&SearchAction::Confirm));
        assert!(state.confirm.is_none());
        // Leaving the page drops selection mode.
        assert!(state.apply(&SearchAction::OpenPage(SearchPage::Global)));
        assert!(!state.archived_selecting);
        assert!(state.archived_selected.is_empty());
    }

    #[test]
    fn confirmations_name_their_step_and_hand_it_back() {
        let mut state = SearchState::new();
        assert!(
            state.apply(&SearchAction::AskUnblock { id: "c1".to_owned(), name: "Bimo".to_owned() })
        );
        assert_eq!(
            state.confirm,
            Some(Confirm::Unblock { id: "c1".to_owned(), name: "Bimo".to_owned() })
        );
        assert!(!state.apply(&SearchAction::Confirm), "unblock is the caller's");
        assert!(state
            .apply(&SearchAction::AskDeleteLabel { id: "l1".to_owned(), name: "Work".to_owned() }));
        assert!(state.apply(&SearchAction::CancelConfirm));
        assert!(state.confirm.is_none());
    }

    #[test]
    fn caller_owned_actions_refuse_without_moving_state() {
        let mut state = SearchState::new();
        state.global_query = "studio".to_owned();
        for action in [
            SearchAction::FocusSearch,
            SearchAction::OpenChat(ChatId(1)),
            SearchAction::OpenMessage { chat_id: ChatId(1), message_id: MessageId(2) },
            SearchAction::Unstar { chat_id: ChatId(1), message_id: MessageId(2) },
            SearchAction::NewLabel,
            SearchAction::EditLabel("l1".to_owned()),
            SearchAction::RemoveFromLabel { label_id: "l1".to_owned(), chat_id: ChatId(1) },
            SearchAction::BlockContact,
            SearchAction::Unarchive(ChatId(6)),
            SearchAction::Retry,
        ] {
            assert!(!state.apply(&action), "{action:?} must hand back");
        }
        assert_eq!(state.global_query, "studio");
        assert_eq!(state.page, SearchPage::Global);
    }

    #[test]
    fn calendar_picker_picks_a_day_and_refuses_the_future() {
        // 10 Dec 2026 is epoch day 20797 (2026-12-10).
        assert_eq!(days_from_civil(2026, 12, 10), 20_797);
        assert_eq!(civil_from_days(20_797), (2026, 12, 10));
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        assert_eq!(month_shape(2026, 12), (1, 31));
        assert_eq!(month_shape(2024, 2).1, 29);
        assert_eq!(date_label(20_797, Locale::En), "10 Dec 2026");
        let mut state = SearchState::new();
        state.today_day = 20_797;
        assert!(state.apply(&SearchAction::OpenDateFilter));
        assert!(state.date_picker_open);
        assert_eq!(state.date_shown, (2026, 12));
        // Next month past today refuses; previous walks.
        assert!(state.apply(&SearchAction::DateNextMonth));
        assert_eq!(state.date_shown, (2026, 12));
        assert!(state.apply(&SearchAction::DatePrevMonth));
        assert_eq!(state.date_shown, (2026, 11));
        // A future day never lands.
        assert!(state.apply(&SearchAction::PickDate(20_798)));
        assert_eq!(state.date_day, None);
        assert!(state.date_picker_open);
        assert!(state.apply(&SearchAction::PickDate(20_790)));
        assert_eq!(state.date_day, Some(20_790));
        assert_eq!(state.date_filter.as_deref(), Some("3 Dec 2026"));
        assert!(!state.date_picker_open);
        // Back closes the picker before it exits.
        assert!(state.apply(&SearchAction::OpenDateFilter));
        assert_eq!(state.date_shown, (2026, 12));
        assert!(state.apply(&SearchAction::Back));
        assert!(!state.date_picker_open);
        assert!(state.apply(&SearchAction::ClearDateFilter));
        assert_eq!(state.date_day, None);
    }

    #[test]
    fn destination_filters_narrow_their_rows() {
        let props = SearchProps {
            starred: vec![
                StarredItem {
                    chat_id: ChatId(1),
                    message_id: MessageId(1),
                    chat_name: "Alya".to_owned(),
                    sender_label: None,
                    body: "Rail 64, list 440".to_owned(),
                    date_label: "Today".to_owned(),
                    kind: HitKind::Text,
                    outgoing: true,
                },
                StarredItem {
                    chat_id: ChatId(2),
                    message_id: MessageId(2),
                    chat_name: "Studio".to_owned(),
                    sender_label: Some("Bimo".to_owned()),
                    body: "menu primitive".to_owned(),
                    date_label: "Today".to_owned(),
                    kind: HitKind::Text,
                    outgoing: false,
                },
            ],
            labels: vec![
                Label { id: "l1".into(), name: "Work".into(), color: 0, chat_count: 2 },
                Label { id: "l2".into(), name: "Family".into(), color: 1, chat_count: 1 },
            ],
            blocked: vec![BlockedItem {
                id: "c1".into(),
                name: "Bimo".into(),
                detail: Some("+62 812".into()),
            }],
            archived: vec![ArchivedItem {
                chat_id: ChatId(6),
                name: "Dimas".into(),
                preview: "studio".into(),
                time_label: "Yesterday".into(),
                unread_count: 0,
                mentioned: false,
                muted: false,
                pinned: false,
                group: false,
            }],
            ..SearchProps::default()
        };
        let mut state = SearchState::new();
        state.starred_query = "rail".to_owned();
        assert_eq!(state.visible_starred(&props).len(), 1);
        state.starred_query = "studio".to_owned();
        assert_eq!(state.visible_starred(&props).len(), 1, "chat name matches too");
        state.labels_query = "wor".to_owned();
        assert_eq!(state.visible_labels(&props)[0].id, "l1");
        state.blocked_query = "812".to_owned();
        assert_eq!(state.visible_blocked(&props).len(), 1, "detail line matches");
        state.archived_query = "dim".to_owned();
        assert_eq!(state.visible_archived(&props).len(), 1);
        state.archived_query = "absent".to_owned();
        assert!(state.visible_archived(&props).is_empty());
        assert_eq!(
            props.open_label(&SearchPage::LabelChats("l2".to_owned())).map(|l| l.name.as_str()),
            Some("Family")
        );
        assert!(props.open_label(&SearchPage::Global).is_none());
    }

    #[test]
    fn strings_and_kinds_localize() {
        let en = Strings::for_locale(Locale::En);
        let id = Strings::for_locale(Locale::Id);
        assert_eq!(en.starred_empty, "Nothing starred yet");
        assert_eq!(id.starred_empty, "Belum ada yang dibintangi");
        assert_eq!(HitKind::Photo.label(Locale::En, &en), Some("Photo"));
        assert_eq!(HitKind::Voice.label(Locale::Id, &id), Some("Pesan suara"));
        assert_eq!(HitKind::Text.label(Locale::En, &en), None);
        assert!(HitKind::Text.icon().is_none());
        assert_eq!(HitKind::Photo.icon(), Some(Icon::Image));
        assert_eq!(SearchFilter::Groups.chat_filter(), ChatFilter::Groups);
        assert_eq!(i18n::t(SearchFilter::Unread.label_key(), Locale::Id), "Belum dibaca");
        assert!(en.session_only_search.contains("this session only"));
        assert!(id.session_only_starred.contains("sesi ini"));
        assert_eq!(en.prev_month, "Previous month");
        assert_eq!(id.prev_month, "Bulan sebelumnya");
        assert_eq!(en.next_month, "Next month");
        assert_eq!(id.next_month, "Bulan berikutnya");
    }

    #[test]
    fn a11y_nodes_for_the_family_validate() {
        for node in [
            a11y::search_input("Search or start new chat", "studio", "Search or start new chat"),
            a11y::toggle_button("Unread 2", true),
            a11y::list_item("Alya, 2 unread", false, 1, 3),
            a11y::button("Previous match"),
            a11y::status("3/12"),
            a11y::alert_dialog("Delete label?"),
            a11y::heading("Chats", 2),
        ] {
            assert!(node.validate().is_empty(), "{:?}", node.validate());
        }
    }

    #[test]
    fn geometry_and_schemes_stay_on_the_native_ladder() {
        assert_eq!(WIDTH, Theme::dark().layout.chat_list);
        assert_eq!(ROW_H, 72.0);
        assert_eq!(Theme::for_scheme(Scheme::Light).layout.search_pill, 40.0);
        // The highlight wash is the theme selection token in
        // both schemes, never a raw color.
        assert_ne!(Theme::dark().colors.selection, Theme::light().colors.selection);
    }

    /// Every field that names a catalog key is wired to
    /// that key in both locales, so a swapped mapping
    /// paints the wrong line here instead of passing
    /// silently; the pinned lines below hold the
    /// catalog wording itself for this surface.
    #[test]
    fn catalog_fields_resolve_through_their_keys() {
        for locale in Locale::ALL {
            let strings = Strings::for_locale(locale);
            for (value, key) in [
                (strings.starred_empty, "starred.empty"),
                (strings.starred_empty_caption, "starred.empty_caption"),
                (strings.labels_empty, "labels.empty"),
                (strings.labels_empty_caption, "labels.empty_caption"),
                (strings.labels_edit, "labels.edit"),
                (strings.labels_delete_title, "labels.delete_title"),
                (strings.blocked_empty_caption, "privacy.blocked_none_caption"),
                (strings.kind_voice, "starred.kind_voice"),
                (strings.kind_poll, "starred.kind_poll"),
                (strings.kind_sticker, "starred.kind_sticker"),
                (strings.kind_event, "starred.kind_event"),
                (strings.archived_empty, "chats.archived_empty"),
            ] {
                assert_eq!(
                    i18n::try_t(key, locale),
                    Some(value),
                    "{key} does not resolve in the central catalog"
                );
                assert_ne!(value, key, "{key} resolves to itself");
            }
        }
        assert_eq!(
            Strings::for_locale(Locale::En).labels_empty_caption,
            "Labels keep chats and messages organized, synced across your devices."
        );
        assert_eq!(
            Strings::for_locale(Locale::Id).labels_empty_caption,
            "Label menjaga chat dan pesan tetap teratur, tersinkron di semua perangkat Anda."
        );
        assert_eq!(
            Strings::for_locale(Locale::En).blocked_empty_caption,
            "When you block someone, they will appear here."
        );
        assert_eq!(
            Strings::for_locale(Locale::Id).blocked_empty_caption,
            "Saat Anda memblokir seseorang, mereka akan muncul di sini."
        );
        assert_eq!(Strings::for_locale(Locale::En).kind_voice, "Voice message");
        assert_eq!(Strings::for_locale(Locale::Id).kind_voice, "Pesan suara");
    }
}

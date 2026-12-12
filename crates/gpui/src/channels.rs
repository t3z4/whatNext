//! Channels surfaces for the GPUI rewrite, sliced in the
//! WhatsApp native anatomy the settled egui shell already
//! carries (`crates/app/src/panels/channels.rs` for the
//! panel, the create page and the follower bar,
//! `crates/app/src/panels/channel_admin.rs` for the admin
//! section, `crates/app/src/profile/channel_dock.rs` for
//! the info dock, and the channel arm of the conversation
//! header menu): the 440pt Channels panel (title, the
//! outline plus circle, the search pill directly below the
//! header, then the account's own channel rows newest
//! first), the Find channels directory behind it, the
//! dedicated create page that replaces the list while it
//! is open, one channel's view (identity header, the post
//! stream, and the one-way follower bar where the composer
//! would stand), the channel info page (description, role
//! note, mute switch, media row, invite link, creation
//! day, admin count, the follower sample, then favorite,
//! unfollow, block and report), the admin settings page
//! (follower-activity mute, the edit form, picture change
//! and removal, and for the owner the admin target field
//! with demote and transfer), the followers page, and the
//! report flow.
//!
//! Discipline, following `calls`, `business` and `media`:
//! pure state the caller entity owns ([`ChannelsState`]
//! plus the drafts), caller-resolved data in
//! [`ChannelsProps`], and stateless render helpers that
//! build a fresh element tree each frame. One
//! [`ChannelsAction`] per tap goes back through a plain
//! function pointer wired with `Context::listener`.
//! [`ChannelsState::apply`] settles what this module can
//! settle itself (navigation, search focus, category
//! chips, sheet and confirmation parking, the create and
//! report guards, the admin-target validation) and returns
//! `false` for what only the caller can run (following,
//! muting, creating, saving, reporting, reacting, voting,
//! clipboard, photo picking), so no tap is silently
//! swallowed. A guarded submit returns `true` when the
//! guard itself ate the tap: a follow already in flight
//! for that channel, a create already pending, a report
//! with no reason picked, so a double tap never
//! double-sends. The caller settles the in-flight marks
//! through the `note_*` methods when the backend outcome
//! lands, exactly the egui shell's pending-set discipline.
//! Text entry belongs to the caller's text field: fields
//! paint the caller's value and ask for focus with
//! [`ChannelsAction::FocusField`], they never edit.
//!
//! Wording and row order port the settled egui surfaces
//! and their locale catalogs (`crates/app/locales/
//! panels.toml` and its Indonesian twin, plus the shared
//! common, search and conversation keys these pages read).
//! Keys the central i18n catalog already carries resolve
//! through [`crate::i18n`]; the rest are copied verbatim
//! into the local tables below until the catalog grows,
//! never re-translated here. Two surfaces have no egui
//! counterpart and say so plainly: the directory and the
//! report flow. The egui panel carries no discovery block
//! and the info dock carries no Report row, because the
//! vendored protocol library has no channel directory
//! fetch and no newsletter report flow. These pages
//! therefore follow the native WhatsApp anatomy (Find
//! channels with category chips and a Follow pill per
//! row; Report with a reason list, an optional details
//! field and the also-block switch) over caller-supplied
//! data only, and the report submit is offered only while
//! [`ChannelsProps::report_available`]: while it is not,
//! the page paints the honest notice instead of a submit
//! that could only refuse or misreport. The directory
//! stands the same way while its load state is
//! [`LoadState::Unavailable`], the state the shell passes
//! until a directory fetch exists: the honest notice
//! alone, never an empty list that reads as a fetch that
//! answered with nothing. The directory
//! entry row under the followed list is the same native
//! door the Updates surface carries; the egui panel's
//! rows-only shape is otherwise kept. New directory and
//! report wording is marked UNVERIFIED against a native
//! frame in both locales.
//!
//! No fake final data anywhere: followed channels,
//! directory entries, posts, admins and followers are all
//! caller-supplied, an empty list renders its native empty
//! state, a fetch in flight renders loading rows and never
//! the empty text, and a failure says so with its retry.
//! A channel with no photo keeps the channel glyph disc, a post
//! with no view count paints none (the egui shell draws no
//! view counts; none reach it), and the follower sample
//! is labelled a sample while the caller says it is one.
//! Channel posts carry no forward and no star row, the
//! media module's settled rule.
//!
//! Theme, icons, i18n and a11y ride the shared facades:
//! every color is a [`Theme`] token, every glyph is an
//! [`Icon`] through `icons::element` (selected means
//! filled, resting means outline), every string resolves
//! through the locale, and every control carries an
//! [`crate::a11y`] node (switches announce their state,
//! chips and radios their selected state, rows their
//! position in the set, reaction pills their pressed
//! state). Hit targets keep the 40pt floor even where the
//! painted disc is smaller.
//!
//! Wiring: `lib.rs` declares the module and the shell
//! holds the state beside the model, feeds it backend
//! events, renders it in place of the old generic Channels
//! panel, and runs its actions against the backend.
//!
//! UNVERIFIED, stated plainly: pixel parity on a real
//! GPU window and the Material glyph family resolution the
//! icons module already flags, and the directory and
//! report pages against a native frame.

use std::rc::Rc;

use gpui::{
    div, img, prelude::*, px, uniform_list, AnyElement, Context, Div, FontWeight, ImageSource,
    ObjectFit, Stateful, StyledImage,
};

use crate::a11y;
use crate::i18n::{self, Locale};
use crate::icons::{self, Icon};
use crate::theme::{Color, Theme};

// ----------------------------------------------------------------
// Geometry
// ----------------------------------------------------------------

/// Panel width in points: the native list width
/// (`Layout::chat_list`), the panel these pages replace.
/// The caller places the panel; this module never
/// positions itself.
pub const WIDTH: f32 = 440.0;
/// Channel row height: the shared chat row the egui panel
/// renders its channels with.
pub const ROW_H: f32 = 72.0;
/// Directory and follower row height, the native two-line
/// row without the chat row's trailing time column.
pub const ENTRY_ROW_H: f32 = 64.0;
/// Minimum page row height; two-line rows grow past it,
/// the settings panel's row floor.
pub const ROW_MIN_H: f32 = 52.0;
/// The create page's photo disc diameter (egui
/// `channel_create_photo_disc`).
pub const CREATE_PHOTO_DISC: f32 = 120.0;
/// The info page's identity disc diameter.
pub const INFO_AVATAR: f32 = 96.0;
/// Below this pane width the guest notice stacks instead
/// of sitting on one row (egui `guest_notice_stacks`: text
/// plus gap plus the follow button measure 328px in the
/// widest locale, so below 344 the centered row clips).
pub const GUEST_NOTICE_STACK_BELOW: f32 = 344.0;
/// Widest a post bubble grows, the conversation measure.
pub const POST_MAX_W: f32 = 520.0;
/// Most reaction pills one post paints before the rest
/// fold into the counted overflow pill.
pub const REACTIONS_SHOWN: usize = 6;

// ----------------------------------------------------------------
// Strings
// ----------------------------------------------------------------

/// One interface string in `locale`: the central i18n catalog
/// first, then this module's verbatim catalog copies, then
/// the key itself (visible in development, never a panic),
/// the same contract as [`i18n::t`].
#[must_use]
pub fn s(key: &str, locale: Locale) -> &str {
    if let Some(value) = i18n::try_t(key, locale) {
        return value;
    }
    let table = match locale {
        Locale::En => EN,
        Locale::Id => ID,
    };
    lookup(table, key).or_else(|| lookup(EN, key)).unwrap_or(key)
}

fn lookup(table: &[(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.binary_search_by(|(candidate, _)| (*candidate).cmp(key)).ok().map(|i| table[i].1)
}

/// [`s`] with one named placeholder filled, the catalogs'
/// `{name}` form. A placeholder with no value supplied is
/// left standing, visible rather than silently dropped.
#[must_use]
pub fn sf(key: &str, locale: Locale, name: &str, value: &str) -> String {
    s(key, locale).replace(&format!("{{{name}}}"), value)
}

/// English copies from `crates/app/locales/`, for the keys
/// the central catalog has not copied yet, plus the directory
/// and report wording marked in the module note. Sorted by
/// key. When the central catalog grows a key, delete the copy here;
/// the parity test below fails while a key lives in both
/// places.
pub const EN: &[(&str, &str)] = &[
    ("channels.add_photo", "Add photo"),
    ("channels.admin_target_hint", "Admin's phone number or address"),
    ("channels.admin_title", "Channel admins"),
    ("channels.bar_follower", "Only admins can post in this channel."),
    ("channels.bar_guest", "You are not following this channel."),
    ("channels.block_channel", "Block channel"),
    ("channels.create_action", "Create channel"),
    ("channels.demote_admin", "Demote admin"),
    ("channels.demote_confirm", "Demote"),
    ("channels.demote_title", "Demote {name}?"),
    ("channels.desc_hint", "Describe your channel. Include information to help people get to know your channel."),
    ("channels.desc_label", "Description"),
    ("channels.desc_placeholder", "Description (optional)"),
    ("channels.edit_save", "Save"),
    ("channels.edit_title", "Edit channel"),
    ("channels.find", "Find channels"),
    ("channels.find_caption", "Browse channels to follow"),
    ("channels.find_empty", "No channels to discover yet"),
    ("channels.find_empty_caption", "Channels you can follow will show up here."),
    ("channels.find_unavailable", "Finding channels is not available in this client yet."),
    ("channels.follow", "Follow"),
    ("channels.follower_mute", "Mute follower activity"),
    ("channels.following", "Following"),
    ("channels.info_admins", "Admins"),
    ("channels.info_created", "Created"),
    ("channels.info_followers_sample", "Some followers"),
    ("channels.info_invite", "Invite link"),
    ("channels.load_failed", "Channels could not be loaded."),
    ("channels.load_older", "Load older updates"),
    ("channels.mute", "Mute notifications"),
    ("channels.name_placeholder", "Channel name"),
    ("channels.name_required", "Give the channel a name first."),
    ("channels.picture_change", "Change photo"),
    ("channels.picture_remove", "Remove photo"),
    ("channels.post_hint", "Post an update"),
    ("channels.posts_empty", "No updates yet"),
    ("channels.posts_empty_caption", "Updates from this channel will show up here."),
    ("channels.posts_failed", "Updates could not be loaded."),
    ("channels.remove_picture_title", "Remove channel photo?"),
    ("channels.report", "Report channel"),
    ("channels.report_also_block", "Block this channel"),
    ("channels.report_body", "Tell WhatsApp why you are reporting this channel. The channel admins will not be notified."),
    ("channels.report_details_hint", "Add details (optional)"),
    ("channels.report_reason_harassment", "Harassment or bullying"),
    ("channels.report_reason_hate", "Hate speech"),
    ("channels.report_reason_misinformation", "Misinformation"),
    ("channels.report_reason_other", "Other"),
    ("channels.report_reason_scam", "Scam or fraud"),
    ("channels.report_reason_sexual", "Sexual content"),
    ("channels.report_reason_spam", "Spam"),
    ("channels.report_reason_violence", "Violence"),
    ("channels.report_unavailable", "Reporting a channel is not available in this client yet."),
    ("channels.role_admin", "You admin this channel"),
    ("channels.role_owner", "Your channel"),
    ("channels.see_all_followers", "See all followers"),
    ("channels.share", "Share channel"),
    ("channels.target_invalid", "Type an admin's phone number or address first."),
    ("channels.transfer_confirm", "Transfer"),
    ("channels.transfer_ownership", "Transfer ownership"),
    ("channels.transfer_title", "Transfer channel ownership to {name}?"),
    ("channels.unblock_channel", "Unblock channel"),
    ("channels.unfollow_confirm", "Unfollow"),
    ("channels.unfollow_title", "Unfollow {name}?"),
    ("channels.unmute", "Unmute notifications"),
    ("channels.you_follow", "Channels you follow"),
    ("profile.channel_info", "Channel info"),
];

/// Indonesian copies from `crates/app/locales/id/`, the
/// same keys in the same order. The directory and report
/// rows follow WhatsApp's Indonesian voice and are
/// UNVERIFIED against a native frame, like their English.
pub const ID: &[(&str, &str)] = &[
    ("channels.add_photo", "Tambah foto"),
    ("channels.admin_target_hint", "Nomor telepon atau alamat admin"),
    ("channels.admin_title", "Admin saluran"),
    ("channels.bar_follower", "Hanya admin yang dapat mengirim pesan di saluran ini."),
    ("channels.bar_guest", "Anda tidak mengikuti saluran ini."),
    ("channels.block_channel", "Blokir saluran"),
    ("channels.create_action", "Buat saluran"),
    ("channels.demote_admin", "Turunkan admin"),
    ("channels.demote_confirm", "Turunkan jabatan"),
    ("channels.demote_title", "Turunkan {name} dari admin?"),
    ("channels.desc_hint", "Deskripsikan saluran Anda. Sertakan informasi untuk membantu orang mengenal saluran Anda."),
    ("channels.desc_label", "Deskripsi"),
    ("channels.desc_placeholder", "Deskripsi (opsional)"),
    ("channels.edit_save", "Simpan"),
    ("channels.edit_title", "Edit saluran"),
    ("channels.find", "Temukan saluran"),
    ("channels.find_caption", "Jelajahi saluran untuk diikuti"),
    ("channels.find_empty", "Belum ada saluran untuk ditemukan"),
    ("channels.find_empty_caption", "Saluran yang dapat Anda ikuti akan muncul di sini."),
    ("channels.find_unavailable", "Menemukan saluran belum tersedia di klien ini."),
    ("channels.follow", "Ikuti"),
    ("channels.follower_mute", "Bisukan aktivitas pengikut"),
    ("channels.following", "Mengikuti"),
    ("channels.info_admins", "Admin"),
    ("channels.info_created", "Dibuat"),
    ("channels.info_followers_sample", "Sebagian pengikut"),
    ("channels.info_invite", "Tautan undangan"),
    ("channels.load_failed", "Saluran tidak dapat dimuat."),
    ("channels.load_older", "Muat pembaruan lama"),
    ("channels.mute", "Bisukan notifikasi"),
    ("channels.name_placeholder", "Nama saluran"),
    ("channels.name_required", "Beri nama saluran terlebih dahulu."),
    ("channels.picture_change", "Ganti foto"),
    ("channels.picture_remove", "Hapus foto"),
    ("channels.post_hint", "Kirim pembaruan"),
    ("channels.posts_empty", "Belum ada pembaruan"),
    ("channels.posts_empty_caption", "Pembaruan dari saluran ini akan muncul di sini."),
    ("channels.posts_failed", "Pembaruan tidak dapat dimuat."),
    ("channels.remove_picture_title", "Hapus foto saluran?"),
    ("channels.report", "Laporkan saluran"),
    ("channels.report_also_block", "Blokir saluran ini"),
    ("channels.report_body", "Beri tahu WhatsApp alasan Anda melaporkan saluran ini. Admin saluran tidak akan diberi tahu."),
    ("channels.report_details_hint", "Tambahkan detail (opsional)"),
    ("channels.report_reason_harassment", "Pelecehan atau perundungan"),
    ("channels.report_reason_hate", "Ujaran kebencian"),
    ("channels.report_reason_misinformation", "Misinformasi"),
    ("channels.report_reason_other", "Lainnya"),
    ("channels.report_reason_scam", "Penipuan"),
    ("channels.report_reason_sexual", "Konten seksual"),
    ("channels.report_reason_spam", "Spam"),
    ("channels.report_reason_violence", "Kekerasan"),
    ("channels.report_unavailable", "Melaporkan saluran belum tersedia di klien ini."),
    ("channels.role_admin", "Anda adalah admin saluran ini"),
    ("channels.role_owner", "Saluran Anda"),
    ("channels.see_all_followers", "Lihat semua pengikut"),
    ("channels.share", "Bagikan saluran"),
    ("channels.target_invalid", "Masukkan nomor telepon atau alamat admin terlebih dahulu."),
    ("channels.transfer_confirm", "Alihkan"),
    ("channels.transfer_ownership", "Alihkan kepemilikan"),
    ("channels.transfer_title", "Alihkan kepemilikan saluran ke {name}?"),
    ("channels.unblock_channel", "Buka blokir saluran"),
    ("channels.unfollow_confirm", "Berhenti mengikuti"),
    ("channels.unfollow_title", "Berhenti mengikuti {name}?"),
    ("channels.unmute", "Bunyikan notifikasi"),
    ("channels.you_follow", "Saluran yang Anda ikuti"),
    ("profile.channel_info", "Info saluran"),
];

// ----------------------------------------------------------------
// Core types
// ----------------------------------------------------------------

/// This account's role in one channel, the backend's
/// `LiveChannelRole` in the surface's own spelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Role {
    /// Not following the channel: the directory and the
    /// guest bar's role.
    #[default]
    Guest,
    /// Following the channel; posts are one-way.
    Follower,
    /// Can post and manage updates.
    Admin,
    /// Owns the channel.
    Owner,
}

impl Role {
    /// Admins and owners keep the composer; followers and
    /// guests get the bar (egui `channel_composer_blocked`:
    /// a channel whose metadata has not landed reads as
    /// guest, one-way until the role proves otherwise).
    #[must_use]
    pub const fn can_post(self) -> bool {
        matches!(self, Self::Admin | Self::Owner)
    }

    /// Whether the admin surface stands for this role:
    /// edit, picture and the follower-activity mute.
    #[must_use]
    pub const fn can_admin(self) -> bool {
        self.can_post()
    }

    /// Whether the owner-only section stands: demote and
    /// transfer.
    #[must_use]
    pub const fn is_owner(self) -> bool {
        matches!(self, Self::Owner)
    }

    /// The owner cannot unfollow their own channel and a
    /// guest has nothing to leave; followers and admins
    /// confirm first (the header menu's rule).
    #[must_use]
    pub const fn can_unfollow(self) -> bool {
        matches!(self, Self::Follower | Self::Admin)
    }

    /// The role note under the info identity, where the
    /// native dock prints one; followers and guests get
    /// none.
    #[must_use]
    pub const fn note_key(self) -> Option<&'static str> {
        match self {
            Self::Owner => Some("channels.role_owner"),
            Self::Admin => Some("channels.role_admin"),
            Self::Guest | Self::Follower => None,
        }
    }
}

/// Where one caller fetch stands. A fetch in flight
/// renders loading rows and never the empty text; a
/// failure says so with its retry.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LoadState {
    /// The list on hand is the answer, empty or not.
    #[default]
    Ready,
    /// A fetch is in flight and nothing stands yet.
    Loading,
    /// The fetch failed; the caller's words for why, when
    /// it has better than the surface's own line.
    Failed(Option<String>),
    /// Content stands and a refresh or next page failed
    /// over it: the rows stay, the retry rides below them.
    PartialFailed(Option<String>),
    /// No fetch stands behind the surface at all: the
    /// backend contract carries no call for it, so nothing
    /// was asked and nothing can be retried. Distinct from
    /// [`Self::Ready`] with an empty list (a fetch answered
    /// with nothing) and from [`Self::Failed`] (a fetch was
    /// sent and refused). The directory stands here until a
    /// directory fetch exists in the contract.
    Unavailable,
}

impl LoadState {
    /// Whether loading rows paint instead of content.
    #[must_use]
    pub const fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    /// Whether the failed view replaces the content.
    #[must_use]
    pub const fn is_failed(&self) -> bool {
        matches!(self, Self::Failed(_))
    }

    /// Whether no fetch stands behind the surface.
    #[must_use]
    pub const fn is_unavailable(&self) -> bool {
        matches!(self, Self::Unavailable)
    }
}

/// What the Find channels body paints for one frame, the
/// directory state machine in one place so the render and
/// its tests read the same transitions. `Unavailable`
/// wins over every other input: with no directory fetch in
/// the contract, caller rows could only be invented, so
/// they never paint. A loading or failed fetch replaces
/// the body only while nothing stands yet; once rows
/// stand, a refresh failure rides below them instead
/// ([`LoadState::PartialFailed`], painted by the caller).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectoryBody {
    /// No directory fetch exists; the honest notice.
    Unavailable,
    /// The first fetch is in flight; loading rows.
    Loading,
    /// The first fetch failed; the failure and its retry.
    Failed,
    /// The fetch answered and the query leaves no rows.
    Empty {
        /// A query or category is narrowing the answer, so
        /// the empty words are the no-results words.
        searching: bool,
    },
    /// Directory rows stand.
    Rows,
}

/// Classifies one directory frame from where its fetch
/// stands, how many entries the caller holds, how many
/// rows the query leaves, and whether a query or category
/// narrows them.
#[must_use]
pub const fn directory_body_state(
    load: &LoadState,
    entries: usize,
    visible_rows: usize,
    searching: bool,
) -> DirectoryBody {
    match load {
        LoadState::Unavailable => DirectoryBody::Unavailable,
        LoadState::Loading if entries == 0 => DirectoryBody::Loading,
        LoadState::Failed(_) if entries == 0 => DirectoryBody::Failed,
        _ if visible_rows == 0 => DirectoryBody::Empty { searching },
        _ => DirectoryBody::Rows,
    }
}

/// One channel as the caller resolved it: the roster row
/// facts (preview, time, unread) folded with the backend
/// metadata the roster cannot say (role, follower count,
/// verified flag, invite code), the egui panel's split
/// joined into one record for painting.
#[derive(Clone)]
pub struct ChannelEntry {
    /// Stable id, the channel JID (`...@newsletter`) in
    /// live mode.
    pub id: String,
    /// Channel name.
    pub name: String,
    /// Channel description, empty when it has none.
    pub description: String,
    /// Follower count as the server reports it.
    pub followers: u64,
    /// The server marks the channel verified.
    pub verified: bool,
    /// This account's role in the channel.
    pub role: Role,
    /// This account muted the channel's updates.
    pub muted: bool,
    /// This account muted follower-activity notifications;
    /// only meaningful for admins and owners.
    pub follower_muted: bool,
    /// The invite code (`whatsapp.com/channel/<code>`),
    /// when the server reports one.
    pub invite_code: Option<String>,
    /// Creation day in the caller's words, when known;
    /// `None` paints no Created row rather than a guess.
    pub created_label: Option<String>,
    /// Unread updates in the roster row.
    pub unread: u32,
    /// Last update preview for the followed row.
    pub last_post: String,
    /// Last activity in the caller's words ("12:04",
    /// "Yesterday"), empty when unknown.
    pub last_time_label: String,
    /// The channel photo, when fetched; `None` keeps the
    /// channel glyph disc, never a fake photo.
    pub photo: Option<ImageSource>,
    /// The channel sits in favorites.
    pub favorite: bool,
    /// The channel sits in the blocked set.
    pub blocked: bool,
    /// Directory category in the caller's words, when the
    /// directory groups by one.
    pub category: Option<String>,
}

impl ChannelEntry {
    /// The invite link the info row copies, when a code
    /// stands.
    #[must_use]
    pub fn invite_url(&self) -> Option<String> {
        self.invite_code.as_deref().map(invite_url)
    }
}

/// The invite link for one code, the info dock's format.
#[must_use]
pub fn invite_url(code: &str) -> String {
    format!("https://whatsapp.com/channel/{code}")
}

/// The house count formatting (egui `format_count`):
/// raw to 999, then whole thousands and millions with the
/// plus the native follower line carries.
#[must_use]
pub fn format_count(count: u64) -> String {
    match count {
        0..=999 => count.to_string(),
        1_000..=999_999 => format!("{}K+", count / 1_000),
        _ => format!("{}M+", count / 1_000_000),
    }
}

/// The follower count in words: the locale's singular
/// form for exactly one, the counted form otherwise, with
/// [`format_count`] above the raw range (egui
/// `followers_text`).
#[must_use]
pub fn followers_text(count: u64, locale: Locale) -> String {
    if count == 1 {
        s("channels.followers_one", locale).to_owned()
    } else {
        sf("channels.followers", locale, "count", &format_count(count))
    }
}

/// What one channel post carries. The stream paints the
/// native bubble anatomy per kind; a kind the caller
/// cannot resolve paints its label line, never a fake
/// body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PostKind {
    /// Plain text update.
    #[default]
    Text,
    /// Photo with an optional caption.
    Image,
    /// Video with an optional caption and duration.
    Video,
    /// Voice update with a duration.
    Voice,
    /// Document update.
    Document,
    /// Poll update; the options ride in [`Post::poll`].
    Poll,
    /// Link update with a preview label.
    Link,
    /// Anything else the protocol carries; the body is
    /// the caller's honest label for it.
    Unsupported,
}

impl PostKind {
    /// The glyph seat for media kinds in the post menu and
    /// the media row; text and polls carry none.
    #[must_use]
    pub const fn icon(self) -> Option<Icon> {
        match self {
            Self::Image => Some(Icon::Image),
            Self::Video => Some(Icon::Videocam),
            Self::Voice => Some(Icon::Mic),
            Self::Document => Some(Icon::Document),
            Self::Link => Some(Icon::Link),
            Self::Text | Self::Poll | Self::Unsupported => None,
        }
    }
}

/// One poll option with its standing votes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollOption {
    /// Option text.
    pub label: String,
    /// Votes as the counters report them.
    pub votes: u32,
    /// This account picked the option.
    pub selected: bool,
}

/// A poll post's standing, caller-resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Poll {
    /// The poll question.
    pub question: String,
    /// Options in the post's order.
    pub options: Vec<PollOption>,
    /// More than one option may stand picked.
    pub multiple: bool,
}

impl Poll {
    /// Total votes across the options.
    #[must_use]
    pub fn total_votes(&self) -> u32 {
        self.options.iter().map(|option| option.votes).sum()
    }

    /// One option's share of the vote, whole percent; a
    /// poll with no votes reads zero everywhere, never a
    /// division by nothing.
    #[must_use]
    pub fn percent(&self, index: usize) -> u32 {
        let total = self.total_votes();
        match self.options.get(index) {
            Some(option) if total > 0 => option.votes * 100 / total,
            _ => 0,
        }
    }

    /// Whether this account has voted at all; the native
    /// poll shows shares once a pick stands.
    #[must_use]
    pub fn voted(&self) -> bool {
        self.options.iter().any(|option| option.selected)
    }
}

/// One channel update in the stream, caller-resolved.
/// Reaction and poll counters arrive as live updates over
/// the body, the backend's `LiveChannelCounters` shape.
#[derive(Clone)]
pub struct Post {
    /// Stable id, the server id in live mode.
    pub id: String,
    /// What the post carries.
    pub kind: PostKind,
    /// Text body or media caption; empty for a captionless
    /// media post.
    pub body: String,
    /// Post time in the caller's words.
    pub time_label: String,
    /// Day divider label ("Today", a date) when this post
    /// opens a new day in the stream.
    pub day_label: Option<String>,
    /// Media pixels, when fetched.
    pub media: Option<ImageSource>,
    /// Media caption line under the pixels (file name,
    /// link host), when the caller has one.
    pub media_label: Option<String>,
    /// Duration in the caller's words for video and voice.
    pub duration_label: Option<String>,
    /// Reaction summary, (emoji, count) in standing order.
    pub reactions: Vec<(String, u32)>,
    /// This account's reaction, when one stands.
    pub my_reaction: Option<String>,
    /// The poll standing, for poll posts.
    pub poll: Option<Poll>,
    /// The post was edited after posting.
    pub edited: bool,
    /// View count, only when the caller truly has one;
    /// the egui shell draws none and `None` paints none.
    pub views: Option<u64>,
}

impl Post {
    /// Total reactions across the summary.
    #[must_use]
    pub fn reaction_total(&self) -> u32 {
        self.reactions.iter().map(|(_, count)| count).sum()
    }
}

/// One person in the admin list or the follower sample:
/// a name, and only what the caller truly carries. The
/// sample carries names only in the egui dock; a photo
/// paints only when the caller resolved one.
#[derive(Clone)]
pub struct Person {
    /// Stable id, the user JID or LID in live mode.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Second line in the caller's words (a role, a
    /// number), when known.
    pub subtitle: Option<String>,
    /// Photo, when fetched.
    pub photo: Option<ImageSource>,
    /// The person admins the channel.
    pub is_admin: bool,
    /// The person owns the channel.
    pub is_owner: bool,
    /// The person is this account.
    pub is_me: bool,
}

/// A mute duration from the native set, the conversation
/// menu's three rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MuteDuration {
    /// Eight hours.
    EightHours,
    /// One week.
    OneWeek,
    /// Until unmuted by hand.
    Always,
}

impl MuteDuration {
    /// The three rows in native order.
    pub const ALL: [Self; 3] = [Self::EightHours, Self::OneWeek, Self::Always];

    /// Locale key naming the duration.
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::EightHours => "conversation.mute_8_hours",
            Self::OneWeek => "conversation.mute_1_week",
            Self::Always => "conversation.mute_always",
        }
    }

    /// The duration in seconds, `None` for always.
    #[must_use]
    pub const fn seconds(self) -> Option<u64> {
        match self {
            Self::EightHours => Some(8 * 60 * 60),
            Self::OneWeek => Some(7 * 24 * 60 * 60),
            Self::Always => None,
        }
    }
}

/// Why a channel is being reported, the native reason
/// list. UNVERIFIED against a native frame (module note).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReportReason {
    /// Spam.
    Spam,
    /// Scam or fraud.
    Scam,
    /// Hate speech.
    Hate,
    /// Violence.
    Violence,
    /// Sexual content.
    Sexual,
    /// Harassment or bullying.
    Harassment,
    /// Misinformation.
    Misinformation,
    /// Anything else; the details field carries it.
    Other,
}

impl ReportReason {
    /// The reasons in native order.
    pub const ALL: [Self; 8] = [
        Self::Spam,
        Self::Scam,
        Self::Hate,
        Self::Violence,
        Self::Sexual,
        Self::Harassment,
        Self::Misinformation,
        Self::Other,
    ];

    /// Locale key naming the reason.
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Spam => "channels.report_reason_spam",
            Self::Scam => "channels.report_reason_scam",
            Self::Hate => "channels.report_reason_hate",
            Self::Violence => "channels.report_reason_violence",
            Self::Sexual => "channels.report_reason_sexual",
            Self::Harassment => "channels.report_reason_harassment",
            Self::Misinformation => "channels.report_reason_misinformation",
            Self::Other => "channels.report_reason_other",
        }
    }
}

/// Which channels page stands open. `Followed` is the
/// panel every other page drills from; the channel view
/// and its info, admin, followers and report pages drill
/// inside the open channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ChannelsPage {
    /// The Channels panel: followed and owned rows.
    #[default]
    Followed,
    /// Find channels, the directory.
    Directory,
    /// New channel, replacing the list while open.
    Create,
    /// One channel's post stream.
    Channel,
    /// Channel info, the dock body as a page.
    Info,
    /// Admin settings for the open channel.
    AdminSettings,
    /// Admins and followers of the open channel.
    Followers,
    /// Report the open channel.
    Report,
}

impl ChannelsPage {
    /// Header title key, the native page names. The
    /// channel view titles itself with the channel name
    /// and resolves through the entry instead.
    #[must_use]
    pub const fn title_key(self) -> &'static str {
        match self {
            Self::Followed => "nav.channels",
            Self::Directory => "channels.find",
            Self::Create => "channels.create",
            Self::Channel => "nav.channels",
            Self::Info => "profile.channel_info",
            Self::AdminSettings => "channels.edit_title",
            Self::Followers => "channels.info_followers_sample",
            Self::Report => "channels.report",
        }
    }

    /// Where the header back arrow steps; `None` at the
    /// panel, whose header carries no back control (rail
    /// navigation is the shell's job, the egui rule). The
    /// channel view steps back to the list it opened from,
    /// which the caller may intercept when it opened the
    /// channel from the directory or a chat.
    #[must_use]
    pub const fn parent(self) -> Option<Self> {
        match self {
            Self::Followed => None,
            Self::Directory | Self::Create | Self::Channel => Some(Self::Followed),
            Self::Info => Some(Self::Channel),
            Self::AdminSettings | Self::Followers | Self::Report => Some(Self::Info),
        }
    }
}

/// Which text field asks for focus. Editing belongs to
/// the caller's text field; these rows only paint and ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    /// Followed list search.
    FollowedSearch,
    /// Directory search.
    DirectorySearch,
    /// Create channel name.
    CreateName,
    /// Create channel description.
    CreateDescription,
    /// Edit channel name.
    EditName,
    /// Edit channel description.
    EditDescription,
    /// Owner admin target.
    AdminTarget,
    /// Followers search.
    FollowersSearch,
    /// Report details.
    ReportDetails,
    /// The admin composer in the channel view; the
    /// composer itself is the caller's surface.
    Composer,
}

/// Which search field a clear tap belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SearchTarget {
    /// Followed list search.
    Followed,
    /// Directory search.
    Directory,
    /// Followers search.
    Followers,
}

/// A destructive or committing step parked in the confirm
/// sheet, the egui confirm modal's channel family plus
/// block and post deletion. Nothing sends until the
/// caller runs the accepted confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirm {
    /// Unfollow one channel, naming it.
    Unfollow {
        /// Channel id.
        id: String,
        /// Channel name for the title.
        name: String,
    },
    /// Block one channel, naming it.
    Block {
        /// Channel id.
        id: String,
        /// Channel name for the title.
        name: String,
    },
    /// Unblock one channel, naming it.
    Unblock {
        /// Channel id.
        id: String,
        /// Channel name for the title.
        name: String,
    },
    /// Remove the open channel's photo.
    RemovePicture {
        /// Channel name for the title.
        name: String,
    },
    /// Demote one admin, naming the target.
    Demote {
        /// Target user address the backend command carries.
        user_id: String,
        /// Target name or address for the title.
        name: String,
    },
    /// Transfer ownership to one admin, naming them: the
    /// dock's most destructive action names its recipient.
    Transfer {
        /// Target user address the backend command carries.
        user_id: String,
        /// Target name or address for the title.
        name: String,
    },
    /// Delete one post from the open channel.
    DeletePost {
        /// Post id.
        post_id: String,
    },
}

impl Confirm {
    /// The (title, confirm label) the sheet paints, the
    /// egui confirm text for the channel family.
    #[must_use]
    pub fn text(&self, locale: Locale) -> (String, String) {
        match self {
            Self::Unfollow { name, .. } => (
                sf("channels.unfollow_title", locale, "name", name),
                s("channels.unfollow_confirm", locale).to_owned(),
            ),
            // The block titles name the channel through
            // the catalog's named rows, the contact block
            // confirmation's words: the channel rows
            // themselves carry no name placeholder, so
            // filling them dropped the name and painted
            // the confirm label twice.
            Self::Block { name, .. } => (
                sf("profile.block_named", locale, "name", name),
                s("channels.block_channel", locale).to_owned(),
            ),
            Self::Unblock { name, .. } => (
                sf("profile.unblock_named", locale, "name", name),
                s("channels.unblock_channel", locale).to_owned(),
            ),
            Self::RemovePicture { .. } => (
                s("channels.remove_picture_title", locale).to_owned(),
                s("common.remove", locale).to_owned(),
            ),
            Self::Demote { name, .. } => (
                sf("channels.demote_title", locale, "name", name),
                s("channels.demote_confirm", locale).to_owned(),
            ),
            Self::Transfer { name, .. } => (
                sf("channels.transfer_title", locale, "name", name),
                s("channels.transfer_confirm", locale).to_owned(),
            ),
            Self::DeletePost { .. } => {
                (s("menu.delete_title", locale).to_owned(), s("common.delete", locale).to_owned())
            }
        }
    }
}

/// Which sheet stands over the panel, if any.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Sheet {
    /// No sheet.
    #[default]
    None,
    /// One followed row's context menu, by channel id.
    RowMenu(String),
    /// The open channel's header overflow menu.
    ChannelMenu,
    /// One post's menu, by post id.
    PostMenu(String),
    /// The reaction picker for one post, by post id.
    ReactionPicker(String),
    /// Mute durations for one channel, by channel id.
    MuteOptions(String),
    /// A parked confirmation.
    Confirm(Confirm),
}

/// One row of a channel context menu, in native order.
/// The followed row menu carries no Open row: the row
/// click itself opens the channel (the egui rule).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuRow {
    /// Channel info.
    Info,
    /// Mute notifications (opens the durations).
    Mute,
    /// Unmute notifications.
    Unmute,
    /// Add to or remove from favorites.
    Favorite,
    /// Share the channel invite.
    Share,
    /// Report the channel.
    Report,
    /// Block or unblock the channel.
    Block,
    /// Unfollow the channel, behind confirmation.
    Unfollow,
}

impl MenuRow {
    /// Locale key naming the row, resolved against the
    /// entry's standing state where the row flips.
    #[must_use]
    pub const fn label_key(self, entry: &ChannelEntry) -> &'static str {
        match self {
            Self::Info => "channels.info",
            Self::Mute => "channels.mute",
            Self::Unmute => "channels.unmute",
            Self::Favorite => {
                if entry.favorite {
                    "profile.remove_favorite"
                } else {
                    "profile.add_favorite"
                }
            }
            Self::Share => "channels.share",
            Self::Report => "channels.report",
            Self::Block => {
                if entry.blocked {
                    "channels.unblock_channel"
                } else {
                    "channels.block_channel"
                }
            }
            Self::Unfollow => "channels.unfollow",
        }
    }

    /// The row's glyph, the egui menus' seats.
    #[must_use]
    pub const fn icon(self) -> Icon {
        match self {
            Self::Info => Icon::Info,
            Self::Mute => Icon::BellOff,
            Self::Unmute => Icon::Bell,
            Self::Favorite => Icon::Heart,
            Self::Share => Icon::Share,
            Self::Report => Icon::BugReport,
            Self::Block => Icon::Cancel,
            Self::Unfollow => Icon::Delete,
        }
    }

    /// Whether the row paints in the danger voice. The
    /// header menu keeps every row neutral, the native
    /// menu treatment; the info page's bottom group is
    /// where danger lives.
    #[must_use]
    pub const fn danger_in_info(self) -> bool {
        matches!(self, Self::Block | Self::Unfollow | Self::Report)
    }
}

/// The followed row menu's rows for one entry: Channel
/// info, and in live mode the mute toggle and unfollow.
/// The owner cannot unfollow, a guest has nothing to
/// leave, and without live metadata the role is unknown
/// so unfollow stays out, the egui menu rule for rule.
#[must_use]
pub fn row_menu_rows(entry: &ChannelEntry, live_mode: bool) -> Vec<MenuRow> {
    let mut rows = vec![MenuRow::Info];
    if live_mode {
        rows.push(if entry.muted { MenuRow::Unmute } else { MenuRow::Mute });
        if entry.role.can_unfollow() {
            rows.push(MenuRow::Unfollow);
        }
    }
    rows
}

/// The channel header overflow menu's rows: Channel info,
/// the mute toggle, share, then unfollow where the role
/// allows it, else report and block for a guest standing
/// in a channel they do not follow. The egui header menu
/// carries info, mute and unfollow; share, report and
/// block are the native rows the directory and report
/// pages need a door from (module note).
#[must_use]
pub fn channel_menu_rows(entry: &ChannelEntry, live_mode: bool) -> Vec<MenuRow> {
    let mut rows = vec![MenuRow::Info];
    if live_mode {
        rows.push(if entry.muted { MenuRow::Unmute } else { MenuRow::Mute });
    }
    if entry.invite_code.is_some() {
        rows.push(MenuRow::Share);
    }
    if entry.role.can_unfollow() {
        rows.push(MenuRow::Unfollow);
    }
    if !entry.role.is_owner() {
        rows.push(MenuRow::Report);
        rows.push(MenuRow::Block);
    }
    rows
}

/// One row of a post's menu. Channel posts carry no
/// forward and no star, the media module's settled rule;
/// deletion is the admins' row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PostMenuRow {
    /// React to the post.
    React,
    /// Copy the post text.
    CopyText,
    /// Report the post's channel.
    Report,
    /// Delete the post, admins and owners only.
    Delete,
}

impl PostMenuRow {
    /// Locale key naming the row.
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::React => "menu.react",
            Self::CopyText => "menu.copy_text",
            Self::Report => "menu.report",
            Self::Delete => "common.delete",
        }
    }

    /// The row's glyph.
    #[must_use]
    pub const fn icon(self) -> Icon {
        match self {
            Self::React => Icon::Smile,
            Self::CopyText => Icon::Copy,
            Self::Report => Icon::BugReport,
            Self::Delete => Icon::Delete,
        }
    }
}

/// The post menu's rows for one post and role: react
/// always, copy while text stands, report for everyone
/// but the owner, delete for the roles that can post.
#[must_use]
pub fn post_menu_rows(post: &Post, role: Role) -> Vec<PostMenuRow> {
    let mut rows = vec![PostMenuRow::React];
    if !post.body.trim().is_empty() {
        rows.push(PostMenuRow::CopyText);
    }
    if !role.is_owner() {
        rows.push(PostMenuRow::Report);
    }
    if role.can_post() {
        rows.push(PostMenuRow::Delete);
    }
    rows
}

/// The six quick reactions, in the native order (the
/// calls module's set, the message menu's own).
pub const QUICK_REACTIONS: [&str; 6] =
    ["\u{1f44d}", "\u{2764}\u{fe0f}", "\u{1f602}", "\u{1f62e}", "\u{1f622}", "\u{1f64f}"];

/// Resolves the admin target field into the address the
/// backend commands carry: an address typed with its
/// domain passes as it is, a bare phone number gains the
/// WhatsApp user domain, and anything else is not an
/// address (egui `channel_admin_jid`, rule for rule: only
/// a user or LID domain names a person, the local part is
/// digits with an optional device suffix, a bare number
/// may carry phone punctuation but no letters, and a
/// trunk zero is not a country code).
#[must_use]
pub fn admin_jid(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.contains('@') {
        let (local, domain) = trimmed.split_once('@')?;
        if !matches!(domain, "s.whatsapp.net" | "lid") {
            return None;
        }
        let (number, device) = match local.split_once(':') {
            Some((number, device)) => (number, Some(device)),
            None => (local, None),
        };
        let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if !digits(number) || device.is_some_and(|d| !digits(d)) {
            return None;
        }
        return Some(trimmed.to_owned());
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '(' | ')' | '.'))
    {
        return None;
    }
    let digits: String = trimmed.chars().filter(char::is_ascii_digit).collect();
    if (7..=15).contains(&digits.len()) && !digits.starts_with('0') {
        Some(format!("{digits}@s.whatsapp.net"))
    } else {
        None
    }
}

/// Whether the guest notice stacks instead of sitting on
/// one row at this pane width (egui `guest_notice_stacks`).
#[must_use]
pub const fn guest_notice_stacks(pane_width: f32) -> bool {
    pane_width < GUEST_NOTICE_STACK_BELOW
}

/// The followed rows a query leaves standing: title match
/// over the account's own channels, newest first as the
/// caller ordered them. A blank query leaves the list
/// whole; the answer is never a directory suggestion.
#[must_use]
pub fn filter_followed<'a>(entries: &'a [ChannelEntry], query: &str) -> Vec<&'a ChannelEntry> {
    let query = query.trim().to_lowercase();
    entries
        .iter()
        .filter(|entry| query.is_empty() || entry.name.to_lowercase().contains(&query))
        .collect()
}

/// The directory rows a query and category leave standing:
/// name or description match inside the picked category.
#[must_use]
pub fn filter_directory<'a>(
    entries: &'a [ChannelEntry],
    query: &str,
    category: Option<&str>,
) -> Vec<&'a ChannelEntry> {
    let query = query.trim().to_lowercase();
    entries
        .iter()
        .filter(|entry| category.is_none_or(|picked| entry.category.as_deref() == Some(picked)))
        .filter(|entry| {
            query.is_empty()
                || entry.name.to_lowercase().contains(&query)
                || entry.description.to_lowercase().contains(&query)
        })
        .collect()
}

/// Unread updates across the followed rows, muted
/// channels silent: the rail badge's count.
#[must_use]
pub fn unread_total(entries: &[ChannelEntry]) -> u32 {
    entries.iter().filter(|entry| !entry.muted).map(|entry| entry.unread).sum()
}

// ----------------------------------------------------------------
// Drafts
// ----------------------------------------------------------------

/// The create page's draft. The picked picture previews
/// in the disc and rides the creation: the create command
/// carries no photo, so the caller sends it as a picture
/// set once the created event lands (the egui pending
/// picture pattern). Leaving the page keeps the draft,
/// name, description and preview alike.
#[derive(Clone, Default)]
pub struct CreateDraft {
    /// Channel name as typed.
    pub name: String,
    /// Description as typed.
    pub description: String,
    /// Picked picture preview, when one stands.
    pub photo: Option<ImageSource>,
    /// A create is in flight; the action rests disabled
    /// so a second submit cannot overwrite the pending
    /// picture or claim the first result.
    pub pending: bool,
    /// The last failure, in user words, shown in place.
    pub error: Option<String>,
}

impl CreateDraft {
    /// Whether the create action stands live: a name is
    /// present and no create is already in flight.
    #[must_use]
    pub fn ready(&self) -> bool {
        !self.name.trim().is_empty() && !self.pending
    }

    /// The trimmed (name, description) a submit sends.
    #[must_use]
    pub fn submission(&self) -> (String, String) {
        (self.name.trim().to_owned(), self.description.trim().to_owned())
    }
}

/// The admin edit form's draft, seeded from the channel
/// metadata the first time the surface opens for it. The
/// diff runs against the seed, not the live metadata: a
/// refresh that landed while the form sat open must not
/// turn an untouched field into a change that reverts it
/// (the egui edit rule).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditDraft {
    /// Name as typed.
    pub name: String,
    /// Description as typed.
    pub description: String,
    /// The name the form was seeded with.
    pub seed_name: String,
    /// The description the form was seeded with.
    pub seed_description: String,
    /// The channel the form was seeded for.
    pub seeded_for: Option<String>,
    /// A save is in flight.
    pub saving: bool,
    /// The last failure, in user words.
    pub error: Option<String>,
}

impl EditDraft {
    /// Seeds the form from one entry the first time it
    /// opens for that channel; a later open for the same
    /// channel keeps the draft.
    pub fn seed(&mut self, entry: &ChannelEntry) {
        if self.seeded_for.as_deref() != Some(entry.id.as_str()) {
            self.name.clone_from(&entry.name);
            self.description.clone_from(&entry.description);
            self.seed_name.clone_from(&entry.name);
            self.seed_description.clone_from(&entry.description);
            self.seeded_for = Some(entry.id.clone());
            self.error = None;
        }
    }

    /// The changed fields a save sends: `Some` only where
    /// the form truly moved from its seed, so an untouched
    /// field keeps its server value.
    #[must_use]
    pub fn delta(&self) -> (Option<String>, Option<String>) {
        let name = self.name.trim();
        let description = self.description.trim();
        (
            (name != self.seed_name).then(|| name.to_owned()),
            (description != self.seed_description).then(|| description.to_owned()),
        )
    }

    /// Whether a save would send anything.
    #[must_use]
    pub fn dirty(&self) -> bool {
        let (name, description) = self.delta();
        name.is_some() || description.is_some()
    }

    /// The submitted values become the new baseline after
    /// a dispatched save, so reverting a field to its
    /// pre-save value diffs as the change it now is.
    pub fn note_saved(&mut self) {
        self.seed_name = self.name.trim().to_owned();
        self.seed_description = self.description.trim().to_owned();
        self.saving = false;
        self.error = None;
    }
}

/// The report flow's draft.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReportDraft {
    /// The picked reason; the submit rests until one
    /// stands.
    pub reason: Option<ReportReason>,
    /// Optional details as typed.
    pub details: String,
    /// Also block the channel once reported, the native
    /// switch under the reasons.
    pub also_block: bool,
    /// A report is in flight.
    pub pending: bool,
    /// The last failure, in user words.
    pub error: Option<String>,
}

impl ReportDraft {
    /// Whether the submit stands live.
    #[must_use]
    pub const fn ready(&self) -> bool {
        self.reason.is_some() && !self.pending
    }
}

// ----------------------------------------------------------------
// Actions
// ----------------------------------------------------------------

/// Everything these surfaces can ask the caller to do.
/// State mutations [`ChannelsState::apply`] can settle are
/// reported the same way as the ones only the caller can
/// run, so render stays stateless and ownership stays in
/// one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChannelsAction {
    /// Open a page (a drill row, a door under the list).
    OpenPage(ChannelsPage),
    /// Header back arrow.
    Back,
    /// A text field asks for focus and editing.
    FocusField(Field),
    /// Clear a search field.
    ClearSearch(SearchTarget),
    /// Open one channel's post stream.
    OpenChannel(String),
    /// Open one channel's info page.
    OpenInfo(String),
    /// Retry the followed list fetch.
    RetryFollowed,
    /// Retry the directory fetch.
    RetryDirectory,
    /// Load the next directory page; after a failed page
    /// this row is that page's retry.
    LoadMoreDirectory,
    /// Retry the open channel's posts fetch.
    RetryPosts,
    /// Load older posts; after a failed page this row is
    /// that page's retry.
    LoadOlderPosts,
    /// Retry the channel info fetch (admin count, follower
    /// sample).
    RetryInfo,
    /// Retry the followers fetch.
    RetryFollowers,
    /// Pick one directory category chip; `None` is All.
    SelectCategory(Option<String>),
    /// Follow one channel. Guarded: at most one follow in
    /// flight per channel.
    Follow(String),
    /// Ask to unfollow one channel; parks the confirmation
    /// naming it.
    UnfollowRequest {
        /// Channel id.
        id: String,
        /// Channel name for the confirmation title.
        name: String,
    },
    /// Ask to block or unblock one channel; parks the
    /// confirmation naming it, flipped by standing state.
    BlockRequest {
        /// Channel id.
        id: String,
        /// Channel name for the confirmation title.
        name: String,
        /// The channel already sits blocked, so the ask is
        /// the unblock.
        blocked: bool,
    },
    /// Open the mute durations for one channel.
    MuteRequest(String),
    /// Set one channel's mute; `duration` rides a mute,
    /// never an unmute.
    SetMuted {
        /// Channel id.
        id: String,
        /// The new mute state.
        muted: bool,
        /// How long, for a mute picked from the sheet.
        duration: Option<MuteDuration>,
    },
    /// Flip the open channel's follower-activity mute.
    SetFollowerMuted(bool),
    /// Flip the open channel's favorite standing.
    ToggleFavorite,
    /// Copy the invite link; the caller writes the
    /// clipboard and raises the copied notice.
    CopyInvite(String),
    /// Share one channel's invite through the caller's
    /// share surface.
    ShareChannel(String),
    /// Open the open channel's media gallery.
    OpenMedia,
    /// Pick the create page's photo; the caller runs the
    /// file dialog and the square preparation, then writes
    /// the preview into the draft.
    PickCreatePhoto,
    /// Open the emoji picker for the create name field;
    /// a pick appends to the name in the caller.
    PickCreateEmoji,
    /// Submit the create page. Guarded by the draft.
    CreateSubmit,
    /// Save the admin edit form; the caller sends the
    /// delta.
    EditSave,
    /// Change the open channel's photo; the caller runs
    /// the picture pick flow.
    ChangePicture,
    /// Ask to remove the open channel's photo; parks the
    /// confirmation naming the channel.
    RemovePictureRequest(String),
    /// Ask to demote the admin named in the target field;
    /// validates the target, then parks the confirmation.
    DemoteRequest,
    /// Ask to transfer ownership to the admin named in
    /// the target field; validates, then parks.
    TransferRequest,
    /// Open one followed row's context menu.
    RowMenu(String),
    /// Open the open channel's header overflow menu.
    ChannelMenu,
    /// Open one post's menu.
    PostMenu(String),
    /// Open the reaction picker for one post.
    ReactionPicker(String),
    /// Close the standing sheet (the X, Escape, or a
    /// backdrop tap the shell routes here).
    CloseSheet,
    /// Run the parked confirmation; the caller executes
    /// it against the backend.
    ConfirmAccept(Confirm),
    /// React to one post; picking the standing reaction
    /// again clears it, the caller settles the counts.
    React {
        /// Post id.
        post_id: String,
        /// The picked emoji.
        emoji: String,
    },
    /// Vote one poll option.
    VotePoll {
        /// Post id.
        post_id: String,
        /// Option index in the post's order.
        option: usize,
    },
    /// Open one post's media full size.
    OpenPostMedia(String),
    /// Copy one post's text.
    CopyPostText(String),
    /// Ask to delete one post; parks the confirmation.
    DeletePostRequest(String),
    /// Pick one report reason.
    ReportPickReason(ReportReason),
    /// Flip the report's also-block switch.
    ReportToggleBlock,
    /// Submit the report. Guarded by the draft and by
    /// [`ChannelsProps::report_available`].
    ReportSubmit,
}

/// Callback into the caller entity, one action per tap. A
/// plain function pointer, like `calls::CallsHandler`.
pub type ChannelsHandler<T> = fn(&mut T, ChannelsAction, &mut Context<T>);

// ----------------------------------------------------------------
// State
// ----------------------------------------------------------------

/// Channels state the caller entity owns: the open page,
/// the searches, the drafts, the sheet, and the in-flight
/// marks. Loaded data (followed rows, directory entries,
/// posts, people) stays with the caller and is passed per
/// frame in [`ChannelsProps`], so it can be rebuilt
/// without stale copies.
#[derive(Clone, Default)]
pub struct ChannelsState {
    /// The open page.
    pub page: ChannelsPage,
    /// Followed search text as typed.
    pub query: String,
    /// Directory search text as typed.
    pub directory_query: String,
    /// The picked directory category; `None` is All.
    pub directory_category: Option<String>,
    /// Followers search text as typed.
    pub followers_query: String,
    /// The channel the view, info, admin, followers and
    /// report pages stand on.
    pub open_id: Option<String>,
    /// The field the caller's text field is editing, for
    /// the accent edge.
    pub focused: Option<Field>,
    /// The create page's draft.
    pub create: CreateDraft,
    /// The admin edit form's draft.
    pub edit: EditDraft,
    /// The owner admin target field as typed.
    pub admin_target: String,
    /// The admin section's last refusal, in user words
    /// (an invalid target names itself here).
    pub admin_error: Option<String>,
    /// The report flow's draft.
    pub report: ReportDraft,
    /// The standing sheet, if any.
    pub sheet: Sheet,
    /// Channels with a follow in flight, at most one per
    /// channel: until the outcome lands the metadata still
    /// shows a guest, so a repeat from any follow surface
    /// would send a duplicate join request.
    pub follow_pending: Vec<String>,
    /// Scroll position of the virtualized followed list,
    /// kept across frames for `uniform_list`.
    pub followed_scroll: crate::r#virtual::ListScroll,
}

impl ChannelsState {
    /// Whether a follow for this channel is in flight.
    #[must_use]
    pub fn follow_pending(&self, id: &str) -> bool {
        self.follow_pending.iter().any(|pending| pending == id)
    }

    /// The follow outcome landed: the channel is followed
    /// and the in-flight mark clears.
    pub fn note_followed(&mut self, id: &str) {
        self.follow_pending.retain(|pending| pending != id);
    }

    /// The follow failed: the mark clears so the follow
    /// can be tried again; the failure itself is the
    /// caller's banner, never silence.
    pub fn note_follow_failed(&mut self, id: &str) {
        self.follow_pending.retain(|pending| pending != id);
    }

    /// The create landed: the page closes and clears like
    /// the live created event lands it, and the new
    /// channel opens.
    pub fn note_created(&mut self, id: String) {
        self.create = CreateDraft::default();
        self.open_id = Some(id);
        self.page = ChannelsPage::Channel;
        self.sheet = Sheet::None;
    }

    /// The create failed: the draft and its picture
    /// preview stay for a retry, the error says why in
    /// place.
    pub fn note_create_failed(&mut self, error: String) {
        self.create.pending = false;
        self.create.error = Some(error);
    }

    /// The report landed: the flow closes back to info
    /// and the draft clears. Only the caller calls this,
    /// once the backend truly accepted the report.
    pub fn note_report_sent(&mut self) {
        self.report = ReportDraft::default();
        self.page = ChannelsPage::Info;
    }

    /// The report failed: the reason and details stay, the
    /// error says why in place.
    pub fn note_report_failed(&mut self, error: String) {
        self.report.pending = false;
        self.report.error = Some(error);
    }

    /// Seeds the edit form from the open entry, the first
    /// time the admin surface shows it.
    pub fn seed_edit(&mut self, entry: &ChannelEntry) {
        self.edit.seed(entry);
    }

    /// Fold one tap into the state. Returns `true` when
    /// the action settled here (navigation, a chip, a
    /// parked sheet, a guard that ate the tap); `false`
    /// hands the action back to the caller, which owns
    /// the account, the sends and the OS. Three cases
    /// deserve care:
    ///
    /// * A follow settles its in-flight mark here and
    ///   still returns `false`: the caller sends it, then
    ///   clears the mark through `note_followed` or
    ///   `note_follow_failed`.
    /// * A create and a report submit mark themselves
    ///   pending the same way, so the button rests while
    ///   the outcome is outstanding.
    /// * Leaving the create page mid-flight keeps the
    ///   pending mark: only the outcome event clears it,
    ///   so reopening cannot submit a second create over
    ///   the first. The draft itself stays, a draft like
    ///   the name and description.
    pub fn apply(&mut self, action: ChannelsAction) -> bool {
        match action {
            ChannelsAction::OpenPage(page) => {
                self.page = page;
                self.sheet = Sheet::None;
                true
            }
            ChannelsAction::Back => match self.page.parent() {
                Some(parent) => {
                    self.page = parent;
                    self.sheet = Sheet::None;
                    if parent == ChannelsPage::Followed {
                        self.create.error = None;
                    }
                    true
                }
                None => false,
            },
            ChannelsAction::FocusField(field) => {
                self.focused = Some(field);
                true
            }
            ChannelsAction::ClearSearch(target) => {
                match target {
                    SearchTarget::Followed => self.query.clear(),
                    SearchTarget::Directory => self.directory_query.clear(),
                    SearchTarget::Followers => self.followers_query.clear(),
                }
                true
            }
            ChannelsAction::OpenChannel(id) => {
                self.open_id = Some(id);
                self.page = ChannelsPage::Channel;
                self.sheet = Sheet::None;
                true
            }
            ChannelsAction::OpenInfo(id) => {
                self.open_id = Some(id);
                self.page = ChannelsPage::Info;
                self.sheet = Sheet::None;
                true
            }
            ChannelsAction::SelectCategory(category) => {
                self.directory_category = category;
                true
            }
            ChannelsAction::Follow(id) => {
                if self.follow_pending(&id) {
                    // The guard ate the tap: one join
                    // request per channel in flight.
                    return true;
                }
                self.follow_pending.push(id);
                false
            }
            ChannelsAction::UnfollowRequest { id, name } => {
                self.sheet = Sheet::Confirm(Confirm::Unfollow { id, name });
                true
            }
            ChannelsAction::BlockRequest { id, name, blocked } => {
                self.sheet = Sheet::Confirm(if blocked {
                    Confirm::Unblock { id, name }
                } else {
                    Confirm::Block { id, name }
                });
                true
            }
            ChannelsAction::MuteRequest(id) => {
                self.sheet = Sheet::MuteOptions(id);
                true
            }
            ChannelsAction::RemovePictureRequest(name) => {
                self.sheet = Sheet::Confirm(Confirm::RemovePicture { name });
                true
            }
            ChannelsAction::DemoteRequest => self.park_admin_confirm(false),
            ChannelsAction::TransferRequest => self.park_admin_confirm(true),
            ChannelsAction::RowMenu(id) => {
                self.sheet = Sheet::RowMenu(id);
                true
            }
            ChannelsAction::ChannelMenu => {
                self.sheet = Sheet::ChannelMenu;
                true
            }
            ChannelsAction::PostMenu(id) => {
                self.sheet = Sheet::PostMenu(id);
                true
            }
            ChannelsAction::ReactionPicker(id) => {
                self.sheet = Sheet::ReactionPicker(id);
                true
            }
            ChannelsAction::CloseSheet => {
                self.sheet = Sheet::None;
                true
            }
            ChannelsAction::ConfirmAccept(_) => {
                self.sheet = Sheet::None;
                false
            }
            ChannelsAction::SetMuted { .. } => {
                self.sheet = Sheet::None;
                false
            }
            ChannelsAction::CreateSubmit => {
                if self.create.name.trim().is_empty() {
                    // The disabled action already rests
                    // here; the guard keeps a stray submit
                    // honest, in the catalog's words. The
                    // locale resolves at render, so the
                    // refusal parks as the key's English
                    // until the caller rewords it.
                    self.create.error = Some(s("channels.name_required", Locale::En).to_owned());
                    return true;
                }
                if self.create.pending {
                    return true;
                }
                self.create.pending = true;
                self.create.error = None;
                false
            }
            ChannelsAction::EditSave => {
                if self.edit.name.trim().is_empty() {
                    self.edit.error = Some(s("channels.name_required", Locale::En).to_owned());
                    return true;
                }
                if !self.edit.dirty() || self.edit.saving {
                    return true;
                }
                self.edit.saving = true;
                self.edit.error = None;
                false
            }
            ChannelsAction::ReportPickReason(reason) => {
                self.report.reason = Some(reason);
                self.report.error = None;
                true
            }
            ChannelsAction::ReportToggleBlock => {
                self.report.also_block = !self.report.also_block;
                true
            }
            ChannelsAction::ReportSubmit => {
                if !self.report.ready() {
                    return true;
                }
                self.report.pending = true;
                self.report.error = None;
                false
            }
            ChannelsAction::DeletePostRequest(post_id) => {
                self.sheet = Sheet::Confirm(Confirm::DeletePost { post_id });
                true
            }
            ChannelsAction::React { .. } => {
                self.sheet = Sheet::None;
                false
            }
            // Everything else runs in the caller: fetches,
            // sends, saves, clipboard, pickers, votes.
            ChannelsAction::RetryFollowed
            | ChannelsAction::RetryDirectory
            | ChannelsAction::LoadMoreDirectory
            | ChannelsAction::RetryPosts
            | ChannelsAction::LoadOlderPosts
            | ChannelsAction::RetryInfo
            | ChannelsAction::RetryFollowers
            | ChannelsAction::SetFollowerMuted(_)
            | ChannelsAction::ToggleFavorite
            | ChannelsAction::CopyInvite(_)
            | ChannelsAction::ShareChannel(_)
            | ChannelsAction::OpenMedia
            | ChannelsAction::PickCreatePhoto
            | ChannelsAction::PickCreateEmoji
            | ChannelsAction::ChangePicture
            | ChannelsAction::VotePoll { .. }
            | ChannelsAction::OpenPostMedia(_)
            | ChannelsAction::CopyPostText(_) => false,
        }
    }

    /// Validates the owner admin target and parks the
    /// demote or transfer confirmation naming it, or
    /// refuses in place with the catalog's line. The
    /// confirmation names the resolved address, the name
    /// the caller has for the target today.
    fn park_admin_confirm(&mut self, transfer: bool) -> bool {
        match admin_jid(&self.admin_target) {
            Some(user_id) => {
                self.admin_error = None;
                self.sheet = Sheet::Confirm(if transfer {
                    Confirm::Transfer { name: user_id.clone(), user_id }
                } else {
                    Confirm::Demote { name: user_id.clone(), user_id }
                });
            }
            None => {
                self.admin_error = Some(s("channels.target_invalid", Locale::En).to_owned());
            }
        }
        true
    }
}

// ----------------------------------------------------------------
// Props
// ----------------------------------------------------------------

/// Everything one frame of the channels surfaces paints.
/// Every list is the caller's; an empty list renders its
/// empty state, never invented channels or posts.
#[derive(Clone, Copy)]
pub struct ChannelsProps<'a> {
    /// Tokens for the active scheme.
    pub theme: Theme,
    /// Interface locale.
    pub locale: Locale,
    /// Caller-owned channels state.
    pub state: &'a ChannelsState,
    /// The account's own channels, followed, owned and
    /// admined alike, newest first.
    pub followed: &'a [ChannelEntry],
    /// Where the followed fetch stands.
    pub followed_load: &'a LoadState,
    /// Directory entries the caller fetched, in its order.
    pub directory: &'a [ChannelEntry],
    /// Where the directory fetch stands.
    pub directory_load: &'a LoadState,
    /// Directory categories in the caller's order; empty
    /// paints no chip strip.
    pub directory_categories: &'a [String],
    /// Whether more directory pages stand behind the
    /// load-more row.
    pub directory_has_more: bool,
    /// The open channel, resolved by the caller from
    /// [`ChannelsState::open_id`]; `None` on the channel
    /// pages paints the honest empty view.
    pub open_channel: Option<&'a ChannelEntry>,
    /// The open channel's posts, oldest first as the
    /// stream reads.
    pub posts: &'a [Post],
    /// Where the posts fetch stands.
    pub posts_load: &'a LoadState,
    /// Whether older posts stand behind the load row.
    pub posts_has_older: bool,
    /// The open channel's admins, when the info fetch
    /// answered; empty for roles not entitled to the list.
    pub admins: &'a [Person],
    /// Admin count from the info fetch, only answered for
    /// admins and owners; `None` paints no Admins row.
    pub admin_count: Option<u32>,
    /// The follower sample, names the server answered.
    pub followers: &'a [Person],
    /// Whether [`Self::followers`] is one bounded sample
    /// page rather than the whole list; the page labels
    /// it so while true.
    pub followers_is_sample: bool,
    /// Where the info and followers fetch stands.
    pub info_load: &'a LoadState,
    /// Media, links and docs count for the info row.
    pub media_count: usize,
    /// Live mode: follows, mutes and unfollows can send.
    /// In the offline demo the row menu keeps Channel info
    /// only, the egui menu's rule.
    pub live_mode: bool,
    /// Whether a channel report can truly be sent. While
    /// false the report page paints its honest notice and
    /// no submit (module note).
    pub report_available: bool,
    /// Content width the guest notice stacks off, padding
    /// excluded.
    pub width: f32,
}

impl<'a> ChannelsProps<'a> {
    /// One followed or directory entry behind an id, for
    /// the sheet menus.
    #[must_use]
    pub fn entry(&self, id: &str) -> Option<&'a ChannelEntry> {
        self.followed
            .iter()
            .find(|entry| entry.id == id)
            .or_else(|| self.directory.iter().find(|entry| entry.id == id))
            .or_else(|| self.open_channel.filter(|entry| entry.id == id))
    }

    /// One post behind an id, for the post sheet.
    #[must_use]
    pub fn post(&self, id: &str) -> Option<&'a Post> {
        self.posts.iter().find(|post| post.id == id)
    }

    /// The open channel's role; a channel whose metadata
    /// has not landed reads as guest, one-way until the
    /// role proves otherwise.
    #[must_use]
    pub fn open_role(&self) -> Role {
        self.open_channel.map_or(Role::Guest, |entry| entry.role)
    }
}

// ----------------------------------------------------------------
// Render helpers
// ----------------------------------------------------------------

/// A round icon control: hit target, hover wash, one
/// action, an a11y button node naming the action.
#[allow(clippy::too_many_arguments)]
fn icon_button<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    icon: Icon,
    label: String,
    color: Color,
    action: ChannelsAction,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Stateful<Div> {
    let node = a11y::button(label);
    let button = div()
        .id(id)
        .size(px(40.0))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.bg_search.gpui()))
        .child(icons::element(icon, icons::SIZE_MENU, color, false))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }));
    node.apply(button)
}

/// The outline plus circle in the panel header, the
/// reference panel's construction: a hairline ring, the
/// plus inside, opening the create page.
fn plus_circle<T: 'static>(
    theme: Theme,
    locale: Locale,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let label = s("channels.create", locale).to_owned();
    let node = a11y::button(label);
    let button = div()
        .id("channels-header-plus")
        .size(px(40.0))
        .flex_none()
        .rounded_full()
        .border_1()
        .border_color(colors.border.gpui())
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(icons::element(Icon::Plus, icons::SIZE_MENU, colors.text_primary, false))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ChannelsAction::OpenPage(ChannelsPage::Create), cx);
        }));
    node.apply(button)
}

/// A pill action button; disabled rests in the search
/// rung and answers no click, so a blocked submit looks
/// blocked. Primary is the accent fill, secondary the
/// accent label on the panel.
#[allow(clippy::too_many_arguments)]
fn pill_button<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    label: String,
    enabled: bool,
    primary: bool,
    action: ChannelsAction,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let node = a11y::button(label.clone()).with_disabled(!enabled);
    let button = div()
        .id(id)
        .min_h(px(40.0))
        .px(px(theme.spacing.s5))
        .py(px(theme.spacing.s2_5))
        .rounded(px(theme.radius.button_medium))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s2))
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .child(label);
    let button = if !enabled {
        button.bg(colors.bg_search.gpui()).text_color(colors.text_faint.gpui())
    } else if primary {
        button
            .bg(colors.accent.gpui())
            .text_color(colors.on_accent.gpui())
            .cursor_pointer()
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, action.clone(), cx);
            }))
    } else {
        button
            .text_color(colors.accent.gpui())
            .cursor_pointer()
            .hover(|style| style.bg(colors.bg_search.gpui()))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, action.clone(), cx);
            }))
    };
    node.apply(button)
}

/// The create channel door as a plain row, the native
/// construction: a plus disc in the avatar seat so the
/// label lines up with the channel names above it, no
/// outline pill and no chevron.
fn create_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let label = s("channels.create_action", locale).to_owned();
    let node = a11y::button(label.clone());
    let row = div()
        .id("channels-create-row")
        .min_h(px(ROW_MIN_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(
            div()
                .w(px(theme.layout.avatar_list))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .size(px(40.0))
                        .rounded_full()
                        .bg(colors.bg_tile.gpui())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icons::element(
                            Icon::Plus,
                            icons::SIZE_MENU,
                            colors.text_primary,
                            false,
                        )),
                ),
        )
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body))
                .text_color(colors.text_primary.gpui())
                .child(label),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ChannelsAction::OpenPage(ChannelsPage::Create), cx);
        }));
    node.apply(row)
}

/// Avatar through the shared facade: the caller's photo
/// when fetched, else the native default form for the kind
/// (the channel glyph in the neutral pair for a channel,
/// one initial letter in the tint pair for a person, the
/// silhouette for a bare number). Never a fake photo, and
/// the mark is decorative to assistive tech (the row names
/// the identity).
fn avatar(
    theme: Theme,
    name: &str,
    kind: crate::avatar::AvatarKind,
    photo: Option<&ImageSource>,
    size: f32,
) -> AnyElement {
    crate::avatar::element(theme, name, kind, photo, size)
}

/// The verified badge beside a channel name, the accent
/// check disc the native rows carry.
fn verified_badge(theme: Theme) -> AnyElement {
    icons::element(Icon::Verified, icons::SIZE_ROW, theme.colors.accent, true)
}

/// A channel name with its verified badge, truncating as
/// one line.
fn name_line(theme: Theme, entry: &ChannelEntry, size: f32, weight: FontWeight) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(theme.spacing.s1_5))
        .child(
            div()
                .overflow_hidden()
                .truncate()
                .text_size(px(size))
                .font_weight(weight)
                .text_color(theme.colors.text_primary.gpui())
                .child(entry.name.clone()),
        )
        .when(entry.verified, |line| line.child(verified_badge(theme)))
}

/// A search pill: glyph, query or placeholder, clear
/// control while a query stands. Editing is the caller's
/// text field; the pill asks for focus.
#[allow(clippy::too_many_arguments)]
fn search_field<T: 'static>(
    theme: Theme,
    locale: Locale,
    id: &'static str,
    query: &str,
    placeholder: &str,
    field: Field,
    target: SearchTarget,
    focused: Option<Field>,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let empty = query.is_empty();
    let node = a11y::search_input(placeholder.to_owned(), query.to_owned(), placeholder.to_owned());
    let mut row = div()
        .id(id)
        .mx(px(theme.spacing.s4))
        .h(px(theme.layout.search_pill))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .rounded(px(theme.radius.small))
        .bg(colors.bg_search.gpui())
        .border_1()
        .border_color(if focused == Some(field) { colors.accent } else { colors.bg_search }.gpui())
        .cursor_pointer()
        .child(icons::element(Icon::Search, icons::SIZE_MENU, colors.text_secondary, false))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body2))
                .text_color(if empty { colors.text_secondary } else { colors.text_primary }.gpui())
                .child(if empty { placeholder.to_owned() } else { query.to_owned() }),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ChannelsAction::FocusField(field), cx);
        }));
    if !empty {
        let clear_node = a11y::button(s("search.clear", locale).to_owned());
        let clear = div()
            .id((id, 1usize))
            .size(px(40.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|style| style.bg(colors.bg_tile.gpui()))
            .child(icons::element(Icon::X, icons::SIZE_ROW, colors.text_secondary, false))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, ChannelsAction::ClearSearch(target), cx);
            }));
        row = row.child(clear_node.apply(clear));
    }
    node.apply(row)
}

/// One labelled form field. The value paints as the
/// caller holds it; a tap asks for focus and the caller's
/// text field edits. Focused fields wear the accent edge.
#[allow(clippy::too_many_arguments)]
fn form_field<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    label: String,
    value: &str,
    placeholder: String,
    field: Field,
    focused: Option<Field>,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    let colors = theme.colors;
    let empty = value.is_empty();
    let node = a11y::text_input(label.clone(), value.to_owned(), placeholder.clone());
    let box_ = div()
        .id(id)
        .min_h(px(theme.layout.search_pill))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2_5))
        .flex()
        .items_center()
        .rounded(px(theme.radius.small))
        .bg(colors.bg_search.gpui())
        .border_1()
        .border_color(if focused == Some(field) { colors.accent } else { colors.border }.gpui())
        .cursor_pointer()
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body2))
                .text_color(if empty { colors.text_secondary } else { colors.text_primary }.gpui())
                .child(if empty { placeholder } else { value.to_owned() }),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ChannelsAction::FocusField(field), cx);
        }));
    div()
        .px(px(theme.spacing.s4))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s1_5))
        .child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(label),
        )
        .child(node.apply(box_))
}

/// The switch itself, shared by every toggle row.
fn switch(theme: Theme, on: bool) -> Div {
    let colors = theme.colors;
    div()
        .w(px(40.0))
        .h(px(24.0))
        .flex_none()
        .relative()
        .rounded_full()
        .bg(if on { colors.accent } else { colors.bg_search }.gpui())
        .child(
            div()
                .absolute()
                .top(px(2.0))
                .left(px(if on { 18.0 } else { 2.0 }))
                .size(px(20.0))
                .rounded_full()
                .bg(colors.popup.gpui())
                .border_1()
                .border_color(colors.hairline.gpui()),
        )
}

/// A toggle row: optional glyph seat, label and caption
/// left, switch right, whole row tappable, switch state
/// announced.
#[allow(clippy::too_many_arguments)]
fn toggle_row<T: 'static>(
    theme: Theme,
    id: &'static str,
    icon: Option<Icon>,
    label: String,
    caption: Option<String>,
    on: bool,
    action: ChannelsAction,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let node = a11y::switch(label.clone(), on);
    let row = div()
        .id(id)
        .min_h(px(ROW_MIN_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .when_some(icon, |row, icon| {
            row.child(icons::element(
                icon,
                icons::SIZE_MENU,
                if on { colors.text_faint } else { colors.text_secondary },
                false,
            ))
        })
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.half))
                .child(
                    div()
                        .text_size(px(theme.type_scale.body))
                        .text_color(colors.text_primary.gpui())
                        .child(label),
                )
                .when_some(caption, |col, caption| {
                    col.child(
                        div()
                            .text_size(px(theme.type_scale.caption))
                            .text_color(colors.text_secondary.gpui())
                            .child(caption),
                    )
                }),
        )
        .child(switch(theme, on))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }));
    node.apply(row)
}

/// A radio row: label left, the standing choice checked
/// at the right, the native picker anatomy.
#[allow(clippy::too_many_arguments)]
fn radio_row<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    label: String,
    selected: bool,
    position: usize,
    size: usize,
    action: ChannelsAction,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let node = a11y::radio(label.clone(), selected, position, size);
    let ring = div()
        .size(px(20.0))
        .flex_none()
        .rounded_full()
        .border_1()
        .border_color(if selected { colors.accent } else { colors.text_faint }.gpui())
        .flex()
        .items_center()
        .justify_center()
        .when(selected, |ring| {
            ring.child(div().size(px(10.0)).rounded_full().bg(colors.accent.gpui()))
        });
    let row = div()
        .id(id)
        .min_h(px(ROW_MIN_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(
            div()
                .flex_1()
                .text_size(px(theme.type_scale.body))
                .text_color(colors.text_primary.gpui())
                .child(label),
        )
        .child(ring)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }));
    node.apply(row)
}

/// A navigation row: glyph seat, title and subtitle, the
/// chevron at the right edge. Danger rows paint in the
/// danger voice, the info page's bottom group.
#[allow(clippy::too_many_arguments)]
fn nav_row<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    icon: Icon,
    title: String,
    subtitle: Option<String>,
    danger: bool,
    action: ChannelsAction,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Stateful<Div> {
    nav_row_seated(theme, id, icon, title, subtitle, danger, false, action, cx, on_action)
}

/// [`nav_row`] with the glyph centred in the avatar seat:
/// the Find channels door stands under the followed rows,
/// so its glyph takes the avatar's centre and its label
/// lines up with the channel names and the create row
/// below it, the same seat the create row's plus disc
/// already keeps. Without the seat the glyph sat at the
/// row inset, left of every avatar above it.
#[allow(clippy::too_many_arguments)]
fn nav_row_seated<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    icon: Icon,
    title: String,
    subtitle: Option<String>,
    danger: bool,
    avatar_seat: bool,
    action: ChannelsAction,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let ink = if danger { colors.danger } else { colors.text_primary };
    let node = a11y::button(title.clone());
    let row = div()
        .id(id)
        .min_h(px(ROW_MIN_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2_5))
        .flex()
        .items_center()
        .gap(px(if avatar_seat { theme.spacing.s3 } else { theme.spacing.s4 }))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(if avatar_seat {
            div()
                .w(px(theme.layout.avatar_list))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element(
                    icon,
                    icons::SIZE_MENU,
                    if danger { colors.danger } else { colors.text_secondary },
                    false,
                ))
                .into_any_element()
        } else {
            icons::element(
                icon,
                icons::SIZE_MENU,
                if danger { colors.danger } else { colors.text_secondary },
                false,
            )
        })
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.half))
                .child(
                    div()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body))
                        .text_color(ink.gpui())
                        .child(title),
                )
                .when_some(subtitle, |col, subtitle| {
                    col.child(
                        div()
                            .overflow_hidden()
                            .truncate()
                            .text_size(px(theme.type_scale.caption))
                            .text_color(colors.text_secondary.gpui())
                            .child(subtitle),
                    )
                }),
        )
        .child(icons::element(Icon::ChevronRight, icons::SIZE_ROW, colors.text_faint, false))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }));
    node.apply(row)
}

/// A section label over a group of rows.
fn section_label(theme: Theme, label: String) -> Div {
    div()
        .px(px(theme.spacing.s4))
        .pt(px(theme.spacing.s5))
        .pb(px(theme.spacing.s2))
        .text_size(px(theme.type_scale.caption))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.text_secondary.gpui())
        .child(label)
}

/// A hairline between sections, inset like the rows.
fn divider(theme: Theme) -> Div {
    div()
        .mx(px(theme.spacing.s4))
        .my(px(theme.spacing.s2))
        .h(px(1.0))
        .bg(theme.colors.border.gpui())
}

/// Prose at the row inset: captions and explanations in
/// the secondary voice.
fn prose(theme: Theme, text: String) -> Div {
    div()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s1))
        .text_size(px(theme.type_scale.body2))
        .line_height(px(theme.type_scale.leading_body2))
        .text_color(theme.colors.text_secondary.gpui())
        .child(text)
}

/// The native empty state: glyph disc, centred title over
/// its caption, nothing else.
fn empty_state(theme: Theme, icon: Icon, title: String, body: String) -> Div {
    let colors = theme.colors;
    div()
        .flex_1()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s2))
        .px(px(theme.spacing.s6))
        .py(px(theme.spacing.s6))
        .child(
            div()
                .size(px(64.0))
                .rounded_full()
                .bg(colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element(icon, icons::SIZE_DISPLAY, colors.text_secondary, false)),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.heading))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary.gpui())
                .child(title),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .text_color(colors.text_secondary.gpui())
                .child(body),
        )
}

/// Loading rows: neutral blocks at row geometry, so a
/// fetch in flight never reads as an empty list and
/// layout does not shift when the answer lands.
fn loading_rows(theme: Theme, count: usize) -> Div {
    let colors = theme.colors;
    let rows: Vec<Div> = (0..count)
        .map(|_| {
            div()
                .h(px(ENTRY_ROW_H))
                .px(px(theme.spacing.s4))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(
                    div()
                        .size(px(theme.layout.avatar_list))
                        .flex_none()
                        .rounded_full()
                        .bg(colors.bg_tile.gpui()),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(theme.spacing.s2))
                        .child(
                            div()
                                .h(px(12.0))
                                .w(px(160.0))
                                .rounded(px(theme.radius.tiny))
                                .bg(colors.bg_tile.gpui()),
                        )
                        .child(
                            div()
                                .h(px(10.0))
                                .w(px(96.0))
                                .rounded(px(theme.radius.tiny))
                                .bg(colors.bg_tile.gpui()),
                        ),
                )
        })
        .collect();
    div().flex().flex_col().py(px(theme.spacing.s2)).children(rows)
}

/// A failed fetch in place: the honest line and its
/// retry, instead of stranding the view until a reopen.
fn failed_state<T: 'static>(
    theme: Theme,
    locale: Locale,
    title: String,
    retry: ChannelsAction,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .child(empty_state(theme, Icon::Info, title, s("channels.load_failed", locale).to_owned()))
        .child(div().flex().justify_center().pb(px(theme.spacing.s6)).child(pill_button(
            theme,
            "channels-retry",
            s("notice.retry", locale).to_owned(),
            true,
            true,
            retry,
            cx,
            on_action,
        )))
}

/// The partial-failure line under standing content: the
/// rows stay, the retry rides below them.
fn partial_failed_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    retry: ChannelsAction,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    div()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s3))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .child(
            div()
                .flex_1()
                .text_size(px(theme.type_scale.body2))
                .text_color(theme.colors.text_secondary.gpui())
                .child(s("channels.load_failed", locale).to_owned()),
        )
        .child(pill_button(
            theme,
            "channels-partial-retry",
            s("notice.retry", locale).to_owned(),
            true,
            false,
            retry,
            cx,
            on_action,
        ))
}

/// Error line under a form, danger ink, only while
/// blocked for a reason worth saying before the tap.
fn error_line(theme: Theme, error: Option<String>) -> Div {
    match error {
        Some(error) => div()
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s2))
            .text_size(px(theme.type_scale.body2))
            .text_color(theme.colors.danger.gpui())
            .child(error),
        None => div(),
    }
}

/// The unread badge on a followed row; muted channels
/// keep the quiet rung, the chat row's treatment.
fn unread_badge(theme: Theme, count: u32, muted: bool) -> Div {
    let colors = theme.colors;
    div()
        .min_w(px(20.0))
        .h(px(20.0))
        .px(px(theme.spacing.s1_5))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(if muted { colors.bg_search } else { colors.badge_bg }.gpui())
        .text_size(px(theme.type_scale.caption))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if muted { colors.text_secondary } else { colors.badge_text }.gpui())
        .child(if count > 99 { "99+".to_owned() } else { count.to_string() })
}

/// The a11y label one followed row announces: name,
/// followers, unread and mute in words, position carried
/// by the list item node itself.
#[must_use]
pub fn channel_row_label(entry: &ChannelEntry, locale: Locale) -> String {
    let mut label = format!("{}, {}", entry.name, followers_text(entry.followers, locale));
    if entry.unread > 0 {
        label.push_str(&format!(", {} unread", entry.unread));
    }
    if entry.muted {
        label.push_str(", muted");
    }
    label
}

// ----------------------------------------------------------------
// Header and render
// ----------------------------------------------------------------

/// Page header: back arrow left of the title on drilled
/// pages, bare title plus the outline plus circle at the
/// panel, the native constructions. The channel view
/// carries its own identity header instead.
fn header<T: 'static>(
    props: &ChannelsProps<'_>,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    let theme = props.theme;
    let locale = props.locale;
    let page = props.state.page;
    let title = s(page.title_key(), locale).to_owned();
    div()
        .h(px(theme.layout.header))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .when(page.parent().is_some(), |bar| {
            bar.child(icon_button(
                theme,
                "channels-back",
                Icon::ArrowBack,
                s("common.back", locale).to_owned(),
                theme.colors.text_primary,
                ChannelsAction::Back,
                cx,
                on_action,
            ))
        })
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.heading))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.colors.text_primary.gpui())
                .child(title),
        )
        .when(page == ChannelsPage::Followed, |bar| {
            bar.child(plus_circle(theme, locale, cx, on_action))
        })
}

/// Render the open channels page: header, then the page
/// body in one scroll. The caller places the panel as the
/// left column or, in single-pane mode, full width; this
/// module never positions itself. The channel view paints
/// its identity header in place of the page header and
/// pins the follower bar or composer door at its foot.
pub fn render<T: 'static>(
    props: &ChannelsProps<'_>,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    let theme = props.theme;
    if props.state.page == ChannelsPage::Channel {
        return channel_view(props, cx, on_action);
    }
    let body: AnyElement = match props.state.page {
        ChannelsPage::Followed => followed_body(props, cx, on_action).into_any_element(),
        ChannelsPage::Directory => directory_body(props, cx, on_action).into_any_element(),
        ChannelsPage::Create => create_body(props, cx, on_action).into_any_element(),
        ChannelsPage::Channel => unreachable!("channel view returns above"),
        ChannelsPage::Info => info_body(props, cx, on_action).into_any_element(),
        ChannelsPage::AdminSettings => admin_settings_body(props, cx, on_action).into_any_element(),
        ChannelsPage::Followers => followers_body(props, cx, on_action).into_any_element(),
        ChannelsPage::Report => report_body(props, cx, on_action).into_any_element(),
    };
    // Past the virtualization line the followed body owns
    // its scroller (the uniform row list), so the panel
    // scroller would only nest; below it every page keeps
    // the standing whole-body scroll.
    let virtualized = props.state.page == ChannelsPage::Followed
        && crate::r#virtual::virtualizes(filter_followed(props.followed, &props.state.query).len());
    let panel = div()
        .w(px(WIDTH))
        .h_full()
        .flex()
        .flex_col()
        .bg(theme.colors.bg_panel.gpui())
        .text_color(theme.colors.text_primary.gpui())
        .child(header(props, cx, on_action));
    if virtualized {
        panel.child(body)
    } else {
        panel.child(
            div()
                .id("channels-scroll")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .pb(px(theme.spacing.s6))
                .child(body),
        )
    }
}

// ----------------------------------------------------------------
// Followed panel
// ----------------------------------------------------------------

/// One followed row: avatar, name with its verified
/// badge, the last update preview, and the trailing time
/// over the unread badge and mute bell, the shared chat
/// row's anatomy. The row click opens the channel; the
/// trailing menu control opens its context menu, the
/// pointer twin of the egui right-click menu.
#[allow(clippy::too_many_arguments)]
fn followed_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    open_id: Option<&str>,
    entry: &ChannelEntry,
    position: usize,
    total: usize,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let selected = open_id == Some(entry.id.as_str());
    let node = a11y::list_item(channel_row_label(entry, locale), selected, position, total);
    let open_id = entry.id.clone();
    let menu_id = entry.id.clone();
    let row = div()
        .id(("channels-followed-row", position))
        .h(px(ROW_H))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .when(selected, |row| row.bg(colors.bg_search.gpui()))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(avatar(
            theme,
            &entry.name,
            crate::avatar::AvatarKind::Channel,
            entry.photo.as_ref(),
            theme.layout.avatar_list,
        ))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.half))
                .child(name_line(theme, entry, theme.type_scale.body, FontWeight::MEDIUM))
                .child(
                    div()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body2))
                        .text_color(colors.text_secondary.gpui())
                        .child(if entry.last_post.is_empty() {
                            followers_text(entry.followers, locale)
                        } else {
                            entry.last_post.clone()
                        }),
                ),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(theme.spacing.s1_5))
                .child(
                    div()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(
                            if entry.unread > 0 && !entry.muted {
                                colors.accent
                            } else {
                                colors.text_faint
                            }
                            .gpui(),
                        )
                        .child(entry.last_time_label.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(theme.spacing.s1_5))
                        .when(entry.muted, |line| {
                            line.child(icons::element(
                                Icon::BellOff,
                                icons::SIZE_BADGE,
                                colors.text_faint,
                                false,
                            ))
                        })
                        .when(entry.unread > 0, |line| {
                            line.child(unread_badge(theme, entry.unread, entry.muted))
                        }),
                ),
        )
        .child(icon_button(
            theme,
            ("channels-row-menu", position),
            Icon::MoreVert,
            s("conversation.more_options", locale).to_owned(),
            colors.text_secondary,
            ChannelsAction::RowMenu(menu_id),
            cx,
            on_action,
        ))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ChannelsAction::OpenChannel(open_id.clone()), cx);
        }));
    node.apply(row)
}

/// The Channels panel body: the search pill directly
/// below the header, the account's own rows filtered by
/// title, then the Find channels door and, while no
/// search stands, the plain create row. An account
/// with no channels gets the composed empty state; a
/// search matching none of its own says so plainly and
/// the answer is never a directory suggestion in its
/// place (the egui empty rule).
fn followed_body<T: 'static>(
    props: &ChannelsProps<'_>,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    let theme = props.theme;
    let locale = props.locale;
    let state = props.state;
    let mut body = div().flex().flex_col().child(search_field(
        theme,
        locale,
        "channels-followed-search",
        &state.query,
        s("channels.search_hint", locale),
        Field::FollowedSearch,
        SearchTarget::Followed,
        state.focused,
        cx,
        on_action,
    ));
    match props.followed_load {
        LoadState::Loading if props.followed.is_empty() => {
            return body.child(loading_rows(theme, 6));
        }
        LoadState::Failed(_) if props.followed.is_empty() => {
            return body.child(failed_state(
                theme,
                locale,
                s("nav.channels", locale).to_owned(),
                ChannelsAction::RetryFollowed,
                cx,
                on_action,
            ));
        }
        _ => {}
    }
    let rows = filter_followed(props.followed, &state.query);
    let query_empty = state.query.trim().is_empty();
    if rows.is_empty() {
        body = if query_empty {
            body.child(empty_state(
                theme,
                Icon::Channel,
                s("channels.empty_title", locale).to_owned(),
                s("channels.empty_caption", locale).to_owned(),
            ))
        } else {
            body.child(empty_state(
                theme,
                Icon::Search,
                s("search.no_results", locale).to_owned(),
                s("channels.empty_caption", locale).to_owned(),
            ))
        };
    } else if crate::r#virtual::virtualizes(rows.len()) {
        // The chat list pattern: rows snapshot owned into
        // the processor, only the visible window builds,
        // the search pill, section label and the doors
        // below stand pinned while rows scroll between
        // them. Row paint, ids and a11y positions are the
        // standing row's.
        let total = rows.len();
        let snapshot: Rc<[ChannelEntry]> =
            rows.iter().map(|entry| (*entry).clone()).collect::<Vec<_>>().into();
        let open_id = state.open_id.clone();
        body = div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .child(search_field(
                theme,
                locale,
                "channels-followed-search",
                &state.query,
                s("channels.search_hint", locale),
                Field::FollowedSearch,
                SearchTarget::Followed,
                state.focused,
                cx,
                on_action,
            ))
            .child(section_label(theme, s("channels.you_follow", locale).to_owned()))
            .child(
                div().flex_1().min_h(px(0.0)).child(
                    uniform_list(
                        "channels-followed-rows",
                        total,
                        cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                            range
                                .map(|index| {
                                    followed_row(
                                        theme,
                                        locale,
                                        open_id.as_deref(),
                                        &snapshot[index],
                                        index + 1,
                                        total,
                                        cx,
                                        on_action,
                                    )
                                })
                                .collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(state.followed_scroll.handle())
                    .size_full(),
                ),
            );
    } else {
        let total = rows.len();
        let painted: Vec<AnyElement> = rows
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                followed_row(
                    theme,
                    locale,
                    state.open_id.as_deref(),
                    entry,
                    index + 1,
                    total,
                    cx,
                    on_action,
                )
                .into_any_element()
            })
            .collect();
        body = body
            .child(section_label(theme, s("channels.you_follow", locale).to_owned()))
            .children(painted);
    }
    if matches!(props.followed_load, LoadState::PartialFailed(_)) {
        body = body.child(partial_failed_row(
            theme,
            locale,
            ChannelsAction::RetryFollowed,
            cx,
            on_action,
        ));
    }
    body = body.child(divider(theme)).child(nav_row_seated(
        theme,
        "channels-find-door",
        Icon::Search,
        s("channels.find", locale).to_owned(),
        Some(s("channels.find_caption", locale).to_owned()),
        false,
        true,
        ChannelsAction::OpenPage(ChannelsPage::Directory),
        cx,
        on_action,
    ));
    if query_empty {
        body = body.child(create_row(theme, locale, cx, on_action));
    }
    body
}

// ----------------------------------------------------------------
// Directory
// ----------------------------------------------------------------

/// One directory row: avatar, name with its verified
/// badge, the follower line over the description, and
/// the Follow pill at the right edge. A channel already
/// followed rests in the Following voice and opens
/// instead; a follow in flight rests disabled, so the
/// duplicate join cannot send.
#[allow(clippy::too_many_arguments)]
fn directory_row<T: 'static>(
    props: &ChannelsProps<'_>,
    entry: &ChannelEntry,
    position: usize,
    total: usize,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let following = entry.role != Role::Guest;
    let pending = props.state.follow_pending(&entry.id);
    let node = a11y::list_item(channel_row_label(entry, locale), following, position, total);
    let open_id = entry.id.clone();
    let follow_id = entry.id.clone();
    let subtitle = if entry.description.trim().is_empty() {
        followers_text(entry.followers, locale)
    } else {
        format!("{} \u{00b7} {}", followers_text(entry.followers, locale), entry.description.trim())
    };
    let pill = if following {
        pill_button(
            theme,
            ("channels-directory-following", position),
            s("channels.following", locale).to_owned(),
            true,
            false,
            ChannelsAction::OpenChannel(follow_id),
            cx,
            on_action,
        )
    } else {
        pill_button(
            theme,
            ("channels-directory-follow", position),
            s("channels.follow", locale).to_owned(),
            !pending,
            true,
            ChannelsAction::Follow(follow_id),
            cx,
            on_action,
        )
    };
    let row = div()
        .id(("channels-directory-row", position))
        .min_h(px(ENTRY_ROW_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(avatar(
            theme,
            &entry.name,
            crate::avatar::AvatarKind::Channel,
            entry.photo.as_ref(),
            theme.layout.avatar_list,
        ))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.half))
                .child(name_line(theme, entry, theme.type_scale.body, FontWeight::MEDIUM))
                .child(
                    div()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body2))
                        .text_color(colors.text_secondary.gpui())
                        .child(subtitle),
                ),
        )
        .child(pill)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ChannelsAction::OpenChannel(open_id.clone()), cx);
        }));
    node.apply(row)
}

/// One directory category chip: selected rests in the
/// active chip fill with the accent label, the shared
/// chip shape. `None` is the All chip.
#[allow(clippy::too_many_arguments)]
fn category_chip<T: 'static>(
    theme: Theme,
    label: String,
    category: Option<String>,
    selected: bool,
    position: usize,
    total: usize,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let node = a11y::tab(label.clone(), selected, position, total);
    let chip = div()
        .id(("channels-category", position))
        .min_h(px(32.0))
        .px(px(theme.spacing.s3))
        .py(px(theme.spacing.s1_5))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(if selected { colors.chip_active } else { colors.bg_search }.gpui())
        .text_color(if selected { colors.accent } else { colors.text_secondary }.gpui())
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .child(label)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ChannelsAction::SelectCategory(category.clone()), cx);
        }));
    node.apply(chip)
}

/// The Find channels body: search pill, the category
/// chip strip while the caller groups by category, then
/// the directory rows. No directory answer is invented:
/// an empty fetch is the empty state, a failed one says
/// so with its retry, and the load-more row stands only
/// while the caller has more. While no directory fetch
/// exists in the backend contract the body is the honest
/// notice alone, with no search pill over nothing and no
/// retry that could only pretend to ask again, the same
/// shape the report page paints while no channel report
/// can be sent.
fn directory_body<T: 'static>(
    props: &ChannelsProps<'_>,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    let theme = props.theme;
    let locale = props.locale;
    let state = props.state;
    let rows = filter_directory(
        props.directory,
        &state.directory_query,
        state.directory_category.as_deref(),
    );
    let searching = !state.directory_query.trim().is_empty() || state.directory_category.is_some();
    let surface =
        directory_body_state(props.directory_load, props.directory.len(), rows.len(), searching);
    if surface == DirectoryBody::Unavailable {
        let colors = theme.colors;
        return div()
            .flex()
            .flex_col()
            .child(
                div()
                    .mx(px(theme.spacing.s4))
                    .my(px(theme.spacing.s3))
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s3))
                    .rounded(px(theme.radius.panel))
                    .bg(colors.notice_system.gpui())
                    .text_size(px(theme.type_scale.body2))
                    .line_height(px(theme.type_scale.leading_body2))
                    .text_color(colors.notice_system_text.gpui())
                    .child(s("channels.find_unavailable", locale).to_owned()),
            )
            .child(div().flex().justify_center().pt(px(theme.spacing.s3)).child(pill_button(
                theme,
                "channels-directory-close",
                s("common.close", locale).to_owned(),
                true,
                false,
                ChannelsAction::Back,
                cx,
                on_action,
            )));
    }
    let mut body = div().flex().flex_col().child(search_field(
        theme,
        locale,
        "channels-directory-search",
        &state.directory_query,
        s("channels.search_hint", locale),
        Field::DirectorySearch,
        SearchTarget::Directory,
        state.focused,
        cx,
        on_action,
    ));
    if !props.directory_categories.is_empty() {
        let total = props.directory_categories.len() + 1;
        let mut chips: Vec<AnyElement> = vec![category_chip(
            theme,
            s("chats.filter_all", locale).to_owned(),
            None,
            state.directory_category.is_none(),
            1,
            total,
            cx,
            on_action,
        )
        .into_any_element()];
        for (index, category) in props.directory_categories.iter().enumerate() {
            chips.push(
                category_chip(
                    theme,
                    category.clone(),
                    Some(category.clone()),
                    state.directory_category.as_deref() == Some(category.as_str()),
                    index + 2,
                    total,
                    cx,
                    on_action,
                )
                .into_any_element(),
            );
        }
        body = body.child(
            div()
                .px(px(theme.spacing.s4))
                .pt(px(theme.spacing.s3))
                .flex()
                .gap(px(theme.spacing.s2))
                .children(chips),
        );
    }
    match surface {
        DirectoryBody::Loading => {
            return body.child(loading_rows(theme, 6));
        }
        DirectoryBody::Failed => {
            return body.child(failed_state(
                theme,
                locale,
                s("channels.find", locale).to_owned(),
                ChannelsAction::RetryDirectory,
                cx,
                on_action,
            ));
        }
        // Unavailable returned above; Empty and Rows paint
        // below.
        DirectoryBody::Unavailable | DirectoryBody::Empty { .. } | DirectoryBody::Rows => {}
    }
    if rows.is_empty() {
        body = body.child(empty_state(
            theme,
            Icon::Channel,
            if searching {
                s("search.no_results", locale).to_owned()
            } else {
                s("channels.find_empty", locale).to_owned()
            },
            s("channels.find_empty_caption", locale).to_owned(),
        ));
    } else {
        let total = rows.len();
        let painted: Vec<AnyElement> = rows
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                directory_row(props, entry, index + 1, total, cx, on_action).into_any_element()
            })
            .collect();
        body = body.children(painted);
    }
    if matches!(props.directory_load, LoadState::PartialFailed(_)) {
        body = body.child(partial_failed_row(
            theme,
            locale,
            ChannelsAction::RetryDirectory,
            cx,
            on_action,
        ));
    } else if props.directory_has_more {
        body =
            body.child(div().flex().justify_center().pt(px(theme.spacing.s4)).child(pill_button(
                theme,
                "channels-directory-more",
                s("channels.find_caption", locale).to_owned(),
                true,
                false,
                ChannelsAction::LoadMoreDirectory,
                cx,
                on_action,
            )));
    }
    body
}

// ----------------------------------------------------------------
// Create
// ----------------------------------------------------------------

/// The create page's photo disc: the picked picture
/// previewed, or the camera glyph with its plus badge.
/// The whole disc is the picker.
fn create_photo_disc<T: 'static>(
    props: &ChannelsProps<'_>,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let draft = &props.state.create;
    let node = a11y::button(s("channels.add_photo", props.locale).to_owned());
    let disc = div()
        .id("channels-create-photo")
        .size(px(CREATE_PHOTO_DISC))
        .flex_none()
        .rounded_full()
        .bg(colors.bg_tile.gpui())
        .flex()
        .items_center()
        .justify_center()
        .relative()
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_tile_alt.gpui()))
        .child(match &draft.photo {
            Some(source) => avatar(
                theme,
                &draft.name,
                crate::avatar::AvatarKind::Channel,
                Some(source),
                CREATE_PHOTO_DISC,
            ),
            None => div()
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element(
                    Icon::PhotoCamera,
                    icons::SIZE_DISPLAY,
                    colors.text_secondary,
                    false,
                ))
                .into_any_element(),
        })
        .when(draft.photo.is_none(), |disc| {
            disc.child(div().absolute().top(px(14.0)).right(px(14.0)).child(icons::element(
                Icon::Plus,
                icons::SIZE_ROW,
                colors.text_secondary,
                false,
            )))
        })
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ChannelsAction::PickCreatePhoto, cx);
        }));
    node.apply(disc)
}

/// The create page: the photo disc centred, the name
/// field over its underline with the emoji button at its
/// right end, the description box with its label inside,
/// the failure in place, and the create action pinned to
/// the foot, live once a name stands and no create is in
/// flight. The page replaces the list wholesale while it
/// is open, the native construction.
fn create_body<T: 'static>(
    props: &ChannelsProps<'_>,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let state = props.state;
    let draft = &state.create;
    let name_empty = draft.name.trim().is_empty();
    let name_node = a11y::text_input(
        s("channels.name_placeholder", locale),
        draft.name.clone(),
        s("channels.name_placeholder", locale),
    );
    let name_field = div()
        .id("channels-create-name")
        .flex_1()
        .min_h(px(theme.layout.search_pill))
        .flex()
        .items_center()
        .cursor_pointer()
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body))
                .text_color(
                    if name_empty { colors.text_secondary } else { colors.text_primary }.gpui(),
                )
                .child(if name_empty {
                    s("channels.name_placeholder", locale).to_owned()
                } else {
                    draft.name.clone()
                }),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ChannelsAction::FocusField(Field::CreateName), cx);
        }));
    let desc_empty = draft.description.trim().is_empty();
    let desc_node = a11y::multiline_input(
        s("channels.desc_label", locale),
        draft.description.clone(),
        s("channels.desc_hint", locale),
    );
    let desc_field = div()
        .id("channels-create-description")
        .min_h(px(96.0))
        .flex()
        .cursor_pointer()
        .child(
            div()
                .flex_1()
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .text_color(
                    if desc_empty { colors.text_secondary } else { colors.text_primary }.gpui(),
                )
                .child(if desc_empty {
                    s("channels.desc_hint", locale).to_owned()
                } else {
                    draft.description.clone()
                }),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ChannelsAction::FocusField(Field::CreateDescription), cx);
        }));
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .pt(px(theme.spacing.s6))
                .flex()
                .justify_center()
                .child(create_photo_disc(props, cx, on_action)),
        )
        .child(
            div()
                .mx(px(theme.spacing.s4))
                .pt(px(theme.spacing.s6))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(theme.spacing.s2))
                        .child(name_node.apply(name_field))
                        .child(icon_button(
                            theme,
                            "channels-create-emoji",
                            Icon::Smile,
                            s("emoji.tab", locale).to_owned(),
                            colors.text_secondary,
                            ChannelsAction::PickCreateEmoji,
                            cx,
                            on_action,
                        )),
                )
                .child(
                    div().h(px(1.5)).bg(if state.focused == Some(Field::CreateName) {
                        colors.accent
                    } else {
                        colors.border
                    }
                    .gpui()),
                ),
        )
        .child(
            div()
                .mx(px(theme.spacing.s4))
                .mt(px(theme.spacing.s4))
                .px(px(theme.spacing.s3))
                .py(px(theme.spacing.s2_5))
                .flex()
                .flex_col()
                .gap(px(theme.spacing.s1))
                .rounded(px(theme.radius.small))
                .bg(colors.bg_search.gpui())
                .border_1()
                .border_color(
                    if state.focused == Some(Field::CreateDescription) {
                        colors.accent
                    } else {
                        colors.bg_search
                    }
                    .gpui(),
                )
                .child(
                    div()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_secondary.gpui())
                        .child(s("channels.desc_label", locale).to_owned()),
                )
                .child(desc_node.apply(desc_field)),
        )
        .child(error_line(theme, draft.error.clone()))
        .child(div().flex().justify_center().pt(px(theme.spacing.s6)).child(pill_button(
            theme,
            "channels-create-submit",
            s("channels.create_action", locale).to_owned(),
            draft.ready(),
            true,
            ChannelsAction::CreateSubmit,
            cx,
            on_action,
        )))
}

// ----------------------------------------------------------------
// Channel view
// ----------------------------------------------------------------

/// The channel identity header: back, avatar, name with
/// its verified badge over the follower line, the mute
/// bell, and the overflow menu, the conversation header's
/// channel anatomy.
fn channel_header<T: 'static>(
    props: &ChannelsProps<'_>,
    entry: &ChannelEntry,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let info_id = entry.id.clone();
    let identity_node =
        a11y::button(format!("{}, {}", entry.name, followers_text(entry.followers, locale)));
    let identity = div()
        .id("channels-view-identity")
        .flex_1()
        .overflow_hidden()
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .child(avatar(
            theme,
            &entry.name,
            crate::avatar::AvatarKind::Channel,
            entry.photo.as_ref(),
            theme.layout.avatar_header,
        ))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.half))
                .child(name_line(theme, entry, theme.type_scale.body, FontWeight::MEDIUM))
                .child(
                    div()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_secondary.gpui())
                        .child(followers_text(entry.followers, locale)),
                ),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ChannelsAction::OpenInfo(info_id.clone()), cx);
        }));
    div()
        .h(px(theme.layout.header))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2))
        .bg(colors.bg_panel.gpui())
        .child(icon_button(
            theme,
            "channels-view-back",
            Icon::ArrowBack,
            s("common.back", locale).to_owned(),
            colors.text_primary,
            ChannelsAction::Back,
            cx,
            on_action,
        ))
        .child(identity_node.apply(identity))
        .when(entry.muted, |bar| {
            bar.child(icons::element(Icon::BellOff, icons::SIZE_MENU, colors.text_faint, false))
        })
        .child(icon_button(
            theme,
            "channels-view-menu",
            Icon::MoreVert,
            s("conversation.more_options", locale).to_owned(),
            colors.text_primary,
            ChannelsAction::ChannelMenu,
            cx,
            on_action,
        ))
}

/// One reaction pill under a post: the emoji and its
/// count, pressed while this account's reaction stands.
/// A tap opens the picker; picking the standing reaction
/// clears it in the caller.
fn reaction_pill<T: 'static>(
    theme: Theme,
    post: &Post,
    index: usize,
    emoji: &str,
    count: u32,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let mine = post.my_reaction.as_deref() == Some(emoji);
    let label = format!("{emoji} {count}");
    let node = a11y::toggle_button(label.clone(), mine);
    let post_id = post.id.clone();
    let pill = div()
        .id(("channels-reaction", index))
        .min_h(px(28.0))
        .px(px(theme.spacing.s2_5))
        .rounded_full()
        .border_1()
        .border_color(if mine { colors.accent } else { colors.border }.gpui())
        .bg(if mine { colors.chip_active } else { colors.bubble_in }.gpui())
        .flex()
        .items_center()
        .gap(px(theme.spacing.s1_5))
        .text_size(px(theme.type_scale.caption))
        .text_color(colors.text_primary.gpui())
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(label)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ChannelsAction::ReactionPicker(post_id.clone()), cx);
        }));
    node.apply(pill)
}

/// The poll block inside a post bubble: the question,
/// then one tappable option row per choice with its share
/// bar once a vote stands, the native poll anatomy.
fn poll_block<T: 'static>(
    theme: Theme,
    post: &Post,
    poll: &Poll,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    let colors = theme.colors;
    let mut block = div().flex().flex_col().gap(px(theme.spacing.s2)).child(
        div()
            .text_size(px(theme.type_scale.body))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.text_primary.gpui())
            .child(poll.question.clone()),
    );
    let voted = poll.voted();
    for (index, option) in poll.options.iter().enumerate() {
        let percent = poll.percent(index);
        let node = a11y::radio(
            format!("{}, {}%", option.label, percent),
            option.selected,
            index + 1,
            poll.options.len(),
        );
        let post_id = post.id.clone();
        let row = div()
            .id(("channels-poll-option", index))
            .min_h(px(40.0))
            .px(px(theme.spacing.s3))
            .py(px(theme.spacing.s2))
            .rounded(px(theme.radius.small))
            .border_1()
            .border_color(if option.selected { colors.accent } else { colors.border }.gpui())
            .flex()
            .flex_col()
            .gap(px(theme.spacing.s1_5))
            .cursor_pointer()
            .hover(|style| style.bg(colors.bg_search.gpui()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s2))
                    .child(icons::element(
                        if option.selected { Icon::CheckCircle } else { Icon::Blocks },
                        icons::SIZE_ROW,
                        if option.selected { colors.accent } else { colors.text_faint },
                        option.selected,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .truncate()
                            .text_size(px(theme.type_scale.body2))
                            .text_color(colors.text_primary.gpui())
                            .child(option.label.clone()),
                    )
                    .when(voted, |line| {
                        line.child(
                            div()
                                .text_size(px(theme.type_scale.caption))
                                .text_color(colors.text_secondary.gpui())
                                .child(format!("{percent}%")),
                        )
                    }),
            )
            .when(voted, |row| {
                row.child(
                    div().h(px(4.0)).rounded_full().bg(colors.bg_search.gpui()).child(
                        div()
                            .h(px(4.0))
                            .w(px(percent as f32 * 2.4))
                            .rounded_full()
                            .bg(colors.accent.gpui()),
                    ),
                )
            })
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(
                    this,
                    ChannelsAction::VotePoll { post_id: post_id.clone(), option: index },
                    cx,
                );
            }));
        block = block.child(node.apply(row));
    }
    block
}

/// The media block inside a post bubble: the pixels when
/// fetched, else the neutral tile with the kind glyph,
/// never a fake photo. A tap opens the media full size.
fn post_media<T: 'static>(
    theme: Theme,
    post: &Post,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let node = a11y::image(post.media_label.clone().unwrap_or_else(|| post.body.clone()));
    let post_id = post.id.clone();
    let tile = div()
        .id(format!("channels-post-media-{post_id}"))
        .w_full()
        .h(px(240.0))
        .rounded(px(theme.radius.small))
        .bg(colors.bg_tile.gpui())
        .flex()
        .items_center()
        .justify_center()
        .relative()
        .cursor_pointer()
        .child(match &post.media {
            Some(source) => img(source.clone())
                .w_full()
                .h(px(240.0))
                .rounded(px(theme.radius.small))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => icons::element(
                post.kind.icon().unwrap_or(Icon::Image),
                icons::SIZE_DISPLAY,
                colors.text_faint,
                false,
            ),
        })
        .when_some(post.duration_label.clone(), |tile, duration| {
            tile.child(
                div()
                    .absolute()
                    .bottom(px(theme.spacing.s2))
                    .right(px(theme.spacing.s2))
                    .px(px(theme.spacing.s2))
                    .py(px(theme.spacing.half))
                    .rounded_full()
                    .bg(colors.modal_backdrop.gpui())
                    .text_size(px(theme.type_scale.caption))
                    .text_color(colors.text_primary.gpui())
                    .child(duration),
            )
        })
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, ChannelsAction::OpenPostMedia(post_id.clone()), cx);
        }));
    node.apply(tile)
}

/// One channel post: the day divider where the stream
/// opens a day, then the incoming bubble with media,
/// body, poll, the edited mark, time and view count
/// where the caller truly has one, and the reaction pills
/// under it. The trailing menu control opens the post
/// menu, the pointer twin of the native long-press.
fn post_row<T: 'static>(
    props: &ChannelsProps<'_>,
    post: &Post,
    position: usize,
    total: usize,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let mut bubble = div()
        .max_w(px(POST_MAX_W))
        .px(px(theme.spacing.s3))
        .py(px(theme.spacing.s2_5))
        .rounded(px(theme.radius.bubble))
        .bg(colors.bubble_in.gpui())
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s2));
    if matches!(post.kind, PostKind::Image | PostKind::Video | PostKind::Document | PostKind::Link)
    {
        bubble = bubble.child(post_media(theme, post, cx, on_action));
    }
    if post.kind == PostKind::Voice {
        bubble = bubble.child(
            div()
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(
                    div()
                        .size(px(40.0))
                        .rounded_full()
                        .bg(colors.accent.gpui())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icons::element(
                            Icon::Play,
                            icons::SIZE_MENU,
                            colors.on_accent,
                            true,
                        )),
                )
                .child(
                    div()
                        .text_size(px(theme.type_scale.body2))
                        .text_color(colors.text_secondary.gpui())
                        .child(post.duration_label.clone().unwrap_or_default()),
                ),
        );
    }
    if let Some(poll) = &post.poll {
        bubble = bubble.child(poll_block(theme, post, poll, cx, on_action));
    }
    if !post.body.trim().is_empty() {
        bubble = bubble.child(
            div()
                .text_size(px(theme.type_scale.body))
                .line_height(px(theme.type_scale.leading_body))
                .text_color(colors.text_primary.gpui())
                .child(post.body.clone()),
        );
    }
    if let Some(label) = &post.media_label {
        if matches!(post.kind, PostKind::Document | PostKind::Link) {
            bubble = bubble.child(
                div()
                    .overflow_hidden()
                    .truncate()
                    .text_size(px(theme.type_scale.caption))
                    .text_color(colors.accent.gpui())
                    .child(label.clone()),
            );
        }
    }
    let mut meta = div().flex().items_center().gap(px(theme.spacing.s2)).child(
        div()
            .flex_1()
            .text_size(px(theme.type_scale.caption))
            .text_color(colors.text_faint.gpui())
            .child(post.time_label.clone()),
    );
    if post.edited {
        meta = meta.child(icons::element(Icon::Edit, icons::SIZE_BADGE, colors.text_faint, false));
    }
    if let Some(views) = post.views {
        meta = meta
            .child(icons::element(Icon::Eye, icons::SIZE_BADGE, colors.text_faint, false))
            .child(
                div()
                    .text_size(px(theme.type_scale.caption))
                    .text_color(colors.text_faint.gpui())
                    .child(format_count(views)),
            );
    }
    bubble = bubble.child(meta);
    let mut column = div().flex().flex_col().gap(px(theme.spacing.s1_5));
    if let Some(day) = &post.day_label {
        column = column.child(
            div().flex().justify_center().py(px(theme.spacing.s2)).child(
                div()
                    .px(px(theme.spacing.s3))
                    .py(px(theme.spacing.s1))
                    .rounded_full()
                    .bg(colors.system_chip.gpui())
                    .text_size(px(theme.type_scale.caption))
                    .text_color(colors.system_text.gpui())
                    .child(day.clone()),
            ),
        );
    }
    let node =
        a11y::list_item(format!("{}, {}", post.body, post.time_label), false, position, total);
    let bubble_row = div()
        .id(("channels-post", position))
        .px(px(theme.spacing.s4))
        .flex()
        .gap(px(theme.spacing.s2))
        .child(bubble)
        .child(icon_button(
            theme,
            ("channels-post-menu", position),
            Icon::MoreVert,
            s("conversation.more_options", props.locale).to_owned(),
            colors.text_faint,
            ChannelsAction::PostMenu(post.id.clone()),
            cx,
            on_action,
        ));
    column = column.child(node.apply(bubble_row));
    if !post.reactions.is_empty() {
        let mut pills = div().px(px(theme.spacing.s4)).flex().gap(px(theme.spacing.s1_5));
        for (index, (emoji, count)) in post.reactions.iter().take(REACTIONS_SHOWN).enumerate() {
            pills = pills.child(reaction_pill(theme, post, index, emoji, *count, cx, on_action));
        }
        if post.reactions.len() > REACTIONS_SHOWN {
            pills = pills.child(
                div()
                    .min_h(px(28.0))
                    .px(px(theme.spacing.s2_5))
                    .rounded_full()
                    .border_1()
                    .border_color(colors.border.gpui())
                    .flex()
                    .items_center()
                    .text_size(px(theme.type_scale.caption))
                    .text_color(colors.text_secondary.gpui())
                    .child(format!("+{}", post.reactions.len() - REACTIONS_SHOWN)),
            );
        }
        column = column.child(pills);
    }
    column
}

/// The one-way bar where the composer would stand: the
/// reason in plain centred system text, and for a guest
/// the follow action itself, stacking below the narrow
/// pane width so neither clips (the egui follower bar).
/// Admins and owners get the composer door instead; the
/// composer surface itself is the caller's.
fn channel_foot<T: 'static>(
    props: &ChannelsProps<'_>,
    entry: &ChannelEntry,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    if entry.role.can_post() {
        let node = a11y::multiline_input(
            s("channels.post_hint", locale),
            "",
            s("channels.post_hint", locale),
        );
        let pill = div()
            .id("channels-composer-door")
            .mx(px(theme.spacing.s4))
            .my(px(theme.spacing.s3))
            .h(px(theme.layout.composer))
            .px(px(theme.spacing.s4))
            .rounded_full()
            .bg(colors.bg_search.gpui())
            .flex()
            .items_center()
            .gap(px(theme.spacing.s3))
            .cursor_pointer()
            .child(icons::element(Icon::Smile, icons::SIZE_MENU, colors.text_secondary, false))
            .child(
                div()
                    .flex_1()
                    .text_size(px(theme.type_scale.body2))
                    .text_color(colors.text_secondary.gpui())
                    .child(s("channels.post_hint", locale).to_owned()),
            )
            .child(icons::element(Icon::Attach, icons::SIZE_MENU, colors.text_secondary, false))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, ChannelsAction::FocusField(Field::Composer), cx);
            }));
        return div().bg(colors.bg_chat.gpui()).child(node.apply(pill));
    }
    let guest = entry.role == Role::Guest;
    let text =
        if guest { s("channels.bar_guest", locale) } else { s("channels.bar_follower", locale) }
            .to_owned();
    let pending = props.state.follow_pending(&entry.id);
    let follow = pill_button(
        theme,
        "channels-guest-follow",
        s("channels.bar_follow_action", locale).to_owned(),
        !pending,
        true,
        ChannelsAction::Follow(entry.id.clone()),
        cx,
        on_action,
    );
    let label = div()
        .text_size(px(theme.type_scale.caption))
        .text_color(colors.text_secondary.gpui())
        .child(text);
    if guest && guest_notice_stacks(props.width) {
        div()
            .bg(colors.bg_chat.gpui())
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s3))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(theme.spacing.s2))
            .child(label)
            .child(follow)
    } else if guest {
        div()
            .bg(colors.bg_chat.gpui())
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s3))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(theme.spacing.s3))
            .child(label)
            .child(follow)
    } else {
        div()
            .bg(colors.bg_chat.gpui())
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s3))
            .flex()
            .items_center()
            .justify_center()
            .child(label)
    }
}

/// The channel view: identity header, the post stream in
/// one scroll over the chat ground, and the foot bar. A
/// channel whose metadata has not landed paints the
/// honest empty view rather than an invented identity.
fn channel_view<T: 'static>(
    props: &ChannelsProps<'_>,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let Some(entry) = props.open_channel else {
        return div()
            .w(px(WIDTH))
            .h_full()
            .flex()
            .flex_col()
            .bg(colors.bg_panel.gpui())
            .child(header(props, cx, on_action))
            .child(empty_state(
                theme,
                Icon::Channel,
                s("channels.empty_title", locale).to_owned(),
                s("channels.empty_caption", locale).to_owned(),
            ));
    };
    let mut stream = div()
        .id("channels-posts-scroll")
        .flex_1()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s3))
        .py(px(theme.spacing.s3))
        .bg(colors.bg_chat.gpui());
    match props.posts_load {
        LoadState::Loading if props.posts.is_empty() => {
            stream = stream.child(loading_rows(theme, 5));
        }
        LoadState::Failed(_) if props.posts.is_empty() => {
            stream = stream.child(failed_state(
                theme,
                locale,
                s("channels.posts_failed", locale).to_owned(),
                ChannelsAction::RetryPosts,
                cx,
                on_action,
            ));
        }
        _ => {
            if props.posts_has_older {
                stream = stream.child(div().flex().justify_center().child(pill_button(
                    theme,
                    "channels-posts-older",
                    s("channels.load_older", locale).to_owned(),
                    true,
                    false,
                    ChannelsAction::LoadOlderPosts,
                    cx,
                    on_action,
                )));
            }
            if props.posts.is_empty() {
                stream = stream.child(empty_state(
                    theme,
                    Icon::Channel,
                    s("channels.posts_empty", locale).to_owned(),
                    s("channels.posts_empty_caption", locale).to_owned(),
                ));
            } else {
                let total = props.posts.len();
                let painted: Vec<AnyElement> = props
                    .posts
                    .iter()
                    .enumerate()
                    .map(|(index, post)| {
                        post_row(props, post, index + 1, total, cx, on_action).into_any_element()
                    })
                    .collect();
                stream = stream.children(painted);
            }
            if matches!(props.posts_load, LoadState::PartialFailed(_)) {
                stream = stream.child(partial_failed_row(
                    theme,
                    locale,
                    ChannelsAction::RetryPosts,
                    cx,
                    on_action,
                ));
            }
        }
    }
    div()
        .w(px(WIDTH))
        .h_full()
        .flex()
        .flex_col()
        .bg(colors.bg_chat.gpui())
        .text_color(colors.text_primary.gpui())
        .child(channel_header(props, entry, cx, on_action))
        .child(stream)
        .child(channel_foot(props, entry, cx, on_action))
}

// ----------------------------------------------------------------
// Info
// ----------------------------------------------------------------

/// One person row: avatar disc, name, subtitle, and the
/// owner or admin mark where one stands. Rows are not
/// tappable doors; the sample carries names, not
/// profiles to open.
fn person_row(theme: Theme, person: &Person, position: usize, total: usize) -> Stateful<Div> {
    let colors = theme.colors;
    let node = a11y::list_item(person.name.clone(), false, position, total);
    let row = div()
        .id(("channels-person", position))
        .min_h(px(56.0))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .child(avatar(
            theme,
            &person.name,
            crate::avatar::AvatarKind::Person,
            person.photo.as_ref(),
            40.0,
        ))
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
                        .child(person.name.clone()),
                )
                .when_some(person.subtitle.clone(), |col, subtitle| {
                    col.child(
                        div()
                            .overflow_hidden()
                            .truncate()
                            .text_size(px(theme.type_scale.caption))
                            .text_color(colors.text_secondary.gpui())
                            .child(subtitle),
                    )
                }),
        )
        .when(person.is_owner || person.is_admin, |row| {
            row.child(icons::element(Icon::Shield, icons::SIZE_ROW, colors.accent, person.is_owner))
        });
    node.apply(row)
}

/// The follower sample rows, blank names skipped: a blank
/// display name carries nothing to show and painting it
/// would leave an empty disc row in the sample (the egui
/// dock rule).
fn follower_sample(theme: Theme, followers: &[Person]) -> Vec<AnyElement> {
    let named: Vec<&Person> =
        followers.iter().filter(|person| !person.name.trim().is_empty()).collect();
    let total = named.len();
    named
        .iter()
        .enumerate()
        .map(|(index, person)| person_row(theme, person, index + 1, total).into_any_element())
        .collect()
}

/// The channel info page, the dock body in its native
/// order: identity, description, role note, the mute
/// switch, media, the facts (invite link, creation day,
/// admin count), the follower sample, the admin door for
/// the roles that hold it, then the bottom action group:
/// favorite, unfollow, report, block. A channel whose
/// metadata has not landed shows the rows its entry
/// supports and nothing invented.
fn info_body<T: 'static>(
    props: &ChannelsProps<'_>,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let Some(entry) = props.open_channel else {
        return div().flex().flex_col().child(empty_state(
            theme,
            Icon::Channel,
            s("channels.empty_title", locale).to_owned(),
            s("channels.empty_caption", locale).to_owned(),
        ));
    };
    let mut body = div().flex().flex_col().child(
        div()
            .pt(px(theme.spacing.s4))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(theme.spacing.s3))
            .child(avatar(
                theme,
                &entry.name,
                crate::avatar::AvatarKind::Channel,
                entry.photo.as_ref(),
                INFO_AVATAR,
            ))
            .child(name_line(theme, entry, theme.type_scale.heading, FontWeight::SEMIBOLD))
            .child(
                div()
                    .text_size(px(theme.type_scale.body2))
                    .text_color(colors.text_secondary.gpui())
                    .child(followers_text(entry.followers, locale)),
            ),
    );
    if !entry.description.trim().is_empty() {
        body = body.child(prose(theme, entry.description.clone()));
    }
    if let Some(note_key) = entry.role.note_key() {
        body = body.child(
            div()
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s1))
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.accent.gpui())
                .child(s(note_key, locale).to_owned()),
        );
    }
    body = body
        .child(divider(theme))
        .child(toggle_row(
            theme,
            "channels-info-mute",
            Some(if entry.muted { Icon::BellOff } else { Icon::Bell }),
            s("profile.mute_notifications", locale).to_owned(),
            None,
            entry.muted,
            if entry.muted {
                ChannelsAction::SetMuted { id: entry.id.clone(), muted: false, duration: None }
            } else {
                ChannelsAction::MuteRequest(entry.id.clone())
            },
            cx,
            on_action,
        ))
        .child(nav_row(
            theme,
            "channels-info-media",
            Icon::Image,
            s("profile.media", locale).to_owned(),
            Some(props.media_count.to_string()),
            false,
            ChannelsAction::OpenMedia,
            cx,
            on_action,
        ));
    if let Some(url) = entry.invite_url() {
        body = body.child(nav_row(
            theme,
            "channels-info-invite",
            Icon::Link,
            s("channels.info_invite", locale).to_owned(),
            Some(url.clone()),
            false,
            ChannelsAction::CopyInvite(url),
            cx,
            on_action,
        ));
    }
    if let Some(created) = &entry.created_label {
        body = body.child(
            div()
                .min_h(px(ROW_MIN_H))
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s2_5))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s4))
                .child(icons::element(
                    Icon::Schedule,
                    icons::SIZE_MENU,
                    colors.text_secondary,
                    false,
                ))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(theme.spacing.half))
                        .child(
                            div()
                                .text_size(px(theme.type_scale.body))
                                .text_color(colors.text_primary.gpui())
                                .child(s("channels.info_created", locale).to_owned()),
                        )
                        .child(
                            div()
                                .text_size(px(theme.type_scale.caption))
                                .text_color(colors.text_secondary.gpui())
                                .child(created.clone()),
                        ),
                ),
        );
    }
    if let Some(admins) = props.admin_count {
        body = body.child(nav_row(
            theme,
            "channels-info-admins",
            Icon::Shield,
            s("channels.info_admins", locale).to_owned(),
            Some(admins.to_string()),
            false,
            ChannelsAction::OpenPage(ChannelsPage::Followers),
            cx,
            on_action,
        ));
    }
    match props.info_load {
        LoadState::Loading if props.followers.is_empty() && props.admins.is_empty() => {
            body = body.child(loading_rows(theme, 3));
        }
        LoadState::Failed(_) if props.followers.is_empty() && props.admins.is_empty() => {
            body = body.child(partial_failed_row(
                theme,
                locale,
                ChannelsAction::RetryInfo,
                cx,
                on_action,
            ));
        }
        _ => {
            let sample = follower_sample(theme, props.followers);
            if !sample.is_empty() {
                body = body
                    .child(section_label(
                        theme,
                        s("channels.info_followers_sample", locale).to_owned(),
                    ))
                    .children(sample)
                    .child(nav_row(
                        theme,
                        "channels-info-followers",
                        Icon::Group,
                        s("channels.see_all_followers", locale).to_owned(),
                        Some(followers_text(entry.followers, locale)),
                        false,
                        ChannelsAction::OpenPage(ChannelsPage::Followers),
                        cx,
                        on_action,
                    ));
            }
        }
    }
    if entry.role.can_admin() {
        body = body.child(divider(theme)).child(nav_row(
            theme,
            "channels-info-admin-settings",
            Icon::Settings,
            s("channels.edit_title", locale).to_owned(),
            Some(s("channels.follower_mute", locale).to_owned()),
            false,
            ChannelsAction::OpenPage(ChannelsPage::AdminSettings),
            cx,
            on_action,
        ));
    }
    body = body.child(divider(theme)).child(nav_row(
        theme,
        "channels-info-favorite",
        Icon::Heart,
        s(if entry.favorite { "profile.remove_favorite" } else { "profile.add_favorite" }, locale)
            .to_owned(),
        None,
        false,
        ChannelsAction::ToggleFavorite,
        cx,
        on_action,
    ));
    if entry.role.can_unfollow() {
        body = body.child(nav_row(
            theme,
            "channels-info-unfollow",
            Icon::RemoveCircleOutline,
            s("channels.unfollow", locale).to_owned(),
            None,
            true,
            ChannelsAction::UnfollowRequest { id: entry.id.clone(), name: entry.name.clone() },
            cx,
            on_action,
        ));
    }
    if !entry.role.is_owner() {
        body = body
            .child(nav_row(
                theme,
                "channels-info-report",
                Icon::BugReport,
                s("channels.report", locale).to_owned(),
                None,
                true,
                ChannelsAction::OpenPage(ChannelsPage::Report),
                cx,
                on_action,
            ))
            .child(nav_row(
                theme,
                "channels-info-block",
                Icon::Cancel,
                s(
                    if entry.blocked {
                        "channels.unblock_channel"
                    } else {
                        "channels.block_channel"
                    },
                    locale,
                )
                .to_owned(),
                None,
                true,
                ChannelsAction::BlockRequest {
                    id: entry.id.clone(),
                    name: entry.name.clone(),
                    blocked: entry.blocked,
                },
                cx,
                on_action,
            ));
    }
    body
}

// ----------------------------------------------------------------
// Admin settings
// ----------------------------------------------------------------

/// The admin settings page, for the roles the official
/// client gives it to: the follower-activity mute switch,
/// the edit form with its save, picture change and
/// removal, and for the owner the admin target field with
/// demote and transfer. Both destructive actions park in
/// the confirm sheet; nothing here sends them. A role
/// without the surface gets the honest empty view, never
/// a form it cannot submit.
fn admin_settings_body<T: 'static>(
    props: &ChannelsProps<'_>,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    let theme = props.theme;
    let locale = props.locale;
    let state = props.state;
    let Some(entry) = props.open_channel.filter(|entry| entry.role.can_admin()) else {
        return div().flex().flex_col().child(empty_state(
            theme,
            Icon::Shield,
            s("channels.edit_title", locale).to_owned(),
            s("channels.bar_follower", locale).to_owned(),
        ));
    };
    let mut body = div()
        .flex()
        .flex_col()
        .child(toggle_row(
            theme,
            "channels-admin-follower-mute",
            Some(if entry.follower_muted { Icon::BellOff } else { Icon::Bell }),
            s("channels.follower_mute", locale).to_owned(),
            None,
            entry.follower_muted,
            ChannelsAction::SetFollowerMuted(!entry.follower_muted),
            cx,
            on_action,
        ))
        .child(divider(theme))
        .child(section_label(theme, s("channels.edit_title", locale).to_owned()))
        .child(form_field(
            theme,
            "channels-edit-name",
            s("channels.name_placeholder", locale).to_owned(),
            &state.edit.name,
            s("channels.name_placeholder", locale).to_owned(),
            Field::EditName,
            state.focused,
            cx,
            on_action,
        ))
        .child(div().pt(px(theme.spacing.s3)).child(form_field(
            theme,
            "channels-edit-description",
            s("channels.desc_label", locale).to_owned(),
            &state.edit.description,
            s("channels.desc_placeholder", locale).to_owned(),
            Field::EditDescription,
            state.focused,
            cx,
            on_action,
        )))
        .child(error_line(theme, state.edit.error.clone()))
        .child(
            div()
                .px(px(theme.spacing.s4))
                .pt(px(theme.spacing.s3))
                .flex()
                .gap(px(theme.spacing.s2))
                .child(pill_button(
                    theme,
                    "channels-edit-save",
                    s("channels.edit_save", locale).to_owned(),
                    state.edit.dirty() && !state.edit.saving,
                    true,
                    ChannelsAction::EditSave,
                    cx,
                    on_action,
                ))
                .child(pill_button(
                    theme,
                    "channels-picture-change",
                    s("channels.picture_change", locale).to_owned(),
                    true,
                    false,
                    ChannelsAction::ChangePicture,
                    cx,
                    on_action,
                ))
                .child(pill_button(
                    theme,
                    "channels-picture-remove",
                    s("channels.picture_remove", locale).to_owned(),
                    entry.photo.is_some(),
                    false,
                    ChannelsAction::RemovePictureRequest(entry.name.clone()),
                    cx,
                    on_action,
                )),
        );
    if entry.role.is_owner() {
        body = body
            .child(divider(theme))
            .child(section_label(theme, s("channels.admin_title", locale).to_owned()));
        if !props.admins.is_empty() {
            let total = props.admins.len();
            let painted: Vec<AnyElement> = props
                .admins
                .iter()
                .enumerate()
                .map(|(index, person)| {
                    person_row(theme, person, index + 1, total).into_any_element()
                })
                .collect();
            body = body.children(painted);
        }
        body = body
            .child(div().pt(px(theme.spacing.s3)).child(form_field(
                theme,
                "channels-admin-target",
                s("channels.admin_title", locale).to_owned(),
                &state.admin_target,
                s("channels.admin_target_hint", locale).to_owned(),
                Field::AdminTarget,
                state.focused,
                cx,
                on_action,
            )))
            .child(error_line(theme, state.admin_error.clone()))
            .child(
                div()
                    .px(px(theme.spacing.s4))
                    .pt(px(theme.spacing.s3))
                    .flex()
                    .gap(px(theme.spacing.s2))
                    .child(pill_button(
                        theme,
                        "channels-demote",
                        s("channels.demote_admin", locale).to_owned(),
                        true,
                        false,
                        ChannelsAction::DemoteRequest,
                        cx,
                        on_action,
                    ))
                    .child(pill_button(
                        theme,
                        "channels-transfer",
                        s("channels.transfer_ownership", locale).to_owned(),
                        true,
                        false,
                        ChannelsAction::TransferRequest,
                        cx,
                        on_action,
                    )),
            );
    }
    body
}

// ----------------------------------------------------------------
// Followers
// ----------------------------------------------------------------

/// The followers page: the follower count in words, the
/// search pill, the admins section where the caller
/// carries it, then the follower rows. While the list is
/// one bounded sample page the page labels it a sample,
/// so a partial answer never reads as the whole list.
fn followers_body<T: 'static>(
    props: &ChannelsProps<'_>,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    let theme = props.theme;
    let locale = props.locale;
    let state = props.state;
    let mut body = div().flex().flex_col();
    if let Some(entry) = props.open_channel {
        body = body.child(prose(theme, followers_text(entry.followers, locale)));
    }
    body = body.child(search_field(
        theme,
        locale,
        "channels-followers-search",
        &state.followers_query,
        s("channels.search_hint", locale),
        Field::FollowersSearch,
        SearchTarget::Followers,
        state.focused,
        cx,
        on_action,
    ));
    match props.info_load {
        LoadState::Loading if props.followers.is_empty() && props.admins.is_empty() => {
            return body.child(loading_rows(theme, 6));
        }
        LoadState::Failed(_) if props.followers.is_empty() && props.admins.is_empty() => {
            return body.child(failed_state(
                theme,
                locale,
                s("channels.info_followers_sample", locale).to_owned(),
                ChannelsAction::RetryFollowers,
                cx,
                on_action,
            ));
        }
        _ => {}
    }
    let query = state.followers_query.trim().to_lowercase();
    let matches = |person: &Person| query.is_empty() || person.name.to_lowercase().contains(&query);
    if !props.admins.is_empty() {
        let admins: Vec<&Person> = props.admins.iter().filter(|p| matches(p)).collect();
        if !admins.is_empty() {
            let total = admins.len();
            let painted: Vec<AnyElement> = admins
                .iter()
                .enumerate()
                .map(|(index, person)| {
                    person_row(theme, person, index + 1, total).into_any_element()
                })
                .collect();
            body = body
                .child(section_label(theme, s("channels.info_admins", locale).to_owned()))
                .children(painted);
        }
    }
    let followers: Vec<Person> =
        props.followers.iter().filter(|person| matches(person)).cloned().collect();
    let sample = follower_sample(theme, &followers);
    if sample.is_empty() {
        body = body.child(empty_state(
            theme,
            Icon::Group,
            if query.is_empty() {
                s("channels.info_followers_sample", locale).to_owned()
            } else {
                s("search.no_results", locale).to_owned()
            },
            s("channels.empty_caption", locale).to_owned(),
        ));
    } else {
        body = body
            .child(section_label(
                theme,
                s(
                    if props.followers_is_sample {
                        "channels.info_followers_sample"
                    } else {
                        "channels.see_all_followers"
                    },
                    locale,
                )
                .to_owned(),
            ))
            .children(sample);
    }
    if matches!(props.info_load, LoadState::PartialFailed(_)) {
        body = body.child(partial_failed_row(
            theme,
            locale,
            ChannelsAction::RetryFollowers,
            cx,
            on_action,
        ));
    }
    body
}

// ----------------------------------------------------------------
// Report
// ----------------------------------------------------------------

/// The report page: the channel identity, what reporting
/// means, the reason radios, the optional details field,
/// the also-block switch, and the submit, live once a
/// reason stands. While no report can truly be sent the
/// page paints the honest notice and no submit, so the
/// flow never promises a report that cannot land.
fn report_body<T: 'static>(
    props: &ChannelsProps<'_>,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let state = props.state;
    let mut body = div().flex().flex_col();
    if let Some(entry) = props.open_channel {
        body = body.child(
            div()
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s3))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(avatar(
                    theme,
                    &entry.name,
                    crate::avatar::AvatarKind::Channel,
                    entry.photo.as_ref(),
                    theme.layout.avatar_header,
                ))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .gap(px(theme.spacing.half))
                        .child(name_line(theme, entry, theme.type_scale.body, FontWeight::MEDIUM))
                        .child(
                            div()
                                .text_size(px(theme.type_scale.caption))
                                .text_color(colors.text_secondary.gpui())
                                .child(followers_text(entry.followers, locale)),
                        ),
                ),
        );
    }
    body = body.child(prose(theme, s("channels.report_body", locale).to_owned()));
    if !props.report_available {
        return body
            .child(
                div()
                    .mx(px(theme.spacing.s4))
                    .my(px(theme.spacing.s3))
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s3))
                    .rounded(px(theme.radius.panel))
                    .bg(colors.notice_system.gpui())
                    .text_size(px(theme.type_scale.body2))
                    .line_height(px(theme.type_scale.leading_body2))
                    .text_color(colors.notice_system_text.gpui())
                    .child(s("channels.report_unavailable", locale).to_owned()),
            )
            .child(div().flex().justify_center().pt(px(theme.spacing.s3)).child(pill_button(
                theme,
                "channels-report-close",
                s("common.close", locale).to_owned(),
                true,
                false,
                ChannelsAction::Back,
                cx,
                on_action,
            )));
    }
    let reasons: Vec<AnyElement> = ReportReason::ALL
        .iter()
        .enumerate()
        .map(|(index, reason)| {
            radio_row(
                theme,
                ("channels-report-reason", index),
                s(reason.label_key(), locale).to_owned(),
                state.report.reason == Some(*reason),
                index + 1,
                ReportReason::ALL.len(),
                ChannelsAction::ReportPickReason(*reason),
                cx,
                on_action,
            )
            .into_any_element()
        })
        .collect();
    body = body
        .children(reasons)
        .child(divider(theme))
        .child(form_field(
            theme,
            "channels-report-details",
            s("channels.report_details_hint", locale).to_owned(),
            &state.report.details,
            s("channels.report_details_hint", locale).to_owned(),
            Field::ReportDetails,
            state.focused,
            cx,
            on_action,
        ))
        .child(div().pt(px(theme.spacing.s2)).child(toggle_row(
            theme,
            "channels-report-block",
            Some(Icon::Cancel),
            s("channels.report_also_block", locale).to_owned(),
            None,
            state.report.also_block,
            ChannelsAction::ReportToggleBlock,
            cx,
            on_action,
        )))
        .child(error_line(theme, state.report.error.clone()))
        .child(div().flex().justify_center().pt(px(theme.spacing.s5)).child(pill_button(
            theme,
            "channels-report-submit",
            s("menu.report", locale).to_owned(),
            state.report.ready(),
            true,
            ChannelsAction::ReportSubmit,
            cx,
            on_action,
        )));
    body
}

// ----------------------------------------------------------------
// Sheets
// ----------------------------------------------------------------

/// The action one channel menu row raises for one entry.
fn menu_row_action(row: MenuRow, entry: &ChannelEntry) -> ChannelsAction {
    match row {
        MenuRow::Info => ChannelsAction::OpenInfo(entry.id.clone()),
        MenuRow::Mute => ChannelsAction::MuteRequest(entry.id.clone()),
        MenuRow::Unmute => {
            ChannelsAction::SetMuted { id: entry.id.clone(), muted: false, duration: None }
        }
        MenuRow::Favorite => ChannelsAction::ToggleFavorite,
        MenuRow::Share => ChannelsAction::ShareChannel(entry.id.clone()),
        MenuRow::Report => ChannelsAction::OpenPage(ChannelsPage::Report),
        MenuRow::Block => ChannelsAction::BlockRequest {
            id: entry.id.clone(),
            name: entry.name.clone(),
            blocked: entry.blocked,
        },
        MenuRow::Unfollow => {
            ChannelsAction::UnfollowRequest { id: entry.id.clone(), name: entry.name.clone() }
        }
    }
}

/// One menu sheet row: glyph seat and label, the shared
/// menu-item anatomy. Every row is neutral here, the
/// native menu treatment; danger lives in the info page.
#[allow(clippy::too_many_arguments)]
fn menu_sheet_row<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    icon: Icon,
    label: String,
    action: ChannelsAction,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let node = a11y::menu_item(label.clone(), false);
    let row = div()
        .id(id)
        .min_h(px(44.0))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2_5))
        .rounded(px(theme.radius.micro))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.menu_hover().gpui()))
        .child(icons::element(icon, icons::SIZE_MENU, colors.text_secondary, false))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_primary.gpui())
                .child(label),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }));
    node.apply(row)
}

/// A sheet over the panel: scrim, centred card at the
/// dialog radius, title row with the close control. The
/// X closes; Escape and backdrop dismissal are the
/// shell's, through the same CloseSheet action.
fn sheet<T: 'static>(
    theme: Theme,
    locale: Locale,
    title: String,
    body: AnyElement,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Div {
    let colors = theme.colors;
    let node = a11y::dialog(title.clone());
    let card = div()
        .id("channels-sheet-card")
        .w(px(392.0))
        .max_h(px(640.0))
        .flex()
        .flex_col()
        .rounded(px(theme.radius.dialog))
        .bg(colors.popup.gpui())
        .shadow_lg()
        .child(
            div()
                .px(px(theme.spacing.s6))
                .pt(px(theme.spacing.s6))
                .pb(px(theme.spacing.s2))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.dialog_title))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_primary.gpui())
                        .child(title),
                )
                .child(icon_button(
                    theme,
                    "channels-sheet-close",
                    Icon::X,
                    s("common.close", locale).to_owned(),
                    colors.text_secondary,
                    ChannelsAction::CloseSheet,
                    cx,
                    on_action,
                )),
        )
        .child(
            div()
                .id("channels-sheet-scroll")
                .overflow_y_scroll()
                .px(px(theme.spacing.s4))
                .pb(px(theme.spacing.s6))
                .flex()
                .flex_col()
                .child(body),
        );
    div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .w_full()
        .h_full()
        .bg(colors.modal_backdrop.gpui())
        .flex()
        .items_center()
        .justify_center()
        .child(node.apply(card))
}

/// Render the standing sheet above the shell, or nothing
/// while no sheet stands. Menus resolve their entry or
/// post from props; a sheet whose subject left the data
/// paints nothing rather than a stale menu.
pub fn render_sheet<T: 'static>(
    props: &ChannelsProps<'_>,
    cx: &mut Context<T>,
    on_action: ChannelsHandler<T>,
) -> Option<Div> {
    let theme = props.theme;
    let locale = props.locale;
    match &props.state.sheet {
        Sheet::None => None,
        Sheet::RowMenu(id) => {
            let entry = props.entry(id)?;
            let rows: Vec<AnyElement> = row_menu_rows(entry, props.live_mode)
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    menu_sheet_row(
                        theme,
                        ("channels-row-menu-item", index),
                        row.icon(),
                        s(row.label_key(entry), locale).to_owned(),
                        menu_row_action(*row, entry),
                        cx,
                        on_action,
                    )
                    .into_any_element()
                })
                .collect();
            Some(sheet(
                theme,
                locale,
                entry.name.clone(),
                div().flex().flex_col().children(rows).into_any_element(),
                cx,
                on_action,
            ))
        }
        Sheet::ChannelMenu => {
            let entry = props.open_channel?;
            let rows: Vec<AnyElement> = channel_menu_rows(entry, props.live_mode)
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    menu_sheet_row(
                        theme,
                        ("channels-channel-menu-item", index),
                        row.icon(),
                        s(row.label_key(entry), locale).to_owned(),
                        menu_row_action(*row, entry),
                        cx,
                        on_action,
                    )
                    .into_any_element()
                })
                .collect();
            Some(sheet(
                theme,
                locale,
                entry.name.clone(),
                div().flex().flex_col().children(rows).into_any_element(),
                cx,
                on_action,
            ))
        }
        Sheet::PostMenu(id) => {
            let post = props.post(id)?;
            let rows: Vec<AnyElement> = post_menu_rows(post, props.open_role())
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    let action = match row {
                        PostMenuRow::React => ChannelsAction::ReactionPicker(post.id.clone()),
                        PostMenuRow::CopyText => ChannelsAction::CopyPostText(post.id.clone()),
                        PostMenuRow::Report => ChannelsAction::OpenPage(ChannelsPage::Report),
                        PostMenuRow::Delete => ChannelsAction::DeletePostRequest(post.id.clone()),
                    };
                    menu_sheet_row(
                        theme,
                        ("channels-post-menu-item", index),
                        row.icon(),
                        s(row.label_key(), locale).to_owned(),
                        action,
                        cx,
                        on_action,
                    )
                    .into_any_element()
                })
                .collect();
            Some(sheet(
                theme,
                locale,
                s("conversation.more_options", locale).to_owned(),
                div().flex().flex_col().children(rows).into_any_element(),
                cx,
                on_action,
            ))
        }
        Sheet::ReactionPicker(id) => {
            let post = props.post(id)?;
            let pills: Vec<AnyElement> = QUICK_REACTIONS
                .iter()
                .enumerate()
                .map(|(index, emoji)| {
                    let mine = post.my_reaction.as_deref() == Some(*emoji);
                    let node = a11y::toggle_button((*emoji).to_owned(), mine);
                    let post_id = post.id.clone();
                    let picked = (*emoji).to_owned();
                    let pill = div()
                        .id(("channels-quick-reaction", index))
                        .size(px(48.0))
                        .rounded_full()
                        .bg(if mine { theme.colors.chip_active } else { theme.colors.bg_search }
                            .gpui())
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(theme.type_scale.heading))
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.colors.bg_tile.gpui()))
                        .child((*emoji).to_owned())
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            on_action(
                                this,
                                ChannelsAction::React {
                                    post_id: post_id.clone(),
                                    emoji: picked.clone(),
                                },
                                cx,
                            );
                        }));
                    node.apply(pill).into_any_element()
                })
                .collect();
            Some(sheet(
                theme,
                locale,
                s("menu.react", locale).to_owned(),
                div()
                    .flex()
                    .justify_center()
                    .gap(px(theme.spacing.s2))
                    .py(px(theme.spacing.s3))
                    .children(pills)
                    .into_any_element(),
                cx,
                on_action,
            ))
        }
        Sheet::MuteOptions(id) => {
            let entry = props.entry(id)?;
            let rows: Vec<AnyElement> = MuteDuration::ALL
                .iter()
                .enumerate()
                .map(|(index, duration)| {
                    menu_sheet_row(
                        theme,
                        ("channels-mute-duration", index),
                        Icon::BellOff,
                        s(duration.label_key(), locale).to_owned(),
                        ChannelsAction::SetMuted {
                            id: entry.id.clone(),
                            muted: true,
                            duration: Some(*duration),
                        },
                        cx,
                        on_action,
                    )
                    .into_any_element()
                })
                .collect();
            Some(sheet(
                theme,
                locale,
                s("channels.mute", locale).to_owned(),
                div().flex().flex_col().children(rows).into_any_element(),
                cx,
                on_action,
            ))
        }
        Sheet::Confirm(confirm) => {
            let (title, confirm_label) = confirm.text(locale);
            let body = div().flex().flex_col().gap(px(theme.spacing.s4)).child(
                div()
                    .flex()
                    .justify_center()
                    .gap(px(theme.spacing.s3))
                    .pt(px(theme.spacing.s3))
                    .child(pill_button(
                        theme,
                        "channels-confirm-cancel",
                        s("common.cancel", locale).to_owned(),
                        true,
                        false,
                        ChannelsAction::CloseSheet,
                        cx,
                        on_action,
                    ))
                    .child(pill_button(
                        theme,
                        "channels-confirm-accept",
                        confirm_label,
                        true,
                        true,
                        ChannelsAction::ConfirmAccept(confirm.clone()),
                        cx,
                        on_action,
                    )),
            );
            Some(sheet(theme, locale, title, body.into_any_element(), cx, on_action))
        }
    }
}

// ----------------------------------------------------------------
// Tests
// ----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, name: &str, role: Role) -> ChannelEntry {
        ChannelEntry {
            id: id.to_owned(),
            name: name.to_owned(),
            description: String::new(),
            followers: 0,
            verified: false,
            role,
            muted: false,
            follower_muted: false,
            invite_code: None,
            created_label: None,
            unread: 0,
            last_post: String::new(),
            last_time_label: String::new(),
            photo: None,
            favorite: false,
            blocked: false,
            category: None,
        }
    }

    fn post(id: &str, body: &str) -> Post {
        Post {
            id: id.to_owned(),
            kind: PostKind::Text,
            body: body.to_owned(),
            time_label: "12:04".to_owned(),
            day_label: None,
            media: None,
            media_label: None,
            duration_label: None,
            reactions: Vec::new(),
            my_reaction: None,
            poll: None,
            edited: false,
            views: None,
        }
    }

    #[test]
    fn role_gates_follow_the_native_rules() {
        assert!(Role::Owner.can_post() && Role::Admin.can_post());
        assert!(!Role::Follower.can_post() && !Role::Guest.can_post());
        assert!(Role::Follower.can_unfollow() && Role::Admin.can_unfollow());
        assert!(!Role::Owner.can_unfollow(), "the owner cannot unfollow");
        assert!(!Role::Guest.can_unfollow(), "a guest has nothing to leave");
        assert_eq!(Role::Owner.note_key(), Some("channels.role_owner"));
        assert_eq!(Role::Follower.note_key(), None);
    }

    #[test]
    fn follower_counts_read_in_words() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(12_480), "12K+");
        assert_eq!(format_count(98_200), "98K+");
        assert_eq!(format_count(2_400_000), "2M+");
        assert_eq!(followers_text(1, Locale::En), "1 follower");
        assert_eq!(followers_text(1, Locale::Id), "1 pengikut");
        assert_eq!(followers_text(12_480, Locale::En), "12K+ followers");
        assert_eq!(followers_text(0, Locale::En), "0 followers");
    }

    #[test]
    fn invite_links_carry_the_code() {
        assert_eq!(invite_url("0029VbExample"), "https://whatsapp.com/channel/0029VbExample");
        let mut channel = entry("1@newsletter", "City News", Role::Follower);
        assert_eq!(channel.invite_url(), None);
        channel.invite_code = Some("0029VbExample".to_owned());
        assert!(channel.invite_url().is_some());
    }

    #[test]
    fn admin_targets_resolve_from_numbers_and_addresses() {
        assert_eq!(admin_jid("+1 (555) 123-4567").as_deref(), Some("15551234567@s.whatsapp.net"));
        assert_eq!(admin_jid("15551234567@lid").as_deref(), Some("15551234567@lid"));
        assert_eq!(admin_jid("not an address"), None);
        assert_eq!(admin_jid("123"), None);
        assert_eq!(admin_jid("@s.whatsapp.net"), None);
        assert_eq!(admin_jid(""), None);
        // Foreign, group and newsletter domains are not
        // admin targets, and digits buried in prose are
        // not an address.
        assert_eq!(admin_jid("15551234567@example.com"), None);
        assert_eq!(admin_jid("120207123456789012@g.us"), None);
        assert_eq!(admin_jid("120207123456789012@newsletter"), None);
        assert_eq!(admin_jid("call 15551234567 now"), None);
        assert_eq!(admin_jid("081234567890"), None, "a trunk zero is not a country code");
        assert_eq!(
            admin_jid("15551234567:2@s.whatsapp.net").as_deref(),
            Some("15551234567:2@s.whatsapp.net")
        );
    }

    #[test]
    fn guest_notice_stacks_below_the_measured_width() {
        assert!(guest_notice_stacks(320.0));
        assert!(guest_notice_stacks(343.0));
        assert!(!guest_notice_stacks(344.0));
        assert!(!guest_notice_stacks(WIDTH));
    }

    #[test]
    fn followed_filter_matches_titles_only() {
        let entries = vec![
            entry("1@newsletter", "whatNext Updates", Role::Owner),
            entry("2@newsletter", "Rust Weekly", Role::Follower),
        ];
        assert_eq!(filter_followed(&entries, "").len(), 2);
        assert_eq!(filter_followed(&entries, "  ").len(), 2);
        assert_eq!(filter_followed(&entries, "rust").len(), 1);
        assert_eq!(filter_followed(&entries, "RUST")[0].name, "Rust Weekly");
        assert!(filter_followed(&entries, "missing").is_empty());
    }

    #[test]
    fn directory_filter_matches_category_and_text() {
        let mut news = entry("1@newsletter", "City News", Role::Guest);
        news.category = Some("News".to_owned());
        news.description = "Local headlines".to_owned();
        let mut sport = entry("2@newsletter", "Match Day", Role::Guest);
        sport.category = Some("Sports".to_owned());
        let entries = vec![news, sport];
        assert_eq!(filter_directory(&entries, "", None).len(), 2);
        assert_eq!(filter_directory(&entries, "", Some("News")).len(), 1);
        assert_eq!(filter_directory(&entries, "headlines", None).len(), 1);
        assert!(filter_directory(&entries, "headlines", Some("Sports")).is_empty());
    }

    #[test]
    fn unread_total_keeps_muted_channels_silent() {
        let mut loud = entry("1@newsletter", "Loud", Role::Follower);
        loud.unread = 3;
        let mut quiet = entry("2@newsletter", "Quiet", Role::Follower);
        quiet.unread = 5;
        quiet.muted = true;
        assert_eq!(unread_total(&[loud, quiet]), 3);
        assert_eq!(unread_total(&[]), 0);
    }

    #[test]
    fn row_menu_has_no_duplicate_open_row() {
        let follower = entry("1@newsletter", "City News", Role::Follower);
        assert_eq!(
            row_menu_rows(&follower, true),
            vec![MenuRow::Info, MenuRow::Mute, MenuRow::Unfollow]
        );
        let mut muted = follower.clone();
        muted.muted = true;
        assert_eq!(
            row_menu_rows(&muted, true),
            vec![MenuRow::Info, MenuRow::Unmute, MenuRow::Unfollow]
        );
        let owner = entry("2@newsletter", "Mine", Role::Owner);
        assert_eq!(
            row_menu_rows(&owner, true),
            vec![MenuRow::Info, MenuRow::Mute],
            "the owner gets no unfollow"
        );
        assert_eq!(
            row_menu_rows(&follower, false),
            vec![MenuRow::Info],
            "without live mode the menu keeps Channel info only"
        );
    }

    #[test]
    fn channel_menu_orders_info_mute_share_then_exit() {
        let mut follower = entry("1@newsletter", "City News", Role::Follower);
        follower.invite_code = Some("0029VbExample".to_owned());
        assert_eq!(
            channel_menu_rows(&follower, true),
            vec![
                MenuRow::Info,
                MenuRow::Mute,
                MenuRow::Share,
                MenuRow::Unfollow,
                MenuRow::Report,
                MenuRow::Block,
            ]
        );
        let owner = entry("2@newsletter", "Mine", Role::Owner);
        assert_eq!(
            channel_menu_rows(&owner, true),
            vec![MenuRow::Info, MenuRow::Mute],
            "no share without a code, no report or block on your own channel"
        );
        let guest = entry("3@newsletter", "Elsewhere", Role::Guest);
        assert_eq!(
            channel_menu_rows(&guest, true),
            vec![MenuRow::Info, MenuRow::Mute, MenuRow::Report, MenuRow::Block]
        );
    }

    #[test]
    fn post_menu_carries_no_forward_or_star() {
        let text = post("1", "Hello followers");
        assert_eq!(
            post_menu_rows(&text, Role::Follower),
            vec![PostMenuRow::React, PostMenuRow::CopyText, PostMenuRow::Report]
        );
        assert_eq!(
            post_menu_rows(&text, Role::Owner),
            vec![PostMenuRow::React, PostMenuRow::CopyText, PostMenuRow::Delete]
        );
        let mut media = post("2", "");
        media.kind = PostKind::Image;
        assert_eq!(
            post_menu_rows(&media, Role::Admin),
            vec![PostMenuRow::React, PostMenuRow::Report, PostMenuRow::Delete],
            "no copy row without text, delete for the roles that can post"
        );
    }

    #[test]
    fn poll_shares_and_totals_hold() {
        let poll = Poll {
            question: "Ship it?".to_owned(),
            options: vec![
                PollOption { label: "Yes".to_owned(), votes: 3, selected: true },
                PollOption { label: "No".to_owned(), votes: 1, selected: false },
            ],
            multiple: false,
        };
        assert_eq!(poll.total_votes(), 4);
        assert_eq!(poll.percent(0), 75);
        assert_eq!(poll.percent(1), 25);
        assert_eq!(poll.percent(9), 0);
        assert!(poll.voted());
        let empty = Poll {
            question: "Ship it?".to_owned(),
            options: vec![PollOption { label: "Yes".to_owned(), votes: 0, selected: false }],
            multiple: false,
        };
        assert_eq!(empty.percent(0), 0, "no votes, no division by nothing");
        assert!(!empty.voted());
    }

    #[test]
    fn page_parents_walk_back_to_the_panel() {
        assert_eq!(ChannelsPage::Followed.parent(), None);
        assert_eq!(ChannelsPage::Create.parent(), Some(ChannelsPage::Followed));
        assert_eq!(ChannelsPage::Directory.parent(), Some(ChannelsPage::Followed));
        assert_eq!(ChannelsPage::Info.parent(), Some(ChannelsPage::Channel));
        assert_eq!(ChannelsPage::AdminSettings.parent(), Some(ChannelsPage::Info));
        assert_eq!(ChannelsPage::Report.parent(), Some(ChannelsPage::Info));
        let mut state = ChannelsState::default();
        assert!(!state.apply(ChannelsAction::Back), "the panel has no back");
        assert!(state.apply(ChannelsAction::OpenPage(ChannelsPage::Create)));
        assert!(state.apply(ChannelsAction::Back));
        assert_eq!(state.page, ChannelsPage::Followed);
    }

    #[test]
    fn follow_guard_sends_one_join_per_channel() {
        let mut state = ChannelsState::default();
        assert!(
            !state.apply(ChannelsAction::Follow("1@newsletter".to_owned())),
            "the caller sends the first follow"
        );
        assert!(
            state.apply(ChannelsAction::Follow("1@newsletter".to_owned())),
            "the guard eats the duplicate"
        );
        assert!(!state.apply(ChannelsAction::Follow("2@newsletter".to_owned())));
        state.note_follow_failed("1@newsletter");
        assert!(
            !state.apply(ChannelsAction::Follow("1@newsletter".to_owned())),
            "a failed follow can be tried again"
        );
        state.note_followed("1@newsletter");
        assert!(!state.follow_pending("1@newsletter"));
        assert!(state.follow_pending("2@newsletter"));
    }

    #[test]
    fn create_guard_needs_a_name_and_sends_once() {
        let mut state = ChannelsState { page: ChannelsPage::Create, ..ChannelsState::default() };
        assert!(state.apply(ChannelsAction::CreateSubmit));
        assert!(state.create.error.is_some(), "the refusal names itself");
        state.create.name = "  Weekend Builds  ".to_owned();
        assert!(state.create.ready());
        assert!(!state.apply(ChannelsAction::CreateSubmit));
        assert!(state.create.pending);
        assert!(
            state.apply(ChannelsAction::CreateSubmit),
            "a second submit cannot ride over the first"
        );
        // Leaving mid-flight keeps the pending mark.
        assert!(state.apply(ChannelsAction::Back));
        assert!(state.apply(ChannelsAction::OpenPage(ChannelsPage::Create)));
        assert!(state.apply(ChannelsAction::CreateSubmit));
        state.note_create_failed("That name is taken.".to_owned());
        assert!(!state.create.pending);
        assert_eq!(state.create.name, "  Weekend Builds  ", "the draft stays");
        assert_eq!(state.create.submission(), ("Weekend Builds".to_owned(), String::new()));
        assert!(!state.apply(ChannelsAction::CreateSubmit));
        state.note_created("9@newsletter".to_owned());
        assert_eq!(state.page, ChannelsPage::Channel);
        assert_eq!(state.open_id.as_deref(), Some("9@newsletter"));
        assert!(state.create.name.is_empty(), "the landed create clears");
    }

    #[test]
    fn edit_delta_sends_only_changed_fields() {
        let mut channel = entry("1@newsletter", "City News", Role::Owner);
        channel.description = "Headlines".to_owned();
        let mut state = ChannelsState::default();
        state.seed_edit(&channel);
        assert!(!state.edit.dirty());
        assert!(state.apply(ChannelsAction::EditSave), "a clean form sends nothing");
        state.edit.description = "Headlines and weather".to_owned();
        assert_eq!(state.edit.delta(), (None, Some("Headlines and weather".to_owned())));
        // A refresh landing mid-edit does not reseed.
        channel.description = "Server words".to_owned();
        state.seed_edit(&channel);
        assert_eq!(state.edit.description, "Headlines and weather");
        assert!(!state.apply(ChannelsAction::EditSave));
        assert!(state.edit.saving);
        state.edit.note_saved();
        assert!(!state.edit.dirty());
        state.edit.description = "Headlines".to_owned();
        assert!(state.edit.dirty(), "reverting to the pre-save value is a change again");
        state.edit.name = "   ".to_owned();
        assert!(state.apply(ChannelsAction::EditSave));
        assert!(state.edit.error.is_some(), "an emptied name refuses locally");
    }

    #[test]
    fn admin_confirm_validates_the_target_first() {
        let mut state =
            ChannelsState { admin_target: "not an address".to_owned(), ..ChannelsState::default() };
        assert!(state.apply(ChannelsAction::DemoteRequest));
        assert_eq!(state.sheet, Sheet::None);
        assert!(state.admin_error.is_some());
        state.admin_target = "+1 (555) 123-4567".to_owned();
        assert!(state.apply(ChannelsAction::TransferRequest));
        assert_eq!(
            state.sheet,
            Sheet::Confirm(Confirm::Transfer {
                user_id: "15551234567@s.whatsapp.net".to_owned(),
                name: "15551234567@s.whatsapp.net".to_owned(),
            })
        );
        let (title, confirm) = match &state.sheet {
            Sheet::Confirm(confirm) => confirm.text(Locale::En),
            _ => unreachable!(),
        };
        assert!(title.contains("15551234567@s.whatsapp.net"));
        assert_eq!(confirm, "Transfer");
    }

    #[test]
    fn confirmations_park_then_hand_back() {
        let mut state = ChannelsState::default();
        assert!(state.apply(ChannelsAction::UnfollowRequest {
            id: "1@newsletter".to_owned(),
            name: "City News".to_owned(),
        }));
        let parked = match &state.sheet {
            Sheet::Confirm(confirm) => confirm.clone(),
            _ => unreachable!(),
        };
        let (title, confirm) = parked.text(Locale::En);
        assert_eq!(title, "Unfollow City News?");
        assert_eq!(confirm, "Unfollow");
        assert!(
            !state.apply(ChannelsAction::ConfirmAccept(parked)),
            "the caller executes the accepted confirmation"
        );
        assert_eq!(state.sheet, Sheet::None);
        assert!(state.apply(ChannelsAction::BlockRequest {
            id: "1@newsletter".to_owned(),
            name: "City News".to_owned(),
            blocked: true,
        }));
        assert!(matches!(state.sheet, Sheet::Confirm(Confirm::Unblock { .. })));
        assert!(state.apply(ChannelsAction::CloseSheet));
        assert_eq!(state.sheet, Sheet::None);
        // The block and unblock titles name the channel
        // in both locales, never the confirm label
        // painted twice, and the post deletion asks the
        // catalog's delete question over its label.
        let block = Confirm::Block { id: "1@newsletter".to_owned(), name: "City News".to_owned() };
        assert_eq!(
            block.text(Locale::En),
            ("Block City News".to_owned(), "Block channel".to_owned())
        );
        assert_eq!(
            block.text(Locale::Id),
            ("Blokir City News".to_owned(), "Blokir saluran".to_owned())
        );
        let unblock =
            Confirm::Unblock { id: "1@newsletter".to_owned(), name: "City News".to_owned() };
        assert_eq!(
            unblock.text(Locale::En),
            ("Unblock City News".to_owned(), "Unblock channel".to_owned())
        );
        assert_eq!(
            unblock.text(Locale::Id),
            ("Buka blokir City News".to_owned(), "Buka blokir saluran".to_owned())
        );
        let delete = Confirm::DeletePost { post_id: "p1".to_owned() };
        assert_eq!(delete.text(Locale::En), ("Delete message?".to_owned(), "Delete".to_owned()));
        assert_eq!(delete.text(Locale::Id), ("Hapus pesan?".to_owned(), "Hapus".to_owned()));
    }

    #[test]
    fn mute_durations_carry_the_native_set() {
        assert_eq!(MuteDuration::EightHours.seconds(), Some(28_800));
        assert_eq!(MuteDuration::OneWeek.seconds(), Some(604_800));
        assert_eq!(MuteDuration::Always.seconds(), None);
        let mut state = ChannelsState::default();
        assert!(state.apply(ChannelsAction::MuteRequest("1@newsletter".to_owned())));
        assert_eq!(state.sheet, Sheet::MuteOptions("1@newsletter".to_owned()));
        assert!(!state.apply(ChannelsAction::SetMuted {
            id: "1@newsletter".to_owned(),
            muted: true,
            duration: Some(MuteDuration::OneWeek),
        }));
        assert_eq!(state.sheet, Sheet::None, "the pick closes the sheet");
    }

    #[test]
    fn report_guard_needs_a_reason_and_sends_once() {
        let mut state = ChannelsState { page: ChannelsPage::Report, ..ChannelsState::default() };
        assert!(state.apply(ChannelsAction::ReportSubmit));
        assert!(!state.report.pending);
        assert!(state.apply(ChannelsAction::ReportPickReason(ReportReason::Spam)));
        assert!(state.report.ready());
        assert!(state.apply(ChannelsAction::ReportToggleBlock));
        assert!(state.report.also_block);
        assert!(!state.apply(ChannelsAction::ReportSubmit));
        assert!(state.apply(ChannelsAction::ReportSubmit));
        state.note_report_failed("No connection.".to_owned());
        assert_eq!(state.report.reason, Some(ReportReason::Spam));
        assert!(!state.apply(ChannelsAction::ReportSubmit));
        state.note_report_sent();
        assert_eq!(state.page, ChannelsPage::Info);
        assert_eq!(state.report.reason, None);
    }

    #[test]
    fn directory_body_states_stay_honest() {
        // No fetch in the contract: unavailable wins over
        // every other input, so rows a caller should not
        // hold never paint and no retry is offered.
        assert_eq!(
            directory_body_state(&LoadState::Unavailable, 0, 0, false),
            DirectoryBody::Unavailable
        );
        assert_eq!(
            directory_body_state(&LoadState::Unavailable, 3, 3, false),
            DirectoryBody::Unavailable
        );
        assert!(LoadState::Unavailable.is_unavailable());
        assert!(!LoadState::Unavailable.is_loading());
        assert!(!LoadState::Unavailable.is_failed());
        // A fetch in flight or refused replaces the body
        // only while nothing stands yet.
        assert_eq!(directory_body_state(&LoadState::Loading, 0, 0, false), DirectoryBody::Loading);
        assert_eq!(
            directory_body_state(&LoadState::Failed(None), 0, 0, false),
            DirectoryBody::Failed
        );
        assert_eq!(directory_body_state(&LoadState::Loading, 2, 2, false), DirectoryBody::Rows);
        // An answered fetch is the empty state, narrowed
        // or not, and never the unavailable notice.
        assert_eq!(
            directory_body_state(&LoadState::Ready, 0, 0, false),
            DirectoryBody::Empty { searching: false }
        );
        assert_eq!(
            directory_body_state(&LoadState::Ready, 2, 0, true),
            DirectoryBody::Empty { searching: true }
        );
        assert_eq!(directory_body_state(&LoadState::Ready, 2, 1, true), DirectoryBody::Rows);
        // Content standing over a failed refresh keeps its
        // rows; the retry rides below them.
        assert_eq!(
            directory_body_state(&LoadState::PartialFailed(None), 2, 2, false),
            DirectoryBody::Rows
        );
        // The unavailable words stand in both locales and
        // differ from the answered-empty words.
        for locale in [Locale::En, Locale::Id] {
            assert_ne!(s("channels.find_unavailable", locale), "channels.find_unavailable");
            assert_ne!(s("channels.find_unavailable", locale), s("channels.find_empty", locale));
        }
    }

    #[test]
    fn searches_clear_independently() {
        let mut state = ChannelsState {
            query: "rust".to_owned(),
            directory_query: "news".to_owned(),
            followers_query: "alya".to_owned(),
            ..ChannelsState::default()
        };
        assert!(state.apply(ChannelsAction::ClearSearch(SearchTarget::Directory)));
        assert_eq!(state.query, "rust");
        assert!(state.directory_query.is_empty());
        assert_eq!(state.followers_query, "alya");
        assert!(state.apply(ChannelsAction::SelectCategory(Some("News".to_owned()))));
        assert_eq!(state.directory_category.as_deref(), Some("News"));
        assert!(state.apply(ChannelsAction::SelectCategory(None)));
        assert_eq!(state.directory_category, None);
    }

    #[test]
    fn caller_actions_hand_back_unsettled() {
        let mut state = ChannelsState::default();
        for action in [
            ChannelsAction::RetryFollowed,
            ChannelsAction::RetryDirectory,
            ChannelsAction::LoadMoreDirectory,
            ChannelsAction::RetryPosts,
            ChannelsAction::LoadOlderPosts,
            ChannelsAction::RetryInfo,
            ChannelsAction::RetryFollowers,
            ChannelsAction::SetFollowerMuted(true),
            ChannelsAction::ToggleFavorite,
            ChannelsAction::CopyInvite("https://whatsapp.com/channel/x".to_owned()),
            ChannelsAction::ShareChannel("1@newsletter".to_owned()),
            ChannelsAction::OpenMedia,
            ChannelsAction::PickCreatePhoto,
            ChannelsAction::PickCreateEmoji,
            ChannelsAction::ChangePicture,
            ChannelsAction::VotePoll { post_id: "1".to_owned(), option: 0 },
            ChannelsAction::OpenPostMedia("1".to_owned()),
            ChannelsAction::CopyPostText("1".to_owned()),
        ] {
            assert!(!state.apply(action), "the caller runs it");
        }
        assert!(state.apply(ChannelsAction::ReactionPicker("1".to_owned())));
        assert!(!state.apply(ChannelsAction::React {
            post_id: "1".to_owned(),
            emoji: "\u{1f44d}".to_owned(),
        }));
        assert_eq!(state.sheet, Sheet::None, "the pick closes the picker");
    }

    #[test]
    fn local_tables_are_sorted_paired_and_not_in_central() {
        let en_keys: Vec<&str> = EN.iter().map(|(key, _)| *key).collect();
        let id_keys: Vec<&str> = ID.iter().map(|(key, _)| *key).collect();
        assert_eq!(en_keys, id_keys, "the tables carry the same keys");
        let mut sorted = en_keys.clone();
        sorted.sort_unstable();
        assert_eq!(en_keys, sorted, "binary search needs sorted keys");
        for key in &en_keys {
            assert!(
                i18n::try_t(key, Locale::En).is_none(),
                "{key} lives in the central catalog; delete the local copy"
            );
            assert_ne!(s(key, Locale::En), *key);
            assert_ne!(s(key, Locale::Id), *key);
        }
    }

    #[test]
    fn central_keys_resolve_through_the_catalog() {
        assert_eq!(s("nav.channels", Locale::En), "Channels");
        assert_eq!(s("nav.channels", Locale::Id), "Saluran");
        assert_eq!(s("channels.create", Locale::En), "New channel");
        assert_eq!(s("channels.unfollow", Locale::Id), "Berhenti mengikuti");
        assert_eq!(
            sf("channels.unfollow_title", Locale::En, "name", "City News"),
            "Unfollow City News?"
        );
    }

    #[test]
    fn a11y_labels_name_the_row_state() {
        let mut channel = entry("1@newsletter", "City News", Role::Follower);
        channel.followers = 12_480;
        channel.unread = 2;
        channel.muted = true;
        assert_eq!(
            channel_row_label(&channel, Locale::En),
            "City News, 12K+ followers, 2 unread, muted"
        );
        let node = a11y::switch("Mute notifications", true);
        assert_eq!(node.label.as_deref(), Some("Mute notifications"));
        let node = a11y::radio("Spam", true, 1, ReportReason::ALL.len());
        assert_eq!(node.label.as_deref(), Some("Spam"));
    }

    #[test]
    fn theme_tokens_paint_both_schemes() {
        for scheme in [crate::theme::Scheme::Dark, crate::theme::Scheme::Light] {
            let theme = Theme::for_scheme(scheme);
            assert_ne!(theme.colors.bg_panel, theme.colors.text_primary);
            assert_ne!(theme.colors.bubble_in, theme.colors.text_primary);
            assert_eq!(theme.layout.chat_list, WIDTH);
        }
    }
}

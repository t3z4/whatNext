//! Media surfaces for the GPUI rewrite: the media gallery
//! (global and per chat), the photo and video viewer overlay,
//! the attach picker with its staged tray, the emoji, sticker
//! and GIF picker, the camera capture dialog, and the
//! location, contact, poll and event pickers the attach menu
//! opens.
//!
//! Discipline, following `primitives` and `info_dock`: pure
//! state structs the caller entity owns ([`GalleryState`],
//! [`ViewerState`], [`PickerState`], the drafts), and stateless
//! render helpers that build a fresh element tree from that
//! state plus caller-resolved items each frame. One
//! [`MediaAction`] per tap goes back through a plain function
//! pointer wired with `Context::listener`, so ownership stays
//! in one place. Text entry itself belongs to the composer
//! text field: form rows here paint the caller's value and ask
//! for focus with [`MediaAction::FocusField`], they never edit.
//!
//! Images follow the GPUI-CE docs: `img(source)` starts loading
//! at first layout and draws nothing until the pixels land, so
//! every tile sets an explicit size plus a `with_loading` and
//! `with_fallback` placeholder, `ObjectFit::Cover` for grid
//! tiles and `ObjectFit::Contain` in the viewer. Galleries
//! scope their decoded thumbnails with
//! `image_cache(retain_all(id))`, one cache id per gallery, so
//! closing the gallery drops its cache instead of growing the
//! app-wide one. A string source is read as a URL when it
//! parses as one and as an asset path otherwise; callers with
//! local files pass a `PathBuf` source so a drive path is never
//! mistaken for a scheme.
//!
//! Anatomy and wording port the settled egui surfaces, not new
//! inventions: the gallery grid is three square columns at
//! drawer width with a 4 pt gap, tabs carry the accent
//! underline, the item menu offers Forward, Star, Download,
//! Show in chat and Delete gated exactly like the egui gallery
//! (view-once is never forwarded or downloaded and its content
//! is never painted, channels carry no forward or star), the
//! viewer header carries the same gating plus the egui
//! overflow sheet (message info on my own media outside
//! a channel, delete for me), the attach rows are Photo
//! & video, Document, Camera, Audio,
//! Location, Contact, Create poll and Create event, and the
//! empty states keep the native wording. The GIF tab lists
//! only GIFs already on this device: there is no GIPHY or any
//! other remote GIF provider, by owner ruling.
//!
//! No fake final data: every list is caller-supplied and an
//! empty list renders its empty state, never invented media,
//! contacts, places or stickers. Glyphs stand in for the WDS
//! SVG icons until the asset pipeline lands, the same stand-in
//! the other surfaces use. Light and dark paint through the
//! same code from [`Theme`] tokens; no raw colors live here.

use std::collections::BTreeSet;

use gpui::{
    div, image_cache, img, prelude::*, px, retain_all, uniform_list, AnyElement, Context, Div,
    FontWeight, ImageSource, KeyDownEvent, MouseButton, ObjectFit, Role, Stateful, StyledImage,
};

use crate::a11y;
use crate::i18n::{self, Locale};
use crate::icons::{self, Icon};
use crate::model::{civil_from_wall_minutes, ChatId, Message, StatusId};
use crate::primitives::{surface, NavKey, CONTEXT_PAD_Y, CONTEXT_ROW_H};
use crate::theme::{Theme, ON_SCRIM};

// ----------------------------------------------------------------
// Geometry
// ----------------------------------------------------------------

/// Gallery grid gap, the egui gallery's 4 pt.
pub const GRID_GAP: f32 = 4.0;
/// Narrowest a gallery cell may shrink before a column drops.
pub const GRID_MIN_CELL: f32 = 120.0;
/// Gallery tab strip height (egui gallery tabs).
pub const TAB_H: f32 = 34.0;
/// Item menu width (egui gallery context menu).
pub const ITEM_MENU_W: f32 = 220.0;
/// Picker panel width: emoji, sticker and GIF grids size off it.
pub const PICKER_W: f32 = 380.0;
/// Emoji grid columns at picker width.
pub const EMOJI_COLS: usize = 8;
/// Sticker grid columns at picker width.
pub const STICKER_COLS: usize = 4;
/// GIF grid columns at picker width.
pub const GIF_COLS: usize = 2;
/// Most options a poll may carry, the native cap.
pub const POLL_MAX_OPTIONS: usize = 12;
/// Map zoom bounds for the location picker.
pub const MAP_ZOOM_MIN: u8 = 3;
/// Map zoom bounds for the location picker.
pub const MAP_ZOOM_MAX: u8 = 19;

/// Columns for a gallery content width: three at drawer width,
/// more as a global gallery widens, never fewer than three so
/// the per-chat anatomy stays the native one.
#[must_use]
pub fn grid_columns(content_width: f32) -> usize {
    if !content_width.is_finite() {
        return 3;
    }
    let cols = ((content_width + GRID_GAP) / (GRID_MIN_CELL + GRID_GAP)).floor();
    (cols as usize).clamp(3, 6)
}

/// Square cell edge for a content width and column count.
#[must_use]
pub fn grid_cell(content_width: f32, columns: usize) -> f32 {
    let columns = columns.max(1) as f32;
    ((content_width - GRID_GAP * (columns - 1.0)) / columns).max(48.0)
}

// ----------------------------------------------------------------
// Media items
// ----------------------------------------------------------------

/// One media message, gallery-side. The caller maps backend
/// messages onto this; ids stay stable across frames so
/// selection, menus and the viewer can key on them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MediaId(pub u64);

/// What one gallery item is. Document and link payloads ride
/// the variant because only their rows read them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaKind {
    /// A photo.
    Photo,
    /// A video with its duration in whole seconds.
    Video {
        /// Duration in seconds, for the cell label and seek bar.
        duration_secs: u32,
    },
    /// A GIF already on this device. Never fetched from a
    /// remote provider.
    Gif {
        /// Duration in seconds; zero for a still loop label.
        duration_secs: u32,
    },
    /// A sticker.
    Sticker,
    /// A document row.
    Document {
        /// File name as shared.
        name: String,
        /// Size in bytes when the wire stated one,
        /// formatted at render; `None` paints no size
        /// rather than an invented zero.
        size_bytes: Option<u64>,
        /// Page count when the document carries one.
        page_count: Option<u32>,
    },
    /// A shared link row.
    Link {
        /// The URL as shared; opened through the system opener.
        url: String,
        /// Preview title, empty when no preview resolved.
        title: String,
    },
}

impl MediaKind {
    /// Short kind label for accessibility and tile captions.
    #[must_use]
    pub fn label(&self, locale: Locale) -> &'static str {
        i18n::t(
            match self {
                Self::Photo => "message.photo",
                Self::Video { .. } => "message.video",
                Self::Gif { .. } => "message.gif",
                Self::Sticker => "stickers.sticker",
                Self::Document { .. } => "message.document",
                Self::Link { .. } => "event.link",
            },
            locale,
        )
    }

    /// Whether the viewer overlay can open this kind. Documents
    /// download and links open externally, like the egui
    /// gallery; they never enter the viewer.
    #[must_use]
    pub const fn viewable(&self) -> bool {
        matches!(self, Self::Photo | Self::Video { .. } | Self::Gif { .. } | Self::Sticker)
    }

    /// Duration for the seek bar, when the kind has one.
    #[must_use]
    pub const fn duration_secs(&self) -> Option<u32> {
        match self {
            Self::Video { duration_secs } | Self::Gif { duration_secs } => Some(*duration_secs),
            _ => None,
        }
    }
}

/// Where one item's pixels stand. The caller resolves this
/// from the download and decode pipeline; the tile paints the
/// honest state instead of pretending content exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LoadState {
    /// Pixels resolved; paint the thumbnail or full image.
    #[default]
    Ready,
    /// Fetch or decode in flight.
    Loading,
    /// The load failed; the tile says so and offers a retry
    /// through the item menu's Download row.
    Failed,
    /// Not downloaded yet; the tile offers the download.
    NotDownloaded,
}

/// A link one gallery item carries beside its own kind:
/// a photo or document whose caption states a URL stands
/// on the Links tab too, the core gallery rule, without
/// becoming a second item for the same message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaLink {
    /// The URL as shared; opened through the system opener.
    pub url: String,
    /// Preview title, empty when no preview resolved.
    pub title: String,
}

/// One gallery item, caller-resolved. `thumb` and `full` are
/// GPUI image sources (a `PathBuf` for local files, an
/// `Arc<Image>` for encoded bytes, a URL string only for
/// genuinely remote media). View-once items must arrive with
/// both sources `None`: their content is never painted here.
#[derive(Clone)]
pub struct MediaItem {
    /// Stable id, the backend message id.
    pub id: MediaId,
    /// Owning chat, for the global gallery's scope filter and
    /// Show in chat. `None` only for items with no chat, which
    /// the global gallery still lists.
    pub chat: Option<ChatId>,
    /// Chat name line, shown in the global gallery only.
    pub chat_name: String,
    /// Sender line ("You" for own media, caller-resolved).
    pub sender: String,
    /// Date label beside the sender, caller-formatted.
    pub date_label: String,
    /// Caption text; empty hides the caption line.
    pub caption: String,
    /// What the item is.
    pub kind: MediaKind,
    /// A link the message carries beside its kind (a
    /// caption URL, an attached preview); the Links tab
    /// and Copy link read it. A pure link item carries
    /// the same pair in its kind instead.
    pub link: Option<MediaLink>,
    /// Thumbnail source for grid tiles and the viewer strip.
    pub thumb: Option<ImageSource>,
    /// Full-size source for the viewer; falls back to `thumb`.
    pub full: Option<ImageSource>,
    /// Pixel state for the tile and viewer placeholders.
    pub load: LoadState,
    /// Download progress in `0.0..=1.0` while downloading.
    pub progress: Option<f32>,
    /// Starred in its chat.
    pub starred: bool,
    /// View-once: placeholder tile, no forward, no download.
    pub view_once: bool,
    /// Sent by me; drives the Delete row outside channels.
    pub mine: bool,
    /// The item's own chat is a channel. The global
    /// gallery mixes chats, so this standing rides the
    /// item itself: a channel post standing in the
    /// global gallery keeps the channel gating (no
    /// forward, no star, delete only for mine) instead
    /// of borrowing the scope's, the egui gallery menu
    /// rule read against the message's own chat.
    pub in_channel: bool,
}

// `ImageSource` has no `Debug`; report only whether a source
// is present so the item keeps a usable `Debug` for callers.
impl std::fmt::Debug for MediaItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MediaItem")
            .field("id", &self.id)
            .field("chat", &self.chat)
            .field("chat_name", &self.chat_name)
            .field("sender", &self.sender)
            .field("date_label", &self.date_label)
            .field("caption", &self.caption)
            .field("kind", &self.kind)
            .field("link", &self.link)
            .field("thumb", &self.thumb.as_ref().map(|_| "<image>"))
            .field("full", &self.full.as_ref().map(|_| "<image>"))
            .field("load", &self.load)
            .field("progress", &self.progress)
            .field("starred", &self.starred)
            .field("view_once", &self.view_once)
            .field("mine", &self.mine)
            .field("in_channel", &self.in_channel)
            .finish()
    }
}

impl MediaItem {
    /// A ready photo with no caption; set the rest as needed.
    #[must_use]
    pub fn photo(id: u64, sender: impl Into<String>, date_label: impl Into<String>) -> Self {
        Self {
            id: MediaId(id),
            chat: None,
            chat_name: String::new(),
            sender: sender.into(),
            date_label: date_label.into(),
            caption: String::new(),
            kind: MediaKind::Photo,
            link: None,
            thumb: None,
            full: None,
            load: LoadState::Ready,
            progress: None,
            starred: false,
            view_once: false,
            mine: false,
            in_channel: false,
        }
    }

    /// The source the viewer paints, full size when resolved.
    #[must_use]
    pub fn viewer_source(&self) -> Option<&ImageSource> {
        if self.view_once {
            return None;
        }
        self.full.as_ref().or(self.thumb.as_ref())
    }

    /// The source a grid tile or viewer-strip cell paints:
    /// the thumbnail when one resolved, else the full image
    /// cover-cropped into the cell. A caller that resolved
    /// only full-size pixels (the model thumbnail path
    /// below) must not leave the tile a placeholder while
    /// the viewer paints the same item.
    #[must_use]
    pub fn tile_source(&self) -> Option<&ImageSource> {
        if self.view_once {
            return None;
        }
        self.thumb.as_ref().or(self.full.as_ref())
    }

    /// Resolve this item's pixels from encoded photo bytes,
    /// the model shape (`photo_thumbnail` on the wire, the
    /// shared `PhotoBytes` in the port model): the format is
    /// sniffed from the magic bytes through the one shared
    /// sniffer, never assumed from the caller. Sniffed bytes
    /// stand as both thumbnail and full source (the tile
    /// cover-crops, the viewer contains) and the item is
    /// [`LoadState::Ready`]; bytes no known format claims
    /// clear both sources and read [`LoadState::Failed`],
    /// so the tile says so instead of painting a broken
    /// image; `None` clears both and reads
    /// [`LoadState::NotDownloaded`]. View-once items never
    /// store a source here, whatever bytes arrive: their
    /// content is never painted on this surface.
    pub fn set_photo_bytes(&mut self, bytes: Option<&[u8]>) {
        self.progress = None;
        if self.view_once {
            self.thumb = None;
            self.full = None;
            return;
        }
        match bytes {
            Some(bytes) => match crate::avatar::media_source(bytes) {
                Some(source) => {
                    self.thumb = Some(source.clone());
                    self.full = Some(source);
                    self.load = LoadState::Ready;
                }
                None => {
                    self.thumb = None;
                    self.full = None;
                    self.load = LoadState::Failed;
                }
            },
            None => {
                self.thumb = None;
                self.full = None;
                self.load = LoadState::NotDownloaded;
            }
        }
    }

    /// [`set_photo_bytes`](Self::set_photo_bytes) as a
    /// builder, for the caller mapping model messages into
    /// gallery items in one expression.
    #[must_use]
    pub fn with_photo_bytes(mut self, bytes: Option<&[u8]>) -> Self {
        self.set_photo_bytes(bytes);
        self
    }

    /// Take this item's pixels and view-once flag from
    /// the port message it was mapped from: the same
    /// `media_bytes` the conversation tile and the
    /// drawer gallery paint, thumbnail first and full
    /// pixels once the fetch upgraded them. Only the
    /// image kinds resolve pixels here; a document's
    /// preview bytes stay on the message, because its
    /// gallery row paints no tile and must not read as
    /// a failed photo load. View-once items store no
    /// source, whatever the message carries.
    pub fn apply_message_media(&mut self, message: &Message) {
        self.view_once = message.view_once;
        if matches!(
            self.kind,
            MediaKind::Photo | MediaKind::Video { .. } | MediaKind::Sticker | MediaKind::Gif { .. }
        ) {
            self.set_photo_bytes(message.paintable_media_bytes().map(|bytes| &bytes[..]));
        } else if self.view_once {
            self.thumb = None;
            self.full = None;
        }
    }

    /// Whether this item answers a gallery search query. The
    /// caller lowercases nothing; matching is case-insensitive
    /// over caption, sender, chat, file name and link text.
    #[must_use]
    pub fn matches_query(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        let mut haystacks = vec![&self.caption, &self.sender, &self.chat_name];
        match &self.kind {
            MediaKind::Document { name, .. } => haystacks.push(name),
            MediaKind::Link { url, title } => {
                haystacks.push(url);
                haystacks.push(title);
            }
            _ => {}
        }
        if let Some(link) = &self.link {
            haystacks.push(&link.url);
            haystacks.push(&link.title);
        }
        haystacks.iter().any(|text| text.to_lowercase().contains(&query))
    }

    /// The link this item carries, from its kind or beside
    /// it; view-once content surfaces no link.
    #[must_use]
    pub fn link_payload(&self) -> Option<(&str, &str)> {
        if self.view_once {
            return None;
        }
        match &self.kind {
            MediaKind::Link { url, title } => Some((url, title)),
            _ => self.link.as_ref().map(|link| (link.url.as_str(), link.title.as_str())),
        }
    }
}

/// Where opening one gallery item lands. Viewable kinds
/// enter the viewer; documents download and links open
/// through the system opener, the egui gallery's paths;
/// view-once media is never painted here, so opening it
/// locates the message in its chat instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenRoute {
    /// Open the viewer overlay on the item.
    Viewer,
    /// Download the document through the port.
    Download,
    /// Open the link through the system opener.
    OpenLink(String),
    /// Locate the message in its chat (view-once).
    LocateInChat,
}

/// The open route for one item, by kind and view-once flag.
#[must_use]
pub fn open_route(item: &MediaItem) -> OpenRoute {
    if item.view_once {
        return OpenRoute::LocateInChat;
    }
    match &item.kind {
        MediaKind::Photo | MediaKind::Video { .. } | MediaKind::Gif { .. } | MediaKind::Sticker => {
            OpenRoute::Viewer
        }
        MediaKind::Document { .. } => OpenRoute::Download,
        MediaKind::Link { url, .. } => OpenRoute::OpenLink(url.clone()),
    }
}

/// The open route for an item tapped on one tab: on the
/// Links tab the carried link opens, even when the item
/// itself is a photo or document whose caption stated
/// it; every other tab follows the kind.
#[must_use]
pub fn open_route_on_tab(item: &MediaItem, tab: GalleryTab) -> OpenRoute {
    if tab == GalleryTab::Links {
        if let Some((url, _)) = item.link_payload() {
            return OpenRoute::OpenLink(url.to_owned());
        }
    }
    open_route(item)
}

/// Format a duration the way video cells and the seek bar
/// print it: `m:ss`, or `h:mm:ss` past an hour.
#[must_use]
pub fn format_duration(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Format a byte count for document rows, one decimal past
/// kilobytes, the egui document row's treatment.
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// The host part of a URL for link rows without a preview
/// title, scheme and path stripped.
#[must_use]
pub fn link_host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

// ----------------------------------------------------------------
// Gallery state
// ----------------------------------------------------------------

/// Which gallery stands open: every chat's media, or one
/// chat's. The per-chat gallery is the info dock's media page
/// grown to full width; the global one adds the chat line to
/// each item and keeps Show in chat meaningful.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum GalleryScope {
    /// Media from all chats.
    #[default]
    Global,
    /// Media from one chat.
    Chat {
        /// The chat whose media stands open.
        chat: ChatId,
        /// Chat name for the header.
        title: String,
    },
}

impl GalleryScope {
    /// Header title for the scope.
    #[must_use]
    pub fn title(&self, locale: Locale) -> &str {
        match self {
            Self::Global => i18n::t("profile.counts_media", locale),
            Self::Chat { title, .. } => title,
        }
    }

    /// Whether an item belongs to this scope.
    #[must_use]
    pub fn contains(&self, item: &MediaItem) -> bool {
        match self {
            Self::Global => true,
            Self::Chat { chat, .. } => item.chat == Some(*chat),
        }
    }

    /// Cache id for this scope's thumbnail cache. One cache
    /// per scope, so closing a gallery drops its thumbnails.
    #[must_use]
    pub const fn cache_id(&self) -> &'static str {
        match self {
            Self::Global => "media-gallery-global",
            Self::Chat { .. } => "media-gallery-chat",
        }
    }
}

/// One gallery tab. Photos and videos split, unlike the dock's
/// combined Media tab, because the full gallery is where a
/// long video list would otherwise bury the photos; documents
/// and links keep their native list rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GalleryTab {
    /// Photos, stickers and GIFs grid.
    #[default]
    Photos,
    /// Videos grid.
    Videos,
    /// Documents list.
    Documents,
    /// Links list.
    Links,
}

impl GalleryTab {
    /// All tabs in display order.
    pub const ALL: [Self; 4] = [Self::Photos, Self::Videos, Self::Documents, Self::Links];

    /// Tab label.
    #[must_use]
    pub fn label(self, locale: Locale) -> &'static str {
        i18n::t(
            match self {
                Self::Photos => "gallery.tab_photos",
                Self::Videos => "gallery.tab_videos",
                Self::Documents => "gallery.tab_documents",
                Self::Links => "gallery.tab_links",
            },
            locale,
        )
    }

    /// Whether a kind belongs on this tab.
    #[must_use]
    pub const fn matches(self, kind: &MediaKind) -> bool {
        match self {
            Self::Photos => {
                matches!(kind, MediaKind::Photo | MediaKind::Sticker | MediaKind::Gif { .. })
            }
            Self::Videos => matches!(kind, MediaKind::Video { .. }),
            Self::Documents => matches!(kind, MediaKind::Document { .. }),
            Self::Links => matches!(kind, MediaKind::Link { .. }),
        }
    }

    /// Whether an item belongs on this tab. A photo or
    /// document carrying a caption link belongs on Links
    /// beside its own tab, the core counts rule; the
    /// kind-only [`matches`](Self::matches) cannot see it.
    #[must_use]
    pub fn matches_item(self, item: &MediaItem) -> bool {
        match self {
            Self::Links => item.link_payload().is_some(),
            _ => self.matches(&item.kind),
        }
    }

    /// Whether this tab paints the square grid or list rows.
    #[must_use]
    pub const fn is_grid(self) -> bool {
        matches!(self, Self::Photos | Self::Videos)
    }

    /// Empty-state pair (title, caption) for a tab with no
    /// items, scope-aware so the global gallery never claims
    /// "this chat".
    #[must_use]
    pub fn empty(self, global: bool, locale: Locale) -> (&'static str, &'static str) {
        let (title, body) = match (self, global) {
            (Self::Photos, true) => {
                ("gallery.empty_photos_title", "gallery.empty_photos_global_body")
            }
            (Self::Photos, false) => ("gallery.empty_photos_title", "gallery.empty_photos_body"),
            (Self::Videos, true) => {
                ("gallery.empty_videos_title", "gallery.empty_videos_global_body")
            }
            (Self::Videos, false) => ("gallery.empty_videos_title", "gallery.empty_videos_body"),
            (Self::Documents, true) => {
                ("profile.gallery_docs_empty", "gallery.empty_docs_global_body")
            }
            (Self::Documents, false) => {
                ("profile.gallery_docs_empty", "profile.gallery_docs_empty_body")
            }
            (Self::Links, true) => {
                ("profile.gallery_links_empty", "gallery.empty_links_global_body")
            }
            (Self::Links, false) => {
                ("profile.gallery_links_empty", "profile.gallery_links_empty_body")
            }
        };
        (i18n::t(title, locale), i18n::t(body, locale))
    }
}

/// Per-tab counts for the tab strip, computed from the loaded
/// items in scope, before the search query narrows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TabCounts {
    /// Photos, stickers and GIFs.
    pub photos: usize,
    /// Videos.
    pub videos: usize,
    /// Documents.
    pub documents: usize,
    /// Links.
    pub links: usize,
}

impl TabCounts {
    /// The count behind one tab.
    #[must_use]
    pub const fn of(self, tab: GalleryTab) -> usize {
        match tab {
            GalleryTab::Photos => self.photos,
            GalleryTab::Videos => self.videos,
            GalleryTab::Documents => self.documents,
            GalleryTab::Links => self.links,
        }
    }

    /// Every item in scope.
    #[must_use]
    pub const fn total(self) -> usize {
        self.photos + self.videos + self.documents + self.links
    }
}

/// One row of an item's context menu, in native order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemAction {
    /// Open in the viewer, or through the kind's own path.
    Open,
    /// Forward to another chat.
    Forward,
    /// Star or unstar; the label follows the item.
    ToggleStar,
    /// Download the media or document.
    Download,
    /// Copy the link URL, link rows only.
    CopyLink,
    /// Locate the message in its conversation.
    ShowInChat,
    /// Delete, destructive tail.
    Delete,
}

impl ItemAction {
    /// Row label; the star row flips with the item.
    #[must_use]
    pub fn label(self, starred: bool, locale: Locale) -> &'static str {
        i18n::t(
            match self {
                Self::Open => "common.open",
                Self::Forward => "gallery.forward",
                Self::ToggleStar => {
                    if starred {
                        "menu.unstar"
                    } else {
                        "menu.star"
                    }
                }
                Self::Download => "menu.save_to_device",
                Self::CopyLink => "profile.copy_link",
                Self::ShowInChat => "profile.gallery_show_in_chat",
                Self::Delete => "common.delete",
            },
            locale,
        )
    }

    /// Whether the row wears the danger ink.
    #[must_use]
    pub const fn danger(self) -> bool {
        matches!(self, Self::Delete)
    }
}

/// Whether one item may be forwarded from the
/// gallery: view-once is never forwarded and channels
/// carry no forward, the egui gallery menu rule. The
/// item menu, the viewer header and the selection
/// forward all read this one gate, so no door
/// forwards what another hides.
#[must_use]
pub const fn forward_eligible(item: &MediaItem) -> bool {
    !item.view_once && !item.in_channel
}

/// Whether one item may be starred from the gallery
/// item menu: channels carry no star. The viewer
/// header paints the star stricter still, never over
/// a view-once stage.
#[must_use]
pub const fn star_eligible(item: &MediaItem) -> bool {
    !item.in_channel
}

/// Whether one item may be downloaded from the
/// gallery: view-once is never downloaded, the egui
/// gallery menu rule.
#[must_use]
pub const fn download_eligible(item: &MediaItem) -> bool {
    !item.view_once
}

/// Whether one item may be deleted from the gallery at
/// all: mine anywhere, anyone's outside channels, the
/// egui gallery menu rule. The item menu, the viewer
/// overflow and the selection delete all read this one
/// gate, so no door deletes what another hides.
#[must_use]
pub const fn delete_eligible(item: &MediaItem) -> bool {
    item.mine || !item.in_channel
}

/// Which menu rows one item offers, the egui gallery's gating:
/// view-once is never forwarded or downloaded, channels carry
/// no forward, star or delete-for-me, and Delete shows only
/// when a delete form applies (mine anywhere, anyone's
/// outside channels). The channel standing is the item's
/// own, so a channel post in the global gallery gates
/// exactly as it does in its channel scope.
#[must_use]
pub fn item_menu_rows(item: &MediaItem) -> Vec<ItemAction> {
    let mut rows = vec![ItemAction::Open];
    if forward_eligible(item) {
        rows.push(ItemAction::Forward);
    }
    if star_eligible(item) {
        rows.push(ItemAction::ToggleStar);
    }
    if download_eligible(item) {
        rows.push(ItemAction::Download);
    }
    if item.link_payload().is_some() {
        rows.push(ItemAction::CopyLink);
    }
    rows.push(ItemAction::ShowInChat);
    if delete_eligible(item) {
        rows.push(ItemAction::Delete);
    }
    rows
}

/// One row of the viewer's overflow menu, the egui
/// viewer's sheet under its top bar: message info and
/// delete for me, the remaining real per-message actions
/// the header icons do not already carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViewerOverflow {
    /// The message's receipt panel.
    MessageInfo,
    /// Delete the message for me.
    DeleteForMe,
}

impl ViewerOverflow {
    /// Row label, the egui sheet's wording.
    #[must_use]
    pub fn label(self, locale: Locale) -> &'static str {
        i18n::t(
            match self {
                Self::MessageInfo => "menu.message_info",
                Self::DeleteForMe => "menu.delete_for_me",
            },
            locale,
        )
    }
}

/// Which overflow rows the viewer offers one item.
/// Message info reads my own message's receipts, so it
/// stands only on mine outside a channel, the message
/// menu's gate; delete for me follows the item menu's
/// delete rule (mine anywhere, anyone's outside
/// channels). An empty list paints no overflow button
/// at all rather than a sheet with nothing in it.
#[must_use]
pub fn viewer_overflow_rows(item: &MediaItem) -> Vec<ViewerOverflow> {
    let mut rows = Vec::new();
    if item.mine && !item.in_channel {
        rows.push(ViewerOverflow::MessageInfo);
    }
    if delete_eligible(item) {
        rows.push(ViewerOverflow::DeleteForMe);
    }
    rows
}

/// Viewer overlay state: which item stands open and how it is
/// being watched. Navigation walks the viewable items the
/// caller passes, in gallery order, and stops at both ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewerState {
    /// The item on stage.
    pub current: MediaId,
    /// Photo zoom factor, `0.25..=4.0`, 1 is fit.
    pub zoom: f32,
    /// Header and footer chrome visible.
    pub chrome: bool,
    /// The header overflow sheet stands open. Stepping
    /// to another item closes it, so its rows never act
    /// on a neighbour of the item they opened over.
    pub overflow_open: bool,
    /// The window is fullscreen, as the shell reads it
    /// from the platform; the shell owns the change and
    /// keeps this in step with the real window.
    pub fullscreen: bool,
}

impl ViewerState {
    /// Open the viewer on one item, paused at the start.
    #[must_use]
    pub const fn open(current: MediaId) -> Self {
        Self { current, zoom: 1.0, chrome: true, overflow_open: false, fullscreen: false }
    }

    /// Position of the current item in a viewable id list.
    #[must_use]
    pub fn position_in(&self, viewable: &[MediaId]) -> Option<usize> {
        viewable.iter().position(|id| *id == self.current)
    }

    /// Step to the previous viewable item; `false` at the start.
    pub fn previous(&mut self, viewable: &[MediaId]) -> bool {
        self.step(viewable, -1)
    }

    /// Step to the next viewable item; `false` at the end.
    pub fn next(&mut self, viewable: &[MediaId]) -> bool {
        self.step(viewable, 1)
    }

    fn step(&mut self, viewable: &[MediaId], delta: isize) -> bool {
        let Some(index) = self.position_in(viewable) else { return false };
        let target = index as isize + delta;
        if target < 0 || target as usize >= viewable.len() {
            return false;
        }
        self.current = viewable[target as usize];
        self.zoom = 1.0;
        self.overflow_open = false;
        true
    }

    /// Whether a previous item exists in the list.
    #[must_use]
    pub fn has_previous(&self, viewable: &[MediaId]) -> bool {
        self.position_in(viewable).is_some_and(|index| index > 0)
    }

    /// Whether a next item exists in the list.
    #[must_use]
    pub fn has_next(&self, viewable: &[MediaId]) -> bool {
        self.position_in(viewable).is_some_and(|index| index + 1 < viewable.len())
    }

    /// Zoom one step in, clamped.
    pub fn zoom_in(&mut self) {
        self.zoom = (self.zoom * 1.25).clamp(0.25, 4.0);
    }

    /// Zoom one step out, clamped.
    pub fn zoom_out(&mut self) {
        self.zoom = (self.zoom / 1.25).clamp(0.25, 4.0);
    }

    /// Keyboard for the overlay: arrows walk, Escape asks
    /// to close. Returns whether the key was consumed;
    /// Escape and Activate return `false` so the caller
    /// closes or toggles the real player through its own
    /// action path.
    pub fn handle_key(&mut self, key: NavKey, viewable: &[MediaId]) -> bool {
        match key {
            NavKey::Left => self.previous(viewable),
            NavKey::Right => self.next(viewable),
            _ => false,
        }
    }
}

/// Gallery state the caller entity owns: scope, tab, search,
/// selection, the open item menu and the viewer. Items stay
/// with the caller and are passed to each call, so the list
/// can be rebuilt per frame without stale copies.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GalleryState {
    /// Global or one chat.
    pub scope: GalleryScope,
    /// Open tab.
    pub tab: GalleryTab,
    /// Search query, edited through the caller's text field.
    pub query: String,
    /// Selection mode: cells toggle instead of opening.
    pub selecting: bool,
    /// Selected item ids in selection mode.
    pub selection: BTreeSet<MediaId>,
    /// The selection delete stands armed: the first tap
    /// on Delete only arms it and the bar names the
    /// confirmation, the conversation selection rule, so
    /// a stray tap never deletes a picked set. Any change
    /// to the pick disarms it.
    pub delete_armed: bool,
    /// Item whose context menu stands open.
    pub menu_for: Option<MediaId>,
    /// Viewer overlay, when open.
    pub viewer: Option<ViewerState>,
    /// Grid row window past the virtualization line; the
    /// chunked rows are uniform, so `uniform_list` owns it.
    pub grid_scroll: crate::r#virtual::ListScroll,
    /// Document and link row window past the line; row
    /// heights vary with their text, so the variable list
    /// owns it.
    pub rows_scroll: crate::r#virtual::VariableScroll,
    /// Standing scroll below the virtualization line,
    /// keyed by the same gallery identity so another
    /// scope, tab or query opens at the top at any count.
    pub standing_scroll: crate::r#virtual::StandingScroll,
}

impl GalleryState {
    /// A global gallery on the photos tab.
    #[must_use]
    pub fn global() -> Self {
        Self::default()
    }

    /// One chat's gallery on the photos tab.
    #[must_use]
    pub fn for_chat(chat: ChatId, title: impl Into<String>) -> Self {
        Self { scope: GalleryScope::Chat { chat, title: title.into() }, ..Self::default() }
    }

    /// Items in scope on the open tab answering the query, in
    /// caller order (newest first, the gallery's order).
    #[must_use]
    pub fn visible<'a>(&self, items: &'a [MediaItem]) -> Vec<&'a MediaItem> {
        items
            .iter()
            .filter(|item| self.scope.contains(item))
            .filter(|item| self.tab.matches_item(item))
            .filter(|item| item.matches_query(&self.query))
            .collect()
    }

    /// Per-tab counts in scope, before the query.
    #[must_use]
    pub fn counts(&self, items: &[MediaItem]) -> TabCounts {
        let mut counts = TabCounts::default();
        for item in items.iter().filter(|item| self.scope.contains(item)) {
            match item.kind {
                MediaKind::Photo | MediaKind::Sticker | MediaKind::Gif { .. } => counts.photos += 1,
                MediaKind::Video { .. } => counts.videos += 1,
                MediaKind::Document { .. } => counts.documents += 1,
                MediaKind::Link { .. } => counts.links += 1,
            }
            // A carried link counts beside the kind, so
            // the tab strip promises the row the Links
            // tab paints for a captioned photo.
            if !matches!(item.kind, MediaKind::Link { .. }) && item.link_payload().is_some() {
                counts.links += 1;
            }
        }
        counts
    }

    /// Viewable item ids in scope, gallery order, for viewer
    /// navigation. The tab and query do not narrow the walk:
    /// the viewer walks everything viewable in scope, like the
    /// native viewer opened from one cell.
    #[must_use]
    pub fn viewable_ids(&self, items: &[MediaItem]) -> Vec<MediaId> {
        items
            .iter()
            .filter(|item| self.scope.contains(item))
            .filter(|item| item.kind.viewable() && !item.view_once)
            .map(|item| item.id)
            .collect()
    }

    /// Switch tab; selection and menu close with the switch so
    /// a stale selection never acts on a hidden tab.
    pub fn set_tab(&mut self, tab: GalleryTab) {
        self.tab = tab;
        self.menu_for = None;
        self.clear_selection();
    }

    /// Enter or leave selection mode. Leaving clears.
    pub fn set_selecting(&mut self, selecting: bool) {
        self.selecting = selecting;
        self.delete_armed = false;
        if !selecting {
            self.selection.clear();
        }
    }

    /// Toggle one item in the selection, entering selection
    /// mode when the first item is picked.
    pub fn toggle_select(&mut self, id: MediaId) {
        self.selecting = true;
        self.delete_armed = false;
        if !self.selection.remove(&id) {
            self.selection.insert(id);
        }
    }

    /// Select every currently visible item.
    pub fn select_all_visible(&mut self, items: &[MediaItem]) {
        self.selecting = true;
        self.delete_armed = false;
        self.selection = self.visible(items).iter().map(|item| item.id).collect();
    }

    /// Drop the selection and leave selection mode.
    pub fn clear_selection(&mut self) {
        self.selecting = false;
        self.selection.clear();
        self.delete_armed = false;
    }

    /// Open the viewer on an item when its kind is viewable
    /// and not view-once; `false` when the caller should run
    /// the kind's own path instead (download, system opener,
    /// locate in chat for view-once).
    pub fn open_viewer(&mut self, item: &MediaItem) -> bool {
        if !item.kind.viewable() || item.view_once {
            return false;
        }
        self.menu_for = None;
        self.viewer = Some(ViewerState::open(item.id));
        true
    }

    /// Close the viewer overlay.
    pub fn close_viewer(&mut self) {
        self.viewer = None;
    }

    /// Escape unwinds one layer at a time: menu, then viewer,
    /// then selection. Returns whether a layer closed.
    pub fn escape(&mut self) -> bool {
        if self.menu_for.take().is_some() {
            return true;
        }
        if self.viewer.take().is_some() {
            return true;
        }
        if self.selecting {
            self.clear_selection();
            return true;
        }
        false
    }
}

/// What a key press on a focused gallery tile or row asks
/// for. The render helpers map each variant onto the same
/// [`MediaAction`] the pointer paths already emit, so the
/// keyboard menu is the right-click menu, not a second one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GalleryTileKey {
    /// Open (or move) the item menu onto the focused item.
    OpenItemMenu,
    /// Close the open item menu.
    CloseItemMenu,
    /// Close the viewer overlay.
    CloseViewer,
    /// Leave selection mode, clearing the selection.
    ClearSelection,
}

/// Whether a keystroke is the platform item-menu key: the
/// Menu (context menu) key, or Shift+F10 where the keyboard
/// has no Menu key. Control, Alt and platform chords never
/// count, so an application shortcut cannot open the menu by
/// accident; Shift alone is the F10 chord itself and is
/// harmless beside the Menu key.
#[must_use]
pub fn is_item_menu_key(key: &str, shift: bool, control: bool, alt: bool, platform: bool) -> bool {
    if control || alt || platform {
        return false;
    }
    match key {
        // GPUI names the Menu key after the platform event;
        // accept both spellings its backends report.
        "menu" | "contextmenu" => true,
        "f10" => shift,
        _ => false,
    }
}

/// Keyboard for one focused gallery tile or row. The menu
/// key opens the item menu on the focused item unless the
/// viewer covers the gallery. Escape unwinds the same
/// layers in the same order as [`GalleryState::escape`]:
/// menu, then viewer, then selection. A focused tile needs
/// its own Escape because the shell root handler only runs
/// while the shell itself holds focus.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn gallery_tile_key(
    key: &str,
    shift: bool,
    control: bool,
    alt: bool,
    platform: bool,
    menu_open: bool,
    viewer_open: bool,
    selecting: bool,
) -> Option<GalleryTileKey> {
    if key == "escape" && !control && !alt && !platform {
        if menu_open {
            return Some(GalleryTileKey::CloseItemMenu);
        }
        if viewer_open {
            return Some(GalleryTileKey::CloseViewer);
        }
        if selecting {
            return Some(GalleryTileKey::ClearSelection);
        }
        return None;
    }
    if !viewer_open && is_item_menu_key(key, shift, control, alt, platform) {
        return Some(GalleryTileKey::OpenItemMenu);
    }
    None
}

// ----------------------------------------------------------------
// Attach picker state
// ----------------------------------------------------------------

/// One attach menu row, in the egui menu's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttachKind {
    /// Photo & video file picker.
    PhotoVideo,
    /// Document file picker.
    Document,
    /// Camera capture.
    Camera,
    /// Audio file picker.
    Audio,
    /// Location picker.
    Location,
    /// Contact picker.
    Contact,
    /// Poll creation.
    Poll,
    /// Event creation.
    Event,
}

impl AttachKind {
    /// All rows in menu order.
    pub const ALL: [Self; 8] = [
        Self::PhotoVideo,
        Self::Document,
        Self::Camera,
        Self::Audio,
        Self::Location,
        Self::Contact,
        Self::Poll,
        Self::Event,
    ];

    /// Row label, the egui attach strings.
    #[must_use]
    pub fn label(self, locale: Locale) -> &'static str {
        i18n::t(
            match self {
                Self::PhotoVideo => "attach.photo_video",
                Self::Document => "attach.document",
                Self::Camera => "attach.camera",
                Self::Audio => "attach.audio",
                Self::Location => "attach.location",
                Self::Contact => "attach.contact",
                Self::Poll => "attach.poll",
                Self::Event => "attach.event",
            },
            locale,
        )
    }

    /// The vector icon the attach row paints, the native
    /// attach vocabulary.
    #[must_use]
    pub const fn icon(self) -> Icon {
        match self {
            Self::PhotoVideo => Icon::Image,
            Self::Document => Icon::Document,
            Self::Camera => Icon::PhotoCamera,
            Self::Audio => Icon::Headphones,
            Self::Location => Icon::LocationOn,
            Self::Contact => Icon::Person,
            Self::Poll => Icon::Poll,
            Self::Event => Icon::CalendarMonth,
        }
    }

    /// Rows a channel disables: location, contact and
    /// event posts have no channel command behind them,
    /// the egui attach menu's channel rule. Media,
    /// documents, camera, audio and polls stay.
    pub const CHANNEL_DISABLED: [Self; 3] = [Self::Location, Self::Contact, Self::Event];

    /// Whether picking this row opens a picker in this module
    /// rather than a platform file or camera dialog.
    #[must_use]
    pub const fn opens_picker(self) -> bool {
        matches!(self, Self::Location | Self::Contact | Self::Poll | Self::Event)
    }
}

/// Attach menu state: open plus the keyboard highlight.
/// Disabled rows (no camera, a channel without polls) are
/// caller-supplied per render and skipped by navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AttachState {
    /// Whether the menu stands open.
    pub open: bool,
    /// Highlighted row index into [`AttachKind::ALL`].
    pub highlighted: Option<usize>,
}

impl AttachState {
    /// Open with the first enabled row highlighted.
    pub fn open_first(&mut self, disabled: &[AttachKind]) {
        self.open = true;
        self.highlighted = AttachKind::ALL.iter().position(|kind| !disabled.contains(kind));
    }

    /// Close and drop the highlight.
    pub fn close(&mut self) {
        self.open = false;
        self.highlighted = None;
    }

    /// Keyboard for the menu. Activate returns the picked
    /// kind and closes; Escape closes with no pick.
    pub fn handle_key(&mut self, key: NavKey, disabled: &[AttachKind]) -> Option<AttachKind> {
        if !self.open {
            return None;
        }
        match key {
            NavKey::Down => self.step(disabled, 1),
            NavKey::Up => self.step(disabled, -1),
            NavKey::Activate => {
                let picked = self
                    .highlighted
                    .and_then(|index| AttachKind::ALL.get(index).copied())
                    .filter(|kind| !disabled.contains(kind));
                if picked.is_some() {
                    self.close();
                }
                return picked;
            }
            NavKey::Escape => self.close(),
            _ => {}
        }
        None
    }

    fn step(&mut self, disabled: &[AttachKind], delta: isize) {
        let len = AttachKind::ALL.len() as isize;
        let mut index = self.highlighted.map_or(if delta > 0 { -1 } else { len }, |i| i as isize);
        for _ in 0..AttachKind::ALL.len() {
            index = (index + delta).rem_euclid(len);
            if !disabled.contains(&AttachKind::ALL[index as usize]) {
                self.highlighted = Some(index as usize);
                return;
            }
        }
        self.highlighted = None;
    }
}

/// What one staged attachment is, for its tray tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StagedKind {
    /// A photo.
    Photo,
    /// A video.
    Video,
    /// A GIF; never offered the photo editor, it would flatten.
    Gif,
    /// A document.
    Document,
    /// An audio file.
    Audio,
}

impl StagedKind {
    /// Tile label.
    #[must_use]
    pub fn label(self, locale: Locale) -> &'static str {
        i18n::t(
            match self {
                Self::Photo => "message.photo",
                Self::Video => "message.video",
                Self::Gif => "message.gif",
                Self::Document => "message.document",
                Self::Audio => "attach.audio",
            },
            locale,
        )
    }
}

/// One file staged for sending, caller-resolved from the file
/// picker, paste or drop. Bytes stay with the caller.
#[derive(Clone)]
pub struct StagedItem {
    /// Stable staging id.
    pub id: u64,
    /// File name.
    pub name: String,
    /// What it is.
    pub kind: StagedKind,
    /// Thumbnail for photo, video and GIF tiles.
    pub thumb: Option<ImageSource>,
    /// Size label, caller-formatted.
    pub size_label: String,
    /// View-once armed for this item.
    pub view_once: bool,
    /// Send in HD quality: off sends standard quality,
    /// capped at 1600 px. Only an editable photo reads
    /// it; a GIF is never capped. The tray chip and the
    /// editor chip flip the same choice, the egui stage
    /// rule.
    pub hd: bool,
}

impl std::fmt::Debug for StagedItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StagedItem")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("thumb", &self.thumb.as_ref().map(|_| "<image>"))
            .field("size_label", &self.size_label)
            .field("view_once", &self.view_once)
            .field("hd", &self.hd)
            .finish()
    }
}

/// Whether a staged item offers the photo editor: a
/// staged photo that is not a GIF. The tray kind already
/// separates GIFs from photos, so the photo kind alone
/// decides; a file that fails to decode is refused at
/// open with an honest notice, the egui rule.
#[must_use]
pub fn staged_photo_editable(item: &StagedItem) -> bool {
    item.kind == StagedKind::Photo
}

/// One keyboard focus stop the staged tray paints, in
/// painted order: the shell registry walks these while
/// the tray stands and Enter and Space dispatch
/// `action`, the same action the control's click fires.
/// Every tray control is a stop, not mouse-only paint:
/// the tile controls, then the caption field, the
/// view-once toggle when it stands, and Send, the egui
/// tray's focusable tile, badge, caption field,
/// view-once toggle and send disc.
#[derive(Debug, Clone, PartialEq)]
pub struct StagedFocusStop {
    /// Stable stop id, the element's own id key.
    pub id: String,
    /// Accessible name for the registry.
    pub label: String,
    /// What Enter and Space dispatch.
    pub action: MediaAction,
}

/// The Send control's word for `count` staged files:
/// the egui send disc's word, the count riding it for
/// an album, and the sending word while a send stands.
#[must_use]
pub fn staged_send_label(count: usize, sending: bool, locale: Locale) -> String {
    if sending {
        i18n::t("attach.sending", locale).to_owned()
    } else if count == 1 {
        i18n::t("common.send", locale).to_owned()
    } else {
        format!("{} {count}", i18n::t("common.send", locale))
    }
}

/// The tray's focus stops in painted order, per tile:
/// the edit surface of an editable photo, its remove
/// badge, then its HD chip, a tile that offers no
/// editor still offering its badge; then the caption
/// field, the view-once toggle when a single photo or
/// video stands, and Send. While a send stands Send
/// rests disabled and leaves the stops, the editor's
/// disabled-button rule, so Enter and Space can never
/// dispatch a second send behind the first. The tile
/// ids name the staging id, never the row index, so
/// removing a tile cannot move another tile's ring.
#[must_use]
pub fn staged_focus_stops(
    items: &[StagedItem],
    locale: Locale,
    sending: bool,
) -> Vec<StagedFocusStop> {
    let mut stops = Vec::new();
    for item in items {
        if staged_photo_editable(item) {
            stops.push(StagedFocusStop {
                id: format!("staged-edit-{}", item.id),
                label: i18n::t("composer.edit_photo", locale).to_owned(),
                action: MediaAction::EditStaged(item.id),
            });
        }
        stops.push(StagedFocusStop {
            id: format!("staged-remove-{}", item.id),
            label: i18n::t("common.remove", locale).to_owned(),
            action: MediaAction::RemoveStaged(item.id),
        });
        if staged_photo_editable(item) {
            stops.push(StagedFocusStop {
                id: format!("staged-hd-{}", item.id),
                label: i18n::t("editor.hd", locale).to_owned(),
                action: MediaAction::ToggleStagedHd(item.id),
            });
        }
    }
    if !items.is_empty() {
        stops.push(StagedFocusStop {
            id: "media-staged-caption".to_owned(),
            label: i18n::t("attach.caption_hint", locale).to_owned(),
            action: MediaAction::FocusField(FieldId::Caption),
        });
        if view_once_offered(items) {
            stops.push(StagedFocusStop {
                id: "media-staged-view-once".to_owned(),
                // The egui toggle's own accessible name,
                // the long wording; the short label is
                // only the painted row text.
                label: i18n::t("attach.view_once", locale).to_owned(),
                action: MediaAction::ToggleStagedViewOnce,
            });
        }
        if !sending {
            stops.push(StagedFocusStop {
                id: "media-staged-send".to_owned(),
                label: staged_send_label(items.len(), false, locale),
                action: MediaAction::SendStaged,
            });
        }
    }
    stops
}

/// The action Enter and Space dispatch on the tray stop
/// `id`, when that stop stands: the same action its
/// click fires. A disabled Sending control and an
/// unknown id answer nothing, so a key press behind a
/// standing send or a closed tray dispatches no send.
#[must_use]
pub fn staged_stop_action(
    items: &[StagedItem],
    locale: Locale,
    sending: bool,
    id: &str,
) -> Option<MediaAction> {
    staged_focus_stops(items, locale, sending)
        .into_iter()
        .find(|stop| stop.id == id)
        .map(|stop| stop.action)
}

thread_local! {
    /// Stops the tray under construction painted, in
    /// order, while a probe collects them. Rendering is
    /// single-threaded per window; the collector stands
    /// only for the one render call.
    static STAGED_FOCUS_STOPS: std::cell::RefCell<Option<Vec<StagedFocusStop>>> =
        const { std::cell::RefCell::new(None) };
}

/// Run one tray render collecting the focus stops it
/// paints, in painted order, deduplicated by id, so a
/// test can lock the painted order against
/// [`staged_focus_stops`] instead of a hand-built list.
pub fn collect_staged_focus_stops<R>(render: impl FnOnce() -> R) -> (R, Vec<StagedFocusStop>) {
    STAGED_FOCUS_STOPS.with(|cell| *cell.borrow_mut() = Some(Vec::new()));
    let rendered = render();
    let stops = STAGED_FOCUS_STOPS.with(|cell| cell.borrow_mut().take().unwrap_or_default());
    (rendered, stops)
}

/// Record one painted tray stop under the collector,
/// when one stands: the paint calls this where the
/// control paints, so the collected order is the
/// painted order, never the registry list re-read.
fn register_staged_stop(stops: &[StagedFocusStop], id: &str) {
    let Some(stop) = stops.iter().find(|stop| stop.id == id) else {
        return;
    };
    STAGED_FOCUS_STOPS.with(|cell| {
        if let Some(painted) = cell.borrow_mut().as_mut() {
            if !painted.iter().any(|standing| standing.id == stop.id) {
                painted.push(stop.clone());
            }
        }
    });
}

/// Whether the view-once toggle may show: a single staged
/// photo or video, never a document and never an album, the
/// egui staging rule.
#[must_use]
pub fn view_once_offered(items: &[StagedItem]) -> bool {
    items.len() == 1 && matches!(items[0].kind, StagedKind::Photo | StagedKind::Video)
}

/// Whether a staged send may carry view-once at all:
/// exactly the offered case, one photo or video. A flag
/// armed while a single photo stood and then joined by
/// more files, or standing on a GIF, document or audio
/// file, must not reach the wire, the egui send gate
/// (`single && kind != Document`, narrowed to the kinds
/// the toggle offers).
#[must_use]
pub fn staged_view_once_sent(items: &[StagedItem]) -> bool {
    view_once_offered(items) && items[0].view_once
}

/// The reorder an Alt+arrow press asks for on the tray
/// stop `stop`: the staged id under the ring and the
/// index it moves to, when the stop names a tile
/// control (edit, remove or HD, whose ids carry the
/// staging id) and the move stays inside the album.
/// Caption, view-once and Send stops reorder nothing,
/// and a tile at the album edge answers `None`, so the
/// press falls through instead of wrapping.
#[must_use]
pub fn staged_reorder_target(
    items: &[StagedItem],
    stop: &str,
    delta: isize,
) -> Option<(u64, usize)> {
    let id: u64 = ["staged-edit-", "staged-remove-", "staged-hd-"]
        .iter()
        .find_map(|prefix| stop.strip_prefix(prefix))?
        .parse()
        .ok()?;
    let at = items.iter().position(|item| item.id == id)?;
    let to = at.checked_add_signed(delta)?;
    (to < items.len()).then_some((id, to))
}

// ----------------------------------------------------------------
// Emoji, sticker and GIF picker state
// ----------------------------------------------------------------

/// One picker tab. The GIF tab is local only: GIFs already on
/// this device, no GIPHY and no remote search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PickerTab {
    /// Emoji grid.
    #[default]
    Emoji,
    /// Sticker packs, favorites and recents.
    Stickers,
    /// Local GIFs.
    Gifs,
}

impl PickerTab {
    /// All tabs in display order.
    pub const ALL: [Self; 3] = [Self::Emoji, Self::Stickers, Self::Gifs];

    /// Tab label.
    #[must_use]
    pub fn label(self, locale: Locale) -> &'static str {
        i18n::t(
            match self {
                Self::Emoji => "emoji.tab",
                Self::Stickers => "picker.tab_stickers",
                Self::Gifs => "picker.tab_gifs",
            },
            locale,
        )
    }

    /// Search placeholder per tab.
    #[must_use]
    pub fn search_hint(self, locale: Locale) -> &'static str {
        i18n::t(
            match self {
                Self::Emoji => "emoji.search_hint",
                Self::Stickers => "pickers.search_hint",
                Self::Gifs => "picker.search_gifs",
            },
            locale,
        )
    }
}

/// Emoji categories, the egui picker's set, recents first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum EmojiCategory {
    /// Recently used.
    #[default]
    Recent,
    /// Smileys & People.
    SmileysPeople,
    /// Animals & Nature.
    AnimalsNature,
    /// Food & Drink.
    FoodDrink,
    /// Activity.
    Activity,
    /// Travel & Places.
    TravelPlaces,
    /// Objects.
    Objects,
    /// Symbols.
    Symbols,
    /// Flags.
    Flags,
}

impl EmojiCategory {
    /// All categories in display order.
    pub const ALL: [Self; 9] = [
        Self::Recent,
        Self::SmileysPeople,
        Self::AnimalsNature,
        Self::FoodDrink,
        Self::Activity,
        Self::TravelPlaces,
        Self::Objects,
        Self::Symbols,
        Self::Flags,
    ];

    /// Category label, the egui picker strings.
    #[must_use]
    pub fn label(self, locale: Locale) -> &'static str {
        i18n::t(
            match self {
                Self::Recent => "emoji.recent",
                Self::SmileysPeople => "emoji.smileys_people",
                Self::AnimalsNature => "emoji.animals",
                Self::FoodDrink => "emoji.food",
                Self::Activity => "emoji.activity",
                Self::TravelPlaces => "emoji.travel",
                Self::Objects => "emoji.objects",
                Self::Symbols => "emoji.symbols",
                Self::Flags => "emoji.flags",
            },
            locale,
        )
    }

    /// Category mark for the selector row, the native
    /// category vocabulary as vector icons: clock, smiley,
    /// paw, food, ball, car, bulb, symbols and flag.
    #[must_use]
    pub const fn icon(self) -> Icon {
        match self {
            Self::Recent => Icon::History,
            Self::SmileysPeople => Icon::Smile,
            Self::AnimalsNature => Icon::Pets,
            Self::FoodDrink => Icon::Fastfood,
            Self::Activity => Icon::SportsSoccer,
            Self::TravelPlaces => Icon::DirectionsCar,
            Self::Objects => Icon::Lightbulb,
            Self::Symbols => Icon::EmojiSymbols,
            Self::Flags => Icon::Flag,
        }
    }
}

/// Skin tone modifier applied to emoji that take one. The
/// caller appends [`SkinTone::modifier`] when inserting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SkinTone {
    /// No modifier, the default yellow.
    #[default]
    Default,
    /// Light.
    Light,
    /// Medium-light.
    MediumLight,
    /// Medium.
    Medium,
    /// Medium-dark.
    MediumDark,
    /// Dark.
    Dark,
}

impl SkinTone {
    /// All tones in selector order.
    pub const ALL: [Self; 6] =
        [Self::Default, Self::Light, Self::MediumLight, Self::Medium, Self::MediumDark, Self::Dark];

    /// The Unicode modifier, empty for the default.
    #[must_use]
    pub const fn modifier(self) -> &'static str {
        match self {
            Self::Default => "",
            Self::Light => "\u{1f3fb}",
            Self::MediumLight => "\u{1f3fc}",
            Self::Medium => "\u{1f3fd}",
            Self::MediumDark => "\u{1f3fe}",
            Self::Dark => "\u{1f3ff}",
        }
    }

    /// Selector label.
    #[must_use]
    pub fn label(self, locale: Locale) -> &'static str {
        i18n::t(
            match self {
                Self::Default => "emoji.skin_tone_default",
                Self::Light => "emoji.skin_tone_light",
                Self::MediumLight => "emoji.skin_tone_medium_light",
                Self::Medium => "emoji.skin_tone_medium",
                Self::MediumDark => "emoji.skin_tone_medium_dark",
                Self::Dark => "emoji.skin_tone_dark",
            },
            locale,
        )
    }
}

/// The emoji the egui picker lets take a skin tone.
/// Ineligible emoji and the default tone stand
/// unchanged; an eligible one drops its variation
/// selector and takes the modifier after its base.
const SKIN_TONE_ELIGIBLE: &[&str] = &[
    "\u{270b}",
    "\u{1f44d}",
    "\u{1f44e}",
    "\u{1f44c}",
    "\u{270c}\u{fe0f}",
    "\u{1f91e}",
    "\u{1f91f}",
    "\u{1f918}",
    "\u{1f44f}",
    "\u{1f64c}",
    "\u{1f64f}",
    "\u{1f91d}",
    "\u{1f4aa}",
    "\u{1f44b}",
    "\u{1f919}",
    "\u{1f476}",
    "\u{1f9d1}",
];

/// One emoji as the picker shows and inserts it under
/// `tone`, the egui `apply_skin_tone`. The tone row
/// used to repaint its own selector and change nothing
/// the pick inserted.
#[must_use]
pub fn apply_skin_tone(emoji: &str, tone: SkinTone) -> String {
    if tone == SkinTone::Default || !SKIN_TONE_ELIGIBLE.contains(&emoji) {
        return emoji.to_owned();
    }
    let base = emoji.strip_suffix('\u{fe0f}').unwrap_or(emoji);
    format!("{base}{}", tone.modifier())
}

/// The full emoji catalog, the egui picker's table whole:
/// every category in picker order with its lowercase search
/// keywords (English and Indonesian, the egui set). The
/// shell used to offer a standing 24 glyphs all filed under
/// Smileys & People and all marked recent, so seven
/// categories painted their empty state and Recent was
/// invented; this table is the parity source.
const EMOJI_CATALOG: &[(EmojiCategory, &str, &str)] = &[
    (EmojiCategory::SmileysPeople, "😀", "grin happy senyum"),
    (EmojiCategory::SmileysPeople, "😃", "smile happy"),
    (EmojiCategory::SmileysPeople, "😄", "laugh happy smile"),
    (EmojiCategory::SmileysPeople, "😁", "beam grin"),
    (EmojiCategory::SmileysPeople, "😆", "lol laugh haha"),
    (EmojiCategory::SmileysPeople, "😅", "sweat laugh"),
    (EmojiCategory::SmileysPeople, "🤣", "rofl laugh"),
    (EmojiCategory::SmileysPeople, "😂", "joy tears laugh"),
    (EmojiCategory::SmileysPeople, "🙂", "slight smile"),
    (EmojiCategory::SmileysPeople, "😉", "wink"),
    (EmojiCategory::SmileysPeople, "😊", "blush smile"),
    (EmojiCategory::SmileysPeople, "😇", "angel innocent halo"),
    (EmojiCategory::SmileysPeople, "🥰", "love hearts"),
    (EmojiCategory::SmileysPeople, "😍", "heart eyes love"),
    (EmojiCategory::SmileysPeople, "😘", "kiss"),
    (EmojiCategory::SmileysPeople, "😗", "kissing"),
    (EmojiCategory::SmileysPeople, "😎", "cool sunglasses"),
    (EmojiCategory::SmileysPeople, "🤩", "starstruck wow"),
    (EmojiCategory::SmileysPeople, "🥳", "party celebrate"),
    (EmojiCategory::SmileysPeople, "😏", "smirk"),
    (EmojiCategory::SmileysPeople, "😒", "unamused meh"),
    (EmojiCategory::SmileysPeople, "😞", "sad down"),
    (EmojiCategory::SmileysPeople, "😔", "sad sigh"),
    (EmojiCategory::SmileysPeople, "😟", "worried"),
    (EmojiCategory::SmileysPeople, "🙁", "frown sad"),
    (EmojiCategory::SmileysPeople, "😣", "struggle"),
    (EmojiCategory::SmileysPeople, "😖", "confounded"),
    (EmojiCategory::SmileysPeople, "😫", "tired weary"),
    (EmojiCategory::SmileysPeople, "😩", "weary"),
    (EmojiCategory::SmileysPeople, "🥺", "pleading puppy"),
    (EmojiCategory::SmileysPeople, "😢", "cry crying"),
    (EmojiCategory::SmileysPeople, "😭", "sob cry loudly"),
    (EmojiCategory::SmileysPeople, "😤", "triumph huff angry"),
    (EmojiCategory::SmileysPeople, "😠", "angry mad"),
    (EmojiCategory::SmileysPeople, "😡", "rage angry"),
    (EmojiCategory::SmileysPeople, "🤬", "swear cursing"),
    (EmojiCategory::SmileysPeople, "🤯", "mindblown explode"),
    (EmojiCategory::SmileysPeople, "😳", "flushed shy"),
    (EmojiCategory::SmileysPeople, "🥵", "hot heat"),
    (EmojiCategory::SmileysPeople, "🥶", "cold freeze"),
    (EmojiCategory::SmileysPeople, "😱", "scream fear"),
    (EmojiCategory::SmileysPeople, "😨", "fearful"),
    (EmojiCategory::SmileysPeople, "🤗", "hug"),
    (EmojiCategory::SmileysPeople, "🤔", "thinking hmm"),
    (EmojiCategory::SmileysPeople, "🤫", "shh quiet"),
    (EmojiCategory::SmileysPeople, "🤥", "lying pinocchio"),
    (EmojiCategory::SmileysPeople, "😐", "neutral meh"),
    (EmojiCategory::SmileysPeople, "😑", "expressionless"),
    (EmojiCategory::SmileysPeople, "😬", "grimace awkward"),
    (EmojiCategory::SmileysPeople, "🙄", "eyeroll"),
    (EmojiCategory::SmileysPeople, "😴", "sleep zzz"),
    (EmojiCategory::SmileysPeople, "🤤", "drool"),
    (EmojiCategory::SmileysPeople, "😪", "sleepy"),
    (EmojiCategory::SmileysPeople, "😵", "dizzy knock out"),
    (EmojiCategory::SmileysPeople, "🤢", "nauseated sick"),
    (EmojiCategory::SmileysPeople, "🤮", "vomit puke"),
    (EmojiCategory::SmileysPeople, "🤧", "sneeze"),
    (EmojiCategory::SmileysPeople, "😷", "mask sick"),
    (EmojiCategory::SmileysPeople, "🤒", "thermometer sick"),
    (EmojiCategory::SmileysPeople, "🤕", "bandage hurt"),
    (EmojiCategory::SmileysPeople, "🤑", "money face"),
    (EmojiCategory::SmileysPeople, "🤠", "cowboy"),
    (EmojiCategory::SmileysPeople, "🥸", "disguise"),
    (EmojiCategory::SmileysPeople, "👍", "thumbs up like ok bagus"),
    (EmojiCategory::SmileysPeople, "👎", "thumbs down dislike"),
    (EmojiCategory::SmileysPeople, "👌", "ok perfect"),
    (EmojiCategory::SmileysPeople, "✌️", "peace victory"),
    (EmojiCategory::SmileysPeople, "🤞", "fingers crossed luck"),
    (EmojiCategory::SmileysPeople, "🤟", "love you"),
    (EmojiCategory::SmileysPeople, "🤘", "rock horns"),
    (EmojiCategory::SmileysPeople, "👏", "clap applause"),
    (EmojiCategory::SmileysPeople, "🙌", "raise hands hooray"),
    (EmojiCategory::SmileysPeople, "🙏", "pray thanks tolong terima kasih"),
    (EmojiCategory::SmileysPeople, "🤝", "handshake deal"),
    (EmojiCategory::SmileysPeople, "💪", "muscle strong kuat"),
    (EmojiCategory::SmileysPeople, "👀", "eyes look"),
    (EmojiCategory::SmileysPeople, "🧠", "brain smart"),
    (EmojiCategory::SmileysPeople, "👋", "wave hello hai"),
    (EmojiCategory::SmileysPeople, "🤙", "call me"),
    (EmojiCategory::SmileysPeople, "👶", "baby"),
    (EmojiCategory::SmileysPeople, "🧑", "person"),
    (EmojiCategory::AnimalsNature, "🐶", "dog puppy anjing"),
    (EmojiCategory::AnimalsNature, "🐱", "cat kucing"),
    (EmojiCategory::AnimalsNature, "🐭", "mouse tikus"),
    (EmojiCategory::AnimalsNature, "🐹", "hamster"),
    (EmojiCategory::AnimalsNature, "🐰", "rabbit bunny kelinci"),
    (EmojiCategory::AnimalsNature, "🦊", "fox rubah"),
    (EmojiCategory::AnimalsNature, "🐻", "bear beruang"),
    (EmojiCategory::AnimalsNature, "🐼", "panda"),
    (EmojiCategory::AnimalsNature, "🐨", "koala"),
    (EmojiCategory::AnimalsNature, "🐯", "tiger harimau"),
    (EmojiCategory::AnimalsNature, "🦁", "lion singa"),
    (EmojiCategory::AnimalsNature, "🐮", "cow sapi"),
    (EmojiCategory::AnimalsNature, "🐷", "pig babi"),
    (EmojiCategory::AnimalsNature, "🐸", "frog katak"),
    (EmojiCategory::AnimalsNature, "🐵", "monkey monyet"),
    (EmojiCategory::AnimalsNature, "🐔", "chicken ayam"),
    (EmojiCategory::AnimalsNature, "🐧", "penguin"),
    (EmojiCategory::AnimalsNature, "🐦", "bird burung"),
    (EmojiCategory::AnimalsNature, "🦆", "duck bebek"),
    (EmojiCategory::AnimalsNature, "🦅", "eagle elang"),
    (EmojiCategory::AnimalsNature, "🦉", "owl burung hantu"),
    (EmojiCategory::AnimalsNature, "🐴", "horse kuda"),
    (EmojiCategory::AnimalsNature, "🦄", "unicorn"),
    (EmojiCategory::AnimalsNature, "🐝", "bee lebah"),
    (EmojiCategory::AnimalsNature, "🐛", "caterpillar ulat"),
    (EmojiCategory::AnimalsNature, "🦋", "butterfly kupu"),
    (EmojiCategory::AnimalsNature, "🐌", "snail keong"),
    (EmojiCategory::AnimalsNature, "🐞", "ladybug"),
    (EmojiCategory::AnimalsNature, "🐜", "ant semut"),
    (EmojiCategory::AnimalsNature, "🐢", "turtle kura"),
    (EmojiCategory::AnimalsNature, "🐍", "snake ular"),
    (EmojiCategory::AnimalsNature, "🐙", "octopus"),
    (EmojiCategory::AnimalsNature, "🦀", "crab kepiting"),
    (EmojiCategory::AnimalsNature, "🐬", "dolphin lumba"),
    (EmojiCategory::AnimalsNature, "🐟", "fish ikan"),
    (EmojiCategory::AnimalsNature, "🐳", "whale paus"),
    (EmojiCategory::AnimalsNature, "🦈", "shark hiu"),
    (EmojiCategory::FoodDrink, "🍎", "apple apel"),
    (EmojiCategory::FoodDrink, "🍊", "orange jeruk"),
    (EmojiCategory::FoodDrink, "🍋", "lemon"),
    (EmojiCategory::FoodDrink, "🍌", "banana pisang"),
    (EmojiCategory::FoodDrink, "🍉", "watermelon semangka"),
    (EmojiCategory::FoodDrink, "🍇", "grapes anggur"),
    (EmojiCategory::FoodDrink, "🍓", "strawberry"),
    (EmojiCategory::FoodDrink, "🫐", "blueberry"),
    (EmojiCategory::FoodDrink, "🍒", "cherry"),
    (EmojiCategory::FoodDrink, "🍑", "peach persik"),
    (EmojiCategory::FoodDrink, "🥭", "mango mangga"),
    (EmojiCategory::FoodDrink, "🍍", "pineapple nanas"),
    (EmojiCategory::FoodDrink, "🥥", "coconut kelapa"),
    (EmojiCategory::FoodDrink, "🥝", "kiwi"),
    (EmojiCategory::FoodDrink, "🍅", "tomato tomat"),
    (EmojiCategory::FoodDrink, "🥑", "avocado alpukat"),
    (EmojiCategory::FoodDrink, "🌽", "corn jagung"),
    (EmojiCategory::FoodDrink, "🥕", "carrot wortel"),
    (EmojiCategory::FoodDrink, "🍞", "bread roti"),
    (EmojiCategory::FoodDrink, "🥐", "croissant"),
    (EmojiCategory::FoodDrink, "🍳", "egg cooking telur"),
    (EmojiCategory::FoodDrink, "🍚", "rice nasi"),
    (EmojiCategory::FoodDrink, "🍜", "noodles ramen mie"),
    (EmojiCategory::FoodDrink, "🍝", "spaghetti pasta"),
    (EmojiCategory::FoodDrink, "🍣", "sushi"),
    (EmojiCategory::FoodDrink, "🍱", "bento"),
    (EmojiCategory::FoodDrink, "🍛", "curry rice kari"),
    (EmojiCategory::FoodDrink, "🍲", "soup stew sup"),
    (EmojiCategory::FoodDrink, "🥗", "salad"),
    (EmojiCategory::FoodDrink, "🍕", "pizza"),
    (EmojiCategory::FoodDrink, "🍔", "burger"),
    (EmojiCategory::FoodDrink, "🌮", "taco"),
    (EmojiCategory::FoodDrink, "🥙", "kebab wrap"),
    (EmojiCategory::FoodDrink, "🍟", "fries kentang"),
    (EmojiCategory::FoodDrink, "🍗", "chicken ayam"),
    (EmojiCategory::FoodDrink, "🍖", "meat daging"),
    (EmojiCategory::FoodDrink, "🍿", "popcorn"),
    (EmojiCategory::FoodDrink, "🧁", "cupcake"),
    (EmojiCategory::FoodDrink, "🍰", "cake kue"),
    (EmojiCategory::FoodDrink, "🎂", "birthday cake ulang tahun"),
    (EmojiCategory::FoodDrink, "🍪", "cookie"),
    (EmojiCategory::FoodDrink, "🍫", "chocolate coklat"),
    (EmojiCategory::FoodDrink, "🍬", "candy permen"),
    (EmojiCategory::FoodDrink, "🍭", "lollipop"),
    (EmojiCategory::FoodDrink, "🍩", "donut"),
    (EmojiCategory::FoodDrink, "☕", "coffee kopi"),
    (EmojiCategory::FoodDrink, "🍵", "tea teh"),
    (EmojiCategory::FoodDrink, "🧋", "boba bubble tea"),
    (EmojiCategory::FoodDrink, "🥤", "soda drink"),
    (EmojiCategory::FoodDrink, "🍺", "beer bir"),
    (EmojiCategory::FoodDrink, "🍷", "wine"),
    (EmojiCategory::FoodDrink, "🥛", "milk susu"),
    (EmojiCategory::Activity, "⚽", "soccer football bola"),
    (EmojiCategory::Activity, "🏀", "basketball basket"),
    (EmojiCategory::Activity, "🏈", "football amerika"),
    (EmojiCategory::Activity, "⚾", "baseball"),
    (EmojiCategory::Activity, "🎾", "tennis"),
    (EmojiCategory::Activity, "🏐", "volleyball voli"),
    (EmojiCategory::Activity, "🏓", "ping pong tennis meja"),
    (EmojiCategory::Activity, "🏸", "badminton"),
    (EmojiCategory::Activity, "🥊", "boxing tinju"),
    (EmojiCategory::Activity, "🎯", "dart target"),
    (EmojiCategory::Activity, "🎲", "dice dadu"),
    (EmojiCategory::Activity, "🎮", "game controller gaming"),
    (EmojiCategory::Activity, "🕹️", "joystick arcade"),
    (EmojiCategory::Activity, "🎧", "headphones musik"),
    (EmojiCategory::Activity, "🎤", "microphone karaoke mic"),
    (EmojiCategory::Activity, "🎸", "guitar"),
    (EmojiCategory::Activity, "🎹", "piano keyboard"),
    (EmojiCategory::Activity, "🥁", "drum"),
    (EmojiCategory::Activity, "🎺", "trumpet"),
    (EmojiCategory::Activity, "🎻", "violin"),
    (EmojiCategory::Activity, "🎬", "movie film"),
    (EmojiCategory::Activity, "🎨", "art paint lukis"),
    (EmojiCategory::Activity, "🏆", "trophy win juara"),
    (EmojiCategory::Activity, "🥇", "gold medal emas"),
    (EmojiCategory::Activity, "🎉", "party confetti celebrate"),
    (EmojiCategory::Activity, "🎊", "sparkler celebration"),
    (EmojiCategory::Activity, "🎈", "balloon balon"),
    (EmojiCategory::Activity, "🎁", "gift hadiah"),
    (EmojiCategory::Activity, "🏃", "run lari"),
    (EmojiCategory::Activity, "🚴", "bike cycling sepeda"),
    (EmojiCategory::Activity, "🏋️", "gym weights"),
    (EmojiCategory::Activity, "🧘", "yoga meditate"),
    (EmojiCategory::Activity, "🏊", "swim renang"),
    (EmojiCategory::Activity, "🏄", "surf"),
    (EmojiCategory::Activity, "⛰️", "mountain gunung"),
    (EmojiCategory::Activity, "🏕️", "camping tent kemah"),
    (EmojiCategory::TravelPlaces, "🚗", "car mobil"),
    (EmojiCategory::TravelPlaces, "🚕", "taxi"),
    (EmojiCategory::TravelPlaces, "🚌", "bus"),
    (EmojiCategory::TravelPlaces, "🚎", "trolley bus"),
    (EmojiCategory::TravelPlaces, "🏎️", "race car"),
    (EmojiCategory::TravelPlaces, "🚓", "police car"),
    (EmojiCategory::TravelPlaces, "🚑", "ambulance"),
    (EmojiCategory::TravelPlaces, "🚒", "fire truck"),
    (EmojiCategory::TravelPlaces, "🛻", "pickup"),
    (EmojiCategory::TravelPlaces, "🚚", "truck truk"),
    (EmojiCategory::TravelPlaces, "🚛", "articulated lorry"),
    (EmojiCategory::TravelPlaces, "🛵", "scooter"),
    (EmojiCategory::TravelPlaces, "🏍️", "motorcycle motor"),
    (EmojiCategory::TravelPlaces, "🚲", "bicycle sepeda"),
    (EmojiCategory::TravelPlaces, "🛴", "kick scooter"),
    (EmojiCategory::TravelPlaces, "✈️", "airplane pesawat"),
    (EmojiCategory::TravelPlaces, "🚁", "helicopter heli"),
    (EmojiCategory::TravelPlaces, "🚀", "rocket roket"),
    (EmojiCategory::TravelPlaces, "🛰️", "satellite"),
    (EmojiCategory::TravelPlaces, "🚂", "train locomotive kereta"),
    (EmojiCategory::TravelPlaces, "🚆", "train railway"),
    (EmojiCategory::TravelPlaces, "🚇", "metro subway"),
    (EmojiCategory::TravelPlaces, "🚢", "ship kapal"),
    (EmojiCategory::TravelPlaces, "⛵", "sailboat perahu"),
    (EmojiCategory::TravelPlaces, "🛶", "canoe"),
    (EmojiCategory::TravelPlaces, "🏝️", "island pulau"),
    (EmojiCategory::TravelPlaces, "🏖️", "beach pantai"),
    (EmojiCategory::TravelPlaces, "🏔️", "mountain snow gunung"),
    (EmojiCategory::TravelPlaces, "🌋", "volcano gunung api"),
    (EmojiCategory::TravelPlaces, "🗾", "japan map"),
    (EmojiCategory::TravelPlaces, "🏠", "house home rumah"),
    (EmojiCategory::TravelPlaces, "🏢", "office building"),
    (EmojiCategory::TravelPlaces, "🏥", "hospital rumah sakit"),
    (EmojiCategory::TravelPlaces, "🏫", "school sekolah"),
    (EmojiCategory::TravelPlaces, "🕌", "mosque masjid"),
    (EmojiCategory::TravelPlaces, "⛩️", "shrine"),
    (EmojiCategory::TravelPlaces, "🗺️", "map peta"),
    (EmojiCategory::TravelPlaces, "🧭", "compass kompas"),
    (EmojiCategory::Objects, "⌚", "watch jam"),
    (EmojiCategory::Objects, "📱", "phone hp ponsel"),
    (EmojiCategory::Objects, "💻", "laptop computer"),
    (EmojiCategory::Objects, "🖥️", "desktop computer"),
    (EmojiCategory::Objects, "⌨️", "keyboard"),
    (EmojiCategory::Objects, "🖨️", "printer"),
    (EmojiCategory::Objects, "🖱️", "mouse"),
    (EmojiCategory::Objects, "💾", "floppy save"),
    (EmojiCategory::Objects, "💿", "cd disc"),
    (EmojiCategory::Objects, "📷", "camera kamera"),
    (EmojiCategory::Objects, "📹", "video camera"),
    (EmojiCategory::Objects, "📺", "tv television"),
    (EmojiCategory::Objects, "📻", "radio"),
    (EmojiCategory::Objects, "⏰", "alarm clock jam weker"),
    (EmojiCategory::Objects, "⏳", "hourglass sand"),
    (EmojiCategory::Objects, "🔋", "battery baterai"),
    (EmojiCategory::Objects, "💡", "light bulb idea lampu"),
    (EmojiCategory::Objects, "🔌", "plug stopkontak"),
    (EmojiCategory::Objects, "📚", "books buku"),
    (EmojiCategory::Objects, "📖", "open book"),
    (EmojiCategory::Objects, "📝", "note memo tulis"),
    (EmojiCategory::Objects, "✏️", "pencil pensil"),
    (EmojiCategory::Objects, "🖊️", "pen pulpen"),
    (EmojiCategory::Objects, "📁", "folder"),
    (EmojiCategory::Objects, "📅", "calendar kalender"),
    (EmojiCategory::Objects, "📌", "pin pushpin"),
    (EmojiCategory::Objects, "📎", "clip paperclip"),
    (EmojiCategory::Objects, "🔒", "lock kunci"),
    (EmojiCategory::Objects, "🔑", "key kunci"),
    (EmojiCategory::Objects, "🔨", "hammer palu"),
    (EmojiCategory::Objects, "🛠️", "tools"),
    (EmojiCategory::Objects, "🔧", "wrench kunci inggris"),
    (EmojiCategory::Objects, "💊", "pill obat"),
    (EmojiCategory::Objects, "💰", "money bag uang"),
    (EmojiCategory::Objects, "💳", "credit card kartu"),
    (EmojiCategory::Objects, "💎", "gem diamond berlian"),
    (EmojiCategory::Objects, "🛒", "cart shopping belanja"),
    (EmojiCategory::Objects, "🎒", "backpack tas"),
    (EmojiCategory::Objects, "👟", "shoe sneaker sepatu"),
    (EmojiCategory::Objects, "👕", "shirt tshirt baju"),
    (EmojiCategory::Objects, "👗", "dress"),
    (EmojiCategory::Objects, "🧢", "cap topi"),
    (EmojiCategory::Objects, "👓", "glasses kacamata"),
    (EmojiCategory::Objects, "🌂", "umbrella payung"),
    (EmojiCategory::Objects, "🛁", "bath mandi"),
    (EmojiCategory::Objects, "🧴", "lotion"),
    (EmojiCategory::Symbols, "❤️", "red heart love cinta"),
    (EmojiCategory::Symbols, "🧡", "orange heart"),
    (EmojiCategory::Symbols, "💛", "yellow heart"),
    (EmojiCategory::Symbols, "💚", "green heart"),
    (EmojiCategory::Symbols, "💙", "blue heart"),
    (EmojiCategory::Symbols, "💜", "purple heart"),
    (EmojiCategory::Symbols, "🖤", "black heart"),
    (EmojiCategory::Symbols, "🤍", "white heart"),
    (EmojiCategory::Symbols, "💔", "broken heart patah"),
    (EmojiCategory::Symbols, "❣️", "heart exclamation"),
    (EmojiCategory::Symbols, "💯", "hundred perfect score"),
    (EmojiCategory::Symbols, "💥", "boom collision"),
    (EmojiCategory::Symbols, "💫", "dizzy star"),
    (EmojiCategory::Symbols, "✨", "sparkles shine"),
    (EmojiCategory::Symbols, "⭐", "star bintang"),
    (EmojiCategory::Symbols, "🌟", "glowing star"),
    (EmojiCategory::Symbols, "🔥", "fire hot api"),
    (EmojiCategory::Symbols, "🌈", "rainbow pelangi"),
    (EmojiCategory::Symbols, "☀️", "sun matahari"),
    (EmojiCategory::Symbols, "🌤️", "cloud sun"),
    (EmojiCategory::Symbols, "☁️", "cloud awan"),
    (EmojiCategory::Symbols, "🌧️", "rain hujan"),
    (EmojiCategory::Symbols, "⛈️", "storm petir"),
    (EmojiCategory::Symbols, "❄️", "snow salju"),
    (EmojiCategory::Symbols, "🌊", "wave ocean ombak"),
    (EmojiCategory::Symbols, "✅", "check yes benar"),
    (EmojiCategory::Symbols, "❌", "cross no salah"),
    (EmojiCategory::Symbols, "❓", "question tanya"),
    (EmojiCategory::Symbols, "❗", "exclamation seru"),
    (EmojiCategory::Symbols, "⚠️", "warning awas"),
    (EmojiCategory::Symbols, "🚫", "forbidden no"),
    (EmojiCategory::Symbols, "♻️", "recycle"),
    (EmojiCategory::Symbols, "🔔", "bell notif lonceng"),
    (EmojiCategory::Symbols, "🔕", "bell off"),
    (EmojiCategory::Symbols, "🎵", "music note musik"),
    (EmojiCategory::Symbols, "🎶", "music notes"),
    (EmojiCategory::Symbols, "💤", "zzz sleep"),
    (EmojiCategory::Symbols, "💬", "speech chat"),
    (EmojiCategory::Symbols, "👁️‍🗨️", "eye bubble"),
    (EmojiCategory::Symbols, "🕐", "one oclock clock"),
    (EmojiCategory::Flags, "🇮🇩", "indonesia flag bendera"),
    (EmojiCategory::Flags, "🇲🇾", "malaysia flag"),
    (EmojiCategory::Flags, "🇸🇬", "singapore flag"),
    (EmojiCategory::Flags, "🇯🇵", "japan flag jepang"),
    (EmojiCategory::Flags, "🇰🇷", "korea flag"),
    (EmojiCategory::Flags, "🇨🇳", "china flag"),
    (EmojiCategory::Flags, "🇺🇸", "usa flag amerika"),
    (EmojiCategory::Flags, "🇬🇧", "uk flag inggris"),
    (EmojiCategory::Flags, "🇩🇪", "germany flag jerman"),
    (EmojiCategory::Flags, "🇫🇷", "france flag prancis"),
    (EmojiCategory::Flags, "🇳🇱", "netherlands flag belanda"),
    (EmojiCategory::Flags, "🇸🇦", "saudi flag"),
    (EmojiCategory::Flags, "🇹🇷", "turkey flag"),
    (EmojiCategory::Flags, "🇦🇺", "australia flag"),
    (EmojiCategory::Flags, "🇧🇷", "brazil flag"),
    (EmojiCategory::Flags, "🇮🇳", "india flag"),
    (EmojiCategory::Flags, "🏁", "checkered flag finish"),
    (EmojiCategory::Flags, "🚩", "triangular flag merah"),
    (EmojiCategory::Flags, "🎌", "crossed flags"),
];

/// The recent strip holds this many emoji, the egui
/// `RECENT_CAP`.
pub const EMOJI_RECENT_CAP: usize = 24;

/// The recent-emoji file inside the feature-state
/// directory, the egui `RECENT_KEY`: both shells read and
/// write the same `plugin-state/emoji-recents.json`, so a
/// pick in one shell is recent in the other.
pub const EMOJI_RECENTS_FILE: &str = "emoji-recents.json";

/// The picker catalog for the standing recents: the
/// recents first in their own order (most recent first,
/// deduped, capped, the egui Recent section), then the
/// whole categorized table with the recent flag set on
/// the glyphs the book holds. A recent glyph outside the
/// table (a skin-toned pick) still stands in Recent
/// under its own glyph as its search name. Readers that
/// paint one category dedupe by glyph, so the recent
/// copy and the catalog copy never paint twice.
#[must_use]
pub fn emoji_catalog(recents: &[String]) -> Vec<EmojiEntry> {
    let mut out = Vec::with_capacity(EMOJI_CATALOG.len() + recents.len().min(EMOJI_RECENT_CAP));
    let mut seen: Vec<&str> = Vec::new();
    for glyph in recents {
        if glyph.is_empty() || seen.contains(&glyph.as_str()) {
            continue;
        }
        if seen.len() == EMOJI_RECENT_CAP {
            break;
        }
        seen.push(glyph.as_str());
        let name = EMOJI_CATALOG
            .iter()
            .find(|(_, catalog_glyph, _)| catalog_glyph == glyph)
            .map_or_else(|| glyph.clone(), |(_, _, keywords)| (*keywords).to_owned());
        out.push(EmojiEntry {
            glyph: glyph.clone(),
            name,
            category: EmojiCategory::Recent,
            recent: true,
        });
    }
    for (category, glyph, keywords) in EMOJI_CATALOG {
        out.push(EmojiEntry {
            glyph: (*glyph).to_owned(),
            name: (*keywords).to_owned(),
            category: *category,
            recent: seen.contains(glyph),
        });
    }
    out
}

/// Pushes `emoji` to the front of the recents, deduped
/// and capped, the egui `push_recent`. Empty glyphs
/// record nothing.
pub fn push_emoji_recent(recents: &mut Vec<String>, emoji: &str) {
    if emoji.is_empty() {
        return;
    }
    recents.retain(|entry| entry != emoji);
    recents.insert(0, emoji.to_owned());
    recents.truncate(EMOJI_RECENT_CAP);
}

/// Loads the recent-emoji list from the feature-state
/// directory (empty on first run, on a missing file and
/// on a file that does not parse, the egui
/// `load_recents`); duplicates and blanks fold out and
/// the cap applies on load too, so a hand-edited or
/// over-long file cannot paint past the strip.
#[must_use]
pub fn load_emoji_recents(dir: &std::path::Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(dir.join(EMOJI_RECENTS_FILE)) else {
        return Vec::new();
    };
    let Ok(stored) = serde_json::from_str::<Vec<String>>(&text) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for glyph in stored {
        if !glyph.is_empty() && !out.contains(&glyph) {
            out.push(glyph);
            if out.len() == EMOJI_RECENT_CAP {
                break;
            }
        }
    }
    out
}

/// Persists the recent-emoji list into the feature-state
/// directory, tolerating a failed write the way the
/// egui `save_recents` does: the in-memory book stands
/// for the session either way. The write is atomic
/// through a sibling temp file, owner-only on Unix, the
/// egui `write_file_atomic` shape, so a torn write never
/// replaces the standing list.
pub fn save_emoji_recents(dir: &std::path::Path, recents: &[String]) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(dir);
    let Ok(text) = serde_json::to_string(recents) else {
        return;
    };
    let path = dir.join(EMOJI_RECENTS_FILE);
    let tmp = path.with_extension("tmp");
    let written = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, &path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// One emoji the picker offers, from [`emoji_catalog`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmojiEntry {
    /// The glyph sequence to insert.
    pub glyph: String,
    /// Searchable name.
    pub name: String,
    /// Category the entry files under.
    pub category: EmojiCategory,
    /// Recently used; also shown under Recent.
    pub recent: bool,
}

impl EmojiEntry {
    /// Whether the entry shows for a category and query. A
    /// query searches every category, like the native picker.
    #[must_use]
    pub fn matches(&self, category: EmojiCategory, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        if !query.is_empty() {
            // The egui `matches`: the glyph itself, or
            // every query word landing inside some
            // keyword, so "up thumbs" finds the thumbs
            // up and "thumbs cat" finds nothing.
            return self.glyph.contains(&query)
                || query.split_whitespace().all(|word| {
                    self.name.split_whitespace().any(|keyword| keyword.contains(word))
                });
        }
        match category {
            EmojiCategory::Recent => self.recent,
            other => self.category == other,
        }
    }
}

/// One sticker in a pack, favorites or recents.
#[derive(Clone)]
pub struct StickerItem {
    /// Stable sticker id.
    pub id: u64,
    /// Accessibility label and search text.
    pub label: String,
    /// Sticker pixels; `None` paints the labelled tile.
    pub thumb: Option<ImageSource>,
    /// In favorites.
    pub favorite: bool,
    /// Recently sent.
    pub recent: bool,
}

impl std::fmt::Debug for StickerItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StickerItem")
            .field("id", &self.id)
            .field("label", &self.label)
            .field("thumb", &self.thumb.as_ref().map(|_| "<image>"))
            .field("favorite", &self.favorite)
            .field("recent", &self.recent)
            .finish()
    }
}

/// One sticker pack on this device.
#[derive(Debug, Clone)]
pub struct StickerPack {
    /// Stable pack id.
    pub id: u64,
    /// Pack name.
    pub name: String,
    /// Stickers in pack order.
    pub stickers: Vec<StickerItem>,
}

/// One GIF already on this device: sent, received or saved.
/// There is no remote GIF catalogue behind this tab.
#[derive(Clone)]
pub struct GifItem {
    /// Stable GIF id.
    pub id: u64,
    /// Accessibility label and search text.
    pub label: String,
    /// Poster frame; `None` paints the labelled tile.
    pub thumb: Option<ImageSource>,
    /// Duration in seconds for the tile label.
    pub duration_secs: u32,
    /// Recently sent.
    pub recent: bool,
}

impl std::fmt::Debug for GifItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GifItem")
            .field("id", &self.id)
            .field("label", &self.label)
            .field("thumb", &self.thumb.as_ref().map(|_| "<image>"))
            .field("duration_secs", &self.duration_secs)
            .field("recent", &self.recent)
            .finish()
    }
}

/// Stable id for one file on this device (a sticker pack
/// file, a local GIF): FNV-1a over the path, so favorites
/// and recents keep naming the same file across rescans
/// and pack reordering. Never zero, so a missing id cannot
/// alias a real file.
#[must_use]
pub fn local_media_id(path: &std::path::Path) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in path.as_os_str().as_encoded_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash.max(1)
}

/// The mime one local GIF file sends with, by extension:
/// an animated GIF image, or a looping clip container.
/// `None` for anything else, so the scan never offers a
/// file the looping send cannot carry.
#[must_use]
pub fn gif_mime(path: &std::path::Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "gif" => Some("image/gif"),
        "mp4" => Some("video/mp4"),
        "webm" => Some("video/webm"),
        "mov" => Some("video/quicktime"),
        _ => None,
    }
}

/// Picker state the caller owns: tab, category, query, skin
/// tone and the open sticker pack (`None` is favorites and
/// recents, the native first stop).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PickerState {
    /// Open tab.
    pub tab: PickerTab,
    /// Open emoji category.
    pub category: EmojiCategory,
    /// Search query for the open tab.
    pub query: String,
    /// Chosen skin tone.
    pub skin_tone: SkinTone,
    /// Open sticker pack index; `None` for favorites/recents.
    pub pack: Option<usize>,
}

impl PickerState {
    /// Emoji entries visible for the current category/query.
    #[must_use]
    pub fn visible_emoji<'a>(&self, entries: &'a [EmojiEntry]) -> Vec<&'a EmojiEntry> {
        // One cell per glyph: the catalog carries a
        // recent copy ahead of the categorized copy, and
        // Recent plus search would otherwise paint both.
        // First occurrence wins, so Recent keeps the
        // book's most-recent-first order.
        let mut seen: Vec<&str> = Vec::new();
        entries
            .iter()
            .filter(|entry| entry.matches(self.category, &self.query))
            .filter(|entry| {
                if seen.contains(&entry.glyph.as_str()) {
                    false
                } else {
                    seen.push(entry.glyph.as_str());
                    true
                }
            })
            .collect()
    }

    /// Stickers visible for the open pack or favorites, under
    /// the query. Favorites first, then recents, deduplicated
    /// by id so a favorite recent shows once.
    #[must_use]
    pub fn visible_stickers<'a>(&self, packs: &'a [StickerPack]) -> Vec<&'a StickerItem> {
        let query = self.query.trim().to_lowercase();
        let matches = |sticker: &StickerItem| {
            query.is_empty() || sticker.label.to_lowercase().contains(&query)
        };
        match self.pack.and_then(|index| packs.get(index)) {
            Some(pack) => pack.stickers.iter().filter(|s| matches(s)).collect(),
            None => {
                let mut seen = BTreeSet::new();
                let mut out = Vec::new();
                for pass in 0..2 {
                    for sticker in packs.iter().flat_map(|pack| &pack.stickers) {
                        let wanted = if pass == 0 { sticker.favorite } else { sticker.recent };
                        if wanted && matches(sticker) && seen.insert(sticker.id) {
                            out.push(sticker);
                        }
                    }
                }
                out
            }
        }
    }

    /// Local GIFs answering the query, recents first.
    #[must_use]
    pub fn visible_gifs<'a>(&self, gifs: &'a [GifItem]) -> Vec<&'a GifItem> {
        let query = self.query.trim().to_lowercase();
        let mut out: Vec<&GifItem> = gifs
            .iter()
            .filter(|gif| query.is_empty() || gif.label.to_lowercase().contains(&query))
            .collect();
        out.sort_by_key(|gif| !gif.recent);
        out
    }
}

// ----------------------------------------------------------------
// Location and contact picker state
// ----------------------------------------------------------------

/// Map tile state for the location picker. Tiles are the
/// caller's fetch; a failure keeps the pin working, the egui
/// picker's rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TileState {
    /// Tiles resolved; paint the map image.
    #[default]
    Ready,
    /// Tiles in flight.
    Loading,
    /// Tiles failed; the pin and coordinates still work.
    Failed,
}

/// One place search result, caller-resolved.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaceResult {
    /// Place name.
    pub name: String,
    /// Address line under the name.
    pub address: String,
    /// Latitude in decimal degrees.
    pub latitude: f64,
    /// Longitude in decimal degrees.
    pub longitude: f64,
    /// Distance label; empty hides it.
    pub distance_label: String,
}

/// Location picker state: the pin, the place name, search
/// status and map zoom. Coordinates are numbers, never text
/// the renderer parses.
#[derive(Debug, Clone, PartialEq)]
pub struct LocationState {
    /// Place search query.
    pub query: String,
    /// Place name sent with the pin.
    pub name: String,
    /// Pin latitude, once dropped or picked.
    pub latitude: Option<f64>,
    /// Pin longitude, once dropped or picked.
    pub longitude: Option<f64>,
    /// A place search is in flight.
    pub searching: bool,
    /// Search failure line, caller-worded.
    pub error: Option<String>,
    /// Map tile state.
    pub tiles: TileState,
    /// Map zoom level.
    pub zoom: u8,
    /// Picked place index into the caller's results.
    pub selected: Option<usize>,
}

impl Default for LocationState {
    fn default() -> Self {
        Self {
            query: String::new(),
            name: String::new(),
            latitude: None,
            longitude: None,
            searching: false,
            error: None,
            tiles: TileState::default(),
            zoom: 15,
            selected: None,
        }
    }
}

impl LocationState {
    /// A picker with no pin yet, at street zoom.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Drop the pin. Out-of-range or non-finite coordinates
    /// are rejected and the old pin stands.
    pub fn set_pin(&mut self, latitude: f64, longitude: f64) -> bool {
        if !latitude.is_finite()
            || !longitude.is_finite()
            || !(-90.0..=90.0).contains(&latitude)
            || !(-180.0..=180.0).contains(&longitude)
        {
            return false;
        }
        self.latitude = Some(latitude);
        self.longitude = Some(longitude);
        true
    }

    /// Adopt a picked place as pin and name.
    pub fn pick_place(&mut self, index: usize, place: &PlaceResult) -> bool {
        if !self.set_pin(place.latitude, place.longitude) {
            return false;
        }
        self.selected = Some(index);
        if self.name.trim().is_empty() {
            self.name = place.name.clone();
        }
        true
    }

    /// Zoom one step, clamped to the tile range.
    pub fn zoom_by(&mut self, delta: i16) {
        let zoom = i16::from(self.zoom) + delta;
        self.zoom = zoom.clamp(i16::from(MAP_ZOOM_MIN), i16::from(MAP_ZOOM_MAX)) as u8;
    }

    /// Why sending is blocked, as a catalog key in the
    /// egui picker's wording, or `None` when the pin may
    /// send.
    #[must_use]
    pub fn validation_error(&self) -> Option<&'static str> {
        match (self.latitude, self.longitude) {
            (Some(lat), Some(lon))
                if lat.is_finite()
                    && lon.is_finite()
                    && (-90.0..=90.0).contains(&lat)
                    && (-180.0..=180.0).contains(&lon) =>
            {
                None
            }
            _ => Some("attach.location_needs_numbers"),
        }
    }

    /// Whether Send location may fire.
    #[must_use]
    pub fn can_send(&self) -> bool {
        self.validation_error().is_none()
    }
}

/// One contact the contact picker offers. Only contacts with
/// a phone number belong here; the caller filters.
#[derive(Clone)]
pub struct ContactEntry {
    /// Stable contact id.
    pub id: u64,
    /// Display name.
    pub name: String,
    /// Phone or about line under the name.
    pub subtitle: String,
    /// Avatar source; `None` paints the initial disc.
    pub avatar: Option<ImageSource>,
}

impl std::fmt::Debug for ContactEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContactEntry")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("subtitle", &self.subtitle)
            .field("avatar", &self.avatar.as_ref().map(|_| "<image>"))
            .finish()
    }
}

/// Contact picker state: query plus the picked set. Single
/// pick sends on tap in the native flow; multi pick stages
/// behind the footer button.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContactState {
    /// Search query.
    pub query: String,
    /// Picked contact ids.
    pub selected: BTreeSet<u64>,
    /// Stage several contacts behind Send, or send on tap.
    pub multi: bool,
}

impl ContactState {
    /// Contacts answering the query, caller order.
    #[must_use]
    pub fn visible<'a>(&self, contacts: &'a [ContactEntry]) -> Vec<&'a ContactEntry> {
        let query = self.query.trim().to_lowercase();
        contacts
            .iter()
            .filter(|contact| {
                query.is_empty()
                    || contact.name.to_lowercase().contains(&query)
                    || contact.subtitle.to_lowercase().contains(&query)
            })
            .collect()
    }

    /// Toggle one contact. In single mode the pick replaces.
    pub fn toggle(&mut self, id: u64) {
        if self.multi {
            if !self.selected.remove(&id) {
                self.selected.insert(id);
            }
        } else {
            self.selected = BTreeSet::from([id]);
        }
    }

    /// Whether the footer Send may fire.
    #[must_use]
    pub fn can_send(&self) -> bool {
        !self.selected.is_empty()
    }
}

/// Most chats one forward may name, the native cap the
/// egui picker enforces with its limit notice.
pub const FORWARD_MAX_TARGETS: usize = 5;

/// One chat the forward picker offers: every chat but
/// the one the message stands in, in chat-list order.
#[derive(Clone)]
pub struct ForwardTarget {
    /// The destination chat.
    pub chat_id: ChatId,
    /// Display title.
    pub name: String,
    /// Avatar source; `None` paints the initial disc.
    pub avatar: Option<ImageSource>,
}

impl std::fmt::Debug for ForwardTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ForwardTarget")
            .field("chat_id", &self.chat_id)
            .field("name", &self.name)
            .field("avatar", &self.avatar.as_ref().map(|_| "<image>"))
            .finish()
    }
}

/// Forward picker state: the messages being forwarded
/// (or the one status update, when the status viewer
/// opened the picker), the search query and the picked
/// destinations in pick order. A row tap toggles the
/// pick; only Send forwards, to every picked chat at
/// once, the native modal's rule.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ForwardState {
    /// Messages to forward, in selection order.
    pub messages: Vec<MediaId>,
    /// The status update to forward, when the picker
    /// stands over one instead of messages.
    pub status: Option<StatusId>,
    /// Search query over destination names.
    pub query: String,
    /// Picked destination chats, in pick order.
    pub picked: Vec<ChatId>,
}

impl ForwardState {
    /// A fresh picker over these messages: picks and
    /// search from any earlier forward are dropped.
    #[must_use]
    pub fn new(messages: Vec<MediaId>) -> Self {
        Self { messages, status: None, query: String::new(), picked: Vec::new() }
    }

    /// A fresh picker over one status update, the status
    /// viewer's forward row.
    #[must_use]
    pub fn new_status(status: StatusId) -> Self {
        Self {
            messages: Vec::new(),
            status: Some(status),
            query: String::new(),
            picked: Vec::new(),
        }
    }

    /// Toggle one destination. `false` when the pick
    /// would pass [`FORWARD_MAX_TARGETS`], so the caller
    /// can raise the native limit notice; unpicking
    /// always stands.
    pub fn toggle(&mut self, chat_id: ChatId) -> bool {
        if let Some(position) = self.picked.iter().position(|picked| *picked == chat_id) {
            self.picked.remove(position);
            true
        } else if self.picked.len() >= FORWARD_MAX_TARGETS {
            false
        } else {
            self.picked.push(chat_id);
            true
        }
    }

    /// Destinations answering the query, caller order.
    #[must_use]
    pub fn visible<'a>(&self, targets: &'a [ForwardTarget]) -> Vec<&'a ForwardTarget> {
        let query = self.query.trim().to_lowercase();
        targets
            .iter()
            .filter(|target| query.is_empty() || target.name.to_lowercase().contains(&query))
            .collect()
    }

    /// Whether the send button may fire.
    #[must_use]
    pub fn can_send(&self) -> bool {
        (!self.messages.is_empty() || self.status.is_some()) && !self.picked.is_empty()
    }
}

// ----------------------------------------------------------------
// Poll and event creation drafts
// ----------------------------------------------------------------

/// Poll creation draft. Validation is pure so the Send button
/// and the error line can never disagree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollDraft {
    /// The question.
    pub question: String,
    /// Option rows, at least two, at most [`POLL_MAX_OPTIONS`].
    pub options: Vec<String>,
    /// Allow multiple answers.
    pub allow_multiple: bool,
}

impl Default for PollDraft {
    fn default() -> Self {
        Self {
            question: String::new(),
            options: vec![String::new(), String::new()],
            allow_multiple: false,
        }
    }
}

impl PollDraft {
    /// Add an option row; `false` at the native cap.
    pub fn add_option(&mut self) -> bool {
        if self.options.len() >= POLL_MAX_OPTIONS {
            return false;
        }
        self.options.push(String::new());
        true
    }

    /// Remove an option row; the last two rows always stand.
    pub fn remove_option(&mut self, index: usize) -> bool {
        if self.options.len() <= 2 || index >= self.options.len() {
            return false;
        }
        self.options.remove(index);
        true
    }

    /// Non-empty options, trimmed, in row order.
    #[must_use]
    pub fn filled_options(&self) -> Vec<&str> {
        self.options
            .iter()
            .map(|option| option.trim())
            .filter(|option| !option.is_empty())
            .collect()
    }

    /// Why sending is blocked, as a catalog key in the
    /// egui wording, or `None`.
    #[must_use]
    pub fn validation_error(&self) -> Option<&'static str> {
        if self.question.trim().is_empty() || self.filled_options().len() < 2 {
            Some("poll.error_needs_question_and_options")
        } else {
            None
        }
    }

    /// Whether Send poll may fire.
    #[must_use]
    pub fn can_send(&self) -> bool {
        self.validation_error().is_none()
    }
}

/// Event creation draft. Dates and times stay text in the
/// native `YYYY-MM-DD` and `HH:MM` shapes the egui form
/// collects; validation parses them here, once.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EventDraft {
    /// Event name, required.
    pub name: String,
    /// Description; empty hides it.
    pub description: String,
    /// Start date, `YYYY-MM-DD`.
    pub start_date: String,
    /// Start time, `HH:MM`.
    pub start_time: String,
    /// End date, `YYYY-MM-DD`; empty means same day as start.
    pub end_date: String,
    /// End time, `HH:MM`; empty means no end.
    pub end_time: String,
    /// Location line; empty hides it.
    pub location: String,
    /// Call or meeting link; empty hides it.
    pub link: String,
    /// Allow extra guests.
    pub allow_extra_guests: bool,
}

/// Minutes since a fixed civil epoch for a `YYYY-MM-DD` date
/// plus `HH:MM` time, or `None` when either shape is wrong.
/// Days use the proleptic Gregorian calendar.
#[must_use]
pub fn event_minutes(date: &str, time: &str) -> Option<i64> {
    let mut date_parts = date.trim().split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: i64 = date_parts.next()?.parse().ok()?;
    let day: i64 = date_parts.next()?.parse().ok()?;
    if date_parts.next().is_some() || !(1..=12).contains(&month) || day < 1 {
        return None;
    }
    // A real calendar day only: 31 February is no date
    // the form may send, the egui parser's rule.
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_len = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
        [(month - 1) as usize];
    if day > month_len {
        return None;
    }
    let mut time_parts = time.trim().split(':');
    let hour: i64 = time_parts.next()?.parse().ok()?;
    let minute: i64 = time_parts.next()?.parse().ok()?;
    if time_parts.next().is_some() || !(0..=23).contains(&hour) || !(0..=59).contains(&minute) {
        return None;
    }
    // Days from civil (Howard Hinnant's algorithm), so end
    // after start compares across month and year edges.
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    // On the model's wall-minute grid: days since the
    // unix epoch, so a form instant and a wire instant
    // name the same wall reading.
    let days = era * 146_097 + doe - 719_468;
    Some(days * 1440 + hour * 60 + minute)
}

impl EventDraft {
    /// Why creating is blocked, as the egui catalog key
    /// naming the refusal, or `None`. An empty end time
    /// is no end at all and the end date beside it is
    /// ignored, the egui `validate_event_draft` rule:
    /// the edit seed of an event without an end carries
    /// the start date in the end date field, and that
    /// shape must save as it stands.
    #[must_use]
    pub fn validation_error(&self) -> Option<&'static str> {
        if self.name.trim().is_empty() {
            return Some("event.error_name");
        }
        let Some(start) = event_minutes(&self.start_date, &self.start_time) else {
            return Some("event.error_start");
        };
        if !self.end_time.trim().is_empty() {
            let end_date =
                if self.end_date.trim().is_empty() { &self.start_date } else { &self.end_date };
            // A malformed end reads as the format
            // refusal, only an end at or before the
            // start as the order one, the egui split.
            match event_minutes(end_date, &self.end_time) {
                Some(end) if end > start => {}
                Some(_) => return Some("event.error_end"),
                None => return Some("event.error_start"),
            }
        }
        None
    }

    /// Whether Create event may fire.
    #[must_use]
    pub fn can_create(&self) -> bool {
        self.validation_error().is_none()
    }

    /// The draft an edit submits: moving the start date
    /// alone moves an untouched end date by the same
    /// delta, so the end never lands before the new
    /// start on a date-only edit, the egui
    /// `submit_event_edit` rule. An end date the user
    /// touched, or no end at all, stands as typed.
    #[must_use]
    pub fn for_edit_submit(&self, original_start_date: &str, original_end_date: &str) -> Self {
        let mut draft = self.clone();
        if draft.end_time.trim().is_empty() || draft.end_date.trim() != original_end_date {
            return draft;
        }
        let (Some(original), Some(moved)) = (
            event_minutes(original_start_date, "00:00"),
            event_minutes(&draft.start_date, "00:00"),
        ) else {
            return draft;
        };
        let delta_days = (moved - original) / 1440;
        if delta_days != 0 {
            if let Some(end) = event_minutes(&draft.end_date, "00:00") {
                let (year, month, day) = civil_from_wall_minutes(end + delta_days * 1440);
                draft.end_date = format!("{year:04}-{month:02}-{day:02}");
            }
        }
        draft
    }
}

// ----------------------------------------------------------------
// Actions
// ----------------------------------------------------------------

/// Which search field a clear tap belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SearchTarget {
    /// Gallery search.
    Gallery,
    /// Emoji, sticker and GIF picker search.
    Picker,
    /// Location place search.
    Location,
    /// Contact search.
    Contact,
    /// Forward destination search.
    Forward,
}

/// Which text field asks for focus. Editing belongs to the
/// caller's text field; these rows only paint and ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldId {
    /// Gallery search.
    GallerySearch,
    /// Picker search.
    PickerSearch,
    /// Staged caption.
    Caption,
    /// Location place search.
    LocationSearch,
    /// Location place name.
    LocationName,
    /// Contact search.
    ContactSearch,
    /// Forward destination search.
    ForwardSearch,
    /// Poll question.
    PollQuestion,
    /// One poll option row.
    PollOption(usize),
    /// Event name.
    EventName,
    /// Event description.
    EventDescription,
    /// Event start date.
    EventStartDate,
    /// Event start time.
    EventStartTime,
    /// Event end date.
    EventEndDate,
    /// Event end time.
    EventEndTime,
    /// Event location.
    EventLocation,
    /// Event link.
    EventLink,
}

/// Everything these surfaces can ask the caller to do. State
/// mutations the caller applies to its own state structs
/// (tab, selection, draft edits) are reported, never applied
/// here, so render stays stateless.
#[derive(Debug, Clone, PartialEq)]
pub enum MediaAction {
    /// Close the gallery.
    CloseGallery,
    /// Switch gallery tab.
    SelectTab(GalleryTab),
    /// A gallery item was tapped outside selection mode.
    OpenItem(MediaId),
    /// A gallery item was tapped in selection mode, or long
    /// pressed into it.
    ToggleSelect(MediaId),
    /// Enter selection mode with nothing picked yet.
    EnterSelection,
    /// Select every visible item.
    SelectAllVisible,
    /// Leave selection mode.
    ClearSelection,
    /// Forward the selection.
    ForwardSelection,
    /// Delete the selection for me. The first tap arms
    /// [`GalleryState::delete_armed`] and deletes
    /// nothing; the armed tap fires, gated per item by
    /// [`delete_eligible`].
    DeleteSelection,
    /// Open an item's context menu.
    OpenItemMenu(MediaId),
    /// Close the item context menu.
    CloseItemMenu,
    /// An item menu row was picked.
    Item {
        /// The item the menu stood on.
        id: MediaId,
        /// The picked row.
        action: ItemAction,
    },
    /// Close the viewer overlay.
    ViewerClose,
    /// Previous viewable item.
    ViewerPrevious,
    /// Next viewable item.
    ViewerNext,
    /// The stage play disc on a video with no player
    /// yet: fetch (or retry) its moving picture.
    ViewerTogglePlay,
    /// One gesture on the real video transport bar
    /// (play or pause, seek, mute), applied to the
    /// caller's player.
    ViewerTransport(crate::video_stage::TransportAction),
    /// Zoom the photo one step in.
    ViewerZoomIn,
    /// Zoom the photo one step out.
    ViewerZoomOut,
    /// Reset photo zoom to fit.
    ViewerZoomReset,
    /// Show or hide viewer chrome.
    ViewerToggleChrome,
    /// Toggle fullscreen; the shell owns the window.
    ViewerToggleFullscreen,
    /// Jump the viewer to a strip item.
    ViewerJump(MediaId),
    /// Open or close the viewer's overflow sheet.
    ViewerToggleOverflow,
    /// A viewer overflow row was picked.
    ViewerOverflow {
        /// The item the sheet stood on.
        id: MediaId,
        /// The picked row.
        action: ViewerOverflow,
    },
    /// An attach row was picked.
    Attach(AttachKind),
    /// Close the attach menu.
    CloseAttach,
    /// Remove one staged attachment.
    RemoveStaged(u64),
    /// Open the photo editor on one staged photo. Only a
    /// photo tile offers it; a GIF never does, its
    /// animation would flatten.
    EditStaged(u64),
    /// Flip view-once on the single staged photo or video.
    ToggleStagedViewOnce,
    /// Flip the HD quality choice on one staged photo,
    /// the tray chip the egui stage preview carries.
    ToggleStagedHd(u64),
    /// Move one staged item one place earlier (-1) or
    /// later (+1) in the album, so the send order and
    /// the caption's first file follow the tray order
    /// the user arranged, the native album reorder.
    MoveStaged(u64, isize),
    /// Send the staged attachments with the caption.
    SendStaged,
    /// Switch picker tab.
    SelectPickerTab(PickerTab),
    /// Switch emoji category.
    SelectEmojiCategory(EmojiCategory),
    /// Pick a skin tone.
    SetSkinTone(SkinTone),
    /// Open a sticker pack; `None` is favorites and recents.
    SelectStickerPack(Option<usize>),
    /// Insert an emoji glyph (skin tone already applied by
    /// the caller when the glyph takes one).
    PickEmoji(String),
    /// Send a sticker.
    PickSticker(u64),
    /// Favorite or unfavorite a sticker.
    ToggleStickerFavorite(u64),
    /// Send a local GIF.
    PickGif(u64),
    /// Take the photo from the live camera preview.
    CameraTakePhoto,
    /// Close the camera dialog without staging.
    CameraCancel,
    /// Run the place search.
    LocationSearch,
    /// Pick a place result by index.
    PickPlace(usize),
    /// Zoom the map by steps.
    LocationZoomBy(i16),
    /// Send the pinned location.
    SendLocation,
    /// Close the location picker.
    CloseLocation,
    /// Toggle one contact.
    ToggleContact(u64),
    /// Send the picked contacts.
    SendContacts,
    /// Close the contact picker.
    CloseContacts,
    /// Toggle one forward destination.
    ToggleForwardTarget(ChatId),
    /// Forward to every picked destination.
    SendForward,
    /// Close the forward picker.
    CloseForward,
    /// Add a poll option row.
    PollAddOption,
    /// Remove a poll option row.
    PollRemoveOption(usize),
    /// Flip allow multiple answers.
    PollToggleMultiple,
    /// Send the poll.
    SendPoll,
    /// Close poll creation.
    ClosePoll,
    /// Flip allow extra guests.
    EventToggleExtraGuests,
    /// Create the event.
    CreateEvent,
    /// Close event creation.
    CloseEvent,
    /// A text field asks for focus and editing.
    FocusField(FieldId),
    /// Clear a search field.
    ClearSearch(SearchTarget),
}

/// Callback into the caller entity, one action per tap. A
/// plain function pointer, like `primitives::PickHandler`.
pub type MediaHandler<T> = fn(&mut T, MediaAction, &mut Context<T>);

// ----------------------------------------------------------------
// Props
// ----------------------------------------------------------------

/// Everything one frame of the gallery paints.
#[derive(Clone, Copy)]
pub struct GalleryProps<'a> {
    /// Tokens for the active scheme.
    pub theme: Theme,
    /// Caller-owned gallery state.
    pub state: &'a GalleryState,
    /// Caller-resolved items, newest first.
    pub items: &'a [MediaItem],
    /// Content width the grid sizes off, padding excluded.
    pub width: f32,
    /// Playback facts while the caller's player stands
    /// on the viewer's video item.
    pub playback: Option<&'a crate::status::VideoPlayback>,
    /// Locale for the transport words and the viewer's
    /// fullscreen toggle.
    pub locale: Locale,
}

impl<'a> GalleryProps<'a> {
    /// A gallery at drawer content width, not a channel.
    #[must_use]
    pub fn new(theme: Theme, state: &'a GalleryState, items: &'a [MediaItem]) -> Self {
        Self { theme, state, items, width: 376.0, playback: None, locale: Locale::default() }
    }
}

/// Everything one frame of the viewer paints. The strip is
/// the viewable items in gallery order; `position` is the
/// current item's index and the strip length.
#[derive(Clone, Copy)]
pub struct ViewerProps<'a> {
    /// Tokens for the active scheme.
    pub theme: Theme,
    /// Caller-owned viewer state.
    pub state: &'a ViewerState,
    /// The item on stage.
    pub item: &'a MediaItem,
    /// Viewable items for the thumbnail strip.
    pub strip: &'a [&'a MediaItem],
    /// Stage width the seek bar and photo size off.
    pub width: f32,
    /// Playback facts while the caller's player stands
    /// on this video item; `None` paints the poster
    /// with its play disc, the pre-fetch stage.
    pub playback: Option<&'a crate::status::VideoPlayback>,
    /// Locale for the transport words and the fullscreen
    /// toggle.
    pub locale: Locale,
}

/// Attach menu frame: state plus the rows this chat disables.
#[derive(Debug, Clone, Copy)]
pub struct AttachProps<'a> {
    /// Tokens for the active scheme.
    pub theme: Theme,
    /// Caller-owned menu state.
    pub state: &'a AttachState,
    /// Rows visible but not pickable.
    pub disabled: &'a [AttachKind],
    /// Interface locale for the row labels.
    pub locale: Locale,
}

/// Staged tray frame.
#[derive(Debug, Clone, Copy)]
pub struct StagedProps<'a> {
    /// Tokens for the active scheme.
    pub theme: Theme,
    /// Interface locale, for the editor entry's label.
    pub locale: Locale,
    /// Staged attachments in send order.
    pub items: &'a [StagedItem],
    /// Caption text, edited by the caller.
    pub caption: &'a str,
    /// A send is in flight; Send rests disabled.
    pub sending: bool,
    /// The caption field holds focus.
    pub caption_focused: bool,
    /// The registry stop under the ring, when one stands
    /// on this tray: that control paints its focus ring.
    pub focused_stop: Option<&'a str>,
}

/// Emoji, sticker and GIF picker frame. Every list is the
/// caller's; empty lists render their empty states.
#[derive(Debug, Clone, Copy)]
pub struct PickerProps<'a> {
    /// Tokens for the active scheme.
    pub theme: Theme,
    /// Caller-owned picker state.
    pub state: &'a PickerState,
    /// Emoji entries on offer.
    pub emojis: &'a [EmojiEntry],
    /// Sticker packs on this device.
    pub packs: &'a [StickerPack],
    /// GIFs on this device. No remote catalogue exists.
    pub gifs: &'a [GifItem],
    /// Panel width; grids size off it.
    pub width: f32,
    /// Interface locale for the tab, search and empty
    /// words.
    pub locale: Locale,
}

impl<'a> PickerProps<'a> {
    /// A picker at the standard panel width.
    #[must_use]
    pub fn new(
        theme: Theme,
        state: &'a PickerState,
        emojis: &'a [EmojiEntry],
        packs: &'a [StickerPack],
        gifs: &'a [GifItem],
    ) -> Self {
        Self { theme, state, emojis, packs, gifs, width: PICKER_W, locale: Locale::default() }
    }
}

/// Location picker frame.
#[derive(Clone, Copy)]
pub struct LocationProps<'a> {
    /// Tokens for the active scheme.
    pub theme: Theme,
    /// Caller-owned picker state.
    pub state: &'a LocationState,
    /// Place results for the current query.
    pub places: &'a [PlaceResult],
    /// Map tile image centred on the pin, when resolved.
    pub map: Option<&'a ImageSource>,
    /// Panel width the map sizes off.
    pub width: f32,
    /// Interface locale for the sheet words.
    pub locale: Locale,
}

impl std::fmt::Debug for LocationProps<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocationProps")
            .field("theme", &self.theme)
            .field("state", &self.state)
            .field("places", &self.places)
            .field("map", &self.map.map(|_| "<image>"))
            .field("width", &self.width)
            .finish()
    }
}

/// Contact picker frame.
#[derive(Debug, Clone, Copy)]
pub struct ContactProps<'a> {
    /// Tokens for the active scheme.
    pub theme: Theme,
    /// Caller-owned picker state.
    pub state: &'a ContactState,
    /// Contacts with a phone number, caller order.
    pub contacts: &'a [ContactEntry],
    /// Panel width.
    pub width: f32,
    /// Interface locale for the sheet words.
    pub locale: Locale,
}

/// Forward picker frame.
#[derive(Debug, Clone, Copy)]
pub struct ForwardProps<'a> {
    /// Tokens for the active scheme.
    pub theme: Theme,
    /// Caller-owned picker state.
    pub state: &'a ForwardState,
    /// Destination chats, caller order.
    pub targets: &'a [ForwardTarget],
    /// Panel width.
    pub width: f32,
    /// Interface locale for the sheet words.
    pub locale: Locale,
}

/// Poll creation frame.
#[derive(Debug, Clone, Copy)]
pub struct PollProps<'a> {
    /// Tokens for the active scheme.
    pub theme: Theme,
    /// Caller-owned draft.
    pub draft: &'a PollDraft,
    /// Field holding focus, when one does.
    pub focused: Option<FieldId>,
    /// Panel width.
    pub width: f32,
    /// Interface locale for the sheet words.
    pub locale: Locale,
}

/// Event creation frame; the same form edits one of
/// my own events, title and submit word aside, the
/// egui one-form-two-hosts rule.
#[derive(Debug, Clone, Copy)]
pub struct EventProps<'a> {
    /// Tokens for the active scheme.
    pub theme: Theme,
    /// Caller-owned draft.
    pub draft: &'a EventDraft,
    /// Field holding focus, when one does.
    pub focused: Option<FieldId>,
    /// Panel width.
    pub width: f32,
    /// Editing a standing event: "Edit event" over
    /// "Save changes" instead of the create pair.
    pub editing: bool,
    /// Locale for the title and submit words.
    pub locale: Locale,
    /// Whether submit may fire: the draft's own
    /// validity, or an edit whose untouched end date
    /// shifts with a moved start date.
    pub can_submit: bool,
}

// ----------------------------------------------------------------
// Render helpers
// ----------------------------------------------------------------

/// A round icon control: hit target, hover wash, one action,
/// painting a WDS vector icon through the facade so the
/// chrome never falls back to tofu. `selected` paints the
/// filled variant (the starred state).
#[allow(clippy::too_many_arguments)]
fn icon_button<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    icon: Icon,
    selected: bool,
    ink: crate::theme::Color,
    label: &'static str,
    action: MediaAction,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Stateful<Div> {
    let mark = if selected {
        icons::element_selected(icon, icons::SIZE_MENU, ink)
    } else {
        icons::element_resting(icon, icons::SIZE_MENU, ink)
    };
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .size(px(theme.layout.hit_target_min))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.bg_search.gpui()))
        .child(mark)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }))
}

/// A pill action button; disabled rests in the search rung
/// and answers no click, so a blocked send looks blocked.
fn pill_button<T: 'static>(
    theme: Theme,
    id: &'static str,
    label: String,
    enabled: bool,
    action: MediaAction,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let button = div()
        .id(id)
        .px(px(theme.spacing.s5))
        .py(px(theme.spacing.s2_5))
        .rounded(px(theme.radius.button_medium))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .child(label);
    if enabled {
        button
            .bg(colors.accent.gpui())
            .text_color(colors.on_accent.gpui())
            .cursor_pointer()
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, action.clone(), cx);
            }))
    } else {
        button.bg(colors.bg_search.gpui()).text_color(colors.text_faint.gpui())
    }
}

/// A quiet text button for secondary actions.
fn text_button<T: 'static>(
    theme: Theme,
    id: &'static str,
    label: &'static str,
    action: MediaAction,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(theme.spacing.s3))
        .py(px(theme.spacing.s2))
        .rounded(px(theme.radius.button_medium))
        .text_color(theme.colors.accent.gpui())
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.bg_search.gpui()))
        .child(label)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }))
}

/// A search pill: glyph, query or placeholder, clear control
/// while a query stands. Editing is the caller's text field.
#[allow(clippy::too_many_arguments)]
fn search_field<T: 'static>(
    theme: Theme,
    id: &'static str,
    query: &str,
    placeholder: &'static str,
    field: FieldId,
    target: SearchTarget,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let empty = query.is_empty();
    let mut row = div()
        .id(id)
        .h(px(theme.layout.search_pill))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .rounded(px(theme.radius.small))
        .bg(colors.bg_search.gpui())
        .cursor_pointer()
        .child(icons::element_resting(Icon::Search, icons::SIZE_MENU, colors.text_secondary))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body2))
                .text_color(if empty { colors.text_secondary } else { colors.text_primary }.gpui())
                .child(if empty { placeholder.to_string() } else { query.to_string() }),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, MediaAction::FocusField(field), cx);
        }));
    if !empty {
        row = row.child(
            div()
                .id((id, 1usize))
                .size(px(24.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(icons::element_resting(Icon::X, icons::SIZE_ROW, colors.text_secondary))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, MediaAction::ClearSearch(target), cx);
                })),
        );
    }
    row
}

/// One labelled form field. The value paints as the caller
/// holds it; a tap asks for focus and the caller's text field
/// edits. Focused fields wear the accent edge.
#[allow(clippy::too_many_arguments)]
fn form_field<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    label: &'static str,
    value: &str,
    placeholder: &'static str,
    field: FieldId,
    focused: Option<FieldId>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Div {
    let colors = theme.colors;
    let empty = value.is_empty();
    div()
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s1_5))
        .child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(label),
        )
        .child(
            div()
                .id(id)
                .min_h(px(theme.layout.search_pill))
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s2_5))
                .flex()
                .items_center()
                .rounded(px(theme.radius.small))
                .bg(colors.bg_search.gpui())
                .border_1()
                .border_color(
                    if focused == Some(field) { colors.accent } else { colors.border }.gpui(),
                )
                .cursor_pointer()
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body2))
                        .text_color(
                            if empty { colors.text_secondary } else { colors.text_primary }.gpui(),
                        )
                        .child(if empty { placeholder.to_string() } else { value.to_string() }),
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, MediaAction::FocusField(field), cx);
                })),
        )
}

/// A toggle row: label left, switch right, whole row tappable.
fn toggle_row<T: 'static>(
    theme: Theme,
    id: &'static str,
    label: &'static str,
    on: bool,
    action: MediaAction,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    div()
        .id(id)
        .py(px(theme.spacing.s2_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .child(
            div()
                .flex_1()
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_primary.gpui())
                .child(label),
        )
        .child(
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
                ),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }))
}

/// The native empty state: centred title over its caption,
/// nothing else, centred in the space it is given.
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
                .child(icons::element_resting(icon, icons::SIZE_LARGE, colors.text_secondary)),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.heading))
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

/// An honest square tile for pixels that are not there:
/// loading, failed, not downloaded, or view-once. Never a
/// fake image.
fn tile_placeholder(theme: Theme, icon: Icon, label: &str, size: f32) -> Div {
    stage_placeholder(theme, icon, label, size, size)
}

/// The rectangular form for the viewer stage: the honest
/// placeholder stands at the full stage measure with a
/// vector mark, so a photo without pixels still centers at
/// stage width instead of shrinking the stage to a square.
fn stage_placeholder(theme: Theme, icon: Icon, label: &str, width: f32, height: f32) -> Div {
    let colors = theme.colors;
    div()
        .w(px(width))
        .h(px(height))
        .flex_none()
        .rounded(px(theme.radius.micro))
        .bg(colors.bg_tile.gpui())
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s2))
        .child(icons::element_resting(icon, icons::SIZE_DISPLAY, colors.text_faint))
        .when(!label.is_empty(), |tile| {
            tile.child(
                div()
                    .px(px(theme.spacing.s2))
                    .text_size(px(theme.type_scale.body2))
                    .text_color(colors.text_secondary.gpui())
                    .child(label.to_string()),
            )
        })
}

/// One image at an explicit size with loading and fallback
/// placeholders, so layout never shifts when pixels land.
/// `class` is the asset-cache class the caller registered
/// the source under (media, sticker, or avatar).
/// The caller wraps galleries in `image_cache(retain_all(..))`
/// so these share one scoped cache.
fn sized_image(
    theme: Theme,
    source: &ImageSource,
    class: crate::asset_cache::ImageClass,
    width: f32,
    height: f32,
    fit: ObjectFit,
) -> AnyElement {
    // The paint touch carries the caller's class: a
    // sticker or avatar painted through here must not
    // fall under the stricter media cap.
    crate::asset_cache::touch(source, class);
    let loading = theme;
    let fallback = theme;
    img(source.clone())
        .w(px(width))
        .h(px(height))
        .object_fit(fit)
        .with_loading(move || {
            div()
                .w(px(width))
                .h(px(height))
                .bg(loading.colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(
                    Icon::Image,
                    icons::SIZE_MENU,
                    loading.colors.text_secondary,
                ))
                .into_any_element()
        })
        .with_fallback(move || {
            div()
                .w(px(width))
                .h(px(height))
                .bg(fallback.colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(
                    Icon::Block,
                    icons::SIZE_MENU,
                    fallback.colors.text_secondary,
                ))
                .into_any_element()
        })
        .into_any_element()
}

/// Panel header for the pickers: close control, title, and an
/// optional trailing action the caller builds.
fn panel_header<T: 'static>(
    theme: Theme,
    title: &'static str,
    locale: Locale,
    close: MediaAction,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Div {
    div()
        .h(px(theme.layout.header))
        .px(px(theme.spacing.s3))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2))
        .child(icon_button(
            theme,
            "media-panel-close",
            Icon::X,
            false,
            theme.colors.text_primary,
            i18n::t("common.close", locale),
            close,
            cx,
            on_action,
        ))
        .child(
            div()
                .flex_1()
                .text_size(px(theme.type_scale.heading))
                .text_color(theme.colors.text_primary.gpui())
                .child(title),
        )
}

/// Error line under a form, danger ink, only while blocked
/// for a reason worth saying before the tap.
fn error_line(theme: Theme, error: Option<&'static str>) -> Div {
    match error {
        Some(error) => div()
            .text_size(px(theme.type_scale.body2))
            .text_color(theme.colors.danger.gpui())
            .child(error),
        None => div(),
    }
}

// ----------------------------------------------------------------
// Gallery render
// ----------------------------------------------------------------

/// Render the gallery: header, search, tabs with counts, then
/// the grid or list for the open tab, with the item menu and
/// viewer overlays on top when open. The caller places it as
/// a panel column (per chat) or the main column (global); it
/// never positions itself. Thumbnails decode through one
/// scoped `image_cache(retain_all(scope.cache_id()))`.
pub fn render_gallery<T: 'static>(
    props: &GalleryProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let state = props.state;
    let visible = state.visible(props.items);
    let counts = state.counts(props.items);
    let mut root = div()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.colors.bg_panel.gpui())
        .text_color(theme.colors.text_primary.gpui())
        .child(gallery_header(props, cx, on_action))
        .child(div().px(px(theme.spacing.s4)).pb(px(theme.spacing.s3)).child(search_field(
            theme,
            "media-gallery-search",
            &state.query,
            i18n::t("gallery.search_hint", props.locale),
            FieldId::GallerySearch,
            SearchTarget::Gallery,
            cx,
            on_action,
        )))
        .child(gallery_tabs(props, counts, cx, on_action));
    if state.selecting {
        root = root.child(selection_bar(props, cx, on_action));
    }
    let (body, virtualized): (AnyElement, bool) = if visible.is_empty() {
        (gallery_empty(props).into_any_element(), false)
    } else if state.tab.is_grid() {
        gallery_grid(props, &visible, cx, on_action)
    } else {
        gallery_rows(props, &visible, cx, on_action)
    };
    // Record the gallery identity at any count, so a
    // scope, tab or query that virtualized still breaks
    // the standing key: coming back below the line to
    // another list opens at the top, never stale.
    state.standing_scroll.reset_for(gallery_key(state));
    root = root.child(if virtualized {
        // The row window owns the scroll past the line; no
        // outer scroller nests around it.
        div().flex_1().min_h(px(0.0)).flex().flex_col().child(body).into_any_element()
    } else {
        // Below the line the standing paint scrolls here
        // on the keyed handle above.
        div()
            .id("media-gallery-scroll")
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(state.standing_scroll.handle())
            .flex()
            .flex_col()
            .child(body)
            .into_any_element()
    });
    let mut stack = div().size_full().relative().child(root);
    if let Some(menu_id) = state.menu_for {
        if let Some(item) = props.items.iter().find(|item| item.id == menu_id) {
            stack = stack.child(item_menu(props, item, cx, on_action));
        }
    }
    if let Some(viewer) = &state.viewer {
        if let Some(item) = props.items.iter().find(|item| item.id == viewer.current) {
            let strip: Vec<&MediaItem> = props
                .items
                .iter()
                .filter(|item| state.scope.contains(item))
                .filter(|item| item.kind.viewable() && !item.view_once)
                .collect();
            let viewer_props = ViewerProps {
                theme,
                state: viewer,
                item,
                strip: &strip,
                width: props.width,
                playback: props.playback,
                locale: props.locale,
            };
            stack = stack.child(
                div().absolute().top(px(0.0)).left(px(0.0)).size_full().child(render_viewer(
                    &viewer_props,
                    cx,
                    on_action,
                )),
            );
        }
    }
    image_cache(retain_all(state.scope.cache_id())).child(stack).into_any_element()
}

fn gallery_header<T: 'static>(
    props: &GalleryProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Div {
    let theme = props.theme;
    let state = props.state;
    let subtitle = match &state.scope {
        GalleryScope::Global => i18n::t("gallery.subtitle_global", props.locale).to_string(),
        GalleryScope::Chat { .. } => i18n::t("profile.media", props.locale).to_string(),
    };
    div()
        .h(px(theme.layout.header))
        .px(px(theme.spacing.s3))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2))
        .child(icon_button(
            theme,
            "media-gallery-close",
            Icon::ArrowBack,
            false,
            theme.colors.text_primary,
            i18n::t("common.back", props.locale),
            MediaAction::CloseGallery,
            cx,
            on_action,
        ))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .child(
                    div()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.heading))
                        .child(state.scope.title(props.locale).to_string()),
                )
                .child(
                    div()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(theme.colors.text_secondary.gpui())
                        .child(subtitle),
                ),
        )
        .when(!state.selecting, |header| {
            header.child(text_button(
                theme,
                "media-gallery-select",
                i18n::t("gallery.select", props.locale),
                MediaAction::EnterSelection,
                cx,
                on_action,
            ))
        })
}

fn gallery_tabs<T: 'static>(
    props: &GalleryProps<'_>,
    counts: TabCounts,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let tabs: Vec<AnyElement> = GalleryTab::ALL
        .iter()
        .enumerate()
        .map(|(index, tab)| {
            let tab = *tab;
            let active = props.state.tab == tab;
            div()
                .id(("media-gallery-tab", index))
                .flex_1()
                .h(px(TAB_H))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(theme.spacing.half))
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_search.gpui()))
                .child(
                    div()
                        .text_size(px(theme.type_scale.body2))
                        .font_weight(if active { FontWeight::MEDIUM } else { FontWeight::NORMAL })
                        .text_color(
                            if active { colors.text_primary } else { colors.text_secondary }.gpui(),
                        )
                        .child(format!("{} ({})", tab.label(props.locale), counts.of(tab))),
                )
                .child(
                    div().w_full().h(px(2.0)).bg(if active {
                        colors.accent
                    } else {
                        colors.border
                    }
                    .gpui()),
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, MediaAction::SelectTab(tab), cx);
                }))
                .into_any_element()
        })
        .collect();
    div().px(px(theme.spacing.s4)).flex().children(tabs)
}

fn selection_bar<T: 'static>(
    props: &GalleryProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Div {
    let theme = props.theme;
    let count = props.state.selection.len();
    div()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2))
        .bg(theme.colors.chip_active.gpui())
        .child(div().flex_1().text_size(px(theme.type_scale.body2)).child(i18n::tf(
            "conversation.selected_count",
            props.locale,
            &[("count", &count.to_string())],
        )))
        .child(text_button(
            theme,
            "media-selection-all",
            i18n::t("gallery.select_all", props.locale),
            MediaAction::SelectAllVisible,
            cx,
            on_action,
        ))
        .when(count > 0, |bar| {
            bar.child(text_button(
                theme,
                "media-selection-forward",
                i18n::t("gallery.forward", props.locale),
                MediaAction::ForwardSelection,
                cx,
                on_action,
            ))
            .child(text_button(
                theme,
                "media-selection-delete",
                i18n::t(
                    if props.state.delete_armed {
                        "conversation.delete_selected_confirm"
                    } else {
                        "common.delete"
                    },
                    props.locale,
                ),
                MediaAction::DeleteSelection,
                cx,
                on_action,
            ))
        })
        .child(text_button(
            theme,
            "media-selection-clear",
            i18n::t("common.cancel", props.locale),
            MediaAction::ClearSelection,
            cx,
            on_action,
        ))
}

fn gallery_empty(props: &GalleryProps<'_>) -> Div {
    let theme = props.theme;
    let state = props.state;
    if !state.query.trim().is_empty() {
        return empty_state(
            theme,
            Icon::Search,
            i18n::tf("gallery.no_results_for", props.locale, &[("query", state.query.trim())]),
            i18n::t("gallery.try_different_search", props.locale).to_string(),
        );
    }
    let global = matches!(state.scope, GalleryScope::Global);
    let (title, body) = state.tab.empty(global, props.locale);
    let icon = match state.tab {
        GalleryTab::Photos => Icon::Image,
        GalleryTab::Videos => Icon::Play,
        GalleryTab::Documents => Icon::Document,
        GalleryTab::Links => Icon::Link,
    };
    empty_state(theme, icon, title.to_string(), body.to_string())
}

/// The gallery list identity the scroll states key on:
/// scope chat (none for the global gallery), tab and
/// search query.
fn gallery_key(state: &GalleryState) -> (Option<u32>, GalleryTab, &str) {
    let chat = match &state.scope {
        GalleryScope::Global => None,
        GalleryScope::Chat { chat, .. } => Some(chat.0),
    };
    (chat, state.tab, state.query.as_str())
}

fn gallery_grid<T: 'static>(
    props: &GalleryProps<'_>,
    visible: &[&MediaItem],
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> (AnyElement, bool) {
    let theme = props.theme;
    let columns = grid_columns(props.width);
    let cell = grid_cell(props.width, columns);
    if crate::r#virtual::virtualizes(visible.len()) {
        // Another scope, tab or query opens the grid at
        // the top, the rows' keyed contract.
        props.state.grid_scroll.reset_for(gallery_key(props.state));
        // Chunked uniform rows: only the visible window of
        // rows builds its cells, however many thousands of
        // items stand behind it. The snapshot is owned so
        // the processor never borrows the caller's slice.
        let rows = crate::r#virtual::grid_rows(visible.len(), columns);
        let snapshot: std::rc::Rc<[MediaItem]> =
            visible.iter().map(|item| (*item).clone()).collect::<Vec<_>>().into();
        let state = props.state.clone();
        let locale = props.locale;
        let list = uniform_list(
            "media-gallery-grid",
            rows,
            cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                range
                    .map(|row_index| {
                        let start = row_index * columns;
                        let end = (start + columns).min(snapshot.len());
                        let cells: Vec<AnyElement> = (start..end)
                            .map(|index| {
                                media_cell(
                                    theme,
                                    locale,
                                    &state,
                                    &snapshot[index],
                                    cell,
                                    index,
                                    cx,
                                    on_action,
                                )
                                .into_any_element()
                            })
                            .collect();
                        div()
                            .px(px(theme.spacing.s4))
                            .pb(px(GRID_GAP))
                            .flex()
                            .gap(px(GRID_GAP))
                            .children(cells)
                            .into_any_element()
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(props.state.grid_scroll.handle())
        .size_full();
        return (
            div().flex_1().min_h(px(0.0)).pt(px(theme.spacing.s3)).child(list).into_any_element(),
            true,
        );
    }
    let rows: Vec<AnyElement> = visible
        .chunks(columns)
        .enumerate()
        .map(|(row_index, chunk)| {
            let cells: Vec<AnyElement> = chunk
                .iter()
                .enumerate()
                .map(|(col_index, item)| {
                    media_cell(
                        theme,
                        props.locale,
                        props.state,
                        item,
                        cell,
                        row_index * columns + col_index,
                        cx,
                        on_action,
                    )
                    .into_any_element()
                })
                .collect();
            div().flex().gap(px(GRID_GAP)).children(cells).into_any_element()
        })
        .collect();
    (
        div()
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s3))
            .flex()
            .flex_col()
            .gap(px(GRID_GAP))
            .children(rows)
            .into_any_element(),
        false,
    )
}

/// One overlay disc or badge a media tile can carry. The
/// gallery tile, the sticker picker cell and the favorites
/// grid share this vocabulary so a disc keeps one corner and
/// one paint rank on every surface: play rests in the
/// center, duration bottom right, the starred glyph bottom
/// left, progress along the bottom edge, the sticker
/// favorite disc top right and the selection disc top left.
/// No two anchors collide, and selection paints last so its
/// check is never covered by a disc under it. Gallery tiles
/// carry no kebab disc and no favorite disc; the sticker
/// cell carries only the favorite disc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TileDisc {
    /// Video play disc, gallery tile center.
    Play,
    /// Video duration badge, gallery tile bottom right.
    Duration,
    /// Starred glyph, gallery tile bottom left.
    Starred,
    /// Download progress bar, gallery tile bottom edge.
    Progress,
    /// Sticker favorite disc, picker cell top right.
    Favorite,
    /// Selection check disc, gallery tile top left.
    Selection,
}

/// Which corner or edge a [`TileDisc`] anchors to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiscAnchor {
    /// Tile center.
    Center,
    /// Bottom right corner.
    BottomRight,
    /// Bottom left corner.
    BottomLeft,
    /// Along the bottom edge.
    BottomEdge,
    /// Top right corner.
    TopRight,
    /// Top left corner.
    TopLeft,
}

impl TileDisc {
    /// The anchor this disc keeps on every surface.
    #[must_use]
    pub const fn anchor(self) -> DiscAnchor {
        match self {
            Self::Play => DiscAnchor::Center,
            Self::Duration => DiscAnchor::BottomRight,
            Self::Starred => DiscAnchor::BottomLeft,
            Self::Progress => DiscAnchor::BottomEdge,
            Self::Favorite => DiscAnchor::TopRight,
            Self::Selection => DiscAnchor::TopLeft,
        }
    }
}

/// Paint order for tile discs, first painted first. The
/// gallery cell builds its overlays by walking this list,
/// so the order a test locks is the order on screen.
pub const TILE_DISC_PAINT_ORDER: [TileDisc; 6] = [
    TileDisc::Play,
    TileDisc::Duration,
    TileDisc::Starred,
    TileDisc::Progress,
    TileDisc::Favorite,
    TileDisc::Selection,
];

/// Make one gallery tile or row a keyboard stop and wire
/// its keys through [`gallery_tile_key`]: Menu or Shift+F10
/// opens the same item menu a right click or the row menu
/// control opens, Escape unwinds one layer. The caller
/// stamps the role and label; this only adds the tab stop,
/// the announced shortcut and the key handler.
fn with_tile_keyboard<T: 'static>(
    element: Stateful<Div>,
    id: MediaId,
    state: &GalleryState,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Stateful<Div> {
    let menu_open = state.menu_for.is_some();
    let viewer_open = state.viewer.is_some();
    let selecting = state.selecting;
    element.tab_index(0).aria_keyshortcuts("Shift+F10").on_key_down(cx.listener(
        move |this, event: &KeyDownEvent, _window, cx| {
            let modifiers = event.keystroke.modifiers;
            let action = gallery_tile_key(
                event.keystroke.key.as_str(),
                modifiers.shift,
                modifiers.control,
                modifiers.alt,
                modifiers.platform,
                menu_open,
                viewer_open,
                selecting,
            );
            let action = match action {
                Some(GalleryTileKey::OpenItemMenu) => MediaAction::OpenItemMenu(id),
                Some(GalleryTileKey::CloseItemMenu) => MediaAction::CloseItemMenu,
                Some(GalleryTileKey::CloseViewer) => MediaAction::ViewerClose,
                Some(GalleryTileKey::ClearSelection) => MediaAction::ClearSelection,
                None => return,
            };
            cx.stop_propagation();
            on_action(this, action, cx);
        },
    ))
}

/// [`with_tile_keyboard`] for a row built inside a
/// `gpui::list` closure, which receives no entity context:
/// the weak entity answers the key through the same
/// [`gallery_tile_key`] mapping.
fn with_tile_keyboard_weak<T: 'static>(
    element: Stateful<Div>,
    id: MediaId,
    state: &GalleryState,
    weak: &gpui::WeakEntity<T>,
    on_action: MediaHandler<T>,
) -> Stateful<Div> {
    let menu_open = state.menu_for.is_some();
    let viewer_open = state.viewer.is_some();
    let selecting = state.selecting;
    let weak = weak.clone();
    element.tab_index(0).aria_keyshortcuts("Shift+F10").on_key_down(
        move |event: &KeyDownEvent, _window, app| {
            let modifiers = event.keystroke.modifiers;
            let action = gallery_tile_key(
                event.keystroke.key.as_str(),
                modifiers.shift,
                modifiers.control,
                modifiers.alt,
                modifiers.platform,
                menu_open,
                viewer_open,
                selecting,
            );
            let action = match action {
                Some(GalleryTileKey::OpenItemMenu) => MediaAction::OpenItemMenu(id),
                Some(GalleryTileKey::CloseItemMenu) => MediaAction::CloseItemMenu,
                Some(GalleryTileKey::CloseViewer) => MediaAction::ViewerClose,
                Some(GalleryTileKey::ClearSelection) => MediaAction::ClearSelection,
                None => return,
            };
            let _ = weak.update(app, |this, cx| {
                cx.stop_propagation();
                on_action(this, action, cx);
            });
        },
    )
}

/// One grid cell: cover thumbnail, video play disc and
/// duration, view-once lock with no content, and the
/// selection ring. The tile carries no kebab disc over its
/// corner, the native gallery anatomy the info drawer grid
/// already paints; a tap opens or toggles selection and a
/// right click opens the item context menu, as native
/// does. Document and link rows keep their trailing menu
/// control, the row anatomy.
#[allow(clippy::too_many_arguments)]
fn media_cell<T: 'static>(
    theme: Theme,
    locale: Locale,
    state: &GalleryState,
    item: &MediaItem,
    cell: f32,
    index: usize,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let selected = state.selection.contains(&item.id);
    let content: AnyElement = if item.view_once {
        tile_placeholder(theme, Icon::LooksOne, i18n::t("view_once.label", locale), cell)
            .into_any_element()
    } else {
        match (item.load, item.tile_source()) {
            (LoadState::Ready, Some(source)) => sized_image(
                theme,
                source,
                crate::asset_cache::ImageClass::Media,
                cell,
                cell,
                ObjectFit::Cover,
            ),
            (LoadState::Loading, _) => {
                tile_placeholder(theme, Icon::Image, i18n::t("gallery.loading", locale), cell)
                    .into_any_element()
            }
            (LoadState::Failed, _) => tile_placeholder(
                theme,
                Icon::Block,
                i18n::t("gallery.could_not_load", locale),
                cell,
            )
            .into_any_element(),
            (LoadState::NotDownloaded, _) => tile_placeholder(
                theme,
                Icon::Download,
                i18n::t("menu.save_to_device", locale),
                cell,
            )
            .into_any_element(),
            (LoadState::Ready, None) => {
                tile_placeholder(theme, Icon::Image, item.kind.label(locale), cell)
                    .into_any_element()
            }
        }
    };
    let label = if item.sender.is_empty() {
        item.kind.label(locale).to_string()
    } else {
        i18n::tf(
            "gallery.kind_from",
            locale,
            &[("kind", item.kind.label(locale)), ("sender", &item.sender)],
        )
    };
    let mut tile = div()
        .id(("media-cell", index))
        .role(Role::Button)
        .aria_label(label)
        .aria_selected(selected)
        .size(px(cell))
        .flex_none()
        .relative()
        .rounded(px(theme.radius.micro))
        .overflow_hidden()
        .bg(colors.bg_tile.gpui())
        .cursor_pointer()
        .when(selected, |tile| tile.border_2().border_color(colors.accent.gpui()))
        .child(content);
    for disc in TILE_DISC_PAINT_ORDER {
        tile = match disc {
            TileDisc::Play => match item.kind {
                MediaKind::Video { .. } if !item.view_once => tile.child(
                    div()
                        .absolute()
                        .top(px(cell / 2.0 - 20.0))
                        .left(px(cell / 2.0 - 20.0))
                        .size(px(40.0))
                        .rounded_full()
                        .bg(colors.modal_backdrop.gpui())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icons::element_selected(Icon::Play, icons::SIZE_MENU, ON_SCRIM)),
                ),
                _ => tile,
            },
            TileDisc::Duration => match item.kind {
                MediaKind::Video { duration_secs } if !item.view_once => tile.child(
                    div()
                        .absolute()
                        .right(px(theme.spacing.s1_5))
                        .bottom(px(theme.spacing.s1))
                        .px(px(theme.spacing.s1_5))
                        .py(px(theme.spacing.half))
                        .rounded(px(theme.radius.tiny))
                        .bg(colors.modal_backdrop.gpui())
                        .text_color(ON_SCRIM.gpui())
                        .text_size(px(theme.type_scale.caption))
                        .child(format_duration(duration_secs)),
                ),
                _ => tile,
            },
            TileDisc::Starred => {
                if item.starred {
                    tile.child(
                        div()
                            .absolute()
                            .left(px(theme.spacing.s1_5))
                            .bottom(px(theme.spacing.s1))
                            .child(icons::element_selected(
                                Icon::Star,
                                icons::SIZE_BADGE,
                                colors.warning,
                            )),
                    )
                } else {
                    tile
                }
            }
            TileDisc::Progress => match item.progress {
                Some(progress) => {
                    let fraction =
                        if progress.is_finite() { progress.clamp(0.0, 1.0) } else { 0.0 };
                    tile.child(
                        div()
                            .absolute()
                            .left(px(0.0))
                            .bottom(px(0.0))
                            .w(px(cell * fraction))
                            .h(px(3.0))
                            .bg(colors.accent.gpui()),
                    )
                }
                None => tile,
            },
            // Gallery tiles carry no favorite disc; that disc
            // belongs to the sticker picker cell.
            TileDisc::Favorite => tile,
            TileDisc::Selection => {
                if state.selecting {
                    tile.child(
                        div()
                            .absolute()
                            .top(px(theme.spacing.s2))
                            .left(px(theme.spacing.s2))
                            .size(px(22.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(if selected { colors.accent } else { colors.popup }.gpui())
                            .border_1()
                            .border_color(colors.hairline.gpui())
                            .when(selected, |disc| {
                                disc.child(icons::element_resting(
                                    Icon::Check,
                                    icons::SIZE_BADGE,
                                    colors.on_accent,
                                ))
                            }),
                    )
                } else {
                    tile
                }
            }
        };
    }
    let id = item.id;
    let selecting = state.selecting;
    let tile = tile
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, _event, _window, cx| {
                on_action(this, MediaAction::OpenItemMenu(id), cx);
            }),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            if selecting {
                on_action(this, MediaAction::ToggleSelect(id), cx);
            } else {
                on_action(this, MediaAction::OpenItem(id), cx);
            }
        }));
    with_tile_keyboard(tile, id, state, cx, on_action)
}

/// Document and link rows: icon disc, title over subtitle,
/// menu control at the trailing edge.
fn gallery_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    state: &GalleryState,
    item: &MediaItem,
    index: usize,
    weak: &gpui::WeakEntity<T>,
    on_action: MediaHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let global = matches!(state.scope, GalleryScope::Global);
    let (icon, title, subtitle) = match &item.kind {
        _ if state.tab == GalleryTab::Links && item.link_payload().is_some() => {
            let (url, title) = item.link_payload().expect("checked above");
            let shown =
                if title.is_empty() { link_host(url).to_string() } else { title.to_string() };
            (Icon::Link, shown, url.to_string())
        }
        MediaKind::Document { name, size_bytes, page_count } => {
            let mut parts: Vec<String> = Vec::new();
            if let Some(size) = size_bytes {
                parts.push(format_bytes(*size));
            }
            if let Some(pages) = page_count {
                parts.push(i18n::plural(
                    "message.page_one",
                    "message.pages",
                    u64::from(*pages),
                    locale,
                ));
            }
            let shown = if name.is_empty() {
                i18n::t("message.document", locale).to_string()
            } else {
                name.clone()
            };
            (Icon::Document, shown, parts.join(" \u{b7} "))
        }
        MediaKind::Link { url, title } => {
            let shown = if title.is_empty() { link_host(url).to_string() } else { title.clone() };
            (Icon::Link, shown, url.clone())
        }
        kind => (Icon::Image, kind.label(locale).to_string(), item.caption.clone()),
    };
    let meta = if global && !item.chat_name.is_empty() {
        format!("{} \u{b7} {} \u{b7} {}", item.chat_name, item.sender, item.date_label)
    } else {
        format!("{} \u{b7} {}", item.sender, item.date_label)
    };
    let id = item.id;
    let selecting = state.selecting;
    let selected = state.selection.contains(&item.id);
    let row = div()
        .id(("media-row", index))
        .role(Role::Button)
        .aria_label(title.clone())
        .aria_selected(selected)
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s3))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .when(selected, |row| row.bg(colors.chip_active.gpui()))
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(
            div()
                .size(px(theme.layout.avatar_header))
                .flex_none()
                .rounded(px(theme.radius.small))
                .bg(colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(icon, icons::SIZE_MENU, colors.text_secondary)),
        )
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
                        .text_size(px(theme.type_scale.body2))
                        .child(title),
                )
                .when(!subtitle.is_empty(), |col| {
                    col.child(
                        div()
                            .overflow_hidden()
                            .truncate()
                            .text_size(px(theme.type_scale.caption))
                            .text_color(colors.text_secondary.gpui())
                            .child(subtitle),
                    )
                })
                .child(
                    div()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_faint.gpui())
                        .child(meta),
                ),
        )
        .when(item.starred, |row| {
            row.child(icons::element_selected(Icon::Star, icons::SIZE_ROW, colors.warning))
        })
        .child(
            div()
                .id(("media-row-menu", index))
                .size(px(theme.layout.hit_target_min))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_tile.gpui()))
                .child(icons::element_resting(
                    Icon::MoreVert,
                    icons::SIZE_MENU,
                    colors.text_secondary,
                ))
                .on_click(crate::r#virtual::dispatch(
                    weak,
                    on_action,
                    MediaAction::OpenItemMenu(id),
                    false,
                )),
        )
        .on_click(crate::r#virtual::dispatch(
            weak,
            on_action,
            if selecting { MediaAction::ToggleSelect(id) } else { MediaAction::OpenItem(id) },
            false,
        ));
    with_tile_keyboard_weak(row, id, state, weak, on_action)
}

fn gallery_rows<T: 'static>(
    props: &GalleryProps<'_>,
    visible: &[&MediaItem],
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> (AnyElement, bool) {
    let theme = props.theme;
    let weak = cx.entity().downgrade();
    if crate::r#virtual::virtualizes(visible.len()) {
        // Variable row heights over the flattened items:
        // only the visible window builds, the snapshot owned
        // so the list closure never borrows the caller.
        let items: Vec<crate::r#virtual::RowThunk<T>> = visible
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let item = (*item).clone();
                let state = props.state.clone();
                let locale = props.locale;
                let thunk: crate::r#virtual::RowThunk<T> = std::rc::Rc::new(move |weak| {
                    gallery_row(theme, locale, &state, &item, index, weak, on_action)
                        .into_any_element()
                });
                thunk
            })
            .collect();
        // Keyed by scope, tab and query: another chat,
        // tab or search opens at the top; the visible
        // ids remeasure a same-length swap.
        let revision: Vec<u64> = visible.iter().map(|item| item.id.0).collect();
        let body = crate::r#virtual::paint_items(
            &props.state.rows_scroll,
            items,
            weak,
            true,
            gallery_key(props.state),
            revision,
        );
        return (
            div().flex_1().min_h(px(0.0)).py(px(theme.spacing.s2)).child(body).into_any_element(),
            true,
        );
    }
    let rows: Vec<AnyElement> = visible
        .iter()
        .enumerate()
        .map(|(index, item)| {
            gallery_row(theme, props.locale, props.state, item, index, &weak, on_action)
                .into_any_element()
        })
        .collect();
    (div().py(px(theme.spacing.s2)).flex().flex_col().children(rows).into_any_element(), false)
}

/// The item context menu, anchored top-right of the gallery
/// until the shell's anchored popover lands. Rows and gating
/// are [`item_menu_rows`]; metrics are the context menu's.
fn item_menu<T: 'static>(
    props: &GalleryProps<'_>,
    item: &MediaItem,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let rows: Vec<AnyElement> = item_menu_rows(item)
        .iter()
        .enumerate()
        .map(|(index, action)| {
            let action = *action;
            let id = item.id;
            let label = action.label(item.starred, props.locale);
            a11y::menu_item(label, false)
                .apply(
                    div()
                        .id(("media-item-menu-row", index))
                        .h(px(CONTEXT_ROW_H))
                        .px(px(theme.spacing.s4))
                        .flex()
                        .items_center()
                        .rounded(px(theme.radius.micro))
                        .text_size(px(theme.type_scale.body2))
                        .text_color(
                            if action.danger() {
                                colors.context_menu_danger
                            } else {
                                colors.text_primary
                            }
                            .gpui(),
                        )
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.context_menu_hover().gpui()))
                        .child(label)
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            on_action(this, MediaAction::Item { id, action }, cx);
                        })),
                )
                .into_any_element()
        })
        .collect();
    a11y::menu(i18n::t("gallery.menu", props.locale).to_owned()).apply(
        div()
            .id("media-item-menu")
            .absolute()
            .top(px(theme.layout.header))
            .right(px(theme.spacing.s4))
            .w(px(ITEM_MENU_W))
            .py(px(CONTEXT_PAD_Y))
            .flex()
            .flex_col()
            .bg(colors.context_menu.gpui())
            .border_1()
            .border_color(colors.hairline.gpui())
            .rounded(px(theme.radius.panel))
            .shadow_lg()
            .children(rows),
    )
}

// ----------------------------------------------------------------
// Viewer render
// ----------------------------------------------------------------

/// Render the viewer overlay: scrim, sender header with the
/// item actions, the stage (photo contain with zoom, video
/// poster with play and seek), caption, and the thumbnail
/// strip. Fills its parent; the caller renders it as the top
/// layer and feeds Escape and arrows through [`ViewerState`]
/// and [`GalleryState::escape`]. Its images scope their own
/// `image_cache(retain_all("media-viewer"))`, nested inside
/// the gallery cache when embedded, so closing the viewer
/// drops the full-size decode.
pub fn render_viewer<T: 'static>(
    props: &ViewerProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let colors = theme.colors;
    let state = props.state;
    let item = props.item;
    let viewable: Vec<MediaId> = props.strip.iter().map(|entry| entry.id).collect();
    let position = state.position_in(&viewable).map_or(0, |index| index + 1);
    // The viewer owns the whole surface it stands on: full
    // width and height, flexing inside a row parent and
    // allowed to shrink to it, so header, stage and strip
    // center on the real width instead of huddling at the
    // widest child's measure on the left.
    let mut root = div()
        .w(px(props.width))
        .max_w_full()
        .h_full()
        .flex_1()
        .min_w(px(0.0))
        .relative()
        .flex()
        .flex_col()
        .bg(colors.modal_backdrop.gpui())
        .text_color(ON_SCRIM.gpui());
    if state.chrome {
        root = root.child(viewer_header(props, position, cx, on_action));
    }
    root = root.child(viewer_stage(props, &viewable, cx, on_action));
    if state.chrome {
        if !item.caption.is_empty() && !item.view_once {
            root = root.child(
                div()
                    .w_full()
                    .flex_none()
                    .px(px(theme.spacing.s6))
                    .py(px(theme.spacing.s2))
                    .flex()
                    .justify_center()
                    .text_size(px(theme.type_scale.body2))
                    .line_height(px(theme.type_scale.leading_body2))
                    .child(item.caption.clone()),
            );
        }
        root = root.child(viewer_strip(props, cx, on_action));
        if state.overflow_open {
            // Last child so the sheet paints over the
            // stage it hangs above, anchored under the
            // header's right edge like the egui sheet.
            if let Some(sheet) = viewer_overflow_menu(props, cx, on_action) {
                root = root.child(sheet);
            }
        }
    }
    image_cache(retain_all("media-viewer")).child(root).into_any_element()
}

fn viewer_header<T: 'static>(
    props: &ViewerProps<'_>,
    position: usize,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Div {
    let theme = props.theme;
    let item = props.item;
    let id = item.id;
    let ink = ON_SCRIM;
    div()
        .w_full()
        .flex_none()
        .h(px(theme.layout.header))
        .px(px(theme.spacing.s3))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2))
        .child(icon_button(
            theme,
            "media-viewer-close",
            Icon::X,
            false,
            ink,
            i18n::t("common.close", props.locale),
            MediaAction::ViewerClose,
            cx,
            on_action,
        ))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .child(
                    div()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body))
                        .font_weight(FontWeight::MEDIUM)
                        .child(item.sender.clone()),
                )
                .child(div().text_size(px(theme.type_scale.caption)).child(i18n::tf(
                    "viewer.position",
                    props.locale,
                    &[
                        ("date", &item.date_label),
                        ("position", &position.to_string()),
                        ("total", &props.strip.len().to_string()),
                    ],
                ))),
        )
        // Star, download and forward share the egui top
        // bar's gating: a view-once item carries none of
        // them, and a channel carries no star or forward,
        // the item menu's rule. The star's label flips
        // with the item, as the egui bar's does.
        .when(forward_eligible(item), |header| {
            header.child(icon_button(
                theme,
                "media-viewer-star",
                Icon::Star,
                item.starred,
                ink,
                i18n::t(if item.starred { "menu.unstar" } else { "menu.star" }, props.locale),
                MediaAction::Item { id, action: ItemAction::ToggleStar },
                cx,
                on_action,
            ))
        })
        .when(!item.view_once, |header| {
            header.child(icon_button(
                theme,
                "media-viewer-download",
                Icon::Download,
                false,
                ink,
                i18n::t("menu.save_to_device", props.locale),
                MediaAction::Item { id, action: ItemAction::Download },
                cx,
                on_action,
            ))
        })
        .when(forward_eligible(item), |header| {
            header.child(icon_button(
                theme,
                "media-viewer-forward",
                Icon::Forward,
                false,
                ink,
                i18n::t("gallery.forward", props.locale),
                MediaAction::Item { id, action: ItemAction::Forward },
                cx,
                on_action,
            ))
        })
        .when(!viewer_overflow_rows(item).is_empty(), |header| {
            header.child(icon_button(
                theme,
                "media-viewer-overflow",
                Icon::MoreVert,
                props.state.overflow_open,
                ink,
                i18n::t("conversation.more_options", props.locale),
                MediaAction::ViewerToggleOverflow,
                cx,
                on_action,
            ))
        })
        .child(icon_button(
            theme,
            "media-viewer-fullscreen",
            if props.state.fullscreen { Icon::FullscreenExit } else { Icon::Fullscreen },
            false,
            ink,
            crate::status::s(
                if props.state.fullscreen { "viewer.exit_fullscreen" } else { "viewer.fullscreen" },
                props.locale,
            ),
            MediaAction::ViewerToggleFullscreen,
            cx,
            on_action,
        ))
}

/// The viewer's overflow sheet under the header: the
/// [`viewer_overflow_rows`] in a 208 pt menu at the
/// egui sheet's measure, rows at the context menu's
/// height. `None` when no row applies, so an open flag
/// left standing over an item the rows left paints
/// nothing instead of an empty sheet.
fn viewer_overflow_menu<T: 'static>(
    props: &ViewerProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Option<Stateful<Div>> {
    let theme = props.theme;
    let colors = theme.colors;
    let rows = viewer_overflow_rows(props.item);
    if rows.is_empty() {
        return None;
    }
    let id = props.item.id;
    let cells: Vec<AnyElement> = rows
        .iter()
        .enumerate()
        .map(|(index, action)| {
            let action = *action;
            let label = action.label(props.locale);
            a11y::menu_item(label, false)
                .apply(
                    div()
                        .id(("media-viewer-overflow-row", index))
                        .h(px(CONTEXT_ROW_H))
                        .px(px(theme.spacing.s4))
                        .flex()
                        .items_center()
                        .rounded(px(theme.radius.micro))
                        .text_size(px(theme.type_scale.body2))
                        .text_color(colors.text_primary.gpui())
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.context_menu_hover().gpui()))
                        .child(label)
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            cx.stop_propagation();
                            on_action(this, MediaAction::ViewerOverflow { id, action }, cx);
                        })),
                )
                .into_any_element()
        })
        .collect();
    Some(
        a11y::menu(i18n::t("conversation.more_options", props.locale).to_owned()).apply(
            div()
                .id("media-viewer-overflow-menu")
                .absolute()
                .top(px(theme.layout.header + theme.spacing.s1))
                .right(px(theme.spacing.s3))
                .w(px(208.0))
                .py(px(CONTEXT_PAD_Y))
                .flex()
                .flex_col()
                .bg(colors.context_menu.gpui())
                .border_1()
                .border_color(colors.hairline.gpui())
                .rounded(px(theme.radius.panel))
                .shadow_lg()
                .children(cells),
        ),
    )
}

/// The stage measure for a viewer `width` wide: 86 percent
/// of the surface, floored so a narrow window still stages
/// a usable photo, height at the settled 0.72 ratio. The
/// placeholder and the contain image share this measure, so
/// centering holds with or without pixels.
fn viewer_stage_size(width: f32) -> (f32, f32) {
    let stage_w = (width * 0.86).max(240.0);
    let stage_h = (stage_w * 0.72).max(200.0);
    (stage_w, stage_h)
}

/// What chrome the viewer's video stage wears, the
/// egui `paint_video_stage` branch order: a failure
/// speaks first, a GIF looping under autoplay wears
/// only its badge once a frame presents (nothing while
/// the first frame still decodes), any other standing
/// player takes the transport, and no player yet
/// leaves the poster's play disc as the fetch gesture.
/// View-once and non-video items wear none of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewerVideoChrome {
    Transport,
    GifBadge,
    FailureNote,
    PlayDisc,
    None,
}

fn viewer_video_chrome(
    is_video: bool,
    view_once: bool,
    playback: Option<&crate::status::VideoPlayback>,
) -> ViewerVideoChrome {
    if !is_video || view_once {
        return ViewerVideoChrome::None;
    }
    let Some(playback) = playback else {
        return ViewerVideoChrome::PlayDisc;
    };
    if playback.gif_loop {
        if playback.failed.is_some() {
            return ViewerVideoChrome::FailureNote;
        }
        if playback.frame.is_some() {
            return ViewerVideoChrome::GifBadge;
        }
        return ViewerVideoChrome::None;
    }
    ViewerVideoChrome::Transport
}

fn viewer_stage<T: 'static>(
    props: &ViewerProps<'_>,
    viewable: &[MediaId],
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let state = props.state;
    let item = props.item;
    let (stage_w, stage_h) = viewer_stage_size(props.width);
    let media: AnyElement = if let Some(frame) = props
        .playback
        .and_then(|playback| playback.frame.clone())
        .filter(|_| matches!(item.kind, MediaKind::Video { .. }) && !item.view_once)
    {
        sized_image(
            theme,
            &frame,
            crate::asset_cache::ImageClass::Media,
            stage_w,
            stage_h,
            ObjectFit::Contain,
        )
    } else if item.view_once {
        stage_placeholder(
            theme,
            Icon::LooksOne,
            i18n::t("gallery.view_once_opens", props.locale),
            stage_w,
            stage_h,
        )
        .into_any_element()
    } else {
        match (item.load, item.viewer_source()) {
            (LoadState::Ready, Some(source)) => {
                let zoom = if matches!(item.kind, MediaKind::Photo) { state.zoom } else { 1.0 };
                sized_image(
                    theme,
                    source,
                    crate::asset_cache::ImageClass::Media,
                    stage_w * zoom,
                    stage_h * zoom,
                    ObjectFit::Contain,
                )
            }
            (LoadState::Loading, _) => stage_placeholder(
                theme,
                Icon::Image,
                i18n::t("gallery.loading", props.locale),
                stage_w,
                stage_h,
            )
            .into_any_element(),
            (LoadState::Failed, _) => {
                let label = match item.kind {
                    MediaKind::Video { .. } => i18n::t("viewer.video_failed", props.locale),
                    _ => i18n::t("viewer.photo_failed", props.locale),
                };
                stage_placeholder(theme, Icon::Block, label, stage_w, stage_h).into_any_element()
            }
            (LoadState::NotDownloaded, _) => stage_placeholder(
                theme,
                Icon::Download,
                i18n::t("gallery.download_to_view", props.locale),
                stage_w,
                stage_h,
            )
            .into_any_element(),
            (LoadState::Ready, None) => stage_placeholder(
                theme,
                Icon::Image,
                item.kind.label(props.locale),
                stage_w,
                stage_h,
            )
            .into_any_element(),
        }
    };
    let mut stage = div()
        .id("media-viewer-stage")
        .w_full()
        .flex_1()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .cursor_pointer()
        .child(media)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, MediaAction::ViewerToggleChrome, cx);
        }));
    if state.has_previous(viewable) {
        stage = stage.child(viewer_arrow(theme, true, cx, on_action));
    }
    if state.has_next(viewable) {
        stage = stage.child(viewer_arrow(theme, false, cx, on_action));
    }
    match viewer_video_chrome(
        matches!(item.kind, MediaKind::Video { .. }),
        item.view_once,
        props.playback,
    ) {
        ViewerVideoChrome::Transport => {
            let playback = props.playback.expect("transport chrome stands on a player");
            // The real transport, inside the stage's
            // bottom edge, the egui bar rule for rule.
            let transport = crate::video_stage::TransportState {
                playing: playback.playing,
                position_secs: playback.position_secs,
                duration_secs: playback.duration_secs,
                muted: playback.muted,
                fullscreen: playback.fullscreen,
            };
            let mut foot = div()
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .flex()
                .flex_col()
                .child(crate::video_stage::render_transport(
                    theme,
                    props.locale,
                    &transport,
                    props.width,
                    cx,
                    move |this, action, cx| {
                        on_action(this, MediaAction::ViewerTransport(action), cx);
                    },
                ));
            if let Some(note) = playback.failed.as_deref().or(playback.audio_note.as_deref()) {
                foot = foot.child(crate::video_stage::render_audio_note(theme, note));
            }
            stage = stage.child(foot);
        }
        ViewerVideoChrome::GifBadge => {
            // The looping GIF's whole chrome: the badge
            // at the frame's lower-left, the egui seat.
            // No transport, no disc, no toggle.
            stage = stage.child(
                div()
                    .absolute()
                    .left(px(10.0))
                    .bottom(px(8.0))
                    .text_size(px(theme.type_scale.caption))
                    .text_color(ON_SCRIM.gpui())
                    .child(i18n::t("message.gif", props.locale)),
            );
        }
        ViewerVideoChrome::FailureNote => {
            // A looping GIF that failed speaks its
            // failure and wears nothing else, the egui
            // branch order.
            if let Some(note) = props.playback.and_then(|playback| playback.failed.as_deref()) {
                stage = stage.child(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .right(px(0.0))
                        .bottom(px(0.0))
                        .child(crate::video_stage::render_audio_note(theme, note)),
                );
            }
        }
        ViewerVideoChrome::PlayDisc => {
            // No player yet: the poster stage's play
            // disc is the fetch (or retry) gesture.
            stage = stage.child(
                div()
                    .id("media-viewer-play-disc")
                    .absolute()
                    .left(px((props.width - 64.0) / 2.0))
                    .top(px(180.0))
                    .size(px(64.0))
                    .rounded_full()
                    .bg(theme.colors.modal_backdrop.gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(icons::element_resting(Icon::Play, icons::SIZE_LARGE, ON_SCRIM))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        cx.stop_propagation();
                        on_action(this, MediaAction::ViewerTogglePlay, cx);
                    })),
            );
        }
        ViewerVideoChrome::None => {}
    }
    if matches!(item.kind, MediaKind::Photo) && state.chrome {
        stage = stage.child(
            div()
                .absolute()
                .right(px(theme.spacing.s4))
                .bottom(px(theme.spacing.s4))
                .flex()
                .gap(px(theme.spacing.s1))
                .child(icon_button(
                    theme,
                    "media-viewer-zoom-out",
                    Icon::Minus,
                    false,
                    ON_SCRIM,
                    i18n::t("attach.location_zoom_out", props.locale),
                    MediaAction::ViewerZoomOut,
                    cx,
                    on_action,
                ))
                .child(icon_button(
                    theme,
                    "media-viewer-zoom-reset",
                    Icon::FullscreenExit,
                    false,
                    ON_SCRIM,
                    i18n::t("viewer.reset_zoom", props.locale),
                    MediaAction::ViewerZoomReset,
                    cx,
                    on_action,
                ))
                .child(icon_button(
                    theme,
                    "media-viewer-zoom-in",
                    Icon::Plus,
                    false,
                    ON_SCRIM,
                    i18n::t("attach.location_zoom_in", props.locale),
                    MediaAction::ViewerZoomIn,
                    cx,
                    on_action,
                )),
        );
    }
    stage
}

fn viewer_arrow<T: 'static>(
    theme: Theme,
    previous: bool,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Stateful<Div> {
    let arrow = div()
        .id(if previous { "media-viewer-previous" } else { "media-viewer-next" })
        .absolute()
        .top(px(180.0))
        .size(px(44.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.colors.modal_backdrop.gpui())
        .cursor_pointer()
        .child(icons::element_resting(
            if previous { Icon::ChevronLeft } else { Icon::ChevronRight },
            icons::SIZE_LARGE,
            ON_SCRIM,
        ))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(
                this,
                if previous { MediaAction::ViewerPrevious } else { MediaAction::ViewerNext },
                cx,
            );
        }));
    if previous {
        arrow.left(px(theme.spacing.s4))
    } else {
        arrow.right(px(theme.spacing.s4))
    }
}

fn viewer_strip<T: 'static>(
    props: &ViewerProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let thumb = 56.0;
    let cells: Vec<AnyElement> = props
        .strip
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let current = entry.id == props.state.current;
            let content: AnyElement = match entry.tile_source() {
                Some(source) => sized_image(
                    theme,
                    source,
                    crate::asset_cache::ImageClass::Media,
                    thumb,
                    thumb,
                    ObjectFit::Cover,
                ),
                _ => stage_placeholder(theme, Icon::Image, "", thumb, thumb).into_any_element(),
            };
            let id = entry.id;
            div()
                .id(("media-viewer-strip", index))
                .size(px(thumb))
                .flex_none()
                .rounded(px(theme.radius.micro))
                .overflow_hidden()
                .cursor_pointer()
                .when(current, |cell| cell.border_2().border_color(colors.accent.gpui()))
                .child(content)
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, MediaAction::ViewerJump(id), cx);
                }))
                .into_any_element()
        })
        .collect();
    // Centered under the stage like the native strip; a
    // strip wider than the surface clips symmetrically
    // instead of running off the right edge.
    div()
        .w_full()
        .flex_none()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s3))
        .flex()
        .justify_center()
        .gap(px(GRID_GAP))
        .overflow_hidden()
        .children(cells)
}

// ----------------------------------------------------------------
// Attach and staged render
// ----------------------------------------------------------------

/// Render the attach menu as a floating surface. The caller
/// anchors it above the composer attach button and owns
/// dismissal; rows the chat disables paint faint and answer
/// no click. Returns an empty element while closed.
pub fn render_attach<T: 'static>(
    props: &AttachProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    if !props.state.open {
        return div();
    }
    let rows: Vec<AnyElement> = AttachKind::ALL
        .iter()
        .enumerate()
        .map(|(index, kind)| {
            let kind = *kind;
            let disabled = props.disabled.contains(&kind);
            let highlighted = props.state.highlighted == Some(index);
            let row = div()
                .id(("media-attach-row", index))
                .role(Role::Button)
                .aria_label(kind.label(props.locale))
                .h(px(CONTEXT_ROW_H))
                .px(px(theme.spacing.s4))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .rounded(px(theme.radius.micro))
                .text_size(px(theme.type_scale.body2))
                .text_color(if disabled { colors.text_faint } else { colors.text_primary }.gpui())
                .when(highlighted && !disabled, |row| row.bg(colors.menu_hover().gpui()))
                .child(
                    div()
                        .size(px(theme.layout.hit_target_min))
                        .flex_none()
                        .rounded_full()
                        .bg(colors.bg_tile.gpui())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icons::element_resting(
                            kind.icon(),
                            icons::SIZE_MENU,
                            if disabled { colors.text_faint } else { colors.accent },
                        )),
                )
                .child(div().flex_1().child(kind.label(props.locale)));
            if disabled {
                row.into_any_element()
            } else {
                row.cursor_pointer()
                    .hover(|style| style.bg(colors.menu_hover().gpui()))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, MediaAction::Attach(kind), cx);
                    }))
                    .into_any_element()
            }
        })
        .collect();
    surface(theme).w(px(260.0)).py(px(theme.layout.menu_pad_y)).flex().flex_col().children(rows)
}

/// Render the staged tray above the composer: thumbnails
/// with remove controls, the caption field, the view-once
/// toggle when it applies, and Send. An empty tray renders
/// nothing; staging itself is the caller's file flow.
pub fn render_staged<T: 'static>(
    props: &StagedProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let colors = theme.colors;
    if props.items.is_empty() {
        return div().into_any_element();
    }
    let tile = 72.0;
    let stops = staged_focus_stops(props.items, props.locale, props.sending);
    let tiles: Vec<AnyElement> = props
        .items
        .iter()
        .map(|item| {
            let content: AnyElement = match &item.thumb {
                Some(source) => sized_image(
                    theme,
                    source,
                    crate::asset_cache::ImageClass::Media,
                    tile,
                    tile,
                    ObjectFit::Cover,
                ),
                None => {
                    tile_placeholder(theme, Icon::Document, item.kind.label(props.locale), tile)
                        .into_any_element()
                }
            };
            let id = item.id;
            let editable = staged_photo_editable(item);
            let focused = |stop: String| props.focused_stop == Some(stop.as_str());
            // The tile's controls are siblings, never a
            // button inside a button: the edit surface
            // covers the photo, the remove badge and the
            // HD chip stand over it, and each is its own
            // focus stop in that painted order, the egui
            // tray's separately focusable tile and badge.
            let mut tile_div = div()
                .relative()
                .size(px(tile))
                .rounded(px(theme.radius.small))
                .overflow_hidden()
                .bg(colors.bg_tile.gpui())
                .child(content);
            if editable {
                let stop_id = format!("staged-edit-{id}");
                register_staged_stop(&stops, &stop_id);
                let ring = focused(stop_id.clone());
                tile_div = tile_div.child(
                    div()
                        .id(stop_id)
                        .role(Role::Button)
                        .aria_label(i18n::t("composer.edit_photo", props.locale))
                        .absolute()
                        .top(px(0.0))
                        .left(px(0.0))
                        .size(px(tile))
                        .rounded(px(theme.radius.small))
                        .cursor_pointer()
                        .when(ring, |surface| surface.border_2().border_color(colors.accent.gpui()))
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            on_action(this, MediaAction::EditStaged(id), cx);
                        })),
                );
            }
            let remove_id = format!("staged-remove-{id}");
            register_staged_stop(&stops, &remove_id);
            let remove_ring = focused(remove_id.clone());
            tile_div = tile_div.child(
                div()
                    .id(remove_id)
                    .role(Role::Button)
                    .aria_label(i18n::t("common.remove", props.locale))
                    .absolute()
                    .top(px(theme.spacing.s1))
                    .right(px(theme.spacing.s1))
                    .size(px(22.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(colors.modal_backdrop.gpui())
                    .cursor_pointer()
                    .when(remove_ring, |badge| badge.border_2().border_color(colors.accent.gpui()))
                    .child(icons::element_resting(Icon::X, icons::SIZE_BADGE, ON_SCRIM))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, MediaAction::RemoveStaged(id), cx);
                    })),
            );
            if editable {
                // The HD chip on the staged photo itself,
                // the egui stage preview's top-bar pill at
                // tray scale: on rests on the accent, off
                // on the scrim, and its hint rides the
                // description. A GIF never offers it; only
                // an editable photo is capped.
                let hd_id = format!("staged-hd-{id}");
                register_staged_stop(&stops, &hd_id);
                let hd_ring = focused(hd_id.clone());
                tile_div = tile_div.child(
                    div()
                        .id(hd_id)
                        .role(Role::Button)
                        .aria_label(i18n::t("editor.hd", props.locale))
                        .aria_description(i18n::t("editor.hd_hint", props.locale))
                        .aria_selected(item.hd)
                        .absolute()
                        .bottom(px(theme.spacing.s1))
                        .right(px(theme.spacing.s1))
                        .w(px(36.0))
                        .h(px(22.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(if item.hd { theme.colors.accent } else { theme.colors.modal_backdrop }
                            .gpui())
                        .text_size(px(theme.type_scale.caption))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if item.hd { theme.colors.on_accent } else { ON_SCRIM }.gpui())
                        .cursor_pointer()
                        .when(hd_ring, |chip| chip.border_2().border_color(colors.accent.gpui()))
                        .child(i18n::t("editor.hd", props.locale))
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            on_action(this, MediaAction::ToggleStagedHd(id), cx);
                        })),
                );
            }
            div()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.s1))
                .child(tile_div)
                .child(
                    div()
                        .w(px(tile))
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_secondary.gpui())
                        .child(item.name.clone()),
                )
                .child(
                    div()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_faint.gpui())
                        .child(item.size_label.clone()),
                )
                .into_any_element()
        })
        .collect();
    // The caption field, the view-once toggle and Send
    // paint below the tiles in that order and register
    // as focus stops in the same order, with the egui
    // wording in the standing locale: the caption is a
    // text input carrying its value and hint, the
    // view-once toggle a selected button under its
    // long description, Send a button that rests
    // disabled, answering no click and leaving the
    // stops, while a send stands.
    register_staged_stop(&stops, "media-staged-caption");
    let caption_hint = i18n::t("attach.caption_hint", props.locale);
    let caption_empty = props.caption.is_empty();
    let caption_ring = props.caption_focused || props.focused_stop == Some("media-staged-caption");
    let caption_field = a11y::text_input(caption_hint, props.caption, caption_hint)
        .apply(div().id("media-staged-caption"))
        .min_h(px(theme.layout.search_pill))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2_5))
        .flex()
        .items_center()
        .rounded(px(theme.radius.small))
        .bg(colors.bg_search.gpui())
        .border_1()
        .border_color(if caption_ring { colors.accent } else { colors.border }.gpui())
        .cursor_pointer()
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body2))
                .text_color(
                    if caption_empty { colors.text_secondary } else { colors.text_primary }.gpui(),
                )
                .child(if caption_empty {
                    caption_hint.to_owned()
                } else {
                    props.caption.to_owned()
                }),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, MediaAction::FocusField(FieldId::Caption), cx);
        }));
    let mut tray = surface(theme)
        .p(px(theme.layout.popover_padding))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s3))
        .child(div().flex().gap(px(theme.spacing.s3)).overflow_hidden().children(tiles))
        .child(caption_field);
    if view_once_offered(props.items) {
        register_staged_stop(&stops, "media-staged-view-once");
        let on = props.items[0].view_once;
        let ring = props.focused_stop == Some("media-staged-view-once");
        tray = tray.child(
            a11y::toggle_button(i18n::t("attach.view_once", props.locale), on)
                .apply(div().id("media-staged-view-once"))
                .py(px(theme.spacing.s2_5))
                .px(px(theme.spacing.s2))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .rounded(px(theme.radius.small))
                .cursor_pointer()
                .when(ring, |row| row.border_1().border_color(colors.accent.gpui()))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(theme.type_scale.body2))
                        .text_color(colors.text_primary.gpui())
                        .child(i18n::t("view_once.label", props.locale)),
                )
                .child(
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
                        ),
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, MediaAction::ToggleStagedViewOnce, cx);
                })),
        );
    }
    register_staged_stop(&stops, "media-staged-send");
    let send_label = staged_send_label(props.items.len(), props.sending, props.locale);
    let send_ring = !props.sending && props.focused_stop == Some("media-staged-send");
    let send_button = a11y::button(send_label.clone())
        .with_disabled(props.sending)
        .apply(div().id("media-staged-send"))
        .px(px(theme.spacing.s5))
        .py(px(theme.spacing.s2_5))
        .rounded(px(theme.radius.button_medium))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .when(send_ring, |button| button.border_2().border_color(colors.text_primary.gpui()))
        .child(send_label);
    let send_button = if props.sending {
        send_button
            .bg(colors.bg_search.gpui())
            .text_color(colors.text_faint.gpui())
            .cursor(gpui::CursorStyle::OperationNotAllowed)
    } else {
        send_button
            .bg(colors.accent.gpui())
            .text_color(colors.on_accent.gpui())
            .cursor_pointer()
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, MediaAction::SendStaged, cx);
            }))
    };
    tray.child(div().flex().justify_end().child(send_button)).into_any_element()
}

// ----------------------------------------------------------------
// Emoji, sticker and GIF picker render
// ----------------------------------------------------------------

/// Render the picker panel: tabs, search, then the open tab's
/// grid. The caller anchors it above the composer. Sticker
/// and GIF thumbnails scope one `image_cache(retain_all(..))`;
/// the GIF tab is local only and says so in its empty state.
pub fn render_picker<T: 'static>(
    props: &PickerProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let colors = theme.colors;
    let state = props.state;
    let tabs: Vec<AnyElement> = PickerTab::ALL
        .iter()
        .enumerate()
        .map(|(index, tab)| {
            let tab = *tab;
            let active = state.tab == tab;
            div()
                .id(("media-picker-tab", index))
                .role(Role::Button)
                .aria_label(tab.label(props.locale))
                .aria_selected(active)
                .flex_1()
                .h(px(TAB_H))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(theme.spacing.half))
                .cursor_pointer()
                .child(
                    div()
                        .text_size(px(theme.type_scale.body2))
                        .font_weight(if active { FontWeight::MEDIUM } else { FontWeight::NORMAL })
                        .text_color(
                            if active { colors.text_primary } else { colors.text_secondary }.gpui(),
                        )
                        .child(tab.label(props.locale)),
                )
                .child(
                    div().w_full().h(px(2.0)).bg(if active {
                        colors.accent
                    } else {
                        colors.border
                    }
                    .gpui()),
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, MediaAction::SelectPickerTab(tab), cx);
                }))
                .into_any_element()
        })
        .collect();
    let body: AnyElement = match state.tab {
        PickerTab::Emoji => emoji_body(props, cx, on_action).into_any_element(),
        PickerTab::Stickers => sticker_body(props, cx, on_action).into_any_element(),
        PickerTab::Gifs => gif_body(props, cx, on_action).into_any_element(),
    };
    let panel = surface(theme)
        .w(px(props.width))
        .flex()
        .flex_col()
        .child(div().px(px(theme.spacing.s4)).pt(px(theme.spacing.s3)).flex().children(tabs))
        .child(div().px(px(theme.spacing.s4)).py(px(theme.spacing.s3)).child(search_field(
            theme,
            "media-picker-search",
            &state.query,
            state.tab.search_hint(props.locale),
            FieldId::PickerSearch,
            SearchTarget::Picker,
            cx,
            on_action,
        )))
        .child(
            div()
                .id("media-picker-scroll")
                .h(px(320.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(body),
        );
    image_cache(retain_all("media-picker")).child(panel).into_any_element()
}

fn emoji_body<T: 'static>(
    props: &PickerProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let state = props.state;
    let categories: Vec<AnyElement> = EmojiCategory::ALL
        .iter()
        .enumerate()
        .map(|(index, category)| {
            let category = *category;
            let active = state.category == category && state.query.trim().is_empty();
            div()
                .id(("media-emoji-category", index))
                .role(Role::Button)
                .aria_label(category.label(props.locale))
                .aria_selected(active)
                .size(px(theme.layout.hit_target_min))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .when(active, |disc| disc.bg(colors.chip_active.gpui()))
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_search.gpui()))
                .child(icons::element(
                    category.icon(),
                    icons::SIZE_MENU,
                    if active { colors.accent } else { colors.text_secondary },
                    active,
                ))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, MediaAction::SelectEmojiCategory(category), cx);
                }))
                .into_any_element()
        })
        .collect();
    let tones: Vec<AnyElement> = SkinTone::ALL
        .iter()
        .enumerate()
        .map(|(index, tone)| {
            let tone = *tone;
            let active = state.skin_tone == tone;
            div()
                .id(("media-skin-tone", index))
                .role(Role::Button)
                .aria_label(tone.label(props.locale))
                .aria_selected(active)
                .size(px(theme.layout.hit_target_min))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(theme.type_scale.body))
                .when(active, |disc| disc.bg(colors.chip_active.gpui()))
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_search.gpui()))
                .child(format!("\u{270b}{}", tone.modifier()))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, MediaAction::SetSkinTone(tone), cx);
                }))
                .into_any_element()
        })
        .collect();
    let visible = state.visible_emoji(props.emojis);
    let content: AnyElement = if visible.is_empty() {
        let (title, body) = if !state.query.trim().is_empty() {
            (
                i18n::tf("gallery.no_results_for", props.locale, &[("query", state.query.trim())]),
                i18n::t("gallery.try_different_search", props.locale).to_string(),
            )
        } else if state.category == EmojiCategory::Recent {
            (
                i18n::t("picker.no_recent_emoji_title", props.locale).to_string(),
                i18n::t("picker.no_recent_emoji_body", props.locale).to_string(),
            )
        } else {
            (
                i18n::t("picker.no_emoji_title", props.locale).to_string(),
                i18n::t("picker.no_emoji_body", props.locale).to_string(),
            )
        };
        empty_state(theme, Icon::Smile, title, body).into_any_element()
    } else {
        let cell = (props.width - theme.spacing.s4 * 2.0) / EMOJI_COLS as f32;
        let rows: Vec<AnyElement> = visible
            .chunks(EMOJI_COLS)
            .enumerate()
            .map(|(row_index, chunk)| {
                let cells: Vec<AnyElement> = chunk
                    .iter()
                    .enumerate()
                    .map(|(col_index, entry)| {
                        // The cell paints and inserts the
                        // toned glyph, the egui picker rule.
                        let glyph = apply_skin_tone(&entry.glyph, state.skin_tone);
                        div()
                            .id(("media-emoji-cell", row_index * EMOJI_COLS + col_index))
                            .role(Role::Button)
                            .aria_label(entry.name.clone())
                            .size(px(cell))
                            .flex_none()
                            .rounded(px(theme.radius.small))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(theme.type_scale.headline1))
                            .cursor_pointer()
                            .hover(|style| style.bg(colors.bg_search.gpui()))
                            .child(glyph.clone())
                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                on_action(this, MediaAction::PickEmoji(glyph.clone()), cx);
                            }))
                            .into_any_element()
                    })
                    .collect();
                div().flex().children(cells).into_any_element()
            })
            .collect();
        div().px(px(theme.spacing.s4)).flex().flex_col().children(rows).into_any_element()
    };
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(theme.spacing.s4))
                .pb(px(theme.spacing.s2))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s1))
                .overflow_hidden()
                .children(categories),
        )
        .child(content)
        .child(
            div()
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s2))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s1))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_secondary.gpui())
                        .child(i18n::t("emoji.skin_tone", props.locale)),
                )
                .children(tones),
        )
}

fn sticker_body<T: 'static>(
    props: &PickerProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let state = props.state;
    if props.packs.is_empty() {
        return empty_state(
            theme,
            Icon::Sticker,
            i18n::t("picker.no_stickers_title", props.locale).to_string(),
            i18n::t("pickers.no_packs_yet", props.locale).to_string(),
        );
    }
    let mut pack_row: Vec<AnyElement> = vec![pack_chip(
        theme,
        0,
        None,
        i18n::t("picker.favorites_recents", props.locale).to_string(),
        state.pack.is_none(),
        None,
        cx,
        on_action,
    )];
    for (index, pack) in props.packs.iter().enumerate() {
        let initial =
            pack.name.chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_default();
        pack_row.push(pack_chip(
            theme,
            index + 1,
            Some(initial),
            pack.name.clone(),
            state.pack == Some(index),
            Some(index),
            cx,
            on_action,
        ));
    }
    let visible = state.visible_stickers(props.packs);
    let content: AnyElement = if visible.is_empty() {
        let (title, body) = if !state.query.trim().is_empty() {
            (
                i18n::tf("gallery.no_results_for", props.locale, &[("query", state.query.trim())]),
                i18n::t("gallery.try_different_search", props.locale).to_string(),
            )
        } else if state.pack.is_none() {
            (
                i18n::t("picker.no_favorite_stickers_title", props.locale).to_string(),
                i18n::t("picker.no_favorite_stickers_body", props.locale).to_string(),
            )
        } else {
            (
                i18n::t("picker.no_stickers_title", props.locale).to_string(),
                i18n::t("picker.pack_empty_body", props.locale).to_string(),
            )
        };
        empty_state(theme, Icon::Sticker, title, body).into_any_element()
    } else {
        let cell = (props.width - theme.spacing.s4 * 2.0 - GRID_GAP * (STICKER_COLS - 1) as f32)
            / STICKER_COLS as f32;
        let rows: Vec<AnyElement> = visible
            .chunks(STICKER_COLS)
            .enumerate()
            .map(|(row_index, chunk)| {
                let cells: Vec<AnyElement> = chunk
                    .iter()
                    .enumerate()
                    .map(|(col_index, sticker)| {
                        let index = row_index * STICKER_COLS + col_index;
                        let content: AnyElement = match &sticker.thumb {
                            Some(source) => sized_image(
                                theme,
                                source,
                                crate::asset_cache::ImageClass::Sticker,
                                cell,
                                cell,
                                ObjectFit::Contain,
                            ),
                            None => tile_placeholder(theme, Icon::Sticker, &sticker.label, cell)
                                .into_any_element(),
                        };
                        let id = sticker.id;
                        div()
                            .relative()
                            .size(px(cell))
                            .flex_none()
                            .child(
                                div()
                                    .id(("media-sticker-cell", index))
                                    .role(Role::Button)
                                    .aria_label(sticker.label.clone())
                                    .size(px(cell))
                                    .rounded(px(theme.radius.small))
                                    .overflow_hidden()
                                    .cursor_pointer()
                                    .hover(|style| style.bg(colors.bg_search.gpui()))
                                    .child(content)
                                    .on_click(cx.listener(move |this, _event, _window, cx| {
                                        on_action(this, MediaAction::PickSticker(id), cx);
                                    })),
                            )
                            // The favorite disc keeps the top
                            // right anchor and paint rank of
                            // TileDisc::Favorite, the same in
                            // the favorites grid and a pack.
                            .child(
                                div()
                                    .id(("media-sticker-favorite", index))
                                    .role(Role::Button)
                                    .aria_label(i18n::t(
                                        if sticker.favorite {
                                            "profile.remove_favorite"
                                        } else {
                                            "profile.add_favorite"
                                        },
                                        props.locale,
                                    ))
                                    .absolute()
                                    .top(px(theme.spacing.s1))
                                    .right(px(theme.spacing.s1))
                                    .size(px(24.0))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .child(icons::element(
                                        Icon::Star,
                                        icons::SIZE_ROW,
                                        if sticker.favorite {
                                            colors.warning
                                        } else {
                                            colors.text_faint
                                        },
                                        sticker.favorite,
                                    ))
                                    .on_click(cx.listener(move |this, _event, _window, cx| {
                                        on_action(this, MediaAction::ToggleStickerFavorite(id), cx);
                                    })),
                            )
                            .into_any_element()
                    })
                    .collect();
                div().flex().gap(px(GRID_GAP)).children(cells).into_any_element()
            })
            .collect();
        div()
            .px(px(theme.spacing.s4))
            .flex()
            .flex_col()
            .gap(px(GRID_GAP))
            .children(rows)
            .into_any_element()
    };
    let pack_name = state.pack.and_then(|index| props.packs.get(index)).map_or_else(
        || i18n::t("picker.favorites_recents", props.locale).to_string(),
        |pack| {
            format!(
                "{} \u{b7} {}",
                pack.name,
                i18n::tf(
                    "stickers.pack_count",
                    props.locale,
                    &[("count", &pack.stickers.len().to_string())],
                )
            )
        },
    );
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(theme.spacing.s4))
                .pb(px(theme.spacing.s2))
                .flex()
                .gap(px(theme.spacing.s2))
                .overflow_hidden()
                .children(pack_row),
        )
        .child(
            div()
                .px(px(theme.spacing.s4))
                .pb(px(theme.spacing.s2))
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(pack_name),
        )
        .child(content)
}

#[allow(clippy::too_many_arguments)]
fn pack_chip<T: 'static>(
    theme: Theme,
    index: usize,
    glyph: Option<String>,
    label: String,
    active: bool,
    pack: Option<usize>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> AnyElement {
    let colors = theme.colors;
    div()
        .id(("media-sticker-pack", index))
        .role(Role::Button)
        .aria_label(label)
        .aria_selected(active)
        .size(px(40.0))
        .flex_none()
        .rounded(px(theme.radius.small))
        .flex()
        .items_center()
        .justify_center()
        .text_color(if active { colors.accent } else { colors.text_secondary }.gpui())
        .when(active, |chip| chip.bg(colors.chip_active.gpui()))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .when(glyph.is_none(), |chip| {
            chip.child(icons::element_resting(
                Icon::Star,
                icons::SIZE_MENU,
                if active { colors.accent } else { colors.text_secondary },
            ))
        })
        .when_some(glyph, |chip, glyph| chip.child(glyph))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, MediaAction::SelectStickerPack(pack), cx);
        }))
        .into_any_element()
}

fn gif_body<T: 'static>(
    props: &PickerProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let visible = props.state.visible_gifs(props.gifs);
    if visible.is_empty() {
        let (title, body) = if !props.state.query.trim().is_empty() {
            (
                i18n::tf(
                    "gallery.no_results_for",
                    props.locale,
                    &[("query", props.state.query.trim())],
                ),
                i18n::t("picker.gif_search_scope", props.locale).to_string(),
            )
        } else {
            (
                i18n::t("picker.gif_empty_title", props.locale).to_string(),
                i18n::t("picker.gif_empty_body", props.locale).to_string(),
            )
        };
        return empty_state(theme, Icon::Play, title, body);
    }
    let cell_w = (props.width - theme.spacing.s4 * 2.0 - GRID_GAP) / GIF_COLS as f32;
    let cell_h = cell_w * 0.66;
    let rows: Vec<AnyElement> = visible
        .chunks(GIF_COLS)
        .enumerate()
        .map(|(row_index, chunk)| {
            let cells: Vec<AnyElement> = chunk
                .iter()
                .enumerate()
                .map(|(col_index, gif)| {
                    let index = row_index * GIF_COLS + col_index;
                    let content: AnyElement = match &gif.thumb {
                        Some(source) => sized_image(
                            theme,
                            source,
                            crate::asset_cache::ImageClass::Media,
                            cell_w,
                            cell_h,
                            ObjectFit::Cover,
                        ),
                        None => div()
                            .w(px(cell_w))
                            .h(px(cell_h))
                            .bg(colors.bg_tile.gpui())
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(colors.text_secondary.gpui())
                            .child(i18n::t("message.gif", props.locale))
                            .into_any_element(),
                    };
                    let id = gif.id;
                    div()
                        .id(("media-gif-cell", index))
                        .role(Role::Button)
                        .aria_label(gif.label.clone())
                        .relative()
                        .w(px(cell_w))
                        .h(px(cell_h))
                        .flex_none()
                        .rounded(px(theme.radius.small))
                        .overflow_hidden()
                        .bg(colors.bg_tile.gpui())
                        .cursor_pointer()
                        .child(content)
                        .child(
                            div()
                                .absolute()
                                .left(px(theme.spacing.s2))
                                .bottom(px(theme.spacing.s1))
                                .px(px(theme.spacing.s1_5))
                                .py(px(theme.spacing.half))
                                .rounded(px(theme.radius.tiny))
                                .bg(colors.modal_backdrop.gpui())
                                .text_color(ON_SCRIM.gpui())
                                .text_size(px(theme.type_scale.caption))
                                .child(if gif.duration_secs == 0 {
                                    i18n::t("message.gif", props.locale).to_string()
                                } else {
                                    format!(
                                        "{} \u{b7} {}",
                                        i18n::t("message.gif", props.locale),
                                        format_duration(gif.duration_secs)
                                    )
                                }),
                        )
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            on_action(this, MediaAction::PickGif(id), cx);
                        }))
                        .into_any_element()
                })
                .collect();
            div().flex().gap(px(GRID_GAP)).children(cells).into_any_element()
        })
        .collect();
    div().px(px(theme.spacing.s4)).flex().flex_col().gap(px(GRID_GAP)).children(rows)
}

// ----------------------------------------------------------------
// Camera capture render
// ----------------------------------------------------------------

/// One frame of the camera capture dialog, caller-resolved
/// from the capture session: the latest preview frame, or
/// the honest reason there is none yet.
#[derive(Clone, Copy)]
pub struct CameraProps<'a> {
    /// Tokens for the active scheme.
    pub theme: Theme,
    /// Latest preview frame; `None` while opening or failed.
    pub preview: Option<&'a ImageSource>,
    /// The camera opened and frames are landing.
    pub ready: bool,
    /// Why no camera could open, or why it stopped.
    pub error: Option<&'a str>,
    /// Panel width; the preview keeps the 4:3 capture shape.
    pub width: f32,
    /// Interface locale for the dialog words.
    pub locale: Locale,
}

impl std::fmt::Debug for CameraProps<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CameraProps")
            .field("preview", &self.preview.map(|_| "<image>"))
            .field("ready", &self.ready)
            .field("error", &self.error)
            .field("width", &self.width)
            .finish()
    }
}

/// Render the attach Camera row's capture dialog: the live
/// preview, Take photo to stage the frame, Cancel to close
/// without staging. Take photo stays disabled until a
/// frame stands, so a frozen or missing preview is never
/// staged as fresh; a camera that cannot open says so and
/// offers nothing to take, the egui dialog's rule.
pub fn render_camera<T: 'static>(
    props: &CameraProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let colors = theme.colors;
    let preview_w = (props.width - theme.spacing.s4 * 2.0).max(160.0);
    let preview_h = preview_w * 0.75;
    let stage: AnyElement = if let Some(error) = props.error {
        div()
            .w(px(preview_w))
            .h(px(preview_h))
            .bg(colors.bg_tile.gpui())
            .flex()
            .items_center()
            .justify_center()
            .px(px(theme.spacing.s6))
            .text_size(px(theme.type_scale.body2))
            .text_color(colors.text_secondary.gpui())
            .child(error.to_owned())
            .into_any_element()
    } else if let Some(source) = props.preview {
        sized_image(
            theme,
            source,
            crate::asset_cache::ImageClass::Media,
            preview_w,
            preview_h,
            ObjectFit::Cover,
        )
    } else {
        div()
            .w(px(preview_w))
            .h(px(preview_h))
            .bg(colors.bg_tile.gpui())
            .flex()
            .items_center()
            .justify_center()
            .gap(px(theme.spacing.s2))
            .text_color(colors.text_secondary.gpui())
            .child(icons::element_resting(
                Icon::PhotoCamera,
                icons::SIZE_LARGE,
                colors.text_secondary,
            ))
            .child(
                div()
                    .text_size(px(theme.type_scale.body2))
                    .child(i18n::t("attach.camera_starting", props.locale)),
            )
            .into_any_element()
    };
    let can_take = props.ready && props.preview.is_some() && props.error.is_none();
    surface(theme)
        .w(px(props.width))
        .flex()
        .flex_col()
        .child(panel_header(
            theme,
            i18n::t("attach.camera_title", props.locale),
            props.locale,
            MediaAction::CameraCancel,
            cx,
            on_action,
        ))
        .child(
            div()
                .px(px(theme.spacing.s4))
                .child(div().rounded(px(theme.radius.small)).overflow_hidden().child(stage)),
        )
        .child(
            div()
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s4))
                .flex()
                .items_center()
                .justify_between()
                .child(text_button(
                    theme,
                    "media-camera-cancel",
                    i18n::t("common.cancel", props.locale),
                    MediaAction::CameraCancel,
                    cx,
                    on_action,
                ))
                .child(pill_button(
                    theme,
                    "media-camera-take",
                    i18n::t("attach.camera_take_photo", props.locale).to_string(),
                    can_take,
                    MediaAction::CameraTakePhoto,
                    cx,
                    on_action,
                )),
        )
        .into_any_element()
}

// ----------------------------------------------------------------
// Location and contact render
// ----------------------------------------------------------------

/// Render the location picker: place search, the map with its
/// pin and zoom controls, place name, coordinates, results,
/// and Send location. Tile failure keeps the pin working and
/// says so, the egui picker's rule. The caller converts map
/// taps to coordinates and applies [`LocationState::set_pin`].
pub fn render_location<T: 'static>(
    props: &LocationProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let colors = theme.colors;
    let state = props.state;
    let map_w = props.width - theme.spacing.s4 * 2.0;
    let map_h = map_w * 0.62;
    let map_content: AnyElement = match (state.tiles, props.map) {
        (TileState::Ready, Some(source)) => sized_image(
            theme,
            source,
            crate::asset_cache::ImageClass::Media,
            map_w,
            map_h,
            ObjectFit::Cover,
        ),
        (TileState::Loading, _) => div()
            .w(px(map_w))
            .h(px(map_h))
            .bg(colors.bg_tile.gpui())
            .flex()
            .items_center()
            .justify_center()
            .text_color(colors.text_secondary.gpui())
            .child(i18n::t("attach.location_loading_map", props.locale))
            .into_any_element(),
        (TileState::Failed, _) => div()
            .w(px(map_w))
            .h(px(map_h))
            .bg(colors.bg_tile.gpui())
            .flex()
            .items_center()
            .justify_center()
            .px(px(theme.spacing.s6))
            .text_size(px(theme.type_scale.body2))
            .text_color(colors.text_secondary.gpui())
            .child(i18n::t("attach.location_tiles_failed", props.locale))
            .into_any_element(),
        (TileState::Ready, None) => div()
            .w(px(map_w))
            .h(px(map_h))
            .bg(colors.bg_tile.gpui())
            .flex()
            .items_center()
            .justify_center()
            .text_color(colors.text_secondary.gpui())
            .child(i18n::t("attach.location_map_hint", props.locale))
            .into_any_element(),
    };
    let coordinates = match (state.latitude, state.longitude) {
        (Some(lat), Some(lon)) => format!("{lat:.6}, {lon:.6}"),
        _ => i18n::t("attach.location_no_pin", props.locale).to_string(),
    };
    let results: AnyElement = if state.searching {
        div()
            .py(px(theme.spacing.s4))
            .text_size(px(theme.type_scale.body2))
            .text_color(colors.text_secondary.gpui())
            .child(i18n::t("attach.location_searching", props.locale))
            .into_any_element()
    } else if let Some(error) = &state.error {
        div()
            .py(px(theme.spacing.s4))
            .text_size(px(theme.type_scale.body2))
            .text_color(colors.danger.gpui())
            .child(error.clone())
            .into_any_element()
    } else if props.places.is_empty() {
        if state.query.trim().is_empty() {
            div().into_any_element()
        } else {
            div()
                .py(px(theme.spacing.s4))
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(i18n::t("attach.location_search_empty", props.locale))
                .into_any_element()
        }
    } else {
        let rows: Vec<AnyElement> = props
            .places
            .iter()
            .enumerate()
            .map(|(index, place)| {
                let selected = state.selected == Some(index);
                div()
                    .id(("media-place-row", index))
                    .role(Role::Button)
                    .aria_label(place.name.clone())
                    .aria_selected(selected)
                    .px(px(theme.spacing.s3))
                    .py(px(theme.spacing.s3))
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s3))
                    .rounded(px(theme.radius.small))
                    .cursor_pointer()
                    .when(selected, |row| row.bg(colors.chip_active.gpui()))
                    .hover(|style| style.bg(colors.bg_search.gpui()))
                    .child(
                        div()
                            .size(px(theme.layout.avatar_header))
                            .flex_none()
                            .rounded_full()
                            .bg(colors.bg_tile.gpui())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icons::element_resting(
                                Icon::LocationOn,
                                icons::SIZE_MENU,
                                colors.accent,
                            )),
                    )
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
                                    .text_size(px(theme.type_scale.body2))
                                    .child(place.name.clone()),
                            )
                            .child(
                                div()
                                    .overflow_hidden()
                                    .truncate()
                                    .text_size(px(theme.type_scale.caption))
                                    .text_color(colors.text_secondary.gpui())
                                    .child(place.address.clone()),
                            ),
                    )
                    .when(!place.distance_label.is_empty(), |row| {
                        row.child(
                            div()
                                .text_size(px(theme.type_scale.caption))
                                .text_color(colors.text_faint.gpui())
                                .child(place.distance_label.clone()),
                        )
                    })
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, MediaAction::PickPlace(index), cx);
                    }))
                    .into_any_element()
            })
            .collect();
        div().flex().flex_col().children(rows).into_any_element()
    };
    let panel = surface(theme)
        .w(px(props.width))
        .flex()
        .flex_col()
        .child(panel_header(
            theme,
            i18n::t("attach.location", props.locale),
            props.locale,
            MediaAction::CloseLocation,
            cx,
            on_action,
        ))
        .child(
            div()
                .px(px(theme.spacing.s4))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s2))
                .child(div().flex_1().child(search_field(
                    theme,
                    "media-location-search",
                    &state.query,
                    i18n::t("attach.location_search_hint", props.locale),
                    FieldId::LocationSearch,
                    SearchTarget::Location,
                    cx,
                    on_action,
                )))
                .child(pill_button(
                    theme,
                    "media-location-search-run",
                    i18n::t("attach.location_search", props.locale).to_string(),
                    !state.searching,
                    MediaAction::LocationSearch,
                    cx,
                    on_action,
                )),
        )
        .child(
            div().px(px(theme.spacing.s4)).pt(px(theme.spacing.s3)).child(
                div()
                    .relative()
                    .w(px(map_w))
                    .h(px(map_h))
                    .rounded(px(theme.radius.panel))
                    .overflow_hidden()
                    .bg(colors.bg_tile.gpui())
                    .child(map_content)
                    .child(
                        div()
                            .absolute()
                            .top(px(map_h / 2.0 - 18.0))
                            .left(px(map_w / 2.0 - 18.0))
                            .size(px(36.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(colors.accent.gpui())
                            .child(icons::element_selected(
                                Icon::LocationOn,
                                icons::SIZE_MENU,
                                colors.on_accent,
                            )),
                    )
                    .child(
                        div()
                            .absolute()
                            .right(px(theme.spacing.s3))
                            .bottom(px(theme.spacing.s3))
                            .flex()
                            .flex_col()
                            .gap(px(theme.spacing.s1))
                            .child(icon_button(
                                theme,
                                "media-location-zoom-in",
                                Icon::Plus,
                                false,
                                theme.colors.text_primary,
                                i18n::t("attach.location_zoom_in", props.locale),
                                MediaAction::LocationZoomBy(1),
                                cx,
                                on_action,
                            ))
                            .child(icon_button(
                                theme,
                                "media-location-zoom-out",
                                Icon::Minus,
                                false,
                                theme.colors.text_primary,
                                i18n::t("attach.location_zoom_out", props.locale),
                                MediaAction::LocationZoomBy(-1),
                                cx,
                                on_action,
                            )),
                    ),
            ),
        )
        .child(
            div()
                .px(px(theme.spacing.s4))
                .pt(px(theme.spacing.s2))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_secondary.gpui())
                        .child(coordinates),
                )
                .child(
                    div()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_faint.gpui())
                        .child(i18n::tf(
                            "attach.location_zoom",
                            props.locale,
                            &[("zoom", &state.zoom.to_string())],
                        )),
                ),
        )
        .child(div().px(px(theme.spacing.s4)).pt(px(theme.spacing.s3)).child(form_field(
            theme,
            "media-location-name",
            i18n::t("attach.location_name", props.locale),
            &state.name,
            i18n::t("attach.location_name_hint", props.locale),
            FieldId::LocationName,
            None,
            cx,
            on_action,
        )))
        .child(div().px(px(theme.spacing.s4)).child(results))
        .child(
            div()
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s4))
                .flex()
                .flex_col()
                .gap(px(theme.spacing.s2))
                .child(error_line(
                    theme,
                    if state.can_send() {
                        None
                    } else {
                        state.validation_error().map(|key| i18n::t(key, props.locale))
                    },
                ))
                .child(div().flex().justify_end().child(pill_button(
                    theme,
                    "media-location-send",
                    i18n::t("attach.location_send", props.locale).to_string(),
                    state.can_send(),
                    MediaAction::SendLocation,
                    cx,
                    on_action,
                ))),
        );
    image_cache(retain_all("media-location")).child(panel).into_any_element()
}

/// Render the contact picker: search, contact rows with
/// selection discs, and the footer Send in multi mode. The
/// empty state is the egui wording; contacts without a phone
/// number never reach this list.
pub fn render_contacts<T: 'static>(
    props: &ContactProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let colors = theme.colors;
    let state = props.state;
    let visible = state.visible(props.contacts);
    let body: AnyElement = if visible.is_empty() {
        if !state.query.trim().is_empty() {
            empty_state(
                theme,
                Icon::Search,
                i18n::tf("gallery.no_results_for", props.locale, &[("query", state.query.trim())]),
                i18n::t("gallery.try_different_search", props.locale).to_string(),
            )
            .into_any_element()
        } else {
            empty_state(
                theme,
                Icon::Person,
                i18n::t("attach.contact_empty_title", props.locale).to_string(),
                i18n::t("attach.contact_empty", props.locale).to_string(),
            )
            .into_any_element()
        }
    } else {
        let rows: Vec<AnyElement> = visible
            .iter()
            .enumerate()
            .map(|(index, contact)| {
                let selected = state.selected.contains(&contact.id);
                let initial = contact
                    .name
                    .chars()
                    .next()
                    .map(|ch| ch.to_uppercase().to_string())
                    .unwrap_or_default();
                let avatar: AnyElement = match &contact.avatar {
                    Some(source) => sized_image(
                        theme,
                        source,
                        crate::asset_cache::ImageClass::Avatar,
                        theme.layout.avatar_list,
                        theme.layout.avatar_list,
                        ObjectFit::Cover,
                    ),
                    None => div()
                        .size(px(theme.layout.avatar_list))
                        .rounded_full()
                        .bg(colors.bg_search.gpui())
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(colors.text_secondary.gpui())
                        .text_size(px(theme.type_scale.heading))
                        .child(initial)
                        .into_any_element(),
                };
                let id = contact.id;
                div()
                    .id(("media-contact-row", index))
                    .role(Role::Button)
                    .aria_label(contact.name.clone())
                    .aria_selected(selected)
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s2_5))
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s3))
                    .cursor_pointer()
                    .when(selected, |row| row.bg(colors.chip_active.gpui()))
                    .hover(|style| style.bg(colors.bg_search.gpui()))
                    .child(
                        div()
                            .size(px(theme.layout.avatar_list))
                            .flex_none()
                            .rounded_full()
                            .overflow_hidden()
                            .child(avatar),
                    )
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
                                    .child(contact.name.clone()),
                            )
                            .when(!contact.subtitle.is_empty(), |block| {
                                block.child(
                                    div()
                                        .overflow_hidden()
                                        .truncate()
                                        .text_size(px(theme.type_scale.body2))
                                        .text_color(colors.text_secondary.gpui())
                                        .child(contact.subtitle.clone()),
                                )
                            }),
                    )
                    .child(
                        div()
                            .size(px(24.0))
                            .flex_none()
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(if selected { colors.accent } else { colors.popup }.gpui())
                            .border_1()
                            .border_color(
                                if selected { colors.accent } else { colors.hairline }.gpui(),
                            )
                            .when(selected, |disc| {
                                disc.child(icons::element_resting(
                                    Icon::Check,
                                    icons::SIZE_BADGE,
                                    colors.on_accent,
                                ))
                            }),
                    )
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, MediaAction::ToggleContact(id), cx);
                    }))
                    .into_any_element()
            })
            .collect();
        div().py(px(theme.spacing.s2)).flex().flex_col().children(rows).into_any_element()
    };
    let mut panel = surface(theme)
        .w(px(props.width))
        .flex()
        .flex_col()
        .child(panel_header(
            theme,
            i18n::t("attach.contact", props.locale),
            props.locale,
            MediaAction::CloseContacts,
            cx,
            on_action,
        ))
        .child(div().px(px(theme.spacing.s4)).pb(px(theme.spacing.s3)).child(search_field(
            theme,
            "media-contact-search",
            &state.query,
            i18n::t("attach.contact_search", props.locale),
            FieldId::ContactSearch,
            SearchTarget::Contact,
            cx,
            on_action,
        )))
        .child(
            div()
                .id("media-contact-scroll")
                .h(px(360.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(body),
        );
    if state.multi {
        let label = if state.selected.is_empty() {
            i18n::t("common.send", props.locale).to_string()
        } else {
            i18n::tf(
                "attach.contact_send_count",
                props.locale,
                &[("count", &state.selected.len().to_string())],
            )
        };
        panel = panel.child(
            div().px(px(theme.spacing.s4)).py(px(theme.spacing.s4)).flex().justify_end().child(
                pill_button(
                    theme,
                    "media-contact-send",
                    label,
                    state.can_send(),
                    MediaAction::SendContacts,
                    cx,
                    on_action,
                ),
            ),
        );
    }
    image_cache(retain_all("media-contacts")).child(panel).into_any_element()
}

/// Render the forward picker: the native "Forward
/// message to" modal anatomy the egui picker ports: a
/// search field, the picked chats as removable chips,
/// the recent chats with the accent check disc on
/// picked rows, and the send button once at least one
/// chat is picked.
pub fn render_forward<T: 'static>(
    props: &ForwardProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let colors = theme.colors;
    let state = props.state;
    let visible = state.visible(props.targets);
    let chips: Vec<AnyElement> = state
        .picked
        .iter()
        .filter_map(|picked| props.targets.iter().find(|target| target.chat_id == *picked))
        .enumerate()
        .map(|(index, target)| {
            let chat_id = target.chat_id;
            div()
                .id(("media-forward-chip", index))
                .role(Role::Button)
                .aria_label(i18n::tf(
                    "common.remove_named",
                    props.locale,
                    &[("name", &target.name)],
                ))
                .px(px(theme.spacing.s3))
                .py(px(theme.spacing.s1_5))
                .rounded_full()
                .flex()
                .items_center()
                .gap(px(theme.spacing.s2))
                .bg(colors.chip_active.gpui())
                .cursor_pointer()
                .child(
                    div()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body2))
                        .child(target.name.clone()),
                )
                .child(icons::element_resting(Icon::X, icons::SIZE_BADGE, colors.text_secondary))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, MediaAction::ToggleForwardTarget(chat_id), cx);
                }))
                .into_any_element()
        })
        .collect();
    let body: AnyElement = if visible.is_empty() {
        if !state.query.trim().is_empty() {
            empty_state(
                theme,
                Icon::Search,
                i18n::tf("gallery.no_results_for", props.locale, &[("query", state.query.trim())]),
                i18n::t("gallery.try_different_search", props.locale).to_string(),
            )
            .into_any_element()
        } else {
            empty_state(
                theme,
                Icon::Person,
                i18n::t("forward.empty_title", props.locale).to_string(),
                i18n::t("forward.empty_body", props.locale).to_string(),
            )
            .into_any_element()
        }
    } else {
        let rows: Vec<AnyElement> = visible
            .iter()
            .enumerate()
            .map(|(index, target)| {
                let selected = state.picked.contains(&target.chat_id);
                let initial = target
                    .name
                    .chars()
                    .next()
                    .map(|ch| ch.to_uppercase().to_string())
                    .unwrap_or_default();
                let avatar: AnyElement = match &target.avatar {
                    Some(source) => sized_image(
                        theme,
                        source,
                        crate::asset_cache::ImageClass::Avatar,
                        theme.layout.avatar_list,
                        theme.layout.avatar_list,
                        ObjectFit::Cover,
                    ),
                    None => div()
                        .size(px(theme.layout.avatar_list))
                        .rounded_full()
                        .bg(colors.bg_search.gpui())
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(colors.text_secondary.gpui())
                        .text_size(px(theme.type_scale.heading))
                        .child(initial)
                        .into_any_element(),
                };
                let chat_id = target.chat_id;
                div()
                    .id(("media-forward-row", index))
                    .role(Role::Button)
                    .aria_label(target.name.clone())
                    .aria_selected(selected)
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s2_5))
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s3))
                    .cursor_pointer()
                    .when(selected, |row| row.bg(colors.chip_active.gpui()))
                    .hover(|style| style.bg(colors.bg_search.gpui()))
                    .child(
                        div()
                            .size(px(theme.layout.avatar_list))
                            .flex_none()
                            .rounded_full()
                            .overflow_hidden()
                            .child(avatar),
                    )
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .truncate()
                            .text_size(px(theme.type_scale.body))
                            .child(target.name.clone()),
                    )
                    .when(selected, |row| {
                        row.child(
                            div()
                                .size(px(24.0))
                                .flex_none()
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(colors.accent.gpui())
                                .child(icons::element_resting(
                                    Icon::Check,
                                    icons::SIZE_BADGE,
                                    colors.on_accent,
                                )),
                        )
                    })
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, MediaAction::ToggleForwardTarget(chat_id), cx);
                    }))
                    .into_any_element()
            })
            .collect();
        let mut list = div().py(px(theme.spacing.s2)).flex().flex_col();
        if state.query.trim().is_empty() {
            list = list.child(
                div()
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s2))
                    .text_size(px(theme.type_scale.caption))
                    .text_color(colors.text_secondary.gpui())
                    .child(i18n::t("forward.recent_chats", props.locale)),
            );
        }
        list.children(rows).into_any_element()
    };
    let mut panel = surface(theme)
        .w(px(props.width))
        .flex()
        .flex_col()
        .child(panel_header(
            theme,
            i18n::t("forward.title", props.locale),
            props.locale,
            MediaAction::CloseForward,
            cx,
            on_action,
        ))
        .child(div().px(px(theme.spacing.s4)).pb(px(theme.spacing.s3)).child(search_field(
            theme,
            "media-forward-search",
            &state.query,
            i18n::t("forward.search", props.locale),
            FieldId::ForwardSearch,
            SearchTarget::Forward,
            cx,
            on_action,
        )));
    if !chips.is_empty() {
        panel = panel.child(
            div()
                .px(px(theme.spacing.s4))
                .pb(px(theme.spacing.s3))
                .flex()
                .flex_wrap()
                .gap(px(theme.spacing.s2))
                .children(chips),
        );
    }
    panel = panel.child(
        div()
            .id("media-forward-scroll")
            .h(px(360.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .child(body),
    );
    if state.can_send() {
        panel = panel.child(
            div().px(px(theme.spacing.s4)).py(px(theme.spacing.s4)).flex().justify_end().child(
                pill_button(
                    theme,
                    "media-forward-send",
                    i18n::t("common.send", props.locale).to_string(),
                    true,
                    MediaAction::SendForward,
                    cx,
                    on_action,
                ),
            ),
        );
    }
    image_cache(retain_all("media-forward")).child(panel).into_any_element()
}

// ----------------------------------------------------------------
// Poll and event render
// ----------------------------------------------------------------

/// Render poll creation: question, option rows with remove
/// controls, add option, allow multiple answers, the
/// validation line and Send poll. The button rests disabled
/// until the draft validates.
pub fn render_poll<T: 'static>(
    props: &PollProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let draft = props.draft;
    let options: Vec<AnyElement> = draft
        .options
        .iter()
        .enumerate()
        .map(|(index, option)| {
            div()
                .flex()
                .items_center()
                .gap(px(theme.spacing.s2))
                .child(div().flex_1().child(form_field(
                    theme,
                    ("media-poll-option", index),
                    i18n::t("poll.option", props.locale),
                    option,
                    i18n::t("poll.option", props.locale),
                    FieldId::PollOption(index),
                    props.focused,
                    cx,
                    on_action,
                )))
                .when(draft.options.len() > 2, |row| {
                    row.child(icon_button(
                        theme,
                        ("media-poll-remove", index),
                        Icon::X,
                        false,
                        theme.colors.text_primary,
                        i18n::t("poll.remove_option", props.locale),
                        MediaAction::PollRemoveOption(index),
                        cx,
                        on_action,
                    ))
                })
                .into_any_element()
        })
        .collect();
    let mut panel = surface(theme)
        .w(px(props.width))
        .flex()
        .flex_col()
        .child(panel_header(
            theme,
            i18n::t("poll.create_title", props.locale),
            props.locale,
            MediaAction::ClosePoll,
            cx,
            on_action,
        ))
        .child(
            div()
                .px(px(theme.spacing.s4))
                .flex()
                .flex_col()
                .gap(px(theme.spacing.s3))
                .child(form_field(
                    theme,
                    "media-poll-question",
                    i18n::t("poll.question", props.locale),
                    &draft.question,
                    i18n::t("poll.ask_question", props.locale),
                    FieldId::PollQuestion,
                    props.focused,
                    cx,
                    on_action,
                ))
                .children(options),
        );
    if draft.options.len() < POLL_MAX_OPTIONS {
        panel = panel.child(div().px(px(theme.spacing.s4)).pt(px(theme.spacing.s2)).child(
            text_button(
                theme,
                "media-poll-add-option",
                i18n::t("poll.add_option", props.locale),
                MediaAction::PollAddOption,
                cx,
                on_action,
            ),
        ));
    }
    panel
        .child(div().px(px(theme.spacing.s4)).child(toggle_row(
            theme,
            "media-poll-multiple",
            i18n::t("poll.allow_multiple", props.locale),
            draft.allow_multiple,
            MediaAction::PollToggleMultiple,
            cx,
            on_action,
        )))
        .child(
            div()
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s4))
                .flex()
                .flex_col()
                .gap(px(theme.spacing.s2))
                .child(error_line(
                    theme,
                    if draft.can_send() {
                        None
                    } else {
                        draft.validation_error().map(|key| i18n::t(key, props.locale))
                    },
                ))
                .child(div().flex().justify_end().child(pill_button(
                    theme,
                    "media-poll-send",
                    i18n::t("poll.send", props.locale).to_string(),
                    draft.can_send(),
                    MediaAction::SendPoll,
                    cx,
                    on_action,
                ))),
        )
        .text_color(colors.text_primary.gpui())
}

/// Render event creation: name, description, start and end
/// date and time, location, link, allow extra guests, the
/// validation line and Create event.
pub fn render_event<T: 'static>(
    props: &EventProps<'_>,
    cx: &mut Context<T>,
    on_action: MediaHandler<T>,
) -> Div {
    let theme = props.theme;
    let draft = props.draft;
    surface(theme)
        .w(px(props.width))
        .flex()
        .flex_col()
        .child(panel_header(
            theme,
            i18n::t(
                if props.editing { "event.edit_title" } else { "event.create_title" },
                props.locale,
            ),
            props.locale,
            MediaAction::CloseEvent,
            cx,
            on_action,
        ))
        .child(
            div()
                .id("media-event-scroll")
                .max_h(px(520.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px(px(theme.spacing.s4))
                        .flex()
                        .flex_col()
                        .gap(px(theme.spacing.s3))
                        .child(form_field(
                            theme,
                            "media-event-name",
                            i18n::t("event.name", props.locale),
                            &draft.name,
                            i18n::t("event.name", props.locale),
                            FieldId::EventName,
                            props.focused,
                            cx,
                            on_action,
                        ))
                        .child(form_field(
                            theme,
                            "media-event-description",
                            i18n::t("event.description", props.locale),
                            &draft.description,
                            i18n::t("event.description", props.locale),
                            FieldId::EventDescription,
                            props.focused,
                            cx,
                            on_action,
                        ))
                        .child(
                            div()
                                .flex()
                                .gap(px(theme.spacing.s3))
                                .child(div().flex_1().child(form_field(
                                    theme,
                                    "media-event-start-date",
                                    i18n::t("event.pick_date", props.locale),
                                    &draft.start_date,
                                    "YYYY-MM-DD",
                                    FieldId::EventStartDate,
                                    props.focused,
                                    cx,
                                    on_action,
                                )))
                                .child(div().flex_1().child(form_field(
                                    theme,
                                    "media-event-start-time",
                                    i18n::t("event.start_hint", props.locale),
                                    &draft.start_time,
                                    i18n::t("event.start_hint", props.locale),
                                    FieldId::EventStartTime,
                                    props.focused,
                                    cx,
                                    on_action,
                                ))),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(theme.spacing.s3))
                                .child(div().flex_1().child(form_field(
                                    theme,
                                    "media-event-end-date",
                                    i18n::t("event.pick_end_date", props.locale),
                                    &draft.end_date,
                                    "YYYY-MM-DD",
                                    FieldId::EventEndDate,
                                    props.focused,
                                    cx,
                                    on_action,
                                )))
                                .child(div().flex_1().child(form_field(
                                    theme,
                                    "media-event-end-time",
                                    i18n::t("event.end_hint", props.locale),
                                    &draft.end_time,
                                    i18n::t("event.end_hint", props.locale),
                                    FieldId::EventEndTime,
                                    props.focused,
                                    cx,
                                    on_action,
                                ))),
                        )
                        .child(form_field(
                            theme,
                            "media-event-location",
                            i18n::t("event.location", props.locale),
                            &draft.location,
                            i18n::t("event.location", props.locale),
                            FieldId::EventLocation,
                            props.focused,
                            cx,
                            on_action,
                        ))
                        .child(form_field(
                            theme,
                            "media-event-link",
                            i18n::t("event.link", props.locale),
                            &draft.link,
                            i18n::t("event.link", props.locale),
                            FieldId::EventLink,
                            props.focused,
                            cx,
                            on_action,
                        ))
                        .child(toggle_row(
                            theme,
                            "media-event-extra-guests",
                            i18n::t("event.extra_guests", props.locale),
                            draft.allow_extra_guests,
                            MediaAction::EventToggleExtraGuests,
                            cx,
                            on_action,
                        )),
                ),
        )
        .child(
            div()
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s4))
                .flex()
                .flex_col()
                .gap(px(theme.spacing.s2))
                .child(error_line(
                    theme,
                    if props.can_submit {
                        None
                    } else {
                        draft.validation_error().map(|key| i18n::t(key, props.locale))
                    },
                ))
                .child(
                    div().flex().justify_end().child(pill_button(
                        theme,
                        "media-event-create",
                        i18n::t(
                            if props.editing { "event.save" } else { "event.create" },
                            props.locale,
                        )
                        .to_string(),
                        props.can_submit,
                        MediaAction::CreateEvent,
                        cx,
                        on_action,
                    )),
                ),
        )
}

// ----------------------------------------------------------------
// Tests
// ----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn painting_stickers_keeps_the_sticker_class() {
        // The picker registers each sticker under Sticker
        // at scan time and paints it through sized_image;
        // the paint touch must carry that class, or the
        // stricter 128 media cap swallows painted
        // stickers. 200 painted stickers (past the media
        // cap, under the 256 sticker cap) stay Sticker
        // and count as no media at all.
        let theme = Theme::dark();
        for id in 0..200 {
            let source = crate::asset_cache::resource_source(
                std::path::PathBuf::from(format!("/stickers/{id}.webp")),
                crate::asset_cache::ImageClass::Sticker,
            );
            let _painted = sized_image(
                theme,
                &source,
                crate::asset_cache::ImageClass::Sticker,
                64.0,
                64.0,
                ObjectFit::Contain,
            );
        }
        assert_eq!(
            crate::asset_cache::registered_count(crate::asset_cache::ImageClass::Sticker),
            200
        );
        assert_eq!(crate::asset_cache::registered_count(crate::asset_cache::ImageClass::Media), 0);
    }

    #[test]
    fn picker_labels_resolve_in_both_locales() {
        // The attach menu, emoji sticker gif picker and
        // staged tray paint no source-locale literal: every
        // label vocabulary resolves through the catalog in
        // English and Indonesian, never falling back to the
        // dotted key, and the Indonesian set is a real
        // translation of the English one.
        let mut en = Vec::new();
        let mut id = Vec::new();
        for kind in AttachKind::ALL {
            en.push(kind.label(Locale::En));
            id.push(kind.label(Locale::Id));
        }
        for tab in PickerTab::ALL {
            en.push(tab.label(Locale::En));
            en.push(tab.search_hint(Locale::En));
            id.push(tab.label(Locale::Id));
            id.push(tab.search_hint(Locale::Id));
        }
        for category in EmojiCategory::ALL {
            en.push(category.label(Locale::En));
            id.push(category.label(Locale::Id));
        }
        for tone in SkinTone::ALL {
            en.push(tone.label(Locale::En));
            id.push(tone.label(Locale::Id));
        }
        for kind in [
            StagedKind::Photo,
            StagedKind::Video,
            StagedKind::Gif,
            StagedKind::Document,
            StagedKind::Audio,
        ] {
            en.push(kind.label(Locale::En));
            id.push(kind.label(Locale::Id));
        }
        assert_eq!(en.len(), id.len());
        for label in en.iter().chain(&id) {
            assert!(!label.is_empty(), "empty picker label");
            assert!(
                !label.contains('.') || label.contains(' '),
                "picker label fell back to its catalog key: {label}"
            );
        }
        // Recounted against the catalog: 29 of the 34
        // labels differ, the rest are the cognates both
        // locales share (Audio twice, Emoji, Video, GIF).
        let translated = en.iter().zip(&id).filter(|(en, id)| en != id).count();
        assert_eq!((translated, en.len()), (29, 34));
        assert_eq!(AttachKind::PhotoVideo.label(Locale::Id), "Foto & video");
        assert_eq!(EmojiCategory::Recent.label(Locale::Id), "Terbaru");
        assert_eq!(PickerTab::Stickers.label(Locale::Id), "Stiker");
        assert_eq!(staged_send_label(2, false, Locale::Id), "Kirim 2");
        assert_eq!(staged_send_label(1, true, Locale::Id), "Mengirim…");
    }

    #[test]
    fn forward_picker_caps_at_five_and_filters_by_name() {
        let mut state = ForwardState::new(vec![MediaId(1), MediaId(2)]);
        assert!(!state.can_send());
        for id in 1..=5 {
            assert!(state.toggle(ChatId(id)));
        }
        assert!(state.can_send());
        // The sixth pick refuses; unpicking always stands.
        assert!(!state.toggle(ChatId(6)));
        assert_eq!(state.picked.len(), FORWARD_MAX_TARGETS);
        assert!(state.toggle(ChatId(5)));
        assert!(state.toggle(ChatId(6)));
        let targets = vec![
            ForwardTarget { chat_id: ChatId(1), name: "Alya".to_owned(), avatar: None },
            ForwardTarget { chat_id: ChatId(2), name: "Bimo".to_owned(), avatar: None },
        ];
        state.query = "aly".to_owned();
        let visible = state.visible(&targets);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].name, "Alya");
        // A status picker sends on picks alone, no
        // messages standing behind it.
        let mut status = ForwardState::new_status(StatusId(7));
        assert!(!status.can_send());
        assert!(status.toggle(ChatId(1)));
        assert!(status.can_send());
    }

    fn item(id: u64, kind: MediaKind) -> MediaItem {
        let mut item = MediaItem::photo(id, "Alya", "Today");
        item.kind = kind;
        item
    }

    fn sample() -> Vec<MediaItem> {
        let mut photo = item(1, MediaKind::Photo);
        photo.chat = Some(ChatId(1));
        photo.chat_name = "Alya".to_string();
        photo.caption = "hero slice".to_string();
        let mut video = item(2, MediaKind::Video { duration_secs: 65 });
        video.chat = Some(ChatId(1));
        let mut doc = item(
            3,
            MediaKind::Document {
                name: "report.pdf".to_string(),
                size_bytes: Some(2048),
                page_count: Some(4),
            },
        );
        doc.chat = Some(ChatId(2));
        let mut link =
            item(4, MediaKind::Link { url: "https://example/a".to_string(), title: String::new() });
        link.chat = Some(ChatId(2));
        vec![photo, video, doc, link]
    }

    #[test]
    fn viewer_video_chrome_follows_the_egui_branch_order() {
        let playback = |gif_loop: bool, frame: bool, failed: bool| crate::status::VideoPlayback {
            frame: frame.then(|| {
                gpui::ImageSource::Render(std::sync::Arc::new(gpui::RenderImage::new(vec![
                    image::Frame::new(image::RgbaImage::new(1, 1)),
                ])))
            }),
            playing: gif_loop,
            position_secs: 0.0,
            duration_secs: 1.0,
            muted: None,
            fullscreen: false,
            failed: failed.then(|| "failed".to_owned()),
            audio_note: None,
            gif_loop,
        };
        // Looping GIF with a frame: badge only.
        assert_eq!(
            viewer_video_chrome(true, false, Some(&playback(true, true, false))),
            ViewerVideoChrome::GifBadge
        );
        // First frame still decoding: nothing yet.
        assert_eq!(
            viewer_video_chrome(true, false, Some(&playback(true, false, false))),
            ViewerVideoChrome::None
        );
        // Failure speaks before the badge.
        assert_eq!(
            viewer_video_chrome(true, false, Some(&playback(true, true, true))),
            ViewerVideoChrome::FailureNote
        );
        // Autoplay off or a plain video: the transport,
        // failure note riding under it as before.
        assert_eq!(
            viewer_video_chrome(true, false, Some(&playback(false, true, false))),
            ViewerVideoChrome::Transport
        );
        assert_eq!(
            viewer_video_chrome(true, false, Some(&playback(false, false, true))),
            ViewerVideoChrome::Transport
        );
        // No player: the fetch disc. View-once and
        // non-video: sealed, no chrome at all.
        assert_eq!(viewer_video_chrome(true, false, None), ViewerVideoChrome::PlayDisc);
        assert_eq!(
            viewer_video_chrome(true, true, Some(&playback(true, true, false))),
            ViewerVideoChrome::None
        );
        assert_eq!(viewer_video_chrome(false, false, None), ViewerVideoChrome::None);
    }

    #[test]
    fn viewer_overflow_rows_gate_info_and_delete_like_the_menus() {
        let mut mine = item(1, MediaKind::Photo);
        mine.mine = true;
        // Mine outside a channel: both rows, info first,
        // the egui sheet's order.
        assert_eq!(
            viewer_overflow_rows(&mine),
            vec![ViewerOverflow::MessageInfo, ViewerOverflow::DeleteForMe]
        );
        // Mine in a channel: info leaves with the
        // receipts it would read, delete-for-me stays.
        // The standing rides the item, so the same rows
        // answer in the global gallery and the channel
        // scope alike.
        let mut mine_channel = mine.clone();
        mine_channel.in_channel = true;
        assert_eq!(viewer_overflow_rows(&mine_channel), vec![ViewerOverflow::DeleteForMe]);
        // Theirs outside a channel: no info over a
        // received message, delete-for-me stands.
        let theirs = item(2, MediaKind::Photo);
        assert_eq!(viewer_overflow_rows(&theirs), vec![ViewerOverflow::DeleteForMe]);
        // Theirs in a channel: no row applies, so the
        // header paints no overflow button at all.
        let mut theirs_channel = theirs.clone();
        theirs_channel.in_channel = true;
        assert!(viewer_overflow_rows(&theirs_channel).is_empty());
        // The one gate every gallery delete door reads.
        assert!(delete_eligible(&mine_channel));
        assert!(delete_eligible(&theirs));
        assert!(!delete_eligible(&theirs_channel));
        // Stepping closes an open sheet, so its rows
        // never act on the neighbour it opened beside.
        let mut viewer = ViewerState::open(MediaId(1));
        viewer.overflow_open = true;
        assert!(viewer.next(&[MediaId(1), MediaId(2)]));
        assert!(!viewer.overflow_open);
    }

    #[test]
    fn item_gates_read_the_items_own_channel_standing() {
        // A channel post standing in the global gallery
        // keeps the channel gating whole: no forward,
        // no star, download stands, delete only for
        // mine, the egui gallery menu rows.
        let mut theirs = item(1, MediaKind::Photo);
        theirs.in_channel = true;
        assert!(!forward_eligible(&theirs));
        assert!(!star_eligible(&theirs));
        assert!(download_eligible(&theirs));
        assert_eq!(
            item_menu_rows(&theirs),
            vec![ItemAction::Open, ItemAction::Download, ItemAction::ShowInChat]
        );
        let mut mine = theirs.clone();
        mine.mine = true;
        assert_eq!(
            item_menu_rows(&mine),
            vec![
                ItemAction::Open,
                ItemAction::Download,
                ItemAction::ShowInChat,
                ItemAction::Delete
            ]
        );
        // View-once outside a channel: never forwarded
        // or downloaded, the star stands in the menu.
        let mut sealed = item(2, MediaKind::Photo);
        sealed.view_once = true;
        assert!(!forward_eligible(&sealed));
        assert!(star_eligible(&sealed));
        assert!(!download_eligible(&sealed));
        assert_eq!(
            item_menu_rows(&sealed),
            vec![
                ItemAction::Open,
                ItemAction::ToggleStar,
                ItemAction::ShowInChat,
                ItemAction::Delete
            ]
        );
        // Plain media outside a channel carries every
        // row in native order.
        let plain = item(3, MediaKind::Photo);
        assert!(forward_eligible(&plain) && star_eligible(&plain) && download_eligible(&plain));
        assert_eq!(
            item_menu_rows(&plain),
            vec![
                ItemAction::Open,
                ItemAction::Forward,
                ItemAction::ToggleStar,
                ItemAction::Download,
                ItemAction::ShowInChat,
                ItemAction::Delete
            ]
        );
    }

    #[test]
    fn gallery_filters_by_scope_tab_and_query() {
        let items = sample();
        let mut gallery = GalleryState::for_chat(ChatId(1), "Alya");
        assert_eq!(gallery.visible(&items).len(), 1, "photos tab, one chat");
        assert_eq!(gallery.counts(&items).total(), 2);
        gallery.set_tab(GalleryTab::Videos);
        assert_eq!(gallery.visible(&items)[0].id, MediaId(2));
        let mut global = GalleryState::global();
        assert_eq!(global.counts(&items).total(), 4);
        global.set_tab(GalleryTab::Documents);
        global.query = "REPORT".to_string();
        assert_eq!(global.visible(&items).len(), 1, "query is case-insensitive");
        global.query = "missing".to_string();
        assert!(global.visible(&items).is_empty());
    }

    #[test]
    fn selection_and_escape_unwind_one_layer_at_a_time() {
        let items = sample();
        let mut gallery = GalleryState::global();
        gallery.toggle_select(MediaId(1));
        assert!(gallery.selecting);
        gallery.select_all_visible(&items);
        assert_eq!(gallery.selection.len(), 1, "photos tab only");
        // The armed selection delete disarms on any
        // change to the pick, so the confirming tap
        // always names the set it fires on.
        gallery.delete_armed = true;
        gallery.toggle_select(MediaId(2));
        assert!(!gallery.delete_armed, "toggling a pick disarms");
        gallery.delete_armed = true;
        gallery.select_all_visible(&items);
        assert!(!gallery.delete_armed, "select all disarms");
        gallery.delete_armed = true;
        gallery.set_selecting(true);
        assert!(!gallery.delete_armed, "re-entering selection disarms");
        gallery.menu_for = Some(MediaId(1));
        assert!(gallery.escape(), "menu closes first");
        assert!(gallery.selecting, "selection survives the menu");
        assert!(gallery.escape(), "selection closes next");
        assert!(!gallery.escape(), "nothing left to close");
    }

    #[test]
    fn item_menu_key_is_menu_or_shift_f10_only() {
        assert!(is_item_menu_key("menu", false, false, false, false));
        assert!(is_item_menu_key("contextmenu", false, false, false, false));
        assert!(is_item_menu_key("f10", true, false, false, false), "Shift+F10");
        assert!(!is_item_menu_key("f10", false, false, false, false), "plain F10");
        assert!(!is_item_menu_key("f10", true, true, false, false), "Control chord");
        assert!(!is_item_menu_key("menu", false, false, true, false), "Alt chord");
        assert!(!is_item_menu_key("menu", false, false, false, true), "platform chord");
        assert!(!is_item_menu_key("enter", false, false, false, false));
        assert!(!is_item_menu_key("m", false, false, false, false));
    }

    #[test]
    fn tile_key_opens_menu_and_escape_unwinds_like_the_state() {
        // Menu key on a focused tile, nothing else open.
        assert_eq!(
            gallery_tile_key("menu", false, false, false, false, false, false, false),
            Some(GalleryTileKey::OpenItemMenu)
        );
        // A menu already open elsewhere retargets to the
        // focused tile instead of closing.
        assert_eq!(
            gallery_tile_key("f10", true, false, false, false, true, false, true),
            Some(GalleryTileKey::OpenItemMenu)
        );
        // The viewer covers the gallery: no menu under it.
        assert_eq!(gallery_tile_key("menu", false, false, false, false, false, true, false), None);
        // Escape layers match GalleryState::escape order.
        assert_eq!(
            gallery_tile_key("escape", false, false, false, false, true, true, true),
            Some(GalleryTileKey::CloseItemMenu)
        );
        assert_eq!(
            gallery_tile_key("escape", false, false, false, false, false, true, true),
            Some(GalleryTileKey::CloseViewer)
        );
        assert_eq!(
            gallery_tile_key("escape", false, false, false, false, false, false, true),
            Some(GalleryTileKey::ClearSelection)
        );
        assert_eq!(
            gallery_tile_key("escape", false, false, false, false, false, false, false),
            None,
            "nothing to unwind, the shell keeps the key"
        );
        assert_eq!(
            gallery_tile_key("escape", false, true, false, false, true, false, false),
            None,
            "modified Escape is not the unwind key"
        );
        assert_eq!(gallery_tile_key("down", false, false, false, false, false, false, false), None);
    }

    #[test]
    fn tile_discs_keep_one_anchor_and_paint_order() {
        assert_eq!(
            TILE_DISC_PAINT_ORDER,
            [
                TileDisc::Play,
                TileDisc::Duration,
                TileDisc::Starred,
                TileDisc::Progress,
                TileDisc::Favorite,
                TileDisc::Selection,
            ],
            "selection paints last, its check stays uncovered"
        );
        let anchors = [
            (TileDisc::Play, DiscAnchor::Center),
            (TileDisc::Duration, DiscAnchor::BottomRight),
            (TileDisc::Starred, DiscAnchor::BottomLeft),
            (TileDisc::Progress, DiscAnchor::BottomEdge),
            (TileDisc::Favorite, DiscAnchor::TopRight),
            (TileDisc::Selection, DiscAnchor::TopLeft),
        ];
        for (disc, anchor) in anchors {
            assert_eq!(disc.anchor(), anchor, "{disc:?} keeps its corner");
        }
        for (index, (disc, anchor)) in anchors.iter().enumerate() {
            for (other, other_anchor) in &anchors[index + 1..] {
                assert_ne!(anchor, other_anchor, "{disc:?} and {other:?} never collide");
            }
        }
    }

    #[test]
    fn item_menu_gating_matches_the_egui_gallery() {
        let mut photo = item(1, MediaKind::Photo);
        let rows = item_menu_rows(&photo);
        assert!(rows.contains(&ItemAction::Forward));
        assert!(rows.contains(&ItemAction::Delete), "anyone's outside channels");
        photo.view_once = true;
        let rows = item_menu_rows(&photo);
        assert!(!rows.contains(&ItemAction::Forward), "view-once never forwards");
        assert!(!rows.contains(&ItemAction::Download), "view-once never downloads");
        let mut channel = item(2, MediaKind::Photo);
        channel.in_channel = true;
        let rows = item_menu_rows(&channel);
        assert!(!rows.contains(&ItemAction::Forward), "channels carry no forward");
        assert!(!rows.contains(&ItemAction::ToggleStar), "channels carry no star");
        assert!(!rows.contains(&ItemAction::Delete), "not mine in a channel");
    }

    #[test]
    fn viewer_walks_viewable_items_and_clamps() {
        let items = sample();
        let mut gallery = GalleryState::global();
        assert_eq!(gallery.viewable_ids(&items), vec![MediaId(1), MediaId(2)]);
        assert!(!gallery.open_viewer(&items[2]), "documents never enter the viewer");
        assert!(gallery.open_viewer(&items[0]));
        let viewable = gallery.viewable_ids(&items);
        let viewer = gallery.viewer.as_mut().unwrap();
        assert!(!viewer.previous(&viewable), "stops at the start");
        assert!(viewer.next(&viewable));
        assert!(!viewer.next(&viewable), "stops at the end");
        viewer.zoom_in();
        assert!(viewer.zoom > 1.0);
        for _ in 0..20 {
            viewer.zoom_in();
        }
        assert_eq!(viewer.zoom, 4.0, "zoom clamps");
    }

    #[test]
    fn attach_keyboard_skips_disabled_rows() {
        let disabled = [AttachKind::Camera, AttachKind::Poll];
        let mut attach = AttachState::default();
        attach.open_first(&disabled);
        assert_eq!(attach.highlighted, Some(0));
        attach.handle_key(NavKey::Down, &disabled);
        attach.handle_key(NavKey::Down, &disabled);
        assert_eq!(AttachKind::ALL[attach.highlighted.unwrap()], AttachKind::Audio);
        assert_eq!(attach.handle_key(NavKey::Activate, &disabled), Some(AttachKind::Audio));
        assert!(!attach.open, "picking closes");
    }

    #[test]
    fn channel_attach_disables_location_contact_and_event() {
        // The egui channel rule: media, documents,
        // camera, audio and polls stay pickable.
        assert_eq!(
            AttachKind::CHANNEL_DISABLED,
            [AttachKind::Location, AttachKind::Contact, AttachKind::Event]
        );
        let mut attach = AttachState::default();
        attach.open_first(&AttachKind::CHANNEL_DISABLED);
        let mut picked = Vec::new();
        for _ in 0..AttachKind::ALL.len() {
            attach.handle_key(NavKey::Down, &AttachKind::CHANNEL_DISABLED);
            picked.push(AttachKind::ALL[attach.highlighted.unwrap()]);
        }
        assert!(
            picked.iter().all(|kind| !AttachKind::CHANNEL_DISABLED.contains(kind)),
            "keyboard never lands on a channel-disabled row: {picked:?}"
        );
        assert!(picked.contains(&AttachKind::Poll), "polls stay in a channel");
    }

    #[test]
    fn skin_tone_applies_only_to_eligible_emoji() {
        assert_eq!(apply_skin_tone("\u{1f44d}", SkinTone::Medium), "\u{1f44d}\u{1f3fd}");
        assert_eq!(apply_skin_tone("\u{270c}\u{fe0f}", SkinTone::Dark), "\u{270c}\u{1f3ff}");
        assert_eq!(apply_skin_tone("\u{1f600}", SkinTone::Dark), "\u{1f600}");
        assert_eq!(apply_skin_tone("\u{1f44d}", SkinTone::Default), "\u{1f44d}");
    }

    #[test]
    fn picker_filters_emoji_stickers_and_local_gifs() {
        let emojis = vec![
            EmojiEntry {
                glyph: "\u{1f600}".to_string(),
                name: "grinning face".to_string(),
                category: EmojiCategory::SmileysPeople,
                recent: true,
            },
            EmojiEntry {
                glyph: "\u{2615}".to_string(),
                name: "coffee".to_string(),
                category: EmojiCategory::FoodDrink,
                recent: false,
            },
        ];
        let mut picker = PickerState::default();
        assert_eq!(picker.visible_emoji(&emojis).len(), 1, "recents first");
        picker.query = "coffee".to_string();
        assert_eq!(picker.visible_emoji(&emojis).len(), 1, "query crosses categories");
        picker.query.clear();
        let packs = vec![StickerPack {
            id: 1,
            name: "Pack".to_string(),
            stickers: vec![
                StickerItem {
                    id: 1,
                    label: "wave".to_string(),
                    thumb: None,
                    favorite: true,
                    recent: true,
                },
                StickerItem {
                    id: 2,
                    label: "nod".to_string(),
                    thumb: None,
                    favorite: false,
                    recent: true,
                },
            ],
        }];
        assert_eq!(picker.visible_stickers(&packs).len(), 2, "favorite recent shows once");
        let gifs = vec![
            GifItem {
                id: 1,
                label: "old".to_string(),
                thumb: None,
                duration_secs: 2,
                recent: false,
            },
            GifItem {
                id: 2,
                label: "new".to_string(),
                thumb: None,
                duration_secs: 3,
                recent: true,
            },
        ];
        assert_eq!(picker.visible_gifs(&gifs)[0].id, 2, "local recents first");
    }

    #[test]
    fn emoji_catalog_carries_every_category_whole() {
        // The egui table whole: 349 glyphs over the eight
        // categories in picker order, none invented and
        // none filed under Recent without a book entry.
        let catalog = emoji_catalog(&[]);
        assert_eq!(catalog.len(), 349);
        let counts: Vec<usize> = EmojiCategory::ALL
            .iter()
            .map(|category| catalog.iter().filter(|entry| entry.category == *category).count())
            .collect();
        assert_eq!(counts, vec![0, 81, 37, 52, 36, 38, 46, 40, 19]);
        assert!(catalog.iter().all(|entry| !entry.recent && !entry.name.is_empty()));
        let mut picker = PickerState::default();
        assert!(picker.visible_emoji(&catalog).is_empty(), "no book, no recents");
        for category in EmojiCategory::ALL.into_iter().skip(1) {
            picker.category = category;
            assert!(!picker.visible_emoji(&catalog).is_empty(), "{category:?} paints");
        }
        // Search follows the egui keyword rule across
        // categories, Indonesian keywords included.
        picker.query = "up thumbs".to_owned();
        let hits = picker.visible_emoji(&catalog);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].glyph, "\u{1f44d}");
        picker.query = "thumbs cat".to_owned();
        assert!(picker.visible_emoji(&catalog).is_empty(), "every word must land");
        picker.query = "kucing".to_owned();
        assert_eq!(picker.visible_emoji(&catalog)[0].glyph, "\u{1f431}");
        picker.query = "\u{1f431}".to_owned();
        assert_eq!(picker.visible_emoji(&catalog).len(), 1, "the glyph itself matches");
    }

    #[test]
    fn emoji_recents_book_orders_caps_and_persists() {
        let mut recents: Vec<String> = Vec::new();
        push_emoji_recent(&mut recents, "\u{1f600}");
        push_emoji_recent(&mut recents, "\u{1f44d}");
        push_emoji_recent(&mut recents, "\u{1f600}");
        push_emoji_recent(&mut recents, "");
        assert_eq!(recents, vec!["\u{1f600}".to_owned(), "\u{1f44d}".to_owned()]);
        for index in 0..EMOJI_RECENT_CAP + 5 {
            push_emoji_recent(&mut recents, &format!("e{index}"));
        }
        assert_eq!(recents.len(), EMOJI_RECENT_CAP);
        // Recent paints in book order, deduped against the
        // catalog copy, and a skin-toned pick outside the
        // table still stands.
        let book = vec![
            "\u{1f525}".to_owned(),
            "\u{1f44d}\u{1f3fd}".to_owned(),
            "\u{1f600}".to_owned(),
            "\u{1f525}".to_owned(),
        ];
        let catalog = emoji_catalog(&book);
        let picker = PickerState::default();
        let visible: Vec<&str> =
            picker.visible_emoji(&catalog).iter().map(|entry| entry.glyph.as_str()).collect();
        assert_eq!(visible, vec!["\u{1f525}", "\u{1f44d}\u{1f3fd}", "\u{1f600}"]);
        // The shared file round-trips through a temp
        // feature-state directory; a corrupt file and a
        // missing file both load empty, and duplicates,
        // blanks and overflow fold out on load.
        let dir = std::env::temp_dir()
            .join(format!("whatnext-gpui-emoji-recents-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(load_emoji_recents(&dir).is_empty(), "missing file loads empty");
        save_emoji_recents(&dir, &book);
        assert_eq!(
            load_emoji_recents(&dir),
            vec!["\u{1f525}".to_owned(), "\u{1f44d}\u{1f3fd}".to_owned(), "\u{1f600}".to_owned()]
        );
        std::fs::write(dir.join(EMOJI_RECENTS_FILE), "not json").expect("corrupt fixture");
        assert!(load_emoji_recents(&dir).is_empty(), "corrupt file loads empty");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn location_pin_and_validation() {
        let mut location = LocationState::new();
        assert!(!location.can_send(), "no pin, no send");
        assert!(!location.set_pin(91.0, 0.0), "latitude range");
        assert!(!location.set_pin(f64::NAN, 0.0), "non-finite rejected");
        assert!(location.set_pin(-1.2, 116.8));
        assert!(location.can_send());
        location.zoom_by(100);
        assert_eq!(location.zoom, MAP_ZOOM_MAX);
    }

    #[test]
    fn contact_selection_single_and_multi() {
        let mut contacts = ContactState::default();
        contacts.toggle(1);
        contacts.toggle(2);
        assert_eq!(contacts.selected, BTreeSet::from([2]), "single replaces");
        contacts.multi = true;
        contacts.toggle(1);
        assert_eq!(contacts.selected.len(), 2);
        contacts.toggle(1);
        assert_eq!(contacts.selected.len(), 1, "multi toggles off");
    }

    #[test]
    fn poll_draft_validation_and_option_cap() {
        let mut poll = PollDraft::default();
        assert!(!poll.can_send());
        poll.question = "Ship it?".to_string();
        poll.options = vec!["Yes".to_string(), "  ".to_string()];
        assert!(!poll.can_send(), "one filled option is not a poll");
        poll.options[1] = "No".to_string();
        assert!(poll.can_send());
        while poll.add_option() {}
        assert_eq!(poll.options.len(), POLL_MAX_OPTIONS);
        assert!(!poll.remove_option(POLL_MAX_OPTIONS), "out of range");
    }

    #[test]
    fn event_draft_validation_and_date_math() {
        let mut event = EventDraft::default();
        assert_eq!(event.validation_error(), Some("event.error_name"));
        event.name = "Demo".to_string();
        assert!(event.validation_error().is_some(), "start required");
        event.start_date = "2026-12-31".to_string();
        event.start_time = "23:30".to_string();
        event.end_date = "2027-01-01".to_string();
        event.end_time = "00:30".to_string();
        assert!(event.can_create(), "end after start across the year edge");
        event.end_date.clear();
        assert!(!event.can_create(), "same-day end before start");
        assert_eq!(
            event_minutes("2026-12-10", "09:05"),
            event_minutes("2026-12-10", "08:05").map(|minutes| minutes + 60)
        );
        assert_eq!(event_minutes("2026-13-01", "09:00"), None);
        assert_eq!(event_minutes("2026-12-10", "24:00"), None);
        assert_eq!(event_minutes("2026-02-31", "09:00"), None);
    }

    #[test]
    fn date_only_edit_shifts_the_untouched_end_date() {
        let mut draft = EventDraft {
            name: "Review".to_string(),
            start_date: "2026-12-12".to_string(),
            start_time: "19:00".to_string(),
            end_date: "2026-12-10".to_string(),
            end_time: "21:00".to_string(),
            ..EventDraft::default()
        };
        // The raw draft reads end before start; the edit
        // submit shifts the untouched end by the same
        // two days the start moved.
        assert!(!draft.can_create());
        let shifted = draft.for_edit_submit("2026-12-10", "2026-12-10");
        assert_eq!(shifted.end_date, "2026-12-12");
        assert!(shifted.can_create());
        // A touched end date stands as typed.
        draft.end_date = "2026-12-11".to_string();
        let touched = draft.for_edit_submit("2026-12-10", "2026-12-10");
        assert_eq!(touched.end_date, "2026-12-11");
        // No end time, no shift.
        draft.end_date = "2026-12-10".to_string();
        draft.end_time.clear();
        let open = draft.for_edit_submit("2026-12-10", "2026-12-10");
        assert_eq!(open.end_date, "2026-12-10");
    }

    #[test]
    fn edit_seed_without_an_end_saves_as_it_stands() {
        // The edit seed of an event without an end:
        // end date carries the start date, end time
        // empty. The egui rule reads that as no end,
        // so Save stands enabled before any touch.
        let draft = EventDraft {
            name: "Review".to_string(),
            start_date: "2026-12-10".to_string(),
            start_time: "19:00".to_string(),
            end_date: "2026-12-10".to_string(),
            end_time: String::new(),
            ..EventDraft::default()
        };
        assert_eq!(draft.validation_error(), None);
        assert!(draft.can_create());
    }

    #[test]
    fn malformed_end_reads_as_format_not_order() {
        // The egui split: an end that does not parse
        // is the format refusal, only an end at or
        // before the start is the order one.
        let mut draft = EventDraft {
            name: "Review".to_string(),
            start_date: "2026-12-10".to_string(),
            start_time: "19:00".to_string(),
            end_date: "2026-13-40".to_string(),
            end_time: "21:00".to_string(),
            ..EventDraft::default()
        };
        assert_eq!(draft.validation_error(), Some("event.error_start"));
        draft.end_date = "2026-12-10".to_string();
        draft.end_time = "not-a-time".to_string();
        assert_eq!(draft.validation_error(), Some("event.error_start"));
        draft.end_time = "19:00".to_string();
        assert_eq!(draft.validation_error(), Some("event.error_end"));
        draft.end_time = "18:00".to_string();
        assert_eq!(draft.validation_error(), Some("event.error_end"));
        draft.end_time = "21:00".to_string();
        assert_eq!(draft.validation_error(), None);
    }

    #[test]
    fn format_helpers_and_grid_geometry() {
        assert_eq!(format_duration(65), "1:05");
        assert_eq!(format_duration(3661), "1:01:01");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.0 KB");
        assert_eq!(link_host("https://example.com/a?b=1"), "example.com");
        assert_eq!(grid_columns(376.0), 3, "drawer width is three columns");
        assert_eq!(grid_columns(1200.0), 6, "global gallery caps at six");
        assert_eq!(grid_columns(f32::NAN), 3);
        assert!(grid_cell(376.0, 3) > 120.0);
    }

    #[test]
    fn viewer_stage_spans_the_surface_measure() {
        // The 1000 pt critic surface: the stage stands at
        // 860 wide, not the old square placeholder's 619.
        let (w, h) = viewer_stage_size(1000.0);
        assert!((w - 860.0).abs() < 0.01);
        assert!((h - 619.2).abs() < 0.01);
        // Narrow windows keep the floors.
        assert_eq!(viewer_stage_size(200.0), (240.0, 200.0));
    }

    #[test]
    fn photo_bytes_resolve_to_tile_and_viewer_sources() {
        // Encoded model bytes stand as both sources, so the
        // grid tile, the viewer stage and the strip all
        // paint the same pixels.
        let resolved =
            item(1, MediaKind::Photo).with_photo_bytes(Some(crate::model::DEMO_PHOTO_PNG));
        assert_eq!(resolved.load, LoadState::Ready);
        assert!(resolved.tile_source().is_some());
        assert!(resolved.viewer_source().is_some());
        // A JPEG header claims a source too: the format is
        // sniffed, never assumed from the caller.
        let jpeg = item(2, MediaKind::Photo).with_photo_bytes(Some(&[0xff, 0xd8, 0xff, 0xe0]));
        assert_eq!(jpeg.load, LoadState::Ready);
        assert!(jpeg.tile_source().is_some());
    }

    #[test]
    fn photo_bytes_absent_or_unclaimed_read_honest_states() {
        // No bytes yet is not-downloaded, not a ready
        // placeholder; bytes no format claims are failed,
        // never a broken image.
        let missing = item(1, MediaKind::Photo).with_photo_bytes(None);
        assert_eq!(missing.load, LoadState::NotDownloaded);
        assert!(missing.tile_source().is_none());
        let bogus = item(2, MediaKind::Photo).with_photo_bytes(Some(b"not an image"));
        assert_eq!(bogus.load, LoadState::Failed);
        assert!(bogus.tile_source().is_none());
        assert!(bogus.viewer_source().is_none());
        let empty = item(3, MediaKind::Photo).with_photo_bytes(Some(&[]));
        assert_eq!(empty.load, LoadState::Failed);
    }

    #[test]
    fn view_once_never_stores_photo_bytes() {
        let mut once = item(1, MediaKind::Photo);
        once.view_once = true;
        once.set_photo_bytes(Some(crate::model::DEMO_PHOTO_PNG));
        assert!(once.thumb.is_none() && once.full.is_none());
        assert!(once.tile_source().is_none());
        assert!(once.viewer_source().is_none());
    }

    #[test]
    fn message_media_bytes_resolve_the_gallery_item() {
        let model = crate::model::DemoModel::demo();
        let photo = model
            .messages_for(ChatId(1))
            .into_iter()
            .find(|message| message.kind == crate::model::MessageKind::Image)
            .expect("demo dataset carries a photo")
            .clone();
        // The gallery item paints the same model bytes
        // the conversation tile paints.
        let mut resolved = item(photo.id.0, MediaKind::Photo);
        resolved.apply_message_media(&photo);
        assert!(!resolved.view_once);
        assert_eq!(resolved.load, LoadState::Ready);
        assert!(resolved.tile_source().is_some());
        assert!(resolved.viewer_source().is_some());
        // View-once travels with the message and stores
        // no source, whatever bytes sit on it.
        let mut once_message = photo.clone();
        once_message.view_once = true;
        let mut once = item(photo.id.0, MediaKind::Photo);
        once.apply_message_media(&once_message);
        assert!(once.view_once);
        assert!(once.thumb.is_none() && once.full.is_none());
        assert!(once.tile_source().is_none());
        // A document item keeps its row state: preview
        // bytes on the message never read as a photo load.
        let mut document = item(
            photo.id.0,
            MediaKind::Document {
                name: "report.pdf".to_string(),
                size_bytes: Some(2048),
                page_count: None,
            },
        );
        document.apply_message_media(&photo);
        assert_eq!(document.load, LoadState::Ready);
        assert!(document.thumb.is_none() && document.full.is_none());
    }

    #[test]
    fn tile_source_falls_back_to_full_pixels() {
        // Only full-size pixels resolved: the tile paints
        // them cover-cropped instead of a placeholder.
        let mut full_only = item(1, MediaKind::Photo);
        full_only.full = crate::avatar::photo_source(crate::model::DEMO_PHOTO_PNG);
        assert!(full_only.thumb.is_none());
        assert!(full_only.tile_source().is_some());
    }

    #[test]
    fn view_once_offered_only_for_single_photo_or_video() {
        let staged = |kind| StagedItem {
            id: 1,
            name: "file".to_string(),
            kind,
            thumb: None,
            size_label: String::new(),
            view_once: false,
            hd: false,
        };
        assert!(view_once_offered(&[staged(StagedKind::Photo)]));
        assert!(!view_once_offered(&[staged(StagedKind::Document)]));
        assert!(!view_once_offered(&[staged(StagedKind::Photo), staged(StagedKind::Photo)]));
        assert!(!view_once_offered(&[]));
    }

    /// The send gate behind the toggle, the egui rule:
    /// view-once reaches the wire only for the single
    /// photo or video it was armed on. An album that
    /// grew after arming, and a flag on a GIF, document
    /// or audio file, send plain.
    #[test]
    fn staged_view_once_sent_only_for_the_single_armed_photo_or_video() {
        let armed = |id, kind| StagedItem {
            id,
            name: "file".to_string(),
            kind,
            thumb: None,
            size_label: String::new(),
            view_once: true,
            hd: false,
        };
        assert!(staged_view_once_sent(&[armed(1, StagedKind::Photo)]));
        assert!(staged_view_once_sent(&[armed(1, StagedKind::Video)]));
        assert!(
            !staged_view_once_sent(&[armed(1, StagedKind::Photo), armed(2, StagedKind::Photo)]),
            "an album sends plain even when its first file was armed alone"
        );
        for kind in [StagedKind::Gif, StagedKind::Document, StagedKind::Audio] {
            assert!(!staged_view_once_sent(&[armed(1, kind)]), "{kind:?} never view-once");
        }
        let mut unarmed = armed(1, StagedKind::Photo);
        unarmed.view_once = false;
        assert!(!staged_view_once_sent(&[unarmed]));
        assert!(!staged_view_once_sent(&[]));
    }

    /// Album reorder targets: a tile stop moves its own
    /// staging id one place, edges and non-tile stops
    /// answer nothing instead of wrapping.
    #[test]
    fn staged_reorder_target_moves_the_ring_tile_inside_the_album() {
        let item = |id| StagedItem {
            id,
            name: "file".to_string(),
            kind: StagedKind::Photo,
            thumb: None,
            size_label: String::new(),
            view_once: false,
            hd: false,
        };
        let album = [item(7), item(9), item(11)];
        assert_eq!(staged_reorder_target(&album, "staged-edit-9", -1), Some((9, 0)));
        assert_eq!(staged_reorder_target(&album, "staged-remove-9", 1), Some((9, 2)));
        assert_eq!(staged_reorder_target(&album, "staged-hd-7", 1), Some((7, 1)));
        assert_eq!(staged_reorder_target(&album, "staged-edit-7", -1), None, "left edge");
        assert_eq!(staged_reorder_target(&album, "staged-edit-11", 1), None, "right edge");
        assert_eq!(staged_reorder_target(&album, "media-staged-caption", 1), None);
        assert_eq!(staged_reorder_target(&album, "media-staged-send", -1), None);
        assert_eq!(staged_reorder_target(&album, "staged-edit-99", 1), None, "unknown id");
        assert_eq!(staged_reorder_target(&album, "staged-edit-x", 1), None, "unparsable id");
    }

    #[test]
    fn editor_is_offered_for_photos_but_never_gifs() {
        let staged = |kind| StagedItem {
            id: 1,
            name: "file".to_string(),
            kind,
            thumb: None,
            size_label: String::new(),
            view_once: false,
            hd: false,
        };
        assert!(staged_photo_editable(&staged(StagedKind::Photo)));
        assert!(
            !staged_photo_editable(&staged(StagedKind::Gif)),
            "a GIF is never offered the editor"
        );
        assert!(!staged_photo_editable(&staged(StagedKind::Video)));
        assert!(!staged_photo_editable(&staged(StagedKind::Document)));
        assert!(!staged_photo_editable(&staged(StagedKind::Audio)));
    }
    #[test]
    fn open_route_follows_the_kind_and_view_once() {
        assert_eq!(open_route(&item(1, MediaKind::Photo)), OpenRoute::Viewer);
        assert_eq!(open_route(&item(2, MediaKind::Video { duration_secs: 3 })), OpenRoute::Viewer);
        assert_eq!(
            open_route(&item(
                3,
                MediaKind::Document {
                    name: "a.pdf".to_string(),
                    size_bytes: Some(1),
                    page_count: None
                }
            )),
            OpenRoute::Download
        );
        assert_eq!(
            open_route(&item(
                4,
                MediaKind::Link { url: "https://example.com".to_string(), title: String::new() }
            )),
            OpenRoute::OpenLink("https://example.com".to_string())
        );
        let mut once = item(5, MediaKind::Photo);
        once.view_once = true;
        assert_eq!(open_route(&once), OpenRoute::LocateInChat);
    }

    #[test]
    fn captioned_media_stands_on_the_links_tab_beside_its_own() {
        // Core counts a caption link beside the media:
        // the photo stands on Photos and Links, counts on
        // both, opens the viewer from Photos and the link
        // from Links, and offers Copy link. View-once
        // surfaces no link anywhere.
        let mut photo = item(1, MediaKind::Photo);
        photo.caption = "guide at https://example/a".to_string();
        photo.link = Some(MediaLink { url: "https://example/a".to_string(), title: String::new() });
        assert!(GalleryTab::Photos.matches_item(&photo));
        assert!(GalleryTab::Links.matches_item(&photo));
        let state = GalleryState::global();
        let counts = state.counts(std::slice::from_ref(&photo));
        assert_eq!((counts.photos, counts.links), (1, 1));
        assert_eq!(open_route_on_tab(&photo, GalleryTab::Photos), OpenRoute::Viewer);
        assert_eq!(
            open_route_on_tab(&photo, GalleryTab::Links),
            OpenRoute::OpenLink("https://example/a".to_string())
        );
        assert!(item_menu_rows(&photo).contains(&ItemAction::CopyLink));
        assert!(photo.matches_query("example"));
        let mut once = photo.clone();
        once.view_once = true;
        assert!(!GalleryTab::Links.matches_item(&once));
        assert_eq!(state.counts(std::slice::from_ref(&once)).links, 0);
        assert!(!item_menu_rows(&once).contains(&ItemAction::CopyLink));
    }

    #[test]
    fn local_media_ids_are_stable_and_never_zero() {
        let a = std::path::Path::new("/data/plugin-state/stickers/pack/a.png");
        let b = std::path::Path::new("/data/plugin-state/stickers/other/a.png");
        assert_eq!(local_media_id(a), local_media_id(a));
        assert_ne!(local_media_id(a), local_media_id(b));
        assert_ne!(local_media_id(a), 0);
    }

    #[test]
    fn gif_mime_names_only_looping_containers() {
        assert_eq!(gif_mime(std::path::Path::new("loop.GIF")), Some("image/gif"));
        assert_eq!(gif_mime(std::path::Path::new("loop.mp4")), Some("video/mp4"));
        assert_eq!(gif_mime(std::path::Path::new("loop.webm")), Some("video/webm"));
        assert_eq!(gif_mime(std::path::Path::new("still.png")), None);
        assert_eq!(gif_mime(std::path::Path::new("noext")), None);
    }
}

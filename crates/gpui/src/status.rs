//! Status surfaces for the GPUI rewrite, sliced in the
//! WhatsApp native anatomy the settled egui shell already
//! carries (`crates/app/src/panels/status.rs` plus
//! `status_row.rs`, `status_composer.rs` and
//! `status_composer_sheets.rs`): the 440pt Status panel
//! (title, outline plus create menu, kebab with Status
//! privacy, the My Status row with its add badge and split
//! tap rule, Recent updates, Viewed updates, and muted
//! authors filed behind the Hidden row with its green
//! Show/Hide action), the right pane's Share status
//! placeholder with its two creation circles, the portrait
//! row of tall cards (my card, Add status card, one card
//! per author), the Status privacy page and its contact
//! picker drilled into the panel, the full-window viewer
//! overlay (progress segments, author header, kebab and
//! close, tap zones, hold to pause, reply pill with the
//! heart reaction, viewers row and sheet on my own run,
//! delete confirm), and the full-window composer (coloured
//! text stage with emoji, Aa font and palette tools, black
//! media stage with caption pill and staged-file chip,
//! audience pill, green send FAB, emoji sheet, Status
//! privacy sheet and its contact picker).
//!
//! Discipline, following `calls`, `media` and `business`:
//! pure state the caller entity owns ([`StatusState`]),
//! caller data in [`StatusProps`], stateless render helpers
//! that build a fresh element tree each frame, and one
//! [`StatusAction`] per tap through a plain function pointer
//! wired with `Context::listener`. [`StatusState::apply`]
//! settles what this module can settle itself (pages,
//! menus, the muted section, viewer stepping and pausing,
//! composer tools and sheets, picker drafts, guarded
//! submits) and returns `false` for what only the caller can
//! run (posting, deleting, muting an author, writing the
//! audience record, sending a reply or reaction, picking a
//! file, fetching media, marking a status viewed), so no tap
//! is silently swallowed. Two cases deserve care:
//!
//! * Opening a run settles the viewer here and still returns
//!   `false`: the caller marks the shown item viewed (and
//!   sends the view receipt only while read receipts are
//!   on, the egui shell's gate) and starts its media fetch,
//!   then reports each later shown item the same way by
//!   watching [`ViewerState::index`].
//! * A guarded submit (post with nothing to post, post or
//!   delete or reply while one is already in flight) returns
//!   `true` when the guard itself ate the tap, so a double
//!   tap never double-sends. An empty text post also lands
//!   the catalog error line on the stage, like the egui
//!   composer.
//!
//! Text entry belongs to the caller's text field: the text
//! stage, caption pill, reply pill and search pills paint
//! the caller's value and ask for focus with
//! [`StatusAction::FocusField`], they never edit. The draft
//! strings live in state so the caller field and this module
//! read one copy; the caller writes them back through the
//! `set_*` methods as the user types.
//!
//! Wording ports the settled locale catalogs
//! (`crates/app/locales/panels.toml` and
//! `settings.toml`, plus their Indonesian twins). Keys the
//! central i18n catalog already carries resolve through
//! [`crate::i18n`]; the rest are copied verbatim, English
//! and Indonesian, into the local tables below, never
//! re-translated here. Feed grouping (one
//! row per author, newest first, recent before viewed,
//! muted behind Hidden, the ring's viewed flags oldest
//! first, the viewer opening at the first unviewed item),
//! the 24-hour lifetime, the age label (Today/Yesterday at
//! the clock time, never relative), the audience arithmetic
//! (contacts, except, only share with, close friends), the
//! composer palette and Aa font cycles, the viewer's five
//! seconds per item (a video plays its own length), tap
//! zones (left third back, rest forward, first item replays)
//! and pause rules (hold, menu, viewers sheet and reply
//! focus freeze the timer) all port the egui surfaces rule
//! for rule.
//!
//! No fake final data anywhere: my statuses, the feed,
//! contacts, viewers, reactions and media are
//! caller-supplied, an empty feed renders the native empty
//! state, a sync in flight renders loading rows and never
//! the empty text, a failed photo says so and its stage tap
//! retries, and a status kind the viewer cannot present
//! reads as its typed kind label, never a fabricated
//! player. The viewer menu carries the rows a backend
//! path exists for: forward (the caller's forward picker
//! over the broadcast-addressed wire command), download
//! on a photo or video, and mute or delete by run. No
//! archive or mention row stands: the backend contract
//! carries no status archive and no mention set on a
//! status or its post commands, so neither is invented
//! here.
//!
//! Theme, icons, i18n and a11y ride the shared facades:
//! every color is a [`Theme`] token except the measured
//! status-stage values the egui tokens pin (add badge,
//! close-friends purple, segment track, caption and notice
//! fills, the white-on-stage ink that sits on caller media
//! or a chosen text background, not on a themed surface),
//! every glyph is an [`Icon`] through `icons::element`
//! (selected means filled, resting means outline), every
//! string resolves through the locale, and every control
//! carries an [`crate::a11y`] node (radios and checkboxes
//! announce their checked state and position, the heart its
//! pressed state, progress segments their readout, rows
//! their position in the set). Hit targets keep the 40pt
//! floor even where the painted disc is smaller.
//!
//! Wiring: `lib.rs` declares the module and the shell
//! holds the state beside the model, feeds it backend
//! events, renders it in place of the old generic Status
//! panel (placeholder, portrait section and overlay
//! included), drives the viewer clock, and runs its
//! actions against the backend.
//!
//! UNVERIFIED, stated plainly: pixel parity on a real
//! GPU window, the Material glyph family resolution the
//! icons module already flags, and pixel parity against
//! native. The feed ring paints as one bordered disc in the
//! run's state color (accent while anything is unviewed,
//! faint once viewed or muted): GPUI divs cannot stroke the
//! per-status arcs the egui ring paints, so the segmented
//! ring needs the canvas path port; [`ring_segments`] pins
//! the arc geometry for that port and the row's a11y label
//! carries the counts meanwhile. Video statuses paint the
//! caller's poster with a play disc until the caller's
//! player stands on the shown item (the shared video
//! crate, presented through `crate::video_stage`); then
//! the presented frame replaces the poster and the
//! transport bar rides the stage foot. Live playback
//! against a real account stays UNVERIFIED until the
//! owner runs it.

use gpui::{
    div, img, prelude::*, px, AnyElement, Context, Div, FontWeight, ImageSource, ObjectFit,
    Stateful, StyledImage,
};

use crate::a11y::{self, TriState};
use crate::i18n::{self, Locale};
use crate::icons::{self, Icon};
use crate::theme::{Color, Theme};

// ----------------------------------------------------------------
// Geometry
// ----------------------------------------------------------------

/// Panel width in points: the native list width
/// (`Layout::chat_list`), the panel these pages replace.
/// The caller places the panel; this module never positions
/// itself.
pub const WIDTH: f32 = 440.0;
/// Feed and My Status row height (the shared list row).
pub const ROW_H: f32 = 64.0;
/// Feed avatar diameter (the shared list avatar).
pub const AVATAR: f32 = 49.0;
/// Audience row height (the native privacy row).
pub const AUDIENCE_ROW_H: f32 = 64.0;
/// Picker contact row height.
pub const PICKER_ROW_H: f32 = 56.0;
/// Portrait status card width (the phone client's tall
/// card, three across a phone width with the row's gaps).
pub const CARD_W: f32 = 104.0;
/// Portrait status card height.
pub const CARD_H: f32 = 156.0;
/// Portrait card avatar diameter (radius 21 doubled).
pub const CARD_AVATAR: f32 = 42.0;
/// Viewer stage widest width: the native viewer's column.
pub const STAGE_MAX_W: f32 = 430.0;
/// Viewer header height, segments included.
pub const VIEWER_HEADER_H: f32 = 72.0;
/// Viewer footer height: one row in both runs.
pub const VIEWER_FOOTER_H: f32 = 64.0;
/// Progress segment height.
pub const SEGMENT_H: f32 = 3.0;
/// Progress segment gap.
pub const SEGMENT_GAP: f32 = 4.0;
/// Composer send FAB diameter.
pub const SEND_FAB: f32 = 56.0;
/// Share placeholder creation circle diameter.
pub const SHARE_CIRCLE: f32 = 64.0;
/// A status's lifetime: it leaves the feed 24 hours after
/// it was posted.
pub const LIFETIME_SECS: i64 = 24 * 3600;
/// How long one viewer item plays before the viewer
/// advances on its own: the native viewer's five seconds
/// for text and photo statuses. A video status plays for
/// its own recorded length instead.
pub const VIEW_SECONDS: f64 = 5.0;
/// The heart reaction the viewer footer files, and takes
/// back on a second tap.
pub const HEART: &str = "\u{2764}\u{fe0f}";

/// The text stage palette, in cycle order: the house green
/// first (the colour a text status wore before the palette
/// existed), then the WA Web family. ARGB words, as posted.
pub const COMPOSER_BG_ARGB: [u32; 8] = [
    0xFF00_A884,
    0xFF02_7EB5,
    0xFF8E_24AA,
    0xFFE6_5100,
    0xFFC2_185B,
    0xFFB7_1C1C,
    0xFF00_695C,
    0xFF37_474F,
];

/// The Aa cycle's protocol font values (extended-text
/// FontType numbering): system, system bold, script,
/// courier bold.
pub const COMPOSER_FONTS: [u8; 4] = [0, 3, 2, 7];

/// The ARGB word one palette index posts with; the cycle
/// wraps.
#[must_use]
pub fn composer_bg_argb(index: usize) -> u32 {
    COMPOSER_BG_ARGB[index % COMPOSER_BG_ARGB.len()]
}

/// The protocol font value one Aa index posts with; the
/// cycle wraps.
#[must_use]
pub fn composer_font_value(index: usize) -> u8 {
    COMPOSER_FONTS[index % COMPOSER_FONTS.len()]
}

/// A wire ARGB word as a paint color. Alpha is dropped:
/// stage backgrounds post opaque.
#[must_use]
pub fn argb_color(argb: u32) -> Color {
    Color::opaque(argb & 0x00FF_FFFF)
}

// Measured status-stage values, ported from
// `crates/app/src/tokens.rs` (`tokens::status`). They sit
// on caller media or a chosen text background, so they do
// not follow the scheme.
const ADD_BADGE_DISC: Color = Color::opaque(0xFA_FAFA);
const ADD_BADGE_GLYPH: Color = Color::opaque(0x12_1212);
const CLOSE_FRIENDS_PURPLE: Color = Color::opaque(0xC1_5ADD);
const VIEWERS_SHEET_FILL: Color = Color::opaque(0x1A_1A1A);
const STAGE_FILL: Color = Color::opaque(0x20_2020);
const STAGE_SCRIM: Color = Color::with_alpha(0x0A_0A0A, 235);
const SEGMENT_TRACK: Color = Color::with_alpha(0xFF_FFFF, 60);
const TOOL_HOVER_WASH: Color = Color::with_alpha(0xFF_FFFF, 36);
const NOTICE_FILL: Color = Color::with_alpha(0x00_0000, 170);
const PLAY_DISC: Color = Color::with_alpha(0x00_0000, 140);
const COMPOSER_HINT: Color = Color::with_alpha(0xFF_FFFF, 200);
const CAPTION_FILL: Color = Color::with_alpha(0x00_0000, 150);
const CAPTION_HINT: Color = Color::with_alpha(0xFF_FFFF, 170);
const SHEET_DIM: Color = Color::with_alpha(0x00_0000, 120);
const CARD_SCRIM: Color = Color::with_alpha(0x00_0000, 110);
const STAGE_INK: Color = Color::opaque(0xFF_FFFF);
const STAGE_INK_SECONDARY: Color = Color::with_alpha(0xFF_FFFF, 180);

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
/// the central catalog has not copied yet. Sorted by key. When
/// the central catalog grows a key, delete the copy here; the parity
/// test below fails while a key lives in both places.
pub const EN: &[(&str, &str)] = &[
    ("privacy.status_close_friends_include", "Include people"),
    ("privacy.status_cross_post_caption", "Also share my status to"),
    ("privacy.status_except", "My contacts except"),
    ("privacy.status_excluded_count", "{count} contacts excluded"),
    ("privacy.status_excluded_short", "{count} excluded"),
    ("privacy.status_included_count", "{count} included"),
    ("privacy.status_share_facebook", "Share to Facebook"),
    ("privacy.status_share_instagram", "Share to Instagram"),
    ("privacy.status_share_with", "Only share with"),
    ("privacy.status_shared_count", "Only share with {count} contacts"),
    ("updates.age_today", "Today at {time}"),
    ("updates.age_yesterday", "Yesterday at {time}"),
    ("updates.background_color", "Background color"),
    ("updates.delete_body", "This status update will be deleted for everyone who received it."),
    ("updates.delete_title", "Delete this status update?"),
    ("updates.deleting", "Deleting…"),
    ("updates.emoji", "Emoji"),
    ("updates.empty_error", "Type a status first."),
    ("updates.font_style", "Font style"),
    ("updates.hidden", "Hidden"),
    ("updates.instagram_story", "Instagram story"),
    ("updates.media", "Media"),
    ("updates.media_kind_error", "That file is not a photo or a video."),
    ("updates.media_read_error", "That file could not be read."),
    ("updates.menu_photos_videos", "Photos & videos"),
    ("updates.menu_text", "Text"),
    ("updates.no_recipients", "Nobody to post to yet. Your status goes to your saved contacts."),
    ("updates.photo", "Photo"),
    ("updates.photo_failed", "This photo could not be loaded. Tap to try again."),
    ("updates.picker_search", "Search contacts"),
    ("updates.posting", "Posting…"),
    ("updates.privacy_none_caption", "Contacts you can choose from will show up here."),
    ("updates.react", "React"),
    ("updates.reply_send", "Send reply"),
    ("updates.selected_count", "{count} selected"),
    ("updates.send_status", "Send status"),
    ("updates.share_media", "Photo and video"),
    ("updates.share_subtitle", "Share photos, videos and text that disappear after 24 hours."),
    ("updates.share_text", "Text status"),
    ("updates.share_title", "Share status"),
    ("updates.video", "Video"),
    ("updates.viewer_menu", "More options"),
    ("updates.voice", "Voice message"),
    ("video.audio_codec_type", "MPEG-4 audio (type {type})"),
    (
        "video.audio_codec_unsupported",
        "This video uses {codec} audio, which whatNext cannot play yet.",
    ),
    ("video.audio_decode_failed", "This video's audio track could not be decoded."),
    ("video.audio_read_failed", "This video's audio track could not be read."),
    ("video.audio_too_long", "This video's audio track is too long to play."),
    (
        "video.codec_unsupported",
        "This video uses the {name} codec, which whatNext cannot play yet.",
    ),
    ("video.decode_failed", "That video could not be decoded."),
    ("video.decoder_start_failed", "The video decoder could not start on this device."),
    ("video.file_read_failed", "That video's downloaded file could not be read."),
    ("video.no_track", "That video has no video track to play."),
    ("video.not_playable", "That file is not a playable video."),
    ("viewer.audio_format_unsupported", "The audio output format {format} is not supported."),
    ("viewer.audio_output_open_failed", "Could not open the audio output: {error}"),
    ("viewer.audio_output_start_failed", "Could not start the audio output: {error}"),
    ("viewer.audio_output_unavailable", "Audio output unavailable: {error}"),
    ("viewer.download", "Download"),
    ("viewer.exit_fullscreen", "Exit fullscreen"),
    ("viewer.fullscreen", "Fullscreen"),
    ("viewer.no_audio_output", "No audio output device found."),
    ("viewer.pause", "Pause"),
    ("viewer.play", "Play"),
    ("viewer.playback_start_failed", "Could not start playback: {error}"),
    ("viewer.playback_stopped", "Playback stopped before it started."),
    ("viewer.seek", "Seek"),
];

/// Indonesian copies from `crates/app/locales/id/`, the
/// same keys in the same order as [`EN`].
pub const ID: &[(&str, &str)] = &[
    ("privacy.status_close_friends_include", "Sertakan orang"),
    ("privacy.status_cross_post_caption", "Bagikan juga status saya ke"),
    ("privacy.status_except", "Kontak saya kecuali"),
    ("privacy.status_excluded_count", "{count} kontak dikecualikan"),
    ("privacy.status_excluded_short", "{count} dikecualikan"),
    ("privacy.status_included_count", "{count} disertakan"),
    ("privacy.status_share_facebook", "Bagikan ke Facebook"),
    ("privacy.status_share_instagram", "Bagikan ke Instagram"),
    ("privacy.status_share_with", "Hanya bagikan kepada"),
    ("privacy.status_shared_count", "Hanya bagikan kepada {count} kontak"),
    ("updates.age_today", "Hari Ini Pukul {time}"),
    ("updates.age_yesterday", "Kemarin Pukul {time}"),
    ("updates.background_color", "Warna latar"),
    (
        "updates.delete_body",
        "Pembaruan status ini akan dihapus untuk semua orang yang menerimanya.",
    ),
    ("updates.delete_title", "Hapus pembaruan status ini?"),
    ("updates.deleting", "Menghapus…"),
    ("updates.emoji", "Emoji"),
    ("updates.empty_error", "Ketik status terlebih dahulu."),
    ("updates.font_style", "Gaya huruf"),
    ("updates.hidden", "Disembunyikan"),
    ("updates.instagram_story", "Cerita Instagram"),
    ("updates.media", "Media"),
    ("updates.media_kind_error", "File tersebut bukan foto atau video."),
    ("updates.media_read_error", "File tersebut tidak dapat dibaca."),
    ("updates.menu_photos_videos", "Foto & Video"),
    ("updates.menu_text", "Teks"),
    (
        "updates.no_recipients",
        "Belum ada penerima untuk posting. Status Anda akan dikirim ke kontak yang tersimpan.",
    ),
    ("updates.photo", "Foto"),
    ("updates.photo_failed", "Foto ini tidak dapat dimuat. Ketuk untuk mencoba lagi."),
    ("updates.picker_search", "Cari kontak"),
    ("updates.posting", "Memposting…"),
    ("updates.privacy_none_caption", "Kontak yang bisa dipilih akan muncul di sini."),
    ("updates.react", "Beri reaksi"),
    ("updates.reply_send", "Kirim balasan"),
    ("updates.selected_count", "{count} dipilih"),
    ("updates.send_status", "Kirim status"),
    ("updates.share_media", "Foto dan video"),
    ("updates.share_subtitle", "Bagikan foto, video, dan teks yang hilang setelah 24 jam."),
    ("updates.share_text", "Status teks"),
    ("updates.share_title", "Bagikan status"),
    ("updates.video", "Video"),
    ("updates.viewer_menu", "Opsi lainnya"),
    ("updates.voice", "Pesan suara"),
    ("video.audio_codec_type", "audio MPEG-4 (tipe {type})"),
    (
        "video.audio_codec_unsupported",
        "Video ini menggunakan audio {codec}, yang belum dapat diputar whatNext.",
    ),
    ("video.audio_decode_failed", "Trek audio video ini tidak dapat didekode."),
    ("video.audio_read_failed", "Trek audio video ini tidak dapat dibaca."),
    ("video.audio_too_long", "Trek audio video ini terlalu panjang untuk diputar."),
    (
        "video.codec_unsupported",
        "Video ini menggunakan codec {name}, yang belum dapat diputar whatNext.",
    ),
    ("video.decode_failed", "Video tersebut tidak dapat didekode."),
    ("video.decoder_start_failed", "Dekoder video tidak dapat dimulai di perangkat ini."),
    ("video.file_read_failed", "File video yang diunduh tersebut tidak dapat dibaca."),
    ("video.no_track", "Video tersebut tidak memiliki trek video untuk diputar."),
    ("video.not_playable", "File tersebut bukan video yang dapat diputar."),
    ("viewer.audio_format_unsupported", "Format output audio {format} tidak didukung."),
    ("viewer.audio_output_open_failed", "Tidak dapat membuka output audio: {error}"),
    ("viewer.audio_output_start_failed", "Tidak dapat memulai output audio: {error}"),
    ("viewer.audio_output_unavailable", "Output audio tidak tersedia: {error}"),
    ("viewer.download", "Unduh"),
    ("viewer.exit_fullscreen", "Keluar dari layar penuh"),
    ("viewer.fullscreen", "Layar penuh"),
    ("viewer.no_audio_output", "Perangkat output audio tidak ditemukan."),
    ("viewer.pause", "Jeda"),
    ("viewer.play", "Putar"),
    ("viewer.playback_start_failed", "Tidak dapat memulai pemutaran: {error}"),
    ("viewer.playback_stopped", "Pemutaran berhenti sebelum dimulai."),
    ("viewer.seek", "Geser"),
];

// ----------------------------------------------------------------
// Caller data
// ----------------------------------------------------------------

/// Where one status's media bytes stand. The viewer paints
/// each state honestly: loading block, failure line with
/// tap-to-retry, never a fabricated picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaFetch {
    /// Bytes are here; the image paints.
    #[default]
    Ready,
    /// Fetch in flight.
    Loading,
    /// Fetch failed; the stage tap retries.
    Failed,
}

/// One video status's playback as the stage paints it:
/// the caller owns the player (the shared video stage)
/// and snapshots its facts per frame. `None` on the kind
/// while no player stands: the poster and its play disc
/// paint, exactly the pre-fetch stage.
#[derive(Clone)]
pub struct VideoPlayback {
    /// The presented frame's pixels, once one presents;
    /// the poster paints until then.
    pub frame: Option<ImageSource>,
    /// The player is running.
    pub playing: bool,
    /// Presented position in seconds.
    pub position_secs: f64,
    /// The stream's duration in seconds.
    pub duration_secs: f64,
    /// Mute state, `None` with no sound track playing.
    pub muted: Option<bool>,
    /// The window is fullscreen, read by the shell from
    /// the platform so the transport glyph stays honest.
    pub fullscreen: bool,
    /// The failure line, in the viewer's words, when the
    /// stream cannot proceed.
    pub failed: Option<String>,
    /// The sound-track note, in the viewer's words, when
    /// a track exists but is not playing.
    pub audio_note: Option<String>,
    /// A GIF looping under animated autoplay in the
    /// conversation viewer: it wears no transport, only
    /// the GIF badge, the egui viewer rule. Always
    /// false on the status stage, where egui passes no
    /// GIF standing, and with autoplay off, where the
    /// GIF takes the transport like any video.
    pub gif_loop: bool,
}

/// What one status carries. Text paints on its own
/// background in its Aa font; photo and video paint the
/// caller's image (a video's poster, or its presented
/// frame while a player stands) with the caption band
/// over the stage foot; anything else reads as its typed
/// kind label.
#[derive(Clone)]
pub enum StatusKind {
    /// A text status: body, wire background, protocol font.
    Text {
        /// The post's text.
        body: String,
        /// Wire background ARGB; `None` rests on the accent,
        /// the egui viewer's fallback.
        background_argb: Option<u32>,
        /// Protocol font value (see [`COMPOSER_FONTS`]).
        font: u8,
    },
    /// A photo status.
    Photo {
        /// Decoded image, once fetched.
        image: Option<ImageSource>,
        /// Caption over the stage foot; empty paints none.
        caption: String,
        /// Where the bytes stand.
        fetch: MediaFetch,
    },
    /// A video status. The poster paints with a play disc
    /// until the caller's player stands; then its frame
    /// and transport paint the stage.
    Video {
        /// Poster frame, once fetched.
        poster: Option<ImageSource>,
        /// Caption over the stage foot; empty paints none.
        caption: String,
        /// Recorded length; the viewer plays this long.
        seconds: u32,
        /// Where the bytes stand.
        fetch: MediaFetch,
        /// Playback facts while the caller's player stands
        /// on this item.
        playback: Option<VideoPlayback>,
    },
    /// A voice status: the typed label, no fake player.
    Voice {
        /// Recorded length in seconds.
        seconds: u32,
    },
    /// A payload the viewer cannot present: its typed kind
    /// label, centered.
    Other {
        /// The kind label the backend recorded.
        label: String,
    },
}

impl StatusKind {
    /// The caption a media status carries, empty for the
    /// rest.
    #[must_use]
    pub fn caption(&self) -> &str {
        match self {
            Self::Photo { caption, .. } | Self::Video { caption, .. } => caption,
            _ => "",
        }
    }

    /// The image the stage and card cover paint, when the
    /// bytes are here.
    #[must_use]
    pub fn image(&self) -> Option<&ImageSource> {
        match self {
            Self::Photo { image, .. } => image.as_ref(),
            Self::Video { poster, .. } => poster.as_ref(),
            _ => None,
        }
    }

    /// Where the media bytes stand; text rests ready.
    #[must_use]
    pub const fn fetch(&self) -> MediaFetch {
        match self {
            Self::Photo { fetch, .. } | Self::Video { fetch, .. } => *fetch,
            _ => MediaFetch::Ready,
        }
    }

    /// Whether this is a video (play disc, own length).
    #[must_use]
    pub const fn is_video(&self) -> bool {
        matches!(self, Self::Video { .. })
    }

    /// Playback facts while a player stands on this item.
    #[must_use]
    pub fn playback(&self) -> Option<&VideoPlayback> {
        match self {
            Self::Video { playback, .. } => playback.as_ref(),
            _ => None,
        }
    }
}

/// One viewer of my own status, display-ready: the caller
/// resolves the name (session name, else the masked
/// identifier, never the raw number).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusViewer {
    /// Display name.
    pub name: String,
    /// When they viewed it, unix seconds.
    pub viewed_at: i64,
}

/// One status, mine or a contact's. The caller owns the
/// feed; this module groups, orders and paints it.
#[derive(Clone)]
pub struct StatusItem {
    /// Protocol message id, unique in the feed.
    pub id: String,
    /// Author identity (JID or account id); grouping and
    /// muting key on it.
    pub author_id: String,
    /// Author display name, caller-resolved.
    pub author_name: String,
    /// Author photo, once fetched.
    pub author_photo: Option<ImageSource>,
    /// What the status carries.
    pub kind: StatusKind,
    /// Posted at, unix seconds.
    pub posted_at: i64,
    /// I have viewed it (feed items; mine rest unviewed).
    pub viewed: bool,
    /// The author is muted: the row files under Hidden.
    pub muted: bool,
    /// Who viewed it (my own items), from read receipts.
    pub viewers: Vec<StatusViewer>,
    /// Reaction tallies on my own item, emoji and count.
    pub reactions: Vec<(String, u32)>,
    /// My standing reaction on a feed item, if any.
    pub my_reaction: Option<String>,
}

impl StatusItem {
    /// How long the viewer plays this item: a video's own
    /// recorded length, the fixed view length otherwise.
    #[must_use]
    pub fn view_seconds(&self) -> f64 {
        match &self.kind {
            StatusKind::Video { seconds, .. } if *seconds > 0 => f64::from(*seconds),
            _ => VIEW_SECONDS,
        }
    }

    /// Whether the item is still inside its 24-hour
    /// lifetime at `now_unix`. Exactly at the horizon it
    /// has left, the egui prune's rule.
    #[must_use]
    pub const fn is_live(&self, now_unix: i64) -> bool {
        self.posted_at > now_unix - LIFETIME_SECS
    }

    /// One-line preview: the text, the caption, or the
    /// typed kind label.
    #[must_use]
    pub fn preview(&self, locale: Locale) -> String {
        match &self.kind {
            StatusKind::Text { body, .. } if !body.trim().is_empty() => body.trim().to_owned(),
            StatusKind::Photo { caption, .. } if !caption.trim().is_empty() => {
                caption.trim().to_owned()
            }
            StatusKind::Video { caption, .. } if !caption.trim().is_empty() => {
                caption.trim().to_owned()
            }
            StatusKind::Photo { .. } => s("updates.photo", locale).to_owned(),
            StatusKind::Video { .. } => s("updates.video", locale).to_owned(),
            StatusKind::Voice { .. } => s("updates.voice", locale).to_owned(),
            StatusKind::Other { label } => label.clone(),
            StatusKind::Text { .. } => String::new(),
        }
    }
}

/// One contact the audience picker offers: DM partners plus
/// saved contacts, the Settings editor's set.
#[derive(Clone)]
pub struct StatusContact {
    /// Identity the audience list stores.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Photo, once fetched.
    pub photo: Option<ImageSource>,
}

/// Who can see my status: the four native audiences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AudienceMode {
    /// Every saved contact.
    #[default]
    Contacts,
    /// My contacts except the list.
    Except,
    /// Only the list.
    ShareWith,
    /// Close friends: the list, purple heart.
    CloseFriends,
}

impl AudienceMode {
    /// The four rows, native order.
    pub const ALL: [Self; 4] = [Self::Contacts, Self::Except, Self::ShareWith, Self::CloseFriends];

    /// The wire value the account record carries.
    #[must_use]
    pub const fn wire(self) -> &'static str {
        match self {
            Self::Contacts => "contacts",
            Self::Except => "except",
            Self::ShareWith => "share_with",
            Self::CloseFriends => "close_friends",
        }
    }

    /// Parses a wire value; unknown rests at contacts, the
    /// protocol default.
    #[must_use]
    pub fn from_wire(value: &str) -> Self {
        match value {
            "except" => Self::Except,
            "share_with" => Self::ShareWith,
            "close_friends" => Self::CloseFriends,
            _ => Self::Contacts,
        }
    }

    /// Whether this audience edits a contact list.
    #[must_use]
    pub const fn has_list(self) -> bool {
        !matches!(self, Self::Contacts)
    }

    /// Row label key.
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Contacts => "privacy.status_contacts",
            Self::Except => "privacy.status_except",
            Self::ShareWith => "privacy.status_share_with",
            Self::CloseFriends => "privacy.status_close_friends",
        }
    }

    /// Row glyph; share-with composes the person with a
    /// check badge, close friends is the heart.
    pub const fn icon(self) -> Icon {
        match self {
            Self::Contacts | Self::ShareWith => Icon::Person,
            Self::Except => Icon::PersonRemove,
            Self::CloseFriends => Icon::Heart,
        }
    }
}

/// The account's status-privacy record as the surfaces read
/// it: audience, its list, and the cross-post flags. The
/// caller owns the record; picks return as actions and the
/// caller writes through, so the next frame paints the
/// settled value.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AudienceRecord {
    /// Standing audience.
    pub mode: AudienceMode,
    /// The list audience's identities.
    pub list: Vec<String>,
    /// Also share to Facebook.
    pub share_facebook: bool,
    /// Also share to Instagram.
    pub share_instagram: bool,
}

impl AudienceRecord {
    /// The recipient list this audience computes from the
    /// account's status contacts: contacts takes everyone,
    /// except takes everyone minus the list, share-with and
    /// close friends take exactly the list in its own order
    /// with duplicates dropped.
    #[must_use]
    pub fn recipients(&self, contacts: &[String]) -> Vec<String> {
        recipients_for(self.mode, &self.list, contacts)
    }

    /// The audience pill and privacy row summary: the mode's
    /// own name, with the list size for a list audience.
    #[must_use]
    pub fn pill_label(&self, locale: Locale) -> String {
        let count = self.list.len();
        match self.mode {
            AudienceMode::Except | AudienceMode::ShareWith => {
                format!("{} ({count})", s(self.mode.label_key(), locale))
            }
            AudienceMode::CloseFriends => s(self.mode.label_key(), locale).to_owned(),
            AudienceMode::Contacts => s(self.mode.label_key(), locale).to_owned(),
        }
    }

    /// The summary the Settings row reads: excluded or
    /// shared counts, the contacts name otherwise.
    #[must_use]
    pub fn summary_label(&self, locale: Locale) -> String {
        let count = self.list.len().to_string();
        match self.mode {
            AudienceMode::Except => sf("privacy.status_excluded_count", locale, "count", &count),
            AudienceMode::ShareWith => sf("privacy.status_shared_count", locale, "count", &count),
            AudienceMode::CloseFriends => {
                sf("privacy.status_included_count", locale, "count", &count)
            }
            AudienceMode::Contacts => s("privacy.status_contacts", locale).to_owned(),
        }
    }
}

/// [`AudienceRecord::recipients`] as a free function, for
/// a draft audience not yet written to the record.
#[must_use]
pub fn recipients_for(mode: AudienceMode, list: &[String], contacts: &[String]) -> Vec<String> {
    match mode {
        AudienceMode::Except => contacts.iter().filter(|id| !list.contains(id)).cloned().collect(),
        AudienceMode::ShareWith | AudienceMode::CloseFriends => {
            let mut out: Vec<String> = Vec::new();
            for id in list {
                if !out.contains(id) {
                    out.push(id.clone());
                }
            }
            out
        }
        AudienceMode::Contacts => contacts.to_vec(),
    }
}

/// Where the feed load stands. A sync in flight paints
/// loading rows, never the empty text; a failure says so
/// with its retry.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FeedLoad {
    /// The feed below is the feed.
    #[default]
    Ready,
    /// History sync still arriving.
    Syncing,
    /// The load failed; the line is caller wording.
    Failed(String),
}

/// A file staged in the composer: name, size line and
/// decoded preview, caller-supplied after its pick.
#[derive(Clone)]
pub struct StagedMedia {
    /// File name for the chip.
    pub name: String,
    /// Human size line for the chip.
    pub size_label: String,
    /// Photo or video (play disc).
    pub video: bool,
    /// Preview image, once decoded.
    pub image: Option<ImageSource>,
}

/// One emoji the composer sheet offers, with the search
/// words that find it. The caller supplies the catalog
/// (recents first while the query rests empty, the egui
/// sheet's rule); this module filters and paints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmojiEntry {
    /// The glyph itself.
    pub glyph: String,
    /// Search words, lowercase.
    pub keywords: String,
}

// ----------------------------------------------------------------
// Feed grouping and labels
// ----------------------------------------------------------------

/// Which feed section one author row files under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedSection {
    /// Anything unviewed: Recent updates.
    Recent,
    /// Everything viewed: Viewed updates.
    Viewed,
    /// Muted author: behind the Hidden row.
    Muted,
}

/// One author's feed row, gathered for painting: the run's
/// viewed flags oldest first (the ring reads them), the
/// newest timestamp (the subtitle), and the index the
/// viewer opens at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedRow {
    /// Author identity.
    pub author_id: String,
    /// Author display name.
    pub name: String,
    /// One viewed flag per status, oldest first.
    pub segments: Vec<bool>,
    /// Newest status timestamp, unix seconds.
    pub latest: i64,
    /// Statuses in the run.
    pub count: usize,
    /// Still unviewed.
    pub unviewed: usize,
    /// Index into the run (oldest first) the viewer opens
    /// at: the first unviewed status, or the first.
    pub open_index: usize,
    /// The author is muted.
    pub muted: bool,
}

impl FeedRow {
    /// The section this row files under. Muted wins over
    /// unviewed: a muted author never surfaces as recent.
    #[must_use]
    pub const fn section(&self) -> FeedSection {
        if self.muted {
            FeedSection::Muted
        } else if self.unviewed > 0 {
            FeedSection::Recent
        } else {
            FeedSection::Viewed
        }
    }
}

/// The feed grouped for display: one row per author,
/// authors ordered by their newest status, newest first.
/// Expired items never group, so a status past its lifetime
/// cannot hold a row or the unviewed dot.
#[must_use]
pub fn feed_rows(feed: &[StatusItem], now_unix: i64) -> Vec<FeedRow> {
    let mut authors: Vec<FeedRow> = Vec::new();
    let mut runs: Vec<Vec<(i64, bool)>> = Vec::new();
    for item in feed.iter().filter(|item| item.is_live(now_unix)) {
        let idx = match authors.iter().position(|row| row.author_id == item.author_id) {
            Some(idx) => idx,
            None => {
                authors.push(FeedRow {
                    author_id: item.author_id.clone(),
                    name: item.author_name.clone(),
                    segments: Vec::new(),
                    latest: i64::MIN,
                    count: 0,
                    unviewed: 0,
                    open_index: 0,
                    muted: item.muted,
                });
                runs.push(Vec::new());
                authors.len() - 1
            }
        };
        runs[idx].push((item.posted_at, item.viewed));
        let row = &mut authors[idx];
        row.count += 1;
        if !item.viewed {
            row.unviewed += 1;
        }
        if item.posted_at >= row.latest {
            row.latest = item.posted_at;
            row.name = item.author_name.clone();
            row.muted = item.muted;
        }
    }
    for (row, run) in authors.iter_mut().zip(&mut runs) {
        // Stable sort: equal timestamps keep feed order.
        run.sort_by_key(|(posted_at, _)| *posted_at);
        row.open_index = run.iter().position(|(_, viewed)| !viewed).unwrap_or(0);
        row.segments = run.iter().map(|(_, viewed)| *viewed).collect();
    }
    authors.sort_by_key(|row| std::cmp::Reverse(row.latest));
    authors
}

/// Whether the Status tab carries its unviewed dot: any
/// live feed status not yet viewed whose author is not
/// muted.
#[must_use]
pub fn has_unviewed(feed: &[StatusItem], now_unix: i64) -> bool {
    feed.iter().any(|item| item.is_live(now_unix) && !item.viewed && !item.muted)
}

/// One author's run the viewer walks, oldest first. Mine
/// walks my own items; a feed run filters to the author.
/// Expired items leave the run.
#[must_use]
pub fn status_run<'a>(
    items: &'a [StatusItem],
    author_id: Option<&str>,
    now_unix: i64,
) -> Vec<&'a StatusItem> {
    let mut run: Vec<&StatusItem> = items
        .iter()
        .filter(|item| item.is_live(now_unix))
        .filter(|item| author_id.is_none_or(|author| item.author_id == author))
        .collect();
    run.sort_by_key(|item| item.posted_at);
    run
}

/// Clock time `HH:MM` for a unix timestamp at a zone offset
/// in minutes east of UTC.
#[must_use]
pub fn fmt_time(unix: i64, tz_offset_minutes: i32) -> String {
    let local = unix + i64::from(tz_offset_minutes) * 60;
    let day_secs = local.rem_euclid(86_400);
    format!("{:02}:{:02}", day_secs / 3600, (day_secs % 3600) / 60)
}

fn local_day(unix: i64, tz_offset_minutes: i32) -> i64 {
    (unix + i64::from(tz_offset_minutes) * 60).div_euclid(86_400)
}

/// A status's age in the form the reference client uses:
/// the local day's word with the clock time ("Today at
/// 14:31", "Yesterday at 23:42"), never a relative "N
/// minutes ago". A status never lives past 24 hours, so
/// only today and yesterday occur; anything older falls
/// back to the clock time alone.
#[must_use]
pub fn age_label(now_unix: i64, posted_at: i64, tz_offset_minutes: i32, locale: Locale) -> String {
    let time = fmt_time(posted_at, tz_offset_minutes);
    match local_day(posted_at, tz_offset_minutes) - local_day(now_unix, tz_offset_minutes) {
        0 => sf("updates.age_today", locale, "time", &time),
        -1 => sf("updates.age_yesterday", locale, "time", &time),
        _ => time,
    }
}

/// The My Status row's subtitle: the newest own post's
/// time, or the add prompt before anything is posted.
/// Never the post's content: the row carries no preview.
#[must_use]
pub fn my_status_subtitle(
    mine: &[StatusItem],
    now_unix: i64,
    tz_offset_minutes: i32,
    locale: Locale,
) -> String {
    match mine.iter().filter(|item| item.is_live(now_unix)).max_by_key(|item| item.posted_at) {
        Some(item) => age_label(now_unix, item.posted_at, tz_offset_minutes, locale),
        None => s("updates.add_prompt", locale).to_owned(),
    }
}

/// The status ring's segment angles: one arc per status in
/// the run, in run order, starting at the top and sweeping
/// clockwise, with a small gap between segments so a run of
/// several reads as several arcs, not one circle. Returns
/// (start_deg, sweep_deg) per segment; a lone status reads
/// as one near-full arc with its gap at the top, the native
/// ring's shape. Pins the geometry for the canvas port
/// (module note).
#[must_use]
pub fn ring_segments(count: usize) -> Vec<(f32, f32)> {
    if count == 0 {
        return Vec::new();
    }
    let gap = if count == 1 { 8.0 } else { 6.0 };
    let sweep = 360.0 / count as f32 - gap;
    (0..count).map(|i| (-90.0 + gap / 2.0 + i as f32 * 360.0 / count as f32, sweep)).collect()
}

/// The shown item's progress as a fraction of its playback
/// length, clamped to the segment.
#[must_use]
pub fn item_progress(elapsed_secs: f64, seconds: f64) -> f32 {
    if seconds <= 0.0 || !elapsed_secs.is_finite() {
        return if seconds <= 0.0 { 1.0 } else { 0.0 };
    }
    (elapsed_secs / seconds).clamp(0.0, 1.0) as f32
}

/// One progress segment's fill: played segments read full,
/// the shown segment fills with the timer's elapsed share,
/// later segments stay on the track.
#[must_use]
pub fn segment_fill(segment: usize, index: usize, shown_frac: f32) -> f32 {
    if segment < index {
        1.0
    } else if segment == index {
        if shown_frac.is_finite() {
            shown_frac.clamp(0.0, 1.0)
        } else {
            0.0
        }
    } else {
        0.0
    }
}

/// Where a viewer step lands: the clamped next index, and
/// whether stepping back from the first item restarts it
/// instead (the native viewer's tap-back on the first
/// status replays it from the top of its segment).
#[must_use]
pub fn viewer_step_target(index: usize, len: usize, step: i32) -> (usize, bool) {
    if len == 0 {
        return (0, false);
    }
    if step < 0 && index == 0 {
        return (0, true);
    }
    let next = (index as i64 + i64::from(step)).clamp(0, len as i64 - 1) as usize;
    (next, false)
}

/// Reaction tallies as the viewers sheet reads them:
/// "emoji count" pairs joined wide, empty while none.
#[must_use]
pub fn reactions_summary(reactions: &[(String, u32)]) -> String {
    reactions
        .iter()
        .filter(|(_, count)| *count > 0)
        .map(|(emoji, count)| format!("{emoji} {count}"))
        .collect::<Vec<_>>()
        .join("   ")
}

// ----------------------------------------------------------------
// Actions
// ----------------------------------------------------------------

/// A text field asking for focus and editing. Editing is
/// the caller's field; the surfaces paint the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    /// The text stage's centred field.
    ComposerText,
    /// The media stage's caption pill.
    ComposerCaption,
    /// The viewer's reply pill.
    Reply,
    /// The audience picker's search pill.
    PickerSearch,
    /// The emoji sheet's search pill.
    EmojiSearch,
}

/// What a post tap carries to the caller: the settled
/// draft at tap time, so the caller posts exactly what the
/// stage showed. The audience is the standing record; the
/// caller computes recipients from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PostPayload {
    /// A text status.
    Text {
        /// Trimmed body.
        body: String,
        /// Wire background ARGB.
        background_argb: u32,
        /// Protocol font value.
        font: u8,
    },
    /// A staged photo or video status. The caller holds
    /// the file behind the staged name.
    Media {
        /// Staged file name.
        name: String,
        /// Whether it is a video.
        video: bool,
        /// Caption, trimmed; empty posts none.
        caption: String,
    },
}

/// One tap on a status surface. [`StatusState::apply`]
/// settles the local half; a `false` return hands the
/// action to the caller for the backend half.
#[derive(Debug, Clone, PartialEq)]
pub enum StatusAction {
    /// Header outline plus: open or close the create menu.
    ToggleCreateMenu,
    /// Header kebab: open or close its menu.
    ToggleKebab,
    /// Create menu or share circle: Photos & videos. The
    /// caller runs its file pick, then stages through
    /// [`StatusState::open_media_composer`] or reports the
    /// refusal through [`StatusState::open_composer_error`].
    CreateMedia,
    /// Create menu or share circle: Text. Opens the text
    /// composer here.
    CreateText,
    /// Kebab: Status privacy page.
    OpenPrivacy,
    /// Privacy page back arrow.
    BackToFeed,
    /// My Status add badge zone: always the composer.
    MyStatusBadge,
    /// My Status row body: my run in the viewer when I have
    /// one, the composer when I have none.
    MyStatusRow {
        /// Whether any of my statuses stands.
        has_mine: bool,
    },
    /// A feed row or portrait card: the author's run at its
    /// open index. The caller marks the shown item viewed
    /// and starts its fetch.
    OpenAuthor {
        /// Author identity.
        author_id: String,
        /// First unviewed index in the run.
        open_index: usize,
    },
    /// A feed row's context menu (long press / right
    /// click): the mute toggle row.
    AuthorContext {
        /// Author identity.
        author_id: String,
    },
    /// Mute or unmute one author's status updates. The
    /// caller writes it; the feed repaints from its data.
    ToggleMuteAuthor {
        /// Author identity.
        author_id: String,
    },
    /// Hidden row Show/Hide.
    ToggleMutedSection,
    /// Failed feed retry.
    RetryFeed,
    /// An audience radio row. The caller writes the record
    /// at once, like the native page.
    SelectAudience {
        /// Picked audience.
        mode: AudienceMode,
    },
    /// An audience row's Edit subline: the contact picker
    /// for that audience, seeded with the standing list.
    EditAudience {
        /// Audience being edited.
        mode: AudienceMode,
        /// Standing list, the draft seed.
        list: Vec<String>,
    },
    /// A cross-post switch. The caller writes the flag.
    ToggleCrossPost {
        /// Facebook when true, Instagram when false.
        facebook: bool,
        /// The value to write.
        on: bool,
    },
    /// A picker checkbox row, or a selected chip's remove.
    PickerToggle {
        /// Contact identity.
        id: String,
    },
    /// Picker confirm: write this audience list. The draft
    /// travels with the action so the caller writes exactly
    /// what the picker showed.
    PickerConfirm {
        /// Audience being written.
        mode: AudienceMode,
        /// The confirmed list.
        list: Vec<String>,
    },
    /// Picker back: discard the draft.
    PickerBack,
    /// Viewer close control.
    CloseViewer,
    /// Viewer arrow keys: step the run.
    ViewerStep {
        /// Direction: -1 back, 1 forward.
        step: i32,
        /// Run length, for the end clamp.
        run_len: usize,
    },
    /// Viewer stage tap zone: left third steps back, the
    /// rest steps forward.
    ViewerStageTap {
        /// Whether the tap landed in the back zone.
        back: bool,
        /// Run length, for the end clamp.
        run_len: usize,
    },
    /// Press-and-hold on the stage: pauses while it lasts.
    ViewerHold(bool),
    /// Video transport play or pause. The caller owns
    /// the player.
    VideoTogglePlay,
    /// Video transport seek to this position in seconds.
    VideoSeek(f64),
    /// Video transport mute or unmute.
    VideoToggleMute,
    /// Video transport fullscreen; the shell owns the
    /// window change.
    VideoToggleFullscreen,
    /// Viewer header kebab.
    ToggleViewerMenu,
    /// Viewer menu: delete my shown status. Lands the
    /// confirm here; nothing deletes yet.
    AskDelete {
        /// Shown item id.
        id: String,
    },
    /// Viewer menu: forward the shown status. The caller
    /// opens its forward picker over the item; the menu
    /// closes here and the viewer keeps standing behind
    /// the picker.
    Forward {
        /// Shown item id.
        id: String,
    },
    /// Viewer menu: download the shown photo or video
    /// status. The caller dispatches the save; its
    /// answer lands as the caller's notice.
    Download {
        /// Shown item id.
        id: String,
    },
    /// Delete confirm's destructive button. The caller
    /// revokes; settle through
    /// [`StatusState::note_delete_settled`].
    ConfirmDelete {
        /// Item id to delete.
        id: String,
    },
    /// Delete confirm's cancel.
    CancelDelete,
    /// My run's viewers row, or the sheet's close.
    ToggleViewers,
    /// A field asks for focus and editing.
    FocusField(Field),
    /// A search pill's clear control.
    ClearSearch(Field),
    /// Reply send. The caller sends it as a quoted reply
    /// to the shown status, then settles through
    /// [`StatusState::note_reply_sent`] or
    /// [`StatusState::note_reply_failed`].
    SendReply {
        /// Shown item id.
        id: String,
        /// Author identity.
        author_id: String,
        /// Trimmed reply text.
        text: String,
    },
    /// The heart reaction: file it, or take it back while
    /// it stands. The caller sends it on the reaction path.
    ReactHeart {
        /// Shown item id.
        id: String,
        /// Author identity.
        author_id: String,
        /// Whether the heart already stands.
        active: bool,
    },
    /// A failed photo's stage tap: fetch it again.
    RetryMedia {
        /// Shown item id.
        id: String,
    },
    /// Composer close control. Discards the stage, like
    /// the egui composer.
    CloseComposer,
    /// Palette tool: next background colour.
    CycleBackground,
    /// Aa tool: next font.
    CycleFont,
    /// Emoji tool: open or close the emoji sheet.
    ToggleEmojiSheet,
    /// An emoji sheet pick: appends to the draft (the
    /// caller field owns caret insertion when it can).
    PickEmoji(String),
    /// An emoji sheet category tab.
    EmojiTab(usize),
    /// Staged-file chip remove: back to the text stage.
    RemoveStaged,
    /// Audience pill: the Status privacy sheet.
    OpenAudienceSheet,
    /// Close the top sheet (X, backdrop, Escape layer).
    CloseSheet,
    /// Send FAB. The caller posts the payload, then
    /// settles through [`StatusState::note_posted`] or
    /// [`StatusState::note_post_failed`].
    PostStatus(PostPayload),
    /// Escape: peel one layer (picker, sheet, emoji,
    /// composer; viewers sheet, menu, viewer).
    Escape,
}

/// Callback into the caller entity, one action per tap. A
/// plain function pointer, like `calls::CallsHandler`.
pub type StatusHandler<T> = fn(&mut T, StatusAction, &mut Context<T>);

// ----------------------------------------------------------------
// State
// ----------------------------------------------------------------

/// Which panel page stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    /// The feed.
    #[default]
    Feed,
    /// Status privacy, drilled in from the kebab.
    Privacy,
}

/// Where the contact picker was opened from, so confirm
/// and back return to the right surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerOrigin {
    /// The panel's Status privacy page.
    Panel,
    /// The composer's Status privacy sheet.
    Composer,
}

/// The audience contact picker, edited as a draft and
/// written only on confirm, so backing out discards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerState {
    /// Audience being edited.
    pub mode: AudienceMode,
    /// Draft selection, in pick order.
    pub draft: Vec<String>,
    /// Search text, caller-written.
    pub query: String,
    /// Surface to return to.
    pub origin: PickerOrigin,
}

impl PickerState {
    /// Whether one contact stands in the draft.
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        self.draft.iter().any(|picked| picked == id)
    }

    fn toggle(&mut self, id: &str) {
        if self.contains(id) {
            self.draft.retain(|picked| picked != id);
        } else {
            self.draft.push(id.to_owned());
        }
    }
}

/// The viewer overlay's state: whose run, which item, how
/// far its timer has played, and every pause reason.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ViewerState {
    /// My own run, or a feed author's.
    pub mine: bool,
    /// Feed author identity; `None` on my run.
    pub author_id: Option<String>,
    /// Shown index into the run, oldest first.
    pub index: usize,
    /// Seconds the shown item has played, pauses excluded.
    pub elapsed_secs: f64,
    /// Press-and-hold on the stage.
    pub held: bool,
    /// Header kebab menu stands.
    pub menu_open: bool,
    /// Reply draft, caller-written.
    pub reply: String,
    /// The reply field holds focus: a pause reason.
    pub reply_focused: bool,
    /// Viewers sheet stands (my run): a pause reason.
    pub show_viewers: bool,
    /// A delete is in flight.
    pub deleting: bool,
    /// A reply send is in flight.
    pub sending_reply: bool,
    /// Inline error line, caller wording.
    pub error: Option<String>,
    /// Item id the caller last marked viewed / fetched, so
    /// stepping re-dispatches exactly once per item.
    pub shown_id: Option<String>,
}

impl ViewerState {
    /// Whether the timer stands frozen: hold, menu,
    /// viewers sheet or reply focus.
    #[must_use]
    pub const fn paused(&self) -> bool {
        self.held || self.menu_open || self.show_viewers || self.reply_focused
    }

    fn step_to(&mut self, index: usize) {
        self.index = index;
        self.elapsed_secs = 0.0;
        self.error = None;
        self.show_viewers = false;
        self.menu_open = false;
        self.shown_id = None;
    }

    fn restart(&mut self) {
        self.elapsed_secs = 0.0;
        self.error = None;
    }
}

/// What one viewer clock tick settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewerTick {
    /// Still playing (or paused); repaint the segment.
    Playing,
    /// The item played out; this index now shows. The
    /// caller marks it viewed and starts its fetch.
    Advanced(usize),
    /// The run played out; the viewer closed.
    Closed,
}

/// The composer overlay's state: the stage (text or staged
/// media), its draft, tools and sheets.
#[derive(Clone, Default)]
pub struct ComposerState {
    /// Staged photo or video; `None` is the text stage.
    pub staged: Option<StagedMedia>,
    /// Text draft, or the media caption. Caller-written.
    pub draft: String,
    /// Palette index into [`COMPOSER_BG_ARGB`].
    pub background: usize,
    /// Aa index into [`COMPOSER_FONTS`].
    pub font: usize,
    /// Emoji sheet stands.
    pub emoji_open: bool,
    /// Emoji search text, caller-written.
    pub emoji_query: String,
    /// Emoji category tab.
    pub emoji_tab: usize,
    /// Status privacy sheet stands.
    pub privacy_open: bool,
    /// A post is in flight: the stage rests disabled.
    pub posting: bool,
    /// Inline error pill, caller or catalog wording.
    pub error: Option<String>,
}

impl ComposerState {
    /// Whether the send FAB stands ready: staged media, or
    /// a non-empty text draft. Never while posting.
    #[must_use]
    pub fn ready(&self) -> bool {
        !self.posting && (self.staged.is_some() || !self.draft.trim().is_empty())
    }
}

/// Status state the caller entity owns: panel page and
/// menus, the muted section, the picker, and the two
/// overlays. Feed, contacts and the audience record stay
/// with the caller and arrive per frame in [`StatusProps`].
#[derive(Clone, Default)]
pub struct StatusState {
    /// Panel page.
    pub page: Page,
    /// Header create menu stands.
    pub create_menu_open: bool,
    /// Header kebab menu stands.
    pub kebab_open: bool,
    /// Feed author whose context menu stands.
    pub context_author: Option<String>,
    /// Hidden section expanded (Show pressed).
    pub muted_expanded: bool,
    /// Audience contact picker, while it stands.
    pub picker: Option<PickerState>,
    /// Viewer overlay, while it stands.
    pub viewer: Option<ViewerState>,
    /// Composer overlay, while it stands.
    pub composer: Option<ComposerState>,
    /// Item id awaiting delete confirmation.
    pub delete_confirm: Option<String>,
    /// Feed scroll state kept across frames for the
    /// variable height list past the virtualization line.
    pub feed_scroll: crate::r#virtual::VariableScroll,
}

impl StatusState {
    /// Fresh state: feed page, everything closed.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether an overlay stands over the shell.
    #[must_use]
    pub const fn overlay_open(&self) -> bool {
        self.viewer.is_some() || self.composer.is_some()
    }

    /// Opens the text composer (create menu, badge, share
    /// circle). A standing composer keeps its draft.
    pub fn open_text_composer(&mut self) {
        if self.composer.is_none() {
            self.composer = Some(ComposerState::default());
        }
        self.create_menu_open = false;
        self.kebab_open = false;
    }

    /// Opens the composer on a staged file, the media
    /// pick's landing. While a post is in flight the stage
    /// does not swap under it; returns whether it staged.
    pub fn open_media_composer(&mut self, staged: StagedMedia) -> bool {
        if self.composer.as_ref().is_some_and(|composer| composer.posting) {
            return false;
        }
        let mut composer = self.composer.take().unwrap_or_default();
        composer.staged = Some(staged);
        composer.error = None;
        self.composer = Some(composer);
        self.create_menu_open = false;
        true
    }

    /// Opens the composer carrying a refusal (wrong kind,
    /// unreadable file): the composer is where the refusal
    /// renders, so it never stays silent.
    pub fn open_composer_error(&mut self, error: String) {
        let mut composer = self.composer.take().unwrap_or_default();
        composer.error = Some(error);
        self.composer = Some(composer);
        self.create_menu_open = false;
    }

    /// The post landed: the composer closes and its draft
    /// goes with it.
    pub fn note_posted(&mut self) {
        self.composer = None;
        self.picker = None;
    }

    /// The post failed: the stage re-enables with the error
    /// pill standing, draft intact for a retry.
    pub fn note_post_failed(&mut self, error: String) {
        if let Some(composer) = &mut self.composer {
            composer.posting = false;
            composer.error = Some(error);
        }
    }

    /// The delete settled. Success closes the confirm and
    /// steps the viewer off the gone item (the caller
    /// shrinks the run; `run_len` is its new length, zero
    /// closes the viewer). Failure keeps the viewer with
    /// the error line.
    pub fn note_delete_settled(&mut self, run_len: usize, error: Option<String>) {
        self.delete_confirm = None;
        if let Some(viewer) = &mut self.viewer {
            viewer.deleting = false;
            match error {
                Some(error) => viewer.error = Some(error),
                None if run_len == 0 => self.viewer = None,
                None => {
                    let index = viewer.index.min(run_len - 1);
                    viewer.step_to(index);
                }
            }
        }
    }

    /// The reply landed: the pill clears.
    pub fn note_reply_sent(&mut self) {
        if let Some(viewer) = &mut self.viewer {
            viewer.sending_reply = false;
            viewer.reply.clear();
            viewer.error = None;
        }
    }

    /// The reply failed: the draft stands for a retry.
    pub fn note_reply_failed(&mut self, error: String) {
        if let Some(viewer) = &mut self.viewer {
            viewer.sending_reply = false;
            viewer.error = Some(error);
        }
    }

    /// Records the item the caller marked viewed and
    /// fetched, the once-guard against re-dispatch.
    pub fn note_shown(&mut self, id: &str) {
        if let Some(viewer) = &mut self.viewer {
            viewer.shown_id = Some(id.to_owned());
        }
    }

    /// Caller text-field write-back: composer draft or
    /// caption. Typing clears the stage error.
    pub fn set_draft(&mut self, draft: String) {
        if let Some(composer) = &mut self.composer {
            composer.draft = draft;
            composer.error = None;
        }
    }

    /// Caller text-field write-back: reply draft.
    pub fn set_reply(&mut self, reply: String) {
        if let Some(viewer) = &mut self.viewer {
            viewer.reply = reply;
        }
    }

    /// Caller focus report: reply focus pauses the timer.
    pub fn set_reply_focused(&mut self, focused: bool) {
        if let Some(viewer) = &mut self.viewer {
            viewer.reply_focused = focused;
        }
    }

    /// Caller text-field write-back: picker search.
    pub fn set_picker_query(&mut self, query: String) {
        if let Some(picker) = &mut self.picker {
            picker.query = query;
        }
    }

    /// Caller text-field write-back: emoji search.
    pub fn set_emoji_query(&mut self, query: String) {
        if let Some(composer) = &mut self.composer {
            composer.emoji_query = query;
        }
    }

    /// Advances the viewer clock by `dt_secs` of real time.
    /// Pauses freeze the reading, so a pause never eats the
    /// item's time. `run_len` and `item_seconds` describe
    /// the shown run; the caller drives this on the
    /// progress cadence and repaints the segment.
    pub fn tick_viewer(&mut self, dt_secs: f64, run_len: usize, item_seconds: f64) -> ViewerTick {
        let Some(viewer) = &mut self.viewer else {
            return ViewerTick::Closed;
        };
        if run_len == 0 {
            self.viewer = None;
            return ViewerTick::Closed;
        }
        if viewer.paused() || self.delete_confirm.is_some() {
            return ViewerTick::Playing;
        }
        if dt_secs.is_finite() && dt_secs > 0.0 {
            viewer.elapsed_secs += dt_secs;
        }
        if viewer.elapsed_secs < item_seconds.max(0.0) {
            return ViewerTick::Playing;
        }
        if viewer.index + 1 < run_len {
            let next = viewer.index + 1;
            viewer.step_to(next);
            ViewerTick::Advanced(next)
        } else {
            self.viewer = None;
            ViewerTick::Closed
        }
    }

    fn open_viewer(&mut self, mine: bool, author_id: Option<String>, index: usize) {
        self.viewer = Some(ViewerState { mine, author_id, index, ..ViewerState::default() });
        self.create_menu_open = false;
        self.kebab_open = false;
        self.context_author = None;
    }

    fn close_composer(&mut self) {
        self.composer = None;
        if self.picker.as_ref().is_some_and(|picker| picker.origin == PickerOrigin::Composer) {
            self.picker = None;
        }
    }

    /// Escape peels one layer at a time, topmost first:
    /// picker, privacy sheet, emoji sheet, composer; then
    /// delete confirm, viewers sheet, viewer menu, viewer.
    /// Returns whether a layer consumed it.
    pub fn escape(&mut self) -> bool {
        if self.picker.is_some() {
            self.picker = None;
            return true;
        }
        if let Some(composer) = &mut self.composer {
            if composer.privacy_open {
                composer.privacy_open = false;
                return true;
            }
            if composer.emoji_open {
                composer.emoji_open = false;
                return true;
            }
            if !composer.posting {
                self.close_composer();
                return true;
            }
            return true;
        }
        if self.delete_confirm.is_some() {
            self.delete_confirm = None;
            return true;
        }
        if let Some(viewer) = &mut self.viewer {
            if viewer.show_viewers {
                viewer.show_viewers = false;
                return true;
            }
            if viewer.menu_open {
                viewer.menu_open = false;
                return true;
            }
            self.viewer = None;
            return true;
        }
        if self.create_menu_open || self.kebab_open || self.context_author.is_some() {
            self.create_menu_open = false;
            self.kebab_open = false;
            self.context_author = None;
            return true;
        }
        false
    }

    /// Settles one action's local half. `true` means this
    /// module handled it (including a guard eating a
    /// double tap); `false` hands it to the caller for the
    /// backend half. `locale` words the one error this
    /// module lands itself (empty text post).
    pub fn apply(&mut self, action: &StatusAction, locale: Locale) -> bool {
        match action {
            StatusAction::ToggleCreateMenu => {
                self.create_menu_open = !self.create_menu_open;
                self.kebab_open = false;
                true
            }
            StatusAction::ToggleKebab => {
                self.kebab_open = !self.kebab_open;
                self.create_menu_open = false;
                true
            }
            StatusAction::CreateText => {
                self.open_text_composer();
                true
            }
            StatusAction::CreateMedia => {
                self.create_menu_open = false;
                // The pick is the caller's; a post in flight
                // eats the tap so no file swaps under it.
                self.composer.as_ref().is_some_and(|composer| composer.posting)
            }
            StatusAction::OpenPrivacy => {
                self.page = Page::Privacy;
                self.kebab_open = false;
                true
            }
            StatusAction::BackToFeed => {
                self.page = Page::Feed;
                self.picker = None;
                true
            }
            StatusAction::MyStatusBadge => {
                self.open_text_composer();
                true
            }
            StatusAction::MyStatusRow { has_mine } => {
                if *has_mine {
                    self.open_viewer(true, None, 0);
                    false
                } else {
                    self.open_text_composer();
                    true
                }
            }
            StatusAction::OpenAuthor { author_id, open_index } => {
                self.open_viewer(false, Some(author_id.clone()), *open_index);
                false
            }
            StatusAction::AuthorContext { author_id } => {
                self.context_author = if self.context_author.as_deref() == Some(author_id) {
                    None
                } else {
                    Some(author_id.clone())
                };
                true
            }
            StatusAction::ToggleMuteAuthor { .. } => {
                self.context_author = None;
                if let Some(viewer) = &mut self.viewer {
                    viewer.menu_open = false;
                }
                false
            }
            StatusAction::ToggleMutedSection => {
                self.muted_expanded = !self.muted_expanded;
                true
            }
            StatusAction::RetryFeed => false,
            StatusAction::SelectAudience { .. } => false,
            StatusAction::EditAudience { mode, list } => {
                let origin = if self.composer.as_ref().is_some_and(|c| c.privacy_open) {
                    PickerOrigin::Composer
                } else {
                    PickerOrigin::Panel
                };
                self.picker = Some(PickerState {
                    mode: *mode,
                    draft: list.clone(),
                    query: String::new(),
                    origin,
                });
                true
            }
            StatusAction::ToggleCrossPost { .. } => false,
            StatusAction::PickerToggle { id } => {
                if let Some(picker) = &mut self.picker {
                    picker.toggle(id);
                }
                true
            }
            StatusAction::PickerConfirm { .. } => {
                self.picker = None;
                false
            }
            StatusAction::PickerBack => {
                self.picker = None;
                true
            }
            StatusAction::CloseViewer => {
                self.viewer = None;
                self.delete_confirm = None;
                true
            }
            StatusAction::ViewerStep { step, run_len } => self.viewer_step(*step, *run_len),
            StatusAction::ViewerStageTap { back, run_len } => {
                if self.viewer.as_ref().is_some_and(|viewer| viewer.show_viewers) {
                    return true;
                }
                self.viewer_step(if *back { -1 } else { 1 }, *run_len)
            }
            StatusAction::ViewerHold(held) => {
                if let Some(viewer) = &mut self.viewer {
                    viewer.held = *held;
                }
                true
            }
            StatusAction::VideoTogglePlay
            | StatusAction::VideoSeek(_)
            | StatusAction::VideoToggleMute
            | StatusAction::VideoToggleFullscreen => false,
            StatusAction::ToggleViewerMenu => {
                if let Some(viewer) = &mut self.viewer {
                    viewer.menu_open = !viewer.menu_open;
                }
                true
            }
            StatusAction::AskDelete { id } => {
                if let Some(viewer) = &mut self.viewer {
                    viewer.menu_open = false;
                }
                self.delete_confirm = Some(id.clone());
                true
            }
            StatusAction::Forward { .. } | StatusAction::Download { .. } => {
                if let Some(viewer) = &mut self.viewer {
                    viewer.menu_open = false;
                }
                false
            }
            StatusAction::ConfirmDelete { .. } => {
                let Some(viewer) = &mut self.viewer else {
                    return true;
                };
                if viewer.deleting {
                    return true;
                }
                viewer.deleting = true;
                self.delete_confirm = None;
                false
            }
            StatusAction::CancelDelete => {
                self.delete_confirm = None;
                true
            }
            StatusAction::ToggleViewers => {
                if let Some(viewer) = &mut self.viewer {
                    if viewer.mine {
                        viewer.show_viewers = !viewer.show_viewers;
                    }
                }
                true
            }
            StatusAction::FocusField(_) => false,
            StatusAction::ClearSearch(field) => {
                match field {
                    Field::PickerSearch => self.set_picker_query(String::new()),
                    Field::EmojiSearch => self.set_emoji_query(String::new()),
                    _ => {}
                }
                true
            }
            StatusAction::SendReply { text, .. } => {
                let Some(viewer) = &mut self.viewer else {
                    return true;
                };
                if viewer.mine || viewer.sending_reply || text.trim().is_empty() {
                    return true;
                }
                viewer.sending_reply = true;
                viewer.error = None;
                false
            }
            StatusAction::ReactHeart { .. } => {
                // No heart on my own run, the egui guard:
                // the tap is eaten here so the caller never
                // files a reaction to my own status.
                self.viewer.as_ref().is_none_or(|viewer| viewer.mine)
            }
            StatusAction::RetryMedia { .. } => {
                if let Some(viewer) = &mut self.viewer {
                    viewer.shown_id = None;
                    viewer.error = None;
                }
                false
            }
            StatusAction::CloseComposer => {
                if self.composer.as_ref().is_some_and(|composer| composer.posting) {
                    return true;
                }
                self.close_composer();
                true
            }
            // The stage rests while a post is in flight,
            // the egui composer's disabled stage: tools,
            // the staged chip and the audience pill eat
            // their taps instead of mutating under the post.
            // Sheets already open stay usable there, so
            // PickEmoji and the picker keep answering.
            StatusAction::CycleBackground => {
                if let Some(composer) = &mut self.composer {
                    if !composer.posting {
                        composer.background = (composer.background + 1) % COMPOSER_BG_ARGB.len();
                    }
                }
                true
            }
            StatusAction::CycleFont => {
                if let Some(composer) = &mut self.composer {
                    if !composer.posting {
                        composer.font = (composer.font + 1) % COMPOSER_FONTS.len();
                    }
                }
                true
            }
            StatusAction::ToggleEmojiSheet => {
                if let Some(composer) = &mut self.composer {
                    if composer.posting {
                        return true;
                    }
                    composer.emoji_open = !composer.emoji_open;
                    if composer.emoji_open {
                        composer.privacy_open = false;
                    }
                }
                true
            }
            StatusAction::PickEmoji(glyph) => {
                if let Some(composer) = &mut self.composer {
                    composer.draft.push_str(glyph);
                    composer.error = None;
                }
                true
            }
            StatusAction::EmojiTab(tab) => {
                if let Some(composer) = &mut self.composer {
                    composer.emoji_tab = *tab;
                }
                true
            }
            StatusAction::RemoveStaged => {
                if let Some(composer) = &mut self.composer {
                    if !composer.posting {
                        composer.staged = None;
                    }
                }
                true
            }
            StatusAction::OpenAudienceSheet => {
                if let Some(composer) = &mut self.composer {
                    if !composer.posting {
                        composer.privacy_open = true;
                        composer.emoji_open = false;
                    }
                }
                true
            }
            StatusAction::CloseSheet => {
                if self.picker.is_some() {
                    self.picker = None;
                } else if let Some(composer) = &mut self.composer {
                    composer.privacy_open = false;
                    composer.emoji_open = false;
                }
                true
            }
            StatusAction::PostStatus(payload) => {
                let Some(composer) = &mut self.composer else {
                    return true;
                };
                if composer.posting {
                    return true;
                }
                if matches!(payload, PostPayload::Text { body, .. } if body.trim().is_empty()) {
                    composer.error = Some(s("updates.empty_error", locale).to_owned());
                    return true;
                }
                composer.posting = true;
                composer.error = None;
                false
            }
            StatusAction::Escape => self.escape(),
        }
    }

    fn viewer_step(&mut self, step: i32, run_len: usize) -> bool {
        // Stepping settles here; the caller learns the new
        // shown item from the state and marks it viewed.
        // Forward on the last item rests there, the native
        // clamp; the timer closes the run at its end.
        let Some(viewer) = &mut self.viewer else {
            return true;
        };
        if run_len == 0 {
            return true;
        }
        let (next, restart) = viewer_step_target(viewer.index, run_len, step);
        if restart {
            viewer.restart();
        } else if next != viewer.index {
            viewer.step_to(next);
        }
        true
    }
}

// ----------------------------------------------------------------
// Props
// ----------------------------------------------------------------

/// Everything one frame of the status surfaces paints.
/// Caller data only; nothing here is invented.
pub struct StatusProps<'a> {
    /// Tokens for the active scheme.
    pub theme: Theme,
    /// Interface locale.
    pub locale: Locale,
    /// Caller-owned status state.
    pub state: &'a StatusState,
    /// My own statuses, any order; expired ones never paint.
    pub mine: &'a [StatusItem],
    /// Contacts' statuses, any order.
    pub feed: &'a [StatusItem],
    /// Audience picker choices.
    pub contacts: &'a [StatusContact],
    /// The standing status-privacy record.
    pub audience: &'a AudienceRecord,
    /// My display name (My Status card, viewer header).
    pub my_name: &'a str,
    /// My photo, once fetched.
    pub my_photo: Option<&'a ImageSource>,
    /// Where the feed load stands.
    pub load: &'a FeedLoad,
    /// Emoji sheet catalog, recents first.
    pub emoji: &'a [EmojiEntry],
    /// Emoji category tab labels, in tab order.
    pub emoji_tabs: &'a [String],
    /// Caller's clock, unix seconds, for ages and expiry.
    pub now_unix: i64,
    /// Caller's zone offset in minutes east of UTC.
    pub tz_offset_minutes: i32,
    /// Content width overlays size off, padding excluded.
    pub width: f32,
    /// Content height overlays size off.
    pub height: f32,
}

impl<'a> StatusProps<'a> {
    /// My live statuses, oldest first: my run.
    #[must_use]
    pub fn my_run(&self) -> Vec<&'a StatusItem> {
        status_run(self.mine, None, self.now_unix)
    }

    /// The viewer's run, oldest first, from the standing
    /// viewer state. Empty while no viewer stands.
    #[must_use]
    pub fn viewer_run(&self) -> Vec<&'a StatusItem> {
        match &self.state.viewer {
            Some(viewer) if viewer.mine => self.my_run(),
            Some(viewer) => status_run(self.feed, viewer.author_id.as_deref(), self.now_unix),
            None => Vec::new(),
        }
    }

    /// The shown viewer item, index clamped into the run.
    #[must_use]
    pub fn shown_item(&self) -> Option<&'a StatusItem> {
        let viewer = self.state.viewer.as_ref()?;
        let run = self.viewer_run();
        run.get(viewer.index.min(run.len().saturating_sub(1))).copied()
    }
}

// ----------------------------------------------------------------
// Render helpers
// ----------------------------------------------------------------

/// A round icon control: 40pt hit target, hover wash, one
/// action, an a11y button node naming the action.
#[allow(clippy::too_many_arguments)]
fn icon_button<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    icon: Icon,
    label: String,
    color: Color,
    selected: bool,
    action: StatusAction,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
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
        .child(icons::element(icon, icons::SIZE_MENU, color, selected))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }));
    node.apply(button)
}

/// A stage icon control: white glyph on the dark stage,
/// soft white hover wash, 44pt hit disc.
#[allow(clippy::too_many_arguments)]
fn stage_button<T: 'static>(
    id: impl Into<gpui::ElementId>,
    icon: Icon,
    label: String,
    color: Color,
    selected: bool,
    action: StatusAction,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let node = a11y::button(label);
    let button = div()
        .id(id)
        .size(px(44.0))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.bg(TOOL_HOVER_WASH.gpui()))
        .child(icons::element(icon, icons::SIZE_CONTROL, color, selected))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }));
    node.apply(button)
}

/// Avatar through the shared facade: the caller's photo
/// when fetched, else the native default form. Never a
/// fake photo, and the mark is decorative to assistive
/// tech (the row names the person).
fn avatar(theme: Theme, name: &str, photo: Option<&ImageSource>, size: f32) -> AnyElement {
    crate::avatar::element(theme, name, crate::avatar::AvatarKind::Person, photo, size)
}

fn avatar_kind(
    theme: Theme,
    name: &str,
    kind: crate::avatar::AvatarKind,
    photo: Option<&ImageSource>,
    size: f32,
) -> AnyElement {
    crate::avatar::element(theme, name, kind, photo, size)
}

/// The status ring around an avatar: accent while anything
/// in the run is unviewed, faint once viewed or muted, my
/// own run always accent. One bordered disc until the
/// canvas arc port lands (module note); `segments` carries
/// the run's viewed flags for that port and the a11y label.
fn ringed_avatar(
    theme: Theme,
    name: &str,
    photo: Option<&ImageSource>,
    size: f32,
    segments: &[bool],
    muted: bool,
) -> Div {
    ringed_avatar_kind(theme, name, crate::avatar::AvatarKind::Person, photo, size, segments, muted)
}

fn ringed_avatar_kind(
    theme: Theme,
    name: &str,
    kind: crate::avatar::AvatarKind,
    photo: Option<&ImageSource>,
    size: f32,
    segments: &[bool],
    muted: bool,
) -> Div {
    let unviewed = segments.iter().any(|viewed| !viewed);
    let ring = if muted || !unviewed { theme.colors.text_faint } else { theme.colors.accent };
    let outer = size + 6.0;
    div()
        .size(px(outer))
        .flex_none()
        .rounded_full()
        .border_2()
        .border_color(ring.gpui())
        .flex()
        .items_center()
        .justify_center()
        .child(avatar_kind(theme, name, kind, photo, size))
}

/// The add badge riding the My Status avatar's lower right:
/// near-white disc, dark plus, ringed in the panel color
/// so it reads as sitting on the avatar.
fn add_badge(theme: Theme) -> Div {
    div()
        .absolute()
        .right(px(-2.0))
        .bottom(px(-2.0))
        .size(px(20.0))
        .rounded_full()
        .bg(theme.colors.bg_panel.gpui())
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(px(17.0))
                .rounded_full()
                .bg(ADD_BADGE_DISC.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element(Icon::Plus, icons::SIZE_BADGE, ADD_BADGE_GLYPH, false)),
        )
}

/// One section label: the reference panel's small uppercase
/// section language ("RECENT UPDATES", "VIEWED UPDATES"),
/// not a sentence-case header.
fn section_label(theme: Theme, text: String) -> Div {
    div()
        .px(px(theme.spacing.s4))
        .pt(px(theme.spacing.s4))
        .pb(px(theme.spacing.s2))
        .text_size(px(theme.type_scale.caption))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.colors.text_secondary.gpui())
        .child(text.to_uppercase())
}

/// The feed's honest empty state: status glyph, title,
/// caption. No invented contacts, ever.
fn empty_state(theme: Theme, locale: Locale) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s2))
        .px(px(theme.spacing.s6))
        .py(px(theme.spacing.s6))
        .child(icons::element(Icon::Status, icons::SIZE_DISPLAY, theme.colors.text_faint, false))
        .child(
            div()
                .text_size(px(theme.type_scale.body))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_primary.gpui())
                .child(s("updates.empty", locale).to_owned()),
        )
        .child(
            div()
                .flex()
                .justify_center()
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .text_color(theme.colors.text_secondary.gpui())
                .child(s("updates.empty_caption", locale).to_owned()),
        )
}

/// Loading rows while history sync arrives: quiet bars on
/// the tile rung, never the empty text. No skeleton shimmer
/// (WA native has none); the bars rest still.
fn loading_rows(theme: Theme) -> Div {
    let rows: Vec<AnyElement> = (0..4)
        .map(|_| {
            div()
                .h(px(ROW_H))
                .px(px(theme.spacing.s4))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(
                    div()
                        .size(px(AVATAR))
                        .flex_none()
                        .rounded_full()
                        .bg(theme.colors.bg_tile.gpui()),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(theme.spacing.s2))
                        .child(
                            div()
                                .w(px(140.0))
                                .h(px(12.0))
                                .rounded(px(theme.radius.tiny))
                                .bg(theme.colors.bg_tile.gpui()),
                        )
                        .child(
                            div()
                                .w(px(90.0))
                                .h(px(12.0))
                                .rounded(px(theme.radius.tiny))
                                .bg(theme.colors.bg_tile.gpui()),
                        ),
                )
                .into_any_element()
        })
        .collect();
    div().w_full().flex().flex_col().children(rows)
}

/// A floating menu surface: popup rung, panel radius,
/// overlay shadow, menu rows inside. The caller anchors it
/// (absolute in the panel's relative root) and owns
/// dismissal through the same toggle that opened it.
fn menu_surface<T: 'static>(
    theme: Theme,
    locale: Locale,
    id: &'static str,
    rows: Vec<AnyElement>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let _ = (cx, on_action);
    a11y::menu(s("updates.menu", locale).to_owned()).apply(
        div()
            .id(id)
            .w(px(220.0))
            .py(px(theme.layout.menu_pad_y))
            .rounded(px(theme.radius.panel))
            .bg(theme.colors.popup.gpui())
            .shadow_lg()
            .flex()
            .flex_col()
            .children(rows),
    )
}

/// One menu row: optional glyph, label, danger ink when
/// destructive.
#[allow(clippy::too_many_arguments)]
fn menu_row<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    icon: Option<Icon>,
    label: String,
    danger: bool,
    action: StatusAction,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let ink = if danger { colors.danger } else { colors.text_primary };
    let node = a11y::menu_item(label.clone(), false);
    // The stock menu row (ui-kit `menu_item_icon`, the
    // primitives menu anatomy): 32 pt, medium caption
    // label at the 38 pt inset, the glyph secondary in its
    // gutter. The 41 pt row is the context menu's, and
    // these dropdowns are not context menus.
    let mut row = div()
        .id(id)
        .h(px(32.0))
        .pr(px(theme.spacing.s4))
        .flex()
        .items_center()
        .rounded(px(theme.radius.micro))
        .cursor_pointer()
        .hover(|style| style.bg(colors.menu_hover().gpui()))
        .text_size(px(theme.type_scale.caption))
        .font_weight(FontWeight::MEDIUM)
        .text_color(ink.gpui());
    if let Some(icon) = icon {
        let glyph_ink = if danger { colors.danger } else { colors.text_secondary };
        row =
            row.child(div().w(px(38.0)).flex_none().flex().justify_center().child(icons::element(
                icon,
                icons::SIZE_MENU,
                glyph_ink,
                false,
            )));
    } else {
        row = row.child(div().w(px(38.0)).flex_none());
    }
    let row = row.child(div().flex_1().overflow_hidden().truncate().child(label));
    let row = row.on_click(cx.listener(move |this, _event, _window, cx| {
        on_action(this, action.clone(), cx);
    }));
    node.apply(row)
}

/// The create menu both doors open: the panel header's
/// outline plus and the portrait Add status card, the
/// egui shell's shared menu anchored to either. Photos
/// and videos hands the pick to the caller; Text opens
/// the composer here.
fn create_menu<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    menu_surface(
        theme,
        props.locale,
        "status-create-menu",
        vec![
            menu_row(
                theme,
                "status-create-media",
                None,
                s("updates.menu_photos_videos", props.locale).to_owned(),
                false,
                StatusAction::CreateMedia,
                cx,
                on_action,
            )
            .into_any_element(),
            menu_row(
                theme,
                "status-create-text",
                None,
                s("updates.menu_text", props.locale).to_owned(),
                false,
                StatusAction::CreateText,
                cx,
                on_action,
            )
            .into_any_element(),
        ],
        cx,
        on_action,
    )
}

/// A search pill: glyph, query or placeholder, clear
/// control while a query stands. Editing is the caller's
/// text field; the pill asks for focus.
#[allow(clippy::too_many_arguments)]
fn search_pill<T: 'static>(
    theme: Theme,
    locale: Locale,
    id: &'static str,
    query: &str,
    placeholder_key: &'static str,
    field: Field,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let placeholder = s(placeholder_key, locale).to_owned();
    let node = a11y::search_input(placeholder.clone(), query.to_owned(), placeholder.clone());
    let empty = query.is_empty();
    // The one search pill (ui-kit `search_pill`): glyph
    // centred 26 pt in, the 15 pt text at 48 pt, the clear
    // disc inside the 40 pt height at the hit floor.
    let mut pill = div()
        .id(id)
        .h(px(theme.layout.search_pill))
        .mx(px(theme.spacing.s4))
        .px(px(theme.spacing.s4))
        .rounded_full()
        .bg(colors.bg_search.gpui())
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .child(icons::element(Icon::Search, icons::SIZE_MENU, colors.text_faint, false))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.dialog_body))
                .text_color(if empty {
                    colors.text_secondary.gpui()
                } else {
                    colors.text_primary.gpui()
                })
                .child(if empty { placeholder } else { query.to_owned() }),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, StatusAction::FocusField(field), cx);
        }));
    if !empty {
        let clear_node = a11y::button(s("search.clear", locale).to_owned());
        pill = pill.child(
            clear_node
                .apply(
                    div()
                        .id("status-search-clear")
                        .size(px(theme.layout.hit_target_min))
                        .flex_none()
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.bg_panel_alt.gpui()))
                        .child(icons::element(
                            Icon::X,
                            icons::SIZE_ROW,
                            colors.text_secondary,
                            false,
                        )),
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, StatusAction::ClearSearch(field), cx);
                })),
        );
    }
    node.apply(pill)
}

// ----------------------------------------------------------------
// Panel
// ----------------------------------------------------------------

/// Render the Status panel: header, My Status row, then
/// the feed grouped Recent / Viewed / Hidden, or the
/// privacy page and its picker drilled in. The caller
/// places the 440pt panel; this module never positions it.
pub fn render<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let mut root = div()
        .w(px(WIDTH))
        .h_full()
        .relative()
        .flex()
        .flex_col()
        .bg(theme.colors.bg_panel.gpui())
        .text_color(theme.colors.text_primary.gpui());
    if props.state.picker.as_ref().is_some_and(|picker| picker.origin == PickerOrigin::Panel) {
        root = root.child(picker_page(props, cx, on_action));
        return root;
    }
    if props.state.page == Page::Privacy {
        root = root.child(privacy_page(props, cx, on_action));
        return root;
    }
    root = root.child(panel_header(props, cx, on_action));
    // Past the virtualization line the feed owns its
    // scroller (the variable height row window) and My
    // Status stands pinned above it; below it the standing
    // whole body scroll, chrome moving with the rows,
    // stays exact.
    let rows = feed_rows(props.feed, props.now_unix);
    if crate::r#virtual::virtualizes(rows.len()) {
        root = root
            .child(my_status_row(props, cx, on_action))
            .child(feed_list(props, rows, cx, on_action));
    } else {
        let mut body = div()
            .id("status-feed-scroll")
            .flex_1()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .pb(px(theme.spacing.s4));
        body = body.child(my_status_row(props, cx, on_action));
        body = body.child(feed_body(props, &rows, cx, on_action));
        root = root.child(body);
    }
    if props.state.create_menu_open {
        root = root.child(
            div()
                .absolute()
                .top(px(56.0))
                .right(px(theme.spacing.s4))
                .child(create_menu(props, cx, on_action)),
        );
    }
    if props.state.kebab_open {
        root = root.child(div().absolute().top(px(56.0)).right(px(theme.spacing.s4)).child(
            menu_surface(
                theme,
                props.locale,
                "status-kebab-menu",
                vec![menu_row(
                        theme,
                        "status-kebab-privacy",
                        Some(Icon::Lock),
                        s("updates.status_privacy", props.locale).to_owned(),
                        false,
                        StatusAction::OpenPrivacy,
                        cx,
                        on_action,
                    )
                    .into_any_element()],
                cx,
                on_action,
            ),
        ));
    }
    if let Some(author_id) = &props.state.context_author {
        let muted = props
            .feed
            .iter()
            .find(|item| &item.author_id == author_id)
            .is_some_and(|item| item.muted);
        let label =
            s(if muted { "updates.unmute" } else { "updates.mute" }, props.locale).to_owned();
        root = root.child(div().absolute().top(px(120.0)).right(px(theme.spacing.s4)).child(
            menu_surface(
                theme,
                props.locale,
                "status-author-menu",
                vec![menu_row(
                        theme,
                        "status-author-mute",
                        Some(if muted { Icon::Bell } else { Icon::BellOff }),
                        label,
                        false,
                        StatusAction::ToggleMuteAuthor { author_id: author_id.clone() },
                        cx,
                        on_action,
                    )
                    .into_any_element()],
                cx,
                on_action,
            ),
        ));
    }
    root
}

/// The Updates header: the destination title, the outline
/// plus create menu, and the kebab carrying Status
/// privacy.
fn panel_header<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    div()
        .h(px(theme.layout.header))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s1))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.heading))
                .font_weight(FontWeight::SEMIBOLD)
                .child(s("updates.title", props.locale).to_owned()),
        )
        .child(icon_button(
            theme,
            "status-header-kebab",
            Icon::MoreVert,
            s("conversation.more_options", props.locale).to_owned(),
            colors.text_primary,
            false,
            StatusAction::ToggleKebab,
            cx,
            on_action,
        ))
        .child(
            div()
                .id("status-header-plus")
                .size(px(40.0))
                .flex_none()
                .rounded_full()
                .border_1()
                .border_color(colors.text_secondary.gpui())
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_search.gpui()))
                .child(icons::element(Icon::Plus, icons::SIZE_MENU, colors.text_primary, false))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, StatusAction::ToggleCreateMenu, cx);
                })),
        )
}

/// The My Status row: my avatar with the add badge, the
/// title, and the state subtitle. The badge zone opens the
/// composer; the rest of the row opens my statuses in the
/// viewer when I have any, and the composer when I have
/// none (the reference client's split). No trailing
/// control: Status privacy lives in the header kebab.
fn my_status_row<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let run = props.my_run();
    let has_mine = !run.is_empty();
    let subtitle =
        my_status_subtitle(props.mine, props.now_unix, props.tz_offset_minutes, props.locale);
    let label = format!("{}, {}", s("updates.my_status", props.locale), subtitle);
    let node = a11y::button(label);
    let segments: Vec<bool> = vec![false; run.len()];
    let badge = div()
        .id("status-my-badge")
        .relative()
        .flex_none()
        .cursor_pointer()
        .child(if has_mine {
            ringed_avatar_kind(
                theme,
                props.my_name,
                crate::avatar::AvatarKind::Own,
                props.my_photo,
                AVATAR,
                &segments,
                false,
            )
            .into_any_element()
        } else {
            avatar_kind(
                theme,
                props.my_name,
                crate::avatar::AvatarKind::Own,
                props.my_photo,
                AVATAR + 6.0,
            )
        })
        .child(add_badge(theme))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, StatusAction::MyStatusBadge, cx);
        }));
    let row = div()
        .id("status-my-row")
        .h(px(ROW_H))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(badge)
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
                        .text_size(px(17.0))
                        .font_weight(FontWeight::MEDIUM)
                        .child(s("updates.my_status", props.locale).to_owned()),
                )
                .child(
                    div()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body2))
                        .text_color(colors.text_secondary.gpui())
                        .child(subtitle),
                ),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, StatusAction::MyStatusRow { has_mine }, cx);
        }));
    node.apply(row)
}

/// The feed under My Status: Recent, Viewed, Hidden, or
/// the load states. Rows carry no content preview and no
/// count: name and newest time alone, like native.
fn feed_body<T: 'static>(
    props: &StatusProps<'_>,
    rows: &[FeedRow],
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let mut body = div().flex().flex_col();
    if rows.is_empty() {
        return match props.load {
            FeedLoad::Syncing => body.child(loading_rows(theme)),
            FeedLoad::Failed(error) => body.child(failed_state(props, error, cx, on_action)),
            FeedLoad::Ready => body.child(empty_state(theme, props.locale)),
        };
    }
    let weak = cx.entity().downgrade();
    for item in feed_items(props, rows) {
        body = body.child(feed_item(props, &item, rows.len(), &weak, on_action));
    }
    body
}

/// One flattened feed item: a section label, an author
/// row carrying its resolved photo and a11y position, or
/// the Hidden disclosure row. The standing paint and the
/// virtual window walk the same sequence, so section
/// order, positions and totals cannot drift between them.
enum FeedItem {
    Section(String),
    Row { row: FeedRow, photo: Option<ImageSource>, position: usize },
    Hidden,
}

fn feed_items(props: &StatusProps<'_>, rows: &[FeedRow]) -> Vec<FeedItem> {
    // Author photos resolved once: the standing row paint
    // scanned the whole feed per row, quadratic at scale.
    let mut photos: std::collections::HashMap<&str, (i64, Option<&ImageSource>)> =
        std::collections::HashMap::new();
    for item in props.feed {
        let slot = photos.entry(item.author_id.as_str()).or_insert((i64::MIN, None));
        if item.posted_at >= slot.0 {
            *slot = (item.posted_at, item.author_photo.as_ref());
        }
    }
    let mut items = Vec::new();
    let mut position = 0usize;
    let push_row = |items: &mut Vec<FeedItem>, row: &FeedRow, position: &mut usize| {
        *position += 1;
        items.push(FeedItem::Row {
            row: row.clone(),
            photo: photos.get(row.author_id.as_str()).and_then(|(_, photo)| (*photo).cloned()),
            position: *position,
        });
    };
    for (section, key) in
        [(FeedSection::Recent, "updates.recent"), (FeedSection::Viewed, "updates.viewed")]
    {
        let section_rows: Vec<&FeedRow> =
            rows.iter().filter(|row| row.section() == section).collect();
        if section_rows.is_empty() {
            continue;
        }
        items.push(FeedItem::Section(s(key, props.locale).to_owned()));
        for row in section_rows {
            push_row(&mut items, row, &mut position);
        }
    }
    let muted_rows: Vec<&FeedRow> =
        rows.iter().filter(|row| row.section() == FeedSection::Muted).collect();
    if !muted_rows.is_empty() {
        items.push(FeedItem::Hidden);
        if props.state.muted_expanded {
            for row in muted_rows {
                push_row(&mut items, row, &mut position);
            }
        }
    }
    items
}

fn feed_item<T: 'static>(
    props: &StatusProps<'_>,
    item: &FeedItem,
    total: usize,
    weak: &gpui::WeakEntity<T>,
    on_action: StatusHandler<T>,
) -> gpui::AnyElement {
    match item {
        FeedItem::Section(label) => section_label(props.theme, label.clone()).into_any_element(),
        FeedItem::Row { row, photo, position } => {
            feed_row(props, row, photo.as_ref(), *position, total, weak, on_action)
                .into_any_element()
        }
        FeedItem::Hidden => hidden_row(props, weak, on_action).into_any_element(),
    }
}

/// The feed past the virtualization line: section labels,
/// author rows and the Hidden row flattened into the
/// variable height list, only the visible window plus
/// overdraw building per frame. Row paint, ids and a11y
/// positions are the standing rows'.
fn feed_list<T: 'static>(
    props: &StatusProps<'_>,
    rows: Vec<FeedRow>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let total = rows.len();
    let items: std::rc::Rc<[FeedItem]> = feed_items(props, &rows).into();
    // One feed identity, so reopening the panel keeps
    // its scroll; the revision remeasures a same-length
    // section swap (Recent to Viewed, Hidden toggled).
    let revision = (
        props.state.muted_expanded,
        rows.iter()
            .map(|row| (row.author_id.as_str(), row.muted, row.unviewed > 0))
            .collect::<Vec<_>>(),
    );
    props.state.feed_scroll.sync_keyed(items.len(), "status-feed", revision);
    // The list closure owns its inputs: theme, locale and
    // clock copy, the muted flag the Hidden row reads, and
    // the weak entity taps dispatch through.
    let theme = props.theme;
    let locale = props.locale;
    let now_unix = props.now_unix;
    let tz_offset_minutes = props.tz_offset_minutes;
    let muted_expanded = props.state.muted_expanded;
    let weak = cx.entity().downgrade();
    div().flex_1().min_h(px(0.0)).child(
        gpui::list(props.state.feed_scroll.state(), move |index, _window, _app| {
            match &items[index] {
                FeedItem::Section(label) => section_label(theme, label.clone()).into_any_element(),
                FeedItem::Row { row, photo, position } => feed_row_parts(
                    theme,
                    locale,
                    now_unix,
                    tz_offset_minutes,
                    row,
                    photo.as_ref(),
                    *position,
                    total,
                    &weak,
                    on_action,
                )
                .into_any_element(),
                FeedItem::Hidden => {
                    hidden_row_parts(theme, locale, muted_expanded, &weak, on_action)
                        .into_any_element()
                }
            }
        })
        .size_full(),
    )
}

/// The failed feed: the caller's error line and its retry,
/// never the empty text.
fn failed_state<T: 'static>(
    props: &StatusProps<'_>,
    error: &str,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s3))
        .px(px(theme.spacing.s6))
        .py(px(theme.spacing.s6))
        .child(icons::element(Icon::Info, icons::SIZE_DISPLAY, colors.danger, false))
        .child(
            div()
                .flex()
                .justify_center()
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .text_color(colors.text_secondary.gpui())
                .child(error.to_owned()),
        )
        .child(
            div()
                .id("status-feed-retry")
                .min_h(px(40.0))
                .px(px(theme.spacing.s5))
                .rounded_full()
                .border_1()
                .border_color(colors.accent.gpui())
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(theme.type_scale.body2))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.accent.gpui())
                .child(s("notice.retry", props.locale).to_owned())
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, StatusAction::RetryFeed, cx);
                })),
        )
}

/// One author's feed row: ringed avatar, name, newest
/// time. The shell binds right-click / long-press to
/// [`StatusAction::AuthorContext`] for the mute menu, the
/// native context menu's door.
fn feed_row<T: 'static>(
    props: &StatusProps<'_>,
    row: &FeedRow,
    photo: Option<&ImageSource>,
    position: usize,
    total: usize,
    weak: &gpui::WeakEntity<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    feed_row_parts(
        props.theme,
        props.locale,
        props.now_unix,
        props.tz_offset_minutes,
        row,
        photo,
        position,
        total,
        weak,
        on_action,
    )
}

#[allow(clippy::too_many_arguments)]
fn feed_row_parts<T: 'static>(
    theme: Theme,
    locale: Locale,
    now_unix: i64,
    tz_offset_minutes: i32,
    row: &FeedRow,
    photo: Option<&ImageSource>,
    position: usize,
    total: usize,
    weak: &gpui::WeakEntity<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let subtitle = age_label(now_unix, row.latest, tz_offset_minutes, locale);
    let label = if row.unviewed > 0 {
        format!("{}, {}, {} unviewed", row.name, subtitle, row.unviewed)
    } else {
        format!("{}, {}", row.name, subtitle)
    };
    let node = a11y::list_item(label, row.unviewed > 0, position, total);
    let author_id = row.author_id.clone();
    let open_index = row.open_index;
    let element = div()
        .id(("status-feed-row", position))
        .h(px(ROW_H))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(ringed_avatar(theme, &row.name, photo, AVATAR, &row.segments, row.muted))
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
                        .text_size(px(17.0))
                        .font_weight(FontWeight::MEDIUM)
                        .child(row.name.clone()),
                )
                .child(
                    div()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body2))
                        .text_color(colors.text_secondary.gpui())
                        .child(subtitle),
                ),
        )
        .on_click(crate::r#virtual::dispatch(
            weak,
            on_action,
            StatusAction::OpenAuthor { author_id, open_index },
            false,
        ));
    node.apply(element)
}

/// The Hidden row: plain row label beside the green Show
/// action (Hide while expanded). Only the Recent and
/// Viewed labels are uppercase; Hidden reads sentence
/// case, measured on the native frame.
fn hidden_row<T: 'static>(
    props: &StatusProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: StatusHandler<T>,
) -> Div {
    hidden_row_parts(props.theme, props.locale, props.state.muted_expanded, weak, on_action)
}

fn hidden_row_parts<T: 'static>(
    theme: Theme,
    locale: Locale,
    expanded: bool,
    weak: &gpui::WeakEntity<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let colors = theme.colors;
    let action_label =
        s(if expanded { "updates.hide" } else { "updates.show" }, locale).to_uppercase();
    let node = a11y::disclosure_button(s("updates.hidden", locale).to_owned(), expanded);
    let toggle = div()
        .id("status-hidden-toggle")
        .min_h(px(40.0))
        .px(px(theme.spacing.s3))
        .flex()
        .items_center()
        .cursor_pointer()
        .text_size(px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors.accent.gpui())
        .child(action_label)
        .on_click(crate::r#virtual::dispatch(
            weak,
            on_action,
            StatusAction::ToggleMutedSection,
            false,
        ));
    div()
        .px(px(theme.spacing.s4))
        .pt(px(theme.spacing.s4))
        .flex()
        .items_center()
        .child(
            div()
                .flex_1()
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(s("updates.hidden", locale).to_owned()),
        )
        .child(node.apply(toggle))
}

// ----------------------------------------------------------------
// Status privacy
// ----------------------------------------------------------------

/// The Status privacy page, drilled into the panel from
/// the header kebab: caption, the four radio audiences
/// with Edit sublines, cross-post switches, footnote.
/// Picking writes the record at once through the caller.
fn privacy_page<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    div()
        .flex_1()
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(theme.layout.header))
                .px(px(theme.spacing.s2))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s1))
                .child(icon_button(
                    theme,
                    "status-privacy-back",
                    Icon::ChevronLeft,
                    s("common.back", props.locale).to_owned(),
                    colors.text_primary,
                    false,
                    StatusAction::BackToFeed,
                    cx,
                    on_action,
                ))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.heading))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(s("updates.status_privacy", props.locale).to_owned()),
                ),
        )
        .child(
            div()
                .id("status-privacy-scroll")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .pb(px(theme.spacing.s4))
                .child(
                    div()
                        .px(px(theme.spacing.s4))
                        .pb(px(theme.spacing.s2))
                        .text_size(px(theme.type_scale.body2))
                        .line_height(px(theme.type_scale.leading_body2))
                        .text_color(colors.text_secondary.gpui())
                        .child(s("privacy.status_privacy_caption", props.locale).to_owned()),
                )
                .children(audience_rows(props, cx, on_action))
                .child(
                    div()
                        .px(px(theme.spacing.s4))
                        .pt(px(theme.spacing.s4))
                        .pb(px(theme.spacing.s2))
                        .text_size(px(theme.type_scale.body2))
                        .text_color(colors.text_secondary.gpui())
                        .child(s("privacy.status_cross_post_caption", props.locale).to_owned()),
                )
                .child(cross_post_row(props, true, cx, on_action))
                .child(cross_post_row(props, false, cx, on_action))
                .child(
                    div()
                        .px(px(theme.spacing.s4))
                        .pt(px(theme.spacing.s3))
                        .text_size(px(theme.type_scale.body2))
                        .line_height(px(theme.type_scale.leading_body2))
                        .text_color(colors.text_secondary.gpui())
                        .child(s("privacy.status_privacy_footnote", props.locale).to_owned()),
                ),
        )
}

/// The four audience rows, shared by the panel page and
/// the composer sheet so both read identical.
fn audience_rows<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Vec<AnyElement> {
    AudienceMode::ALL
        .into_iter()
        .enumerate()
        .map(|(index, mode)| {
            audience_row(props, mode, index + 1, AudienceMode::ALL.len(), cx, on_action)
                .into_any_element()
        })
        .collect()
}

/// One audience row, the native anatomy: 64pt row, 40pt
/// disc with a 20pt glyph, label, radio at the right. A
/// list audience carries its size subline with an Edit
/// action and chevron; the subline is its own hit area and
/// opens the picker, selected or not. The share-with disc
/// composes the person glyph with a small check badge.
fn audience_row<T: 'static>(
    props: &StatusProps<'_>,
    mode: AudienceMode,
    position: usize,
    total: usize,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let selected = props.audience.mode == mode;
    let label = s(mode.label_key(), props.locale).to_owned();
    let node = a11y::radio(label.clone(), selected, position, total);
    let glyph =
        if mode == AudienceMode::CloseFriends { CLOSE_FRIENDS_PURPLE } else { colors.text_primary };
    let mut disc = div()
        .relative()
        .size(px(40.0))
        .flex_none()
        .rounded_full()
        .bg(colors.bg_search.gpui())
        .flex()
        .items_center()
        .justify_center()
        .child(icons::element(mode.icon(), icons::SIZE_MENU, glyph, selected));
    if mode == AudienceMode::ShareWith {
        disc = disc.child(
            div()
                .absolute()
                .right(px(-1.0))
                .bottom(px(-1.0))
                .size(px(14.0))
                .rounded_full()
                .bg(colors.text_primary.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element(Icon::Check, 11.0, colors.bg_search, false)),
        );
    }
    let subline: Option<String> = match mode {
        AudienceMode::Contacts => None,
        AudienceMode::Except => Some(sf(
            "privacy.status_excluded_short",
            props.locale,
            "count",
            &props.audience.list.len().to_string(),
        )),
        AudienceMode::ShareWith => Some(props.audience.summary_label(props.locale)),
        AudienceMode::CloseFriends => {
            Some(s("privacy.status_close_friends_include", props.locale).to_owned())
        }
    };
    let mut text = div().flex_1().flex().flex_col().gap(px(theme.spacing.half)).child(
        div()
            .overflow_hidden()
            .truncate()
            .text_size(px(theme.type_scale.body))
            .child(label.clone()),
    );
    if let Some(subline) = subline {
        let edit_label = format!("{}: {}", s("common.edit", props.locale), label);
        let edit_node = a11y::button(edit_label);
        let list = props.audience.list.clone();
        let edit = div()
            .id(("status-audience-edit", position))
            .min_h(px(24.0))
            .flex()
            .items_center()
            .gap(px(theme.spacing.half))
            .cursor_pointer()
            .text_size(px(13.0))
            .text_color(colors.accent.gpui())
            .child(format!("{subline} · {}", s("common.edit", props.locale)))
            .child(icons::element(Icon::ChevronRight, icons::SIZE_BADGE, colors.accent, false))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, StatusAction::EditAudience { mode, list: list.clone() }, cx);
            }));
        text = text.child(edit_node.apply(edit));
    }
    let radio = div()
        .size(px(theme.layout.radio))
        .flex_none()
        .rounded_full()
        .border_2()
        .border_color(if selected { colors.accent.gpui() } else { colors.text_faint.gpui() })
        .flex()
        .items_center()
        .justify_center()
        .when(selected, |radio| {
            radio.child(
                div().size(px(theme.layout.radio_dot)).rounded_full().bg(colors.accent.gpui()),
            )
        });
    let row = div()
        .id(("status-audience-row", position))
        .h(px(AUDIENCE_ROW_H))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(disc)
        .child(text)
        .child(radio)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, StatusAction::SelectAudience { mode }, cx);
        }));
    node.apply(row)
}

/// One cross-post switch row: label and switch on the
/// shared right edge. The whole row toggles.
fn cross_post_row<T: 'static>(
    props: &StatusProps<'_>,
    facebook: bool,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let on = if facebook { props.audience.share_facebook } else { props.audience.share_instagram };
    let label = s(
        if facebook { "privacy.status_share_facebook" } else { "privacy.status_share_instagram" },
        props.locale,
    )
    .to_owned();
    let node = a11y::switch(label.clone(), on);
    let row = div()
        .id(if facebook { "status-cross-facebook" } else { "status-cross-instagram" })
        .h(px(52.0))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body))
                .child(label),
        )
        .child(switch(theme, on))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, StatusAction::ToggleCrossPost { facebook, on: !on }, cx);
        }));
    node.apply(row)
}

/// The native switch: 44x26 track, thumb riding the side
/// the state names.
fn switch(theme: Theme, on: bool) -> Div {
    let colors = theme.colors;
    div()
        .w(px(theme.layout.switch_w))
        .h(px(theme.layout.switch_h))
        .flex_none()
        .rounded_full()
        .bg(if on { colors.accent } else { theme.switch_off_track() }.gpui())
        .flex()
        .items_center()
        .px(px(3.0))
        .when(on, |track| track.justify_end())
        .child(
            div().size(px(theme.layout.switch_thumb)).rounded_full().bg(if on {
                colors.on_accent
            } else {
                theme.switch_off_thumb()
            }
            .gpui()),
        )
}

/// The panel contact picker page: title, search, selected
/// chips, checkbox rows, footer count and confirm. Back
/// discards the draft; confirm writes through the caller.
fn picker_page<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let Some(picker) = &props.state.picker else {
        return div();
    };
    let title = s(picker.mode.label_key(), props.locale).to_owned();
    div()
        .flex_1()
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(theme.layout.header))
                .px(px(theme.spacing.s2))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s1))
                .child(icon_button(
                    theme,
                    "status-picker-back",
                    Icon::ChevronLeft,
                    s("common.back", props.locale).to_owned(),
                    colors.text_primary,
                    false,
                    StatusAction::PickerBack,
                    cx,
                    on_action,
                ))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.heading))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(icon_button(
                    theme,
                    "status-picker-done",
                    Icon::Check,
                    s("common.done", props.locale).to_owned(),
                    colors.accent,
                    false,
                    StatusAction::PickerConfirm { mode: picker.mode, list: picker.draft.clone() },
                    cx,
                    on_action,
                )),
        )
        .child(search_pill(
            theme,
            props.locale,
            "status-picker-search",
            &picker.query,
            "updates.picker_search",
            Field::PickerSearch,
            cx,
            on_action,
        ))
        .child(picker_chips(props, cx, on_action))
        .child(
            div()
                .id("status-picker-scroll")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .py(px(theme.spacing.s2))
                .children(picker_rows(props, cx, on_action)),
        )
        .child(picker_footer(props, cx, on_action))
}

/// A masked stand-in label for a draft pick the roster no
/// longer carries, the egui `masked_identifier` rule:
/// enough of the identifier to tell chips apart, never the
/// full number or LID and never a full JID. A user part
/// that is not a long digit string is not phone-like and
/// stands unchanged.
fn masked_identifier(id: &str) -> String {
    let user = id.split('@').next().unwrap_or(id);
    let user = user.split(':').next().unwrap_or(user);
    if user.len() < 7 || !user.bytes().all(|byte| byte.is_ascii_digit()) {
        return user.to_owned();
    }
    let masked = format!("{} \u{2022}\u{2022}\u{2022} {}", &user[..3], &user[user.len() - 4..]);
    if id.ends_with("@s.whatsapp.net") {
        format!("+{masked}")
    } else {
        masked
    }
}

/// The chips one picker draft stands: every pick, in draft
/// order, named from the roster where it still stands and
/// masked where it does not. The egui composer picker
/// keeps a pick whose contact left the roster visible and
/// removable; dropping it here would leave the footer
/// counting a pick no chip can take back, and a confirm
/// would write it again unseen.
fn picker_chip_entries(draft: &[String], contacts: &[StatusContact]) -> Vec<(String, String)> {
    draft
        .iter()
        .map(|id| {
            let name = contacts
                .iter()
                .find(|contact| &contact.id == id)
                .map_or_else(|| masked_identifier(id), |contact| contact.name.clone());
            (id.clone(), name)
        })
        .collect()
}

/// Selected chips over the picker list: name and remove,
/// one per draft pick, roster member or not.
fn picker_chips<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let Some(picker) = &props.state.picker else {
        return div();
    };
    if picker.draft.is_empty() {
        return div();
    }
    let chips: Vec<AnyElement> = picker_chip_entries(&picker.draft, props.contacts)
        .into_iter()
        .map(|(id, name)| {
            let photo = props
                .contacts
                .iter()
                .find(|contact| contact.id == id)
                .and_then(|contact| contact.photo.as_ref());
            let label = i18n::tf("common.remove_named", props.locale, &[("name", name.as_str())]);
            let node = a11y::button(label);
            let chip = div()
                .id(format!("status-picker-chip-{id}"))
                .h(px(34.0))
                .pl(px(theme.spacing.s2))
                .pr(px(theme.spacing.s1))
                .rounded_full()
                .bg(colors.bg_search.gpui())
                .flex()
                .items_center()
                .gap(px(theme.spacing.s2))
                .cursor_pointer()
                .child(avatar(theme, &name, photo, 24.0))
                .child(div().text_size(px(theme.type_scale.body2)).child(name))
                .child(icons::element(Icon::X, icons::SIZE_ROW, colors.text_secondary, false))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, StatusAction::PickerToggle { id: id.clone() }, cx);
                }));
            node.apply(chip).into_any_element()
        })
        .collect();
    div()
        .px(px(theme.spacing.s4))
        .pt(px(theme.spacing.s3))
        .flex()
        .flex_wrap()
        .gap(px(theme.spacing.s2))
        .children(chips)
}

/// Picker checkbox rows, search-filtered, with the honest
/// empty and no-results lines.
fn picker_rows<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Vec<AnyElement> {
    let theme = props.theme;
    let colors = theme.colors;
    let Some(picker) = &props.state.picker else {
        return Vec::new();
    };
    if props.contacts.is_empty() {
        return vec![div()
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s6))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(theme.spacing.s2))
            .child(icons::element(Icon::Person, icons::SIZE_DISPLAY, colors.text_faint, false))
            .child(
                div()
                    .text_size(px(theme.type_scale.body))
                    .font_weight(FontWeight::MEDIUM)
                    .child(s("updates.privacy_none", props.locale).to_owned()),
            )
            .child(
                div()
                    .text_size(px(theme.type_scale.body2))
                    .text_color(colors.text_secondary.gpui())
                    .child(s("updates.privacy_none_caption", props.locale).to_owned()),
            )
            .into_any_element()];
    }
    let query = picker.query.trim().to_lowercase();
    let matches: Vec<&StatusContact> = props
        .contacts
        .iter()
        .filter(|contact| query.is_empty() || contact.name.to_lowercase().contains(&query))
        .collect();
    if matches.is_empty() {
        return vec![div()
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s4))
            .text_size(px(theme.type_scale.body2))
            .text_color(colors.text_secondary.gpui())
            .child(s("search.no_results", props.locale).to_owned())
            .into_any_element()];
    }
    let total = matches.len();
    matches
        .into_iter()
        .enumerate()
        .map(|(index, contact)| {
            let checked = picker.contains(&contact.id);
            let node = a11y::checkbox(
                contact.name.clone(),
                if checked { TriState::On } else { TriState::Off },
            );
            let _ = (index, total);
            let id = contact.id.clone();
            let row = div()
                .id(format!("status-picker-row-{id}"))
                .h(px(PICKER_ROW_H))
                .px(px(theme.spacing.s4))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_search.gpui()))
                .child(avatar(theme, &contact.name, contact.photo.as_ref(), 40.0))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body))
                        .child(contact.name.clone()),
                )
                .child(checkbox(theme, checked))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, StatusAction::PickerToggle { id: id.clone() }, cx);
                }));
            node.apply(row).into_any_element()
        })
        .collect()
}

/// The picker checkbox: accent square and white check
/// while picked, faint ring at rest.
fn checkbox(theme: Theme, checked: bool) -> Div {
    let colors = theme.colors;
    div()
        .size(px(22.0))
        .flex_none()
        .rounded(px(theme.radius.tiny))
        .flex()
        .items_center()
        .justify_center()
        .when(checked, |box_| box_.bg(colors.accent.gpui()))
        .when(!checked, |box_| box_.border_2().border_color(colors.text_faint.gpui()))
        .when(checked, |box_| {
            box_.child(icons::element(Icon::Check, icons::SIZE_ROW, colors.on_accent, false))
        })
}

/// Picker footer: selected count and the green confirm
/// FAB.
fn picker_footer<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let Some(picker) = &props.state.picker else {
        return div();
    };
    let count =
        sf("updates.selected_count", props.locale, "count", &picker.draft.len().to_string());
    let node = a11y::button(s("common.done", props.locale).to_owned());
    let confirm = div()
        .id("status-picker-confirm")
        .size(px(SEND_FAB))
        .flex_none()
        .rounded_full()
        .bg(colors.accent.gpui())
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(icons::element(Icon::Check, icons::SIZE_CONTROL, colors.on_accent, false))
        .on_click(cx.listener({
            let mode = picker.mode;
            let list = picker.draft.clone();
            move |this, _event, _window, cx| {
                on_action(this, StatusAction::PickerConfirm { mode, list: list.clone() }, cx);
            }
        }));
    div()
        .h(px(84.0))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .child(
            div()
                .flex_1()
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(count),
        )
        .child(node.apply(confirm))
}

// ----------------------------------------------------------------
// Share placeholder and portrait cards
// ----------------------------------------------------------------

/// The Status destination's own right side, per the native
/// catalogue: the grey status glyph, the "Share status"
/// title, one subtitle line, and the two creation circles
/// (Text status / Photo and video, 64pt on a 104pt pitch,
/// labels beneath). The circles open the same create paths
/// as the panel header's plus menu. The surface is the
/// right side's ladder rung (the rail token), not the chat
/// ground.
pub fn render_placeholder<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s3))
        .bg(colors.bg_app.gpui())
        .text_color(colors.text_primary.gpui())
        .child(icons::element(Icon::Status, 96.0, colors.text_faint, false))
        .child(
            div()
                .text_size(px(theme.type_scale.title))
                .font_weight(FontWeight::MEDIUM)
                .child(s("updates.share_title", props.locale).to_owned()),
        )
        .child(
            div()
                .px(px(theme.spacing.s6))
                .flex()
                .justify_center()
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .text_color(colors.text_secondary.gpui())
                .child(s("updates.share_subtitle", props.locale).to_owned()),
        )
        .child(
            div()
                .pt(px(theme.spacing.s5))
                .flex()
                .gap(px(40.0))
                .child(share_circle(
                    props,
                    "status-share-text",
                    Icon::Edit,
                    s("updates.share_text", props.locale).to_owned(),
                    StatusAction::CreateText,
                    cx,
                    on_action,
                ))
                .child(share_circle(
                    props,
                    "status-share-media",
                    Icon::PhotoCamera,
                    s("updates.share_media", props.locale).to_owned(),
                    StatusAction::CreateMedia,
                    cx,
                    on_action,
                )),
        )
}

/// One circular creation action on the Share placeholder:
/// the 64pt circle on the search rung, label beneath.
#[allow(clippy::too_many_arguments)]
fn share_circle<T: 'static>(
    props: &StatusProps<'_>,
    id: &'static str,
    icon: Icon,
    label: String,
    action: StatusAction,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let node = a11y::button(label.clone());
    let circle = div()
        .id(id)
        .w(px(SHARE_CIRCLE))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s2))
        .cursor_pointer()
        .child(
            div()
                .size(px(SHARE_CIRCLE))
                .rounded_full()
                .bg(colors.bg_search.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element(icon, icons::SIZE_MENU, colors.text_primary, false)),
        )
        .child(div().flex().justify_center().text_size(px(12.5)).child(label))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }));
    node.apply(circle)
}

/// The portrait Updates surface's Status section: the
/// phone client's anatomy, a horizontal row of tall cards
/// under the section title. My own newest status leads
/// when I have one, then the Add status card, then one
/// card per author (unviewed first, then viewed, then
/// muted, newest first inside each class: the feed's own
/// grouping, laid out as cards). `query` is the surface's
/// one search text; authors filter by name. With no feed
/// the Add card stands over the section's honest empty
/// note, or loading rows while sync arrives.
pub fn render_portrait<T: 'static>(
    props: &StatusProps<'_>,
    query: &str,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let rows = feed_rows(props.feed, props.now_unix);
    let query = query.trim().to_lowercase();
    let ordered: Vec<&FeedRow> = rows
        .iter()
        .filter(|row| row.section() == FeedSection::Recent)
        .chain(rows.iter().filter(|row| row.section() == FeedSection::Viewed))
        .chain(rows.iter().filter(|row| row.section() == FeedSection::Muted))
        .filter(|row| query.is_empty() || row.name.to_lowercase().contains(&query))
        .collect();
    let mut cards = div()
        .id("status-portrait-cards")
        .flex()
        .gap(px(theme.spacing.s2))
        .overflow_x_scroll()
        .pb(px(theme.spacing.s2));
    if !props.my_run().is_empty() {
        cards = cards.child(my_status_card(props, cx, on_action));
    }
    cards = cards.child(add_status_card(props, cx, on_action));
    for (index, row) in ordered.iter().enumerate() {
        cards = cards.child(author_card(props, row, index, cx, on_action));
    }
    let mut section = div()
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s2))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s3))
        .bg(colors.bg_panel.gpui())
        .text_color(colors.text_primary.gpui())
        .child(
            div()
                .text_size(px(19.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(s("updates.title", props.locale).to_owned()),
        )
        .child(cards);
    if !rows.is_empty() && !query.is_empty() && ordered.is_empty() {
        section = section.child(
            div()
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(s("search.no_results", props.locale).to_owned()),
        );
    } else if rows.is_empty() {
        section = section.child(match props.load {
            FeedLoad::Syncing => loading_rows(theme),
            FeedLoad::Failed(error) => failed_state(props, error, cx, on_action),
            FeedLoad::Ready => div()
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(s("updates.empty", props.locale).to_owned()),
        });
    }
    // The Add status card's create menu, anchored over
    // the cards at the section's left edge: portrait has
    // no panel header to carry it, so the section paints
    // the same menu the header plus opens.
    if props.state.create_menu_open {
        section = section.child(
            div()
                .absolute()
                .top(px(52.0))
                .left(px(theme.spacing.s4))
                .child(create_menu(props, cx, on_action)),
        );
    }
    section
}

/// A card cover: the newest status's image or text
/// background under the bottom scrim, else the panel-alt
/// rung. Returns the cover and whether it reads dark (the
/// name ink follows).
fn card_cover(theme: Theme, item: Option<&StatusItem>) -> (AnyElement, bool) {
    let colors = theme.colors;
    let base = div().absolute().top(px(0.0)).left(px(0.0)).size_full();
    match item {
        Some(item) => match &item.kind {
            StatusKind::Text { body, background_argb, .. } => (
                base.bg(argb_color(background_argb.unwrap_or(0xFF00_A884)).gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(theme.spacing.s2))
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .text_size(px(theme.type_scale.body2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(STAGE_INK.gpui())
                            .child(body.clone()),
                    )
                    .into_any_element(),
                true,
            ),
            _ => match item.kind.image() {
                Some(source) => (
                    img(source.clone())
                        .absolute()
                        .top(px(0.0))
                        .left(px(0.0))
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .into_any_element(),
                    true,
                ),
                None => (base.bg(colors.bg_panel_alt.gpui()).into_any_element(), false),
            },
        },
        None => (base.bg(colors.bg_panel_alt.gpui()).into_any_element(), false),
    }
}

/// One author card in the portrait row: the author's
/// newest status as the cover, the ringed avatar near the
/// top, the author's name at the bottom over the scrim.
fn author_card<T: 'static>(
    props: &StatusProps<'_>,
    row: &FeedRow,
    index: usize,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let newest = props
        .feed
        .iter()
        .filter(|item| item.author_id == row.author_id && item.is_live(props.now_unix))
        .max_by_key(|item| item.posted_at);
    let (cover, dark_cover) = card_cover(theme, newest);
    let photo = newest.and_then(|item| item.author_photo.as_ref());
    let node = a11y::button(row.name.clone());
    let author_id = row.author_id.clone();
    let open_index = row.open_index;
    let card = div()
        .id(("status-author-card", index))
        .relative()
        .w(px(CARD_W))
        .h(px(CARD_H))
        .flex_none()
        .rounded(px(theme.radius.panel))
        .overflow_hidden()
        .cursor_pointer()
        .child(cover)
        .child(
            div()
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .h(px(46.0))
                .bg(CARD_SCRIM.gpui()),
        )
        .child(
            div()
                .absolute()
                .top(px(20.0))
                .left(px(0.0))
                .right(px(0.0))
                .flex()
                .justify_center()
                .child(ringed_avatar(
                    theme,
                    &row.name,
                    photo,
                    CARD_AVATAR,
                    &row.segments,
                    row.muted,
                )),
        )
        .child(
            div()
                .absolute()
                .left(px(theme.spacing.s2))
                .right(px(theme.spacing.s2))
                .bottom(px(theme.spacing.s2))
                .overflow_hidden()
                .truncate()
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if dark_cover { STAGE_INK.gpui() } else { colors.text_primary.gpui() })
                .child(row.name.clone()),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(
                this,
                StatusAction::OpenAuthor { author_id: author_id.clone(), open_index },
                cx,
            );
        }));
    node.apply(card)
}

/// My own card in the portrait row: my newest status as
/// the cover, my avatar near the top, the My status label
/// at the bottom.
fn my_status_card<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let run = props.my_run();
    let (cover, dark_cover) = card_cover(theme, run.last().copied());
    let segments: Vec<bool> = vec![false; run.len()];
    let node = a11y::button(s("updates.my_status", props.locale).to_owned());
    let card = div()
        .id("status-my-card")
        .relative()
        .w(px(CARD_W))
        .h(px(CARD_H))
        .flex_none()
        .rounded(px(theme.radius.panel))
        .overflow_hidden()
        .cursor_pointer()
        .child(cover)
        .child(
            div()
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .h(px(46.0))
                .bg(CARD_SCRIM.gpui()),
        )
        .child(
            div()
                .absolute()
                .top(px(20.0))
                .left(px(0.0))
                .right(px(0.0))
                .flex()
                .justify_center()
                .child(ringed_avatar_kind(
                    theme,
                    props.my_name,
                    crate::avatar::AvatarKind::Own,
                    props.my_photo,
                    CARD_AVATAR,
                    &segments,
                    false,
                )),
        )
        .child(
            div()
                .absolute()
                .left(px(theme.spacing.s2))
                .right(px(theme.spacing.s2))
                .bottom(px(theme.spacing.s2))
                .overflow_hidden()
                .truncate()
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if dark_cover { STAGE_INK.gpui() } else { colors.text_primary.gpui() })
                .child(s("updates.my_status", props.locale).to_owned()),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, StatusAction::MyStatusRow { has_mine: true }, cx);
        }));
    node.apply(card)
}

/// The Add status card: my avatar with the add badge on
/// the panel step, the Add status label at the bottom.
/// Opens the shared create menu the portrait section
/// paints over the cards, the egui card's own menu.
fn add_status_card<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let node = a11y::button(s("updates.add_status", props.locale).to_owned());
    let card = div()
        .id("status-add-card")
        .relative()
        .w(px(CARD_W))
        .h(px(CARD_H))
        .flex_none()
        .rounded(px(theme.radius.panel))
        .overflow_hidden()
        .bg(colors.bg_panel_alt.gpui())
        .cursor_pointer()
        .child(
            div()
                .absolute()
                .top(px(20.0))
                .left(px(0.0))
                .right(px(0.0))
                .flex()
                .justify_center()
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .child(avatar_kind(
                            theme,
                            props.my_name,
                            crate::avatar::AvatarKind::Own,
                            props.my_photo,
                            CARD_AVATAR + 6.0,
                        ))
                        .child(add_badge(theme)),
                ),
        )
        .child(
            div()
                .absolute()
                .left(px(theme.spacing.s2))
                .right(px(theme.spacing.s2))
                .bottom(px(theme.spacing.s2))
                .overflow_hidden()
                .truncate()
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(s("updates.add_status", props.locale).to_owned()),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, StatusAction::ToggleCreateMenu, cx);
        }));
    node.apply(card)
}

// ----------------------------------------------------------------
// Viewer overlay
// ----------------------------------------------------------------

/// Render whichever overlay stands: the composer above
/// the viewer when both stand (a create tap from the
/// viewer), else the viewer, else nothing. The caller
/// places it over the shell full-window.
pub fn render_overlay<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> AnyElement {
    if props.state.composer.is_some() {
        return render_composer(props, cx, on_action).into_any_element();
    }
    if props.state.viewer.is_some() {
        return render_viewer(props, cx, on_action).into_any_element();
    }
    div().into_any_element()
}

/// The status viewer overlay: a full-window dark stage in
/// the media viewer's family. Progress segments ride the
/// top, the header names the author with kebab and close,
/// the stage presents the post (text on its own
/// background, a photo fitted, a video poster with its
/// play disc, caption band over the stage foot), and the
/// footer carries the run's actions: reply pill and heart
/// for someone else's status, viewers row for my own.
/// Tap zones step the run; the shell binds press-and-hold
/// to [`StatusAction::ViewerHold`] and arrow keys to
/// [`StatusAction::ViewerStep`].
pub fn render_viewer<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let Some(viewer) = &props.state.viewer else {
        return div();
    };
    let run = props.viewer_run();
    let Some(item) = props.shown_item() else {
        return div()
            .size_full()
            .bg(STAGE_SCRIM.gpui())
            .flex()
            .items_center()
            .justify_center()
            .text_color(STAGE_INK_SECONDARY.gpui())
            .text_size(px(theme.type_scale.body2))
            .child(s("updates.empty", props.locale).to_owned());
    };
    let index = viewer.index.min(run.len() - 1);
    let stage_w = (props.width - 32.0).clamp(0.0, STAGE_MAX_W);
    let mut root = div()
        .size_full()
        .relative()
        .flex()
        .flex_col()
        .items_center()
        .bg(STAGE_SCRIM.gpui())
        .text_color(STAGE_INK.gpui())
        .px(px(theme.spacing.s4))
        .child(progress_segments(props, run.len(), index, item))
        .child(viewer_header(props, item, cx, on_action))
        .child(viewer_stage(props, item, stage_w, cx, on_action))
        .child(viewer_footer(props, item, stage_w, cx, on_action));
    if viewer.menu_open {
        root = root.child(
            div()
                .absolute()
                .top(px(VIEWER_HEADER_H))
                .right(px(theme.spacing.s4))
                .child(viewer_menu(props, item, cx, on_action)),
        );
    }
    if viewer.mine && viewer.show_viewers {
        root = root.child(viewers_sheet(props, item, stage_w, cx, on_action));
    }
    if let Some(id) = &props.state.delete_confirm {
        root = root.child(delete_confirm(props, id, cx, on_action));
    }
    root
}

/// The viewer's progress segments: one per status in the
/// run. Played segments read full, the shown segment
/// fills with the timer's elapsed share, later segments
/// stay on the track.
fn progress_segments(
    props: &StatusProps<'_>,
    run_len: usize,
    index: usize,
    item: &StatusItem,
) -> Stateful<Div> {
    let theme = props.theme;
    let viewer = props.state.viewer.as_ref();
    let elapsed = viewer.map_or(0.0, |viewer| viewer.elapsed_secs);
    let shown = item_progress(elapsed, item.view_seconds());
    let stage_w = (props.width - 32.0).clamp(0.0, STAGE_MAX_W);
    let seg_w = if run_len == 0 {
        stage_w
    } else {
        (stage_w - SEGMENT_GAP * (run_len as f32 - 1.0).max(0.0)) / run_len as f32
    };
    let label = format!("{} of {}", index + 1, run_len.max(1));
    let node = a11y::progress(
        label,
        Some(a11y::NumericValue {
            value: f64::from(shown) * 100.0,
            min: 0.0,
            max: 100.0,
            step: None,
        }),
    );
    let segments: Vec<AnyElement> = (0..run_len)
        .map(|segment| {
            let fill = segment_fill(segment, index, shown);
            div()
                .relative()
                .w(px(seg_w.max(0.0)))
                .h(px(SEGMENT_H))
                .rounded(px(theme.radius.hairline))
                .bg(SEGMENT_TRACK.gpui())
                .child(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .top(px(0.0))
                        .w(px((seg_w * fill).max(0.0)))
                        .h(px(SEGMENT_H))
                        .rounded(px(theme.radius.hairline))
                        .bg(STAGE_INK.gpui()),
                )
                .into_any_element()
        })
        .collect();
    let bar = div()
        .id("status-viewer-segments")
        .pt(px(theme.spacing.s3))
        .flex()
        .gap(px(SEGMENT_GAP))
        .children(segments);
    node.apply(bar)
}

/// Viewer header: author avatar and name, the post's age,
/// kebab and close.
fn viewer_header<T: 'static>(
    props: &StatusProps<'_>,
    item: &StatusItem,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let viewer = props.state.viewer.as_ref();
    let mine = viewer.is_some_and(|viewer| viewer.mine);
    let name = if mine {
        s("updates.my_status", props.locale).to_owned()
    } else {
        item.author_name.clone()
    };
    let photo = if mine { props.my_photo } else { item.author_photo.as_ref() };
    let stage_w = (props.width - 32.0).clamp(0.0, STAGE_MAX_W);
    div()
        .w(px(stage_w))
        .h(px(56.0))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .child(avatar(theme, &name, photo, 36.0))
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
                        .font_weight(FontWeight::MEDIUM)
                        .child(name),
                )
                .child(div().text_size(px(13.0)).text_color(STAGE_INK_SECONDARY.gpui()).child(
                    age_label(
                        props.now_unix,
                        item.posted_at,
                        props.tz_offset_minutes,
                        props.locale,
                    ),
                )),
        )
        .child(stage_button(
            "status-viewer-kebab",
            Icon::MoreVert,
            s("updates.viewer_menu", props.locale).to_owned(),
            STAGE_INK,
            false,
            StatusAction::ToggleViewerMenu,
            cx,
            on_action,
        ))
        .child(stage_button(
            "status-viewer-close",
            Icon::X,
            s("common.close", props.locale).to_owned(),
            STAGE_INK,
            false,
            StatusAction::CloseViewer,
            cx,
            on_action,
        ))
}

/// The kebab menu: forward on a presentable kind,
/// download on a photo or video, then mute or unmute
/// the author on a feed run or delete the status on my
/// own run, the rows a backend path exists for.
fn viewer_menu<T: 'static>(
    props: &StatusProps<'_>,
    item: &StatusItem,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let mine = props.state.viewer.as_ref().is_some_and(|viewer| viewer.mine);
    let mut rows: Vec<AnyElement> = Vec::new();
    if !matches!(item.kind, StatusKind::Other { .. }) {
        rows.push(
            menu_row(
                theme,
                "status-viewer-forward",
                Some(Icon::Forward),
                s("menu.forward", props.locale).to_owned(),
                false,
                StatusAction::Forward { id: item.id.clone() },
                cx,
                on_action,
            )
            .into_any_element(),
        );
    }
    if matches!(item.kind, StatusKind::Photo { .. } | StatusKind::Video { .. }) {
        rows.push(
            menu_row(
                theme,
                "status-viewer-download",
                Some(Icon::Download),
                s("viewer.download", props.locale).to_owned(),
                false,
                StatusAction::Download { id: item.id.clone() },
                cx,
                on_action,
            )
            .into_any_element(),
        );
    }
    let row = if mine {
        menu_row(
            theme,
            "status-viewer-delete",
            Some(Icon::Delete),
            s("updates.delete", props.locale).to_owned(),
            true,
            StatusAction::AskDelete { id: item.id.clone() },
            cx,
            on_action,
        )
    } else {
        menu_row(
            theme,
            "status-viewer-mute",
            Some(Icon::BellOff),
            s(if item.muted { "updates.unmute" } else { "updates.mute" }, props.locale).to_owned(),
            false,
            StatusAction::ToggleMuteAuthor { author_id: item.author_id.clone() },
            cx,
            on_action,
        )
    };
    rows.push(row.into_any_element());
    menu_surface(theme, props.locale, "status-viewer-menu", rows, cx, on_action)
}

/// The stage itself, per kind, with the invisible tap
/// zones over it: left third steps back, the rest steps
/// forward, nothing painted for either. A failed photo's
/// stage tap retries instead of stepping.
fn viewer_stage<T: 'static>(
    props: &StatusProps<'_>,
    item: &StatusItem,
    stage_w: f32,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let run_len = props.viewer_run().len();
    let failed = item.kind.fetch() == MediaFetch::Failed;
    let mut stage = div()
        .relative()
        .w(px(stage_w))
        .flex_1()
        .rounded(px(theme.radius.small))
        .overflow_hidden()
        .child(stage_content(props, item));
    let playback = item.kind.playback();
    if !item.kind.caption().trim().is_empty() {
        // The caption rides above the transport bar while
        // a player stands, never under it.
        let bottom = if playback.is_some_and(|playback| playback.failed.is_none()) {
            crate::video_stage::TRANSPORT_H
        } else {
            0.0
        };
        stage = stage.child(caption_band(props, item.kind.caption(), bottom));
    }
    if failed {
        let id = item.id.clone();
        stage = stage.child(
            div()
                .id("status-viewer-retry")
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, StatusAction::RetryMedia { id: id.clone() }, cx);
                })),
        );
    } else {
        stage = stage
            .child(
                div()
                    .id("status-viewer-tap-back")
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .w(px(stage_w / 3.0))
                    .h_full()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, StatusAction::ViewerStageTap { back: true, run_len }, cx);
                    })),
            )
            .child(
                div()
                    .id("status-viewer-tap-forward")
                    .absolute()
                    .top(px(0.0))
                    .right(px(0.0))
                    .w(px(stage_w * 2.0 / 3.0))
                    .h_full()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, StatusAction::ViewerStageTap { back: false, run_len }, cx);
                    })),
            );
    }
    // The video transport stands over the tap zones at
    // the stage foot: its buttons and seek track own
    // their gestures, the zones keep the rest. A failed
    // stream states its line instead of a dead transport.
    if let Some(playback) = playback {
        if let Some(failed) = &playback.failed {
            stage = stage.child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .right(px(0.0))
                    .bottom(px(theme.spacing.s6))
                    .px(px(theme.spacing.s6))
                    .flex()
                    .justify_center()
                    .text_size(px(theme.type_scale.caption))
                    .text_color(STAGE_INK_SECONDARY.gpui())
                    .child(failed.clone()),
            );
        } else if playback.frame.is_some() {
            let transport = crate::video_stage::TransportState {
                playing: playback.playing,
                position_secs: playback.position_secs,
                duration_secs: playback.duration_secs,
                muted: playback.muted,
                fullscreen: playback.fullscreen,
            };
            let mut foot =
                div().absolute().left(px(0.0)).right(px(0.0)).bottom(px(0.0)).flex().flex_col();
            if let Some(note) = &playback.audio_note {
                foot = foot.child(crate::video_stage::render_audio_note(theme, note));
            }
            foot = foot.child(crate::video_stage::render_transport(
                theme,
                props.locale,
                &transport,
                stage_w,
                cx,
                move |this, action, cx| {
                    let action = match action {
                        crate::video_stage::TransportAction::TogglePlay => {
                            StatusAction::VideoTogglePlay
                        }
                        crate::video_stage::TransportAction::Seek(target) => {
                            StatusAction::VideoSeek(target)
                        }
                        crate::video_stage::TransportAction::ToggleMute => {
                            StatusAction::VideoToggleMute
                        }
                        crate::video_stage::TransportAction::ToggleFullscreen => {
                            StatusAction::VideoToggleFullscreen
                        }
                    };
                    on_action(this, action, cx);
                },
            ));
            stage = stage.child(foot);
        }
    }
    stage
}

/// Stage content per kind: text on its background in its
/// Aa font, photo fitted, video poster with play disc,
/// loading and failure blocks, typed label otherwise.
fn stage_content(props: &StatusProps<'_>, item: &StatusItem) -> AnyElement {
    let theme = props.theme;
    match &item.kind {
        StatusKind::Text { body, background_argb, font } => {
            let fill = background_argb.map_or(theme.colors.accent, argb_color);
            div()
                .size_full()
                .bg(fill.gpui())
                .flex()
                .items_center()
                .justify_center()
                .px(px(theme.spacing.s6))
                .child(
                    div()
                        .flex()
                        .justify_center()
                        .text_size(px(23.0))
                        .line_height(px(30.0))
                        .font_weight(match font {
                            3 => FontWeight::SEMIBOLD,
                            _ => FontWeight::MEDIUM,
                        })
                        .text_color(STAGE_INK.gpui())
                        .child(body.clone()),
                )
                .into_any_element()
        }
        StatusKind::Photo { .. } | StatusKind::Video { .. } => match item.kind.fetch() {
            MediaFetch::Failed => div()
                .size_full()
                .bg(STAGE_FILL.gpui())
                .flex()
                .items_center()
                .justify_center()
                .px(px(theme.spacing.s6))
                .child(
                    div()
                        .flex()
                        .justify_center()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(STAGE_INK_SECONDARY.gpui())
                        .child(s("updates.photo_failed", props.locale).to_owned()),
                )
                .into_any_element(),
            MediaFetch::Loading => div()
                .size_full()
                .bg(STAGE_FILL.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element(
                    if item.kind.is_video() { Icon::Video } else { Icon::Image },
                    icons::SIZE_DISPLAY,
                    STAGE_INK_SECONDARY,
                    false,
                ))
                .into_any_element(),
            MediaFetch::Ready => match item
                .kind
                .playback()
                .and_then(|playback| playback.frame.as_ref())
                .or_else(|| item.kind.image())
            {
                Some(source) => div()
                    .relative()
                    .size_full()
                    .bg(STAGE_FILL.gpui())
                    .child(
                        img(source.clone())
                            .absolute()
                            .top(px(0.0))
                            .left(px(0.0))
                            .size_full()
                            .object_fit(ObjectFit::Contain),
                    )
                    .when(item.kind.is_video() && item.kind.playback().is_none(), |stage| {
                        stage.child(
                            div()
                                .absolute()
                                .top(px(0.0))
                                .left(px(0.0))
                                .size_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .size(px(68.0))
                                        .rounded_full()
                                        .bg(PLAY_DISC.gpui())
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(icons::element(
                                            Icon::Play,
                                            icons::SIZE_LARGE,
                                            STAGE_INK,
                                            false,
                                        )),
                                ),
                        )
                    })
                    .into_any_element(),
                None => stage_label(props, item),
            },
        },
        StatusKind::Voice { .. } | StatusKind::Other { .. } => stage_label(props, item),
    }
}

/// A kind the viewer cannot present as media: its typed
/// label, centered, never a fabricated player.
fn stage_label(props: &StatusProps<'_>, item: &StatusItem) -> AnyElement {
    let theme = props.theme;
    div()
        .size_full()
        .bg(STAGE_FILL.gpui())
        .flex()
        .items_center()
        .justify_center()
        .px(px(theme.spacing.s6))
        .child(
            div()
                .flex()
                .justify_center()
                .text_size(px(15.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(STAGE_INK.gpui())
                .child(item.preview(props.locale)),
        )
        .into_any_element()
}

/// The media caption: wrapped and centred on a dark band
/// across the stage foot, readable over a bright photo.
fn caption_band(props: &StatusProps<'_>, caption: &str, bottom: f32) -> Div {
    let theme = props.theme;
    div()
        .absolute()
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(bottom))
        .bg(CAPTION_FILL.gpui())
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s3))
        .flex()
        .justify_center()
        .child(
            div()
                .flex()
                .justify_center()
                .text_size(px(theme.type_scale.caption))
                .line_height(px(theme.type_scale.leading_caption))
                .text_color(STAGE_INK.gpui())
                .child(caption.trim().to_owned()),
        )
}

/// The footer: one row in both runs. Mine reads the
/// viewers row (or the honest empty line, or Deleting);
/// a feed run carries the reply pill, the heart, and the
/// send control while a draft stands.
fn viewer_footer<T: 'static>(
    props: &StatusProps<'_>,
    item: &StatusItem,
    stage_w: f32,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let Some(viewer) = &props.state.viewer else {
        return div();
    };
    let mut footer = div()
        .w(px(stage_w))
        .h(px(VIEWER_FOOTER_H))
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(theme.spacing.half));
    if let Some(error) = &viewer.error {
        footer = footer.child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(theme.colors.danger.gpui())
                .child(error.clone()),
        );
    }
    if viewer.mine {
        if viewer.deleting {
            footer = footer.child(
                div()
                    .text_size(px(theme.type_scale.caption))
                    .text_color(STAGE_INK_SECONDARY.gpui())
                    .child(s("updates.deleting", props.locale).to_owned()),
            );
        } else if item.viewers.is_empty() {
            footer = footer.child(
                div()
                    .text_size(px(theme.type_scale.caption))
                    .text_color(STAGE_INK_SECONDARY.gpui())
                    .child(s("updates.no_viewers", props.locale).to_owned()),
            );
        } else {
            let header =
                format!("{}  {}", s("updates.viewed_by", props.locale), item.viewers.len());
            let node = a11y::disclosure_button(header.clone(), viewer.show_viewers);
            let row = div()
                .id("status-viewer-viewers")
                .min_h(px(40.0))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s2))
                .cursor_pointer()
                .child(icons::element(Icon::Eye, icons::SIZE_ROW, STAGE_INK, false))
                .child(div().text_size(px(13.0)).child(header))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, StatusAction::ToggleViewers, cx);
                }));
            footer = footer.child(node.apply(row));
        }
        return footer;
    }
    let heart_active =
        item.my_reaction.as_deref().is_some_and(|reaction| reaction.starts_with('\u{2764}'));
    let has_draft = !viewer.reply.trim().is_empty();
    let hint = s("updates.reply_hint", props.locale).to_owned();
    let node = a11y::text_input(hint.clone(), viewer.reply.clone(), hint.clone());
    let pill = div()
        .id("status-viewer-reply")
        .flex_1()
        .h(px(44.0))
        .px(px(theme.spacing.s4))
        .rounded_full()
        .bg(STAGE_FILL.gpui())
        .flex()
        .items_center()
        .cursor_pointer()
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body2))
                .text_color(if viewer.reply.is_empty() {
                    STAGE_INK_SECONDARY.gpui()
                } else {
                    STAGE_INK.gpui()
                })
                .child(if viewer.reply.is_empty() { hint } else { viewer.reply.clone() }),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, StatusAction::FocusField(Field::Reply), cx);
        }));
    let heart_node = a11y::toggle_button(s("updates.react", props.locale).to_owned(), heart_active);
    let heart = div()
        .id("status-viewer-heart")
        .size(px(44.0))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.bg(TOOL_HOVER_WASH.gpui()))
        .child(icons::element(
            Icon::Heart,
            icons::SIZE_CONTROL,
            if heart_active { theme.colors.danger } else { STAGE_INK },
            heart_active,
        ))
        .on_click(cx.listener({
            let id = item.id.clone();
            let author_id = item.author_id.clone();
            move |this, _event, _window, cx| {
                on_action(
                    this,
                    StatusAction::ReactHeart {
                        id: id.clone(),
                        author_id: author_id.clone(),
                        active: heart_active,
                    },
                    cx,
                );
            }
        }));
    let mut row = div()
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2))
        .child(node.apply(pill))
        .child(heart_node.apply(heart));
    if has_draft {
        row = row.child(stage_button(
            "status-viewer-send-reply",
            Icon::Send,
            s("updates.reply_send", props.locale).to_owned(),
            theme.colors.accent,
            false,
            StatusAction::SendReply {
                id: item.id.clone(),
                author_id: item.author_id.clone(),
                text: viewer.reply.trim().to_owned(),
            },
            cx,
            on_action,
        ));
    }
    footer.child(row)
}

/// The viewers bottom sheet (my runs only): reaction
/// summary, then the full recorded list with view times.
fn viewers_sheet<T: 'static>(
    props: &StatusProps<'_>,
    item: &StatusItem,
    stage_w: f32,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let header = format!("{}  {}", s("updates.viewed_by", props.locale), item.viewers.len());
    let summary = reactions_summary(&item.reactions);
    let rows: Vec<AnyElement> = item
        .viewers
        .iter()
        .map(|viewer| {
            div()
                .py(px(theme.spacing.half))
                .flex()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(13.0))
                        .child(viewer.name.clone()),
                )
                .child(
                    div()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(STAGE_INK_SECONDARY.gpui())
                        .child(fmt_time(viewer.viewed_at, props.tz_offset_minutes)),
                )
                .into_any_element()
        })
        .collect();
    let mut card = div()
        .w(px(stage_w))
        .rounded(px(theme.radius.sheet))
        .bg(VIEWERS_SHEET_FILL.gpui())
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s3))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s1))
        .child(
            div()
                .flex()
                .items_center()
                .child(div().flex_1().text_size(px(theme.type_scale.body2)).child(header))
                .child(stage_button(
                    "status-viewers-close",
                    Icon::X,
                    s("common.close", props.locale).to_owned(),
                    STAGE_INK,
                    false,
                    StatusAction::ToggleViewers,
                    cx,
                    on_action,
                )),
        );
    if !summary.is_empty() {
        card = card.child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(STAGE_INK_SECONDARY.gpui())
                .child(summary),
        );
    }
    card = card.child(
        div()
            .id("status-viewers-scroll")
            .max_h(px(260.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .children(rows),
    );
    div()
        .absolute()
        .left(px(theme.spacing.s4))
        .right(px(theme.spacing.s4))
        .bottom(px(theme.spacing.s2))
        .flex()
        .justify_center()
        .child(card)
}

/// Delete confirmation over the viewer: title, body,
/// cancel and the destructive button.
fn delete_confirm<T: 'static>(
    props: &StatusProps<'_>,
    id: &str,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let node = a11y::alert_dialog(s("updates.delete_title", props.locale).to_owned());
    let dialog = div()
        .id("status-delete-confirm")
        .w(px(360.0))
        .rounded(px(theme.radius.dialog))
        .bg(colors.popup.gpui())
        .p(px(theme.layout.dialog_padding))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s3))
        .text_color(colors.text_primary.gpui())
        .child(
            div()
                .text_size(px(theme.type_scale.dialog_title))
                .font_weight(FontWeight::SEMIBOLD)
                .child(s("updates.delete_title", props.locale).to_owned()),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.dialog_body))
                .line_height(px(theme.type_scale.leading_body))
                .text_color(colors.text_secondary.gpui())
                .child(s("updates.delete_body", props.locale).to_owned()),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(theme.spacing.s2))
                .child(dialog_button(
                    props,
                    "status-delete-cancel",
                    s("common.cancel", props.locale).to_owned(),
                    false,
                    StatusAction::CancelDelete,
                    cx,
                    on_action,
                ))
                .child(dialog_button(
                    props,
                    "status-delete-confirm-button",
                    s("common.delete", props.locale).to_owned(),
                    true,
                    StatusAction::ConfirmDelete { id: id.to_owned() },
                    cx,
                    on_action,
                )),
        );
    div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .bg(colors.modal_backdrop.gpui())
        .flex()
        .items_center()
        .justify_center()
        .child(node.apply(dialog))
}

/// One dialog button: accent text, danger ink when
/// destructive.
#[allow(clippy::too_many_arguments)]
fn dialog_button<T: 'static>(
    props: &StatusProps<'_>,
    id: &'static str,
    label: String,
    danger: bool,
    action: StatusAction,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let node = a11y::button(label.clone());
    let button = div()
        .id(id)
        .min_h(px(40.0))
        .px(px(theme.spacing.s4))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if danger { colors.danger.gpui() } else { colors.accent.gpui() })
        .child(label)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }));
    node.apply(button)
}

// ----------------------------------------------------------------
// Composer overlay
// ----------------------------------------------------------------

/// The full-window status composer, in the WA Web shape:
/// a coloured stage for a text status (close at top left;
/// emoji, Aa font and palette at top right; the centred
/// "Type a status" field; the audience pill bottom left;
/// the green send FAB bottom right), the same stage in
/// black for a staged photo or video with its caption
/// pill and staged-file chip, the emoji picker sheet, the
/// Status privacy sheet the audience pill opens, and that
/// sheet's contact picker.
pub fn render_composer<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let Some(composer) = &props.state.composer else {
        return div();
    };
    let media = composer.staged.is_some();
    let stage = if media {
        Color::opaque(0x00_0000)
    } else {
        argb_color(composer_bg_argb(composer.background))
    };
    let mut root = div()
        .size_full()
        .relative()
        .flex()
        .flex_col()
        .bg(stage.gpui())
        .text_color(STAGE_INK.gpui())
        .child(composer_top_bar(props, cx, on_action));
    if media {
        root = root.child(composer_media_stage(props));
        root = root.child(composer_caption(props, cx, on_action));
    } else {
        root = root.child(composer_text_field(props, cx, on_action));
    }
    root = root.child(composer_notice(props));
    root = root.child(composer_bottom_bar(props, cx, on_action));
    if composer.emoji_open {
        root = root.child(emoji_sheet(props, cx, on_action));
    }
    if composer.privacy_open {
        root = root.child(privacy_sheet(props, cx, on_action));
    }
    if props.state.picker.as_ref().is_some_and(|picker| picker.origin == PickerOrigin::Composer) {
        root = root.child(composer_picker(props, cx, on_action));
    }
    root
}

/// The stage top bar: close at the left; emoji, Aa and
/// the palette at the right (Aa and palette are the text
/// stage tools).
fn composer_top_bar<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let Some(composer) = &props.state.composer else {
        return div();
    };
    let media = composer.staged.is_some();
    let mut bar = div()
        .h(px(64.0))
        .px(px(theme.spacing.s3))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s1))
        .child(stage_button(
            "status-composer-close",
            Icon::X,
            s("common.close", props.locale).to_owned(),
            STAGE_INK,
            false,
            StatusAction::CloseComposer,
            cx,
            on_action,
        ))
        .child(div().flex_1())
        .child(stage_button(
            "status-composer-emoji",
            Icon::Smile,
            s("updates.emoji", props.locale).to_owned(),
            STAGE_INK,
            composer.emoji_open,
            StatusAction::ToggleEmojiSheet,
            cx,
            on_action,
        ));
    if !media {
        let font_node = a11y::button(s("updates.font_style", props.locale).to_owned());
        let font_button = div()
            .id("status-composer-font")
            .size(px(44.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|style| style.bg(TOOL_HOVER_WASH.gpui()))
            .text_size(px(19.0))
            .font_weight(match composer_font_value(composer.font) {
                3 => FontWeight::SEMIBOLD,
                _ => FontWeight::NORMAL,
            })
            .child("Aa")
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, StatusAction::CycleFont, cx);
            }));
        let next = argb_color(composer_bg_argb(composer.background + 1));
        let palette_node = a11y::button(s("updates.background_color", props.locale).to_owned());
        let palette = div()
            .id("status-composer-palette")
            .size(px(44.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|style| style.bg(TOOL_HOVER_WASH.gpui()))
            .child(
                div()
                    .size(px(26.0))
                    .rounded_full()
                    .bg(next.gpui())
                    .border_2()
                    .border_color(STAGE_INK.gpui()),
            )
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, StatusAction::CycleBackground, cx);
            }));
        bar = bar.child(font_node.apply(font_button)).child(palette_node.apply(palette));
    }
    bar
}

/// The centred text field of the coloured stage: large
/// white type in the Aa font, the WA hint while empty.
/// Editing is the caller's field; the stage asks for
/// focus.
fn composer_text_field<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let Some(composer) = &props.state.composer else {
        return div().id("status-composer-text-empty");
    };
    let hint = s("updates.composer_hint", props.locale).to_owned();
    let node = a11y::multiline_input(hint.clone(), composer.draft.clone(), hint.clone());
    let empty = composer.draft.is_empty();
    let field = div()
        .id("status-composer-text")
        .flex_1()
        .px(px(theme.spacing.s6))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(
            div()
                .flex()
                .justify_center()
                .text_size(px(32.0))
                .line_height(px(40.0))
                .font_weight(match composer_font_value(composer.font) {
                    3 => FontWeight::SEMIBOLD,
                    _ => FontWeight::NORMAL,
                })
                .text_color(if empty { COMPOSER_HINT.gpui() } else { STAGE_INK.gpui() })
                .child(if empty { hint } else { composer.draft.clone() }),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, StatusAction::FocusField(Field::ComposerText), cx);
        }));
    node.apply(field)
}

/// The staged photo or video on the black stage: the
/// decoded preview fitted to the stage, a play disc over
/// a video.
fn composer_media_stage(props: &StatusProps<'_>) -> Div {
    let theme = props.theme;
    let Some(staged) = props.state.composer.as_ref().and_then(|c| c.staged.as_ref()) else {
        return div().flex_1();
    };
    if let Some(source) = &staged.image {
        crate::asset_cache::touch(source, crate::asset_cache::ImageClass::Media);
    }
    let mut stage = div().relative().flex_1().flex().items_center().justify_center();
    match &staged.image {
        Some(source) => {
            stage = stage.child(
                img(source.clone())
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            );
        }
        None => {
            stage = stage.child(icons::element(
                if staged.video { Icon::Video } else { Icon::Image },
                icons::SIZE_DISPLAY,
                STAGE_INK_SECONDARY,
                false,
            ));
        }
    }
    if staged.video {
        stage = stage.child(
            div()
                .size(px(68.0))
                .rounded_full()
                .bg(PLAY_DISC.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element(Icon::Play, icons::SIZE_LARGE, STAGE_INK, false)),
        );
    }
    let _ = theme;
    stage
}

/// The caption pill over the media stage, above the
/// bottom bar: dark translucent, centred text. The
/// staged file's chip rides under the top bar at the
/// left, with its remove action.
fn composer_caption<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let Some(composer) = &props.state.composer else {
        return div();
    };
    let hint = s("updates.caption_hint", props.locale).to_owned();
    let node = a11y::text_input(hint.clone(), composer.draft.clone(), hint.clone());
    let empty = composer.draft.is_empty();
    let pill = div()
        .id("status-composer-caption")
        .w(px((props.width - 160.0).clamp(0.0, 560.0)))
        .h(px(46.0))
        .px(px(theme.spacing.s5))
        .rounded(px(23.0))
        .bg(CAPTION_FILL.gpui())
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(
            div()
                .overflow_hidden()
                .truncate()
                .text_size(px(15.0))
                .text_color(if empty { CAPTION_HINT.gpui() } else { STAGE_INK.gpui() })
                .child(if empty { hint } else { composer.draft.clone() }),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, StatusAction::FocusField(Field::ComposerCaption), cx);
        }));
    let mut column =
        div().flex().flex_col().items_center().gap(px(theme.spacing.s3)).pb(px(theme.spacing.s2));
    if let Some(staged) = &composer.staged {
        column = column.child(
            div()
                .h(px(32.0))
                .pl(px(theme.spacing.s3))
                .pr(px(theme.spacing.s1))
                .rounded(px(theme.radius.panel))
                .bg(CAPTION_FILL.gpui())
                .flex()
                .items_center()
                .gap(px(theme.spacing.s2))
                .child(
                    div()
                        .text_size(px(theme.type_scale.caption))
                        .child(format!("{} · {}", staged.name, staged.size_label)),
                )
                .child(stage_button(
                    "status-composer-unstage",
                    Icon::X,
                    s("common.remove", props.locale).to_owned(),
                    STAGE_INK,
                    false,
                    StatusAction::RemoveStaged,
                    cx,
                    on_action,
                )),
        );
    }
    column.child(node.apply(pill))
}

/// The stage notice: the inline error pill, or the
/// posting line while a post is in flight.
fn composer_notice(props: &StatusProps<'_>) -> Div {
    let theme = props.theme;
    let Some(composer) = &props.state.composer else {
        return div();
    };
    let mut notice = div().h(px(40.0)).flex().items_center().justify_center();
    if let Some(error) = &composer.error {
        notice = notice.child(
            div()
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s2))
                .rounded(px(17.0))
                .bg(NOTICE_FILL.gpui())
                .text_size(px(theme.type_scale.caption))
                .child(error.clone()),
        );
    } else if composer.posting {
        notice = notice.child(
            div()
                .text_size(px(theme.type_scale.caption))
                .child(s("updates.posting", props.locale).to_owned()),
        );
    }
    notice
}

/// The bottom bar: the audience pill at the left (opens
/// the Status privacy sheet) and the green send FAB at
/// the right, dimmed while there is nothing to post.
fn composer_bottom_bar<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let Some(composer) = &props.state.composer else {
        return div();
    };
    let label = props.audience.pill_label(props.locale);
    let node = a11y::button(format!("{}: {}", s("updates.audience", props.locale), label));
    let pill = div()
        .id("status-composer-audience")
        .h(px(40.0))
        .px(px(theme.spacing.s3))
        .rounded(px(20.0))
        .bg(Color::with_alpha(0x00_0000, 150).gpui())
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2))
        .cursor_pointer()
        .child(icons::element(Icon::Person, icons::SIZE_ROW, STAGE_INK, false))
        .child(div().text_size(px(theme.type_scale.body2)).child(label))
        .child(icons::element(Icon::ChevronDown, icons::SIZE_ROW, STAGE_INK, false))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, StatusAction::OpenAudienceSheet, cx);
        }));
    let ready = composer.ready();
    let payload = match &composer.staged {
        Some(staged) => PostPayload::Media {
            name: staged.name.clone(),
            video: staged.video,
            caption: composer.draft.trim().to_owned(),
        },
        None => PostPayload::Text {
            body: composer.draft.trim().to_owned(),
            background_argb: composer_bg_argb(composer.background),
            font: composer_font_value(composer.font),
        },
    };
    let send_node =
        a11y::button(s("updates.send_status", props.locale).to_owned()).with_disabled(!ready);
    let mut fab = div()
        .id("status-composer-send")
        .size(px(SEND_FAB))
        .flex_none()
        .rounded_full()
        .bg(if ready {
            colors.accent.gpui()
        } else {
            colors.accent.mix(Color::opaque(0x00_0000), 0.55).gpui()
        })
        .flex()
        .items_center()
        .justify_center()
        .child(icons::element(Icon::Send, icons::SIZE_CONTROL, STAGE_INK, false));
    if ready {
        fab = fab.cursor_pointer().on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, StatusAction::PostStatus(payload.clone()), cx);
        }));
    }
    div()
        .h(px(76.0))
        .px(px(theme.spacing.s5))
        .flex()
        .items_center()
        .child(node.apply(pill))
        .child(div().flex_1())
        .child(send_node.apply(fab))
}

/// The emoji picker sheet: a bottom panel with the search
/// field, the category tabs and the grid. A pick appends
/// to the draft. The caller supplies the catalog; while
/// the query rests empty the standing tab paints, a query
/// searches the whole catalog.
fn emoji_sheet<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let Some(composer) = &props.state.composer else {
        return div();
    };
    let query = composer.emoji_query.trim().to_lowercase();
    let matches: Vec<&EmojiEntry> = props
        .emoji
        .iter()
        .filter(|entry| {
            // The egui `matches`: the glyph itself, or
            // every query word landing inside some keyword.
            query.is_empty()
                || entry.glyph.contains(&query)
                || query.split_whitespace().all(|word| {
                    entry.keywords.split_whitespace().any(|keyword| keyword.contains(word))
                })
        })
        .collect();
    let tabs: Vec<AnyElement> = props
        .emoji_tabs
        .iter()
        .enumerate()
        .map(|(index, label)| {
            let selected = composer.emoji_tab == index;
            let node = a11y::tab(label.clone(), selected, index + 1, props.emoji_tabs.len());
            let tab = div()
                .id(("status-emoji-tab", index))
                .min_h(px(36.0))
                .px(px(theme.spacing.s3))
                .rounded_full()
                .flex()
                .items_center()
                .cursor_pointer()
                .when(selected, |tab| tab.bg(colors.bg_search.gpui()))
                .text_size(px(theme.type_scale.body2))
                .text_color(if selected {
                    colors.text_primary.gpui()
                } else {
                    colors.text_secondary.gpui()
                })
                .child(label.clone())
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, StatusAction::EmojiTab(index), cx);
                }));
            node.apply(tab).into_any_element()
        })
        .collect();
    let cells: Vec<AnyElement> = matches
        .into_iter()
        .enumerate()
        .map(|(index, entry)| {
            let glyph = entry.glyph.clone();
            let node = a11y::button(glyph.clone());
            let cell = div()
                .id(("status-emoji-cell", index))
                .size(px(40.0))
                .flex_none()
                .rounded(px(theme.radius.micro))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_search.gpui()))
                .text_size(px(22.0))
                .child(glyph.clone())
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, StatusAction::PickEmoji(glyph.clone()), cx);
                }));
            node.apply(cell).into_any_element()
        })
        .collect();
    let mut sheet = div()
        .absolute()
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .h(px(340.0_f32.min(props.height * 0.55)))
        .rounded(px(theme.radius.panel))
        .bg(colors.bg_panel.gpui())
        .text_color(colors.text_primary.gpui())
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s2))
        .py(px(theme.spacing.s3))
        .child(search_pill(
            theme,
            props.locale,
            "status-emoji-search",
            &composer.emoji_query,
            "updates.search_hint",
            Field::EmojiSearch,
            cx,
            on_action,
        ))
        .child(
            div()
                .px(px(theme.spacing.s4))
                .flex()
                .gap(px(theme.spacing.s1))
                .overflow_hidden()
                .children(tabs),
        );
    if cells.is_empty() {
        sheet = sheet.child(
            div()
                .px(px(theme.spacing.s4))
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(s("search.no_results", props.locale).to_owned()),
        );
    } else {
        sheet = sheet.child(
            div()
                .id("status-emoji-grid")
                .flex_1()
                .overflow_y_scroll()
                .px(px(theme.spacing.s4))
                .flex()
                .flex_wrap()
                .gap(px(theme.spacing.half))
                .children(cells),
        );
    }
    sheet
}

/// The Status privacy sheet over the composer: the radio
/// audiences with their Edit sublines, then the
/// cross-post section with the Instagram story toggle.
/// Writes go through the same actions as the panel page.
/// The dim behind the sheet closes it.
fn privacy_sheet<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let width = (props.width - 32.0).clamp(0.0, 460.0);
    let node = a11y::dialog(s("updates.status_privacy", props.locale).to_owned());
    let sheet = div()
        .id("status-privacy-sheet")
        .w(px(width))
        .max_h(px(props.height * 0.85))
        .rounded(px(theme.radius.panel))
        .bg(colors.bg_panel.gpui())
        .text_color(colors.text_primary.gpui())
        .flex()
        .flex_col()
        .py(px(theme.spacing.s3))
        .child(
            div()
                .px(px(theme.spacing.s5))
                .flex()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .text_size(px(19.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(s("updates.status_privacy", props.locale).to_owned()),
                )
                .child(icon_button(
                    theme,
                    "status-privacy-sheet-close",
                    Icon::X,
                    s("common.close", props.locale).to_owned(),
                    colors.text_primary,
                    false,
                    StatusAction::CloseSheet,
                    cx,
                    on_action,
                )),
        )
        .child(
            div()
                .px(px(theme.spacing.s5))
                .pb(px(theme.spacing.s2))
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(s("privacy.status_privacy_caption", props.locale).to_owned()),
        )
        .child(
            div()
                .id("status-privacy-sheet-scroll")
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .children(audience_rows(props, cx, on_action))
                .child(
                    div()
                        .px(px(theme.spacing.s4))
                        .pt(px(theme.spacing.s3))
                        .pb(px(theme.spacing.s1))
                        .text_size(px(theme.type_scale.body2))
                        .text_color(colors.text_secondary.gpui())
                        .child(s("privacy.status_cross_post_caption", props.locale).to_owned()),
                )
                .child(instagram_row(props, cx, on_action))
                .child(
                    div()
                        .px(px(theme.spacing.s4))
                        .pt(px(theme.spacing.s2))
                        .text_size(px(theme.type_scale.body2))
                        .line_height(px(theme.type_scale.leading_body2))
                        .text_color(colors.text_secondary.gpui())
                        .child(s("privacy.status_privacy_footnote", props.locale).to_owned()),
                ),
        )
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(|_this, _event, _window, cx| cx.stop_propagation()),
        );
    div()
        .id("status-privacy-sheet-dim")
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .bg(SHEET_DIM.gpui())
        .flex()
        .items_center()
        .justify_center()
        .child(node.apply(sheet))
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |this, _event, _window, cx| {
                on_action(this, StatusAction::CloseSheet, cx);
            }),
        )
}

/// The Instagram story toggle row in the composer sheet.
fn instagram_row<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let on = props.audience.share_instagram;
    let label = s("updates.instagram_story", props.locale).to_owned();
    let node = a11y::switch(label.clone(), on);
    let row = div()
        .id("status-instagram-story")
        .h(px(52.0))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body))
                .child(label),
        )
        .child(switch(theme, on))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, StatusAction::ToggleCrossPost { facebook: false, on: !on }, cx);
        }));
    node.apply(row)
}

/// The exclusion / inclusion contact picker over the
/// composer: title, search, the selected chips, the
/// checkbox rows with avatars, and the footer with the
/// selected count and the green confirm FAB. Confirm
/// writes the audience; back discards the draft.
fn composer_picker<T: 'static>(
    props: &StatusProps<'_>,
    cx: &mut Context<T>,
    on_action: StatusHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let Some(picker) = &props.state.picker else {
        return div();
    };
    div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .bg(colors.bg_panel.gpui())
        .text_color(colors.text_primary.gpui())
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(theme.layout.header))
                .px(px(theme.spacing.s2))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s1))
                .child(icon_button(
                    theme,
                    "status-composer-picker-back",
                    Icon::ChevronLeft,
                    s("common.back", props.locale).to_owned(),
                    colors.text_primary,
                    false,
                    StatusAction::PickerBack,
                    cx,
                    on_action,
                ))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(19.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(s(picker.mode.label_key(), props.locale).to_owned()),
                ),
        )
        .child(search_pill(
            theme,
            props.locale,
            "status-composer-picker-search",
            &picker.query,
            "updates.picker_search",
            Field::PickerSearch,
            cx,
            on_action,
        ))
        .child(picker_chips(props, cx, on_action))
        .child(
            div()
                .id("status-composer-picker-scroll")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .py(px(theme.spacing.s2))
                .children(picker_rows(props, cx, on_action)),
        )
        .child(picker_footer(props, cx, on_action))
}

// ----------------------------------------------------------------
// Tests
// ----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, author: &str, posted_at: i64, viewed: bool, muted: bool) -> StatusItem {
        StatusItem {
            id: id.to_owned(),
            author_id: author.to_owned(),
            author_name: author.to_owned(),
            author_photo: None,
            kind: StatusKind::Text {
                body: "hello".to_owned(),
                background_argb: Some(0xFF00_A884),
                font: 0,
            },
            posted_at,
            viewed,
            muted,
            viewers: Vec::new(),
            reactions: Vec::new(),
            my_reaction: None,
        }
    }

    #[test]
    fn palette_and_font_cycles_wrap() {
        assert_eq!(composer_bg_argb(0), 0xFF00_A884);
        assert_eq!(composer_bg_argb(COMPOSER_BG_ARGB.len()), composer_bg_argb(0));
        assert_eq!(composer_font_value(0), 0);
        assert_eq!(composer_font_value(COMPOSER_FONTS.len()), 0);
        let fonts: Vec<u8> = (0..COMPOSER_FONTS.len()).map(composer_font_value).collect();
        assert_eq!(fonts, vec![0, 3, 2, 7]);
        assert_eq!(argb_color(0xFF00_A884).hex, 0x00_A884);
    }

    #[test]
    fn string_tables_are_sorted_paired_and_not_in_the_central_catalog() {
        for table in [EN, ID] {
            assert!(table.windows(2).all(|pair| pair[0].0 < pair[1].0));
        }
        assert_eq!(EN.len(), ID.len());
        for ((en_key, _), (id_key, _)) in EN.iter().zip(ID.iter()) {
            assert_eq!(en_key, id_key);
            assert!(i18n::try_t(en_key, Locale::En).is_none(), "{en_key} in central catalog");
        }
        assert_eq!(s("updates.hidden", Locale::En), "Hidden");
        assert_eq!(s("updates.title", Locale::Id), "Status");
        assert_eq!(sf("updates.age_today", Locale::En, "time", "14:31"), "Today at 14:31");
        assert_eq!(s("updates.nope", Locale::En), "updates.nope");
    }

    #[test]
    fn feed_groups_recent_viewed_muted_newest_first() {
        let now = 1_000_000;
        let feed = vec![
            item("1", "Alya", now - 300, true, false),
            item("2", "Alya", now - 100, false, false),
            item("3", "Bima", now - 50, true, false),
            item("4", "Citra", now - 10, false, true),
            item("5", "Dodi", now - LIFETIME_SECS - 1, false, false),
        ];
        let rows = feed_rows(&feed, now);
        assert_eq!(rows.len(), 3);
        // Newest author first, whatever the section.
        assert_eq!(rows[0].author_id, "Citra");
        assert_eq!(rows[0].section(), FeedSection::Muted);
        let alya = rows.iter().find(|row| row.author_id == "Alya").unwrap();
        assert_eq!(alya.section(), FeedSection::Recent);
        assert_eq!(alya.segments, vec![true, false]);
        assert_eq!(alya.open_index, 1);
        assert_eq!(alya.unviewed, 1);
        let bima = rows.iter().find(|row| row.author_id == "Bima").unwrap();
        assert_eq!(bima.section(), FeedSection::Viewed);
        assert_eq!(bima.open_index, 0);
        assert!(has_unviewed(&feed, now));
        let quiet = vec![item("9", "Citra", now - 10, false, true)];
        assert!(!has_unviewed(&quiet, now));
    }

    #[test]
    fn run_is_oldest_first_and_expired_items_leave() {
        let now = 1_000_000;
        let feed = vec![
            item("2", "Alya", now - 100, false, false),
            item("1", "Alya", now - 300, true, false),
            item("3", "Bima", now - 50, false, false),
            item("0", "Alya", now - LIFETIME_SECS, false, false),
        ];
        let run = status_run(&feed, Some("Alya"), now);
        let ids: Vec<&str> = run.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids, vec!["1", "2"]);
        assert!(!item("x", "A", now - LIFETIME_SECS, false, false).is_live(now));
        assert!(item("x", "A", now - LIFETIME_SECS + 1, false, false).is_live(now));
    }

    #[test]
    fn age_label_reads_today_yesterday_or_the_clock() {
        // 2026-12-10 14:31 at UTC+8.
        let posted = 1_796_900_000;
        let time = fmt_time(posted, 480);
        assert_eq!(age_label(posted + 3600, posted, 480, Locale::En), format!("Today at {time}"));
        assert_eq!(
            age_label(posted + 86_400, posted, 480, Locale::En),
            format!("Yesterday at {time}")
        );
        assert_eq!(age_label(posted + 3 * 86_400, posted, 480, Locale::En), time);
        assert_eq!(fmt_time(0, 0), "00:00");
        assert_eq!(fmt_time(0, 480), "08:00");
        assert_eq!(fmt_time(-60, 0), "23:59");
    }

    #[test]
    fn my_subtitle_is_the_newest_time_or_the_add_prompt() {
        let now = 1_796_900_000;
        assert_eq!(my_status_subtitle(&[], now, 480, Locale::En), "Tap to add a status update");
        let mine = vec![item("1", "Me", now - 60, false, false)];
        assert!(my_status_subtitle(&mine, now, 480, Locale::En).starts_with("Today at "));
        let expired = vec![item("1", "Me", now - LIFETIME_SECS - 1, false, false)];
        assert_eq!(
            my_status_subtitle(&expired, now, 480, Locale::En),
            "Tap to add a status update"
        );
    }

    #[test]
    fn ring_and_segment_geometry() {
        assert!(ring_segments(0).is_empty());
        let one = ring_segments(1);
        assert_eq!(one.len(), 1);
        assert!((one[0].1 - 352.0).abs() < 0.01);
        let three = ring_segments(3);
        assert_eq!(three.len(), 3);
        assert!((three[0].0 + 87.0).abs() < 0.01);
        assert!((three[1].0 - three[0].0 - 120.0).abs() < 0.01);
        assert_eq!(segment_fill(0, 1, 0.5), 1.0);
        assert_eq!(segment_fill(1, 1, 0.5), 0.5);
        assert_eq!(segment_fill(2, 1, 0.5), 0.0);
        assert_eq!(segment_fill(1, 1, f32::NAN), 0.0);
        assert_eq!(item_progress(2.5, 5.0), 0.5);
        assert_eq!(item_progress(99.0, 5.0), 1.0);
        assert_eq!(item_progress(1.0, 0.0), 1.0);
    }

    #[test]
    fn viewer_step_clamps_and_first_replays() {
        assert_eq!(viewer_step_target(0, 3, -1), (0, true));
        assert_eq!(viewer_step_target(0, 3, 1), (1, false));
        assert_eq!(viewer_step_target(2, 3, 1), (2, false));
        assert_eq!(viewer_step_target(2, 3, -1), (1, false));
        assert_eq!(viewer_step_target(0, 0, 1), (0, false));
    }

    #[test]
    fn audience_arithmetic_and_labels() {
        let contacts: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        assert_eq!(recipients_for(AudienceMode::Contacts, &[], &contacts), contacts);
        assert_eq!(
            recipients_for(AudienceMode::Except, &["b".to_owned()], &contacts),
            vec!["a".to_owned(), "c".to_owned()]
        );
        assert_eq!(
            recipients_for(
                AudienceMode::ShareWith,
                &["c".to_owned(), "a".to_owned(), "c".to_owned()],
                &contacts
            ),
            vec!["c".to_owned(), "a".to_owned()]
        );
        assert_eq!(AudienceMode::from_wire("close_friends"), AudienceMode::CloseFriends);
        assert_eq!(AudienceMode::from_wire("nope"), AudienceMode::Contacts);
        let record = AudienceRecord {
            mode: AudienceMode::Except,
            list: vec!["b".to_owned()],
            ..AudienceRecord::default()
        };
        assert_eq!(record.pill_label(Locale::En), "My contacts except (1)");
        assert_eq!(record.summary_label(Locale::En), "1 contacts excluded");
        assert_eq!(AudienceRecord::default().pill_label(Locale::En), "My contacts");
    }

    #[test]
    fn preview_reads_text_caption_or_kind_label() {
        let mut photo = item("1", "Alya", 0, false, false);
        photo.kind = StatusKind::Photo {
            image: None,
            caption: "  sunset ".to_owned(),
            fetch: MediaFetch::Ready,
        };
        assert_eq!(photo.preview(Locale::En), "sunset");
        photo.kind =
            StatusKind::Photo { image: None, caption: String::new(), fetch: MediaFetch::Loading };
        assert_eq!(photo.preview(Locale::En), "Photo");
        let mut voice = item("2", "Alya", 0, false, false);
        voice.kind = StatusKind::Voice { seconds: 12 };
        assert_eq!(voice.preview(Locale::En), "Voice message");
        assert_eq!(voice.view_seconds(), VIEW_SECONDS);
        let mut video = item("3", "Alya", 0, false, false);
        video.kind = StatusKind::Video {
            poster: None,
            caption: String::new(),
            seconds: 42,
            fetch: MediaFetch::Ready,
            playback: None,
        };
        assert_eq!(video.view_seconds(), 42.0);
        assert_eq!(reactions_summary(&[("❤️".to_owned(), 2), ("😂".to_owned(), 0)]), "❤️ 2");
    }

    #[test]
    fn panel_actions_settle_locally_and_hand_back_backend_work() {
        let mut state = StatusState::new();
        assert!(state.apply(&StatusAction::ToggleCreateMenu, Locale::En));
        assert!(state.create_menu_open);
        assert!(state.apply(&StatusAction::ToggleKebab, Locale::En));
        assert!(!state.create_menu_open && state.kebab_open);
        assert!(state.apply(&StatusAction::OpenPrivacy, Locale::En));
        assert_eq!(state.page, Page::Privacy);
        assert!(
            !state.apply(&StatusAction::SelectAudience { mode: AudienceMode::Except }, Locale::En)
        );
        assert!(
            !state.apply(&StatusAction::ToggleCrossPost { facebook: true, on: true }, Locale::En)
        );
        assert!(state.apply(&StatusAction::BackToFeed, Locale::En));
        assert_eq!(state.page, Page::Feed);
        assert!(state.apply(&StatusAction::ToggleMutedSection, Locale::En));
        assert!(state.muted_expanded);
        assert!(!state.apply(&StatusAction::RetryFeed, Locale::En));
        assert!(!state.apply(&StatusAction::CreateMedia, Locale::En));
        // Viewer menu rows close the menu here and hand
        // the backend half back: forward opens the
        // caller's picker, download dispatches its save.
        assert!(!state.apply(
            &StatusAction::OpenAuthor { author_id: "Alya".to_owned(), open_index: 0 },
            Locale::En
        ));
        assert!(state.apply(&StatusAction::ToggleViewerMenu, Locale::En));
        assert!(state.viewer.as_ref().is_some_and(|viewer| viewer.menu_open));
        assert!(!state.apply(&StatusAction::Forward { id: "1".to_owned() }, Locale::En));
        assert!(state.viewer.as_ref().is_some_and(|viewer| !viewer.menu_open));
        assert!(state.apply(&StatusAction::ToggleViewerMenu, Locale::En));
        assert!(!state.apply(&StatusAction::Download { id: "1".to_owned() }, Locale::En));
        assert!(state.viewer.as_ref().is_some_and(|viewer| !viewer.menu_open));
    }

    #[test]
    fn my_row_split_badge_composer_body_viewer() {
        let mut state = StatusState::new();
        assert!(state.apply(&StatusAction::MyStatusRow { has_mine: false }, Locale::En));
        assert!(state.composer.is_some());
        state.close_composer();
        assert!(!state.apply(&StatusAction::MyStatusRow { has_mine: true }, Locale::En));
        assert!(state.viewer.as_ref().is_some_and(|viewer| viewer.mine));
        assert!(state.apply(&StatusAction::CloseViewer, Locale::En));
        assert!(state.apply(&StatusAction::MyStatusBadge, Locale::En));
        assert!(state.composer.is_some());
    }

    #[test]
    fn portrait_add_card_create_menu_picks_settle() {
        // The portrait Add status card toggles the same
        // create menu the panel header plus opens, and
        // the portrait section paints it while it stands
        // open. Each pick closes it: media hands the file
        // pick to the caller, text opens the composer.
        let mut state = StatusState::new();
        assert!(state.apply(&StatusAction::ToggleCreateMenu, Locale::En));
        assert!(state.create_menu_open);
        assert!(!state.apply(&StatusAction::CreateMedia, Locale::En));
        assert!(!state.create_menu_open);
        assert!(state.composer.is_none());
        assert!(state.apply(&StatusAction::ToggleCreateMenu, Locale::En));
        assert!(state.create_menu_open);
        assert!(state.apply(&StatusAction::CreateText, Locale::En));
        assert!(!state.create_menu_open);
        assert!(state.composer.is_some());
        // Toggling the card again dismisses an open menu
        // without opening anything behind it.
        state.close_composer();
        assert!(state.apply(&StatusAction::ToggleCreateMenu, Locale::En));
        assert!(state.apply(&StatusAction::ToggleCreateMenu, Locale::En));
        assert!(!state.create_menu_open);
        assert!(state.composer.is_none());
    }

    #[test]
    fn video_transport_actions_hand_back_to_the_player_owner() {
        let mut state = StatusState::new();
        for action in [
            StatusAction::VideoTogglePlay,
            StatusAction::VideoSeek(3.5),
            StatusAction::VideoToggleMute,
            StatusAction::VideoToggleFullscreen,
        ] {
            assert!(!state.apply(&action, Locale::En), "{action:?}");
        }
    }

    #[test]
    fn viewer_clock_pauses_steps_and_closes_at_the_end() {
        let mut state = StatusState::new();
        assert!(!state.apply(
            &StatusAction::OpenAuthor { author_id: "Alya".to_owned(), open_index: 0 },
            Locale::En
        ));
        assert_eq!(state.tick_viewer(2.0, 2, VIEW_SECONDS), ViewerTick::Playing);
        // Hold freezes the reading.
        assert!(state.apply(&StatusAction::ViewerHold(true), Locale::En));
        assert_eq!(state.tick_viewer(99.0, 2, VIEW_SECONDS), ViewerTick::Playing);
        assert!(state.apply(&StatusAction::ViewerHold(false), Locale::En));
        assert_eq!(state.tick_viewer(3.0, 2, VIEW_SECONDS), ViewerTick::Advanced(1));
        assert_eq!(state.viewer.as_ref().unwrap().elapsed_secs, 0.0);
        // Tap back, then back on the first item replays it.
        assert!(state.apply(&StatusAction::ViewerStageTap { back: true, run_len: 2 }, Locale::En));
        assert_eq!(state.viewer.as_ref().unwrap().index, 0);
        assert_eq!(state.tick_viewer(2.0, 2, VIEW_SECONDS), ViewerTick::Playing);
        assert!(state.apply(&StatusAction::ViewerStageTap { back: true, run_len: 2 }, Locale::En));
        assert_eq!(state.viewer.as_ref().unwrap().elapsed_secs, 0.0);
        // Reply focus pauses; the run then plays out closed.
        state.set_reply_focused(true);
        assert_eq!(state.tick_viewer(99.0, 2, VIEW_SECONDS), ViewerTick::Playing);
        state.set_reply_focused(false);
        assert_eq!(state.tick_viewer(5.0, 2, VIEW_SECONDS), ViewerTick::Advanced(1));
        assert_eq!(state.tick_viewer(5.0, 2, VIEW_SECONDS), ViewerTick::Closed);
        assert!(state.viewer.is_none());
        assert_eq!(state.tick_viewer(1.0, 0, VIEW_SECONDS), ViewerTick::Closed);
    }

    #[test]
    fn viewer_reply_reaction_and_delete_guards() {
        let mut state = StatusState::new();
        state.apply(
            &StatusAction::OpenAuthor { author_id: "Alya".to_owned(), open_index: 0 },
            Locale::En,
        );
        // Empty reply is eaten; a real one hands back once.
        assert!(state.apply(
            &StatusAction::SendReply {
                id: "1".to_owned(),
                author_id: "Alya".to_owned(),
                text: "  ".to_owned(),
            },
            Locale::En
        ));
        let send = StatusAction::SendReply {
            id: "1".to_owned(),
            author_id: "Alya".to_owned(),
            text: "nice".to_owned(),
        };
        assert!(!state.apply(&send, Locale::En));
        assert!(state.apply(&send, Locale::En));
        state.note_reply_failed("offline".to_owned());
        assert_eq!(state.viewer.as_ref().unwrap().error.as_deref(), Some("offline"));
        assert!(!state.apply(&send, Locale::En));
        state.set_reply("nice".to_owned());
        state.note_reply_sent();
        assert!(state.viewer.as_ref().unwrap().reply.is_empty());
        assert!(!state.apply(
            &StatusAction::ReactHeart {
                id: "1".to_owned(),
                author_id: "Alya".to_owned(),
                active: false,
            },
            Locale::En
        ));
        // Delete: ask lands the confirm, confirm hands back
        // once, settle shrinks or closes the viewer.
        assert!(state.apply(&StatusAction::AskDelete { id: "1".to_owned() }, Locale::En));
        assert_eq!(state.delete_confirm.as_deref(), Some("1"));
        assert!(state.apply(&StatusAction::CancelDelete, Locale::En));
        assert!(state.delete_confirm.is_none());
        state.apply(&StatusAction::AskDelete { id: "1".to_owned() }, Locale::En);
        let confirm = StatusAction::ConfirmDelete { id: "1".to_owned() };
        assert!(!state.apply(&confirm, Locale::En));
        assert!(state.apply(&confirm, Locale::En));
        state.note_delete_settled(0, None);
        assert!(state.viewer.is_none());
        // My own run takes no reply and no heart: both
        // taps are eaten here, never handed to the caller.
        state.apply(&StatusAction::MyStatusRow { has_mine: true }, Locale::En);
        assert!(state.apply(
            &StatusAction::SendReply {
                id: "1".to_owned(),
                author_id: String::new(),
                text: "nice".to_owned(),
            },
            Locale::En
        ));
        assert!(!state.viewer.as_ref().unwrap().sending_reply);
        assert!(state.apply(
            &StatusAction::ReactHeart {
                id: "1".to_owned(),
                author_id: String::new(),
                active: false,
            },
            Locale::En
        ));
    }

    #[test]
    fn composer_tools_sheets_and_post_guard() {
        let mut state = StatusState::new();
        assert!(state.apply(&StatusAction::CreateText, Locale::En));
        // Empty post lands the catalog error and stays.
        let empty = StatusAction::PostStatus(PostPayload::Text {
            body: "  ".to_owned(),
            background_argb: composer_bg_argb(0),
            font: 0,
        });
        assert!(state.apply(&empty, Locale::En));
        assert_eq!(state.composer.as_ref().unwrap().error.as_deref(), Some("Type a status first."));
        assert!(state.apply(&StatusAction::CycleBackground, Locale::En));
        assert_eq!(state.composer.as_ref().unwrap().background, 1);
        assert!(state.apply(&StatusAction::CycleFont, Locale::En));
        assert_eq!(state.composer.as_ref().unwrap().font, 1);
        assert!(state.apply(&StatusAction::ToggleEmojiSheet, Locale::En));
        assert!(state.apply(&StatusAction::PickEmoji("😂".to_owned()), Locale::En));
        assert_eq!(state.composer.as_ref().unwrap().draft, "😂");
        assert!(state.composer.as_ref().unwrap().ready());
        // Escape peels the emoji sheet before the composer.
        assert!(state.escape());
        assert!(state.composer.is_some());
        assert!(!state.composer.as_ref().unwrap().emoji_open);
        let post = StatusAction::PostStatus(PostPayload::Text {
            body: "😂".to_owned(),
            background_argb: composer_bg_argb(1),
            font: composer_font_value(1),
        });
        assert!(!state.apply(&post, Locale::En));
        // Posting eats a second post, a close and a media pick.
        assert!(state.apply(&post, Locale::En));
        assert!(state.apply(&StatusAction::CloseComposer, Locale::En));
        assert!(state.apply(&StatusAction::CreateMedia, Locale::En));
        // The stage rests while posting: tools, the staged
        // chip and the audience pill mutate nothing.
        assert!(state.apply(&StatusAction::CycleBackground, Locale::En));
        assert!(state.apply(&StatusAction::CycleFont, Locale::En));
        assert!(state.apply(&StatusAction::ToggleEmojiSheet, Locale::En));
        assert!(state.apply(&StatusAction::RemoveStaged, Locale::En));
        assert!(state.apply(&StatusAction::OpenAudienceSheet, Locale::En));
        let composer = state.composer.as_ref().unwrap();
        assert_eq!(composer.background, 1);
        assert_eq!(composer.font, 1);
        assert!(!composer.emoji_open);
        assert!(!composer.privacy_open);
        assert!(!state.open_media_composer(StagedMedia {
            name: "a.jpg".to_owned(),
            size_label: "1 MB".to_owned(),
            video: false,
            image: None,
        }));
        state.note_post_failed("offline".to_owned());
        assert!(!state.composer.as_ref().unwrap().posting);
        assert!(state.open_media_composer(StagedMedia {
            name: "a.jpg".to_owned(),
            size_label: "1 MB".to_owned(),
            video: false,
            image: None,
        }));
        assert!(state.composer.as_ref().unwrap().ready());
        assert!(state.apply(&StatusAction::RemoveStaged, Locale::En));
        state.note_posted();
        assert!(state.composer.is_none());
    }

    #[test]
    fn picker_draft_discards_on_back_and_confirms_once() {
        let mut state = StatusState::new();
        state.apply(&StatusAction::OpenPrivacy, Locale::En);
        assert!(state.apply(
            &StatusAction::EditAudience { mode: AudienceMode::Except, list: vec!["b".to_owned()] },
            Locale::En
        ));
        assert_eq!(state.picker.as_ref().unwrap().origin, PickerOrigin::Panel);
        assert!(state.apply(&StatusAction::PickerToggle { id: "a".to_owned() }, Locale::En));
        assert!(state.apply(&StatusAction::PickerToggle { id: "b".to_owned() }, Locale::En));
        assert_eq!(state.picker.as_ref().unwrap().draft, vec!["a".to_owned()]);
        assert!(state.apply(&StatusAction::PickerBack, Locale::En));
        assert!(state.picker.is_none());
        // From the composer sheet the origin follows.
        state.apply(&StatusAction::CreateText, Locale::En);
        state.apply(&StatusAction::OpenAudienceSheet, Locale::En);
        state.apply(
            &StatusAction::EditAudience { mode: AudienceMode::ShareWith, list: Vec::new() },
            Locale::En,
        );
        assert_eq!(state.picker.as_ref().unwrap().origin, PickerOrigin::Composer);
        state.apply(&StatusAction::PickerToggle { id: "a".to_owned() }, Locale::En);
        let draft = state.picker.as_ref().unwrap().draft.clone();
        assert!(!state.apply(
            &StatusAction::PickerConfirm { mode: AudienceMode::ShareWith, list: draft },
            Locale::En
        ));
        assert!(state.picker.is_none());
        // Escape peels privacy sheet, then composer.
        assert!(state.escape());
        assert!(state.composer.is_some());
        assert!(state.escape());
        assert!(state.composer.is_none());
        assert!(!state.escape());
    }

    #[test]
    fn parity_picker_chips_keep_picks_the_roster_lost() {
        // The egui composer picker chips every draft pick,
        // naming a pick the roster no longer carries by its
        // masked identifier so it stays removable. The
        // footer counts the whole draft, so a chip list
        // shorter than the draft would strand a pick.
        let contacts = vec![StatusContact {
            id: "628111222333@s.whatsapp.net".to_owned(),
            name: "Alya".to_owned(),
            photo: None,
        }];
        let draft = vec![
            "628111222333@s.whatsapp.net".to_owned(),
            "6281234567890@s.whatsapp.net".to_owned(),
            "123456789012345@lid".to_owned(),
        ];
        assert_eq!(
            picker_chip_entries(&draft, &contacts),
            vec![
                ("628111222333@s.whatsapp.net".to_owned(), "Alya".to_owned()),
                (
                    "6281234567890@s.whatsapp.net".to_owned(),
                    "+628 \u{2022}\u{2022}\u{2022} 7890".to_owned()
                ),
                ("123456789012345@lid".to_owned(), "123 \u{2022}\u{2022}\u{2022} 2345".to_owned()),
            ]
        );
        // The dim behind the privacy sheet closes it
        // through the same action its X sends, the egui
        // sheet rule; the composer itself stands.
        let mut state = StatusState::new();
        state.apply(&StatusAction::CreateText, Locale::En);
        state.apply(&StatusAction::OpenAudienceSheet, Locale::En);
        assert!(state.composer.as_ref().unwrap().privacy_open);
        assert!(state.apply(&StatusAction::CloseSheet, Locale::En));
        assert!(!state.composer.as_ref().unwrap().privacy_open);
    }

    #[test]
    fn refusal_opens_the_composer_with_its_error() {
        let mut state = StatusState::new();
        state.open_composer_error(s("updates.media_kind_error", Locale::En).to_owned());
        assert_eq!(
            state.composer.as_ref().unwrap().error.as_deref(),
            Some("That file is not a photo or a video.")
        );
    }

    #[test]
    fn a11y_nodes_carry_their_state() {
        let radio = a11y::radio("My contacts", true, 1, 4);
        assert_eq!(radio.toggled, Some(TriState::On));
        assert_eq!(radio.position_in_set, Some(1));
        assert_eq!(radio.size_of_set, Some(4));
        let heart = a11y::toggle_button("React", true);
        assert_eq!(heart.toggled, Some(TriState::On));
        let progress = a11y::progress(
            "1 of 3",
            Some(a11y::NumericValue { value: 50.0, min: 0.0, max: 100.0, step: None }),
        );
        assert_eq!(progress.numeric.map(|numeric| numeric.value), Some(50.0));
        let row = a11y::list_item("Alya, Today at 14:31, 1 unviewed", true, 2, 5);
        assert_eq!(row.selected, Some(true));
        assert_eq!(row.position_in_set, Some(2));
    }
}

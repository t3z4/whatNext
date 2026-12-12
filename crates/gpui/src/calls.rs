//! Calls surfaces for the GPUI rewrite, sliced in the
//! WhatsApp native anatomy the settled egui shell already
//! carries (`crates/app/src/panels/calls*.rs` for the panel,
//! `crates/app/src/call_ui.rs` plus its overlay parts for the
//! stage): the 440pt Calls panel (title, kebab with the two
//! call-link doors, the green new-call circle, the search
//! pill, a Favorites section collapsed to three rows over a
//! green outline See all pill, then Recent with grouped
//! rows), the full Favorites page, the portrait slice (big
//! title, search icon unfolding the pill, the All / Missed
//! chip strip, the New call pill), the new-call picker, the
//! call-a-number dialpad dialog, the create and join
//! call-link dialogs with the send-link picker behind them,
//! one peer's history detail page, and the full-window call
//! stage: incoming prompt, outgoing ringing, connecting,
//! the active video grid with the local preview, roster,
//! waiting room, reactions, and the unlabeled control discs
//! (mute, speaker, camera, end, plus hand and add-people on
//! group calls).
//!
//! Discipline, following `media`, `business` and
//! `settings_deep`: pure state the caller entity owns
//! ([`CallsState`], including the one live call), caller
//! data in [`CallsProps`], stateless render helpers that
//! build a fresh element tree each frame, and one
//! [`CallsAction`] per tap through a plain function pointer
//! wired with `Context::listener`. [`CallsState::apply`]
//! settles what this module can settle itself (navigation,
//! search focus, filters, dialpad keys, picker selection,
//! link-kind and approval choices, optimistic control
//! flips) and returns `false` for what only the caller can
//! run (placing or answering a call, backend lookups, link
//! creation and preview, clipboard, sends, deletes), so no
//! tap is silently swallowed. Two cases deserve care:
//!
//! * An optimistic control flip settles the display here
//!   and still returns `false`: the caller sends it, then
//!   settles or fails the queued backup through
//!   [`ActiveCall::settle_control`] /
//!   [`ActiveCall::fail_control`], the egui shell's
//!   per-kind queue discipline.
//! * A guarded submit (link create, link preview, dial
//!   lookup, accept / decline / end while one is already
//!   pending) returns `true` when the guard itself ate the
//!   tap, so a double tap never double-sends.
//!
//! Text entry belongs to the caller's text field: search
//! pills and link fields paint the caller's value and ask
//! for focus with [`CallsAction::FocusField`], they never
//! edit. The dialpad is the one exception, because its
//! keys are buttons this module owns; a pasted number still
//! arrives through the caller writing
//! [`DialState::number`].
//!
//! Wording ports the settled locale catalogs
//! (`crates/app/locales/calls.toml` and its Indonesian
//! twin, plus the handful of shared keys the panel reads).
//! Keys the central i18n catalog already carries resolve
//! through [`crate::i18n`]; the rest are copied verbatim
//! into the local tables below until the catalog grows,
//! never re-translated here. Row order, grouping (same
//! peer, kind, direction and outcome fold into one counted
//! row), the missed subtitle (red Missed label, then the
//! day, relative inside the past week and the calendar
//! date beyond it, never a date at the title line), search matching
//! (name, leading `@`, phone digits), the favorites rule
//! (favorite, unlocked, not a channel), the picker rule
//! (row tap selects, trailing discs dial, Enter dials
//! voice) and the dialpad rules (leading `+` only, fifteen
//! digit ceiling, seven to fifteen to submit) all port the
//! egui surfaces rule for rule.
//!
//! No fake final data anywhere: history, contacts,
//! participants and video frames are caller-supplied, an
//! empty log renders its native empty state with the three
//! action tiles, a fetch in flight renders loading rows
//! and never the empty text, a failure says so with its
//! retry, and a participant with no frame keeps the avatar
//! tile. Favorite, picker and detail rows always carry the
//! video action beside the voice action, the native row
//! anatomy; [`CallsProps::camera_available`] gates only the
//! in-call stage camera disc, and a video tap the caller
//! cannot serve stops honestly there, never as a fake call.
//!
//! Theme, icons, i18n and a11y ride the shared facades:
//! every color is a [`Theme`] token (the only raw values
//! are the stage's white-on-video caption ink, which sits
//! on caller video, not on a themed surface), every glyph
//! is an [`Icon`] through `icons::element` (selected means
//! filled, resting means outline), every string resolves
//! through the locale, and every control carries an
//! [`crate::a11y`] node (toggle discs announce their
//! pressed state, chips and radios their selected state,
//! rows their position in the set). Hit targets keep the
//! 40pt floor even where the painted disc is smaller.
//!
//! Wiring: `lib.rs` declares the module and the shell
//! holds the state beside the model, feeds it backend
//! events, renders it in place of the old generic Calls
//! panel, and runs its actions against the backend.
//!
//! UNVERIFIED, stated plainly: pixel parity on a real
//! GPU window and the Material glyph family resolution the
//! icons module already flags, and the stage grid
//! against native. The history detail page has
//! no egui counterpart (the egui row click calls back and
//! the opened chat carries the info); it follows the
//! native phone call-info anatomy instead: identity,
//! voice / video / message actions, then that peer's
//! entries newest first. That page is UNVERIFIED against
//! a native frame.

use std::time::{Duration, Instant};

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
/// The caller places the panel; this module never positions
/// itself.
pub const WIDTH: f32 = 440.0;
/// History and favorite row height (the egui list row).
pub const ROW_H: f32 = 64.0;
/// Picker row height (the egui new-call picker).
pub const PICKER_ROW_H: f32 = 44.0;
/// Favorites rows shown before See all (egui
/// `FAVORITES_COLLAPSED`).
pub const FAVORITES_COLLAPSED: usize = 3;
/// Trailing call actions on a favorite row, in native
/// order: video beside voice, never voice alone.
pub const FAVORITE_CALL_KINDS: [CallKind; 2] = [CallKind::Video, CallKind::Voice];
/// In-call control disc diameter (egui `CALL_DISC`).
pub const DISC: f32 = 56.0;
/// Stage identity avatar diameter (egui
/// `STAGE_AVATAR_RADIUS` doubled).
pub const STAGE_AVATAR: f32 = 96.0;
/// Widest the stage column grows (egui `STAGE_MAX_WIDTH`).
pub const STAGE_MAX_WIDTH: f32 = 720.0;
/// Empty-state action tile edge at full scale (the measured
/// 120pt tile; narrower panes shrink it, never clip it).
pub const TILE: f32 = 120.0;
/// The E.164 ceiling in digits: the dialpad stops taking
/// digits there, and a pasted number past it cannot submit.
pub const MAX_PHONE_DIGITS: usize = 15;
/// Roster rows painted before the more line (the egui
/// stage shows six).
pub const ROSTER_SHOWN: usize = 6;
/// Video tiles painted before the overflow tile. The grid
/// shape table covers up to this many; past it the last
/// tile counts the rest instead of shrinking every face.
pub const GRID_TILES: usize = 12;
/// The six call reactions, in the native order (egui
/// `REACTIONS`).
pub const REACTIONS: [&str; 6] =
    ["\u{1f44d}", "\u{2764}\u{fe0f}", "\u{1f602}", "\u{1f62e}", "\u{1f622}", "\u{1f64f}"];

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
    ("call.admit", "Admit"),
    ("call.answered_elsewhere", "Answered on another device"),
    ("call.copy_link", "Copy link"),
    ("call.create_link", "Create a call link"),
    ("call.declined_elsewhere", "Declined on another device"),
    ("call.deny", "Deny"),
    ("call.ended", "Call ended"),
    ("call.everyone_here", "Everyone in the group is already in this call."),
    ("call.incoming", "Incoming call"),
    ("call.incoming_group", "Incoming group call"),
    ("call.incoming_video", "Incoming video call"),
    ("call.incoming_voice", "Incoming voice call"),
    ("call.is_sharing_screen", "is sharing their screen"),
    ("call.join_call", "Join call"),
    ("call.join_link", "Join with a link"),
    ("call.link_created_note", "Anyone with this link can ask to join the call."),
    ("call.link_error_empty", "Paste a call link first."),
    ("call.link_error_failed", "This call link couldn't be opened. Check the link and try again."),
    ("call.link_kind_audio", "Voice call link"),
    ("call.link_kind_video", "Video call link"),
    ("call.link_paste_hint", "Paste a call link"),
    ("call.link_resolving", "Checking link\u{2026}"),
    ("call.link_title", "Call link"),
    ("call.link_waiting_note", "The host will need to let you in."),
    ("call.live_mode_only", "Calls work in live mode and test mode, not in the offline demo."),
    ("call.lower_hand", "Lower hand"),
    ("call.more_people", "more"),
    ("call.open_chat_first", "Open a real chat to start a call."),
    ("call.raise_hand", "Raise hand"),
    ("call.require_approval", "Require approval to join"),
    ("call.ringing", "Ringing\u{2026}"),
    ("call.send_link_via_whatsapp", "Send link via WhatsApp"),
    ("call.share_link", "Share link"),
    ("call.speaker", "Speaker"),
    ("call.unknown_caller", "No caller ID"),
    ("call.video", "Video"),
    ("call.waiting_for_host", "Waiting for the host to let you in\u{2026}"),
    ("call.waiting_room", "Waiting room"),
    ("calls.clear_history", "Delete call history?"),
    ("calls.clear_history_body", "This peer's calls will be removed from your call history."),
    ("calls.history_detail", "Call info"),
    ("calls.no_match", "No calls match this filter."),
    ("calls.picker_empty", "No contacts match this search."),
    ("chats.checking_number", "Checking the number..."),
    ("chats.enter_phone_start", "Enter a phone number to start a chat"),
    ("e2ee.calls_prefix", "Your personal calls are "),
    ("e2ee.phrase", "end-to-end encrypted"),
    ("empty.calls_dial", "Call a number"),
    ("empty.calls_link", "New call link"),
    ("empty.calls_start", "Start a call"),
];

/// Indonesian copies from `crates/app/locales/id/`, the
/// same keys in the same order.
pub const ID: &[(&str, &str)] = &[
    ("call.admit", "Izinkan masuk"),
    ("call.answered_elsewhere", "Dijawab di perangkat lain"),
    ("call.copy_link", "Salin tautan"),
    ("call.create_link", "Buat tautan panggilan"),
    ("call.declined_elsewhere", "Ditolak di perangkat lain"),
    ("call.deny", "Tolak"),
    ("call.ended", "Panggilan berakhir"),
    ("call.everyone_here", "Semua orang dalam grup sudah ada dalam panggilan ini."),
    ("call.incoming", "Panggilan masuk"),
    ("call.incoming_group", "Panggilan grup masuk"),
    ("call.incoming_video", "Panggilan video masuk"),
    ("call.incoming_voice", "Panggilan suara masuk"),
    ("call.is_sharing_screen", "sedang membagikan layarnya"),
    ("call.join_call", "Gabung panggilan"),
    ("call.join_link", "Gabung dengan tautan"),
    (
        "call.link_created_note",
        "Siapa pun yang memiliki tautan ini dapat meminta untuk bergabung dalam panggilan.",
    ),
    ("call.link_error_empty", "Tempel tautan panggilan terlebih dahulu."),
    (
        "call.link_error_failed",
        "Tautan panggilan ini tidak dapat dibuka. Periksa tautannya dan coba lagi.",
    ),
    ("call.link_kind_audio", "Tautan panggilan suara"),
    ("call.link_kind_video", "Tautan panggilan video"),
    ("call.link_paste_hint", "Tempel tautan panggilan"),
    ("call.link_resolving", "Memeriksa tautan\u{2026}"),
    ("call.link_title", "Tautan panggilan"),
    ("call.link_waiting_note", "Penyelenggara perlu mengizinkan Anda masuk."),
    (
        "call.live_mode_only",
        "Panggilan hanya berfungsi dalam mode live dan mode pengujian, bukan dalam demo offline.",
    ),
    ("call.lower_hand", "Turunkan tangan"),
    ("call.more_people", "lainnya"),
    ("call.open_chat_first", "Buka chat sebenarnya untuk memulai panggilan."),
    ("call.raise_hand", "Angkat tangan"),
    ("call.require_approval", "Perlu persetujuan untuk bergabung"),
    ("call.ringing", "Berdering\u{2026}"),
    ("call.send_link_via_whatsapp", "Kirim tautan via WhatsApp"),
    ("call.share_link", "Bagikan tautan"),
    ("call.speaker", "Speaker"),
    ("call.unknown_caller", "Tidak ada ID penelepon"),
    ("call.video", "Video"),
    ("call.waiting_for_host", "Menunggu penyelenggara mengizinkan Anda masuk\u{2026}"),
    ("call.waiting_room", "Ruang tunggu"),
    ("calls.clear_history", "Hapus riwayat panggilan?"),
    (
        "calls.clear_history_body",
        "Panggilan dari kontak ini akan dihapus dari riwayat panggilan Anda.",
    ),
    ("calls.history_detail", "Info panggilan"),
    ("calls.no_match", "Tidak ada panggilan yang cocok dengan filter ini."),
    ("calls.picker_empty", "Tidak ada kontak yang cocok dengan pencarian ini."),
    ("chats.checking_number", "Memeriksa nomor..."),
    ("chats.enter_phone_start", "Masukkan nomor telepon untuk memulai chat"),
    ("e2ee.calls_prefix", "Panggilan pribadi Anda "),
    ("e2ee.phrase", "terenkripsi secara end-to-end"),
    ("empty.calls_dial", "Telepon nomor"),
    ("empty.calls_link", "Tautan panggilan baru"),
    ("empty.calls_start", "Mulai panggilan"),
];

// ----------------------------------------------------------------
// Core types
// ----------------------------------------------------------------

/// Which kind of call an entry, a link or a tap names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CallKind {
    /// Voice only.
    #[default]
    Voice,
    /// Voice and video.
    Video,
}

impl CallKind {
    /// Whether this kind carries video.
    #[must_use]
    pub const fn is_video(self) -> bool {
        matches!(self, Self::Video)
    }

    /// The kind a video flag names, the backend's spelling.
    #[must_use]
    pub const fn from_video(video: bool) -> Self {
        if video {
            Self::Video
        } else {
            Self::Voice
        }
    }

    /// The trailing action glyph: camera for video, handset
    /// for voice, so the action restarts the recorded kind.
    #[must_use]
    pub const fn icon(self) -> Icon {
        match self {
            Self::Voice => Icon::Phone,
            Self::Video => Icon::Video,
        }
    }

    /// Locale key naming a call of this kind.
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Voice => "calls.voice",
            Self::Video => "calls.video",
        }
    }
}

/// Who placed a history entry. Missed is not a direction:
/// an incoming call can be missed, and the outcome rides
/// beside the direction exactly as the egui log carries it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    /// The peer called here.
    Incoming,
    /// This device called the peer.
    Outgoing,
}

/// One call-history record, caller-supplied newest first.
/// The panel never invents an entry; a peer the roster no
/// longer carries keeps `peer_name: None` and paints the
/// no-caller-ID line, never a raw address as a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    /// Stable record id, unique in the log.
    pub id: String,
    /// The peer chat's id, the grouping and detail key.
    pub peer_id: String,
    /// Display name, when the roster still carries the peer.
    pub peer_name: Option<String>,
    /// Phone address for search matching, when known. A
    /// saved contact's name carries no digits, so without
    /// this its number could never match the search hint.
    pub address: Option<String>,
    /// Voice or video.
    pub kind: CallKind,
    /// Who placed it.
    pub direction: Direction,
    /// It rang here and nobody answered (incoming only in
    /// practice; the flag is what paints, as in egui).
    pub missed: bool,
    /// Unix second it started.
    pub started_at: i64,
    /// Talk seconds; zero for a call that never connected.
    pub duration_secs: u32,
    /// A group call: the peer is the group.
    pub group: bool,
}

impl HistoryEntry {
    /// The name line: the peer's name, or the no-caller-ID
    /// wording. A blank name is no name.
    #[must_use]
    pub fn display_name(&self, locale: Locale) -> &str {
        match self.peer_name.as_deref() {
            Some(name) if !name.trim().is_empty() => name,
            _ => s("call.unknown_caller", locale),
        }
    }

    /// Direction glyph: missed whatever its direction, else
    /// the made / received glyphs for connected calls.
    #[must_use]
    pub const fn direction_icon(&self) -> Icon {
        if self.missed {
            Icon::CallMissed
        } else if matches!(self.direction, Direction::Outgoing) {
            Icon::CallMade
        } else {
            Icon::CallReceived
        }
    }
}

/// One roster contact the favorites section, the picker and
/// the send-link list draw from.
#[derive(Clone)]
pub struct Contact {
    /// Stable chat id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Phone address for search matching, when known.
    pub address: Option<String>,
    /// About or member-summary line, when the caller has
    /// one; the picker paints the name alone without it.
    pub subtitle: Option<String>,
    /// A favorite chat: the Favorites section's roster.
    pub favorite: bool,
    /// A locked chat: never a favorite row, the egui rule.
    pub locked: bool,
    /// A group: calling it is a group call.
    pub group: bool,
    /// A channel: never a favorite row, the egui rule.
    pub channel: bool,
    /// Profile photo once the caller fetched its bytes;
    /// `None` keeps the native default form, never a fake photo.
    pub avatar: Option<ImageSource>,
}

impl std::fmt::Debug for Contact {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Contact")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("favorite", &self.favorite)
            .field("group", &self.group)
            .finish_non_exhaustive()
    }
}

/// Where the history load stands. Content already on screen
/// wins over every later failure; a fetch in flight reads
/// as loading and never as the empty text; a failure with
/// nothing to show says so with its retry. The catalog
/// honesty rule, applied to the log.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LoadState {
    /// Loaded; the list in props is the truth, empty or not.
    #[default]
    Ready,
    /// A fetch is in flight.
    Loading,
    /// The fetch failed, in user words.
    Failed(String),
}

/// The All / Missed filter. The chip strip is the portrait
/// slice's own; the wide panel carries no chips (N20), but
/// the state is shared so rotating keeps the filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CallFilter {
    /// Every entry.
    #[default]
    All,
    /// Missed entries only; the Favorites section hides,
    /// because it is not part of the log.
    Missed,
}

impl CallFilter {
    /// Both chips in native order.
    pub const ALL: [Self; 2] = [Self::All, Self::Missed];

    /// Locale key naming the chip.
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::All => "calls.all",
            Self::Missed => "calls.missed",
        }
    }

    /// Whether an entry passes.
    #[must_use]
    pub const fn admits(self, entry: &HistoryEntry) -> bool {
        match self {
            Self::All => true,
            Self::Missed => entry.missed,
        }
    }
}

// ----------------------------------------------------------------
// Pure helpers: durations, dates, grouping, search, grid
// ----------------------------------------------------------------

/// Talk time the way the reference status lines write it:
/// "2 min 11 s", "45 s", "2 min", "1 h 5 min". Ported from
/// the egui log row.
#[must_use]
pub fn format_duration_label(secs: u32) -> String {
    let (h, m, sec) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    if h > 0 {
        format!("{h} h {m} min")
    } else if m > 0 {
        if sec > 0 {
            format!("{m} min {sec} s")
        } else {
            format!("{m} min")
        }
    } else {
        format!("{sec} s")
    }
}

/// The active call's clock: m:ss, or h:mm:ss past an hour.
/// Ported from the egui stage.
#[must_use]
pub fn format_clock(seconds: u32) -> String {
    let (h, m, sec) = (seconds / 3600, (seconds / 60) % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m}:{sec:02}")
    }
}

/// Local day number for a unix second at a fixed offset:
/// whole days since the epoch on the caller's day grid.
/// The caller resolves its zone to an offset; this module
/// never guesses one.
#[must_use]
pub fn local_day(unix: i64, tz_offset_minutes: i32) -> i64 {
    (unix + i64::from(tz_offset_minutes) * 60).div_euclid(86_400)
}

/// Civil date for a day number (Howard Hinnant's
/// algorithm): year, month 1..=12, day 1..=31.
#[must_use]
pub fn civil_from_days(day: i64) -> (i64, u32, u32) {
    let z = day + 719_468;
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

/// dd/mm/yyyy on the local day grid, the detail page's
/// older dates and the missed row's day beyond the week.
#[must_use]
pub fn date_label(unix: i64, tz_offset_minutes: i32) -> String {
    let (y, m, d) = civil_from_days(local_day(unix, tz_offset_minutes));
    format!("{d:02}/{m:02}/{y}")
}

/// HH:MM on the local day grid, 24-hour as the reference
/// rows write it.
#[must_use]
pub fn time_label(unix: i64, tz_offset_minutes: i32) -> String {
    let secs = (unix + i64::from(tz_offset_minutes) * 60).rem_euclid(86_400);
    format!("{:02}:{:02}", secs / 3600, (secs % 3600) / 60)
}

/// The row's day: Today / Yesterday, the weekday inside
/// the past week, the calendar date beyond it, in the
/// active locale. Decided on the local day grid, never by
/// matching a formatter's words. Ported from the egui log.
#[must_use]
pub fn relative_day(unix: i64, now_unix: i64, tz_offset_minutes: i32, locale: Locale) -> String {
    let day = local_day(unix, tz_offset_minutes);
    let today = local_day(now_unix, tz_offset_minutes);
    match day - today {
        0 => s("time.today", locale).to_owned(),
        -1 => s("time.yesterday", locale).to_owned(),
        // Epoch day 0 was a Thursday; names index from Sunday.
        -6..=-2 => i18n::weekday_name(locale, (day + 4).rem_euclid(7) as u32).to_owned(),
        _ => date_label(unix, tz_offset_minutes),
    }
}

/// A connected row's second line: day and clock time
/// ("Yesterday, 18:47"), talk time appended when recorded.
/// Missed rows use the red Missed label and day instead.
#[must_use]
pub fn day_time_line(
    entry: &HistoryEntry,
    now_unix: i64,
    tz_offset_minutes: i32,
    locale: Locale,
) -> String {
    let mut line = format!(
        "{}, {}",
        relative_day(entry.started_at, now_unix, tz_offset_minutes, locale),
        time_label(entry.started_at, tz_offset_minutes)
    );
    if !entry.missed && entry.duration_secs > 0 {
        line.push_str(&format!(" \u{00b7} {}", format_duration_label(entry.duration_secs)));
    }
    line
}

/// A missed row's second line: the red Missed label, then
/// the day on the same relative grid connected rows use
/// (Today, Yesterday, the weekday inside the past week,
/// the calendar date beyond it). The batch 8 capture
/// printed the demo epoch (03/01/1970) because this line
/// formatted an absolute date from demo-clock minutes
/// mapped straight to unix seconds; the relative day
/// reads the demo data as the Yesterday it stands for,
/// and a real old missed call still earns its date.
#[must_use]
pub fn missed_subtitle(
    entry: &HistoryEntry,
    now_unix: i64,
    tz_offset_minutes: i32,
    locale: Locale,
) -> String {
    format!(
        "{} \u{00b7} {}",
        s("calls.missed", locale),
        relative_day(entry.started_at, now_unix, tz_offset_minutes, locale)
    )
}

/// One display row: the newest entry of a run for the same
/// peer, kind, direction and outcome, plus the run's count
/// (the reference writes "Name (2)"); status and date are
/// the newest entry's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupedRow {
    /// The run's newest entry.
    pub entry: HistoryEntry,
    /// Entries folded into this row, at least one.
    pub count: usize,
}

impl GroupedRow {
    /// The grouped count suffix, empty for a single call.
    #[must_use]
    pub fn count_suffix(&self) -> String {
        if self.count > 1 {
            format!(" ({})", self.count)
        } else {
            String::new()
        }
    }
}

/// Folds a newest-first entry list into display rows,
/// merging consecutive entries that share peer, kind,
/// direction and outcome: a voice call and a video call
/// are different calls with different call-back actions,
/// so they never fold into one counted row. Entries for
/// the same peer separated by another peer's entry stay
/// separate rows, exactly like the reference log.
#[must_use]
pub fn group_calls(entries: &[HistoryEntry]) -> Vec<GroupedRow> {
    let mut rows: Vec<GroupedRow> = Vec::with_capacity(entries.len());
    for entry in entries {
        match rows.last_mut() {
            Some(last)
                if last.entry.peer_id == entry.peer_id
                    && last.entry.kind == entry.kind
                    && last.entry.direction == entry.direction
                    && last.entry.missed == entry.missed =>
            {
                last.count += 1;
            }
            _ => rows.push(GroupedRow { entry: entry.clone(), count: 1 }),
        }
    }
    rows
}

/// Whether a name and address match the Calls search: the
/// name case-insensitively (a leading `@` is the username
/// form the hint names, and matches the same name), or the
/// phone number by its digits, so a number typed with
/// spaces, dashes or a leading `+` still finds the peer
/// whose name or address carries it. Fewer than three
/// digits never match by number: two digits would match
/// half the log. Ported from the egui panel.
#[must_use]
pub fn search_matches(name: &str, address: Option<&str>, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    let query = query.strip_prefix('@').unwrap_or(&query);
    if query.is_empty() {
        return true;
    }
    if name.to_lowercase().contains(query) {
        return true;
    }
    let digits: String = query.chars().filter(char::is_ascii_digit).collect();
    if digits.len() < 3 {
        return false;
    }
    let carries = |text: &str| {
        text.chars().filter(char::is_ascii_digit).collect::<String>().contains(&digits)
    };
    carries(name) || address.is_some_and(carries)
}

/// The log's display rows under the current filter and
/// search, grouped the reference way. The matching peers
/// resolve once: scanning the roster and lowercasing a
/// name again for every log entry is the cost the egui
/// panel already removed.
#[must_use]
pub fn visible_rows(
    history: &[HistoryEntry],
    contacts: &[Contact],
    filter: CallFilter,
    query: &str,
) -> Vec<GroupedRow> {
    let needle = query.trim();
    let matching: Option<std::collections::HashSet<&str>> = if needle.is_empty() {
        None
    } else {
        Some(
            contacts
                .iter()
                .filter(|c| search_matches(&c.name, c.address.as_deref(), needle))
                .map(|c| c.id.as_str())
                .collect(),
        )
    };
    let visible: Vec<HistoryEntry> = history
        .iter()
        .filter(|e| filter.admits(e))
        .filter(|e| match &matching {
            // A peer the roster dropped still matches on the
            // entry's own name and address: the log must not
            // hide a call because its chat was deleted.
            Some(ids) => {
                ids.contains(e.peer_id.as_str())
                    || search_matches(
                        e.peer_name.as_deref().unwrap_or_default(),
                        e.address.as_deref(),
                        needle,
                    )
            }
            None => true,
        })
        .cloned()
        .collect();
    group_calls(&visible)
}

/// The Favorites section's roster: favorite, unlocked, not
/// a channel, narrowed by the panel search. Roster order
/// stands; the section never re-sorts what the caller
/// ordered.
#[must_use]
pub fn favorite_contacts<'a>(contacts: &'a [Contact], query: &str) -> Vec<&'a Contact> {
    contacts
        .iter()
        .filter(|c| c.favorite && !c.locked && !c.channel)
        .filter(|c| search_matches(&c.name, c.address.as_deref(), query))
        .collect()
}

/// The new-call picker's targets under its own search:
/// every callable chat, channels excluded (a channel has
/// no call), roster order standing.
#[must_use]
pub fn picker_targets<'a>(contacts: &'a [Contact], query: &str) -> Vec<&'a Contact> {
    contacts
        .iter()
        .filter(|c| !c.channel)
        .filter(|c| search_matches(&c.name, c.address.as_deref(), query))
        .collect()
}

/// One peer's entries for the history detail page, newest
/// first as the log already orders them, ungrouped: the
/// detail page is where the folded runs unfold.
#[must_use]
pub fn peer_entries<'a>(history: &'a [HistoryEntry], peer_id: &str) -> Vec<&'a HistoryEntry> {
    history.iter().filter(|e| e.peer_id == peer_id).collect()
}

/// Missed calls in the log, the rail badge's count.
#[must_use]
pub fn missed_count(history: &[HistoryEntry]) -> usize {
    history.iter().filter(|e| e.missed).count()
}

/// The video grid's shape for `tiles` faces: columns and
/// rows, near-square with a landscape lean, the native
/// group-call arrangement. One face fills the stage; two
/// stack side by side on a wide stage; the table tops out
/// at [`GRID_TILES`] and the caller folds the rest into an
/// overflow tile.
#[must_use]
pub fn grid_shape(tiles: usize) -> (usize, usize) {
    match tiles {
        0 => (0, 0),
        1 => (1, 1),
        2 => (2, 1),
        3..=4 => (2, 2),
        5..=6 => (3, 2),
        7..=9 => (3, 3),
        _ => (4, 3),
    }
}

/// How many faces the grid paints and how many the overflow
/// tile counts: `(painted, overflow)`.
#[must_use]
pub fn grid_split(participants: usize) -> (usize, usize) {
    if participants <= GRID_TILES {
        (participants, 0)
    } else {
        // The last painted tile is the overflow counter, so
        // it counts itself among the hidden faces.
        (GRID_TILES - 1, participants - (GRID_TILES - 1))
    }
}

/// The largest rect of aspect `frame_w:frame_h` that fits
/// the available box: the stage shows the whole frame,
/// letterboxed by its own ground, never cropped or
/// stretched. A degenerate frame or box rests at zero
/// instead of painting NaN geometry.
#[must_use]
pub fn fit_stage(frame_w: f32, frame_h: f32, avail_w: f32, avail_h: f32) -> (f32, f32) {
    if !(frame_w > 0.0 && frame_h > 0.0 && avail_w > 0.0 && avail_h > 0.0)
        || !frame_w.is_finite()
        || !frame_h.is_finite()
    {
        return (0.0, 0.0);
    }
    let scale = (avail_w / frame_w).min(avail_h / frame_h);
    (frame_w * scale, frame_h * scale)
}

/// Empty-state tile edge for a pane width: the measured
/// 120pt tile, shrinking as one piece inside a narrower
/// pane instead of clipping the outer tiles, never growing
/// past the measured size in a wide one.
#[must_use]
pub fn tile_edge(pane_width: f32) -> f32 {
    if !pane_width.is_finite() || pane_width <= 0.0 {
        return 0.0;
    }
    TILE * ((pane_width - 32.0) / 330.0).clamp(0.0, 1.0)
}

/// Whether a call link text is shaped like one this client
/// can preview: an https URL on a WhatsApp host carrying a
/// call path. Shape only; the backend's preview is the
/// truth, and a shaped-but-dead link fails there with the
/// inline error, never here with a guess.
#[must_use]
pub fn link_shaped(text: &str) -> bool {
    let text = text.trim();
    let Some(rest) = text.strip_prefix("https://") else {
        return false;
    };
    let (host, path) = match rest.split_once('/') {
        Some((host, path)) => (host, path),
        None => return false,
    };
    (host == "call.whatsapp.com" || host.ends_with(".whatsapp.com") || host == "wa.me")
        && !path.trim_matches('/').is_empty()
        && !text.chars().any(char::is_whitespace)
}

/// The creator line for a link preview: the resolved chat's
/// title when it is a real name, else the generic unknown
/// label. A raw address is never displayed as a name.
#[must_use]
pub fn link_creator_name(title: Option<&str>, locale: Locale) -> String {
    match title {
        Some(title) if !title.trim().is_empty() && !title.contains('@') => title.trim().to_owned(),
        _ => s("call.unknown", locale).to_owned(),
    }
}

// ----------------------------------------------------------------
// The live call
// ----------------------------------------------------------------

/// Phases the stage renders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CallPhase {
    /// Ringing here, waiting for accept or decline.
    Incoming,
    /// Outgoing, ringing at the peer.
    Ringing,
    /// Accepted, media path being set up (a link join waits
    /// for the host here).
    Connecting,
    /// Media flowing; the clock runs.
    Active,
    /// Over; the stage dismisses, the log carries what
    /// happened, no summary card stands behind.
    Ended,
}

impl CallPhase {
    /// Whether the control discs answer in this phase.
    /// Ended answers nothing; Incoming answers accept and
    /// decline only, which the disc row itself enforces.
    #[must_use]
    pub const fn is_live(self) -> bool {
        !matches!(self, Self::Ended)
    }
}

/// How a call ended, derived from the answer flags. The
/// one derivation the log record and any ended wording
/// both read, so two surfaces can never disagree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CallOutcome {
    /// It reached Active: it has a talk duration.
    Connected,
    /// An incoming call this device declined.
    Declined,
    /// Another device answered or declined while it rang.
    AnsweredElsewhere,
    /// An incoming call nobody answered.
    Missed,
    /// An outgoing call the peer never answered.
    NoAnswer,
}

/// One participant on the roster and in the grid.
#[derive(Clone)]
pub struct Participant {
    /// Stable participant id (the backend's JID spelling;
    /// never painted as a name).
    pub id: String,
    /// Display name, resolved by the caller.
    pub name: String,
    /// This device.
    pub is_self: bool,
    /// Their microphone is off. The roster snapshot
    /// carries no mute standing, so the live path never
    /// sets this; the mark paints only where a caller
    /// truly knows (recorded unavailable in PARITY.md).
    pub muted: bool,
    /// Their camera is sending, proven by a decoded
    /// frame from them; the roster snapshot carries no
    /// camera standing either, so frames are the only
    /// live proof and clearing them clears this.
    pub video_on: bool,
    /// Their hand is raised.
    pub hand_raised: bool,
    /// They are sharing their screen: their tile takes the
    /// stage and the caption names them.
    pub sharing: bool,
    /// Connection word from the backend snapshot
    /// ("connected" paints nothing; anything else paints
    /// verbatim under the name, as the egui roster does).
    pub state: String,
    /// Current reaction, transient display state the roster
    /// snapshots do not carry.
    pub reaction: Option<String>,
    /// Latest video frame once the caller decoded one;
    /// `None` keeps the avatar tile, never a fake face.
    pub frame: Option<ImageSource>,
    /// When the standing frame decoded. A frame older than
    /// the caller's stale bound is a camera that stopped,
    /// not a face: expiry clears it back to the avatar.
    pub frame_at: Option<Instant>,
    /// Profile photo for the avatar tile, when fetched.
    pub avatar: Option<ImageSource>,
}

impl std::fmt::Debug for Participant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Participant")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("is_self", &self.is_self)
            .field("video_on", &self.video_on)
            .finish_non_exhaustive()
    }
}

impl Participant {
    /// A participant at rest: connected, camera off, no
    /// marks. Snapshots overwrite the fields they carry.
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            is_self: false,
            muted: false,
            video_on: false,
            hand_raised: false,
            sharing: false,
            state: "connected".to_owned(),
            reaction: None,
            frame: None,
            frame_at: None,
            avatar: None,
        }
    }
}

/// One person waiting for the host to let them in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingUser {
    /// Stable participant id.
    pub id: String,
    /// Display name, resolved by the caller.
    pub name: String,
}

/// The call's waiting room as the backend last reported it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WaitingRoom {
    /// This device hosts and may admit or deny.
    pub is_admin: bool,
    /// Joining currently requires the host's approval.
    pub approval_required: bool,
    /// The people waiting.
    pub users: Vec<WaitingUser>,
}

/// One kind of in-call control send that can still be
/// answered by a failure event. The failure names the
/// command that failed, and only that kind's oldest queued
/// backup rolls back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ControlKind {
    /// Microphone mute.
    Mute,
    /// Speaker route.
    Speaker,
    /// Camera on or off.
    Camera,
    /// Hand raised or lowered.
    Hand,
    /// My reaction.
    Reaction,
    /// Waiting-room approval toggle.
    Approval,
    /// Admit or deny one waiting user.
    WaitingAdmit,
    /// Invite one participant.
    Invite,
}

/// What a failed send's pop means for the displayed value:
/// a newer send of the same kind still unsettled drops the
/// entry without touching the display (its backup splices
/// into the next entry, whose answer decides); the last
/// unsettled entry restores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailOutcome<T> {
    /// A newer send still decides; display untouched.
    Dropped,
    /// Restore this value.
    Restore(T),
}

/// Pops the oldest unsettled boolean send as failed: the
/// backend answers in send order, so the failure belongs
/// to that send.
fn fail_bool_send(queue: &mut Vec<bool>) -> Option<FailOutcome<bool>> {
    if queue.is_empty() {
        return None;
    }
    let backup = queue.remove(0);
    Some(if queue.is_empty() {
        FailOutcome::Restore(backup)
    } else {
        queue[0] = backup;
        FailOutcome::Dropped
    })
}

/// How a call sits in the world: who started it, and
/// whether a group or a link stands behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CallShape {
    /// This device placed the call.
    pub outgoing: bool,
    /// A group or call-link call: roster, hand and
    /// add-people apply.
    pub group: bool,
    /// A call-link call: no chat stands behind it, so it
    /// leaves no chat-bound history record.
    pub link: bool,
}

/// UI state for the one live call. One call at a time,
/// matching the backend's contract; an incoming call that
/// rings while another holds the stage waits in
/// [`CallsState::pending_incoming`].
#[derive(Clone)]
pub struct ActiveCall {
    /// Backend call id.
    pub call_id: String,
    /// The peer chat's id; empty for a link call.
    pub peer_id: String,
    /// Stage title: peer or group name, caller-resolved.
    pub title: String,
    /// Voice or video as placed or offered.
    pub kind: CallKind,
    /// Where the call stands.
    pub phase: CallPhase,
    /// Talk seconds while Active; the caller ticks it.
    pub seconds: u32,
    /// Displayed mute state, optimistic while sends settle.
    pub muted: bool,
    /// Displayed speaker route, optimistic likewise.
    pub speaker: bool,
    /// My camera is sending, as last confirmed or flipped.
    pub camera_on: bool,
    /// The other side's video is on, as last confirmed.
    pub remote_video_on: bool,
    /// My hand is raised.
    pub hand_raised: bool,
    /// My current reaction; tapping it again clears it.
    pub my_reaction: Option<String>,
    /// Why local video cannot run, when the backend said so
    /// (no camera, the camera would not open): painted
    /// under the status line, never swallowed.
    pub video_note: Option<String>,
    /// Ended reason in user words, when the backend gave
    /// one. The stage still dismisses; this is for the
    /// caller's notice, not a summary card.
    pub reason: Option<String>,
    /// Who started it and what stands behind it.
    pub shape: CallShape,
    /// Unix second it started: the history timestamp.
    pub started_at: i64,
    /// It reached Active at some point.
    pub connected: bool,
    /// The user declined this incoming call.
    pub declined: bool,
    /// Another device answered or declined it.
    pub ended_elsewhere: bool,
    /// An accept, decline or end send is unconfirmed: the
    /// discs rest dimmed and ignore taps, so a double tap
    /// never sends a second command the backend rejects.
    pub action_pending: bool,
    /// The roster, as snapshots report it.
    pub participants: Vec<Participant>,
    /// The waiting room, when the backend reports one.
    pub waiting: Option<WaitingRoom>,
    /// Local preview frame while my camera sends.
    pub preview: Option<ImageSource>,
    /// Stage frame while remote video flows: the 1:1
    /// peer's picture, or a group sender the roster does
    /// not name yet.
    pub stage_frame: Option<ImageSource>,
    /// When the standing stage frame decoded, the tile
    /// frames' stale bound applied to the stage slot.
    pub stage_frame_at: Option<Instant>,
    /// Participant id whose frames hold the stage, the
    /// egui stage-sender stamp; `None` on a 1:1 call,
    /// where the sender is the peer by definition.
    pub stage_sender: Option<String>,
    /// Participant id whose tile holds the stage in a group
    /// call; a screen share overrides it.
    pub stage_participant: Option<String>,
    // Optimistic-send queues, one pre-flip backup per
    // unsettled send, oldest first.
    mute_queue: Vec<bool>,
    speaker_queue: Vec<bool>,
    camera_queue: Vec<bool>,
    hand_queue: Vec<bool>,
    reaction_queue: Vec<Option<String>>,
    waiting_queue: Vec<String>,
    approval_sent: Option<bool>,
    invite_pending: Option<String>,
    control_pending: Vec<ControlKind>,
}

impl std::fmt::Debug for ActiveCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActiveCall")
            .field("call_id", &self.call_id)
            .field("title", &self.title)
            .field("kind", &self.kind)
            .field("phase", &self.phase)
            .field("seconds", &self.seconds)
            .field("participants", &self.participants.len())
            .finish_non_exhaustive()
    }
}

impl ActiveCall {
    /// A call in its first phase, every control at rest.
    /// Incoming starts Incoming; outgoing starts Ringing,
    /// except a link join, whose first event is Connecting.
    #[must_use]
    pub fn fresh(
        call_id: impl Into<String>,
        peer_id: impl Into<String>,
        title: impl Into<String>,
        kind: CallKind,
        shape: CallShape,
        started_at: i64,
    ) -> Self {
        let phase = if !shape.outgoing {
            CallPhase::Incoming
        } else if shape.link {
            CallPhase::Connecting
        } else {
            CallPhase::Ringing
        };
        Self {
            call_id: call_id.into(),
            peer_id: peer_id.into(),
            title: title.into(),
            kind,
            phase,
            seconds: 0,
            muted: false,
            speaker: false,
            camera_on: false,
            remote_video_on: false,
            hand_raised: false,
            my_reaction: None,
            video_note: None,
            reason: None,
            shape,
            started_at,
            connected: false,
            declined: false,
            ended_elsewhere: false,
            action_pending: false,
            participants: Vec::new(),
            waiting: None,
            preview: None,
            stage_frame: None,
            stage_frame_at: None,
            stage_sender: None,
            stage_participant: None,
            mute_queue: Vec::new(),
            speaker_queue: Vec::new(),
            camera_queue: Vec::new(),
            hand_queue: Vec::new(),
            reaction_queue: Vec::new(),
            waiting_queue: Vec::new(),
            approval_sent: None,
            invite_pending: None,
            control_pending: Vec::new(),
        }
    }

    /// The status line under the title: incoming kind,
    /// ringing, connecting (waiting-for-host on a link),
    /// the running clock, or ended.
    #[must_use]
    pub fn status_line(&self, locale: Locale) -> String {
        match self.phase {
            CallPhase::Incoming => {
                if self.kind.is_video() {
                    s("call.incoming_video", locale).to_owned()
                } else if self.shape.group {
                    s("call.incoming_group", locale).to_owned()
                } else {
                    s("call.incoming_voice", locale).to_owned()
                }
            }
            CallPhase::Ringing => s("call.ringing", locale).to_owned(),
            CallPhase::Connecting => {
                if self.shape.link {
                    s("call.waiting_for_host", locale).to_owned()
                } else {
                    s("connect.status_connecting", locale).to_owned()
                }
            }
            CallPhase::Active => format_clock(self.seconds),
            CallPhase::Ended => s("call.ended", locale).to_owned(),
        }
    }

    /// How this call ended, from the answer flags.
    #[must_use]
    pub fn outcome(&self) -> CallOutcome {
        if self.connected {
            CallOutcome::Connected
        } else if self.declined {
            CallOutcome::Declined
        } else if self.ended_elsewhere {
            CallOutcome::AnsweredElsewhere
        } else if !self.shape.outgoing {
            CallOutcome::Missed
        } else {
            CallOutcome::NoAnswer
        }
    }

    /// The history record this call leaves, built when its
    /// Ended event lands. `None` for a link call, which has
    /// no chat to bind to. Talk seconds count only for a
    /// call that connected.
    #[must_use]
    pub fn history_record(&self, seconds: u32) -> Option<HistoryEntry> {
        if self.shape.link || self.peer_id.is_empty() {
            return None;
        }
        Some(HistoryEntry {
            id: self.call_id.clone(),
            peer_id: self.peer_id.clone(),
            peer_name: Some(self.title.clone()),
            address: None,
            kind: self.kind,
            direction: if self.shape.outgoing { Direction::Outgoing } else { Direction::Incoming },
            missed: self.outcome() == CallOutcome::Missed,
            started_at: self.started_at,
            duration_secs: if self.connected { seconds } else { 0 },
            group: self.shape.group,
        })
    }

    /// Whether the video stage stands: not while incoming
    /// (the prompt is identity and discs), and only when
    /// video is in play or a frame already landed.
    #[must_use]
    pub fn stage_on(&self) -> bool {
        self.phase != CallPhase::Incoming
            && self.phase != CallPhase::Ended
            && (self.kind.is_video()
                || self.remote_video_on
                || self.stage_frame.is_some()
                || self.preview.is_some()
                || self.participants.iter().any(|p| p.frame.is_some()))
    }

    /// The participant holding the stage: a screen share
    /// first, then the caller's pinned sender, then the
    /// first remote participant with video, then the first
    /// remote participant.
    #[must_use]
    pub fn stage_holder(&self) -> Option<&Participant> {
        self.participants
            .iter()
            .find(|p| p.sharing)
            .or_else(|| {
                self.stage_participant
                    .as_deref()
                    .and_then(|id| self.participants.iter().find(|p| p.id == id))
            })
            .or_else(|| self.participants.iter().find(|p| !p.is_self && p.video_on))
            .or_else(|| self.participants.iter().find(|p| !p.is_self))
    }

    /// The stage caption: who is sharing, or whose picture
    /// this is in a group call. A 1:1 call needs no caption;
    /// the title already names the peer.
    #[must_use]
    pub fn stage_caption(&self, locale: Locale) -> Option<String> {
        if let Some(sharing) = self.participants.iter().find(|p| p.sharing) {
            return Some(format!("{} {}", sharing.name, s("call.is_sharing_screen", locale)));
        }
        if self.shape.group {
            // The caption names whose picture stands on the
            // stage: the decoded frame's sender first, the
            // egui rule, never the holder whose tile may
            // paint a different face. The holder names the
            // caption only while no sender stands.
            if self.stage_frame.is_some() {
                if let Some(sender) = &self.stage_sender {
                    return Some(
                        self.participants
                            .iter()
                            .find(|p| &p.id == sender)
                            .map(|p| p.name.clone())
                            .unwrap_or_else(|| s("call.unknown", locale).to_owned()),
                    );
                }
            }
            return self.stage_holder().map(|p| p.name.clone());
        }
        None
    }

    /// Kinds with at least one unsettled send, oldest
    /// first, one entry per kind.
    #[must_use]
    pub fn pending_controls(&self) -> &[ControlKind] {
        &self.control_pending
    }

    fn note_control_send(&mut self, kind: ControlKind) {
        self.control_pending.retain(|k| *k != kind);
        self.control_pending.push(kind);
    }

    fn settle_kind(&mut self, kind: ControlKind) {
        self.control_pending.retain(|k| *k != kind);
    }

    fn bool_queue_mut(&mut self, kind: ControlKind) -> Option<&mut Vec<bool>> {
        match kind {
            ControlKind::Mute => Some(&mut self.mute_queue),
            ControlKind::Speaker => Some(&mut self.speaker_queue),
            ControlKind::Camera => Some(&mut self.camera_queue),
            ControlKind::Hand => Some(&mut self.hand_queue),
            _ => None,
        }
    }

    /// Flips one boolean control optimistically and queues
    /// its backup. Returns the value to send, or `None`
    /// when the phase cannot perform it (a control the
    /// state cannot perform is not drawn, and a tap that
    /// races a phase change is eaten here).
    pub fn flip_control(&mut self, kind: ControlKind) -> Option<bool> {
        if !matches!(self.phase, CallPhase::Connecting | CallPhase::Active) {
            return None;
        }
        let (current, queue) = match kind {
            ControlKind::Mute => (self.muted, &mut self.mute_queue),
            ControlKind::Speaker => (self.speaker, &mut self.speaker_queue),
            ControlKind::Camera => (self.camera_on, &mut self.camera_queue),
            ControlKind::Hand => (self.hand_raised, &mut self.hand_queue),
            _ => return None,
        };
        queue.push(current);
        let next = !current;
        match kind {
            ControlKind::Mute => self.muted = next,
            ControlKind::Speaker => self.speaker = next,
            ControlKind::Camera => self.camera_on = next,
            ControlKind::Hand => self.hand_raised = next,
            _ => unreachable!("queue match already filtered the kind"),
        }
        self.note_control_send(kind);
        Some(next)
    }

    /// Settles the oldest unsettled send of one kind: a
    /// confirmation accounts for one send, in send order.
    pub fn settle_control(&mut self, kind: ControlKind) {
        match kind {
            ControlKind::Reaction => {
                if !self.reaction_queue.is_empty() {
                    self.reaction_queue.remove(0);
                }
                if self.reaction_queue.is_empty() {
                    self.settle_kind(kind);
                }
            }
            ControlKind::Approval => {
                self.approval_sent = None;
                self.settle_kind(kind);
            }
            ControlKind::Invite => {
                self.invite_pending = None;
                self.settle_kind(kind);
            }
            ControlKind::WaitingAdmit => {
                if !self.waiting_queue.is_empty() {
                    self.waiting_queue.remove(0);
                }
                if self.waiting_queue.is_empty() {
                    self.settle_kind(kind);
                }
            }
            _ => {
                if let Some(queue) = self.bool_queue_mut(kind) {
                    if !queue.is_empty() {
                        queue.remove(0);
                    }
                    if queue.is_empty() {
                        self.settle_kind(kind);
                    }
                }
            }
        }
    }

    /// Fails the oldest unsettled send of one kind and
    /// rolls the display back when it was the last one.
    /// Returns what the pop meant, for the caller's notice.
    pub fn fail_control(&mut self, kind: ControlKind) -> Option<FailOutcome<bool>> {
        match kind {
            ControlKind::Reaction => {
                if self.reaction_queue.is_empty() {
                    return None;
                }
                let backup = self.reaction_queue.remove(0);
                let outcome = if self.reaction_queue.is_empty() {
                    self.my_reaction = backup;
                    FailOutcome::Restore(self.my_reaction.is_some())
                } else {
                    self.reaction_queue[0] = backup;
                    FailOutcome::Dropped
                };
                if self.reaction_queue.is_empty() {
                    self.settle_kind(kind);
                }
                Some(outcome)
            }
            ControlKind::Approval => {
                let sent = self.approval_sent.take()?;
                self.settle_kind(kind);
                Some(FailOutcome::Restore(!sent))
            }
            ControlKind::Invite => {
                self.invite_pending.take()?;
                self.settle_kind(kind);
                Some(FailOutcome::Dropped)
            }
            ControlKind::WaitingAdmit => {
                if self.waiting_queue.is_empty() {
                    return None;
                }
                self.waiting_queue.remove(0);
                if self.waiting_queue.is_empty() {
                    self.settle_kind(kind);
                }
                Some(FailOutcome::Dropped)
            }
            _ => {
                let outcome = fail_bool_send(self.bool_queue_mut(kind)?)?;
                if let FailOutcome::Restore(value) = outcome {
                    match kind {
                        ControlKind::Mute => self.muted = value,
                        ControlKind::Speaker => self.speaker = value,
                        ControlKind::Camera => self.camera_on = value,
                        ControlKind::Hand => self.hand_raised = value,
                        _ => {}
                    }
                }
                let empty = self.bool_queue_mut(kind).is_some_and(|q| q.is_empty());
                if empty {
                    self.settle_kind(kind);
                }
                Some(outcome)
            }
        }
    }

    /// Sends or clears my reaction optimistically. Tapping
    /// the standing reaction clears it. Returns the value
    /// to send (`None` inside clears), or `None` outside
    /// when the phase cannot perform it.
    pub fn send_reaction(&mut self, emoji: &str) -> Option<Option<String>> {
        if self.phase != CallPhase::Active {
            return None;
        }
        let next =
            if self.my_reaction.as_deref() == Some(emoji) { None } else { Some(emoji.to_owned()) };
        self.reaction_queue.push(self.my_reaction.clone());
        self.my_reaction = next.clone();
        self.note_control_send(ControlKind::Reaction);
        Some(next)
    }

    /// Records an admit or deny send: only that user's
    /// latch releases on failure, the egui waiting queue.
    pub fn note_waiting_send(&mut self, user_id: &str) {
        self.waiting_queue.push(user_id.to_owned());
        self.note_control_send(ControlKind::WaitingAdmit);
    }

    /// Whether an admit or deny for this user is unsettled:
    /// their buttons rest while it is.
    #[must_use]
    pub fn waiting_pending(&self, user_id: &str) -> bool {
        self.waiting_queue.iter().any(|id| id == user_id)
    }

    /// Records the approval toggle's sent value; a snapshot
    /// settles it only when it reports this value.
    pub fn note_approval_send(&mut self, required: bool) {
        self.approval_sent = Some(required);
        self.note_control_send(ControlKind::Approval);
    }

    /// Records an invite send; a roster snapshot carrying
    /// the invitee settles it.
    pub fn note_invite_send(&mut self, user_id: &str) {
        self.invite_pending = Some(user_id.to_owned());
        self.note_control_send(ControlKind::Invite);
    }

    /// Re-keys the standing invite send to the identity
    /// the roster snapshot will carry. The picker names
    /// a roster row; the backend answers the invitee's
    /// wire address, and settlement matches that.
    pub fn retarget_invite(&mut self, user_id: &str) {
        if self.invite_pending.is_some() {
            self.invite_pending = Some(user_id.to_owned());
        }
    }

    /// The value the oldest unsettled boolean send of
    /// one kind set, when one stands: a confirmation
    /// carrying exactly this value settles that send,
    /// in send order, and a snapshot that disagrees (or
    /// is stale) settles nothing. The egui hand and
    /// video settlement rule.
    #[must_use]
    pub fn oldest_control_target(&self, kind: ControlKind) -> Option<bool> {
        let queue = match kind {
            ControlKind::Mute => &self.mute_queue,
            ControlKind::Speaker => &self.speaker_queue,
            ControlKind::Camera => &self.camera_queue,
            ControlKind::Hand => &self.hand_queue,
            _ => return None,
        };
        queue.first().map(|backup| !backup)
    }

    /// Applies a roster snapshot: participants replace,
    /// reactions and decoded frames survive by participant
    /// id (snapshots carry neither; a held frame is also
    /// the honest proof that participant's camera sends,
    /// so `video_on` survives with it), a settled invite
    /// and waiting sends the snapshot accounts for drop,
    /// and the stage pin clears when its participant
    /// left. Frames of participants the snapshot no
    /// longer lists come back for the caller to retire
    /// from the atlas, never just dropped.
    pub fn apply_roster(&mut self, mut participants: Vec<Participant>) -> Vec<ImageSource> {
        for participant in &mut participants {
            if let Some(old) = self.participants.iter().find(|old| old.id == participant.id) {
                if participant.reaction.is_none() {
                    participant.reaction = old.reaction.clone();
                }
                if participant.frame.is_none() && old.frame.is_some() {
                    participant.frame = old.frame.clone();
                    participant.frame_at = old.frame_at;
                    participant.video_on = true;
                }
            }
        }
        let mut orphaned: Vec<ImageSource> = self
            .participants
            .iter()
            .filter(|old| !participants.iter().any(|p| p.id == old.id))
            .filter_map(|old| old.frame.clone())
            .collect();
        // A stage frame whose sender the snapshot no longer
        // lists orphans with the tiles: the sender left, so
        // their picture must not stand on the stage, and it
        // retires through the same queue exactly once.
        if let Some(sender) = &self.stage_sender {
            if !participants.iter().any(|p| &p.id == sender) {
                if let Some(old) = self.stage_frame.take() {
                    orphaned.push(old);
                }
                self.stage_frame_at = None;
                self.stage_sender = None;
            }
        }
        if let Some(invitee) = &self.invite_pending {
            if participants.iter().any(|p| &p.id == invitee) {
                self.invite_pending = None;
                self.settle_kind(ControlKind::Invite);
            }
        }
        if let Some(pin) = &self.stage_participant {
            if !participants.iter().any(|p| &p.id == pin) {
                self.stage_participant = None;
            }
        }
        self.participants = participants;
        orphaned
    }

    /// Lands one decoded remote frame on the stage: a
    /// sender the roster names paints their tile (and
    /// their camera standing turns honest `video_on`,
    /// proven by the frame itself), any other sender
    /// paints the stage frame. One slot owns the frame,
    /// never two, so retirement can never double-evict
    /// it. Replaced frames come back for the caller to
    /// retire from the atlas.
    pub fn apply_remote_frame(
        &mut self,
        sender: Option<&str>,
        source: ImageSource,
    ) -> Vec<ImageSource> {
        self.remote_video_on = true;
        if self.kind == CallKind::Voice {
            self.kind = CallKind::Video;
        }
        let mut replaced = Vec::new();
        match sender.and_then(|id| self.participants.iter_mut().find(|p| p.id == id)) {
            Some(participant) => {
                participant.video_on = true;
                participant.frame_at = Some(Instant::now());
                if let Some(old) = participant.frame.replace(source) {
                    replaced.push(old);
                }
                // The stage frame was this sender's picture
                // before the roster named them; the tile
                // owns it now.
                if self.stage_sender.as_deref() == sender {
                    if let Some(old) = self.stage_frame.take() {
                        replaced.push(old);
                    }
                    self.stage_frame_at = None;
                    self.stage_sender = None;
                }
            }
            None => {
                self.stage_sender = sender.map(str::to_owned);
                self.stage_frame_at = Some(Instant::now());
                if let Some(old) = self.stage_frame.replace(source) {
                    replaced.push(old);
                }
            }
        }
        replaced
    }

    /// Remote video stopped (the peer's camera went off,
    /// or the call ended): every remote frame leaves the
    /// stage and the tiles, camera standings fall back to
    /// what the roster can prove (nothing), and the
    /// frames come back for atlas retirement. The local
    /// preview is not remote video and stays.
    pub fn clear_remote_frames(&mut self) -> Vec<ImageSource> {
        self.remote_video_on = false;
        self.stage_sender = None;
        self.stage_frame_at = None;
        let mut cleared = Vec::new();
        if let Some(old) = self.stage_frame.take() {
            cleared.push(old);
        }
        for participant in &mut self.participants {
            participant.video_on = false;
            participant.frame_at = None;
            if let Some(old) = participant.frame.take() {
                cleared.push(old);
            }
        }
        cleared
    }

    /// Clears every remote frame older than `stale` at
    /// `now`: a sender whose units stopped (their camera
    /// went off inside a group call, where the aggregate
    /// remote-on word never falls) must not freeze on the
    /// tile or the stage with a `video_on` standing the
    /// frame no longer proves. The avatar returns, the
    /// standing falls, and the frames come back for atlas
    /// retirement with the senders whose decoder sessions
    /// the caller should drop, so a resumed stream resyncs
    /// at its next keyframe instead of decoding against a
    /// chain with a hole in it.
    pub fn expire_stale_frames(
        &mut self,
        now: Instant,
        stale: Duration,
    ) -> (Vec<ImageSource>, Vec<Option<String>>) {
        let mut cleared = Vec::new();
        let mut senders = Vec::new();
        if self.stage_frame.is_some()
            && self.stage_frame_at.is_some_and(|at| now.duration_since(at) >= stale)
        {
            if let Some(old) = self.stage_frame.take() {
                cleared.push(old);
            }
            self.stage_frame_at = None;
            senders.push(self.stage_sender.take());
        }
        for participant in &mut self.participants {
            if participant.frame.is_some()
                && participant.frame_at.is_some_and(|at| now.duration_since(at) >= stale)
            {
                if let Some(old) = participant.frame.take() {
                    cleared.push(old);
                }
                participant.frame_at = None;
                participant.video_on = false;
                senders.push(Some(participant.id.clone()));
            }
        }
        if !cleared.is_empty() {
            self.remote_video_on =
                self.stage_frame.is_some() || self.participants.iter().any(|p| p.frame.is_some());
        }
        (cleared, senders)
    }

    /// Every frame the call holds, remote and preview,
    /// for teardown retirement when the call ends. Each
    /// frame stands in exactly one slot, so the caller
    /// evicts each atlas tile exactly once.
    pub fn take_frames(&mut self) -> Vec<ImageSource> {
        let mut frames = self.clear_remote_frames();
        if let Some(preview) = self.preview.take() {
            frames.push(preview);
        }
        frames
    }

    /// Applies a waiting-room snapshot: users replace, the
    /// approval toggle settles when the snapshot reports
    /// the sent value, and waiting sends for users the
    /// snapshot no longer lists settle.
    pub fn apply_waiting(&mut self, waiting: WaitingRoom) {
        if self.approval_sent == Some(waiting.approval_required) {
            self.approval_sent = None;
            self.settle_kind(ControlKind::Approval);
        }
        let listed: std::collections::HashSet<&str> =
            waiting.users.iter().map(|u| u.id.as_str()).collect();
        self.waiting_queue.retain(|id| listed.contains(id.as_str()));
        if self.waiting_queue.is_empty() {
            self.settle_kind(ControlKind::WaitingAdmit);
        }
        self.waiting = Some(waiting);
    }
}

/// An incoming call that rang while another call held the
/// stage, waiting to be presented when the stage clears.
/// Only the first is kept, the backend's ringing-slot rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingIncoming {
    /// Backend call id.
    pub call_id: String,
    /// The peer chat's id.
    pub peer_id: String,
    /// Stage title, caller-resolved.
    pub title: String,
    /// Voice or video as offered.
    pub kind: CallKind,
    /// A group call.
    pub group: bool,
    /// Unix second the offer arrived.
    pub started_at: i64,
}

impl PendingIncoming {
    /// Presents it as the live call, incoming phase.
    #[must_use]
    pub fn present(self) -> ActiveCall {
        ActiveCall::fresh(
            self.call_id,
            self.peer_id,
            self.title,
            self.kind,
            CallShape { outgoing: false, group: self.group, link: false },
            self.started_at,
        )
    }
}

/// A created call link, as the backend answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedLink {
    /// The link URL, painted verbatim.
    pub url: String,
    /// Video or voice link.
    pub kind: CallKind,
    /// The approval choice its dialog carried. The library
    /// exposes approval only through the live call handle,
    /// so the choice rides to the join and is armed there,
    /// never at creation (the egui rule).
    pub approval: bool,
}

/// A call link's facts as its preview reported them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkPreview {
    /// The link's canonical URL.
    pub url: String,
    /// Creator display name, already resolved through
    /// [`link_creator_name`] by the caller.
    pub creator: String,
    /// Video or voice link.
    pub kind: CallKind,
    /// Joining waits for the host to admit this device.
    pub waiting_room: bool,
}

// ----------------------------------------------------------------
// Pages, sheets, fields
// ----------------------------------------------------------------

/// Which panel page stands open. The stage and the dialogs
/// ride above whichever page this is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CallsPage {
    /// The Calls list: favorites over recent.
    #[default]
    List,
    /// The full Favorites list, See all's destination.
    FavoritesAll,
    /// One peer's history detail.
    HistoryDetail {
        /// The peer whose entries unfold.
        peer_id: String,
    },
}

impl CallsPage {
    /// Where the header back arrow steps; `None` at the
    /// list, whose header carries no back control.
    #[must_use]
    pub const fn parent(&self) -> Option<Self> {
        match self {
            Self::List => None,
            _ => Some(Self::List),
        }
    }
}

/// Which dialog or menu stands above the panel. One at a
/// time, the native modal rule; the send-link picker
/// remembers whether closing returns to the join dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sheet {
    /// Nothing above the panel.
    #[default]
    None,
    /// The header kebab menu: the two call-link doors.
    Kebab,
    /// The new-call contact picker.
    NewCallPicker,
    /// The call-a-number dialpad.
    Dialpad,
    /// The create call-link dialog.
    LinkCreate,
    /// The join with a link dialog.
    LinkJoin,
    /// The send-link destination picker.
    LinkSend {
        /// Opened from the join dialog's Share action:
        /// closing without sending returns there.
        from_join: bool,
    },
    /// The in-call add-people picker.
    InvitePicker,
    /// Confirm clearing this peer's history from the
    /// detail page. Confirmation is the caller's delete;
    /// this sheet only asks.
    ClearPeerHistory,
}

/// A text field the caller's editor owns. Taps ask for
/// focus; the value paints as the caller holds it in
/// [`CallsState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    /// Panel search.
    PanelSearch,
    /// New-call picker search.
    PickerSearch,
    /// Join dialog link text.
    LinkInput,
    /// Send-link picker search.
    LinkSendSearch,
    /// Invite picker search.
    InviteSearch,
}

/// The call-a-number dial sheet's state. The lookup's
/// three outcomes stay distinct in the state itself: a
/// check in flight, a definitive not-on-WhatsApp answer,
/// and a failed lookup (an error, never reported as not
/// found).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DialState {
    /// The number as typed, any formatting; the backend
    /// boundary normalizes it.
    pub number: String,
    /// The number whose lookup is in flight, as typed. An
    /// outcome moves the sheet only for this exact input.
    pub checking: Option<String>,
    /// The number the server answered is not on WhatsApp.
    pub not_found: Option<String>,
    /// The lookup failed, in user words, shown on the sheet.
    pub error: Option<String>,
}

impl DialState {
    /// One keypad press: a digit appends until the ceiling,
    /// `+` leads only, `<` backspaces. Anything else is
    /// eaten. Editing clears the standing outcome: it was
    /// about a different number.
    pub fn press(&mut self, key: &str) {
        let before = self.number.clone();
        match key {
            "<" => {
                self.number.pop();
            }
            "+" => {
                if self.number.is_empty() {
                    self.number.push('+');
                }
            }
            digit
                if digit.len() == 1
                    && digit.bytes().all(|b| b.is_ascii_digit())
                    && self.digit_count() < MAX_PHONE_DIGITS =>
            {
                self.number.push_str(digit);
            }
            _ => {}
        }
        if self.number != before {
            self.not_found = None;
            self.error = None;
        }
    }

    /// Digits typed, formatting aside.
    #[must_use]
    pub fn digit_count(&self) -> usize {
        self.number.chars().filter(char::is_ascii_digit).count()
    }

    /// Whether the typed number may submit: seven to
    /// fifteen digits, and no lookup already in flight.
    #[must_use]
    pub fn can_submit(&self) -> bool {
        (7..=MAX_PHONE_DIGITS).contains(&self.digit_count()) && self.checking.is_none()
    }

    /// The not-on-WhatsApp line for the standing outcome,
    /// formatted with the number that earned it.
    #[must_use]
    pub fn not_found_line(&self, locale: Locale) -> Option<String> {
        self.not_found.as_deref().map(|phone| sf("chats.not_on_whatsapp", locale, "phone", phone))
    }
}

// ----------------------------------------------------------------
// Actions
// ----------------------------------------------------------------

/// Everything these surfaces can ask the caller to do.
/// State mutations [`CallsState::apply`] can settle are
/// reported the same way as the ones only the caller can
/// run, so render stays stateless and ownership stays in
/// one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallsAction {
    /// Header back arrow.
    Back,
    /// Open the full Favorites page (See all).
    SeeAllFavorites,
    /// Open one peer's history detail (the row's info
    /// affordance, long-press or trailing chevron target).
    OpenHistoryDetail(String),
    /// A text field asks for focus and editing.
    FocusField(Field),
    /// Clear one search field.
    ClearSearch(Field),
    /// Portrait search icon: unfold or fold the pill.
    ToggleSearch,
    /// Pick the All / Missed chip.
    SetFilter(CallFilter),
    /// Retry the history fetch (the failed view).
    RetryHistory,
    /// Header kebab.
    OpenKebab,
    /// Close whatever sheet stands (X, Escape, backdrop).
    CloseSheet,
    /// Green new-call circle, portrait New call pill, or
    /// the empty state's Start a call tile.
    OpenNewCallPicker,
    /// Empty state's Call a number tile.
    OpenDialpad,
    /// Kebab or empty-state tile: create a call link.
    OpenLinkCreate,
    /// Kebab: join with a link.
    OpenLinkJoin,
    /// Open a peer's chat (favorite row body, detail
    /// message action). Calling is a separate tap.
    OpenChat(String),
    /// Start a call to a peer in this kind (call-back,
    /// favorite discs, picker discs, detail actions).
    StartCall {
        /// The peer chat's id.
        peer_id: String,
        /// Voice or video.
        kind: CallKind,
    },
    /// Picker row tap: select, dial nothing. Enter on the
    /// selection dials voice through [`Self::PickerEnter`].
    SelectPickerContact(String),
    /// Enter in the picker: dial the selected row, voice.
    PickerEnter,
    /// One dialpad key.
    DialKey(&'static str),
    /// Dialpad confirm: look the number up, then call it.
    DialSubmit,
    /// Pick the link kind in the create dialog.
    SetLinkKind(CallKind),
    /// Flip Require approval to join in the create dialog.
    ToggleLinkApproval,
    /// Create the link with the standing choices.
    CreateLink,
    /// Copy the created or previewed link.
    CopyLink(String),
    /// Share the previewed link through the OS share sheet.
    ShareLink(String),
    /// Open the send-link picker for this URL.
    OpenLinkSend {
        /// The link to send.
        url: String,
        /// From the join dialog rather than the create one.
        from_join: bool,
    },
    /// Send the standing link to this chat as a message.
    SendLinkTo(String),
    /// Preview the typed join link. Fires as the field
    /// settles; the state dedupes repeat dispatches.
    PreviewLink,
    /// Join the previewed link call.
    JoinLink,
    /// Accept the incoming call.
    AcceptCall,
    /// Decline the incoming call.
    DeclineCall,
    /// End the live call.
    EndCall,
    /// Flip mute, speaker, camera or hand.
    /// [`CallsState::apply`] flips the display and queues
    /// the backup; the caller reads the value to send off
    /// the active call and settles or fails the queue.
    ToggleControl(ControlKind),
    /// Send this reaction, or clear it when it already
    /// stands. `apply` settles the display; the caller
    /// sends [`ActiveCall::my_reaction`].
    SendReaction(String),
    /// Open the add-people picker from the stage.
    OpenInvitePicker,
    /// Invite this contact into the live call.
    InviteParticipant(String),
    /// Admit one waiting user.
    AdmitWaiting(String),
    /// Deny one waiting user.
    DenyWaiting(String),
    /// Flip waiting-room approval on the live call.
    ToggleApproval(bool),
    /// Pin a participant's tile to the stage.
    PinStageParticipant(String),
    /// Ask to clear this peer's history (detail page).
    AskClearPeerHistory,
    /// Confirmed: delete this peer's history entries.
    ClearPeerHistory(String),
}

/// Callback into the caller entity, one action per tap. A
/// plain function pointer, like `business::BusinessHandler`.
pub type CallsHandler<T> = fn(&mut T, CallsAction, &mut Context<T>);

// ----------------------------------------------------------------
// State
// ----------------------------------------------------------------

/// Calls state the caller entity owns: the open page and
/// sheet, searches and filter, picker selection, the dial
/// sheet, both link dialogs, and the one live call.
/// History and contacts stay with the caller and arrive
/// per frame in [`CallsProps`], so they can be rebuilt
/// without stale copies.
#[derive(Debug, Clone, Default)]
pub struct CallsState {
    /// The open panel page.
    pub page: CallsPage,
    /// The dialog or menu above the panel, if any.
    pub sheet: Sheet,
    /// Panel search text as typed.
    pub search: String,
    /// Portrait search pill unfolded. The wide panel's pill
    /// is always open and ignores this.
    pub search_open: bool,
    /// All / Missed filter.
    pub filter: CallFilter,
    /// New-call picker search text.
    pub picker_search: String,
    /// Picker selection: a row tap selects and nothing
    /// else; no row is selected at rest.
    pub picker_selected: Option<String>,
    /// The dial sheet.
    pub dial: DialState,
    /// Create dialog: the kind the link will be. Video at
    /// rest, the egui default.
    pub link_create_kind: CallKind,
    /// Create dialog: Require approval to join.
    pub link_create_approval: bool,
    /// The created link, once the backend answers. Its
    /// approval choice rides to the join.
    pub link_created: Option<CreatedLink>,
    /// Join dialog link text as typed or pasted.
    pub link_input: String,
    /// Join preview, once the backend answers. It counts
    /// as the field's preview only while the field holds
    /// the attempted text or the canonical URL.
    pub link_preview: Option<LinkPreview>,
    /// The trimmed text the standing resolution was
    /// dispatched for; a repeat dispatch is not repeated.
    pub link_attempt: String,
    /// Join dialog inline error, in user words, shown
    /// inside the dialog under the field, never only as a
    /// toast.
    pub link_error: Option<String>,
    /// A link create or preview is in flight.
    pub link_busy: bool,
    /// Send-link picker: the URL it will send.
    pub link_send_url: String,
    /// Send-link picker search text.
    pub link_send_search: String,
    /// Invite picker search text.
    pub invite_search: String,
    /// The field the caller's editor is editing, for the
    /// accent edge.
    pub focused: Option<Field>,
    /// The one live call, if any.
    pub active: Option<ActiveCall>,
    /// An incoming call waiting for the stage to clear.
    pub pending_incoming: Option<PendingIncoming>,
    /// Scroll positions of the virtualized history and
    /// favorites lists, kept across frames.
    pub history_scroll: crate::r#virtual::ListScroll,
    /// The favorites page list's scroll position.
    pub favorites_scroll: crate::r#virtual::ListScroll,
}

impl CallsState {
    /// Fresh state with the egui defaults: video link kind,
    /// approval off, All filter, list page, no sheet.
    #[must_use]
    pub fn new() -> Self {
        Self { link_create_kind: CallKind::Video, ..Self::default() }
    }

    /// Whether a call holds the stage. A second call start
    /// is refused by the caller with the already-in-progress
    /// wording; this is the fact it checks.
    #[must_use]
    pub fn call_in_progress(&self) -> bool {
        self.active.as_ref().is_some_and(|call| call.phase.is_live())
    }

    /// The join preview that still belongs to the field:
    /// the field holds the attempted text or the canonical
    /// URL. Editing the field past either orphans it, and
    /// an orphaned preview never paints as this link's.
    #[must_use]
    pub fn standing_preview(&self) -> Option<&LinkPreview> {
        let preview = self.link_preview.as_ref()?;
        let field = self.link_input.trim();
        (field == self.link_attempt || field == preview.url).then_some(preview)
    }

    /// The approval choice armed for a join of `url`: the
    /// created link's choice when the joined URL is the one
    /// this device created, else `None`. Applied once the
    /// link call goes Active, never at creation.
    #[must_use]
    pub fn join_approval_for(&self, url: &str) -> Option<bool> {
        self.link_created
            .as_ref()
            .filter(|created| created.url == url)
            .map(|created| created.approval)
    }

    // -- backend event intake -----------------------------------

    /// An incoming call arrived. It takes the stage when
    /// free; while another call holds it, the first such
    /// call waits and later ones are dropped, the backend's
    /// ringing-slot rule. Returns whether it was kept.
    pub fn note_incoming(&mut self, incoming: PendingIncoming) -> bool {
        if !self.call_in_progress() {
            self.active = Some(incoming.present());
            true
        } else if self.pending_incoming.is_none() {
            self.pending_incoming = Some(incoming);
            true
        } else {
            false
        }
    }

    /// This device placed a call: it takes the stage in
    /// Ringing, or Connecting for a link join. Refused
    /// while another call stands; the caller says so.
    pub fn note_outgoing(&mut self, call: ActiveCall) -> bool {
        if self.call_in_progress() {
            return false;
        }
        self.active = Some(call);
        true
    }

    /// The live call moved phase. Active stamps connected;
    /// Ended clears the stage and presents a waiting
    /// incoming call. Returns the ended call so the caller
    /// can write its history record, or `None`.
    pub fn note_phase(&mut self, phase: CallPhase) -> Option<ActiveCall> {
        let call = self.active.as_mut()?;
        call.phase = phase;
        call.action_pending = false;
        if phase == CallPhase::Active {
            call.connected = true;
        }
        if phase != CallPhase::Ended {
            return None;
        }
        let ended = self.active.take()?;
        if let Some(waiting) = self.pending_incoming.take() {
            self.active = Some(waiting.present());
        }
        Some(ended)
    }

    /// Another device answered or declined the ringing
    /// call: it ends as AnsweredElsewhere, never as missed.
    pub fn note_ended_elsewhere(&mut self) -> Option<ActiveCall> {
        if let Some(call) = self.active.as_mut() {
            call.ended_elsewhere = true;
        }
        self.note_phase(CallPhase::Ended)
    }

    /// One second of talk time. Only Active counts; a tick
    /// racing a phase change is eaten.
    pub fn tick(&mut self) {
        if let Some(call) = self.active.as_mut() {
            if call.phase == CallPhase::Active {
                call.seconds = call.seconds.saturating_add(1);
            }
        }
    }

    /// The backend answered a link creation.
    pub fn note_link_created(&mut self, created: CreatedLink) {
        self.link_busy = false;
        self.link_created = Some(created);
    }

    /// The backend answered a link preview for the
    /// attempted text. A preview for text the field no
    /// longer holds is dropped, never painted.
    pub fn note_link_preview(&mut self, preview: LinkPreview) {
        self.link_busy = false;
        if self.link_input.trim() == self.link_attempt || self.link_input.trim() == preview.url {
            self.link_preview = Some(preview);
            self.link_error = None;
        }
    }

    /// A link create or preview failed, in user words.
    pub fn note_link_failed(&mut self, message: String) {
        self.link_busy = false;
        self.link_error = Some(message);
    }

    /// The dial lookup answered not-on-WhatsApp, for the
    /// exact number dispatched. A stale answer is dropped.
    pub fn note_dial_not_found(&mut self, phone: &str) {
        if self.dial.checking.as_deref() == Some(phone) {
            self.dial.checking = None;
            self.dial.not_found = Some(phone.to_owned());
            self.dial.error = None;
        }
    }

    /// The dial lookup failed, in user words. A failure is
    /// an error line, never a not-found line.
    pub fn note_dial_failed(&mut self, message: String) {
        self.dial.checking = None;
        self.dial.error = Some(message);
    }

    /// The dial lookup resolved: the sheet closes and the
    /// caller places the voice call to the resolved peer.
    pub fn note_dial_resolved(&mut self) {
        self.dial.checking = None;
        self.dial.not_found = None;
        self.dial.error = None;
        if self.sheet == Sheet::Dialpad {
            self.sheet = Sheet::None;
        }
    }

    fn close_sheet(&mut self) {
        self.sheet = match self.sheet {
            // Closing the send picker without sending returns
            // to the join dialog it was opened from.
            Sheet::LinkSend { from_join: true } => Sheet::LinkJoin,
            _ => Sheet::None,
        };
        self.picker_selected = None;
        self.focused = None;
    }

    /// Fold one tap into the state. Returns `true` when the
    /// action settled here; `false` hands it back to the
    /// caller, which owns the account, the sends and the OS.
    /// Optimistic flips settle the display and still return
    /// `false` (the caller sends); guarded submits return
    /// `true` when the guard ate the tap. See the module
    /// note.
    pub fn apply(&mut self, action: CallsAction) -> bool {
        match action {
            CallsAction::Back => match self.page.parent() {
                Some(parent) => {
                    self.page = parent;
                    true
                }
                None => false,
            },
            CallsAction::SeeAllFavorites => {
                self.page = CallsPage::FavoritesAll;
                true
            }
            CallsAction::OpenHistoryDetail(peer_id) => {
                self.page = CallsPage::HistoryDetail { peer_id };
                true
            }
            CallsAction::FocusField(field) => {
                self.focused = Some(field);
                true
            }
            CallsAction::ClearSearch(field) => {
                match field {
                    Field::PanelSearch => self.search.clear(),
                    Field::PickerSearch => self.picker_search.clear(),
                    Field::LinkInput => {
                        self.link_input.clear();
                        self.link_preview = None;
                        self.link_attempt.clear();
                        self.link_error = None;
                    }
                    Field::LinkSendSearch => self.link_send_search.clear(),
                    Field::InviteSearch => self.invite_search.clear(),
                }
                true
            }
            CallsAction::ToggleSearch => {
                self.search_open = !self.search_open;
                if !self.search_open {
                    self.search.clear();
                }
                true
            }
            CallsAction::SetFilter(filter) => {
                self.filter = filter;
                true
            }
            CallsAction::OpenKebab => {
                self.sheet = Sheet::Kebab;
                true
            }
            CallsAction::CloseSheet => {
                self.close_sheet();
                true
            }
            CallsAction::OpenNewCallPicker => {
                self.picker_search.clear();
                self.picker_selected = None;
                self.sheet = Sheet::NewCallPicker;
                true
            }
            CallsAction::OpenDialpad => {
                self.dial = DialState::default();
                self.sheet = Sheet::Dialpad;
                true
            }
            CallsAction::OpenLinkCreate => {
                self.link_created = None;
                self.link_error = None;
                self.sheet = Sheet::LinkCreate;
                true
            }
            CallsAction::OpenLinkJoin => {
                self.link_preview = None;
                self.link_attempt.clear();
                self.link_error = None;
                self.sheet = Sheet::LinkJoin;
                true
            }
            CallsAction::SelectPickerContact(id) => {
                self.picker_selected = Some(id);
                true
            }
            CallsAction::DialKey(key) => {
                self.dial.press(key);
                true
            }
            CallsAction::DialSubmit => {
                if !self.dial.can_submit() {
                    return true;
                }
                self.dial.not_found = None;
                self.dial.error = None;
                self.dial.checking = Some(self.dial.number.trim().to_owned());
                false
            }
            CallsAction::SetLinkKind(kind) => {
                self.link_create_kind = kind;
                true
            }
            CallsAction::ToggleLinkApproval => {
                self.link_create_approval = !self.link_create_approval;
                true
            }
            CallsAction::CreateLink => {
                if self.link_busy || self.link_created.is_some() {
                    return true;
                }
                self.link_busy = true;
                self.link_error = None;
                false
            }
            CallsAction::OpenLinkSend { url, from_join } => {
                self.link_send_url = url;
                self.link_send_search.clear();
                self.sheet = Sheet::LinkSend { from_join };
                true
            }
            CallsAction::PreviewLink => {
                let link = self.link_input.trim().to_owned();
                if link.is_empty() {
                    // The empty error is the state's to paint;
                    // its wording resolves at render so a locale
                    // switch rewords it. Stored as the key.
                    self.link_error = Some("call.link_error_empty".to_owned());
                    return true;
                }
                if self.link_busy || link == self.link_attempt {
                    return true;
                }
                self.link_preview = None;
                self.link_error = None;
                self.link_attempt = link;
                self.link_busy = true;
                false
            }
            CallsAction::OpenInvitePicker => {
                self.invite_search.clear();
                self.sheet = Sheet::InvitePicker;
                true
            }
            CallsAction::AskClearPeerHistory => {
                self.sheet = Sheet::ClearPeerHistory;
                true
            }
            CallsAction::AcceptCall | CallsAction::DeclineCall | CallsAction::EndCall => {
                let Some(call) = self.active.as_mut() else {
                    return true;
                };
                if call.action_pending || !call.phase.is_live() {
                    return true;
                }
                if matches!(action, CallsAction::DeclineCall) {
                    call.declined = true;
                }
                call.action_pending = true;
                false
            }
            CallsAction::ToggleControl(kind) => {
                // The flip settles the display here; returning
                // false hands the send to the caller. A phase
                // that cannot perform it eats the tap.
                match self.active.as_mut() {
                    Some(call) => call.flip_control(kind).is_none(),
                    None => true,
                }
            }
            CallsAction::SendReaction(emoji) => match self.active.as_mut() {
                Some(call) => call.send_reaction(&emoji).is_none(),
                None => true,
            },
            CallsAction::AdmitWaiting(id) | CallsAction::DenyWaiting(id) => {
                let Some(call) = self.active.as_mut() else {
                    return true;
                };
                if call.waiting_pending(&id) {
                    return true;
                }
                call.note_waiting_send(&id);
                false
            }
            CallsAction::ToggleApproval(required) => {
                let Some(call) = self.active.as_mut() else {
                    return true;
                };
                call.note_approval_send(required);
                if let Some(waiting) = call.waiting.as_mut() {
                    waiting.approval_required = required;
                }
                false
            }
            CallsAction::InviteParticipant(id) => {
                let Some(call) = self.active.as_mut() else {
                    return true;
                };
                call.note_invite_send(&id);
                self.sheet = Sheet::None;
                false
            }
            CallsAction::PinStageParticipant(id) => {
                if let Some(call) = self.active.as_mut() {
                    call.stage_participant = Some(id);
                }
                true
            }
            CallsAction::SendLinkTo(_) => {
                self.sheet = Sheet::None;
                false
            }
            CallsAction::ClearPeerHistory(_) => {
                self.sheet = Sheet::None;
                self.page = CallsPage::List;
                false
            }
            // The caller's: fetches, chat opens, call starts,
            // picker Enter, clipboard, share, join.
            CallsAction::RetryHistory
            | CallsAction::OpenChat(_)
            | CallsAction::StartCall { .. }
            | CallsAction::PickerEnter
            | CallsAction::CopyLink(_)
            | CallsAction::ShareLink(_)
            | CallsAction::JoinLink => false,
        }
    }
}

// ----------------------------------------------------------------
// Props
// ----------------------------------------------------------------

/// Everything one frame of the Calls surfaces paints.
/// Every list is the caller's; an empty list renders its
/// empty state, never invented calls or contacts.
#[derive(Debug, Clone, Copy)]
pub struct CallsProps<'a> {
    /// Tokens for the active scheme.
    pub theme: Theme,
    /// Interface locale.
    pub locale: Locale,
    /// Caller-owned calls state.
    pub state: &'a CallsState,
    /// The roster: favorites, picker and send-link draw
    /// from it; history rows resolve names and photos
    /// through it.
    pub contacts: &'a [Contact],
    /// Call history, newest first.
    pub history: &'a [HistoryEntry],
    /// Where the history load stands.
    pub history_load: &'a LoadState,
    /// Portrait slice: big title, search icon, chip strip,
    /// New call pill. The wide panel is the default.
    pub portrait: bool,
    /// Live mode: calls can start. In the offline demo a
    /// call tap opens the chat instead, never a fake call;
    /// the caller enforces it, the surfaces paint the same.
    pub live_mode: bool,
    /// A camera can open on this machine. While false the
    /// camera disc leaves the in-call stage row; the video
    /// call action on list rows stands regardless, as
    /// native paints it.
    pub camera_available: bool,
    /// Caller's clock, unix seconds, for relative days.
    pub now_unix: i64,
    /// Caller's zone offset in minutes east of UTC.
    pub tz_offset_minutes: i32,
    /// Paint the encryption footer under the panel. The
    /// single-pane slice drops it, as the egui panel does.
    pub e2ee_footer: bool,
    /// Content width the empty-state tiles size off,
    /// padding excluded.
    pub width: f32,
}

impl<'a> CallsProps<'a> {
    /// The roster contact behind an id, when it stands.
    #[must_use]
    pub fn contact(&self, id: &str) -> Option<&'a Contact> {
        self.contacts.iter().find(|c| c.id == id)
    }
}

// ----------------------------------------------------------------
// Render helpers
// ----------------------------------------------------------------

/// A round icon control: hit target, hover wash, one
/// action, an a11y button node naming the action. Icon
/// controls nest inside pressable rows (the favorite and
/// picker call discs, the history info and call-back
/// discs): the tap stops here so the row under it never
/// also fires, which on a history row would place the
/// call-back behind a tap meant only to open call info.
#[allow(clippy::too_many_arguments)]
fn icon_button<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    icon: Icon,
    label: String,
    color: Color,
    action: CallsAction,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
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
            cx.stop_propagation();
            on_action(this, action.clone(), cx);
        }));
    node.apply(button)
}

/// A pill action button; disabled rests in the search rung
/// and answers no click, so a blocked submit looks blocked.
#[allow(clippy::too_many_arguments)]
fn pill_button<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    label: String,
    enabled: bool,
    primary: bool,
    action: CallsAction,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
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

/// The green outline See all pill: accent ring, accent
/// label, panel fill that washes on hover.
fn see_all_pill<T: 'static>(
    theme: Theme,
    locale: Locale,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let label = s("calls.see_all", locale).to_owned();
    let node = a11y::button(label.clone());
    let pill = div()
        .id("calls-see-all")
        .h(px(28.0))
        .px(px(theme.spacing.s3))
        .rounded_full()
        .border_1()
        .border_color(colors.accent.gpui())
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(theme.type_scale.body2))
        .text_color(colors.accent.gpui())
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(label)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, CallsAction::SeeAllFavorites, cx);
        }));
    node.apply(pill)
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
    focused: Option<Field>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let empty = query.is_empty();
    let node = a11y::search_input(placeholder.to_owned(), query.to_owned(), placeholder.to_owned());
    let mut row = div()
        .id(id)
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
            on_action(this, CallsAction::FocusField(field), cx);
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
                // The clear disc nests in the focusable
                // pill: clearing must not also refocus it.
                cx.stop_propagation();
                on_action(this, CallsAction::ClearSearch(field), cx);
            }));
        row = row.child(clear_node.apply(clear));
    }
    node.apply(row)
}

/// Section header: semibold label, optional See all pill
/// at the right edge.
fn section_header<T: 'static>(
    theme: Theme,
    locale: Locale,
    label: &str,
    see_all: bool,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let mut row = div()
        .px(px(theme.spacing.s4))
        .pt(px(theme.spacing.s3_5))
        .pb(px(theme.spacing.s1))
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.colors.text_primary.gpui())
                .child(label.to_owned()),
        );
    if see_all {
        row = row.child(see_all_pill(theme, locale, cx, on_action));
    }
    row
}

/// One filter chip: selected rests in the active chip
/// fill with the accent label, the shared chip shape.
fn filter_chip<T: 'static>(
    theme: Theme,
    locale: Locale,
    filter: CallFilter,
    selected: bool,
    position: usize,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let label = s(filter.label_key(), locale).to_owned();
    let node = a11y::tab(label.clone(), selected, position, CallFilter::ALL.len());
    let chip = div()
        .id(("calls-filter", position))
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
            on_action(this, CallsAction::SetFilter(filter), cx);
        }));
    node.apply(chip)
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

/// A toggle row: label and optional caption left, switch
/// right, whole row tappable, switch state announced.
#[allow(clippy::too_many_arguments)]
fn toggle_row<T: 'static>(
    theme: Theme,
    id: &'static str,
    label: String,
    caption: Option<String>,
    on: bool,
    action: CallsAction,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let node = a11y::switch(label.clone(), on);
    let row = div()
        .id(id)
        .min_h(px(52.0))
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
    id: &'static str,
    label: String,
    selected: bool,
    position: usize,
    size: usize,
    action: CallsAction,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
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
        .min_h(px(52.0))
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

/// A dialog sheet over the panel: scrim, centered card at
/// the dialog radius, title row with the close control.
/// The X closes; Escape and backdrop dismissal are the
/// shell's, through the same CloseSheet action.
fn sheet<T: 'static>(
    theme: Theme,
    locale: Locale,
    title: String,
    body: AnyElement,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let colors = theme.colors;
    let node = a11y::dialog(title.clone());
    let card = div()
        .id("calls-sheet-card")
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
                        .text_size(px(theme.type_scale.dialog_title))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_primary.gpui())
                        .child(title),
                )
                .child(icon_button(
                    theme,
                    "calls-sheet-close",
                    Icon::X,
                    s("common.close", locale).to_owned(),
                    colors.text_secondary,
                    CallsAction::CloseSheet,
                    cx,
                    on_action,
                )),
        )
        .child(
            div()
                .id("calls-sheet-scroll")
                .overflow_y_scroll()
                .px(px(theme.spacing.s6))
                .pb(px(theme.spacing.s6))
                .flex()
                .flex_col()
                .child(body),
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
        .child(node.apply(card))
}

/// The inline error line under a dialog field, danger ink
/// at caption size. A stored locale key resolves here so a
/// locale switch rewords it; a backend message paints
/// verbatim.
fn error_line(theme: Theme, locale: Locale, error: &str) -> Div {
    let text = if error.starts_with("call.") || error.starts_with("calls.") {
        s(error, locale).to_owned()
    } else {
        error.to_owned()
    };
    div()
        .pt(px(theme.spacing.s2))
        .text_size(px(theme.type_scale.caption))
        .line_height(px(theme.type_scale.leading_caption))
        .text_color(theme.colors.danger.gpui())
        .child(text)
}

/// Loading rows: neutral bars at row rhythm, never the
/// empty text while a fetch stands.
fn loading_rows(theme: Theme, count: usize) -> Div {
    let colors = theme.colors;
    div().flex().flex_col().children((0..count).map(|i| {
        div()
            .id(("calls-loading", i))
            .h(px(ROW_H))
            .px(px(theme.spacing.s4))
            .flex()
            .items_center()
            .gap(px(theme.spacing.s3))
            .child(div().size(px(49.0)).flex_none().rounded_full().bg(colors.bg_tile.gpui()))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing.s2))
                    .child(
                        div().h(px(12.0)).w(px(140.0)).rounded(px(6.0)).bg(colors.bg_tile.gpui()),
                    )
                    .child(
                        div().h(px(10.0)).w(px(90.0)).rounded(px(5.0)).bg(colors.bg_tile.gpui()),
                    ),
            )
    }))
}

// ----------------------------------------------------------------
// Panel render
// ----------------------------------------------------------------

/// The Calls panel: header, search, the open page, the
/// encryption footer, and whichever sheet stands above.
/// The caller places it as the left panel (440pt) or the
/// portrait pane; the stage is [`render_overlay`].
pub fn render<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let body: AnyElement = match &props.state.page {
        CallsPage::List => list_body(props, cx, on_action).into_any_element(),
        CallsPage::FavoritesAll => favorites_page(props, cx, on_action).into_any_element(),
        CallsPage::HistoryDetail { peer_id } => {
            history_detail(props, peer_id, cx, on_action).into_any_element()
        }
    };
    // Past the virtualization line the list and favorites
    // bodies own their scroller (the uniform row list);
    // below it every page keeps the standing whole-body
    // scroll, favorites section included.
    let virtualized = match &props.state.page {
        CallsPage::List => crate::r#virtual::virtualizes(
            visible_rows(props.history, props.contacts, props.state.filter, &props.state.search)
                .len(),
        ),
        CallsPage::FavoritesAll => crate::r#virtual::virtualizes(
            favorite_contacts(props.contacts, &props.state.search).len(),
        ),
        CallsPage::HistoryDetail { .. } => false,
    };
    let mut panel = div()
        .relative()
        .w(px(WIDTH))
        .h_full()
        .flex()
        .flex_col()
        .bg(theme.colors.bg_panel.gpui())
        .text_color(theme.colors.text_primary.gpui())
        .child(panel_header(props, cx, on_action));
    panel = if virtualized {
        panel.child(body)
    } else {
        panel.child(
            div()
                .id("calls-scroll")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .pb(px(theme.spacing.s6))
                .child(body),
        )
    };
    if props.e2ee_footer && !props.portrait {
        panel = panel.child(e2ee_footer(props));
    }
    if let Some(sheet) = render_sheet(props, cx, on_action) {
        panel = panel.child(sheet);
    }
    panel
}

/// Panel header. Wide: title, kebab, green new-call
/// circle, search pill under. Portrait: big title, search
/// icon and New call pill at the right, the pill unfolding
/// under while search stands open, then the chip strip.
/// Detail and favorites pages swap in a back arrow and
/// their own title, the native drill.
fn panel_header<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let state = props.state;
    let (title, back) = match &state.page {
        CallsPage::List => (s("nav.calls", locale).to_owned(), false),
        CallsPage::FavoritesAll => (s("calls.favorites", locale).to_owned(), true),
        CallsPage::HistoryDetail { peer_id } => {
            let name = props
                .contact(peer_id)
                .map(|c| c.name.clone())
                .or_else(|| {
                    props
                        .history
                        .iter()
                        .find(|e| &e.peer_id == peer_id)
                        .and_then(|e| e.peer_name.clone())
                })
                .unwrap_or_else(|| s("call.unknown_caller", locale).to_owned());
            (name, true)
        }
    };
    let mut row = div()
        .px(px(theme.spacing.s4))
        .pt(px(theme.spacing.s4))
        .pb(px(theme.spacing.s2))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2));
    if back {
        row = row.child(icon_button(
            theme,
            "calls-back",
            Icon::ArrowBack,
            s("common.back", locale).to_owned(),
            colors.text_primary,
            CallsAction::Back,
            cx,
            on_action,
        ));
    }
    row = row.child(
        div()
            .flex_1()
            .overflow_hidden()
            .truncate()
            .text_size(px(theme.type_scale.heading))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text_primary.gpui())
            .child(title),
    );
    if matches!(state.page, CallsPage::List) {
        if props.portrait {
            row = row
                .child(icon_button(
                    theme,
                    "calls-search-toggle",
                    Icon::Search,
                    s("calls.search_hint", locale).to_owned(),
                    colors.text_primary,
                    CallsAction::ToggleSearch,
                    cx,
                    on_action,
                ))
                .child(pill_button(
                    theme,
                    "calls-new-call",
                    s("calls.new_call", locale).to_owned(),
                    true,
                    true,
                    CallsAction::OpenNewCallPicker,
                    cx,
                    on_action,
                ));
        } else {
            row = row
                .child(icon_button(
                    theme,
                    "calls-kebab",
                    Icon::MoreVert,
                    s("conversation.more_options", locale).to_owned(),
                    colors.text_secondary,
                    CallsAction::OpenKebab,
                    cx,
                    on_action,
                ))
                .child(new_call_circle(props, cx, on_action));
        }
    }
    let mut header = div().flex().flex_col().child(row);
    if matches!(state.page, CallsPage::List) && (!props.portrait || state.search_open) {
        header = header.child(div().px(px(theme.spacing.s4)).pb(px(theme.spacing.s2)).child(
            search_field(
                theme,
                locale,
                "calls-search",
                &state.search,
                s("calls.search_hint", locale),
                Field::PanelSearch,
                state.focused,
                cx,
                on_action,
            ),
        ));
    }
    if props.portrait && matches!(state.page, CallsPage::List) {
        header = header.child(
            div()
                .px(px(theme.spacing.s4))
                .pb(px(theme.spacing.s2))
                .flex()
                .gap(px(theme.spacing.s2))
                .children(CallFilter::ALL.into_iter().enumerate().map(|(i, filter)| {
                    filter_chip(theme, locale, filter, state.filter == filter, i + 1, cx, on_action)
                })),
        );
    }
    header
}

/// The full green circle for a new call, AddCall glyph on
/// the accent fill.
fn new_call_circle<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let label = s("calls.new_call", props.locale).to_owned();
    let node = a11y::button(label);
    let circle = div()
        .id("calls-new-call")
        .size(px(40.0))
        .flex_none()
        .rounded_full()
        .bg(colors.accent.gpui())
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(icons::element(Icon::AddCall, icons::SIZE_MENU, colors.on_accent, true))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, CallsAction::OpenNewCallPicker, cx);
        }));
    node.apply(circle)
}

/// The encryption line at the panel foot, calls variant:
/// lock glyph, prefix, then the encrypted phrase in the
/// accent, the native footer construction.
fn e2ee_footer(props: &CallsProps<'_>) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    div()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s3))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s1_5))
        .child(icons::element(Icon::Lock, icons::SIZE_BADGE, colors.text_faint, false))
        .child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_faint.gpui())
                .child(s("e2ee.calls_prefix", props.locale).to_owned()),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.accent.gpui())
                .child(s("e2ee.phrase", props.locale).to_owned()),
        )
}

/// The list page: Favorites over Recent, with the load
/// states in their precedence. Content on screen wins over
/// a later failure; loading never paints the empty text;
/// an empty log paints the empty state and its tiles; a
/// search or filter with no rows paints the no-match
/// state, and the favorites still stand above it in
/// portrait, where they ride outside Recent's states.
fn list_body<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let locale = props.locale;
    let state = props.state;
    let favorites = if state.filter == CallFilter::Missed {
        Vec::new()
    } else {
        favorite_contacts(props.contacts, &state.search)
    };
    let rows = visible_rows(props.history, props.contacts, state.filter, &state.search);
    let mut body = div().flex().flex_col();
    if !favorites.is_empty() && (!props.history.is_empty() || props.portrait) {
        body = body.child(favorites_section(props, &favorites, cx, on_action));
    }
    if props.history.is_empty() {
        return match props.history_load {
            LoadState::Loading => body.child(loading_rows(theme, 6)),
            LoadState::Failed(message) => body.child(failed_state(props, message, cx, on_action)),
            LoadState::Ready => body.child(empty_state(props, cx, on_action)),
        };
    }
    if rows.is_empty() {
        return body.child(no_match_state(props));
    }
    body =
        body.child(section_header(theme, locale, s("calls.recent", locale), false, cx, on_action));
    let total = rows.len();
    if crate::r#virtual::virtualizes(total) {
        // The chat list pattern: grouped rows snapshot
        // owned with their contact seat, only the visible
        // window builds; favorites and the Recent header
        // stand pinned while history scrolls under them.
        let snapshot: Rc<[(GroupedRow, Option<Contact>)]> = rows
            .into_iter()
            .map(|row| {
                let contact = props.contact(&row.entry.peer_id).cloned();
                (row, contact)
            })
            .collect::<Vec<_>>()
            .into();
        let (now_unix, tz) = (props.now_unix, props.tz_offset_minutes);
        return body.flex_1().min_h(px(0.0)).child(
            div().flex_1().min_h(px(0.0)).child(
                uniform_list(
                    "calls-recent-rows",
                    total,
                    cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                        range
                            .map(|index| {
                                let (row, contact) = &snapshot[index];
                                history_row(
                                    theme,
                                    locale,
                                    now_unix,
                                    tz,
                                    row,
                                    contact.as_ref(),
                                    index + 1,
                                    total,
                                    cx,
                                    on_action,
                                )
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(state.history_scroll.handle())
                .size_full(),
            ),
        );
    }
    body.children(rows.into_iter().enumerate().map(|(i, row)| {
        history_row(
            theme,
            locale,
            props.now_unix,
            props.tz_offset_minutes,
            &row,
            props.contact(&row.entry.peer_id),
            i + 1,
            total,
            cx,
            on_action,
        )
    }))
}

/// Favorites section: header with See all, three rows.
fn favorites_section<T: 'static>(
    props: &CallsProps<'_>,
    favorites: &[&Contact],
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let total = favorites.len().min(FAVORITES_COLLAPSED);
    div()
        .flex()
        .flex_col()
        .child(section_header(
            theme,
            props.locale,
            s("calls.favorites", props.locale),
            true,
            cx,
            on_action,
        ))
        .children(favorites.iter().take(FAVORITES_COLLAPSED).enumerate().map(|(i, contact)| {
            favorite_row(theme, props.locale, contact, i + 1, total, cx, on_action)
        }))
}

/// The full Favorites page: every favorite row, same
/// actions as the section.
fn favorites_page<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let favorites = favorite_contacts(props.contacts, &props.state.search);
    if favorites.is_empty() {
        return no_match_state(props);
    }
    let total = favorites.len();
    let (theme, locale) = (props.theme, props.locale);
    if crate::r#virtual::virtualizes(total) {
        let snapshot: Rc<[Contact]> = favorites.into_iter().cloned().collect::<Vec<_>>().into();
        return div().flex_1().min_h(px(0.0)).flex().flex_col().child(
            div().flex_1().min_h(px(0.0)).child(
                uniform_list(
                    "calls-favorites-rows",
                    total,
                    cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                        range
                            .map(|index| {
                                favorite_row(
                                    theme,
                                    locale,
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
                .track_scroll(props.state.favorites_scroll.handle())
                .size_full(),
            ),
        );
    }
    div().flex().flex_col().children(
        favorites
            .into_iter()
            .enumerate()
            .map(|(i, contact)| favorite_row(theme, locale, contact, i + 1, total, cx, on_action)),
    )
}

/// One favorite row: avatar, name, video and voice discs
/// at the trailing edge. The row body opens the chat; the
/// discs start real calls.
#[allow(clippy::too_many_arguments)]
fn favorite_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    contact: &Contact,
    position: usize,
    total: usize,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let node = a11y::list_item(contact.name.clone(), false, position, total);
    let peer_id = contact.id.clone();
    let mut row = div()
        .id(("calls-favorite", position))
        .h(px(ROW_H))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(avatar_kind(
            theme,
            &contact.name,
            if contact.group {
                crate::avatar::AvatarKind::Group
            } else {
                crate::avatar::AvatarKind::Person
            },
            contact.avatar.as_ref(),
            49.0,
        ))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(15.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary.gpui())
                .child(contact.name.clone()),
        );
    for kind in FAVORITE_CALL_KINDS {
        row = row.child(call_disc_button(
            theme,
            locale,
            ("calls-favorite-call", position * 2 + usize::from(kind.is_video())),
            kind,
            &contact.name,
            CallsAction::StartCall { peer_id: peer_id.clone(), kind },
            cx,
            on_action,
        ));
    }
    row = row.on_click(cx.listener(move |this, _event, _window, cx| {
        on_action(this, CallsAction::OpenChat(peer_id.clone()), cx);
    }));
    node.apply(row)
}

/// A trailing voice or video disc on a list row, named
/// "Voice call, Name" for assistive tech.
#[allow(clippy::too_many_arguments)]
fn call_disc_button<T: 'static>(
    theme: Theme,
    locale: Locale,
    id: impl Into<gpui::ElementId>,
    kind: CallKind,
    name: &str,
    action: CallsAction,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    icon_button(
        theme,
        id,
        kind.icon(),
        format!("{}, {}", s(kind.label_key(), locale), name),
        theme.colors.text_secondary,
        action,
        cx,
        on_action,
    )
}

/// One Recent row: avatar, name with the grouped count in
/// the secondary color, direction glyph with day, time and
/// duration under it (a missed call: the red Missed label,
/// then the day), call-back disc at the trailing edge in
/// the entry's kind, and the info target that opens the
/// history detail. The row body calls back, the egui
/// click rule; the detail is its own target so the two
/// never fight.
#[allow(clippy::too_many_arguments)]
fn history_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    now_unix: i64,
    tz_offset_minutes: i32,
    row: &GroupedRow,
    contact: Option<&Contact>,
    position: usize,
    total: usize,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let entry = &row.entry;
    let name =
        contact.map(|c| c.name.clone()).unwrap_or_else(|| entry.display_name(locale).to_owned());
    let subtitle = if entry.missed {
        missed_subtitle(entry, now_unix, tz_offset_minutes, locale)
    } else {
        day_time_line(entry, now_unix, tz_offset_minutes, locale)
    };
    let node = a11y::list_item(
        format!("{}{}, {}", name, row.count_suffix(), subtitle),
        false,
        position,
        total,
    );
    let glyph_color = if entry.missed { colors.danger } else { colors.accent };
    let subtitle_el: AnyElement = if entry.missed {
        div()
            .flex()
            .items_center()
            .gap(px(theme.spacing.s1))
            .child(
                div()
                    .text_size(px(theme.type_scale.caption))
                    .text_color(colors.danger.gpui())
                    .child(s("calls.missed", locale).to_owned()),
            )
            .child(
                div()
                    .text_size(px(theme.type_scale.caption))
                    .text_color(colors.text_secondary.gpui())
                    .child(format!(
                        "\u{00b7} {}",
                        relative_day(entry.started_at, now_unix, tz_offset_minutes, locale)
                    )),
            )
            .into_any_element()
    } else {
        div()
            .overflow_hidden()
            .truncate()
            .text_size(px(theme.type_scale.caption))
            .text_color(colors.text_secondary.gpui())
            .child(subtitle)
            .into_any_element()
    };
    let peer_id = entry.peer_id.clone();
    let kind = entry.kind;
    let element = div()
        .id(("calls-recent", position))
        .h(px(ROW_H))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(avatar(theme, &name, contact.and_then(|c| c.avatar.as_ref()), 49.0))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.half))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .overflow_hidden()
                                .truncate()
                                .text_size(px(15.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.text_primary.gpui())
                                .child(name.clone()),
                        )
                        .when(row.count > 1, |line| {
                            line.child(
                                div()
                                    .flex_none()
                                    .text_size(px(15.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text_secondary.gpui())
                                    .child(row.count_suffix()),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(theme.spacing.s1_5))
                        .child(icons::element(
                            entry.direction_icon(),
                            icons::SIZE_ROW,
                            glyph_color,
                            false,
                        ))
                        .child(subtitle_el),
                ),
        )
        .child(icon_button(
            theme,
            ("calls-recent-info", position),
            Icon::Info,
            format!("{}, {}", s("calls.history_detail", locale), name),
            colors.text_faint,
            CallsAction::OpenHistoryDetail(peer_id.clone()),
            cx,
            on_action,
        ))
        .child(icon_button(
            theme,
            ("calls-recent-back", position),
            kind.icon(),
            format!("{}, {}", s("calls.call_back", locale), name),
            colors.text_secondary,
            CallsAction::StartCall { peer_id: peer_id.clone(), kind },
            cx,
            on_action,
        ))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, CallsAction::StartCall { peer_id: peer_id.clone(), kind }, cx);
        }));
    node.apply(element)
}

/// Empty log: the call glyph disc, title, hint, and the
/// three action tiles (Start a call, New call link, Call
/// a number) in the measured arrangement, shrinking as one
/// piece in a narrower pane.
fn empty_state<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let tile = tile_edge(props.width);
    div()
        .px(px(theme.spacing.s6))
        .pt(px(theme.spacing.s6))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s3))
        .child(
            div()
                .size(px(72.0))
                .rounded_full()
                .bg(colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element(Icon::Phone, icons::SIZE_DISPLAY, colors.accent, false)),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.heading))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary.gpui())
                .child(s("calls.empty", locale).to_owned()),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .text_color(colors.text_secondary.gpui())
                .child(s("calls.empty_hint", locale).to_owned()),
        )
        .child(
            div()
                .pt(px(theme.spacing.s4))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(theme.spacing.s5))
                .child(
                    div()
                        .flex()
                        .gap(px((tile * 0.75).max(16.0)))
                        .child(action_tile(
                            props,
                            "calls-tile-start",
                            Icon::VideoCall,
                            s("empty.calls_start", locale),
                            tile,
                            CallsAction::OpenNewCallPicker,
                            cx,
                            on_action,
                        ))
                        .child(action_tile(
                            props,
                            "calls-tile-link",
                            Icon::Link,
                            s("empty.calls_link", locale),
                            tile,
                            CallsAction::OpenLinkCreate,
                            cx,
                            on_action,
                        )),
                )
                .child(action_tile(
                    props,
                    "calls-tile-dial",
                    Icon::Dialpad,
                    s("empty.calls_dial", locale),
                    tile,
                    CallsAction::OpenDialpad,
                    cx,
                    on_action,
                )),
        )
}

/// One empty-state action tile: glyph disc over its label.
#[allow(clippy::too_many_arguments)]
fn action_tile<T: 'static>(
    props: &CallsProps<'_>,
    id: &'static str,
    icon: Icon,
    label: &str,
    tile: f32,
    action: CallsAction,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let node = a11y::button(label.to_owned());
    let element = div()
        .id(id)
        .w(px(tile.max(72.0)))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s2))
        .cursor_pointer()
        .child(
            div()
                .size(px((tile * 0.55).max(48.0)))
                .rounded_full()
                .bg(colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element(icon, icons::SIZE_LARGE, colors.accent, false)),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.body2))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary.gpui())
                .child(label.to_owned()),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }));
    node.apply(element)
}

/// Search or filter matched nothing: the search glyph,
/// the no-match title and its caption. Never the empty-log
/// text; the log is not empty, the filter is.
fn no_match_state(props: &CallsProps<'_>) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    div()
        .px(px(theme.spacing.s6))
        .pt(px(theme.spacing.s6))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s3))
        .child(
            div()
                .size(px(72.0))
                .rounded_full()
                .bg(colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element(Icon::Search, icons::SIZE_DISPLAY, colors.text_faint, false)),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.body))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary.gpui())
                .child(s("calls.no_match", props.locale).to_owned()),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(s("chats.no_match_caption", props.locale).to_owned()),
        )
}

/// The history fetch failed with nothing to show: the
/// failure in user words, with its retry.
fn failed_state<T: 'static>(
    props: &CallsProps<'_>,
    message: &str,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    div()
        .px(px(theme.spacing.s6))
        .pt(px(theme.spacing.s6))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s3))
        .child(icons::element(Icon::Info, icons::SIZE_DISPLAY, colors.danger, false))
        .child(
            div()
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .text_color(colors.text_secondary.gpui())
                .child(message.to_owned()),
        )
        .child(pill_button(
            theme,
            "calls-retry-history",
            s("notice.retry", props.locale).to_owned(),
            true,
            false,
            CallsAction::RetryHistory,
            cx,
            on_action,
        ))
}

/// One peer's history detail: identity block, voice /
/// video / message actions, then that peer's entries
/// newest first and ungrouped, each with its direction,
/// day, time and duration, and the clear-history door at
/// the foot. The native phone call-info anatomy; see the
/// module note for its UNVERIFIED standing.
fn history_detail<T: 'static>(
    props: &CallsProps<'_>,
    peer_id: &str,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let contact = props.contact(peer_id);
    let entries = peer_entries(props.history, peer_id);
    let name = contact
        .map(|c| c.name.clone())
        .or_else(|| entries.first().and_then(|e| e.peer_name.clone()))
        .unwrap_or_else(|| s("call.unknown_caller", locale).to_owned());
    let address = contact
        .and_then(|c| c.address.clone())
        .or_else(|| entries.first().and_then(|e| e.address.clone()));
    let mut body = div()
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(theme.spacing.s6))
                .pt(px(theme.spacing.s5))
                .pb(px(theme.spacing.s4))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(theme.spacing.s2))
                .child(avatar(theme, &name, contact.and_then(|c| c.avatar.as_ref()), 80.0))
                .child(
                    div()
                        .text_size(px(theme.type_scale.heading))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_primary.gpui())
                        .child(name.clone()),
                )
                .when_some(address, |col, address| {
                    col.child(
                        div()
                            .text_size(px(theme.type_scale.body2))
                            .text_color(colors.text_secondary.gpui())
                            .child(address),
                    )
                }),
        )
        .child(detail_actions(props, peer_id, cx, on_action));
    if entries.is_empty() {
        return body.child(no_match_state(props));
    }
    body =
        body.child(section_header(theme, locale, s("calls.recent", locale), false, cx, on_action));
    let total = entries.len();
    body = body.children(
        entries
            .into_iter()
            .enumerate()
            .map(|(i, entry)| detail_entry_row(props, entry, i + 1, total, cx, on_action)),
    );
    body.child(
        div().px(px(theme.spacing.s4)).pt(px(theme.spacing.s5)).flex().justify_center().child(
            pill_button(
                theme,
                "calls-clear-peer-history",
                s("common.delete", locale).to_owned(),
                true,
                false,
                CallsAction::AskClearPeerHistory,
                cx,
                on_action,
            ),
        ),
    )
}

/// The detail page's action row: voice, video, message.
/// Discs with labels under,
/// the native identity-action construction.
fn detail_actions<T: 'static>(
    props: &CallsProps<'_>,
    peer_id: &str,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let row = div()
        .px(px(props.theme.spacing.s6))
        .pb(px(props.theme.spacing.s2))
        .flex()
        .justify_center()
        .gap(px(props.theme.spacing.s6))
        .child(detail_action(
            props,
            "calls-detail-voice",
            Icon::Phone,
            s("calls.voice", props.locale),
            CallsAction::StartCall { peer_id: peer_id.to_owned(), kind: CallKind::Voice },
            cx,
            on_action,
        ))
        .child(detail_action(
            props,
            "calls-detail-video",
            Icon::Video,
            s("calls.video", props.locale),
            CallsAction::StartCall { peer_id: peer_id.to_owned(), kind: CallKind::Video },
            cx,
            on_action,
        ));
    row.child(detail_action(
        props,
        "calls-detail-message",
        Icon::Chat,
        s("profile.message", props.locale),
        CallsAction::OpenChat(peer_id.to_owned()),
        cx,
        on_action,
    ))
}

/// One labeled action disc on the detail page.
#[allow(clippy::too_many_arguments)]
fn detail_action<T: 'static>(
    props: &CallsProps<'_>,
    id: &'static str,
    icon: Icon,
    label: &str,
    action: CallsAction,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let node = a11y::button(label.to_owned());
    let element = div()
        .id(id)
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s1_5))
        .cursor_pointer()
        .child(
            div()
                .size(px(48.0))
                .rounded_full()
                .bg(colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element(icon, icons::SIZE_MENU, colors.accent, false)),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(label.to_owned()),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }));
    node.apply(element)
}

/// One ungrouped entry on the detail page: direction
/// glyph, kind and outcome line, day and time at the
/// right. Tapping calls back in the entry's kind.
fn detail_entry_row<T: 'static>(
    props: &CallsProps<'_>,
    entry: &HistoryEntry,
    position: usize,
    total: usize,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let kind_label = s(entry.kind.label_key(), locale);
    let outcome = if entry.missed {
        s("calls.missed", locale).to_owned()
    } else if entry.duration_secs > 0 {
        format_duration_label(entry.duration_secs)
    } else {
        String::new()
    };
    let title = if outcome.is_empty() {
        kind_label.to_owned()
    } else {
        format!("{kind_label} \u{00b7} {outcome}")
    };
    let when = format!(
        "{}, {}",
        relative_day(entry.started_at, props.now_unix, props.tz_offset_minutes, locale),
        time_label(entry.started_at, props.tz_offset_minutes)
    );
    let node = a11y::list_item(format!("{title}, {when}"), false, position, total);
    let peer_id = entry.peer_id.clone();
    let kind = entry.kind;
    let element = div()
        .id(("calls-detail-entry", position))
        .min_h(px(56.0))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(icons::element(
            entry.direction_icon(),
            icons::SIZE_MENU,
            if entry.missed { colors.danger } else { colors.accent },
            false,
        ))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(15.0))
                .text_color(if entry.missed { colors.danger } else { colors.text_primary }.gpui())
                .child(title),
        )
        .child(
            div()
                .flex_none()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(when),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, CallsAction::StartCall { peer_id: peer_id.clone(), kind }, cx);
        }));
    node.apply(element)
}

// ----------------------------------------------------------------
// Sheets: kebab, picker, dialpad, links, invite
// ----------------------------------------------------------------

/// Whichever sheet stands above the panel, if any. The
/// invite picker rides the stage instead and renders from
/// [`render_overlay`]; it is listed here too so a caller
/// that renders only the panel still shows it.
fn render_sheet<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Option<Div> {
    match props.state.sheet {
        Sheet::None => None,
        Sheet::Kebab => Some(kebab_sheet(props, cx, on_action)),
        Sheet::NewCallPicker => Some(picker_sheet(props, cx, on_action)),
        Sheet::Dialpad => Some(dialpad_sheet(props, cx, on_action)),
        Sheet::LinkCreate => Some(link_create_sheet(props, cx, on_action)),
        Sheet::LinkJoin => Some(link_join_sheet(props, cx, on_action)),
        Sheet::LinkSend { .. } => Some(link_send_sheet(props, cx, on_action)),
        Sheet::InvitePicker => Some(invite_sheet(props, cx, on_action)),
        Sheet::ClearPeerHistory => Some(clear_history_sheet(props, cx, on_action)),
    }
}

/// One menu row: glyph, label, whole row tappable.
#[allow(clippy::too_many_arguments)]
fn menu_row<T: 'static>(
    props: &CallsProps<'_>,
    id: &'static str,
    icon: Icon,
    label: String,
    danger: bool,
    action: CallsAction,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let node = a11y::menu_item(label.clone(), false);
    let ink = if danger { colors.danger } else { colors.text_primary };
    let row = div()
        .id(id)
        .min_h(px(48.0))
        .px(px(theme.spacing.s3))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .rounded(px(theme.radius.micro))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(icons::element(icon, icons::SIZE_MENU, ink, false))
        .child(
            div().flex_1().text_size(px(theme.type_scale.body)).text_color(ink.gpui()).child(label),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }));
    node.apply(row)
}

/// The header kebab: the two call-link doors, plus the
/// dialpad door the empty-state tile also carries, so a
/// non-empty log can still call a number. No New call
/// row; the green circle beside the kebab is that door
/// already. The rows show in demo mode too; choosing one
/// there is refused by the caller with the live-mode
/// notice.
fn kebab_sheet<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let locale = props.locale;
    let body = div()
        .flex()
        .flex_col()
        .child(menu_row(
            props,
            "calls-kebab-create",
            Icon::Link,
            s("call.create_link", locale).to_owned(),
            false,
            CallsAction::OpenLinkCreate,
            cx,
            on_action,
        ))
        .child(menu_row(
            props,
            "calls-kebab-join",
            Icon::AddCall,
            s("call.join_link", locale).to_owned(),
            false,
            CallsAction::OpenLinkJoin,
            cx,
            on_action,
        ))
        .child(menu_row(
            props,
            "calls-kebab-dial",
            Icon::Dialpad,
            s("empty.calls_dial", locale).to_owned(),
            false,
            CallsAction::OpenDialpad,
            cx,
            on_action,
        ));
    sheet(
        theme,
        locale,
        s("conversation.more_options", locale).to_owned(),
        body.into_any_element(),
        cx,
        on_action,
    )
}

/// The new-call picker: search, then contacts. A row tap
/// selects and nothing else; the trailing voice and video
/// discs start the call; Enter on the selection dials
/// voice (the caller's key handling reports PickerEnter).
fn picker_sheet<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let locale = props.locale;
    let state = props.state;
    let targets = picker_targets(props.contacts, &state.picker_search);
    let mut body = div().flex().flex_col().gap(px(theme.spacing.s2)).child(search_field(
        theme,
        locale,
        "calls-picker-search",
        &state.picker_search,
        s("calls.search_hint", locale),
        Field::PickerSearch,
        state.focused,
        cx,
        on_action,
    ));
    if targets.is_empty() {
        body = body.child(
            div()
                .py(px(theme.spacing.s5))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(theme.spacing.s2))
                .child(icons::element(
                    Icon::Phone,
                    icons::SIZE_LARGE,
                    theme.colors.text_faint,
                    false,
                ))
                .child(
                    div()
                        .text_size(px(theme.type_scale.body2))
                        .text_color(theme.colors.text_secondary.gpui())
                        .child(s("calls.picker_empty", locale).to_owned()),
                ),
        );
    } else {
        let total = targets.len();
        body = body.children(
            targets
                .into_iter()
                .enumerate()
                .map(|(i, contact)| picker_row(props, contact, i + 1, total, cx, on_action)),
        );
    }
    sheet(
        theme,
        locale,
        s("calls.new_call", locale).to_owned(),
        body.into_any_element(),
        cx,
        on_action,
    )
}

/// One picker row: avatar, name, trailing discs. Selected
/// rests in the accent wash.
fn picker_row<T: 'static>(
    props: &CallsProps<'_>,
    contact: &Contact,
    position: usize,
    total: usize,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let selected = props.state.picker_selected.as_deref() == Some(contact.id.as_str());
    let node = a11y::list_box_option(contact.name.clone(), selected, selected, position, total);
    let peer_id = contact.id.clone();
    let mut row = div()
        .id(("calls-picker-row", position))
        .h(px(PICKER_ROW_H))
        .px(px(theme.spacing.s2))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .rounded(px(theme.radius.micro))
        .cursor_pointer()
        .when(selected, |row| row.bg(colors.chip_active.gpui()))
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(avatar_kind(
            theme,
            &contact.name,
            if contact.group {
                crate::avatar::AvatarKind::Group
            } else {
                crate::avatar::AvatarKind::Person
            },
            contact.avatar.as_ref(),
            28.0,
        ))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_primary.gpui())
                .child(contact.name.clone()),
        );
    row = row.child(call_disc_button(
        props.theme,
        props.locale,
        ("calls-picker-voice", position),
        CallKind::Voice,
        &contact.name,
        CallsAction::StartCall { peer_id: peer_id.clone(), kind: CallKind::Voice },
        cx,
        on_action,
    ));
    row = row.child(call_disc_button(
        props.theme,
        props.locale,
        ("calls-picker-video", position),
        CallKind::Video,
        &contact.name,
        CallsAction::StartCall { peer_id: peer_id.clone(), kind: CallKind::Video },
        cx,
        on_action,
    ));
    let row = row.on_click(cx.listener(move |this, _event, _window, cx| {
        on_action(this, CallsAction::SelectPickerContact(peer_id.clone()), cx);
    }));
    node.apply(row)
}

/// The dialpad keys in native order: digit with its letter
/// group, then plus, zero, backspace.
const DIAL_KEYS: [(&str, &str); 12] = [
    ("1", ""),
    ("2", "ABC"),
    ("3", "DEF"),
    ("4", "GHI"),
    ("5", "JKL"),
    ("6", "MNO"),
    ("7", "PQRS"),
    ("8", "TUV"),
    ("9", "WXYZ"),
    ("+", ""),
    ("0", ""),
    ("<", ""),
];

/// The call-a-number dialog: the shared dialpad
/// construction. Number field with the accent outline,
/// the subtitle, the lookup's reserved state slot so
/// checking, not-found and error lines never shift the
/// keys, the keypad, and the call confirm resting
/// disabled until the number may submit.
fn dialpad_sheet<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let dial = &props.state.dial;
    let state_line: AnyElement = if dial.checking.is_some() {
        div()
            .text_size(px(theme.type_scale.caption))
            .text_color(colors.text_secondary.gpui())
            .child(s("chats.checking_number", locale).to_owned())
            .into_any_element()
    } else if let Some(line) = dial.not_found_line(locale) {
        div()
            .text_size(px(theme.type_scale.caption))
            .text_color(colors.text_secondary.gpui())
            .child(line)
            .into_any_element()
    } else if let Some(error) = &dial.error {
        div()
            .text_size(px(theme.type_scale.caption))
            .text_color(colors.danger.gpui())
            .child(error.clone())
            .into_any_element()
    } else {
        div().into_any_element()
    };
    let body = div()
        .flex()
        .flex_col()
        .child(
            div()
                .min_h(px(48.0))
                .px(px(theme.spacing.s3))
                .flex()
                .items_center()
                .rounded(px(theme.radius.small))
                .border_1()
                .border_color(colors.accent.gpui())
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body))
                        .text_color(
                            if dial.number.is_empty() {
                                colors.text_secondary
                            } else {
                                colors.text_primary
                            }
                            .gpui(),
                        )
                        .child(if dial.number.is_empty() {
                            s("chats.phone_number", locale).to_owned()
                        } else {
                            dial.number.clone()
                        }),
                ),
        )
        .child(
            div().pt(px(theme.spacing.s2)).flex().justify_center().child(
                div()
                    .text_size(px(theme.type_scale.body2))
                    .text_color(colors.text_secondary.gpui())
                    .child(s("chats.enter_phone_start", locale).to_owned()),
            ),
        )
        .child(
            div()
                .h(px(20.0))
                .pt(px(theme.spacing.s1))
                .flex()
                .items_center()
                .justify_center()
                .child(state_line),
        )
        .child(dialpad_keys(props, cx, on_action))
        .child(div().pt(px(theme.spacing.s4)).flex().justify_center().child(pill_button(
            theme,
            "calls-dial-submit",
            s("calls.voice", locale).to_owned(),
            dial.can_submit(),
            true,
            CallsAction::DialSubmit,
            cx,
            on_action,
        )));
    sheet(
        theme,
        locale,
        s("empty.calls_dial", locale).to_owned(),
        body.into_any_element(),
        cx,
        on_action,
    )
}

/// The keypad: three columns, digits carrying their letter
/// groups. Keys are buttons; the number they build lives
/// in [`DialState`].
fn dialpad_keys<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    div().pt(px(theme.spacing.s2)).flex().flex_col().gap(px(theme.spacing.s1)).children(
        DIAL_KEYS.chunks(3).enumerate().map(|(row_i, keys)| {
            div().flex().children(keys.iter().enumerate().map(|(col_i, (main, sub))| {
                dial_key(props, row_i * 3 + col_i, main, sub, cx, on_action)
            }))
        }),
    )
}

/// One dialpad key.
fn dial_key<T: 'static>(
    props: &CallsProps<'_>,
    index: usize,
    main: &'static str,
    sub: &'static str,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let label =
        if main == "<" { s("common.delete", props.locale).to_owned() } else { main.to_owned() };
    let node = a11y::button(label);
    let content: AnyElement = if main == "<" {
        icons::element(Icon::Backspace, 26.0, colors.text_primary, false)
    } else {
        div()
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .text_size(px(theme.type_scale.headline1))
                    .line_height(px(theme.type_scale.leading_title))
                    .text_color(colors.text_primary.gpui())
                    .child(main),
            )
            .when(!sub.is_empty(), |col| {
                col.child(
                    div().text_size(px(10.0)).text_color(colors.text_secondary.gpui()).child(sub),
                )
            })
            .into_any_element()
    };
    let key = div()
        .id(("calls-dial-key", index))
        .flex_1()
        .h(px(64.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(theme.radius.micro))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(content)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, CallsAction::DialKey(main), cx);
        }));
    node.apply(key)
}

/// The create call-link dialog. Before creation: the kind
/// radios (video at rest), the approval switch, the create
/// button resting while a create stands in flight. After:
/// the kind line, the URL, the anyone-with-the-link note,
/// copy and send-via-WhatsApp.
fn link_create_sheet<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let state = props.state;
    let body: AnyElement = match &state.link_created {
        Some(created) => div()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(px(theme.type_scale.caption))
                    .text_color(colors.text_secondary.gpui())
                    .child(
                        s(
                            if created.kind.is_video() {
                                "call.link_kind_video"
                            } else {
                                "call.link_kind_audio"
                            },
                            locale,
                        )
                        .to_owned(),
                    ),
            )
            .child(
                div()
                    .pt(px(theme.spacing.s2))
                    .text_size(px(15.0))
                    .text_color(colors.text_primary.gpui())
                    .child(created.url.clone()),
            )
            .child(
                div()
                    .pt(px(theme.spacing.s2))
                    .text_size(px(theme.type_scale.caption))
                    .line_height(px(theme.type_scale.leading_caption))
                    .text_color(colors.text_secondary.gpui())
                    .child(s("call.link_created_note", locale).to_owned()),
            )
            .child(
                div()
                    .pt(px(theme.spacing.s6))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(pill_button(
                        theme,
                        "calls-link-copy",
                        s("call.copy_link", locale).to_owned(),
                        true,
                        false,
                        CallsAction::CopyLink(created.url.clone()),
                        cx,
                        on_action,
                    ))
                    .child(pill_button(
                        theme,
                        "calls-link-send-open",
                        s("call.send_link_via_whatsapp", locale).to_owned(),
                        true,
                        true,
                        CallsAction::OpenLinkSend { url: created.url.clone(), from_join: false },
                        cx,
                        on_action,
                    )),
            )
            .into_any_element(),
        None => {
            let mut col = div()
                .flex()
                .flex_col()
                .child(radio_row(
                    theme,
                    "calls-link-kind-video",
                    s("call.link_kind_video", locale).to_owned(),
                    state.link_create_kind == CallKind::Video,
                    1,
                    2,
                    CallsAction::SetLinkKind(CallKind::Video),
                    cx,
                    on_action,
                ))
                .child(radio_row(
                    theme,
                    "calls-link-kind-audio",
                    s("call.link_kind_audio", locale).to_owned(),
                    state.link_create_kind == CallKind::Voice,
                    2,
                    2,
                    CallsAction::SetLinkKind(CallKind::Voice),
                    cx,
                    on_action,
                ))
                .child(toggle_row(
                    theme,
                    "calls-link-approval",
                    s("call.require_approval", locale).to_owned(),
                    None,
                    state.link_create_approval,
                    CallsAction::ToggleLinkApproval,
                    cx,
                    on_action,
                ));
            if let Some(error) = &state.link_error {
                col = col.child(error_line(theme, locale, error));
            }
            col.child(div().pt(px(theme.spacing.s5)).flex().justify_end().child(pill_button(
                theme,
                "calls-link-create",
                s("call.create_link", locale).to_owned(),
                !state.link_busy,
                true,
                CallsAction::CreateLink,
                cx,
                on_action,
            )))
            .into_any_element()
        }
    };
    sheet(theme, locale, s("call.create_link", locale).to_owned(), body, cx, on_action)
}

/// The join with a link dialog: the paste field, then as
/// the preview lands, the creator, the kind, the waiting
/// note when the host must admit, and Share / Join. A
/// resolving line stands while the backend checks; an
/// error paints inside the dialog under the field.
fn link_join_sheet<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let state = props.state;
    let mut body = div().flex().flex_col().child(link_field(props, cx, on_action));
    if state.link_busy {
        body = body.child(
            div()
                .pt(px(theme.spacing.s3))
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(s("call.link_resolving", locale).to_owned()),
        );
    }
    if let Some(error) = &state.link_error {
        body = body.child(error_line(theme, locale, error));
    }
    if let Some(preview) = state.standing_preview() {
        body = body
            .child(
                div()
                    .pt(px(theme.spacing.s4))
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s3))
                    .child(avatar(theme, &preview.creator, None, 49.0))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(theme.spacing.half))
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text_primary.gpui())
                                    .child(preview.creator.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(theme.spacing.s1_5))
                                    .child(icons::element(
                                        if preview.kind.is_video() {
                                            Icon::Videocam
                                        } else {
                                            Icon::Phone
                                        },
                                        icons::SIZE_ROW,
                                        colors.text_secondary,
                                        false,
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(theme.type_scale.caption))
                                            .text_color(colors.text_secondary.gpui())
                                            .child(
                                                s(
                                                    if preview.kind.is_video() {
                                                        "call.link_kind_video"
                                                    } else {
                                                        "call.link_kind_audio"
                                                    },
                                                    locale,
                                                )
                                                .to_owned(),
                                            ),
                                    ),
                            ),
                    ),
            )
            .when(preview.waiting_room, |col| {
                col.child(
                    div()
                        .pt(px(theme.spacing.s2))
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_secondary.gpui())
                        .child(s("call.link_waiting_note", locale).to_owned()),
                )
            })
            .child(
                div()
                    .pt(px(theme.spacing.s5))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(pill_button(
                        theme,
                        "calls-link-share",
                        s("call.share_link", locale).to_owned(),
                        true,
                        false,
                        CallsAction::ShareLink(preview.url.clone()),
                        cx,
                        on_action,
                    ))
                    .child(pill_button(
                        theme,
                        "calls-link-join",
                        s("call.join_call", locale).to_owned(),
                        !props.call_in_progress(),
                        true,
                        CallsAction::JoinLink,
                        cx,
                        on_action,
                    )),
            );
    }
    sheet(
        theme,
        locale,
        s("call.join_link", locale).to_owned(),
        body.into_any_element(),
        cx,
        on_action,
    )
}

impl<'a> CallsProps<'a> {
    /// Whether a call already holds the stage, for the join
    /// button's rest state.
    #[must_use]
    pub fn call_in_progress(&self) -> bool {
        self.state.call_in_progress()
    }
}

/// The join dialog's link field: link glyph, the pasted
/// text or its hint, clear while text stands. Editing is
/// the caller's; a settled edit reports PreviewLink.
fn link_field<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let state = props.state;
    let empty = state.link_input.is_empty();
    let node = a11y::text_input(
        s("call.link_paste_hint", locale).to_owned(),
        state.link_input.clone(),
        s("call.link_paste_hint", locale).to_owned(),
    );
    let mut row = div()
        .id("calls-link-input")
        .min_h(px(48.0))
        .px(px(theme.spacing.s3))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .rounded(px(theme.radius.small))
        .bg(colors.bg_search.gpui())
        .border_1()
        .border_color(
            if state.focused == Some(Field::LinkInput) { colors.accent } else { colors.bg_search }
                .gpui(),
        )
        .cursor_pointer()
        .child(icons::element(Icon::Link, icons::SIZE_MENU, colors.text_secondary, false))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body2))
                .text_color(if empty { colors.text_secondary } else { colors.text_primary }.gpui())
                .child(if empty {
                    s("call.link_paste_hint", locale).to_owned()
                } else {
                    state.link_input.clone()
                }),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, CallsAction::FocusField(Field::LinkInput), cx);
        }));
    if !empty {
        let clear_node = a11y::button(s("search.clear", locale).to_owned());
        let clear = div()
            .id("calls-link-input-clear")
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
                // The clear disc nests in the focusable
                // field: clearing must not also refocus it.
                cx.stop_propagation();
                on_action(this, CallsAction::ClearSearch(Field::LinkInput), cx);
            }));
        row = row.child(clear_node.apply(clear));
    }
    node.apply(row)
}

/// The send-link destination picker: search, then chats.
/// Choosing one sends the link there as a text message;
/// closing from the join dialog returns to it.
fn link_send_sheet<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let locale = props.locale;
    let state = props.state;
    let targets = picker_targets(props.contacts, &state.link_send_search);
    let mut body = div()
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s2))
        .child(
            div()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.caption))
                .text_color(theme.colors.text_secondary.gpui())
                .child(state.link_send_url.clone()),
        )
        .child(search_field(
            theme,
            locale,
            "calls-link-send-search",
            &state.link_send_search,
            s("calls.search_hint", locale),
            Field::LinkSendSearch,
            state.focused,
            cx,
            on_action,
        ));
    if targets.is_empty() {
        body = body.child(
            div().py(px(theme.spacing.s5)).flex().justify_center().child(
                div()
                    .text_size(px(theme.type_scale.body2))
                    .text_color(theme.colors.text_secondary.gpui())
                    .child(s("calls.picker_empty", locale).to_owned()),
            ),
        );
    } else {
        let total = targets.len();
        body = body.children(targets.into_iter().enumerate().map(|(i, contact)| {
            contact_pick_row(
                props,
                contact,
                i + 1,
                total,
                CallsAction::SendLinkTo(contact.id.clone()),
                cx,
                on_action,
            )
        }));
    }
    sheet(
        theme,
        locale,
        s("call.send_link_via_whatsapp", locale).to_owned(),
        body.into_any_element(),
        cx,
        on_action,
    )
}

/// The in-call add-people picker: search, then contacts
/// not already in the call. Everyone here already paints
/// the everyone-here line instead of an empty list.
fn invite_sheet<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let locale = props.locale;
    let state = props.state;
    let in_call: std::collections::HashSet<&str> = state
        .active
        .as_ref()
        .map(|call| call.participants.iter().map(|p| p.id.as_str()).collect())
        .unwrap_or_default();
    let targets: Vec<&Contact> = picker_targets(props.contacts, &state.invite_search)
        .into_iter()
        .filter(|c| !in_call.contains(c.id.as_str()))
        .collect();
    let mut body = div().flex().flex_col().gap(px(theme.spacing.s2)).child(search_field(
        theme,
        locale,
        "calls-invite-search",
        &state.invite_search,
        s("calls.search_hint", locale),
        Field::InviteSearch,
        state.focused,
        cx,
        on_action,
    ));
    if targets.is_empty() {
        body = body.child(
            div().py(px(theme.spacing.s5)).flex().justify_center().child(
                div()
                    .text_size(px(theme.type_scale.body2))
                    .text_color(theme.colors.text_secondary.gpui())
                    .child(
                        s(
                            if state.invite_search.trim().is_empty() {
                                "call.everyone_here"
                            } else {
                                "calls.picker_empty"
                            },
                            locale,
                        )
                        .to_owned(),
                    ),
            ),
        );
    } else {
        let total = targets.len();
        body = body.children(targets.into_iter().enumerate().map(|(i, contact)| {
            contact_pick_row(
                props,
                contact,
                i + 1,
                total,
                CallsAction::InviteParticipant(contact.id.clone()),
                cx,
                on_action,
            )
        }));
    }
    sheet(
        theme,
        locale,
        s("call.add_people", locale).to_owned(),
        body.into_any_element(),
        cx,
        on_action,
    )
}

/// One plain contact row for the send and invite pickers:
/// avatar, name, subtitle when the caller has one.
fn contact_pick_row<T: 'static>(
    props: &CallsProps<'_>,
    contact: &Contact,
    position: usize,
    total: usize,
    action: CallsAction,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let node = a11y::list_item(contact.name.clone(), false, position, total);
    let row = div()
        .id(("calls-pick-row", position))
        .min_h(px(56.0))
        .px(px(theme.spacing.s2))
        .py(px(theme.spacing.s1))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .rounded(px(theme.radius.micro))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(avatar_kind(
            theme,
            &contact.name,
            if contact.group {
                crate::avatar::AvatarKind::Group
            } else {
                crate::avatar::AvatarKind::Person
            },
            contact.avatar.as_ref(),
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
                        .text_size(px(15.0))
                        .text_color(colors.text_primary.gpui())
                        .child(contact.name.clone()),
                )
                .when_some(contact.subtitle.clone(), |col, subtitle| {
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
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }));
    node.apply(row)
}

/// Confirm clearing one peer's history. The delete itself
/// is the caller's; this sheet only asks, in the danger
/// voice, with Cancel beside it.
fn clear_history_sheet<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let locale = props.locale;
    let peer_id = match &props.state.page {
        CallsPage::HistoryDetail { peer_id } => peer_id.clone(),
        _ => String::new(),
    };
    let body = div()
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(px(theme.type_scale.dialog_body))
                .line_height(px(theme.type_scale.leading_body))
                .text_color(theme.colors.text_secondary.gpui())
                .child(s("calls.clear_history_body", locale).to_owned()),
        )
        .child(
            div()
                .pt(px(theme.spacing.s5))
                .flex()
                .items_center()
                .justify_between()
                .child(pill_button(
                    theme,
                    "calls-clear-cancel",
                    s("common.cancel", locale).to_owned(),
                    true,
                    false,
                    CallsAction::CloseSheet,
                    cx,
                    on_action,
                ))
                .child(pill_button(
                    theme,
                    "calls-clear-confirm",
                    s("common.delete", locale).to_owned(),
                    !peer_id.is_empty(),
                    true,
                    CallsAction::ClearPeerHistory(peer_id),
                    cx,
                    on_action,
                )),
        );
    sheet(
        theme,
        locale,
        s("calls.clear_history", locale).to_owned(),
        body.into_any_element(),
        cx,
        on_action,
    )
}

// ----------------------------------------------------------------
// The call stage
// ----------------------------------------------------------------

/// The full-window call stage, above the shell while a
/// call stands: identity, video grid or stage frame,
/// roster and waiting room, reactions, control discs. A
/// call that ends leaves no summary card; `None` once no
/// call stands, and the caller paints the shell alone.
/// The invite sheet rides above the stage when open.
pub fn render_overlay<T: 'static>(
    props: &CallsProps<'_>,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Option<Div> {
    let call = props.state.active.as_ref()?;
    if call.phase == CallPhase::Ended {
        return None;
    }
    let theme = props.theme;
    let colors = theme.colors;
    let mut stage = div()
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .bg(colors.bg_app.gpui())
        .text_color(colors.text_primary.gpui())
        .child(stage_identity(props, call))
        .child(stage_video(props, call, cx, on_action))
        .child(stage_sections(props, call, cx, on_action))
        .child(stage_reactions(props, call, cx, on_action))
        .child(stage_discs(props, call, cx, on_action));
    if props.state.sheet == Sheet::InvitePicker {
        stage = stage.child(invite_sheet(props, cx, on_action));
    }
    Some(stage)
}

/// Identity block: stage avatar, title, status line, and
/// the video note when the backend gave one. On a video
/// call the grid carries the faces and this block shrinks
/// to title and status above it, the native arrangement.
fn stage_identity(props: &CallsProps<'_>, call: &ActiveCall) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let contact = props.contact(&call.peer_id);
    let mut block = div()
        .pt(px(24.0))
        .px(px(theme.spacing.s6))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s1));
    if !call.stage_on() {
        block = block.child(avatar(
            theme,
            &call.title,
            contact.and_then(|c| c.avatar.as_ref()),
            STAGE_AVATAR,
        ));
    }
    block = block
        .child(
            div()
                .pt(px(theme.spacing.s2))
                .text_size(px(theme.type_scale.title))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary.gpui())
                .child(call.title.clone()),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.body))
                .text_color(colors.text_secondary.gpui())
                .child(call.status_line(props.locale)),
        );
    if let Some(note) = &call.video_note {
        block = block.child(
            div()
                .pt(px(theme.spacing.s1))
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.warning.gpui())
                .child(note.clone()),
        );
    }
    block
}

/// The video area. Group and link calls paint the grid;
/// a 1:1 call paints the stage frame with the local
/// preview in its corner and the caption chip on its
/// bottom edge. No video in play paints nothing: the
/// identity block is the stage.
fn stage_video<T: 'static>(
    props: &CallsProps<'_>,
    call: &ActiveCall,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    if !call.stage_on() {
        return div();
    }
    let mut area = div()
        .flex_1()
        .w_full()
        .max_w(px(STAGE_MAX_WIDTH))
        .px(px(theme.spacing.s6))
        .py(px(theme.spacing.s4))
        .flex()
        .flex_col();
    if call.shape.group && call.participants.len() > 1 {
        // A decoded frame from a sender the roster does not
        // name yet stands on the stage slot, and the grid
        // alone would never paint it: the stage frame
        // paints above the grid while it stands, so remote
        // video is never decoded into invisibility.
        if call.stage_frame.is_some() {
            area = area.child(stage_frame(props, call));
        }
        area = area.child(video_grid(props, call, cx, on_action));
    } else {
        area = area.child(stage_frame(props, call));
    }
    if let Some(caption) = call.stage_caption(props.locale) {
        area = area.child(
            div().pt(px(theme.spacing.s2)).flex().justify_center().child(
                div()
                    .px(px(theme.spacing.s3))
                    .py(px(theme.spacing.s1))
                    .rounded_full()
                    .bg(theme.colors.bg_tile.gpui())
                    .text_size(px(theme.type_scale.caption))
                    .text_color(theme.colors.text_primary.gpui())
                    .child(caption),
            ),
        );
    }
    area
}

/// The 1:1 stage frame: remote video when a frame stands,
/// else the peer's avatar tile at stage size, with the
/// local preview pinned to the corner while my camera
/// sends. Frames letterbox; nothing crops or stretches.
fn stage_frame(props: &CallsProps<'_>, call: &ActiveCall) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let contact = props.contact(&call.peer_id);
    // The stage slot first; a group shrunk to one named
    // participant holds their frame on the tile, and that
    // tile frame is the stage picture here, never an
    // avatar over decoded video.
    let standing = call.stage_frame.as_ref().or_else(|| {
        call.stage_holder()
            .and_then(|holder| holder.frame.as_ref())
            .or_else(|| call.participants.iter().find_map(|p| p.frame.as_ref()))
    });
    let main: AnyElement = match standing {
        Some(source) => frame_image(theme, source.clone(), theme.radius.sheet),
        None => div()
            .size_full()
            .rounded(px(theme.radius.sheet))
            .bg(colors.bg_tile.gpui())
            .flex()
            .items_center()
            .justify_center()
            .child(avatar(
                theme,
                &call.title,
                contact.and_then(|c| c.avatar.as_ref()),
                STAGE_AVATAR,
            ))
            .into_any_element(),
    };
    let mut frame = div()
        .relative()
        .flex_1()
        .w_full()
        .rounded(px(theme.radius.sheet))
        .overflow_hidden()
        .bg(colors.bg_tile.gpui())
        .child(main);
    if call.camera_on {
        let preview: AnyElement = match &call.preview {
            Some(source) => frame_image(theme, source.clone(), theme.radius.panel),
            None => div()
                .size_full()
                .rounded(px(theme.radius.panel))
                .bg(colors.bg_tile_alt.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element(Icon::Videocam, icons::SIZE_LARGE, colors.text_faint, false))
                .into_any_element(),
        };
        frame = frame.child(
            div()
                .absolute()
                .right(px(theme.spacing.s4))
                .bottom(px(theme.spacing.s4))
                .w(px(144.0))
                .h(px(192.0))
                .rounded(px(theme.radius.panel))
                .overflow_hidden()
                .border_1()
                .border_color(colors.hairline.gpui())
                .child(preview),
        );
    }
    frame
}

/// One decoded frame filling its box, cover-cropped by the
/// image element the way a camera tile crops; the stage
/// letterbox rule lives in [`fit_stage`] for callers that
/// size the box from the frame's aspect.
fn frame_image(theme: Theme, source: ImageSource, radius: f32) -> AnyElement {
    crate::asset_cache::touch(&source, crate::asset_cache::ImageClass::Media);
    let loading = theme;
    img(source)
        .size_full()
        .rounded(px(radius))
        .object_fit(ObjectFit::Cover)
        .with_loading(move || {
            div()
                .size_full()
                .rounded(px(radius))
                .bg(loading.colors.bg_tile.gpui())
                .into_any_element()
        })
        .with_fallback(move || {
            div().size_full().rounded(px(radius)).bg(theme.colors.bg_tile.gpui()).into_any_element()
        })
        .into_any_element()
}

/// The group video grid: near-square tiles, the overflow
/// tile counting the faces past [`GRID_TILES`]. A tile tap
/// pins that participant to the stage.
fn video_grid<T: 'static>(
    props: &CallsProps<'_>,
    call: &ActiveCall,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let (painted, overflow) = grid_split(call.participants.len());
    let (cols, _rows) = grid_shape(painted + usize::from(overflow > 0));
    let mut grid = div().flex_1().flex().flex_col().gap(px(theme.spacing.s2));
    let mut index = 0;
    while index < painted {
        let mut row = div().flex_1().flex().gap(px(theme.spacing.s2));
        for _ in 0..cols {
            if index < painted {
                row = row.child(participant_tile(
                    props,
                    &call.participants[index],
                    index + 1,
                    call.participants.len(),
                    cx,
                    on_action,
                ));
                index += 1;
            } else if overflow > 0 {
                row = row.child(overflow_tile(props, overflow));
                index += 1;
            } else {
                row = row.child(div().flex_1());
            }
        }
        grid = grid.child(row);
    }
    grid
}

/// One grid tile: frame or avatar, name chip, mute, hand,
/// sharing and reaction marks. Marks paint only while
/// true; a quiet tile is a face and a name.
fn participant_tile<T: 'static>(
    props: &CallsProps<'_>,
    participant: &Participant,
    position: usize,
    total: usize,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let colors = theme.colors;
    let node = a11y::list_item(participant.name.clone(), false, position, total);
    let face: AnyElement = match &participant.frame {
        Some(source) => frame_image(theme, source.clone(), theme.radius.panel),
        None => div()
            .size_full()
            .rounded(px(theme.radius.panel))
            .bg(colors.bg_tile.gpui())
            .flex()
            .items_center()
            .justify_center()
            .child(avatar(theme, &participant.name, participant.avatar.as_ref(), 64.0))
            .into_any_element(),
    };
    let mut marks = div().flex().items_center().gap(px(theme.spacing.s1));
    if participant.muted {
        marks = marks.child(icons::element(Icon::MicOff, icons::SIZE_ROW, colors.danger, false));
    }
    if participant.hand_raised {
        marks = marks.child(icons::element(Icon::BackHand, icons::SIZE_ROW, colors.warning, false));
    }
    if participant.sharing {
        marks =
            marks.child(icons::element(Icon::ScreenShare, icons::SIZE_ROW, colors.accent, false));
    }
    if let Some(reaction) = &participant.reaction {
        marks = marks.child(div().text_size(px(theme.type_scale.body)).child(reaction.clone()));
    }
    let participant_id = participant.id.clone();
    let tile = div()
        .id(("calls-tile", position))
        .relative()
        .flex_1()
        .rounded(px(theme.radius.panel))
        .overflow_hidden()
        .bg(colors.bg_tile.gpui())
        .cursor_pointer()
        .child(face)
        .child(
            div()
                .absolute()
                .left(px(theme.spacing.s2))
                .bottom(px(theme.spacing.s2))
                .px(px(theme.spacing.s2))
                .py(px(theme.spacing.half))
                .rounded_full()
                .bg(colors.modal_backdrop.gpui())
                .flex()
                .items_center()
                .gap(px(theme.spacing.s1_5))
                .child(
                    div()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(Color::opaque(0xff_ff_ff).gpui())
                        .child(participant.name.clone()),
                )
                .child(marks),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, CallsAction::PinStageParticipant(participant_id.clone()), cx);
        }));
    node.apply(tile)
}

/// The overflow tile: how many faces the grid folded away.
fn overflow_tile(props: &CallsProps<'_>, overflow: usize) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    div()
        .flex_1()
        .rounded(px(theme.radius.panel))
        .bg(colors.bg_tile_alt.gpui())
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .text_size(px(theme.type_scale.heading))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary.gpui())
                .child(format!("+{overflow}")),
        )
}

/// Roster and waiting room under the stage, scrolling in
/// the height the window leaves so the discs stay on
/// screen. Neither paints while incoming or ended.
fn stage_sections<T: 'static>(
    props: &CallsProps<'_>,
    call: &ActiveCall,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> gpui::Stateful<Div> {
    let theme = props.theme;
    let mut sections = div()
        .id("calls-stage-sections")
        .w_full()
        .max_w(px(STAGE_MAX_WIDTH))
        .px(px(theme.spacing.s6))
        .overflow_y_scroll()
        .flex()
        .flex_col();
    if call.shape.group
        && !call.participants.is_empty()
        && !matches!(call.phase, CallPhase::Incoming | CallPhase::Ended)
        && !call.stage_on()
    {
        sections = sections.child(roster(props, call));
    }
    if call.phase != CallPhase::Ended {
        if let Some(waiting) = &call.waiting {
            if waiting.is_admin {
                sections = sections.child(waiting_room(props, call, waiting, cx, on_action));
            }
        }
    }
    sections
}

/// The roster: one row per participant up to
/// [`ROSTER_SHOWN`], then the more line. Avatar, name,
/// connection word while not connected, and the live
/// marks at the right.
fn roster(props: &CallsProps<'_>, call: &ActiveCall) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let shown = call.participants.len().min(ROSTER_SHOWN);
    let mut list = div().pt(px(theme.spacing.s4)).flex().flex_col().children(
        call.participants.iter().take(shown).enumerate().map(|(i, participant)| {
            let mut marks = div().flex().items_center().gap(px(theme.spacing.s2));
            if participant.sharing {
                marks = marks.child(icons::element(
                    Icon::ScreenShare,
                    icons::SIZE_ROW,
                    colors.accent,
                    false,
                ));
            }
            if participant.hand_raised {
                marks = marks.child(icons::element(
                    Icon::BackHand,
                    icons::SIZE_ROW,
                    colors.warning,
                    false,
                ));
            }
            if participant.muted {
                marks = marks.child(icons::element(
                    Icon::MicOff,
                    icons::SIZE_ROW,
                    colors.danger,
                    false,
                ));
            }
            if let Some(reaction) = &participant.reaction {
                marks =
                    marks.child(div().text_size(px(theme.type_scale.body)).child(reaction.clone()));
            }
            div()
                .id(("calls-roster", i))
                .min_h(px(36.0))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(avatar(theme, &participant.name, participant.avatar.as_ref(), 28.0))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .gap(px(theme.spacing.s2))
                        .child(
                            div()
                                .overflow_hidden()
                                .truncate()
                                .text_size(px(15.0))
                                .text_color(colors.text_primary.gpui())
                                .child(participant.name.clone()),
                        )
                        .when(participant.state != "connected", |line| {
                            line.child(
                                div()
                                    .flex_none()
                                    .text_size(px(theme.type_scale.caption))
                                    .text_color(colors.text_faint.gpui())
                                    .child(participant.state.clone()),
                            )
                        }),
                )
                .child(marks)
        }),
    );
    if call.participants.len() > shown {
        list = list.child(
            div()
                .pt(px(theme.spacing.s1))
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(format!(
                    "+{} {}",
                    call.participants.len() - shown,
                    s("call.more_people", props.locale)
                )),
        );
    }
    list
}

/// The waiting room, host side: heading, one row per
/// waiting user with Admit and Deny resting while their
/// send stands unsettled, and the approval switch.
fn waiting_room<T: 'static>(
    props: &CallsProps<'_>,
    call: &ActiveCall,
    waiting: &WaitingRoom,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let mut section = div().pt(px(theme.spacing.s4)).flex().flex_col();
    if !waiting.users.is_empty() {
        section = section.child(
            div()
                .pb(px(theme.spacing.s2))
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary.gpui())
                .child(s("call.waiting_room", locale).to_owned()),
        );
        section = section.children(waiting.users.iter().enumerate().map(|(i, user)| {
            let pending = call.waiting_pending(&user.id);
            div()
                .id(("calls-waiting", i))
                .min_h(px(44.0))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(avatar(theme, &user.name, None, 32.0))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(15.0))
                        .text_color(colors.text_primary.gpui())
                        .child(user.name.clone()),
                )
                .child(pill_button(
                    theme,
                    ("calls-waiting-deny", i),
                    s("call.deny", locale).to_owned(),
                    !pending,
                    false,
                    CallsAction::DenyWaiting(user.id.clone()),
                    cx,
                    on_action,
                ))
                .child(pill_button(
                    theme,
                    ("calls-waiting-admit", i),
                    s("call.admit", locale).to_owned(),
                    !pending,
                    true,
                    CallsAction::AdmitWaiting(user.id.clone()),
                    cx,
                    on_action,
                ))
        }));
    }
    section.child(toggle_row(
        theme,
        "calls-waiting-approval",
        s("call.require_approval", locale).to_owned(),
        None,
        waiting.approval_required,
        CallsAction::ToggleApproval(!waiting.approval_required),
        cx,
        on_action,
    ))
}

/// The reaction row, Active only: six discs, mine ringed
/// in the accent. Tapping mine again clears it.
fn stage_reactions<T: 'static>(
    props: &CallsProps<'_>,
    call: &ActiveCall,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    if call.phase != CallPhase::Active {
        return div();
    }
    div()
        .pt(px(theme.spacing.s4))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s1))
        .children(REACTIONS.into_iter().enumerate().map(|(i, emoji)| {
            let mine = call.my_reaction.as_deref() == Some(emoji);
            let node = a11y::toggle_button(emoji.to_owned(), mine);
            let disc = div()
                .id(("calls-reaction", i))
                .size(px(40.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(mine, |disc| {
                    disc.bg(colors.bg_tile_alt.gpui()).border_1().border_color(colors.accent.gpui())
                })
                .hover(|style| style.bg(colors.bg_tile.gpui()))
                .child(div().text_size(px(theme.type_scale.heading)).child(emoji))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, CallsAction::SendReaction(emoji.to_owned()), cx);
                }));
            node.apply(disc)
        }))
}

/// One control disc before rendering.
struct Disc {
    id: &'static str,
    icon: Icon,
    label: String,
    bg: Color,
    ink: Color,
    pressed: Option<bool>,
    action: CallsAction,
}

/// The disc rows. Incoming: decline and accept. Otherwise
/// mute, speaker, camera while a camera can open, end;
/// group calls add the hand and add-people row under.
/// Every disc performs a real action against the current
/// state; a control the state cannot perform is not drawn.
fn stage_discs<T: 'static>(
    props: &CallsProps<'_>,
    call: &ActiveCall,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let pending = call.action_pending;
    let mut rows = div()
        .px(px(theme.spacing.s6))
        .pt(px(theme.spacing.s5))
        .pb(px(40.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s2));
    if call.phase == CallPhase::Incoming {
        let discs = vec![
            Disc {
                id: "calls-decline",
                icon: Icon::CallEnd,
                label: s("call.decline", locale).to_owned(),
                bg: colors.danger,
                ink: colors.on_danger,
                pressed: None,
                action: CallsAction::DeclineCall,
            },
            Disc {
                id: "calls-accept",
                icon: if call.kind.is_video() { Icon::Videocam } else { Icon::Phone },
                label: s("call.accept", locale).to_owned(),
                bg: colors.accent,
                ink: colors.on_accent,
                pressed: None,
                action: CallsAction::AcceptCall,
            },
        ];
        return rows.child(disc_row(props, discs, pending, cx, on_action));
    }
    let mut discs = vec![
        Disc {
            id: "calls-mute",
            icon: if call.muted { Icon::MicOff } else { Icon::Mic },
            label: s(if call.muted { "common.unmute" } else { "common.mute" }, locale).to_owned(),
            bg: if call.muted { colors.danger } else { colors.bg_panel_alt },
            ink: if call.muted { colors.on_danger } else { colors.text_primary },
            pressed: Some(call.muted),
            action: CallsAction::ToggleControl(ControlKind::Mute),
        },
        Disc {
            id: "calls-speaker",
            icon: if call.speaker { Icon::VolumeUp } else { Icon::VolumeOff },
            label: s("call.speaker", locale).to_owned(),
            bg: if call.speaker { colors.accent } else { colors.bg_panel_alt },
            ink: if call.speaker { colors.on_accent } else { colors.text_primary },
            pressed: Some(call.speaker),
            action: CallsAction::ToggleControl(ControlKind::Speaker),
        },
    ];
    if props.camera_available {
        discs.push(Disc {
            id: "calls-camera",
            icon: if call.camera_on { Icon::Videocam } else { Icon::VideocamOff },
            label: s("call.video", locale).to_owned(),
            bg: if call.camera_on { colors.accent } else { colors.bg_panel_alt },
            ink: if call.camera_on { colors.on_accent } else { colors.text_primary },
            pressed: Some(call.camera_on),
            action: CallsAction::ToggleControl(ControlKind::Camera),
        });
    }
    discs.push(Disc {
        id: "calls-end",
        icon: Icon::CallEnd,
        label: s("call.end", locale).to_owned(),
        bg: colors.danger,
        ink: colors.on_danger,
        pressed: None,
        action: CallsAction::EndCall,
    });
    rows = rows.child(disc_row(props, discs, pending, cx, on_action));
    if call.shape.group && matches!(call.phase, CallPhase::Connecting | CallPhase::Active) {
        let group_discs = vec![
            Disc {
                id: "calls-hand",
                icon: Icon::BackHand,
                label: s(
                    if call.hand_raised { "call.lower_hand" } else { "call.raise_hand" },
                    locale,
                )
                .to_owned(),
                bg: if call.hand_raised { colors.accent } else { colors.bg_panel_alt },
                ink: if call.hand_raised { colors.on_accent } else { colors.text_primary },
                pressed: Some(call.hand_raised),
                action: CallsAction::ToggleControl(ControlKind::Hand),
            },
            Disc {
                id: "calls-invite",
                icon: Icon::GroupAdd,
                label: s("call.add_people", locale).to_owned(),
                bg: colors.bg_panel_alt,
                ink: colors.text_primary,
                pressed: None,
                action: CallsAction::OpenInvitePicker,
            },
        ];
        rows = rows.child(disc_row(props, group_discs, pending, cx, on_action));
    }
    rows
}

/// One row of unlabeled discs. Pending dims the row and
/// eats its taps; the label lives in the a11y node and
/// the tooltip the shell hangs off it.
fn disc_row<T: 'static>(
    props: &CallsProps<'_>,
    discs: Vec<Disc>,
    pending: bool,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Div {
    let theme = props.theme;
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s5))
        .children(discs.into_iter().map(|disc| control_disc(props, disc, pending, cx, on_action)))
}

/// One control disc: 56pt, filled glyph while pressed,
/// toggle state announced where the disc toggles.
fn control_disc<T: 'static>(
    props: &CallsProps<'_>,
    disc: Disc,
    pending: bool,
    cx: &mut Context<T>,
    on_action: CallsHandler<T>,
) -> Stateful<Div> {
    let node = match disc.pressed {
        Some(pressed) => a11y::toggle_button(disc.label.clone(), pressed),
        None => a11y::button(disc.label.clone()),
    }
    .with_disabled(pending);
    let action = disc.action.clone();
    // Pending dims toward the stage ground, the egui
    // 55-percent disc, without an opacity builder.
    let bg = if pending { disc.bg.mix(props.theme.colors.bg_app, 0.45) } else { disc.bg };
    let mut element = div()
        .id(disc.id)
        .size(px(DISC))
        .flex_none()
        .rounded_full()
        .bg(bg.gpui())
        .flex()
        .items_center()
        .justify_center()
        .shadow_lg()
        .child(icons::element(disc.icon, icons::SIZE_TAB, disc.ink, disc.pressed.unwrap_or(false)));
    if !pending {
        element =
            element.cursor_pointer().on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, action.clone(), cx);
            }));
    }
    node.apply(element)
}

// ----------------------------------------------------------------
// Tests
// ----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(
        id: &str,
        peer: &str,
        kind: CallKind,
        direction: Direction,
        missed: bool,
        started_at: i64,
        duration_secs: u32,
    ) -> HistoryEntry {
        HistoryEntry {
            id: id.to_owned(),
            peer_id: peer.to_owned(),
            peer_name: Some(format!("Peer {peer}")),
            address: None,
            kind,
            direction,
            missed,
            started_at,
            duration_secs,
            group: false,
        }
    }

    fn contact(id: &str, name: &str) -> Contact {
        Contact {
            id: id.to_owned(),
            name: name.to_owned(),
            address: None,
            subtitle: None,
            favorite: false,
            locked: false,
            group: false,
            channel: false,
            avatar: None,
        }
    }

    #[test]
    fn string_tables_are_sorted_paired_and_not_in_the_central_catalog() {
        let en: Vec<&str> = EN.iter().map(|(k, _)| *k).collect();
        let id: Vec<&str> = ID.iter().map(|(k, _)| *k).collect();
        assert_eq!(en, id, "the two tables carry the same keys");
        let mut sorted = en.clone();
        sorted.sort_unstable();
        assert_eq!(en, sorted, "binary search needs sorted keys");
        for key in &en {
            assert!(
                i18n::try_t(key, Locale::En).is_none(),
                "{key} now lives in the central catalog; delete the local copy"
            );
            assert_ne!(s(key, Locale::En), *key);
            assert_ne!(s(key, Locale::Id), *key);
        }
        // Core keys still resolve through the catalog.
        assert_eq!(s("calls.favorites", Locale::Id), "Favorit");
        assert_eq!(s("call.accept", Locale::En), "Accept");
        assert_eq!(s("no.such.key", Locale::En), "no.such.key");
    }

    #[test]
    fn durations_read_like_the_reference() {
        assert_eq!(format_duration_label(0), "0 s");
        assert_eq!(format_duration_label(45), "45 s");
        assert_eq!(format_duration_label(120), "2 min");
        assert_eq!(format_duration_label(131), "2 min 11 s");
        assert_eq!(format_duration_label(3900), "1 h 5 min");
        assert_eq!(format_clock(0), "0:00");
        assert_eq!(format_clock(65), "1:05");
        assert_eq!(format_clock(3661), "1:01:01");
    }

    #[test]
    fn dates_land_on_the_local_day_grid() {
        // 2026-10-24 18:47 in Makassar (UTC+8).
        let unix = 1_792_838_820;
        assert_eq!(date_label(unix, 480), "24/10/2026");
        assert_eq!(time_label(unix, 480), "18:47");
        assert_eq!(date_label(unix, 0), "24/10/2026");
        assert_eq!(time_label(unix, 0), "10:47");
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(relative_day(unix, unix, 480, Locale::En), "Today");
        assert_eq!(relative_day(unix - 86_400, unix, 480, Locale::Id), "Kemarin");
        // Three days back inside the week: 2026-10-21 was a
        // Wednesday.
        let weekday = relative_day(unix - 3 * 86_400, unix, 480, Locale::En);
        assert_eq!(weekday, i18n::weekday_name(Locale::En, 3));
        assert_eq!(relative_day(unix - 30 * 86_400, unix, 480, Locale::En), "24/09/2026");
    }

    #[test]
    fn missed_subtitle_reads_the_relative_day_not_the_epoch() {
        // The demo clock the capture feeds: now stands at
        // day 3, 18:42 and the missed call at day 2, 22:41
        // in demo minutes mapped to unix seconds. The line
        // must read Yesterday, never 03/01/1970.
        let now = (3 * 24 * 60 + 18 * 60 + 42) * 60;
        let missed = entry(
            "3",
            "citra",
            CallKind::Voice,
            Direction::Incoming,
            true,
            (2 * 24 * 60 + 22 * 60 + 41) * 60,
            0,
        );
        let line = missed_subtitle(&missed, now, 0, Locale::En);
        assert_eq!(line, "Missed \u{00b7} Yesterday");
        assert!(!line.contains("1970"));
        // Beyond the week a real missed call keeps its
        // calendar date, the native older-row form.
        let unix = 1_792_838_820;
        let old = entry("4", "citra", CallKind::Voice, Direction::Incoming, true, unix, 0);
        assert_eq!(
            missed_subtitle(&old, unix + 30 * 86_400, 480, Locale::En),
            "Missed \u{00b7} 24/10/2026"
        );
    }

    #[test]
    fn grouping_folds_only_consecutive_same_calls() {
        let history = vec![
            entry("1", "a", CallKind::Voice, Direction::Incoming, false, 300, 131),
            entry("2", "a", CallKind::Voice, Direction::Incoming, false, 200, 89),
            // Kind differs: never folds, different call-back.
            entry("3", "a", CallKind::Video, Direction::Incoming, false, 100, 45),
            entry("4", "b", CallKind::Voice, Direction::Incoming, true, 90, 0),
            // Same peer as the run, separated by b: separate.
            entry("5", "a", CallKind::Voice, Direction::Incoming, false, 80, 25),
        ];
        let rows = group_calls(&history);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].count, 2);
        assert_eq!(rows[0].count_suffix(), " (2)");
        assert_eq!(rows[0].entry.id, "1", "status and date are the newest entry's");
        assert_eq!(rows[1].count, 1);
        assert_eq!(rows[1].count_suffix(), "");
        assert_eq!(missed_count(&history), 1);
        assert_eq!(peer_entries(&history, "a").len(), 4);
    }

    #[test]
    fn search_matches_name_username_and_phone_digits() {
        assert!(search_matches("Alya Prameswari", None, "alya"));
        assert!(search_matches("Alya Prameswari", None, "@alya"));
        assert!(search_matches("Alya", Some("+62 812-3456"), "8123456"));
        assert!(search_matches("+62 812 3456", None, "+62 812"));
        assert!(!search_matches("Alya", Some("+62 812"), "62"), "two digits never match by number");
        assert!(!search_matches("Alya", None, "bima"));
        assert!(search_matches("Alya", None, "  "));
    }

    #[test]
    fn favorite_rows_carry_video_beside_voice() {
        assert_eq!(FAVORITE_CALL_KINDS, [CallKind::Video, CallKind::Voice]);
    }

    /// Records every action a nested tap fires, over the
    /// four pressable parents that carry icon controls:
    /// a history row, a favorite row, the search pill and
    /// the link field, stacked at panel width.
    #[cfg(feature = "headless-shots")]
    struct NestedTapProbe {
        actions: Vec<CallsAction>,
        state: CallsState,
    }

    #[cfg(feature = "headless-shots")]
    fn record_tap(
        probe: &mut NestedTapProbe,
        action: CallsAction,
        _cx: &mut Context<NestedTapProbe>,
    ) {
        probe.actions.push(action);
    }

    #[cfg(feature = "headless-shots")]
    impl gpui::Render for NestedTapProbe {
        fn render(
            &mut self,
            _window: &mut gpui::Window,
            cx: &mut Context<Self>,
        ) -> impl gpui::IntoElement {
            let theme = Theme::dark();
            let row = GroupedRow {
                entry: entry("1", "a", CallKind::Voice, Direction::Incoming, false, 300, 60),
                count: 1,
            };
            let mut favorite = contact("a", "Peer a");
            favorite.favorite = true;
            let load = LoadState::Ready;
            let props = CallsProps {
                theme,
                locale: Locale::En,
                state: &self.state,
                contacts: &[],
                history: &[],
                history_load: &load,
                portrait: false,
                live_mode: true,
                camera_available: true,
                now_unix: 300,
                tz_offset_minutes: 0,
                e2ee_footer: false,
                width: WIDTH,
            };
            div()
                .w(px(WIDTH))
                .flex()
                .flex_col()
                .child(history_row(theme, Locale::En, 300, 0, &row, None, 1, 1, cx, record_tap))
                .child(favorite_row(theme, Locale::En, &favorite, 1, 1, cx, record_tap))
                .child(search_field(
                    theme,
                    Locale::En,
                    "probe-search",
                    "alya",
                    "Search",
                    Field::PanelSearch,
                    None,
                    cx,
                    record_tap,
                ))
                .child(link_field(&props, cx, record_tap))
        }
    }

    /// A tap on a nested icon control fires that control
    /// alone: the history info disc opens call info
    /// without placing the row's call-back, the favorite
    /// video disc calls without opening the chat, and
    /// each clear disc clears without refocusing its
    /// field. Disc centers at panel width: the info and
    /// video discs sit one disc and one gap left of the
    /// trailing disc, the clear discs at the field edge.
    #[cfg(feature = "headless-shots")]
    #[test]
    fn nested_icon_taps_never_fire_the_row_under_them() {
        let mut state = CallsState::new();
        state.link_input = "https://call.whatsapp.com/video/abc".to_owned();
        let mut app = gpui::TestApp::new();
        let mut window =
            app.open_window(|_window, _cx| NestedTapProbe { actions: Vec::new(), state });
        for (x, y) in [(352.0, 32.0), (352.0, 96.0), (404.0, 148.0), (408.0, 192.0)] {
            window.simulate_click(gpui::point(px(x), px(y)), gpui::MouseButton::Left);
        }
        let actions = window.read(|probe, _cx| probe.actions.clone());
        assert_eq!(
            actions,
            [
                CallsAction::OpenHistoryDetail("a".to_owned()),
                CallsAction::StartCall { peer_id: "a".to_owned(), kind: CallKind::Video },
                CallsAction::ClearSearch(Field::PanelSearch),
                CallsAction::ClearSearch(Field::LinkInput),
            ]
        );
    }

    #[test]
    fn favorites_and_picker_follow_the_roster_rules() {
        let mut fav = contact("1", "Alya");
        fav.favorite = true;
        let mut locked = contact("2", "Bima");
        locked.favorite = true;
        locked.locked = true;
        let mut channel = contact("3", "News");
        channel.favorite = true;
        channel.channel = true;
        let plain = contact("4", "Citra");
        let contacts = vec![fav, locked, channel, plain];
        let favorites: Vec<&str> =
            favorite_contacts(&contacts, "").iter().map(|c| c.id.as_str()).collect();
        assert_eq!(favorites, ["1"]);
        let targets: Vec<&str> =
            picker_targets(&contacts, "").iter().map(|c| c.id.as_str()).collect();
        assert_eq!(targets, ["1", "2", "4"], "channels have no call");
    }

    #[test]
    fn visible_rows_filter_search_and_keep_dropped_peers() {
        let mut dropped = entry("9", "gone", CallKind::Voice, Direction::Incoming, true, 50, 0);
        dropped.peer_name = Some("Dropped Peer".to_owned());
        let history =
            vec![entry("1", "a", CallKind::Voice, Direction::Incoming, false, 300, 10), dropped];
        let contacts = vec![contact("a", "Peer a")];
        assert_eq!(visible_rows(&history, &contacts, CallFilter::All, "").len(), 2);
        let missed = visible_rows(&history, &contacts, CallFilter::Missed, "");
        assert_eq!(missed.len(), 1);
        assert_eq!(missed[0].entry.peer_id, "gone");
        // The dropped peer still matches on its own name.
        assert_eq!(visible_rows(&history, &contacts, CallFilter::All, "dropped").len(), 1);
        assert!(visible_rows(&history, &contacts, CallFilter::All, "zzz").is_empty());
    }

    #[test]
    fn grid_shape_and_split_cover_the_table() {
        assert_eq!(grid_shape(0), (0, 0));
        assert_eq!(grid_shape(1), (1, 1));
        assert_eq!(grid_shape(2), (2, 1));
        assert_eq!(grid_shape(4), (2, 2));
        assert_eq!(grid_shape(6), (3, 2));
        assert_eq!(grid_shape(9), (3, 3));
        assert_eq!(grid_shape(12), (4, 3));
        assert_eq!(grid_split(5), (5, 0));
        assert_eq!(grid_split(12), (12, 0));
        assert_eq!(grid_split(20), (11, 9));
        assert_eq!(fit_stage(1280.0, 720.0, 800.0, 600.0), (800.0, 450.0));
        assert_eq!(fit_stage(0.0, 720.0, 800.0, 600.0), (0.0, 0.0));
        assert_eq!(fit_stage(f32::NAN, 720.0, 800.0, 600.0), (0.0, 0.0));
        assert_eq!(tile_edge(440.0), TILE);
        assert!(tile_edge(200.0) < TILE);
        assert_eq!(tile_edge(0.0), 0.0);
    }

    #[test]
    fn link_shape_and_creator_name_never_paint_a_raw_address() {
        assert!(link_shaped("https://call.whatsapp.com/video/abc123"));
        assert!(link_shaped("  https://call.whatsapp.com/voice/abc123  "));
        assert!(!link_shaped("https://example.com/video/abc"));
        assert!(!link_shaped("call.whatsapp.com/video/abc"));
        assert!(!link_shaped("https://call.whatsapp.com/"));
        assert!(!link_shaped("https://call.whatsapp.com/video/a b"));
        assert_eq!(link_creator_name(Some("Alya"), Locale::En), "Alya");
        assert_eq!(link_creator_name(Some("62812@s.whatsapp.net"), Locale::En), "Unknown");
        assert_eq!(link_creator_name(None, Locale::Id), "Tidak dikenal");
    }

    #[test]
    fn dialpad_rules_lead_plus_ceiling_and_submit_range() {
        let mut dial = DialState::default();
        dial.press("+");
        dial.press("+");
        for digit in ["6", "2", "8", "1", "2", "3", "4"] {
            dial.press(digit);
        }
        assert_eq!(dial.number, "+6281234");
        assert!(dial.can_submit());
        dial.press("<");
        assert_eq!(dial.number, "+628123");
        assert!(!dial.can_submit(), "six digits cannot submit");
        dial.press("x");
        assert_eq!(dial.number, "+628123", "non-keys are eaten");
        for _ in 0..20 {
            dial.press("9");
        }
        assert_eq!(dial.digit_count(), MAX_PHONE_DIGITS);
        dial.checking = Some(dial.number.clone());
        assert!(!dial.can_submit(), "no second lookup in flight");
    }

    #[test]
    fn dial_outcomes_stay_distinct_and_stale_answers_drop() {
        let mut state = CallsState::new();
        assert!(state.apply(CallsAction::OpenDialpad));
        for digit in ["6", "2", "8", "1", "2", "3", "4", "5"] {
            assert!(state.apply(CallsAction::DialKey(digit)));
        }
        assert!(!state.apply(CallsAction::DialSubmit), "the caller looks it up");
        assert_eq!(state.dial.checking.as_deref(), Some("62812345"));
        assert!(state.apply(CallsAction::DialSubmit), "guard eats the double tap");
        state.note_dial_not_found("999");
        assert!(state.dial.checking.is_some(), "stale answer dropped");
        state.note_dial_not_found("62812345");
        assert!(state.dial.checking.is_none());
        assert_eq!(
            state.dial.not_found_line(Locale::En).as_deref(),
            Some("62812345 is not on WhatsApp.")
        );
        // Editing clears the outcome: it was another number.
        assert!(state.apply(CallsAction::DialKey("6")));
        assert!(state.dial.not_found.is_none());
        state.note_dial_failed("Network error".to_owned());
        assert_eq!(state.dial.error.as_deref(), Some("Network error"));
        assert!(state.dial.not_found.is_none(), "failure is never not-found");
    }

    #[test]
    fn apply_settles_local_taps_and_hands_back_the_rest() {
        let mut state = CallsState::new();
        assert_eq!(state.link_create_kind, CallKind::Video, "egui default");
        assert!(state.apply(CallsAction::SeeAllFavorites));
        assert_eq!(state.page, CallsPage::FavoritesAll);
        assert!(state.apply(CallsAction::Back));
        assert_eq!(state.page, CallsPage::List);
        assert!(!state.apply(CallsAction::Back), "no back at the list: the shell's");
        assert!(state.apply(CallsAction::SetFilter(CallFilter::Missed)));
        assert!(state.apply(CallsAction::OpenHistoryDetail("a".to_owned())));
        assert!(state.apply(CallsAction::AskClearPeerHistory));
        assert_eq!(state.sheet, Sheet::ClearPeerHistory);
        assert!(!state.apply(CallsAction::ClearPeerHistory("a".to_owned())));
        assert_eq!(state.page, CallsPage::List);
        assert_eq!(state.sheet, Sheet::None);
        // The caller's work returns false, untouched.
        assert!(
            !state.apply(CallsAction::StartCall { peer_id: "a".to_owned(), kind: CallKind::Voice })
        );
        assert!(!state.apply(CallsAction::RetryHistory));
        assert!(!state.apply(CallsAction::OpenChat("a".to_owned())));
    }

    #[test]
    fn picker_selection_selects_and_enter_is_the_callers() {
        let mut state = CallsState::new();
        assert!(state.apply(CallsAction::OpenNewCallPicker));
        assert_eq!(state.sheet, Sheet::NewCallPicker);
        assert!(state.apply(CallsAction::SelectPickerContact("a".to_owned())));
        assert_eq!(state.picker_selected.as_deref(), Some("a"));
        assert!(!state.apply(CallsAction::PickerEnter), "Enter dials voice in the caller");
        assert!(state.apply(CallsAction::CloseSheet));
        assert!(state.picker_selected.is_none(), "closing clears the selection");
    }

    #[test]
    fn link_create_guards_and_approval_rides_to_the_join() {
        let mut state = CallsState::new();
        assert!(state.apply(CallsAction::OpenLinkCreate));
        assert!(state.apply(CallsAction::SetLinkKind(CallKind::Voice)));
        assert!(state.apply(CallsAction::ToggleLinkApproval));
        assert!(!state.apply(CallsAction::CreateLink), "the caller creates");
        assert!(state.link_busy);
        assert!(state.apply(CallsAction::CreateLink), "guard eats the double tap");
        state.note_link_created(CreatedLink {
            url: "https://call.whatsapp.com/voice/abc".to_owned(),
            kind: CallKind::Voice,
            approval: true,
        });
        assert!(!state.link_busy);
        assert!(state.apply(CallsAction::CreateLink), "already created");
        assert_eq!(state.join_approval_for("https://call.whatsapp.com/voice/abc"), Some(true));
        assert_eq!(state.join_approval_for("https://call.whatsapp.com/voice/other"), None);
    }

    #[test]
    fn link_join_preview_dedupes_and_orphans_on_edit() {
        let mut state = CallsState::new();
        assert!(state.apply(CallsAction::OpenLinkJoin));
        assert!(state.apply(CallsAction::PreviewLink), "empty settles here");
        assert_eq!(state.link_error.as_deref(), Some("call.link_error_empty"));
        state.link_input = "https://call.whatsapp.com/video/abc".to_owned();
        assert!(!state.apply(CallsAction::PreviewLink), "the caller previews");
        assert!(state.link_busy);
        assert!(state.apply(CallsAction::PreviewLink), "same text, no repeat dispatch");
        state.note_link_preview(LinkPreview {
            url: "https://call.whatsapp.com/video/abc".to_owned(),
            creator: "Alya".to_owned(),
            kind: CallKind::Video,
            waiting_room: true,
        });
        assert!(state.standing_preview().is_some());
        state.link_input = "https://call.whatsapp.com/video/xyz".to_owned();
        assert!(state.standing_preview().is_none(), "edited past the attempt: orphaned");
        // Send picker from join returns to join on close.
        assert!(state.apply(CallsAction::OpenLinkSend {
            url: "https://call.whatsapp.com/video/abc".to_owned(),
            from_join: true,
        }));
        assert!(state.apply(CallsAction::CloseSheet));
        assert_eq!(state.sheet, Sheet::LinkJoin);
    }

    fn incoming(id: &str) -> PendingIncoming {
        PendingIncoming {
            call_id: id.to_owned(),
            peer_id: "a".to_owned(),
            title: "Alya".to_owned(),
            kind: CallKind::Voice,
            group: false,
            started_at: 100,
        }
    }

    #[test]
    fn incoming_queues_behind_a_live_call_and_presents_after() {
        let mut state = CallsState::new();
        assert!(state.note_incoming(incoming("1")));
        assert_eq!(state.active.as_ref().map(|c| c.phase), Some(CallPhase::Incoming));
        assert!(state.note_incoming(incoming("2")), "first waiter kept");
        assert!(!state.note_incoming(incoming("3")), "later offers drop");
        // Decline is guarded against the double tap.
        assert!(!state.apply(CallsAction::DeclineCall), "the caller declines");
        assert!(state.apply(CallsAction::DeclineCall), "pending eats the second tap");
        let ended = state.note_phase(CallPhase::Ended).expect("ended call returns");
        assert_eq!(ended.outcome(), CallOutcome::Declined);
        assert_eq!(
            state.active.as_ref().map(|c| c.call_id.as_str()),
            Some("2"),
            "the waiter presents when the stage clears"
        );
        assert!(state.pending_incoming.is_none());
    }

    #[test]
    fn outcomes_and_history_records_follow_the_answer_flags() {
        // Missed: rang, nobody answered.
        let mut state = CallsState::new();
        state.note_incoming(incoming("1"));
        let ended = state.note_phase(CallPhase::Ended).unwrap();
        assert_eq!(ended.outcome(), CallOutcome::Missed);
        let record = ended.history_record(999).unwrap();
        assert!(record.missed);
        assert_eq!(record.duration_secs, 0, "never connected, no talk time");
        // Answered elsewhere is not missed.
        let mut state = CallsState::new();
        state.note_incoming(incoming("1"));
        let ended = state.note_ended_elsewhere().unwrap();
        assert_eq!(ended.outcome(), CallOutcome::AnsweredElsewhere);
        assert!(!ended.history_record(0).unwrap().missed);
        // Connected keeps the backend's seconds.
        let mut state = CallsState::new();
        let call = ActiveCall::fresh(
            "9",
            "a",
            "Alya",
            CallKind::Video,
            CallShape { outgoing: true, group: false, link: false },
            100,
        );
        assert_eq!(call.phase, CallPhase::Ringing);
        assert!(state.note_outgoing(call));
        assert!(
            !state.note_outgoing(ActiveCall::fresh(
                "10",
                "b",
                "Bima",
                CallKind::Voice,
                CallShape { outgoing: true, group: false, link: false },
                100,
            )),
            "one call at a time"
        );
        state.note_phase(CallPhase::Active);
        state.tick();
        state.tick();
        assert_eq!(state.active.as_ref().map(|c| c.seconds), Some(2));
        let ended = state.note_phase(CallPhase::Ended).unwrap();
        assert_eq!(ended.outcome(), CallOutcome::Connected);
        assert_eq!(ended.history_record(42).unwrap().duration_secs, 42);
        // A link join starts Connecting and leaves no record.
        let link = ActiveCall::fresh(
            "11",
            "",
            "Call link",
            CallKind::Video,
            CallShape { outgoing: true, group: true, link: true },
            100,
        );
        assert_eq!(link.phase, CallPhase::Connecting);
        assert_eq!(link.status_line(Locale::En), "Waiting for the host to let you in\u{2026}");
        assert!(link.history_record(10).is_none());
    }

    #[test]
    fn optimistic_controls_flip_queue_and_roll_back_in_order() {
        let mut state = CallsState::new();
        let mut call = ActiveCall::fresh(
            "1",
            "a",
            "Alya",
            CallKind::Voice,
            CallShape { outgoing: true, group: true, link: false },
            100,
        );
        call.phase = CallPhase::Active;
        call.connected = true;
        state.active = Some(call);
        // Two mute flips settle the display, send in caller.
        assert!(!state.apply(CallsAction::ToggleControl(ControlKind::Mute)));
        assert!(state.active.as_ref().unwrap().muted);
        assert!(!state.apply(CallsAction::ToggleControl(ControlKind::Mute)));
        assert!(!state.active.as_ref().unwrap().muted);
        let call = state.active.as_mut().unwrap();
        assert_eq!(call.pending_controls(), [ControlKind::Mute]);
        // First failure drops: a newer send still decides.
        assert_eq!(call.fail_control(ControlKind::Mute), Some(FailOutcome::Dropped));
        assert!(!call.muted, "display untouched while a newer send stands");
        // Second failure is the last: restore the original.
        assert_eq!(call.fail_control(ControlKind::Mute), Some(FailOutcome::Restore(false)));
        assert!(call.pending_controls().is_empty());
        // A settled send drops its backup quietly.
        assert!(!state.apply(CallsAction::ToggleControl(ControlKind::Speaker)));
        let call = state.active.as_mut().unwrap();
        assert!(call.speaker);
        call.settle_control(ControlKind::Speaker);
        assert!(call.pending_controls().is_empty());
        assert_eq!(call.fail_control(ControlKind::Speaker), None);
        // Reactions toggle off by tapping the standing one.
        assert!(!state.apply(CallsAction::SendReaction(REACTIONS[0].to_owned())));
        assert_eq!(state.active.as_ref().unwrap().my_reaction.as_deref(), Some(REACTIONS[0]));
        assert!(!state.apply(CallsAction::SendReaction(REACTIONS[0].to_owned())));
        assert!(state.active.as_ref().unwrap().my_reaction.is_none());
    }

    #[test]
    fn controls_refuse_phases_that_cannot_perform_them() {
        let mut state = CallsState::new();
        state.note_incoming(incoming("1"));
        assert!(
            state.apply(CallsAction::ToggleControl(ControlKind::Mute)),
            "incoming has no mute disc; the tap is eaten"
        );
        assert!(state.apply(CallsAction::SendReaction(REACTIONS[0].to_owned())));
        assert!(!state.apply(CallsAction::AcceptCall));
        assert!(state.apply(CallsAction::EndCall), "pending accept eats end");
    }

    #[test]
    fn roster_and_waiting_snapshots_settle_their_sends() {
        let mut call = ActiveCall::fresh(
            "1",
            "g",
            "Group",
            CallKind::Video,
            CallShape { outgoing: true, group: true, link: false },
            100,
        );
        call.phase = CallPhase::Active;
        let mut alya = Participant::new("a", "Alya");
        alya.reaction = Some(REACTIONS[1].to_owned());
        call.participants = vec![alya];
        call.note_invite_send("b");
        call.stage_participant = Some("gone".to_owned());
        call.apply_roster(vec![Participant::new("a", "Alya"), Participant::new("b", "Bima")]);
        assert_eq!(
            call.participants[0].reaction.as_deref(),
            Some(REACTIONS[1]),
            "reactions survive snapshots by id"
        );
        assert!(call.pending_controls().is_empty(), "invite settled by the roster");
        assert!(call.stage_participant.is_none(), "pin clears when its participant left");
        // Waiting room: approval settles on the sent value,
        // waiting sends settle when the user leaves the list.
        call.note_approval_send(true);
        call.note_waiting_send("w1");
        call.apply_waiting(WaitingRoom {
            is_admin: true,
            approval_required: true,
            users: vec![WaitingUser { id: "w1".to_owned(), name: "Wulan".to_owned() }],
        });
        assert_eq!(call.pending_controls(), [ControlKind::WaitingAdmit]);
        assert!(call.waiting_pending("w1"));
        call.apply_waiting(WaitingRoom {
            is_admin: true,
            approval_required: true,
            users: Vec::new(),
        });
        assert!(call.pending_controls().is_empty());
    }

    #[test]
    fn remote_frames_land_on_stage_or_tile_and_retire_whole() {
        fn frame() -> ImageSource {
            ImageSource::Render(
                crate::video_stage::frame_source(1, 1, &[0, 0, 0, 255]).expect("a 1x1 frame"),
            )
        }
        let mut call = ActiveCall::fresh(
            "1",
            "g",
            "Group",
            CallKind::Voice,
            CallShape { outgoing: true, group: true, link: false },
            100,
        );
        call.phase = CallPhase::Active;
        // A sender the roster does not name yet paints the
        // stage, and the frame itself proves video stands.
        assert!(call.apply_remote_frame(Some("a"), frame()).is_empty());
        assert!(call.stage_frame.is_some());
        assert_eq!(call.stage_sender.as_deref(), Some("a"));
        assert!(call.remote_video_on && call.kind.is_video() && call.stage_on());
        // The roster naming the sender moves ownership to
        // their tile on the next frame; the stage copy
        // retires exactly once and the tile proves the
        // camera standing.
        let orphaned = call.apply_roster(vec![Participant::new("a", "Alya")]);
        assert!(orphaned.is_empty(), "a listed participant orphans nothing");
        let replaced = call.apply_remote_frame(Some("a"), frame());
        assert_eq!(replaced.len(), 1, "the stage copy retires");
        assert!(call.stage_frame.is_none() && call.stage_sender.is_none());
        assert!(call.participants[0].frame.is_some() && call.participants[0].video_on);
        // A roster snapshot preserves the tile frame and
        // its proven standing; dropping the participant
        // hands the frame back for retirement.
        let orphaned = call.apply_roster(vec![Participant::new("a", "Alya")]);
        assert!(orphaned.is_empty());
        assert!(call.participants[0].frame.is_some() && call.participants[0].video_on);
        let orphaned = call.apply_roster(Vec::new());
        assert_eq!(orphaned.len(), 1, "a departed participant's frame retires");
        // Remote video off clears frames and standings;
        // teardown takes the preview too, each exactly
        // once.
        assert!(call.apply_remote_frame(None, frame()).is_empty());
        call.preview = Some(frame());
        let cleared = call.clear_remote_frames();
        assert_eq!(cleared.len(), 1);
        assert!(!call.remote_video_on && call.stage_frame.is_none());
        assert!(call.preview.is_some(), "the preview is not remote video");
        let taken = call.take_frames();
        assert_eq!(taken.len(), 1, "teardown takes the preview");
        assert!(call.take_frames().is_empty(), "nothing retires twice");
    }

    #[test]
    fn stage_caption_names_the_sender_and_departure_orphans_the_stage() {
        fn frame() -> ImageSource {
            ImageSource::Render(
                crate::video_stage::frame_source(1, 1, &[0, 0, 0, 255]).expect("a 1x1 frame"),
            )
        }
        let mut call = ActiveCall::fresh(
            "1",
            "g",
            "Group",
            CallKind::Video,
            CallShape { outgoing: true, group: true, link: false },
            100,
        );
        call.phase = CallPhase::Active;
        let mut alya = Participant::new("a", "Alya");
        alya.video_on = true;
        call.participants = vec![alya, Participant::new("b", "Bima")];
        // Bima's frame stands on the stage while Alya holds
        // the holder rule: the caption names Bima, whose
        // picture paints, never Alya.
        call.stage_frame = Some(frame());
        call.stage_frame_at = Some(Instant::now());
        call.stage_sender = Some("b".to_owned());
        assert_eq!(call.stage_caption(Locale::En).as_deref(), Some("Bima"));
        // Bima leaves the roster: the stage frame orphans
        // for retirement exactly once and the sender clears.
        let orphaned = call.apply_roster(vec![Participant::new("a", "Alya")]);
        assert_eq!(orphaned.len(), 1, "the departed sender's stage frame retires");
        assert!(call.stage_frame.is_none() && call.stage_sender.is_none());
        assert!(call.apply_roster(vec![Participant::new("a", "Alya")]).is_empty());
    }

    #[test]
    fn stale_frames_expire_back_to_the_avatar() {
        fn frame() -> ImageSource {
            ImageSource::Render(
                crate::video_stage::frame_source(1, 1, &[0, 0, 0, 255]).expect("a 1x1 frame"),
            )
        }
        let mut call = ActiveCall::fresh(
            "1",
            "g",
            "Group",
            CallKind::Video,
            CallShape { outgoing: true, group: true, link: false },
            100,
        );
        call.phase = CallPhase::Active;
        call.participants = vec![Participant::new("a", "Alya"), Participant::new("b", "Bima")];
        assert!(call.apply_remote_frame(Some("a"), frame()).is_empty());
        assert!(call.apply_remote_frame(Some("b"), frame()).is_empty());
        assert!(call.remote_video_on);
        // Alya's camera stops inside the group: her frame
        // ages past the bound while Bima's stays fresh, so
        // only her tile falls back and only her session is
        // named for dropping.
        let now = Instant::now();
        call.participants[0].frame_at = Some(now - Duration::from_secs(3));
        call.participants[1].frame_at = Some(now);
        let (cleared, senders) = call.expire_stale_frames(now, Duration::from_secs(2));
        assert_eq!(cleared.len(), 1);
        assert_eq!(senders, [Some("a".to_owned())]);
        assert!(call.participants[0].frame.is_none() && !call.participants[0].video_on);
        assert!(call.participants[1].frame.is_some() && call.participants[1].video_on);
        assert!(call.remote_video_on, "Bima still sends");
        // The stage slot expires the same way, and with no
        // frame left the remote-on standing falls too.
        call.participants[1].frame_at = Some(now - Duration::from_secs(3));
        let (cleared, _) = call.expire_stale_frames(now, Duration::from_secs(2));
        assert_eq!(cleared.len(), 1);
        assert!(!call.remote_video_on);
        let (cleared, senders) = call.expire_stale_frames(now, Duration::from_secs(2));
        assert!(cleared.is_empty() && senders.is_empty(), "expiry is idempotent");
    }

    #[test]
    fn stage_holder_prefers_sharing_then_pin_then_video() {
        let mut call = ActiveCall::fresh(
            "1",
            "g",
            "Group",
            CallKind::Video,
            CallShape { outgoing: true, group: true, link: false },
            100,
        );
        call.phase = CallPhase::Active;
        let mut me = Participant::new("me", "You");
        me.is_self = true;
        let mut video = Participant::new("v", "Vina");
        video.video_on = true;
        let plain = Participant::new("p", "Putra");
        call.participants = vec![me, plain, video];
        assert_eq!(call.stage_holder().map(|p| p.id.as_str()), Some("v"));
        call.stage_participant = Some("p".to_owned());
        assert_eq!(call.stage_holder().map(|p| p.id.as_str()), Some("p"));
        call.participants[1].sharing = true;
        assert_eq!(call.stage_holder().map(|p| p.id.as_str()), Some("p"));
        assert_eq!(
            call.stage_caption(Locale::En).as_deref(),
            Some("Putra is sharing their screen")
        );
        assert!(call.stage_on());
        call.phase = CallPhase::Incoming;
        assert!(!call.stage_on(), "the incoming prompt is identity and discs");
    }

    #[test]
    fn a11y_nodes_for_discs_chips_and_rows_validate_clean() {
        for node in [
            a11y::toggle_button("Mute", true),
            a11y::button("End call"),
            a11y::tab("Missed", true, 2, 2),
            a11y::radio("Video call link", true, 1, 2),
            a11y::switch("Require approval to join", false),
            a11y::list_item("Alya (2), Yesterday, 18:47", false, 1, 5),
            a11y::dialog("New call"),
            a11y::search_input("Search", "", "Search"),
        ] {
            assert!(node.validate().is_empty(), "{node:?}");
        }
    }
}

//! Icon facade for the GPUI rewrite: one [`Icon`] enum, one
//! render entry point ([`element`]), no hand-drawn paths and
//! no glyph fallback. Every one of the 128 icons paints as
//! vector paths on the shared 24 by 24 grid ([`VIEW_BOX`])
//! through a GPUI canvas and `PathBuilder`, in exactly the
//! two families the egui shell uses:
//!
//! * Ten WhatsApp-native WDS glyphs ([`Icon::Status`],
//!   [`Icon::Channel`], [`Icon::Communities`],
//!   [`Icon::ChatPlus`], [`Icon::ChatLines`], [`Icon::MetaAi`],
//!   [`Icon::Verified`], [`Icon::CalendarSearch`],
//!   [`Icon::SwitchAccount`], [`Icon::LockPerson`]) read their
//!   `<path>` outlines, fill rules and the one stroked outline
//!   from the verbatim WDS SVG files in `packaging/wds/`,
//!   embedded with `include_bytes!` so the path data cannot
//!   drift from the files `packaging/wds-icons.py` compiles
//!   into the egui WDS fonts. The resting/filled stem pairs
//!   mirror that script's SLOTS table (generated copy:
//!   `crates/ui-kit/src/icons/generated.rs`). Five of the ten
//!   have a distinct filled file; the other five ship one
//!   file for both states, exactly as in the egui fonts.
//! * The other 118 glyphs are Material Symbols Rounded
//!   outlines from `icons_data.rs`, extracted mechanically
//!   from the bundled subset fonts
//!   (`crates/ui-kit/assets/fonts/material-symbols.ttf`, FILL
//!   0, and `material-symbols-filled.ttf`, FILL 1; GRAD 0,
//!   opsz 24, wght 500, built by
//!   `packaging/material-icons.py` from the official
//!   google/material-design-icons source). The codepoint for
//!   each variant is the egui `glyph()` table below, the same
//!   table `scripts/check-icons.py` fences against those
//!   fonts; the extraction maps font units onto the 24 grid.
//!   78 of the 118 outlines differ between FILL 0 and FILL 1;
//!   the rest are identical by upstream design. Ten of the
//!   Material glyphs (the emoji category and ten-second seek
//!   set) are not in the bundled subset fonts yet; their
//!   outlines were extracted by the same mechanical route
//!   from the official variable font the subset is built
//!   from, pinned to the same axes, so the paths carry the
//!   same provenance and only the subset lags.
//!
//! Selected means filled, resting means outline, and hover
//! alone never fills: the reference client's two-style
//! language, same rule as egui `draw` / `draw_filled`.
//! Callers pass `selected` from navigation state, never from
//! hover state.
//!
//! Why paths and not the two routes this module used before:
//! the pinned gpui-ce 0.2 `Svg` element has no `data` source
//! (that arrived in a later release), so WDS glyphs painted
//! through `external_path` at a repo-relative file a shipped
//! binary outside the tree cannot read; and the Material
//! subset fonts carry no family name for GPUI to resolve
//! (the subsetter strips the name table), so Material glyph
//! text fell back to tofu. Canvas paths need neither an
//! asset source nor a font registration, paint identically
//! in a shipped binary, in the repo tree and in the headless
//! shots, and keep each source file's fill rule: even-odd
//! WDS outlines tessellate with `FillRule::EvenOdd`, font
//! outlines with the nonzero winding they were authored in.
//! [`register_fonts`] stays for callers that still want the
//! bundled fonts registered; icons no longer depend on it.
//!
//! API basis, read in the pinned gpui-ce 0.2.2 sources
//! before writing: `canvas(prepaint, paint)` hands the paint
//! closure the element bounds and the window;
//! `PathBuilder::fill()` with
//! `with_style(PathStyle::Fill(FillOptions::default()
//! .with_fill_rule(rule)))`, `move_to`, `line_to`,
//! `curve_to(to, ctrl)`, `cubic_bezier_to(to, a, b)`,
//! `arc_to(radii, rotation, large_arc, sweep, to)`, `close`
//! and `build()`; `window.paint_path(path, color)`.
//!
//! The Meta AI flower paints colored in both states, as
//! native does: [`element_meta_ai`] samples the measured
//! pink-purple to blue-purple ramp ([`META_AI_RAMP`]) in
//! one-point bands under a content mask, the egui shell's
//! `draw_meta_ai` construction. A GPUI `Background` gradient
//! carries exactly two stops (gpui-ce 0.2.2 `color.rs`), so
//! the three-stop ramp cannot ride one `paint_path` fill,
//! and the headless rasterizer skips gradient backgrounds;
//! banded solid fills paint the same ramp on the GPU and in
//! the shots. [`element`] still tints MetaAi in the caller's
//! color for surfaces that ask for a mask. Glyph optical
//! centering
//! needs no disc correction here: the viewBox is the design
//! grid, and the Material optical bump scales ink about the
//! box center without growing the box.

use std::borrow::Cow;

use gpui::{
    canvas, point, prelude::*, px, size, AnyElement, App, Bounds, ContentMask, FillOptions,
    FillRule, PathBuilder, PathStyle,
};

use crate::theme::Color;

// ----------------------------------------------------------------
// Size grid (ported from ui-kit icons.rs, same values)
// ----------------------------------------------------------------

/// Badge and tick glyphs.
pub const SIZE_BADGE: f32 = 12.0;
/// Row and menu-item glyphs.
pub const SIZE_ROW: f32 = 16.0;
/// Menu and list-control glyphs.
pub const SIZE_MENU: f32 = 20.0;
/// Composer and bubble controls.
pub const SIZE_CONTROL: f32 = 20.0;
/// Rail, tab bar and floating action buttons.
pub const SIZE_TAB: f32 = 20.0;
/// Large placeholders on media.
pub const SIZE_LARGE: f32 = 32.0;
/// Empty-state and placeholder display glyphs.
pub const SIZE_DISPLAY: f32 = 40.0;

/// Snaps an arbitrary size to the nearest grid value, ties to
/// the smaller size; NaN rests at [`SIZE_ROW`]. Same contract
/// as ui-kit `snap_size`.
#[must_use]
pub fn snap_size(v: f32) -> f32 {
    if v.is_nan() {
        return SIZE_ROW;
    }
    const GRID: [f32; 7] =
        [SIZE_BADGE, SIZE_ROW, SIZE_MENU, SIZE_CONTROL, SIZE_TAB, SIZE_LARGE, SIZE_DISPLAY];
    let v = v.clamp(SIZE_BADGE, SIZE_DISPLAY);
    GRID.iter().copied().fold(SIZE_BADGE, |best, size| {
        if (size - v).abs() < (best - v).abs() {
            size
        } else {
            best
        }
    })
}

/// A render size the element tree can lay out: non-finite or
/// non-positive sizes rest at [`SIZE_ROW`] instead of painting
/// nothing (or panicking a layout assert) far from the caller.
fn sane_size(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        SIZE_ROW
    }
}

// ----------------------------------------------------------------
// The registry
// ----------------------------------------------------------------

/// Every icon the app draws. The variant set started as a
/// mirror of `crates/ui-kit/src/icons.rs` so a surface
/// porting from egui keeps its vocabulary; the emoji
/// category and seek variants at the end are GPUI-first
/// until the egui subset carries them. Do not add a variant
/// without adding its asset (WDS file or Material outline
/// extracted from the official font) first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Chat,
    ChatLines,
    ChatPlus,
    Megaphone,
    Channel,
    Communities,
    Blocks,
    Settings,
    Attach,
    Search,
    Plus,
    Minus,
    Videocam,
    Link,
    Smile,
    Mic,
    MicOff,
    Phone,
    Video,
    X,
    Bell,
    Shield,
    Key,
    AccountCircle,
    Help,
    Info,
    Check,
    Block,
    CheckCircle,
    ChevronLeft,
    ChevronRight,
    Sparkles,
    Group,
    Play,
    Pause,
    ChevronDown,
    ChevronUp,
    CalendarMonth,
    CalendarSearch,
    Reply,
    OpenInNew,
    ListBulleted,
    Copy,
    Edit,
    Delete,
    Forward,
    Star,
    Pin,
    Bookmark,
    Download,
    Poll,
    React,
    Person,
    Archive,
    MoreVert,
    Image,
    PhotoCamera,
    Document,
    LocationOn,
    Stop,
    LooksOne,
    BellOff,
    Status,
    AddCall,
    CallMade,
    CallReceived,
    CallMissed,
    CallEnd,
    VolumeUp,
    VolumeOff,
    Fullscreen,
    FullscreenExit,
    LogOut,
    Schedule,
    Send,
    ArrowUp,
    Lock,
    Keyboard,
    Done,
    DoneAll,
    Label,
    Storefront,
    Bolt,
    Receipt,
    VideocamOff,
    BackHand,
    ScreenShare,
    GroupAdd,
    Eye,
    EyeOff,
    GridView,
    FilterList,
    Dialpad,
    VideoCall,
    Mail,
    PersonAdd,
    PersonRemove,
    Heart,
    Share,
    Cancel,
    RemoveCircleOutline,
    Timer,
    ArrowBack,
    ArrowForward,
    Backspace,
    AtSign,
    AddPhoto,
    MetaAi,
    Verified,
    Update,
    Sticker,
    Headphones,
    SwapHoriz,
    BugReport,
    SwitchAccount,
    LockPerson,
    Contrast,
    Database,
    History,
    Pets,
    Fastfood,
    SportsSoccer,
    DirectionsCar,
    Lightbulb,
    EmojiSymbols,
    Flag,
    Replay10,
    Forward10,
}

/// Every icon in declaration order: the inventory the
/// vector mapping tests iterate, so a new variant without
/// path data fails there instead of painting tofu.
pub const ALL_ICONS: &[Icon] = &[
    Icon::Chat,
    Icon::ChatLines,
    Icon::ChatPlus,
    Icon::Megaphone,
    Icon::Channel,
    Icon::Communities,
    Icon::Blocks,
    Icon::Settings,
    Icon::Attach,
    Icon::Search,
    Icon::Plus,
    Icon::Minus,
    Icon::Videocam,
    Icon::Link,
    Icon::Smile,
    Icon::Mic,
    Icon::MicOff,
    Icon::Phone,
    Icon::Video,
    Icon::X,
    Icon::Bell,
    Icon::Shield,
    Icon::Key,
    Icon::AccountCircle,
    Icon::Help,
    Icon::Info,
    Icon::Check,
    Icon::Block,
    Icon::CheckCircle,
    Icon::ChevronLeft,
    Icon::ChevronRight,
    Icon::Sparkles,
    Icon::Group,
    Icon::Play,
    Icon::Pause,
    Icon::ChevronDown,
    Icon::ChevronUp,
    Icon::CalendarMonth,
    Icon::CalendarSearch,
    Icon::Reply,
    Icon::OpenInNew,
    Icon::ListBulleted,
    Icon::Copy,
    Icon::Edit,
    Icon::Delete,
    Icon::Forward,
    Icon::Star,
    Icon::Pin,
    Icon::Bookmark,
    Icon::Download,
    Icon::Poll,
    Icon::React,
    Icon::Person,
    Icon::Archive,
    Icon::MoreVert,
    Icon::Image,
    Icon::PhotoCamera,
    Icon::Document,
    Icon::LocationOn,
    Icon::Stop,
    Icon::LooksOne,
    Icon::BellOff,
    Icon::Status,
    Icon::AddCall,
    Icon::CallMade,
    Icon::CallReceived,
    Icon::CallMissed,
    Icon::CallEnd,
    Icon::VolumeUp,
    Icon::VolumeOff,
    Icon::Fullscreen,
    Icon::FullscreenExit,
    Icon::LogOut,
    Icon::Schedule,
    Icon::Send,
    Icon::ArrowUp,
    Icon::Lock,
    Icon::Keyboard,
    Icon::Done,
    Icon::DoneAll,
    Icon::Label,
    Icon::Storefront,
    Icon::Bolt,
    Icon::Receipt,
    Icon::VideocamOff,
    Icon::BackHand,
    Icon::ScreenShare,
    Icon::GroupAdd,
    Icon::Eye,
    Icon::EyeOff,
    Icon::GridView,
    Icon::FilterList,
    Icon::Dialpad,
    Icon::VideoCall,
    Icon::Mail,
    Icon::PersonAdd,
    Icon::PersonRemove,
    Icon::Heart,
    Icon::Share,
    Icon::Cancel,
    Icon::RemoveCircleOutline,
    Icon::Timer,
    Icon::ArrowBack,
    Icon::ArrowForward,
    Icon::Backspace,
    Icon::AtSign,
    Icon::AddPhoto,
    Icon::MetaAi,
    Icon::Verified,
    Icon::Update,
    Icon::Sticker,
    Icon::Headphones,
    Icon::SwapHoriz,
    Icon::BugReport,
    Icon::SwitchAccount,
    Icon::LockPerson,
    Icon::Contrast,
    Icon::Database,
    Icon::History,
    Icon::Pets,
    Icon::Fastfood,
    Icon::SportsSoccer,
    Icon::DirectionsCar,
    Icon::Lightbulb,
    Icon::EmojiSymbols,
    Icon::Flag,
    Icon::Replay10,
    Icon::Forward10,
];

/// Which asset family paints an [`Icon`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconSource {
    /// Verbatim WDS SVG in `packaging/wds/`; `stem` is the
    /// resting file stem, `filled_stem` the selected one.
    /// Equal stems mean WhatsApp ships one file for both
    /// states (see the module note).
    WdsSvg {
        /// Resting (outline) file stem, e.g. `wds-ic-chat`.
        stem: &'static str,
        /// Selected (filled) file stem.
        filled_stem: &'static str,
    },
    /// Material Symbols Rounded subset glyph; `material_name`
    /// is the upstream glyph name the codepoint came from.
    MaterialGlyph {
        /// Upstream Material Symbols name, e.g. `settings`.
        material_name: &'static str,
    },
}

/// Intended GPUI family for the resting Material subset.
/// UNVERIFIED: not yet written into the font, which is why
/// [`element`] paints paths instead of glyph text.
pub const MATERIAL_FAMILY: &str = "whatNext Material";
/// Intended GPUI family for the filled Material subset.
/// UNVERIFIED: not yet written into the font.
pub const MATERIAL_FAMILY_FILLED: &str = "whatNext Material Filled";
/// Real internal family of `wds.ttf` (name table verified).
/// Record only; WDS icons paint from their SVG paths.
pub const WDS_FAMILY: &str = "whatNext WDS";
/// Real internal family of `wds-filled.ttf` (verified).
pub const WDS_FAMILY_FILLED: &str = "whatNext WDS Filled";

/// Meta AI gradient stops measured from the native rail
/// screenshot (egui `meta_ai_ramp`): pink-purple at the top
/// petal through violet to blue-purple at the bottom.
/// [`element_meta_ai`] paints them; [`element`] tints the
/// flower in the caller's color instead.
pub const META_AI_RAMP: [(f32, u32); 3] = [(0.0, 0xe4_7ffa), (0.5, 0xb4_78fa), (1.0, 0x75_58fd)];

impl Icon {
    /// The asset family and names behind this icon.
    #[must_use]
    pub const fn source(self) -> IconSource {
        match self {
            // The ten WDS glyphs: stems from the SLOTS table in
            // packaging/wds-icons.py (generated.rs copy).
            Icon::Status => {
                IconSource::WdsSvg { stem: "wds-ic-status", filled_stem: "wds-ic-status-filled" }
            }
            Icon::Channel => IconSource::WdsSvg {
                stem: "wds-ic-channels",
                filled_stem: "wds-ic-channels-filled",
            },
            Icon::Communities => IconSource::WdsSvg {
                stem: "wds-ic-communities",
                filled_stem: "wds-ic-communities-filled",
            },
            Icon::ChatPlus => IconSource::WdsSvg {
                stem: "wds-ic-new-chat",
                filled_stem: "wds-ic-new-chat-filled",
            },
            Icon::ChatLines => {
                IconSource::WdsSvg { stem: "wds-ic-chat", filled_stem: "wds-ic-chat-filled" }
            }
            Icon::MetaAi => IconSource::WdsSvg {
                stem: "wds-ic-logo-meta-ai",
                filled_stem: "wds-ic-logo-meta-ai",
            },
            Icon::Verified => {
                IconSource::WdsSvg { stem: "wds-ic-verified", filled_stem: "wds-ic-verified" }
            }
            Icon::CalendarSearch => IconSource::WdsSvg {
                stem: "wds-ic-calendar-search",
                filled_stem: "wds-ic-calendar-search",
            },
            Icon::SwitchAccount => IconSource::WdsSvg {
                stem: "wds-ic-switch-account",
                filled_stem: "wds-ic-switch-account",
            },
            Icon::LockPerson => {
                IconSource::WdsSvg { stem: "wds-ic-lock-person", filled_stem: "wds-ic-lock-person" }
            }
            // Material glyphs: upstream names from the egui
            // glyph() table comments.
            Icon::Chat => material("chat_bubble"),
            Icon::Megaphone => material("campaign"),
            Icon::Blocks => material("extension"),
            Icon::Settings => material("settings"),
            Icon::Attach => material("attach_file"),
            Icon::Search => material("search"),
            Icon::Plus => material("add"),
            Icon::Minus => material("remove"),
            Icon::Videocam | Icon::Video => material("videocam"),
            Icon::Link => material("link"),
            Icon::Smile => material("sentiment_satisfied"),
            Icon::Mic => material("mic"),
            Icon::MicOff => material("mic_off"),
            Icon::Phone => material("call"),
            Icon::X => material("close"),
            Icon::Bell => material("notifications"),
            Icon::Shield => material("shield"),
            Icon::Key => material("key"),
            Icon::AccountCircle => material("account_circle"),
            Icon::Help => material("help"),
            Icon::Info => material("info"),
            Icon::Check => material("check"),
            Icon::Block => material("block"),
            Icon::CheckCircle => material("check_circle"),
            Icon::ChevronLeft => material("chevron_left"),
            Icon::ChevronRight => material("chevron_right"),
            Icon::Sparkles => material("auto_awesome"),
            Icon::Group => material("groups"),
            Icon::Play => material("play_arrow"),
            Icon::Pause => material("pause"),
            Icon::ChevronDown => material("expand_more"),
            Icon::ChevronUp => material("expand_less"),
            Icon::CalendarMonth => material("calendar_month"),
            Icon::Reply => material("reply"),
            Icon::OpenInNew => material("open_in_new"),
            Icon::ListBulleted => material("format_list_bulleted"),
            Icon::Copy => material("content_copy"),
            Icon::Edit => material("edit"),
            Icon::Delete => material("delete"),
            Icon::Forward => material("forward"),
            Icon::Star => material("star"),
            Icon::Pin => material("push_pin"),
            Icon::Bookmark => material("bookmark"),
            Icon::Download => material("download"),
            Icon::Poll => material("poll"),
            Icon::React => material("add_reaction"),
            Icon::Person => material("person"),
            Icon::Archive => material("archive"),
            Icon::MoreVert => material("more_vert"),
            Icon::Image => material("image"),
            Icon::PhotoCamera => material("photo_camera"),
            Icon::Document => material("description"),
            Icon::LocationOn => material("location_on"),
            Icon::Stop => material("stop"),
            Icon::LooksOne => material("looks_one"),
            Icon::BellOff => material("notifications_off"),
            Icon::AddCall => material("add_call"),
            Icon::CallMade => material("call_made"),
            Icon::CallReceived => material("call_received"),
            Icon::CallMissed => material("call_missed"),
            Icon::CallEnd => material("call_end"),
            Icon::VolumeUp => material("volume_up"),
            Icon::VolumeOff => material("volume_off"),
            Icon::Fullscreen => material("fullscreen"),
            Icon::FullscreenExit => material("fullscreen_exit"),
            Icon::LogOut => material("logout"),
            Icon::Schedule => material("schedule"),
            Icon::Send => material("send"),
            Icon::ArrowUp => material("arrow_upward"),
            Icon::Lock => material("lock"),
            Icon::Keyboard => material("keyboard"),
            Icon::Done => material("done"),
            Icon::DoneAll => material("done_all"),
            Icon::Label => material("label"),
            Icon::Storefront => material("storefront"),
            Icon::Bolt => material("bolt"),
            Icon::Receipt => material("receipt_long"),
            Icon::VideocamOff => material("videocam_off"),
            Icon::BackHand => material("back_hand"),
            Icon::ScreenShare => material("screen_share"),
            Icon::GroupAdd => material("group_add"),
            Icon::Eye => material("visibility"),
            Icon::EyeOff => material("visibility_off"),
            Icon::GridView => material("grid_view"),
            Icon::FilterList => material("filter_list"),
            Icon::Dialpad => material("dialpad"),
            Icon::VideoCall => material("video_call"),
            Icon::Mail => material("mail"),
            Icon::PersonAdd => material("person_add"),
            Icon::PersonRemove => material("person_remove"),
            Icon::Heart => material("favorite_border"),
            Icon::Share => material("share"),
            Icon::Cancel => material("cancel"),
            Icon::RemoveCircleOutline => material("remove_circle_outline"),
            Icon::Timer => material("timer"),
            Icon::ArrowBack => material("arrow_back"),
            Icon::ArrowForward => material("arrow_forward"),
            Icon::Backspace => material("backspace"),
            Icon::AtSign => material("alternate_email"),
            Icon::AddPhoto => material("add_a_photo"),
            Icon::Update => material("update"),
            Icon::Sticker => material("sticker"),
            Icon::Headphones => material("headphones"),
            Icon::SwapHoriz => material("swap_horiz"),
            Icon::BugReport => material("bug_report"),
            Icon::Contrast => material("contrast"),
            Icon::Database => material("database"),
            Icon::History => material("history"),
            Icon::Pets => material("pets"),
            Icon::Fastfood => material("fastfood"),
            Icon::SportsSoccer => material("sports_soccer"),
            Icon::DirectionsCar => material("directions_car"),
            Icon::Lightbulb => material("lightbulb"),
            Icon::EmojiSymbols => material("emoji_symbols"),
            Icon::Flag => material("flag"),
            Icon::Replay10 => material("replay_10"),
            Icon::Forward10 => material("forward_10"),
        }
    }

    /// Whether this icon paints from a WDS SVG file.
    #[must_use]
    pub const fn is_wds(self) -> bool {
        matches!(self.source(), IconSource::WdsSvg { .. })
    }

    /// The WDS file stem for the given state, or `None` for
    /// Material glyphs.
    #[must_use]
    pub const fn svg_stem(self, selected: bool) -> Option<&'static str> {
        match self.source() {
            IconSource::WdsSvg { stem, filled_stem } => {
                Some(if selected { filled_stem } else { stem })
            }
            IconSource::MaterialGlyph { .. } => None,
        }
    }

    /// Asset-source path for the WDS file (`icons/<stem>.svg`),
    /// kept for a shell that registers an `AssetSource` over
    /// `packaging/wds/`. [`element`] paints the embedded
    /// paths and does not need it. `None` for Material icons.
    #[must_use]
    pub fn asset_path(self, selected: bool) -> Option<&'static str> {
        // Match on the stem keeps every path a literal; no
        // formatting, no allocation in render.
        match self.svg_stem(selected) {
            Some("wds-ic-status") => Some("icons/wds-ic-status.svg"),
            Some("wds-ic-status-filled") => Some("icons/wds-ic-status-filled.svg"),
            Some("wds-ic-channels") => Some("icons/wds-ic-channels.svg"),
            Some("wds-ic-channels-filled") => Some("icons/wds-ic-channels-filled.svg"),
            Some("wds-ic-communities") => Some("icons/wds-ic-communities.svg"),
            Some("wds-ic-communities-filled") => Some("icons/wds-ic-communities-filled.svg"),
            Some("wds-ic-new-chat") => Some("icons/wds-ic-new-chat.svg"),
            Some("wds-ic-new-chat-filled") => Some("icons/wds-ic-new-chat-filled.svg"),
            Some("wds-ic-chat") => Some("icons/wds-ic-chat.svg"),
            Some("wds-ic-chat-filled") => Some("icons/wds-ic-chat-filled.svg"),
            Some("wds-ic-logo-meta-ai") => Some("icons/wds-ic-logo-meta-ai.svg"),
            Some("wds-ic-verified") => Some("icons/wds-ic-verified.svg"),
            Some("wds-ic-calendar-search") => Some("icons/wds-ic-calendar-search.svg"),
            Some("wds-ic-switch-account") => Some("icons/wds-ic-switch-account.svg"),
            Some("wds-ic-lock-person") => Some("icons/wds-ic-lock-person.svg"),
            _ => None,
        }
    }

    /// The verbatim WDS SVG bytes for the given state, embedded
    /// from `packaging/wds/` at compile time. `None` for
    /// Material glyphs, which have no SVG asset in this repo.
    #[must_use]
    pub const fn svg_bytes(self, selected: bool) -> Option<&'static [u8]> {
        let bytes: &[u8] = match (self, selected) {
            (Icon::Status, false) => {
                include_bytes!("../../../packaging/wds/wds-ic-status.svg")
            }
            (Icon::Status, true) => {
                include_bytes!("../../../packaging/wds/wds-ic-status-filled.svg")
            }
            (Icon::Channel, false) => {
                include_bytes!("../../../packaging/wds/wds-ic-channels.svg")
            }
            (Icon::Channel, true) => {
                include_bytes!("../../../packaging/wds/wds-ic-channels-filled.svg")
            }
            (Icon::Communities, false) => {
                include_bytes!("../../../packaging/wds/wds-ic-communities.svg")
            }
            (Icon::Communities, true) => {
                include_bytes!("../../../packaging/wds/wds-ic-communities-filled.svg")
            }
            (Icon::ChatPlus, false) => {
                include_bytes!("../../../packaging/wds/wds-ic-new-chat.svg")
            }
            (Icon::ChatPlus, true) => {
                include_bytes!("../../../packaging/wds/wds-ic-new-chat-filled.svg")
            }
            (Icon::ChatLines, false) => {
                include_bytes!("../../../packaging/wds/wds-ic-chat.svg")
            }
            (Icon::ChatLines, true) => {
                include_bytes!("../../../packaging/wds/wds-ic-chat-filled.svg")
            }
            // One file for both states, as shipped.
            (Icon::MetaAi, _) => {
                include_bytes!("../../../packaging/wds/wds-ic-logo-meta-ai.svg")
            }
            (Icon::Verified, _) => {
                include_bytes!("../../../packaging/wds/wds-ic-verified.svg")
            }
            (Icon::CalendarSearch, _) => {
                include_bytes!("../../../packaging/wds/wds-ic-calendar-search.svg")
            }
            (Icon::SwitchAccount, _) => {
                include_bytes!("../../../packaging/wds/wds-ic-switch-account.svg")
            }
            (Icon::LockPerson, _) => {
                include_bytes!("../../../packaging/wds/wds-ic-lock-person.svg")
            }
            _ => return None,
        };
        Some(bytes)
    }

    /// The vector paths that paint this icon in the given
    /// state, on the shared [`VIEW_BOX`] grid. Every icon is
    /// mapped: the WDS ten read their `<path>` elements from
    /// the embedded verbatim SVG file (fill rule and the one
    /// stroked outline preserved per path), and every other
    /// icon reads its Material Symbols outline from the
    /// generated table in `icons_data.rs`, extracted from the
    /// bundled FILL 0 / FILL 1 subset fonts. There is no glyph
    /// fallback: [`element`] paints exactly these paths.
    #[must_use]
    pub fn paths(self, selected: bool) -> Vec<IconPath> {
        if let Some(bytes) = self.svg_bytes(selected) {
            let text = std::str::from_utf8(bytes).unwrap_or_default();
            return svg_file_paths(text);
        }
        for (icon, resting, filled) in crate::icons_data::MATERIAL_PATHS {
            if *icon == self {
                return vec![IconPath {
                    data: if selected { filled } else { resting },
                    even_odd: false,
                    stroke: false,
                }];
            }
        }
        Vec::new()
    }

    /// The Material Symbols codepoint: the key the generated
    /// path table was extracted by, and, for the glyphs the
    /// bundled subset fonts carry, the egui renderer's glyph.
    /// The emoji category and seek set is upstream-only until
    /// the subset grows those codepoints. For the WDS ten
    /// this is the egui table's fallback arm (the nearest
    /// Material glyph). [`element`] paints paths, never this
    /// glyph. Private use area values: only the bundled
    /// fonts can render them as text.
    #[must_use]
    pub const fn glyph(self) -> char {
        match self {
            Icon::Chat => '\u{e0cb}',                                 // chat_bubble
            Icon::ChatLines | Icon::ChatPlus => '\u{e0c9}',           // chat
            Icon::Megaphone | Icon::Channel => '\u{ef49}',            // campaign
            Icon::Communities | Icon::Group => '\u{f233}',            // groups
            Icon::Blocks => '\u{e87b}',                               // extension
            Icon::Settings => '\u{e8b8}',                             // settings
            Icon::Attach => '\u{e226}',                               // attach_file
            Icon::Search => '\u{ef7a}',                               // search
            Icon::Plus => '\u{e145}',                                 // add
            Icon::Minus => '\u{e15b}',                                // remove
            Icon::Videocam | Icon::Video => '\u{e04b}',               // videocam
            Icon::Link => '\u{e250}',                                 // link
            Icon::Smile => '\u{e813}',                                // sentiment_satisfied
            Icon::Mic => '\u{e31d}',                                  // mic
            Icon::MicOff => '\u{e02b}',                               // mic_off
            Icon::Phone => '\u{f0d4}',                                // call
            Icon::X => '\u{e5cd}',                                    // close
            Icon::Bell => '\u{e7f5}',                                 // notifications
            Icon::Shield => '\u{e9e0}',                               // shield
            Icon::Key => '\u{e73c}',                                  // key
            Icon::AccountCircle => '\u{f20b}',                        // account_circle
            Icon::Help => '\u{e8fd}',                                 // help
            Icon::Info => '\u{e88e}',                                 // info
            Icon::Check => '\u{e668}',                                // check
            Icon::Block => '\u{f08c}',                                // block
            Icon::CheckCircle => '\u{f0be}',                          // check_circle
            Icon::ChevronLeft => '\u{e5cb}',                          // chevron_left
            Icon::ChevronRight => '\u{e5cc}',                         // chevron_right
            Icon::Sparkles | Icon::MetaAi => '\u{e65f}',              // auto_awesome
            Icon::Play => '\u{e037}',                                 // play_arrow
            Icon::Pause => '\u{e034}',                                // pause
            Icon::ChevronDown => '\u{e5cf}',                          // expand_more
            Icon::ChevronUp => '\u{e5ce}',                            // expand_less
            Icon::CalendarMonth | Icon::CalendarSearch => '\u{ebcc}', // calendar_month
            Icon::Reply => '\u{e15e}',                                // reply
            Icon::OpenInNew => '\u{e89e}',                            // open_in_new
            Icon::ListBulleted => '\u{e241}',                         // format_list_bulleted
            Icon::Copy => '\u{e14d}',                                 // content_copy
            Icon::Edit => '\u{f097}',                                 // edit
            Icon::Delete => '\u{e92e}',                               // delete
            Icon::Forward => '\u{f57a}',                              // forward
            Icon::Star => '\u{f09a}',                                 // star
            Icon::Pin => '\u{f10d}',                                  // push_pin
            Icon::Bookmark => '\u{e8e7}',                             // bookmark
            Icon::Download => '\u{f090}',                             // download
            Icon::Poll => '\u{f0cc}',                                 // poll
            Icon::React => '\u{e1d3}',                                // add_reaction
            Icon::Person => '\u{f0d3}',                               // person
            Icon::Archive => '\u{e149}',                              // archive
            Icon::MoreVert => '\u{e5d4}',                             // more_vert
            Icon::Image => '\u{e3f4}',                                // image
            Icon::PhotoCamera => '\u{e412}',                          // photo_camera
            Icon::Document => '\u{e873}',                             // description
            Icon::LocationOn => '\u{f1db}',                           // location_on
            Icon::Stop => '\u{e047}',                                 // stop
            Icon::LooksOne => '\u{e400}',                             // looks_one
            Icon::BellOff => '\u{e7f6}',                              // notifications_off
            Icon::Status => '\u{e917}',                               // donut_large
            Icon::AddCall => '\u{f0b7}',                              // add_call
            Icon::CallMade => '\u{e0b2}',                             // call_made
            Icon::CallReceived => '\u{e0b5}',                         // call_received
            Icon::CallMissed => '\u{e0b4}',                           // call_missed
            Icon::CallEnd => '\u{f0bc}',                              // call_end
            Icon::VolumeUp => '\u{e050}',                             // volume_up
            Icon::VolumeOff => '\u{e04f}',                            // volume_off
            Icon::Fullscreen => '\u{e5d0}',                           // fullscreen
            Icon::FullscreenExit => '\u{e5d1}',                       // fullscreen_exit
            Icon::LogOut => '\u{e9ba}',                               // logout
            Icon::Schedule => '\u{efd6}',                             // schedule
            Icon::Send => '\u{e163}',                                 // send
            Icon::ArrowUp => '\u{e5d8}',                              // arrow_upward
            Icon::Lock => '\u{e899}',                                 // lock
            Icon::Keyboard => '\u{e312}',                             // keyboard
            Icon::Done => '\u{e876}',                                 // done
            Icon::DoneAll => '\u{e877}',                              // done_all
            Icon::Label => '\u{e893}',                                // label
            Icon::Storefront => '\u{ea12}',                           // storefront
            Icon::Bolt => '\u{ea0b}',                                 // bolt
            Icon::Receipt => '\u{ef6e}',                              // receipt_long
            Icon::VideocamOff => '\u{e04c}',                          // videocam_off
            Icon::BackHand => '\u{e764}',                             // back_hand
            Icon::ScreenShare => '\u{e0e2}',                          // screen_share
            Icon::GroupAdd => '\u{e7f0}',                             // group_add
            Icon::Eye => '\u{e8f4}',                                  // visibility
            Icon::EyeOff => '\u{e8f5}',                               // visibility_off
            Icon::GridView => '\u{e9b0}',                             // grid_view
            Icon::FilterList => '\u{e152}',                           // filter_list
            Icon::Dialpad => '\u{e0bc}',                              // dialpad
            Icon::VideoCall => '\u{e070}',                            // video_call
            Icon::Mail => '\u{e159}',                                 // mail
            Icon::PersonAdd => '\u{ea4d}',                            // person_add
            Icon::PersonRemove => '\u{ef66}',                         // person_remove
            Icon::Heart => '\u{e87e}',                                // favorite_border
            Icon::Share => '\u{e80d}',                                // share
            Icon::Cancel => '\u{e888}',                               // cancel
            Icon::RemoveCircleOutline => '\u{f08f}',                  // remove_circle_outline
            Icon::Timer => '\u{e425}',                                // timer
            Icon::ArrowBack => '\u{e5c4}',                            // arrow_back
            Icon::ArrowForward => '\u{e5c8}',                         // arrow_forward
            Icon::Backspace => '\u{e14a}',                            // backspace
            Icon::AtSign => '\u{e0e6}',                               // alternate_email
            Icon::AddPhoto => '\u{e439}',                             // add_a_photo
            Icon::Verified | Icon::SwitchAccount | Icon::LockPerson => '\u{ef76}', // verified
            Icon::Update => '\u{e923}',                               // update
            Icon::Sticker => '\u{e707}',                              // sticker
            Icon::Headphones => '\u{f01f}',                           // headphones
            Icon::SwapHoriz => '\u{e8d4}',                            // swap_horiz
            Icon::BugReport => '\u{e868}',                            // bug_report
            Icon::Contrast => '\u{eb37}',                             // contrast
            Icon::Database => '\u{f20e}',                             // database
            Icon::History => '\u{e8b3}',                              // history
            Icon::Pets => '\u{e91d}',                                 // pets
            Icon::Fastfood => '\u{e57a}',                             // fastfood
            Icon::SportsSoccer => '\u{ea2f}',                         // sports_soccer
            Icon::DirectionsCar => '\u{eff7}',                        // directions_car
            Icon::Lightbulb => '\u{e90f}',                            // lightbulb
            Icon::EmojiSymbols => '\u{ea1e}',                         // emoji_symbols
            Icon::Flag => '\u{f0c6}',                                 // flag
            Icon::Replay10 => '\u{e059}',                             // replay_10
            Icon::Forward10 => '\u{e056}',                            // forward_10
        }
    }

    /// The codepoint in the bundled WDS fonts, or `None` for
    /// Material icons. Record only: [`element`] paints the
    /// SVG paths; this glyph in [`WDS_FAMILY`] /
    /// [`WDS_FAMILY_FILLED`] is the same path data compiled
    /// by `packaging/wds-icons.py` for the egui shell.
    #[must_use]
    pub const fn wds_glyph(self) -> Option<char> {
        match self {
            Icon::Status => Some('\u{e001}'),
            Icon::Channel => Some('\u{e002}'),
            Icon::Communities => Some('\u{e003}'),
            Icon::ChatPlus => Some('\u{e004}'),
            Icon::ChatLines => Some('\u{e005}'),
            Icon::MetaAi => Some('\u{e006}'),
            Icon::Verified => Some('\u{e007}'),
            Icon::CalendarSearch => Some('\u{e008}'),
            Icon::SwitchAccount => Some('\u{e009}'),
            Icon::LockPerson => Some('\u{e00a}'),
            _ => None,
        }
    }

    /// Optical size correction for Material glyphs, ported from
    /// ui-kit `optical`: glyphs that read light at one pixel
    /// size get a small bump, within 10 percent so stroke
    /// weights match. WDS SVGs need no correction (the viewBox
    /// is the design grid) and always return 1.0 here.
    #[must_use]
    pub const fn optical(self) -> f32 {
        match self {
            Icon::Chat | Icon::MoreVert => 1.10,
            Icon::Search
            | Icon::Mic
            | Icon::Download
            | Icon::BellOff
            | Icon::Done
            | Icon::DoneAll
            | Icon::Schedule => 1.06,
            Icon::Phone | Icon::Document | Icon::Edit => 1.04,
            _ => 1.0,
        }
    }
}

/// Shorthand for a Material source arm.
const fn material(material_name: &'static str) -> IconSource {
    IconSource::MaterialGlyph { material_name }
}

// ----------------------------------------------------------------
// Surface inventories
//
// Which icons each surface draws, read off the egui shell
// (rail: crates/app/src/shell/rail.rs; headers: chatlist and
// conversation chrome; composer: conversation/composer.rs and
// composer_recording.rs; menus: chatlist and conversation
// context menus; settings: crates/app/src/settings/; status
// and calls: crates/app/src/panels/status*.rs and calls*.rs).
// These lists are the porting checklist for each surface and
// the fixture set for screenshot pairs; they are not render
// order except RAIL_ICONS, which follows the native rail.
// ----------------------------------------------------------------

/// Rail, native order: Chats, Calls, Status (Updates),
/// Channels, Communities, Meta AI, then the lower set (Update,
/// Bug center) above the profile avatar, which is a photo disc,
/// not an icon. No switch-account and no gallery entry: native
/// has neither (rail.rs note).
pub const RAIL_ICONS: &[Icon] = &[
    Icon::ChatLines,
    Icon::Phone,
    Icon::Status,
    Icon::Channel,
    Icon::Communities,
    Icon::MetaAi,
    Icon::Update,
    Icon::BugReport,
];

/// Chat-list header and conversation header: new chat, search,
/// filter, overflow, call and video actions, back and close.
pub const HEADER_ICONS: &[Icon] = &[
    Icon::ChatPlus,
    Icon::Search,
    Icon::ChevronDown,
    Icon::MoreVert,
    Icon::Phone,
    Icon::Videocam,
    Icon::ArrowBack,
    Icon::X,
    Icon::Archive,
    Icon::Settings,
    Icon::SwitchAccount,
    Icon::LockPerson,
];

/// Composer row and recording state: emoji, attach, mic/send
/// swap, plus the attach-sheet and recording glyphs the egui
/// composer reaches (document, camera, gallery, location,
/// poll, event, pause/play, delete).
pub const COMPOSER_ICONS: &[Icon] = &[
    Icon::Smile,
    Icon::Attach,
    Icon::Mic,
    Icon::Send,
    Icon::Plus,
    Icon::Sticker,
    Icon::PhotoCamera,
    Icon::Image,
    Icon::Document,
    Icon::LocationOn,
    Icon::Poll,
    Icon::CalendarMonth,
    Icon::Play,
    Icon::Pause,
    Icon::Delete,
    Icon::X,
];

/// Context menus and message actions: reply, react, forward,
/// copy, edit, pin, star, download, info, delete, and the
/// chat-list row menu set (archive, mute, label, block).
pub const MENU_ICONS: &[Icon] = &[
    Icon::Reply,
    Icon::React,
    Icon::Forward,
    Icon::Copy,
    Icon::Edit,
    Icon::Pin,
    Icon::Star,
    Icon::Download,
    Icon::Info,
    Icon::Delete,
    Icon::Archive,
    Icon::BellOff,
    Icon::Label,
    Icon::Block,
    Icon::CheckCircle,
    Icon::ChevronDown,
];

/// Settings rows and subpages: profile, privacy, chats,
/// notifications, appearance, help, keyboard shortcuts, plus
/// the drill-in chevrons and back arrow.
pub const SETTINGS_ICONS: &[Icon] = &[
    Icon::AccountCircle,
    Icon::Person,
    Icon::Lock,
    Icon::Shield,
    Icon::ChatLines,
    Icon::Bell,
    Icon::Image,
    Icon::Smile,
    Icon::Keyboard,
    Icon::Help,
    Icon::Info,
    Icon::Group,
    Icon::Block,
    Icon::Phone,
    Icon::Status,
    Icon::ArrowBack,
    Icon::ChevronRight,
    Icon::ChevronLeft,
    Icon::Check,
];

/// Status list, viewer and composer: add, camera, text status
/// edit, privacy audience, mute, view count, like, reply send.
pub const STATUS_ICONS: &[Icon] = &[
    Icon::Status,
    Icon::Plus,
    Icon::PhotoCamera,
    Icon::Edit,
    Icon::Lock,
    Icon::Person,
    Icon::PersonRemove,
    Icon::Bell,
    Icon::BellOff,
    Icon::Eye,
    Icon::Heart,
    Icon::Play,
    Icon::Pause,
    Icon::ChevronLeft,
    Icon::ChevronRight,
    Icon::ChevronDown,
    Icon::MoreVert,
    Icon::Delete,
    Icon::Send,
    Icon::Smile,
    Icon::Check,
    Icon::X,
];

/// Calls list, dialpad, favorites, link join/send and the call
/// overlay: direction glyphs, add call, video, link, mic and
/// camera toggles, speaker, screen share, end call.
pub const CALLS_ICONS: &[Icon] = &[
    Icon::Phone,
    Icon::Video,
    Icon::Videocam,
    Icon::AddCall,
    Icon::CallMade,
    Icon::CallReceived,
    Icon::CallMissed,
    Icon::CallEnd,
    Icon::Link,
    Icon::Search,
    Icon::Dialpad,
    Icon::Mic,
    Icon::MicOff,
    Icon::VideocamOff,
    Icon::VolumeUp,
    Icon::VolumeOff,
    Icon::ScreenShare,
    Icon::Backspace,
    Icon::ArrowBack,
    Icon::X,
];

// ----------------------------------------------------------------
// Vector paths
// ----------------------------------------------------------------

/// The shared icon grid every path below is authored on:
/// WDS files declare `viewBox="0 0 24 24"` and the Material
/// outlines are extracted onto the same 24 by 24 grid, so one
/// scale (`size / VIEW_BOX`) paints both families.
pub const VIEW_BOX: f32 = 24.0;

/// One filled outline of an icon, in [`VIEW_BOX`] grid units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconPath {
    /// SVG path data (absolute and relative commands; the
    /// parser in this module covers the full command set the
    /// WDS files and the generated Material table use).
    pub data: &'static str,
    /// The source file declares `fill-rule="evenodd"` for
    /// this path. Material font outlines are nonzero winding
    /// and always carry `false` here.
    pub even_odd: bool,
    /// The source file also strokes this path in the same
    /// color (one WDS outline does). Painted as a stroke of
    /// one grid unit over the fill, matching the SVG.
    pub stroke: bool,
}

/// Splits a verbatim WDS SVG file into its `<path>` outlines,
/// keeping each path's own fill rule and stroke flag. The
/// files are the single source: nothing is copied out of
/// them, the `d` attribute is borrowed in place.
fn svg_file_paths(text: &'static str) -> Vec<IconPath> {
    let mut paths = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("<path ") {
        rest = &rest[start..];
        let Some(end) = rest.find('>') else { break };
        let tag = &rest[..end];
        if let Some(d_start) = tag.find("d=\"") {
            let after = &tag[d_start + 3..];
            if let Some(d_end) = after.find('"') {
                paths.push(IconPath {
                    data: &after[..d_end],
                    even_odd: tag.contains("fill-rule=\"evenodd\""),
                    stroke: tag.contains("stroke="),
                });
            }
        }
        rest = &rest[end + 1..];
    }
    paths
}

/// One absolute segment of parsed path data, grid units.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Arc { rx: f32, ry: f32, rotation: f32, large_arc: bool, sweep: bool, x: f32, y: f32 },
    Close,
}

/// A cursor over SVG path data: numbers (including the
/// packed forms `-.5`, `.5.5` and `1-2` the WDS files use),
/// command letters and single-digit arc flags.
struct PathCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl PathCursor<'_> {
    fn skip_separators(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r' | b',')
        {
            self.pos += 1;
        }
    }

    fn peek_command(&mut self) -> Option<u8> {
        self.skip_separators();
        self.bytes.get(self.pos).copied().filter(u8::is_ascii_alphabetic)
    }

    fn number(&mut self) -> Option<f32> {
        self.skip_separators();
        let start = self.pos;
        if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
            self.pos += 1;
        }
        let mut digits = false;
        while self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
            digits = true;
            self.pos += 1;
        }
        if self.bytes.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            while self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
                digits = true;
                self.pos += 1;
            }
        }
        if !digits {
            self.pos = start;
            return None;
        }
        if matches!(self.bytes.get(self.pos), Some(b'e' | b'E')) {
            let mut probe = self.pos + 1;
            if matches!(self.bytes.get(probe), Some(b'+' | b'-')) {
                probe += 1;
            }
            if self.bytes.get(probe).is_some_and(u8::is_ascii_digit) {
                self.pos = probe;
                while self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
                    self.pos += 1;
                }
            }
        }
        std::str::from_utf8(&self.bytes[start..self.pos]).ok()?.parse().ok()
    }

    fn flag(&mut self) -> Option<bool> {
        self.skip_separators();
        match self.bytes.get(self.pos) {
            Some(b'0') => {
                self.pos += 1;
                Some(false)
            }
            Some(b'1') => {
                self.pos += 1;
                Some(true)
            }
            _ => None,
        }
    }
}

/// Parses SVG path data into absolute segments. Returns
/// `None` on any malformed command, so a bad asset paints
/// nothing and the mapping tests fail, instead of painting a
/// partial glyph. Covers every command the WDS files and the
/// generated Material table use, with implicit repeats and
/// the smooth-curve reflections.
fn parse_path(data: &str) -> Option<Vec<Seg>> {
    let mut cursor = PathCursor { bytes: data.as_bytes(), pos: 0 };
    let mut segs = Vec::new();
    let (mut cx, mut cy) = (0.0_f32, 0.0_f32);
    let (mut start_x, mut start_y) = (0.0_f32, 0.0_f32);
    let mut prev_quad_ctrl: Option<(f32, f32)> = None;
    let mut prev_cubic_ctrl: Option<(f32, f32)> = None;
    let mut command = 0_u8;
    loop {
        if let Some(next) = cursor.peek_command() {
            command = next;
            cursor.pos += 1;
            if matches!(command, b'Z' | b'z') {
                segs.push(Seg::Close);
                cx = start_x;
                cy = start_y;
                prev_quad_ctrl = None;
                prev_cubic_ctrl = None;
                command = 0;
                continue;
            }
        } else if command == 0 {
            break;
        }
        // Implicit repeat: after a moveto pair the following
        // pairs are linetos of the same relativity.
        let relative = command.is_ascii_lowercase();
        let (ox, oy) = if relative { (cx, cy) } else { (0.0, 0.0) };
        match command.to_ascii_uppercase() {
            b'M' => {
                let x = cursor.number()? + ox;
                let y = cursor.number()? + oy;
                segs.push(Seg::Move(x, y));
                cx = x;
                cy = y;
                start_x = x;
                start_y = y;
                command = if relative { b'l' } else { b'L' };
                prev_quad_ctrl = None;
                prev_cubic_ctrl = None;
            }
            b'L' => {
                let x = cursor.number()? + ox;
                let y = cursor.number()? + oy;
                segs.push(Seg::Line(x, y));
                cx = x;
                cy = y;
                prev_quad_ctrl = None;
                prev_cubic_ctrl = None;
            }
            b'H' => {
                let x = cursor.number()? + ox;
                segs.push(Seg::Line(x, cy));
                cx = x;
                prev_quad_ctrl = None;
                prev_cubic_ctrl = None;
            }
            b'V' => {
                let y = cursor.number()? + oy;
                segs.push(Seg::Line(cx, y));
                cy = y;
                prev_quad_ctrl = None;
                prev_cubic_ctrl = None;
            }
            b'Q' => {
                let qx = cursor.number()? + ox;
                let qy = cursor.number()? + oy;
                let x = cursor.number()? + ox;
                let y = cursor.number()? + oy;
                segs.push(Seg::Quad(qx, qy, x, y));
                prev_quad_ctrl = Some((qx, qy));
                prev_cubic_ctrl = None;
                cx = x;
                cy = y;
            }
            b'T' => {
                let (qx, qy) =
                    prev_quad_ctrl.map_or((cx, cy), |(px, py)| (2.0 * cx - px, 2.0 * cy - py));
                let x = cursor.number()? + ox;
                let y = cursor.number()? + oy;
                segs.push(Seg::Quad(qx, qy, x, y));
                prev_quad_ctrl = Some((qx, qy));
                prev_cubic_ctrl = None;
                cx = x;
                cy = y;
            }
            b'C' => {
                let ax = cursor.number()? + ox;
                let ay = cursor.number()? + oy;
                let bx = cursor.number()? + ox;
                let by = cursor.number()? + oy;
                let x = cursor.number()? + ox;
                let y = cursor.number()? + oy;
                segs.push(Seg::Cubic(ax, ay, bx, by, x, y));
                prev_cubic_ctrl = Some((bx, by));
                prev_quad_ctrl = None;
                cx = x;
                cy = y;
            }
            b'S' => {
                let (ax, ay) =
                    prev_cubic_ctrl.map_or((cx, cy), |(px, py)| (2.0 * cx - px, 2.0 * cy - py));
                let bx = cursor.number()? + ox;
                let by = cursor.number()? + oy;
                let x = cursor.number()? + ox;
                let y = cursor.number()? + oy;
                segs.push(Seg::Cubic(ax, ay, bx, by, x, y));
                prev_cubic_ctrl = Some((bx, by));
                prev_quad_ctrl = None;
                cx = x;
                cy = y;
            }
            b'A' => {
                let rx = cursor.number()?;
                let ry = cursor.number()?;
                let rotation = cursor.number()?;
                let large_arc = cursor.flag()?;
                let sweep = cursor.flag()?;
                let x = cursor.number()? + ox;
                let y = cursor.number()? + oy;
                segs.push(Seg::Arc { rx, ry, rotation, large_arc, sweep, x, y });
                prev_quad_ctrl = None;
                prev_cubic_ctrl = None;
                cx = x;
                cy = y;
            }
            _ => return None,
        }
        cursor.skip_separators();
        if cursor.pos >= cursor.bytes.len() {
            break;
        }
    }
    if segs.is_empty() {
        None
    } else {
        Some(segs)
    }
}

// ----------------------------------------------------------------
// Fonts
// ----------------------------------------------------------------

/// Registers the bundled icon fonts with GPUI's text system.
/// Icons paint as paths and no longer need this; it stays
/// for callers that draw the bundled glyphs as text.
/// Material family resolution is UNVERIFIED until the
/// subsets are regenerated with family names (the subsetter
/// strips the name table); the WDS fonts carry real families
/// and back the [`Icon::wds_glyph`] record. Failure is
/// returned, not swallowed.
pub fn register_fonts(cx: &App) -> gpui::Result<()> {
    cx.text_system().add_fonts(vec![
        Cow::Borrowed(
            &include_bytes!("../../../crates/ui-kit/assets/fonts/material-symbols.ttf")[..],
        ),
        Cow::Borrowed(
            &include_bytes!("../../../crates/ui-kit/assets/fonts/material-symbols-filled.ttf")[..],
        ),
        Cow::Borrowed(&include_bytes!("../../../crates/ui-kit/assets/fonts/wds.ttf")[..]),
        Cow::Borrowed(&include_bytes!("../../../crates/ui-kit/assets/fonts/wds-filled.ttf")[..]),
    ])
}

/// The intended font family for a Material glyph drawn as
/// text in the given state. [`element`] paints paths and
/// does not use this.
#[must_use]
pub const fn material_family(selected: bool) -> &'static str {
    if selected {
        MATERIAL_FAMILY_FILLED
    } else {
        MATERIAL_FAMILY
    }
}

// ----------------------------------------------------------------
// Render
// ----------------------------------------------------------------

/// Builds one GPUI path from parsed segments, scaled from
/// the [`VIEW_BOX`] grid into the element box. `offset` and
/// `scale` carry the optical bump: the box never grows, the
/// ink centers inside it.
fn build_path(
    path: IconPath,
    stroke: bool,
    origin: gpui::Point<gpui::Pixels>,
    offset: f32,
    scale: f32,
) -> Option<gpui::Path<gpui::Pixels>> {
    let segs = parse_path(path.data)?;
    let mut builder = if stroke {
        // The one stroked WDS outline strokes at one grid
        // unit, the SVG default its file relies on.
        PathBuilder::stroke(px(scale))
    } else {
        let rule = if path.even_odd { FillRule::EvenOdd } else { FillRule::NonZero };
        PathBuilder::fill().with_style(PathStyle::Fill(FillOptions::default().with_fill_rule(rule)))
    };
    let at = |x: f32, y: f32| {
        point(origin.x + px(offset + x * scale), origin.y + px(offset + y * scale))
    };
    for seg in segs {
        match seg {
            Seg::Move(x, y) => builder.move_to(at(x, y)),
            Seg::Line(x, y) => builder.line_to(at(x, y)),
            Seg::Quad(qx, qy, x, y) => builder.curve_to(at(x, y), at(qx, qy)),
            Seg::Cubic(ax, ay, bx, by, x, y) => {
                builder.cubic_bezier_to(at(x, y), at(ax, ay), at(bx, by));
            }
            Seg::Arc { rx, ry, rotation, large_arc, sweep, x, y } => {
                builder.arc_to(
                    point(px(rx * scale), px(ry * scale)),
                    px(rotation),
                    large_arc,
                    sweep,
                    at(x, y),
                );
            }
            Seg::Close => builder.close(),
        }
    }
    builder.build().ok()
}

/// Paints `icon` in a `size` by `size` box, tinted `color`.
/// `selected` picks the filled asset (WDS filled file, or
/// the Material FILL 1 outline); resting picks the outline
/// asset. Pass navigation state for `selected`, never hover.
///
/// Every icon paints as vector paths through a GPUI canvas
/// and `PathBuilder`: no font glyph, no filesystem asset, so
/// a shipped binary paints the same ink as the repo tree and
/// the headless shots count these as scene paths. The
/// element carries no hit box, label or tooltip: the caller
/// owns the button (id, role, aria label, click) and centers
/// this inside it, the same split as egui `draw` inside
/// `rail_button`.
#[must_use]
pub fn element(icon: Icon, size: f32, color: Color, selected: bool) -> AnyElement {
    let size = sane_size(size);
    let paths = icon.paths(selected);
    let optical = icon.optical();
    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _state, window, _cx| {
            let box_size = f32::from(bounds.size.width).min(f32::from(bounds.size.height));
            let painted = box_size * optical;
            let scale = painted / VIEW_BOX;
            let offset = (box_size - painted) / 2.0;
            for path in &paths {
                if let Some(built) = build_path(*path, false, bounds.origin, offset, scale) {
                    window.paint_path(built, color.gpui());
                }
                if path.stroke {
                    if let Some(built) = build_path(*path, true, bounds.origin, offset, scale) {
                        window.paint_path(built, color.gpui());
                    }
                }
            }
        },
    )
    .size(px(size))
    .flex_none()
    .into_any_element()
}

/// The Meta AI ramp color at `t` in `0.0..=1.0`, linearly
/// interpolated between the measured stops (egui
/// `meta_ai_ramp`). A non-finite `t` rests at the top stop.
#[must_use]
pub fn meta_ai_color(t: f32) -> Color {
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
    let (from, to) = if t < META_AI_RAMP[1].0 {
        (META_AI_RAMP[0], META_AI_RAMP[1])
    } else {
        (META_AI_RAMP[1], META_AI_RAMP[2])
    };
    let span = to.0 - from.0;
    let local = if span > 0.0 { (t - from.0) / span } else { 0.0 };
    Color::opaque(from.1).mix(Color::opaque(to.1), local)
}

/// Paints the Meta AI flower in its native gradient: the
/// WDS path repainted in one-point horizontal bands, each
/// band clipped by a content mask and filled with the ramp
/// color at its center, exactly the egui `draw_meta_ai`
/// construction. API basis, read in the pinned gpui-ce
/// 0.2.2 sources: `Window::with_content_mask` intersects a
/// `ContentMask { bounds }` for the closure, and
/// `Window::paint_path` takes `impl Into<Background>`, so a
/// solid token color paints per band. The element carries
/// no hit box or label; the caller owns the button.
#[must_use]
pub fn element_meta_ai(icon_size: f32) -> AnyElement {
    let icon_size = sane_size(icon_size);
    let paths = Icon::MetaAi.paths(false);
    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _state, window, _cx| {
            let box_size = f32::from(bounds.size.width).min(f32::from(bounds.size.height));
            let scale = box_size / VIEW_BOX;
            let bands = box_size.ceil().max(1.0) as u32;
            let band_h = box_size / bands as f32;
            for band in 0..bands {
                let y = f32::from(bounds.origin.y) + band as f32 * band_h;
                // The half point of overlap keeps adjacent
                // bands from leaving a hairline seam, as in
                // the egui clip rect.
                let mask = ContentMask {
                    bounds: Bounds {
                        origin: point(bounds.origin.x, px(y)),
                        size: size(bounds.size.width, px(band_h + 0.5)),
                    },
                };
                let color = meta_ai_color((band as f32 + 0.5) / bands as f32);
                window.with_content_mask(Some(mask), |window| {
                    for path in &paths {
                        if let Some(built) = build_path(*path, false, bounds.origin, 0.0, scale) {
                            window.paint_path(built, color.gpui());
                        }
                        if path.stroke {
                            if let Some(built) = build_path(*path, true, bounds.origin, 0.0, scale)
                            {
                                window.paint_path(built, color.gpui());
                            }
                        }
                    }
                });
            }
        },
    )
    .size(px(icon_size))
    .flex_none()
    .into_any_element()
}

/// Resting (outline) shorthand for [`element`].
#[must_use]
pub fn element_resting(icon: Icon, size: f32, color: Color) -> AnyElement {
    element(icon, size, color, false)
}

/// Selected (filled) shorthand for [`element`].
#[must_use]
pub fn element_selected(icon: Icon, size: f32, color: Color) -> AnyElement {
    element(icon, size, color, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WDS_TEN: [Icon; 10] = [
        Icon::Status,
        Icon::Channel,
        Icon::Communities,
        Icon::ChatPlus,
        Icon::ChatLines,
        Icon::MetaAi,
        Icon::Verified,
        Icon::CalendarSearch,
        Icon::SwitchAccount,
        Icon::LockPerson,
    ];

    #[test]
    fn wds_glyphs_are_exactly_the_native_set() {
        for icon in WDS_TEN {
            assert!(icon.is_wds(), "{icon:?} is a WDS glyph");
            assert!(icon.wds_glyph().is_some(), "{icon:?} has a WDS codepoint");
            for selected in [false, true] {
                let bytes = icon.svg_bytes(selected).expect("WDS svg bytes");
                let text = std::str::from_utf8(bytes).expect("svg is utf8");
                assert!(text.contains("viewBox=\"0 0 24 24\""), "{icon:?} viewBox");
                let stem = icon.svg_stem(selected).expect("WDS stem");
                assert!(text.contains(stem), "{icon:?} title carries its stem {stem}");
                assert_eq!(
                    icon.asset_path(selected),
                    Some(match stem {
                        "wds-ic-status" => "icons/wds-ic-status.svg",
                        "wds-ic-status-filled" => "icons/wds-ic-status-filled.svg",
                        "wds-ic-channels" => "icons/wds-ic-channels.svg",
                        "wds-ic-channels-filled" => "icons/wds-ic-channels-filled.svg",
                        "wds-ic-communities" => "icons/wds-ic-communities.svg",
                        "wds-ic-communities-filled" => "icons/wds-ic-communities-filled.svg",
                        "wds-ic-new-chat" => "icons/wds-ic-new-chat.svg",
                        "wds-ic-new-chat-filled" => "icons/wds-ic-new-chat-filled.svg",
                        "wds-ic-chat" => "icons/wds-ic-chat.svg",
                        "wds-ic-chat-filled" => "icons/wds-ic-chat-filled.svg",
                        "wds-ic-logo-meta-ai" => "icons/wds-ic-logo-meta-ai.svg",
                        "wds-ic-verified" => "icons/wds-ic-verified.svg",
                        "wds-ic-calendar-search" => "icons/wds-ic-calendar-search.svg",
                        "wds-ic-switch-account" => "icons/wds-ic-switch-account.svg",
                        "wds-ic-lock-person" => "icons/wds-ic-lock-person.svg",
                        other => panic!("unexpected stem {other}"),
                    })
                );
            }
        }
        for icon in [Icon::Chat, Icon::Settings, Icon::Search, Icon::Send, Icon::BugReport] {
            assert!(!icon.is_wds(), "{icon:?} is a Material glyph");
            assert!(icon.wds_glyph().is_none());
            assert!(icon.svg_bytes(false).is_none());
            assert!(icon.svg_bytes(true).is_none());
            assert!(icon.asset_path(false).is_none());
            assert!(
                ('\u{e000}'..='\u{f8ff}').contains(&icon.glyph()),
                "{icon:?} glyph is private use"
            );
        }
    }

    #[test]
    fn meta_ai_ramp_runs_pink_purple_to_blue_purple() {
        assert_eq!(meta_ai_color(0.0).hex, 0xe4_7ffa);
        assert_eq!(meta_ai_color(0.5).hex, 0xb4_78fa);
        assert_eq!(meta_ai_color(1.0).hex, 0x75_58fd);
        assert_eq!(meta_ai_color(f32::NAN).hex, 0xe4_7ffa);
        assert_eq!(meta_ai_color(2.0).hex, 0x75_58fd);
    }

    #[test]
    fn every_icon_maps_to_vector_paths_on_the_shared_grid() {
        // 128 variants: the ten WDS glyphs plus 118 Material
        // outlines. No variant may fall back to a font glyph.
        assert_eq!(ALL_ICONS.len(), 128);
        assert_eq!(crate::icons_data::MATERIAL_PATHS.len(), 118);
        let mut material_filled_differs = 0;
        for icon in ALL_ICONS {
            for selected in [false, true] {
                let paths = icon.paths(selected);
                assert!(!paths.is_empty(), "{icon:?} selected={selected} has paths");
                for path in &paths {
                    assert!(!path.data.is_empty(), "{icon:?} path data");
                    let segs = parse_path(path.data)
                        .unwrap_or_else(|| panic!("{icon:?} path parses: {}", path.data));
                    assert!(matches!(segs.first(), Some(Seg::Move(..))), "{icon:?} starts");
                    // Fill tessellation closes contours
                    // implicitly; the Meta AI outline relies
                    // on that and carries no explicit close.
                    assert!(segs.len() > 2, "{icon:?} draws segments");
                    let check = |coord: f32| {
                        assert!(
                            (-0.51..=VIEW_BOX + 0.51).contains(&coord),
                            "{icon:?} coord {coord} inside the grid"
                        );
                    };
                    for seg in &segs {
                        match *seg {
                            Seg::Move(x, y) | Seg::Line(x, y) => {
                                check(x);
                                check(y);
                            }
                            Seg::Quad(a, b, x, y) => {
                                check(a);
                                check(b);
                                check(x);
                                check(y);
                            }
                            Seg::Cubic(a, b, c, d, x, y) => {
                                check(a);
                                check(b);
                                check(c);
                                check(d);
                                check(x);
                                check(y);
                            }
                            Seg::Arc { x, y, .. } => {
                                check(x);
                                check(y);
                            }
                            Seg::Close => {}
                        }
                    }
                }
            }
            if !icon.is_wds() && icon.paths(false) != icon.paths(true) {
                material_filled_differs += 1;
            }
        }
        // FILL 1 redraws most outlines; the rest are identical
        // by upstream design (a check mark has no outline
        // form). Pin the count so a stale generated table
        // fails here instead of silently flattening states.
        assert_eq!(material_filled_differs, 78);
    }

    #[test]
    fn wds_paths_keep_their_file_fill_rules_and_stroke() {
        // Channels resting ships three paths, two even-odd;
        // calendar search is the one stroked WDS outline.
        let channels = Icon::Channel.paths(false);
        assert_eq!(channels.len(), 3);
        assert_eq!(channels.iter().filter(|path| path.even_odd).count(), 2);
        let calendar = Icon::CalendarSearch.paths(false);
        assert_eq!(calendar.len(), 1);
        assert!(calendar[0].stroke);
        assert!(!calendar[0].even_odd);
        for icon in WDS_TEN {
            for path in icon.paths(false) {
                if icon != Icon::CalendarSearch {
                    assert!(!path.stroke, "{icon:?} fill only");
                }
            }
        }
    }

    #[test]
    fn path_parser_handles_packed_and_smooth_commands() {
        // Packed numbers, implicit lineto, smooth reflections
        // and packed arc flags, all forms the WDS files use.
        let segs = parse_path("M1 2 3 4h5v-6q1 1 2 2t2 2c1 0 2 0 3 1s2 1 3 2a1 1 0 011 1Z")
            .expect("packed path parses");
        assert_eq!(segs[0], Seg::Move(1.0, 2.0));
        assert_eq!(segs[1], Seg::Line(3.0, 4.0));
        assert!(matches!(segs.last(), Some(Seg::Close)));
        assert!(parse_path("").is_none());
        assert!(parse_path("M1").is_none());
        assert!(parse_path("X1 2").is_none());
    }

    #[test]
    fn filled_differs_only_where_whatsapp_ships_a_filled_file() {
        // Five WDS icons ship a distinct filled file; five ship
        // one file for both states. Pin both sets so a future
        // asset drop updates this table deliberately.
        for icon in
            [Icon::Status, Icon::Channel, Icon::Communities, Icon::ChatPlus, Icon::ChatLines]
        {
            assert_ne!(icon.svg_stem(false), icon.svg_stem(true), "{icon:?}");
            assert_ne!(icon.svg_bytes(false), icon.svg_bytes(true), "{icon:?}");
        }
        for icon in [
            Icon::MetaAi,
            Icon::Verified,
            Icon::CalendarSearch,
            Icon::SwitchAccount,
            Icon::LockPerson,
        ] {
            assert_eq!(icon.svg_stem(false), icon.svg_stem(true), "{icon:?}");
            assert_eq!(icon.svg_bytes(false), icon.svg_bytes(true), "{icon:?}");
        }
    }

    #[test]
    fn snap_size_lands_on_the_grid_and_rests_on_nan() {
        for grid in [SIZE_BADGE, SIZE_ROW, SIZE_MENU, SIZE_LARGE, SIZE_DISPLAY] {
            assert_eq!(snap_size(grid), grid, "grid values snap to themselves");
        }
        assert_eq!(snap_size(0.0), SIZE_BADGE);
        assert_eq!(snap_size(-10.0), SIZE_BADGE);
        assert_eq!(snap_size(14.0), SIZE_BADGE, "ties take the smaller size");
        assert_eq!(snap_size(18.0), SIZE_ROW);
        assert_eq!(snap_size(26.0), SIZE_CONTROL);
        assert_eq!(snap_size(100.0), SIZE_DISPLAY);
        assert_eq!(snap_size(f32::INFINITY), SIZE_DISPLAY);
        assert_eq!(snap_size(f32::NEG_INFINITY), SIZE_BADGE);
        assert_eq!(snap_size(f32::NAN), SIZE_ROW);
        assert_eq!(sane_size(f32::NAN), SIZE_ROW);
        assert_eq!(sane_size(0.0), SIZE_ROW);
        assert_eq!(sane_size(-4.0), SIZE_ROW);
        assert_eq!(sane_size(20.0), 20.0);
    }

    #[test]
    fn surface_inventories_have_no_duplicates() {
        for list in [
            RAIL_ICONS,
            HEADER_ICONS,
            COMPOSER_ICONS,
            MENU_ICONS,
            SETTINGS_ICONS,
            STATUS_ICONS,
            CALLS_ICONS,
        ] {
            assert!(!list.is_empty());
            for (i, icon) in list.iter().enumerate() {
                assert!(!list[..i].contains(icon), "{icon:?} duplicated in a surface inventory");
            }
        }
        // The rail is the native order, Meta AI included, and
        // carries no switch-account or gallery entry.
        assert_eq!(RAIL_ICONS[0], Icon::ChatLines);
        assert!(RAIL_ICONS.contains(&Icon::MetaAi));
        assert!(!RAIL_ICONS.contains(&Icon::SwitchAccount));
    }

    #[test]
    fn material_names_and_optical_stay_in_range() {
        for icon in [Icon::Settings, Icon::Attach, Icon::Send, Icon::MoreVert] {
            match icon.source() {
                IconSource::MaterialGlyph { material_name } => {
                    assert!(!material_name.is_empty());
                    assert!(material_name.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
                }
                IconSource::WdsSvg { .. } => panic!("{icon:?} should be Material"),
            }
            let optical = icon.optical();
            assert!((1.0..=1.10).contains(&optical), "{icon:?} optical {optical}");
        }
        assert_eq!(material_family(false), MATERIAL_FAMILY);
        assert_eq!(material_family(true), MATERIAL_FAMILY_FILLED);
        assert_ne!(MATERIAL_FAMILY, MATERIAL_FAMILY_FILLED);
    }
}

//! Platform state for the GPUI rewrite: window sizing, drawer
//! placement, keyboard shortcuts, tray, notifications, deep
//! links, autostart, updates, crash and bug reports, and the
//! connect (QR and passkey) flow.
//!
//! The module is pure state plus a thin facade. Every decision
//! that can be made without an operating system lives here as
//! a plain value or a state transition, ported from the egui
//! shell's settled rules (`state/layout.rs`, `shortcuts.rs`,
//! `tray/mod.rs`, `notify.rs`, `deep_link.rs`, `autostart.rs`,
//! `update.rs`, `bug_center.rs`, `live/mod.rs`), so the GPUI
//! shell and the egui shell cannot drift on behaviour while
//! both exist. The shell entity owns one [`Platform`], feeds
//! it events (resize, close request, tray pick, backend
//! outcome), and renders from it; side effects stay with the
//! caller, which acts on the decisions returned here.
//!
//! GPUI touchpoints are only the ones the official GPUI-CE
//! documentation (docs.rs/gpui-ce) describes:
//!
//! * windows: [`WindowOptions`] with `window_bounds` and
//!   `window_min_size`, [`WindowBounds::Windowed`] over
//!   [`Bounds::new`], opened through `App::open_window`;
//! * commands: unit actions declared with `actions!`, bound
//!   with [`KeyBinding::new`] (keystroke, action, optional key
//!   context predicate) and registered through
//!   `App::bind_keys`; the shell element carries the matching
//!   `key_context` and `on_action` handlers, and app-wide
//!   commands may instead register through `App::on_action`;
//! * notifications: the planner below builds one popup per
//!   chat and [`fire_os_notification`] posts it through
//!   notify-rust, the egui shell's own poster, because the
//!   GPUI system-notification value carries no sound or icon
//!   and the sound switch must stay real;
//! * file picking and drag and drop: `App::prompt_for_paths`
//!   with [`PathPromptOptions`] opens the platform picker
//!   (the xdg-desktop-portal file chooser on Linux, read in
//!   gpui_ce_linux 0.1.0), and an element `on_drop` handler
//!   receives [`ExternalPaths`] from the Wayland and X11
//!   backends. [`prompt_attach_files`] and [`dropped_files`]
//!   turn both into the staged-file selection the composer
//!   attach flow consumes. The prompt options carry no
//!   extension filter, so kind filtering happens after the
//!   pick, with refused files named instead of dropped
//!   silently.
//!
//! GPUI-CE has no system tray API in its documented surface,
//! so the tray is modelled here as state plus a menu model,
//! and the desktop backend (`desktop.rs`, ksni
//! StatusNotifierItem on Linux, the egui tray-icon
//! backends on Windows and macOS, an honest no-host stub
//! elsewhere) renders it and reports picks back as
//! [`TrayAction`] values. The same split holds for autostart
//! registration (real on Linux, macOS and Windows, an
//! honest unsupported error elsewhere), deep-link scheme
//! registration, the update download, and the passkey
//! ceremony: this module decides, a backend performs. The
//! window half is GPUI's own surface, read in the
//! gpui-ce 0.2.2 source: `Window::activate_window` raises
//! and focuses, and there is no window hide, show or
//! visibility method at all, which is why close-to-tray
//! residence is off in the shell (see
//! `desktop::WINDOW_HIDE_SUPPORTED`) while the tray state
//! machine below stands as the model for the day gpui-ce
//! grows one.
//!
//! Time is injected as plain numbers (milliseconds or unix
//! seconds, named per type), never read from a clock, so
//! every transition is deterministic under test.

use std::path::{Path, PathBuf};

use gpui::{
    actions, point, px, size, App, Bounds, ExternalPaths, KeyBinding, PathPromptOptions,
    WindowBounds, WindowOptions,
};

// ---------------------------------------------------------------------------
// Window sizing and layout mode
// ---------------------------------------------------------------------------

/// Navigation rail width, in points: the native client's
/// measured width (80 screenshot px at 125 percent scaling).
pub const RAIL_WIDTH: f32 = 64.0;
/// The list panel's desktop width floor, in points: the
/// native panel spans 550 screenshot px at 125 percent
/// scaling, which is 440 points. Fixed, never draggable.
pub const LIST_PANEL_WIDTH: f32 = 440.0;
/// Past the floor the list panel grows at this share of the
/// window width, matching the reference client's rule.
pub const LIST_PANEL_SHARE: f32 = 0.30;
/// The list panel's narrow floor in the yielding band.
pub const LIST_PANEL_MIN_WIDTH: f32 = 300.0;
/// The conversation column's desktop minimum width; also the
/// drawer overlay threshold (see [`drawer_layout`]).
pub const CHAT_MIN_WIDTH: f32 = 550.0;
/// The conversation column's narrow floor, kept while the
/// list panel yields.
pub const CHAT_FLOOR_WIDTH: f32 = 440.0;
/// Below this width (rail plus both narrow floors, 804) the
/// shell goes single-pane instead of crushing both panes.
pub const SINGLE_PANE_BREAKPOINT: f32 = RAIL_WIDTH + LIST_PANEL_MIN_WIDTH + CHAT_FLOOR_WIDTH;
/// The phone-shape gate: height must clear width by this
/// factor before a single-pane window counts as a true 9:16
/// phone (16/9 is 1.7778; the 1.75 cutoff leaves rounding
/// room, while 480x800 at 1.6667 stays wide and keeps the
/// rail instead of taking the bottom bar).
pub const PORTRAIT_MIN_ASPECT: f32 = 1.75;
/// The info drawer's full width, in points.
pub const DRAWER_WIDTH: f32 = 408.0;
/// The drawer's share cap of the zone beside the chat list.
pub const DRAWER_ZONE_SHARE: f32 = 0.55;

/// Default window size on first launch, in points.
pub const DEFAULT_WINDOW_WIDTH: f32 = 1440.0;
/// Default window height on first launch, in points.
pub const DEFAULT_WINDOW_HEIGHT: f32 = 900.0;
/// Smallest size the user can resize the window to.
pub const MIN_WINDOW_WIDTH: f32 = 320.0;
/// Smallest height the user can resize the window to.
pub const MIN_WINDOW_HEIGHT: f32 = 480.0;

/// How the shell arranges its panes at a given window size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayoutMode {
    /// Rail, list panel, and conversation side by side.
    #[default]
    TwoPane,
    /// List and conversation take turns full-width, rail kept.
    SinglePane,
    /// True 9:16 phone shape: no rail, bottom navigation
    /// bar, full-screen pages. Single-pane behaviour applies
    /// on top of this mode.
    Portrait,
}

impl LayoutMode {
    /// Whether list and conversation take turns (true for
    /// both small modes).
    #[must_use]
    pub const fn is_single_pane(self) -> bool {
        !matches!(self, Self::TwoPane)
    }

    /// Whether the bottom navigation bar replaces the rail.
    /// Only the true 9:16 portrait mode takes it.
    #[must_use]
    pub const fn shows_bottom_bar(self) -> bool {
        matches!(self, Self::Portrait)
    }

    /// Whether the navigation rail is on screen.
    #[must_use]
    pub const fn shows_rail(self) -> bool {
        !matches!(self, Self::Portrait)
    }

    /// The small modes step the whole UI down, type included;
    /// layout budget math divides the factor back out so the
    /// breakpoints never move.
    #[must_use]
    pub const fn density_factor(self) -> f32 {
        match self {
            Self::TwoPane => 1.0,
            Self::SinglePane => 0.97,
            Self::Portrait => 0.94,
        }
    }
}

/// The layout mode for a window of `width` by `height`
/// points. Non-finite or non-positive sizes fall back to the
/// desktop arrangement rather than a phone shape no real
/// window has.
#[must_use]
pub fn layout_mode_for_size(width: f32, height: f32) -> LayoutMode {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return LayoutMode::TwoPane;
    }
    if width >= SINGLE_PANE_BREAKPOINT {
        LayoutMode::TwoPane
    } else if height >= width * PORTRAIT_MIN_ASPECT {
        LayoutMode::Portrait
    } else {
        LayoutMode::SinglePane
    }
}

/// The list panel's width at a window width: its desktop
/// floor or its share of the window, whichever is wider,
/// yielding toward its narrow floor when the window cannot
/// hold the floor plus the conversation's narrow floor. A
/// pure function of the window width; no stored split
/// position exists.
#[must_use]
pub fn list_panel_width(window_width: f32) -> f32 {
    if !window_width.is_finite() || window_width <= 0.0 {
        return LIST_PANEL_WIDTH;
    }
    let grown = (window_width * LIST_PANEL_SHARE).max(LIST_PANEL_WIDTH);
    let yield_cap = window_width - RAIL_WIDTH - CHAT_FLOOR_WIDTH;
    grown.min(yield_cap).max(LIST_PANEL_MIN_WIDTH)
}

/// The conversation zone's width: what remains beside the
/// rail and the list panel in two-pane mode, the full width
/// in portrait, and the width beside the rail in plain
/// single-pane. Never negative.
#[must_use]
pub fn conversation_zone_width(window_width: f32, mode: LayoutMode) -> f32 {
    let width = match mode {
        LayoutMode::TwoPane => window_width - RAIL_WIDTH - list_panel_width(window_width),
        LayoutMode::SinglePane => window_width - RAIL_WIDTH,
        LayoutMode::Portrait => window_width,
    };
    if width.is_finite() {
        width.max(0.0)
    } else {
        0.0
    }
}

/// A window size in points, sanitized at construction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowSize {
    pub width: f32,
    pub height: f32,
}

impl Default for WindowSize {
    fn default() -> Self {
        Self { width: DEFAULT_WINDOW_WIDTH, height: DEFAULT_WINDOW_HEIGHT }
    }
}

impl WindowSize {
    /// A size clamped to the window minimums; non-finite
    /// components fall back to the defaults, so a corrupt
    /// stored size can never open an unusable window.
    #[must_use]
    pub fn sanitized(width: f32, height: f32) -> Self {
        let fallback = Self::default();
        Self {
            width: if width.is_finite() { width.max(MIN_WINDOW_WIDTH) } else { fallback.width },
            height: if height.is_finite() {
                height.max(MIN_WINDOW_HEIGHT)
            } else {
                fallback.height
            },
        }
    }

    /// The layout mode this size arranges into.
    #[must_use]
    pub fn layout_mode(self) -> LayoutMode {
        layout_mode_for_size(self.width, self.height)
    }
}

/// A remembered window placement: origin, size, and whether
/// the window was maximized. The size is the restore size
/// when maximized, matching `WindowBounds` semantics.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowPlacement {
    pub x: f32,
    pub y: f32,
    pub size: WindowSize,
    pub maximized: bool,
}

impl Default for WindowPlacement {
    fn default() -> Self {
        Self { x: 0.0, y: 0.0, size: WindowSize::default(), maximized: false }
    }
}

impl WindowPlacement {
    /// A placement with a sanitized size and finite origin;
    /// a non-finite origin falls back to the screen corner,
    /// where the platform repositions it anyway.
    #[must_use]
    pub fn sanitized(x: f32, y: f32, width: f32, height: f32, maximized: bool) -> Self {
        Self {
            x: if x.is_finite() { x } else { 0.0 },
            y: if y.is_finite() { y } else { 0.0 },
            size: WindowSize::sanitized(width, height),
            maximized,
        }
    }

    fn bounds(self) -> Bounds<gpui::Pixels> {
        Bounds::new(point(px(self.x), px(self.y)), size(px(self.size.width), px(self.size.height)))
    }
}

/// The main window's GPUI options for a remembered
/// placement: the placement as windowed or maximized bounds
/// (the size is the restore size when maximized) plus the
/// resize minimums. Everything else stays at the platform
/// defaults (focused, shown, resizable, titlebar present).
#[must_use]
pub fn main_window_options(placement: WindowPlacement) -> WindowOptions {
    let bounds = placement.bounds();
    WindowOptions {
        window_bounds: Some(if placement.maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        }),
        window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))),
        ..WindowOptions::default()
    }
}

// ---------------------------------------------------------------------------
// Drawer (info dock) placement
// ---------------------------------------------------------------------------

/// Where the info drawer sits for one frame, and the width
/// it takes. The drawer is a push column at desktop widths:
/// the conversation shrinks to fit beside it. Only when the
/// zone beside the chat list cannot hold even the
/// conversation at its minimum does it overlay the
/// conversation at the zone's right edge, with the chat
/// list staying fully visible. In single-pane modes the
/// drawer is the only screen, at the zone's full width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DrawerPlacement {
    /// The drawer is closed; it takes no width.
    Closed,
    /// A real third column the conversation shrinks around.
    Push { width: f32 },
    /// Docked over the conversation's right edge; the
    /// conversation keeps its full width underneath.
    Overlay { width: f32 },
    /// The only thing on screen (single-pane modes).
    FullScreen { width: f32 },
}

impl DrawerPlacement {
    /// The width the drawer takes, zero when closed.
    #[must_use]
    pub const fn width(self) -> f32 {
        match self {
            Self::Closed => 0.0,
            Self::Push { width } | Self::Overlay { width } | Self::FullScreen { width } => width,
        }
    }

    /// Whether the conversation column shrinks for the
    /// drawer (push) or keeps its width underneath it.
    #[must_use]
    pub const fn pushes_conversation(self) -> bool {
        matches!(self, Self::Push { .. })
    }
}

/// Whether the drawer overlays instead of taking layout
/// space: only a zone under the conversation minimum
/// overlays. At the minimum itself the drawer is a column,
/// even though its share then leaves the conversation under
/// that minimum.
#[must_use]
pub fn drawer_overlays(zone_width: f32) -> bool {
    zone_width.is_finite() && zone_width < CHAT_MIN_WIDTH
}

/// The drawer placement for a conversation zone of
/// `zone_width` points. In the two-pane band the width is
/// capped at the drawer's full width and at just over half
/// the zone; single-pane modes give it the whole zone.
#[must_use]
pub fn drawer_layout(zone_width: f32, mode: LayoutMode, open: bool) -> DrawerPlacement {
    if !open || !zone_width.is_finite() || zone_width <= 0.0 {
        return DrawerPlacement::Closed;
    }
    if mode.is_single_pane() {
        return DrawerPlacement::FullScreen { width: zone_width };
    }
    let width = (zone_width * DRAWER_ZONE_SHARE).min(DRAWER_WIDTH);
    if drawer_overlays(zone_width) {
        DrawerPlacement::Overlay { width }
    } else {
        DrawerPlacement::Push { width }
    }
}

/// The conversation column's width once the drawer is
/// placed: shrunk by a push drawer, untouched under an
/// overlay, and gone under a full-screen drawer.
#[must_use]
pub fn conversation_width(zone_width: f32, placement: DrawerPlacement) -> f32 {
    let width = match placement {
        DrawerPlacement::Closed | DrawerPlacement::Overlay { .. } => zone_width,
        DrawerPlacement::Push { width } => zone_width - width,
        DrawerPlacement::FullScreen { .. } => 0.0,
    };
    if width.is_finite() {
        width.max(0.0)
    } else {
        0.0
    }
}

// ---------------------------------------------------------------------------
// Keyboard shortcuts
// ---------------------------------------------------------------------------

// One unit action per shortcut, in the `whatnext` namespace,
// so keymap names read `whatnext::NewChat` and cannot collide
// with another crate's actions. The shell handles them with
// `on_action` on the element carrying the matching key
// context; menus and buttons dispatch the same actions.
actions!(
    whatnext,
    [
        NewChat,
        NewGroup,
        NextChat,
        PrevChat,
        CloseChat,
        ToggleArchive,
        TogglePin,
        ToggleMute,
        MarkUnread,
        BlockChat,
        FocusSearch,
        SearchChat,
        OpenSettings,
        ProfileAbout,
        ChatInfo,
        AttachOptions,
        EmojiPanel,
        StickerPanel,
        VoiceSpeedUp,
        VoiceSpeedDown,
        SendPtt,
        EditLastMessage,
        CallCamera,
        CallMute,
        CallHand,
        CallEnd,
    ]
);

/// Key context the shell root declares; main shortcuts bind
/// under it, so they answer anywhere inside the shell.
pub const CONTEXT_WORKSPACE: &str = "Workspace";
/// Key context the call surface declares; call shortcuts
/// bind under it and stay inert outside a call.
pub const CONTEXT_CALL: &str = "Call";

/// What a shortcut does when its chord lands. Mirrors the
/// egui shell's action set one for one: a native chord is
/// bound only where the action behind it exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShortcutAction {
    NewChat,
    NewGroup,
    NextChat,
    PrevChat,
    CloseChat,
    ToggleArchive,
    TogglePin,
    ToggleMute,
    MarkUnread,
    BlockChat,
    FocusSearch,
    SearchChat,
    OpenSettings,
    ProfileAbout,
    ChatInfo,
    AttachOptions,
    EmojiPanel,
    StickerPanel,
    VoiceSpeedUp,
    VoiceSpeedDown,
    SendPtt,
    EditLastMessage,
    CallCamera,
    CallMute,
    CallHand,
    CallEnd,
}

impl ShortcutAction {
    /// Whether the chord switches screens. While the connect
    /// gate holds, these are suppressed so no chord becomes a
    /// back door out of the link flow (see
    /// [`ShortcutGate::decision`]).
    #[must_use]
    pub const fn switches_screen(self) -> bool {
        matches!(self, Self::FocusSearch | Self::OpenSettings | Self::NewGroup)
    }
}

/// Which shortcuts-dialog section a row belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutSection {
    Main,
    Calls,
}

/// One shortcut: its dialog row id, label key, display chord,
/// GPUI keystroke, action, section, and key context. The
/// registry is the single source of truth for both the
/// bindings ([`key_bindings`]) and the shortcuts dialog, so
/// what the dialog lists is exactly what the app answers.
///
/// Keystrokes use GPUI's `secondary` modifier (Command on
/// macOS, Control elsewhere) wherever the reference chord
/// says Ctrl, which is the platform convention the egui
/// shell's command modifier already followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    pub id: &'static str,
    pub label_key: &'static str,
    /// The chord as the dialog prints it, one key cap per
    /// `+`-separated part.
    pub chord: &'static str,
    /// The chord as GPUI parses it for `KeyBinding::new`.
    pub keystroke: &'static str,
    pub action: ShortcutAction,
    pub section: ShortcutSection,
    /// The key context predicate the binding requires.
    pub context: &'static str,
}

const fn main_shortcut(
    id: &'static str,
    label_key: &'static str,
    chord: &'static str,
    keystroke: &'static str,
    action: ShortcutAction,
) -> Shortcut {
    Shortcut {
        id,
        label_key,
        chord,
        keystroke,
        action,
        section: ShortcutSection::Main,
        context: CONTEXT_WORKSPACE,
    }
}

const fn call_shortcut(
    id: &'static str,
    label_key: &'static str,
    chord: &'static str,
    keystroke: &'static str,
    action: ShortcutAction,
) -> Shortcut {
    Shortcut {
        id,
        label_key,
        chord,
        keystroke,
        action,
        section: ShortcutSection::Calls,
        context: CONTEXT_CALL,
    }
}

/// The shortcut registry, in the reference dialog's
/// row-major order: each native row's left entry, then its
/// right entry, bound rows only. Native chords with no
/// backed action here stay absent rather than bound to
/// nothing.
pub const SHORTCUTS: &[Shortcut] = &[
    main_shortcut(
        "shortcut_mark_unread",
        "shortcuts.mark_unread",
        "Ctrl+Alt+Shift+U",
        "secondary-alt-shift-u",
        ShortcutAction::MarkUnread,
    ),
    main_shortcut(
        "shortcut_mute",
        "shortcuts.mute",
        "Ctrl+Alt+Shift+M",
        "secondary-alt-shift-m",
        ShortcutAction::ToggleMute,
    ),
    main_shortcut(
        "shortcut_archive",
        "shortcuts.archive",
        "Ctrl+Alt+Shift+E",
        "secondary-alt-shift-e",
        ShortcutAction::ToggleArchive,
    ),
    main_shortcut(
        "shortcut_pin",
        "shortcuts.pin",
        "Ctrl+Alt+Shift+P",
        "secondary-alt-shift-p",
        ShortcutAction::TogglePin,
    ),
    main_shortcut(
        "shortcut_search",
        "shortcuts.search",
        "Ctrl+Alt+/",
        "secondary-alt-/",
        ShortcutAction::FocusSearch,
    ),
    main_shortcut(
        "shortcut_search_chat",
        "shortcuts.search_chat",
        "Ctrl+Shift+F",
        "secondary-shift-f",
        ShortcutAction::SearchChat,
    ),
    main_shortcut(
        "shortcut_new_chat",
        "shortcuts.new_chat",
        "Ctrl+Alt+N",
        "secondary-alt-n",
        ShortcutAction::NewChat,
    ),
    main_shortcut(
        "shortcut_next_chat",
        "shortcuts.next_chat",
        "Ctrl+Alt+Shift+]",
        "secondary-alt-shift-]",
        ShortcutAction::NextChat,
    ),
    main_shortcut(
        "shortcut_prev_chat",
        "shortcuts.prev_chat",
        "Ctrl+Alt+Shift+[",
        "secondary-alt-shift-[",
        ShortcutAction::PrevChat,
    ),
    main_shortcut(
        "shortcut_close_chat",
        "shortcuts.close_chat",
        "Escape",
        "escape",
        ShortcutAction::CloseChat,
    ),
    main_shortcut(
        "shortcut_new_group",
        "shortcuts.new_group",
        "Ctrl+Alt+Shift+N",
        "secondary-alt-shift-n",
        ShortcutAction::NewGroup,
    ),
    main_shortcut(
        "shortcut_profile_about",
        "shortcuts.profile_about",
        "Ctrl+Alt+P",
        "secondary-alt-p",
        ShortcutAction::ProfileAbout,
    ),
    main_shortcut(
        "shortcut_voice_speed_up",
        "shortcuts.voice_speed_up",
        "Shift+.",
        "shift-.",
        ShortcutAction::VoiceSpeedUp,
    ),
    main_shortcut(
        "shortcut_voice_speed_down",
        "shortcuts.voice_speed_down",
        "Shift+,",
        "shift-,",
        ShortcutAction::VoiceSpeedDown,
    ),
    main_shortcut(
        "shortcut_open_settings",
        "shortcuts.open_settings",
        "Ctrl+Alt+,",
        "secondary-alt-,",
        ShortcutAction::OpenSettings,
    ),
    main_shortcut(
        "shortcut_emoji_panel",
        "shortcuts.emoji_panel",
        "Ctrl+Alt+E",
        "secondary-alt-e",
        ShortcutAction::EmojiPanel,
    ),
    main_shortcut(
        "shortcut_sticker_panel",
        "shortcuts.sticker_panel",
        "Ctrl+Alt+S",
        "secondary-alt-s",
        ShortcutAction::StickerPanel,
    ),
    main_shortcut(
        "shortcut_chat_info",
        "shortcuts.chat_info",
        "Alt+I",
        "alt-i",
        ShortcutAction::ChatInfo,
    ),
    main_shortcut(
        "shortcut_block",
        "shortcuts.block",
        "Ctrl+Shift+B",
        "secondary-shift-b",
        ShortcutAction::BlockChat,
    ),
    main_shortcut(
        "shortcut_attach_options",
        "shortcuts.attach_options",
        "Alt+A",
        "alt-a",
        ShortcutAction::AttachOptions,
    ),
    main_shortcut(
        "shortcut_send_ptt",
        "shortcuts.send_ptt",
        "Ctrl+Enter",
        "secondary-enter",
        ShortcutAction::SendPtt,
    ),
    main_shortcut(
        "shortcut_edit_last",
        "shortcuts.edit_last",
        "Ctrl+ArrowUp",
        "secondary-up",
        ShortcutAction::EditLastMessage,
    ),
    call_shortcut(
        "shortcut_call_camera",
        "shortcuts.call_camera",
        "Ctrl+Alt+V",
        "secondary-alt-v",
        ShortcutAction::CallCamera,
    ),
    call_shortcut(
        "shortcut_call_mute",
        "shortcuts.call_mute",
        "Ctrl+Alt+M",
        "secondary-alt-m",
        ShortcutAction::CallMute,
    ),
    call_shortcut(
        "shortcut_call_hand",
        "shortcuts.call_hand",
        "Ctrl+Alt+H",
        "secondary-alt-h",
        ShortcutAction::CallHand,
    ),
    call_shortcut(
        "shortcut_call_end",
        "shortcuts.call_end",
        "Ctrl+Alt+W",
        "secondary-alt-w",
        ShortcutAction::CallEnd,
    ),
];

/// The registry row for an action, for dialog and tooltip
/// lookups. Display text for a live binding still comes from
/// GPUI (`Window::keystroke_text_for`), which formats for
/// the platform; this is the static fallback.
#[must_use]
pub fn shortcut_for(action: ShortcutAction) -> Option<&'static Shortcut> {
    SHORTCUTS.iter().find(|s| s.action == action)
}

/// Every GPUI key binding for the registry, in registry
/// order. Kept beside [`SHORTCUTS`] by hand because each
/// binding carries its own action type; the registry test
/// pins the table's internal consistency, and a new shortcut
/// lands in both places in the same change.
#[must_use]
pub fn key_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("secondary-alt-shift-u", MarkUnread, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-alt-shift-m", ToggleMute, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-alt-shift-e", ToggleArchive, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-alt-shift-p", TogglePin, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-alt-/", FocusSearch, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-shift-f", SearchChat, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-alt-n", NewChat, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-alt-shift-]", NextChat, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-alt-shift-[", PrevChat, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("escape", CloseChat, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-alt-shift-n", NewGroup, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-alt-p", ProfileAbout, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("shift-.", VoiceSpeedUp, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("shift-,", VoiceSpeedDown, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-alt-,", OpenSettings, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-alt-e", EmojiPanel, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-alt-s", StickerPanel, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("alt-i", ChatInfo, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-shift-b", BlockChat, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("alt-a", AttachOptions, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-enter", SendPtt, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-up", EditLastMessage, Some(CONTEXT_WORKSPACE)),
        KeyBinding::new("secondary-alt-v", CallCamera, Some(CONTEXT_CALL)),
        KeyBinding::new("secondary-alt-m", CallMute, Some(CONTEXT_CALL)),
        KeyBinding::new("secondary-alt-h", CallHand, Some(CONTEXT_CALL)),
        KeyBinding::new("secondary-alt-w", CallEnd, Some(CONTEXT_CALL)),
    ]
}

/// Registers every shortcut binding with the app. Call once
/// at startup, before opening the main window.
pub fn bind_shortcuts(cx: &mut App) {
    cx.bind_keys(key_bindings());
}

/// The surfaces that stand between a chord and its action.
/// The shell fills this in per dispatch; the decision rule
/// itself is pure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShortcutGate {
    /// A modal that answers its own keys is open (code
    /// prompt, confirmation): every chord stands down.
    pub modal_open: bool,
    /// The app lock screen is up: no chord answers.
    pub locked: bool,
    /// The shortcuts dialog itself is open: only Escape
    /// answers, and it closes the dialog.
    pub shortcuts_dialog_open: bool,
    /// The connect gate holds: the link flow is on screen
    /// and no session is linked, so screen-switching chords
    /// must not become a back door into the chats.
    pub connect_gate: bool,
}

/// What the shell does with a dispatched shortcut action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutDecision {
    /// Run the action.
    Run,
    /// Swallow the chord; nothing changes.
    Suppress,
    /// Escape while the shortcuts dialog stands: close the
    /// dialog instead of running CloseChat.
    CloseShortcutsDialog,
}

impl ShortcutGate {
    /// The gate rule, in the egui shell's order: lock and
    /// modal first, then the shortcuts dialog, then the
    /// connect gate's screen-switch suppression. Everything
    /// else runs and keeps its own per-action gates (an open
    /// conversation, an active call) at the handler.
    #[must_use]
    pub const fn decision(self, action: ShortcutAction) -> ShortcutDecision {
        if self.locked || self.modal_open {
            return ShortcutDecision::Suppress;
        }
        if self.shortcuts_dialog_open {
            return if matches!(action, ShortcutAction::CloseChat) {
                ShortcutDecision::CloseShortcutsDialog
            } else {
                ShortcutDecision::Suppress
            };
        }
        if self.connect_gate && action.switches_screen() {
            return ShortcutDecision::Suppress;
        }
        ShortcutDecision::Run
    }
}

// ---------------------------------------------------------------------------
// Tray
// ---------------------------------------------------------------------------

/// How long a requested hide may stay unproven before a
/// later close still finding the window on screen proves
/// the hide never took, in milliseconds.
pub const TRAY_HIDE_VERIFY_GRACE_MS: u64 = 1_000;

/// An action the user picked in the tray: the menu's Open
/// or Quit, or a click on the tray icon itself, which is
/// Open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    Quit,
}

/// One tray menu row, as the backend renders it. Labels are
/// i18n keys; the backend resolves them in the active
/// interface language so the menu cannot drift from the
/// window's language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayMenuItem {
    pub action: TrayAction,
    pub label_key: &'static str,
    pub enabled: bool,
}

/// What the shell does with a window close request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseDecision {
    /// Hide to the tray instead of quitting. A hide is a
    /// request, not a fact: the caller records it with
    /// [`TrayState::record_hide`] and the state verifies it.
    HideToTray,
    /// Close for real and quit.
    Quit,
    /// Nothing to intercept: the window is already hidden,
    /// so the close proceeds as the platform sees fit.
    PassThrough,
}

/// What the shell does with a tray pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEffect {
    /// Raise and focus the window. (With a window hide API
    /// this would unhide first; today the window was never
    /// hidden, so raising is the whole effect.)
    RaiseWindow,
    /// Quit for real; the next close is not intercepted.
    QuitApp,
}

/// Tray residence state, the model for close-to-tray:
/// while the setting is on and the tray is genuinely
/// hosted, closing the window would hide the app to the
/// tray instead of quitting. The shell does not wire that
/// hide today because gpui-ce 0.2.2 has no window hide
/// API, so closes quit and only the tray icon, its menu
/// and the unread title are live. The safety-critical
/// rule is the hide verification: a compositor can silently
/// keep a window it was asked to unmap, so a hide that
/// provably never took latches for the rest of the run and
/// closes are real closes from then on. A close request
/// can therefore never be cancelled forever by a hide that
/// did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayState {
    /// The user's tray-residence setting.
    pub enabled: bool,
    /// Whether a tray host genuinely hosts the icon right
    /// now, as the backend reports it.
    pub hosted: bool,
    /// Whether the window is on screen.
    pub window_visible: bool,
    /// A quit is already requested (tray Quit, app menu).
    pub quit_requested: bool,
    /// A hide provably failed once; latched for the run.
    pub hide_failed: bool,
    /// When the current hide was requested, in milliseconds
    /// on the caller's monotonic clock.
    pub hidden_since_ms: Option<u64>,
    /// Total unread count the tray text carries.
    pub unread: u32,
}

impl Default for TrayState {
    fn default() -> Self {
        Self {
            enabled: false,
            hosted: false,
            window_visible: true,
            quit_requested: false,
            hide_failed: false,
            hidden_since_ms: None,
            unread: 0,
        }
    }
}

impl TrayState {
    /// Whether the tray can take the window right now: the
    /// setting is on, a host genuinely hosts the icon, no
    /// quit is in flight, and no hide has provably failed.
    #[must_use]
    pub const fn live(&self) -> bool {
        self.enabled && self.hosted && !self.quit_requested && !self.hide_failed
    }

    /// Whether the window is currently hidden to the tray.
    #[must_use]
    pub const fn hidden(&self) -> bool {
        self.hidden_since_ms.is_some() && !self.window_visible
    }

    /// The tray text: the app name alone, or with the unread
    /// count in parentheses through the shared badge
    /// formatter, so a five-figure backlog reads the same
    /// here as on the rail badge.
    #[must_use]
    pub fn title(&self) -> String {
        if self.unread > 0 {
            format!("whatNext ({})", format_count(u64::from(self.unread)))
        } else {
            "whatNext".to_owned()
        }
    }

    /// The tray menu: Open and Quit, always both present.
    /// Open stays enabled even while the window is visible;
    /// raising a visible window is harmless and keeps the
    /// menu stable across platforms.
    #[must_use]
    pub const fn menu(&self) -> [TrayMenuItem; 2] {
        [
            TrayMenuItem { action: TrayAction::Open, label_key: "shell.tray_open", enabled: true },
            TrayMenuItem { action: TrayAction::Quit, label_key: "shell.tray_quit", enabled: true },
        ]
    }

    /// Whether a hide requested at `hidden_since_ms` has
    /// provably failed by `now_ms`: the window is still on
    /// screen past the verify grace.
    #[must_use]
    pub fn hide_proven_failed(&self, now_ms: u64) -> bool {
        match self.hidden_since_ms {
            Some(since) => {
                self.window_visible && now_ms.saturating_sub(since) >= TRAY_HIDE_VERIFY_GRACE_MS
            }
            None => false,
        }
    }

    /// Decides a window close request at `now_ms`. A close
    /// that finds a previous hide provably failed latches
    /// the failure and quits for real; a live tray hides; a
    /// hidden window passes through; anything else quits.
    pub fn decide_close(&mut self, now_ms: u64) -> CloseDecision {
        if self.hide_proven_failed(now_ms) {
            self.hide_failed = true;
            self.hidden_since_ms = None;
            return CloseDecision::Quit;
        }
        if !self.window_visible {
            return CloseDecision::PassThrough;
        }
        if self.live() {
            CloseDecision::HideToTray
        } else {
            CloseDecision::Quit
        }
    }

    /// Records that a hide was requested at `now_ms`. The
    /// window is marked hidden optimistically; if the
    /// platform kept it on screen, the shell reports it
    /// visible again and [`Self::decide_close`] proves the
    /// failure after the grace.
    pub fn record_hide(&mut self, now_ms: u64) {
        self.hidden_since_ms = Some(now_ms);
        self.window_visible = false;
    }

    /// Records the window back on screen, clearing any
    /// recorded hide.
    pub fn record_show(&mut self) {
        self.hidden_since_ms = None;
        self.window_visible = true;
    }

    /// Whether a hidden window must come back because its
    /// tray hosting disappeared: a window hidden to a tray
    /// that no longer exists would be unreachable.
    #[must_use]
    pub const fn should_unhide(&self) -> bool {
        self.hidden() && !self.hosted && !self.quit_requested
    }

    /// Applies a tray pick and returns the effect for the
    /// shell to perform.
    pub fn apply(&mut self, action: TrayAction) -> TrayEffect {
        match action {
            TrayAction::Open => {
                self.record_show();
                TrayEffect::RaiseWindow
            }
            TrayAction::Quit => {
                self.quit_requested = true;
                TrayEffect::QuitApp
            }
        }
    }
}

/// The shared badge count formatter: plain under a thousand,
/// then a floored `K+` or `M+` form.
#[must_use]
pub fn format_count(count: u64) -> String {
    if count < 1_000 {
        count.to_string()
    } else if count < 1_000_000 {
        format!("{}K+", count / 1_000)
    } else {
        format!("{}M+", count / 1_000_000)
    }
}

// ---------------------------------------------------------------------------
// Notifications
// ---------------------------------------------------------------------------

/// Longest preview an OS popup carries, in characters. The
/// popup is a glance, not a reading surface: past this the
/// text is cut with an ellipsis instead of handing the
/// desktop an unbounded body.
pub const NOTIFICATION_PREVIEW_MAX_CHARS: usize = 140;
/// Most popups one drain may fire. Per-chat coalescing
/// already keeps the count at one per chat; this cap bounds
/// even many chats landing in the same frame, folding the
/// overflow into a single combined summary.
pub const MAX_POPUPS_PER_DRAIN: usize = 3;

/// The kind of chat a notification request came from, for
/// the messages and groups toggle split.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyChatKind {
    Direct,
    Group,
    Channel,
}

/// The user's notification settings, copied out of app
/// state (Settings > Notifications).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotifySettings {
    pub messages: bool,
    pub groups: bool,
    pub status: bool,
    pub calls: bool,
    pub sound: bool,
    pub preview: bool,
}

impl Default for NotifySettings {
    fn default() -> Self {
        Self {
            messages: true,
            groups: true,
            status: false,
            calls: true,
            sound: true,
            preview: false,
        }
    }
}

/// One pending notification request, queued for a genuinely
/// new incoming message only. History (messages stamped
/// before the current connection came up) never queues at
/// all; see [`is_history`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotifyRequest {
    pub chat_id: u64,
    /// Chat title for the notification heading.
    pub title: String,
    pub kind: NotifyChatKind,
    /// Per-chat silent mode.
    pub muted: bool,
    /// The chat or the sender is blocked.
    pub blocked: bool,
    /// Sender display name for group messages, when known.
    pub sender: Option<String>,
    /// Message body, used only when the preview toggle is on.
    pub body: String,
    /// A locked chat's popup carries no title, sender, or
    /// text at all: its existence behind the lock code is
    /// itself protected content.
    pub locked: bool,
    /// The chat stays archived under the keep-archived rule;
    /// archived chats do not notify, with one exception.
    pub archived: bool,
    /// The message mentions the account holder: the one
    /// exception that still notifies from an archived group.
    pub mentions_me: bool,
}

/// Decides whether a queued request becomes an OS
/// notification. `looking_at_it` is true when the chat is
/// open in a focused window (see [`conversation_on_screen`]),
/// where a desktop popup would be noise.
#[must_use]
pub fn should_notify(settings: NotifySettings, req: &NotifyRequest, looking_at_it: bool) -> bool {
    if looking_at_it || req.muted || req.blocked {
        return false;
    }
    match req.kind {
        NotifyChatKind::Direct => settings.messages,
        NotifyChatKind::Group | NotifyChatKind::Channel => settings.groups,
    }
}

/// Whether the selected conversation is the surface the
/// user is actually looking at: the window holds focus, the
/// screen draws the conversation beside its panel, a
/// conversation is open, and no community home covers it.
/// Focus alone is not looking.
#[must_use]
pub const fn conversation_on_screen(
    focused: bool,
    list_screen: bool,
    conversation_open: bool,
    community_home_covers: bool,
) -> bool {
    focused && list_screen && conversation_open && !community_home_covers
}

/// Whether an incoming call earns an OS popup: the Calls
/// toggle gates it, with the same mute, block, and focus
/// suppression messages get. Archiving does not silence
/// ringing.
#[must_use]
pub const fn should_notify_call(
    settings: NotifySettings,
    muted: bool,
    blocked: bool,
    focused: bool,
) -> bool {
    settings.calls && !muted && !blocked && !focused
}

/// Whether a new status post earns an OS popup: the Status
/// toggle gates it, a muted or blocked author's post never
/// pops up, and the user's own post is not news.
#[must_use]
pub const fn should_notify_status(
    settings: NotifySettings,
    from_me: bool,
    author_muted: bool,
    blocked: bool,
) -> bool {
    settings.status && !from_me && !author_muted && !blocked
}

/// Whether a message counts as history for notification
/// purposes: stamped before the current connection came up
/// (unix seconds), so it arrived as first-sync or offline
/// catch-up rather than live. Nothing is live before the
/// first connect completes, so a missing stamp is history.
#[must_use]
pub fn is_history(message_ts: i64, connected_at: Option<i64>) -> bool {
    match connected_at {
        Some(connected) => message_ts < connected,
        None => true,
    }
}

/// The popup-ready form of a body: whitespace runs collapse
/// to single spaces and the result is capped at
/// [`NOTIFICATION_PREVIEW_MAX_CHARS`]. `None` when nothing
/// printable remains, so callers fall back to their generic
/// body instead of showing a blank popup. Bidi overrides
/// and format controls are dropped so a crafted body cannot
/// reorder the popup text around itself; zero-width joiners
/// stay, emoji sequences need them.
#[must_use]
pub fn preview_text(body: &str) -> Option<String> {
    let cleaned: String = body
        .chars()
        .filter(|c| {
            !matches!(
                c,
                '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' | '\u{feff}'
            ) && (!c.is_control() || c.is_whitespace())
        })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return None;
    }
    if collapsed.chars().count() > NOTIFICATION_PREVIEW_MAX_CHARS {
        let cut: String = collapsed.chars().take(NOTIFICATION_PREVIEW_MAX_CHARS - 1).collect();
        Some(format!("{}\u{2026}", cut.trim_end()))
    } else {
        Some(collapsed)
    }
}

/// One popup ready to post: a stable tag, a title, a body,
/// and whether it sounds. The tag is per chat; a locked
/// chat shares one generic tag so even the tag identifies
/// nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationPopup {
    pub tag: String,
    pub title: String,
    pub body: String,
    pub sound: bool,
    /// The chat a click on the popup opens, when it names
    /// one. Locked and overflow popups open the app only.
    pub chat_id: Option<u64>,
}

fn popup_tag(req: &NotifyRequest) -> String {
    if req.locked {
        "whatnext-locked".to_owned()
    } else {
        format!("whatnext-chat-{}", req.chat_id)
    }
}

/// Composes one popup from a single request, honoring the
/// preview toggle: off means the message text never leaves
/// the app. The localized lines ride in `strings`, injected
/// so this module stays locale-free.
#[must_use]
pub fn compose_popup(
    settings: NotifySettings,
    req: &NotifyRequest,
    strings: NotificationStrings<'_>,
) -> NotificationPopup {
    if req.locked {
        return NotificationPopup {
            tag: popup_tag(req),
            title: "whatNext".to_owned(),
            body: strings.new_message.to_owned(),
            sound: settings.sound,
            chat_id: None,
        };
    }
    let title = req.title.trim();
    let heading = match (&req.sender, req.kind) {
        (Some(sender), NotifyChatKind::Group) if !sender.trim().is_empty() && !title.is_empty() => {
            (strings.group_sender)(sender.trim(), title)
        }
        _ if !title.is_empty() => title.to_owned(),
        // A chat whose title has not resolved yet still gets
        // a named popup, never a blank heading.
        _ => "whatNext".to_owned(),
    };
    let body = if settings.preview {
        preview_text(&req.body).unwrap_or_else(|| strings.new_message.to_owned())
    } else {
        strings.new_message.to_owned()
    };
    NotificationPopup {
        tag: popup_tag(req),
        title: heading,
        body,
        sound: settings.sound,
        chat_id: Some(req.chat_id),
    }
}

/// Localized summary lines the popup planner needs, injected
/// by the shell from its locale table.
#[derive(Debug, Clone, Copy)]
pub struct NotificationStrings<'a> {
    /// The generic body: "New message".
    pub new_message: &'a str,
    /// The group heading: sender, then chat title.
    pub group_sender: fn(&str, &str) -> String,
    /// Count summary for one chat, formatted by the caller
    /// through [`NotificationStrings::count_summary`]'s
    /// inputs; see [`plan_popups`].
    pub count_summary: fn(usize) -> String,
    /// Overflow summary for chats folded past the cap:
    /// messages, then chats.
    pub overflow_summary: fn(usize, usize) -> String,
}

/// Turns a drained request queue into the popups to fire:
/// settings filtering first (a muted, toggled-off, blocked,
/// looked-at, or still-archived chat never contributes, not
/// even to a count), then one popup per chat in
/// first-appearance order, a per-chat count summary when
/// several of its messages landed together, and one
/// combined summary for whatever exceeds
/// [`MAX_POPUPS_PER_DRAIN`]. Count summaries carry no
/// message text, so they are safe with the preview toggle
/// off and on alike.
#[must_use]
pub fn plan_popups(
    settings: NotifySettings,
    requests: &[NotifyRequest],
    looking_at: Option<u64>,
    strings: NotificationStrings<'_>,
) -> Vec<NotificationPopup> {
    let mut groups: Vec<(&NotifyRequest, usize)> = Vec::new();
    for req in requests {
        if req.archived && !req.mentions_me {
            continue;
        }
        if !should_notify(settings, req, looking_at == Some(req.chat_id)) {
            continue;
        }
        match groups.iter_mut().find(|(rep, _)| rep.chat_id == req.chat_id) {
            Some((_, count)) => *count += 1,
            None => groups.push((req, 1)),
        }
    }
    let (head, tail) = if groups.len() > MAX_POPUPS_PER_DRAIN {
        groups.split_at(MAX_POPUPS_PER_DRAIN - 1)
    } else {
        (&groups[..], &groups[..0])
    };
    let mut popups: Vec<NotificationPopup> = head
        .iter()
        .map(|(rep, count)| {
            if *count == 1 {
                compose_popup(settings, rep, strings)
            } else if rep.locked || rep.title.trim().is_empty() {
                NotificationPopup {
                    tag: popup_tag(rep),
                    title: "whatNext".to_owned(),
                    body: (strings.count_summary)(*count),
                    sound: settings.sound,
                    chat_id: if rep.locked { None } else { Some(rep.chat_id) },
                }
            } else {
                NotificationPopup {
                    tag: popup_tag(rep),
                    title: rep.title.trim().to_owned(),
                    body: (strings.count_summary)(*count),
                    sound: settings.sound,
                    chat_id: Some(rep.chat_id),
                }
            }
        })
        .collect();
    if !tail.is_empty() {
        let messages: usize = tail.iter().map(|(_, count)| count).sum();
        popups.push(NotificationPopup {
            tag: "whatnext-overflow".to_owned(),
            title: "whatNext".to_owned(),
            body: (strings.overflow_summary)(messages, tail.len()),
            sound: settings.sound,
            chat_id: None,
        });
    }
    popups
}

/// The pending notification queue. The message path queues
/// requests; the shell drains once per frame into popups.
/// A missing notification daemon or a denied authorization
/// makes posting a silent no-op at the caller, never an
/// error the user sees.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotificationState {
    queue: Vec<NotifyRequest>,
}

impl NotificationState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues one request for the next drain.
    pub fn queue(&mut self, req: NotifyRequest) {
        self.queue.push(req);
    }

    /// Drops queued requests for one chat, for when the
    /// user opens it before the drain runs.
    pub fn clear_chat(&mut self, chat_id: u64) {
        self.queue.retain(|req| req.chat_id != chat_id);
    }

    /// Drops the whole queue, for logout: a queued popup
    /// must never fire for the next account.
    pub fn clear(&mut self) {
        self.queue.clear();
    }

    #[must_use]
    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    /// Drains the queue into the popups to post now.
    pub fn drain(
        &mut self,
        settings: NotifySettings,
        looking_at: Option<u64>,
        strings: NotificationStrings<'_>,
    ) -> Vec<NotificationPopup> {
        let requests = std::mem::take(&mut self.queue);
        plan_popups(settings, &requests, looking_at, strings)
    }
}

/// Plays the outgoing-message sound: a short
/// synthesized two-tone blip on the default output
/// device, on its own thread, the egui shell's chirp
/// verbatim. Best effort: no audio device is a silent
/// no-op, never an error.
pub fn play_outgoing_sound() {
    std::thread::Builder::new()
        .name("whatNext-outgoing-sound".to_owned())
        .spawn(|| {
            use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
            let host = cpal::default_host();
            let Some(device) = host.default_output_device() else { return };
            let Ok(config) = device.default_output_config() else { return };
            let sample_rate = config.sample_rate() as f32;
            let channels = config.channels() as usize;
            let total = (sample_rate * 0.14) as usize;
            let mut frame = 0_usize;
            let stream = device.build_output_stream(
                config.config(),
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    for chunk in data.chunks_mut(channels) {
                        let t = frame as f32 / sample_rate;
                        let freq = if t < 0.07 { 880.0 } else { 1318.5 };
                        let envelope = (1.0 - frame as f32 / total.max(1) as f32).max(0.0);
                        let sample =
                            (2.0 * std::f32::consts::PI * freq * t).sin() * 0.12 * envelope;
                        for slot in chunk.iter_mut() {
                            *slot = sample;
                        }
                        frame += 1;
                    }
                },
                |_| {},
                None,
            );
            if let Ok(stream) = stream {
                if stream.play().is_ok() {
                    std::thread::sleep(std::time::Duration::from_millis(180));
                }
            }
        })
        .ok();
}

/// Hands one popup to the single notification worker: a
/// lazily started thread fed by a bounded channel, the egui
/// shell's poster whole. Best effort: the planner already
/// coalesces and caps what arrives here, the channel bound
/// is the second line of defence, a full channel drops the
/// popup, and every OS-side failure (no daemon, no session
/// bus, a denied authorization) is swallowed by design,
/// never an error the user sees. A worker that died
/// (channel disconnected) is replaced once per call.
pub fn fire_os_notification(summary: String, body: String, sound: bool) {
    fire_os_notification_for_chat(summary, body, sound, None, String::new());
}

/// Registers the receiver notification clicks land on:
/// the chat id a clicked popup names. One shell owns the
/// receiver; registering again replaces the standing
/// sender, so a rebuilt shell never leaves clicks queued
/// for a dead receiver. Clicks only exist where the
/// poster can hear them (Linux, through the freedesktop
/// `default` action); elsewhere the receiver simply never
/// fires, and a click does whatever the platform does
/// with an actionless popup, the egui behaviour.
pub fn register_notification_clicks() -> std::sync::mpsc::Receiver<u64> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let cell = click_sender_cell();
    *cell.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(sender);
    receiver
}

fn click_sender_cell() -> &'static std::sync::Mutex<Option<std::sync::mpsc::Sender<u64>>> {
    static SENDER: std::sync::OnceLock<std::sync::Mutex<Option<std::sync::mpsc::Sender<u64>>>> =
        std::sync::OnceLock::new();
    SENDER.get_or_init(|| std::sync::Mutex::new(None))
}

/// Hands one chat popup to the notification worker with
/// the chat a click opens. Locked and overflow popups
/// carry `None` from the planner and open nothing; the
/// click never identifies a chat the popup itself kept
/// generic. `open_label` is the localized default-action
/// label; most daemons never paint it, but the action
/// carries a real label either way.
pub fn fire_os_notification_for_chat(
    summary: String,
    body: String,
    sound: bool,
    chat_id: Option<u64>,
    open_label: String,
) {
    type Popup = (String, String, bool, Option<u64>, String);
    static SENDER: std::sync::OnceLock<
        std::sync::Mutex<Option<std::sync::mpsc::SyncSender<Popup>>>,
    > = std::sync::OnceLock::new();
    let cell = SENDER.get_or_init(|| std::sync::Mutex::new(None));
    let mut slot = cell.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if slot.is_none() {
        *slot = Some(spawn_notify_worker());
    }
    let sender = slot.as_ref().expect("the slot was just filled").clone();
    match sender.try_send((summary, body, sound, chat_id, open_label)) {
        Ok(()) => {}
        Err(std::sync::mpsc::TrySendError::Disconnected(popup)) => {
            let replacement = spawn_notify_worker();
            let _ = replacement.try_send(popup);
            *slot = Some(replacement);
        }
        Err(std::sync::mpsc::TrySendError::Full(_)) => {}
    }
}

/// Most click waiters standing at once. Each clickable
/// popup blocks one waiter thread until the daemon
/// reports the click or the close; the planner already
/// caps a drain at three popups, and this bound keeps a
/// daemon that never reports closes from stacking
/// threads without limit. Past it, popups post plainly
/// and their clicks open nothing. Linux only, like the
/// clickable form it bounds.
#[cfg(target_os = "linux")]
const MAX_NOTIFICATION_CLICK_WAITERS: usize = 8;

/// Spawns the notification worker thread and returns its
/// channel. If the OS refuses the thread, the receiver drops
/// with the failed closure and sends against the channel
/// fail disconnected, which the caller treats as
/// best-effort loss.
fn spawn_notify_worker() -> std::sync::mpsc::SyncSender<(String, String, bool, Option<u64>, String)>
{
    let (tx, rx) = std::sync::mpsc::sync_channel::<(String, String, bool, Option<u64>, String)>(16);
    std::thread::Builder::new()
        .name("whatNext-notify".to_owned())
        .spawn(move || {
            #[cfg(target_os = "linux")]
            let waiters = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            while let Ok((summary, body, sound, chat_id, open_label)) = rx.recv() {
                let mut n = notify_rust::Notification::new();
                n.appname("whatNext").summary(&summary).body(&body);
                // The popup carries the app mark, not the
                // daemon's generic placeholder: on Linux the
                // themed icon name the desktop integration
                // installs. Windows and macOS take the icon
                // from the app registration and bundle
                // instead, so the freedesktop name is set on
                // Linux only, the egui rule.
                #[cfg(target_os = "linux")]
                n.icon("whatNext");
                if sound {
                    n.sound_name("message-new-instant");
                }
                // A click on the popup itself is the
                // freedesktop `default` action. notify-rust
                // hears actions only on the XDG path:
                // `wait_for_action` does not compile on
                // macOS or Windows, so the clickable form is
                // Linux only and other platforms post the
                // plain popup the egui shell posts.
                #[cfg(target_os = "linux")]
                {
                    let clickable = chat_id.filter(|_| {
                        waiters.load(std::sync::atomic::Ordering::Relaxed)
                            < MAX_NOTIFICATION_CLICK_WAITERS
                    });
                    if let Some(chat_id) = clickable {
                        n.action("default", &open_label);
                        if let Ok(handle) = n.show() {
                            waiters.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            let waiters = waiters.clone();
                            std::thread::Builder::new()
                                .name("whatNext-notify-click".to_owned())
                                .spawn(move || {
                                    handle.wait_for_action(|action| {
                                        if action == "default" {
                                            let cell = click_sender_cell();
                                            let sender = cell
                                                .lock()
                                                .unwrap_or_else(std::sync::PoisonError::into_inner)
                                                .clone();
                                            if let Some(sender) = sender {
                                                let _ = sender.send(chat_id);
                                            }
                                        }
                                    });
                                    waiters.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                                })
                                .ok();
                        }
                        continue;
                    }
                }
                #[cfg(not(target_os = "linux"))]
                let _ = (chat_id, open_label);
                let _ = n.show();
            }
        })
        .ok();
    tx
}

// ---------------------------------------------------------------------------
// Deep links
// ---------------------------------------------------------------------------

/// The registered scheme: `whatNext`. Matching is
/// case-insensitive, as URL schemes are. Registration with
/// the OS is the backend's job (desktop entry on Linux,
/// bundle declaration on macOS, protocol keys on Windows);
/// parsing and holding the action are this module's.
pub const DEEP_LINK_SCHEMES: [&str; 1] = ["whatNext"];

/// The link length cap: 4 KiB is far beyond a JID or an
/// invite code, and bounds what a forwarded link can make
/// the running app read.
pub const MAX_LINK_LEN: usize = 4096;

/// One validated link payload. A link navigates or
/// pre-fills a confirmation dialog; it never sends, joins,
/// or changes a setting by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkAction {
    /// Open the conversation with this JID (a user JID or a
    /// group JID the account already has).
    OpenChat { jid: String },
    /// Open the Join Group dialog with this invite code
    /// pre-filled. Never a join by itself.
    JoinGroup { code: String },
}

/// Captures a positional argv token into `slot` when it
/// carries a registered scheme prefix and the slot is
/// empty. Raw capture only; validation is [`parse_link`]'s
/// job, at the point of use.
pub fn capture_link_arg(slot: &mut Option<String>, token: &str) {
    if slot.is_some() {
        return;
    }
    let lower = token.to_ascii_lowercase();
    if DEEP_LINK_SCHEMES
        .iter()
        .any(|scheme| lower.starts_with(&format!("{}://", scheme.to_ascii_lowercase())))
    {
        *slot = Some(token.to_owned());
    }
}

/// Decodes one level of percent-encoding. A malformed
/// escape, or a decoded byte outside printable ASCII,
/// rejects the segment.
fn percent_decode(segment: &str) -> Option<String> {
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hi = (*bytes.get(i + 1)? as char).to_digit(16)?;
            let lo = (*bytes.get(i + 2)? as char).to_digit(16)?;
            out.push(u8::try_from(hi * 16 + lo).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    if out.iter().any(|b| !b.is_ascii_graphic() && *b != b' ') {
        return None;
    }
    String::from_utf8(out).ok()
}

/// A WhatsApp JID: a user JID is a phone number at
/// `s.whatsapp.net`; a group JID is digits (legacy groups
/// carry one hyphenated segment) at `g.us`. Anything else
/// is not a chat this handler opens.
fn valid_jid(jid: &str) -> bool {
    if let Some(local) = jid.strip_suffix("@s.whatsapp.net") {
        !local.is_empty() && local.len() <= 20 && local.bytes().all(|b| b.is_ascii_digit())
    } else if let Some(local) = jid.strip_suffix("@g.us") {
        let digits =
            |p: &str| !p.is_empty() && p.len() <= 25 && p.bytes().all(|b| b.is_ascii_digit());
        let mut parts = local.split('-');
        let head = parts.next().unwrap_or("");
        digits(head) && parts.all(digits) && local.split('-').count() <= 2
    } else {
        false
    }
}

/// An invite code: a single segment of ASCII alphanumerics.
/// Real codes are 22 characters; the bounds reject
/// truncations and padded junk without pinning the length.
fn valid_invite_code(code: &str) -> Option<String> {
    if (8..=128).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric()) {
        Some(code.to_owned())
    } else {
        None
    }
}

/// The invite code inside a full `https://chat.whatsapp.com/`
/// link, when `raw` is exactly one.
fn https_invite_code(raw: &str) -> Option<String> {
    valid_invite_code(raw.strip_prefix("https://chat.whatsapp.com/")?)
}

/// Parses raw link text into an action, failing closed on
/// anything outside the two payloads: the scheme must be
/// registered, the host an allowlisted payload name
/// (`chat`, `join`), and any query, fragment, credential,
/// port, or control or whitespace character rejects the
/// whole link, so payloads carrying secrets or extra
/// instructions are invalid by construction.
#[must_use]
pub fn parse_link(raw: &str) -> Option<LinkAction> {
    if raw.is_empty() || raw.len() > MAX_LINK_LEN {
        return None;
    }
    if raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    // A bare invite link is a join payload in its own right.
    if let Some(code) = https_invite_code(raw) {
        return Some(LinkAction::JoinGroup { code });
    }
    let (scheme, rest) = raw.split_once("://")?;
    if !DEEP_LINK_SCHEMES.iter().any(|s| s.eq_ignore_ascii_case(scheme)) {
        return None;
    }
    // No query and no fragment: there are no valid keys,
    // and an unknown key must reject rather than be
    // half-supported.
    if rest.contains(['?', '#']) {
        return None;
    }
    let (host, path) = rest.split_once('/')?;
    // The host segment carries no credentials and no port.
    if host.contains(['@', ':']) {
        return None;
    }
    match host.to_ascii_lowercase().as_str() {
        "chat" => {
            if path.contains('/') {
                return None;
            }
            let jid = percent_decode(path)?;
            valid_jid(&jid).then_some(LinkAction::OpenChat { jid })
        }
        "join" => {
            if let Some(code) = https_invite_code(path) {
                return Some(LinkAction::JoinGroup { code });
            }
            if path.contains(['/', '%']) {
                return None;
            }
            valid_invite_code(path).map(|code| LinkAction::JoinGroup { code })
        }
        _ => None,
    }
}

/// A validated link waiting for a session that can act on
/// it. A cold start carries its link here until the live
/// session links; logout discards it unread, so a forwarded
/// link can never act on the next account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PendingLink {
    action: Option<LinkAction>,
}

impl PendingLink {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Validates raw link text and holds it when valid,
    /// replacing any earlier held link (the newest click
    /// wins). Returns whether a link is now held. An
    /// invalid link holds nothing and leaves any earlier
    /// held link untouched: a malformed link must not
    /// become a way to make the app show notices on demand.
    pub fn hold(&mut self, raw: &str) -> bool {
        match parse_link(raw) {
            Some(action) => {
                self.action = Some(action);
                true
            }
            None => false,
        }
    }

    /// Holds an already validated action, replacing any
    /// earlier held link. The shell re-holds through here
    /// when a taken chat link cannot resolve yet because
    /// the roster has not landed: the link waits instead
    /// of reporting a chat missing that may only be late.
    pub fn hold_action(&mut self, action: LinkAction) {
        self.action = Some(action);
    }

    #[must_use]
    pub fn is_held(&self) -> bool {
        self.action.is_some()
    }

    /// Takes the held action when a linked session can act
    /// on it; while unlinked the link stays held.
    pub fn take_when_linked(&mut self, linked: bool) -> Option<LinkAction> {
        if linked {
            self.action.take()
        } else {
            None
        }
    }

    /// Discards the held link unread, on logout.
    pub fn discard(&mut self) {
        self.action = None;
    }
}

// ---------------------------------------------------------------------------
// Autostart
// ---------------------------------------------------------------------------

/// The bundle id; the macOS LaunchAgent carries it as its
/// `Label` and the plist file is named after it.
pub const BUNDLE_ID: &str = "dev.rifan.whatNext";
/// The Windows per-user Run value name. The installer
/// removes a value with this exact name on uninstall; the
/// two must never drift apart.
pub const AUTOSTART_RUN_VALUE_NAME: &str = "whatNext";
/// The Linux XDG autostart entry file name, under
/// `~/.config/autostart/`.
pub const AUTOSTART_DESKTOP_FILE: &str = "whatNext.desktop";

/// Encodes `exec_path` as the single argument of a desktop
/// entry `Exec` command, following the Desktop Entry
/// Specification: a literal `%` is doubled, and a path
/// carrying a reserved character (a space above all) is
/// wrapped in double quotes with the characters that stay
/// special inside quotes backslash-escaped.
fn desktop_entry_exec(exec_path: &Path) -> String {
    const RESERVED: &[char] = &[
        ' ', '\t', '\n', '"', '\'', '\\', '>', '<', '~', '|', '&', ';', '$', '*', '?', '#', '(',
        ')', '`',
    ];
    let escaped = exec_path.display().to_string().replace('%', "%%");
    if !escaped.chars().any(|c| RESERVED.contains(&c)) {
        return escaped;
    }
    let mut out = String::with_capacity(escaped.len() + 2);
    out.push('"');
    for c in escaped.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// The Linux autostart entry text for `exec_path`: the
/// shipped desktop entry shape plus the GNOME autostart
/// flag. Pure, so tests assert on it without a home
/// directory.
#[must_use]
pub fn linux_autostart_entry(exec_path: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=whatNext\n\
         Comment=A fast, native WhatsApp client\n\
         Exec={}\n\
         Icon=whatNext\n\
         Terminal=false\n\
         Categories=Network;InstantMessaging;Chat;\n\
         StartupWMClass=whatNext\n\
         X-GNOME-Autostart-enabled=true\n",
        desktop_entry_exec(exec_path)
    )
}

/// The installed Linux desktop entry for `exec_path`, in
/// the exact shape `packaging/whatNext.desktop` ships plus
/// the running executable: the Icon name and the window
/// class stay `whatNext` so the entry matches the app_id
/// the window reports, `Exec` carries `%u` so a clicked
/// link arrives as one argv element, and the `MimeType`
/// line is the scheme registration itself
/// (`x-scheme-handler/whatNext`). Pure, so tests assert on
/// it without a home directory.
#[must_use]
pub fn linux_desktop_entry(exec_path: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=whatNext\n\
         Comment=A fast, native WhatsApp client\n\
         Exec={} %u\n\
         Icon=whatNext\n\
         MimeType=x-scheme-handler/whatNext;\n\
         Terminal=false\n\
         Categories=Network;InstantMessaging;Chat;\n\
         StartupWMClass=whatNext\n",
        desktop_entry_exec(exec_path)
    )
}

/// The Windows protocol open command for `exec_path`: the
/// quoted path plus the URL placeholder as one quoted
/// argument. The URL arrives as a single argv element; no
/// shell is involved. Pure on every platform so the text
/// is tested where the registry write cannot run.
#[must_use]
pub fn windows_open_command(exec_path: &Path) -> String {
    format!("\"{}\" \"%1\"", exec_path.display())
}

/// The Windows Run value for `exec_path`: the quoted
/// absolute path, no arguments. Quoting is mandatory even
/// though the install path has no spaces today; a portable
/// copy can sit under a path that does.
#[must_use]
pub fn windows_run_value(exec_path: &Path) -> String {
    format!("\"{}\"", exec_path.display())
}

/// The macOS LaunchAgent plist text for `exec_path`, with
/// `RunAtLoad` set and the bundle id as its label.
#[must_use]
pub fn macos_launch_agent_plist(exec_path: &Path) -> String {
    let escaped = exec_path
        .display()
        .to_string()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \t<key>Label</key>\n\
         \t<string>{BUNDLE_ID}</string>\n\
         \t<key>ProgramArguments</key>\n\
         \t<array>\n\
         \t\t<string>{escaped}</string>\n\
         \t</array>\n\
         \t<key>RunAtLoad</key>\n\
         \t<true/>\n\
         </dict>\n\
         </plist>\n"
    )
}

/// What the backend must do to make the OS registration
/// match the stored setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutostartReconcile {
    /// Write the registration for the running executable.
    /// Compare-first at the backend: a steady state costs
    /// one comparison, and a moved binary repairs its entry
    /// because the entry is keyed to the executable path,
    /// never to a version.
    Register,
    /// Remove the registration. Already absent is success,
    /// not an error.
    Unregister,
    /// The OS state already matches, or is not yet known
    /// and the setting is off: nothing to do.
    None,
}

/// Autostart state: the stored setting, the last known OS
/// registration, and the last failure. The startup
/// reconcile is silent (desktop integration must never
/// block the app from starting); a settings toggle is
/// user-initiated, so there the caller surfaces the error
/// and the setting reverts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AutostartState {
    /// The stored setting (Settings > Notifications).
    pub desired: bool,
    /// The OS registration as last read or written; `None`
    /// before the first read.
    pub registered: Option<bool>,
    /// The last reconcile failure, for the settings surface.
    pub last_error: Option<String>,
}

impl AutostartState {
    /// The reconcile step that makes the OS match the
    /// setting. An unknown registration with the setting on
    /// registers (writing repairs whatever stands); with
    /// the setting off it waits for a read rather than
    /// deleting blind.
    #[must_use]
    pub const fn reconcile(&self) -> AutostartReconcile {
        match (self.desired, self.registered) {
            (true, Some(true)) | (false, Some(false)) | (false, None) => AutostartReconcile::None,
            (true, _) => AutostartReconcile::Register,
            (false, Some(true)) => AutostartReconcile::Unregister,
        }
    }

    /// Records a successful reconcile: the OS now matches.
    pub fn record_success(&mut self) {
        self.registered = Some(self.desired);
        self.last_error = None;
    }

    /// Records a failed reconcile. A user-initiated toggle
    /// reverts the setting to the registered state, so the
    /// switch never promises what the OS does not hold; the
    /// silent startup reconcile keeps the setting and
    /// retries next launch.
    pub fn record_failure(&mut self, message: String, user_initiated: bool) {
        if user_initiated {
            if let Some(registered) = self.registered {
                self.desired = registered;
            }
        }
        self.last_error = Some(message);
    }

    /// Applies a settings toggle and returns the reconcile
    /// step to perform.
    pub fn set_desired(&mut self, desired: bool) -> AutostartReconcile {
        self.desired = desired;
        self.reconcile()
    }
}

// ---------------------------------------------------------------------------
// Updates
// ---------------------------------------------------------------------------

/// Seconds between silent update checks: a day.
pub const AUTO_CHECK_INTERVAL_SECS: u64 = 86_400;

/// Why an update step failed, for the dialog's wording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateErrorKind {
    Network,
    /// The release payload could not be understood.
    BadReleaseData,
    /// A release asset URL was not a trusted GitHub HTTPS
    /// address, so the whole release was refused.
    UntrustedAsset,
    /// The downloaded file's hash differs from the
    /// published one; the download is discarded.
    Checksum,
    /// The checksum file was missing, unusable, or did not
    /// list the asset being downloaded.
    BadChecksumFile,
    /// The checksum file's signature did not verify against
    /// the release key, or the release carries no signature:
    /// the update is refused before anything downloads.
    SignatureInvalid,
    /// The release publishes no binary for this platform.
    NoAsset,
    /// The download's size differs from the published size.
    Size,
    /// This copy is owned by the system package manager and
    /// must not replace itself.
    SystemPackage,
    Io,
    /// The worker stopped without reporting a result.
    WorkerStopped,
}

/// One update failure: its kind and its user-readable
/// message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateFailure {
    pub kind: UpdateErrorKind,
    pub message: String,
}

impl UpdateFailure {
    #[must_use]
    pub fn new(kind: UpdateErrorKind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into() }
    }
}

/// What the updater is doing right now, mirrored in
/// Settings > About and on the rail button.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdatePhase {
    /// Nothing checked yet in this session.
    #[default]
    Idle,
    /// A check is running on a worker.
    Checking,
    /// The newest release is the one already running.
    UpToDate,
    /// A newer release exists and can be offered.
    Available,
    /// Downloading and verifying the new binary.
    Downloading,
    /// The download is verified and staged; finishing
    /// launches the staged binary (or installer).
    Ready,
    /// The last step failed.
    Failed(UpdateFailure),
}

/// What a click on the rail update button does, decided
/// from the phase alone so the rule is testable without a
/// UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateClick {
    /// A standing offer or staged restart needs a decision;
    /// only those two ever open the dialog.
    ShowDialog,
    /// Start a background manual check and report by toast.
    /// No modal ever rides a check.
    CheckInBackground,
    /// Work is already running; the click answers with a
    /// busy toast and nothing else changes.
    ReportBusy,
}

/// The rail click rule.
#[must_use]
pub fn update_click(phase: &UpdatePhase) -> UpdateClick {
    match phase {
        UpdatePhase::Idle | UpdatePhase::UpToDate | UpdatePhase::Failed(_) => {
            UpdateClick::CheckInBackground
        }
        UpdatePhase::Checking | UpdatePhase::Downloading => UpdateClick::ReportBusy,
        UpdatePhase::Available | UpdatePhase::Ready => UpdateClick::ShowDialog,
    }
}

/// Download progress as a 0.0..=1.0 fraction, or `None`
/// when the total is unknown (the spinner speaks instead
/// of a bar that would sit at zero). An overrun clamps to
/// full: the counters are advisory UI state, never a
/// verdict.
#[must_use]
pub fn progress_fraction(received: u64, total: u64) -> Option<f32> {
    if total == 0 {
        return None;
    }
    Some(((received as f64 / total as f64).min(1.0)) as f32)
}

/// Whether the silent startup check should fire: only when
/// the user has not opted out, and only when the last
/// completed check is at least a day old. Manual checks
/// never consult this; they are the user's own action.
#[must_use]
pub fn auto_check_due(auto_check: bool, last_check_unix: u64, now_unix: u64) -> bool {
    auto_check && now_unix.saturating_sub(last_check_unix) >= AUTO_CHECK_INTERVAL_SECS
}

/// The update state machine. Transitions that the current
/// phase does not allow are refused (`false`) and change
/// nothing, so a stale worker message can never move the
/// machine backwards.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateState {
    pub phase: UpdatePhase,
    /// The offered or staged version, when one stands.
    pub offered_version: Option<String>,
    /// Download counters for the progress bar.
    pub received_bytes: u64,
    pub total_bytes: u64,
    /// When the last check completed, unix seconds.
    pub last_check_unix: u64,
}

impl UpdateState {
    /// Starts a check from a resting phase. A standing
    /// offer re-checks too (the offer may have moved); a
    /// staged download does not.
    pub fn start_check(&mut self) -> bool {
        match self.phase {
            UpdatePhase::Idle
            | UpdatePhase::UpToDate
            | UpdatePhase::Available
            | UpdatePhase::Failed(_) => {
                self.phase = UpdatePhase::Checking;
                true
            }
            UpdatePhase::Checking | UpdatePhase::Downloading | UpdatePhase::Ready => false,
        }
    }

    /// Completes a check: a newer version stands as an
    /// offer, otherwise the running build is current.
    pub fn check_completed(&mut self, newer_version: Option<String>, now_unix: u64) -> bool {
        if self.phase != UpdatePhase::Checking {
            return false;
        }
        self.last_check_unix = now_unix;
        match newer_version {
            Some(version) => {
                self.offered_version = Some(version);
                self.phase = UpdatePhase::Available;
            }
            None => {
                self.offered_version = None;
                self.phase = UpdatePhase::UpToDate;
            }
        }
        true
    }

    /// Starts downloading the standing offer.
    pub fn start_download(&mut self, total_bytes: u64) -> bool {
        if self.phase != UpdatePhase::Available {
            return false;
        }
        self.received_bytes = 0;
        self.total_bytes = total_bytes;
        self.phase = UpdatePhase::Downloading;
        true
    }

    /// Records download progress; the counters never move
    /// backwards.
    pub fn record_progress(&mut self, received_bytes: u64) {
        if self.phase == UpdatePhase::Downloading {
            self.received_bytes = self.received_bytes.max(received_bytes);
        }
    }

    /// The progress fraction for the bar, when downloading.
    #[must_use]
    pub fn fraction(&self) -> Option<f32> {
        if self.phase == UpdatePhase::Downloading {
            progress_fraction(self.received_bytes, self.total_bytes)
        } else {
            None
        }
    }

    /// The download verified and staged: ready to restart
    /// into it.
    pub fn download_completed(&mut self) -> bool {
        if self.phase != UpdatePhase::Downloading {
            return false;
        }
        self.phase = UpdatePhase::Ready;
        true
    }

    /// A running step failed, or a standing offer was
    /// refused before its download could start (no asset,
    /// no checksums, no signature: the egui preflight
    /// refusals). The offer, when one stood, is kept so the
    /// dialog can still name it; the click rule turns the
    /// next press into the retry.
    pub fn fail(&mut self, failure: UpdateFailure) -> bool {
        match self.phase {
            UpdatePhase::Checking | UpdatePhase::Available | UpdatePhase::Downloading => {
                self.phase = UpdatePhase::Failed(failure);
                true
            }
            _ => false,
        }
    }

    /// Whether a restart into the staged update may launch.
    #[must_use]
    pub fn can_restart(&self) -> bool {
        self.phase == UpdatePhase::Ready
    }
}

// ---------------------------------------------------------------------------
// Crash and bug reports
// ---------------------------------------------------------------------------

/// Entries kept in the bug log: a session record, not an
/// archive. Older entries drop off once the cap is hit, so
/// a failure storm cannot grow the list without bound.
pub const MAX_BUG_ENTRIES: usize = 50;

/// What kind of failure an entry records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BugKind {
    /// A transient error notice the user saw.
    Error,
    /// A crash report from a previous run, read off disk.
    /// There is no crash banner: the bug center is the sole
    /// surface that lists the pending report.
    Crash,
}

/// Where the failure happened, derived from the error
/// message text (see [`error_area`]), the egui `BugArea`:
/// the area is a classification of what the message names,
/// not a recorded call site, so a bare entry derives it
/// the same way in both shells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BugArea {
    Export,
    MessageSend,
    Media,
    Calls,
    Sync,
    Groups,
    App,
}

impl BugArea {
    /// The English catalog label (`bug_center.area_*`),
    /// the context an egui report names in its `Where:`
    /// line in the English locale. The bundle and issue
    /// body are fixed English in both shells, so the
    /// label stands in English here too.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Export => "Export",
            Self::MessageSend => "Sending a message",
            Self::Media => "Media",
            Self::Calls => "Calls",
            Self::Sync => "Sync",
            Self::Groups => "Groups",
            Self::App => "App",
        }
    }

    /// The catalog key for the localized area label, the
    /// egui `area_key` the popup meta line paints.
    #[must_use]
    pub const fn locale_key(self) -> &'static str {
        match self {
            Self::Export => "bug_center.area_export",
            Self::MessageSend => "bug_center.area_send",
            Self::Media => "bug_center.area_media",
            Self::Calls => "bug_center.area_calls",
            Self::Sync => "bug_center.area_sync",
            Self::Groups => "bug_center.area_groups",
            Self::App => "bug_center.area_app",
        }
    }
}

/// The likely cause, derived from the error message text
/// (see [`likely_cause`]), the egui `LikelyCause`: a
/// best-effort label for what the message points at,
/// never a certainty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LikelyCause {
    Storage,
    Network,
    Timeout,
    Permission,
    Missing,
    RateLimited,
    Send,
    Unknown,
}

impl LikelyCause {
    /// The catalog key for the localized cause label, the
    /// egui `cause_key` the popup meta line paints.
    #[must_use]
    pub const fn locale_key(self) -> &'static str {
        match self {
            Self::Storage => "bug_center.cause_storage",
            Self::Network => "bug_center.cause_network",
            Self::Timeout => "bug_center.cause_timeout",
            Self::Permission => "bug_center.cause_permission",
            Self::Missing => "bug_center.cause_missing",
            Self::RateLimited => "bug_center.cause_rate_limited",
            Self::Send => "bug_center.cause_send",
            Self::Unknown => "bug_center.cause_unknown",
        }
    }
}

/// Where an issue stands in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IssueState {
    #[default]
    New,
    Seen,
    Reported,
    Fixed,
}

impl IssueState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Seen => "seen",
            Self::Reported => "reported",
            Self::Fixed => "fixed",
        }
    }

    fn from_str(text: &str) -> Option<Self> {
        match text {
            "new" => Some(Self::New),
            "seen" => Some(Self::Seen),
            "reported" => Some(Self::Reported),
            "fixed" => Some(Self::Fixed),
            _ => None,
        }
    }
}

/// How much an issue matters. A crash is critical; a
/// recurring error bumps a step at its fifth sighting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Severity {
    #[default]
    Low,
    Medium,
    High,
    Critical,
}

impl Severity {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }

    fn from_str(text: &str) -> Option<Self> {
        match text {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            "critical" => Some(Self::Critical),
            _ => None,
        }
    }

    const fn bumped(self) -> Self {
        match self {
            Self::Low => Self::Medium,
            Self::Medium => Self::High,
            Self::High | Self::Critical => Self::Critical,
        }
    }
}

/// The bug center's state filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IssueFilter {
    #[default]
    All,
    New,
    Seen,
    Reported,
    Fixed,
}

impl IssueFilter {
    pub const ALL: [Self; 5] = [Self::All, Self::New, Self::Seen, Self::Reported, Self::Fixed];

    #[must_use]
    pub const fn matches(self, state: IssueState) -> bool {
        match self {
            Self::All => true,
            Self::New => matches!(state, IssueState::New),
            Self::Seen => matches!(state, IssueState::Seen),
            Self::Reported => matches!(state, IssueState::Reported),
            Self::Fixed => matches!(state, IssueState::Fixed),
        }
    }
}

/// One collected failure, newest first in the log.
#[derive(Debug, Clone, PartialEq)]
pub struct BugEntry {
    pub message: String,
    pub kind: BugKind,
    pub state: IssueState,
    pub severity: Severity,
    /// How many times this same failure fired.
    pub count: u32,
    /// First sighting, unix seconds.
    pub first_unix: i64,
    /// Most recent sighting, unix seconds.
    pub last_unix: i64,
    /// The version the issue was fixed in, when fixed.
    pub fixed_in: Option<String>,
    /// Exact origin when the raising site knew it, the
    /// egui entry field: subsystem, operation, kind and
    /// cause chain. None for a bare error notice and for
    /// a crash entry.
    pub origin: Option<core::error_report::ErrorOrigin>,
    /// Underlying source detail for the report, the egui
    /// entry field. None when the raising site supplied
    /// none.
    pub detail: Option<String>,
    /// The crash report behind a previous run's crash
    /// entry, for its Copy and Report actions and the
    /// dismissal recorded on disk. None for error entries
    /// and for a worker crash, which carries no report.
    pub crash: Option<core::crash::CrashReport>,
}

/// Persisted per-issue management state, keyed by
/// fingerprint in `bug-issues.json` under the data dir,
/// the egui store shape both shells share.
#[derive(Debug, Clone, PartialEq)]
struct PersistedIssue {
    state: IssueState,
    fixed_in: Option<String>,
    severity: Severity,
}

/// The bug log: deduplicated failures, newest first, with
/// the pending crash report loaded once per session.
/// Issue state, severity and the fixed version persist
/// by fingerprint across restarts when a store stands;
/// a log without one (tests, the demo) never touches disk.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BugLog {
    entries: Vec<BugEntry>,
    crash_loaded: bool,
    store_path: Option<PathBuf>,
    persisted: std::collections::HashMap<String, PersistedIssue>,
    /// Whether the center has been opened since the last
    /// new entry landed; drives the unseen badge.
    opened: bool,
}

impl BugLog {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A log whose issue management state loads from and
    /// saves to `path` (`bug-issues.json` under the data
    /// dir), the egui constructor. A missing or unreadable
    /// store is an empty map: management state must never
    /// block the log itself.
    #[must_use]
    pub fn with_store(path: PathBuf) -> Self {
        let persisted = load_persisted_issues(&path);
        Self { store_path: Some(path), persisted, ..Self::default() }
    }

    /// Applies persisted state and severity to a fresh
    /// entry, the egui `apply_persisted`.
    fn apply_persisted(&self, entry: &mut BugEntry) {
        if let Some(saved) = self.persisted.get(&entry.fingerprint()) {
            entry.state = saved.state;
            entry.fixed_in = saved.fixed_in.clone();
            entry.severity = saved.severity;
        }
    }

    /// Records one entry's management state to disk,
    /// best effort, the egui `persist_entry`.
    fn persist_entry(&mut self, entry: &BugEntry) {
        self.persisted.insert(
            entry.fingerprint(),
            PersistedIssue {
                state: entry.state,
                fixed_in: entry.fixed_in.clone(),
                severity: entry.severity,
            },
        );
        if let Some(path) = &self.store_path {
            save_persisted_issues(path, &self.persisted);
        }
    }

    #[must_use]
    pub fn entries(&self) -> &[BugEntry] {
        &self.entries
    }

    fn trim(&mut self) {
        self.entries.truncate(MAX_BUG_ENTRIES);
    }

    fn record(
        &mut self,
        kind: BugKind,
        message: &str,
        severity: Severity,
        now_unix: i64,
        crash: Option<core::crash::CrashReport>,
        origin_detail: Option<(core::error_report::ErrorOrigin, String)>,
    ) {
        let (origin, detail) = match origin_detail {
            Some((origin, detail)) => (Some(origin), Some(detail)),
            None => (None, None),
        };
        // Dedupe on the egui identity: same kind, message
        // and origin identity is the same issue, so the
        // same sentence raised bare and raised with an
        // exact origin stands as two entries, never one
        // entry that silently gains or loses its origin.
        let key = origin.as_ref().map(core::error_report::ErrorOrigin::dedupe_key);
        if let Some(pos) = self.entries.iter().position(|e| {
            e.kind == kind
                && e.message == message
                && e.origin.as_ref().map(core::error_report::ErrorOrigin::dedupe_key) == key
        }) {
            let mut entry = self.entries.remove(pos);
            entry.count += 1;
            entry.last_unix = now_unix;
            if entry.detail.is_none() {
                entry.detail = detail;
            }
            if entry.crash.is_none() {
                entry.crash = crash;
            }
            // A recurrence after a fix is a regression: the
            // issue reopens instead of staying fixed, and
            // the reopen persists, the egui rule.
            let reopened = entry.state == IssueState::Fixed;
            if reopened {
                entry.state = IssueState::New;
                entry.fixed_in = None;
            }
            if entry.count == 5 {
                entry.severity = entry.severity.bumped();
            }
            self.entries.insert(0, entry);
            if reopened {
                let entry = self.entries[0].clone();
                self.persist_entry(&entry);
            }
        } else {
            let mut entry = BugEntry {
                message: message.to_owned(),
                kind,
                state: IssueState::New,
                severity,
                count: 1,
                first_unix: now_unix,
                last_unix: now_unix,
                fixed_in: None,
                origin,
                detail,
                crash,
            };
            // Management state from a previous run stands
            // over the derived defaults; an error seen
            // again after its fix shipped reopens as a
            // regression and persists that way, while a
            // crash entry keeps its saved state, the egui
            // split between `log_error` and the crash load.
            self.apply_persisted(&mut entry);
            let reopened = kind == BugKind::Error && entry.state == IssueState::Fixed;
            if reopened {
                entry.state = IssueState::New;
                entry.fixed_in = None;
            }
            self.entries.insert(0, entry);
            self.trim();
            if reopened {
                let entry = self.entries[0].clone();
                self.persist_entry(&entry);
            }
        }
        self.opened = false;
    }

    /// Records an error the user saw.
    pub fn log_error(&mut self, message: &str, severity: Severity, now_unix: i64) {
        self.record(BugKind::Error, message, severity, now_unix, None, None);
    }

    /// Records an error whose raising site knew its exact
    /// origin and source detail, the egui
    /// `Notice::error_detailed` entry: the origin rides
    /// the entry into its group, search haystack,
    /// fingerprint, developer detail and report, never a
    /// guessed area standing in for it.
    pub fn log_error_detailed(
        &mut self,
        message: &str,
        severity: Severity,
        now_unix: i64,
        origin: core::error_report::ErrorOrigin,
        detail: String,
    ) {
        self.record(BugKind::Error, message, severity, now_unix, None, Some((origin, detail)));
    }

    /// Records a worker crash under the crash kind, so
    /// the bug center settles it by dismissal like the
    /// egui crash entry, never as a reported error.
    /// Returns the entry's fingerprint: the identity a
    /// later settle keys on, so an older entry that
    /// happens to carry the same message is never the
    /// one dismissed.
    pub fn log_crash(&mut self, message: &str, now_unix: i64) -> String {
        self.record(BugKind::Crash, message, Severity::Critical, now_unix, None, None);
        // `record` moves the entry to the front, fresh
        // or deduplicated, so the front entry is it.
        self.entries.first().map_or_else(String::new, BugEntry::fingerprint)
    }

    /// Dismisses the crash entry `fingerprint` names,
    /// and only that entry. Returns the dismissed
    /// report's timestamp when the entry carried a
    /// previous run's report, so the caller records the
    /// dismissal on disk and it does not return on the
    /// next start, the egui rule.
    pub fn dismiss_crash(&mut self, fingerprint: &str) -> Option<i64> {
        let index = self
            .entries
            .iter()
            .position(|e| e.kind == BugKind::Crash && e.fingerprint() == fingerprint)?;
        self.dismiss(index)
    }

    /// Records the pending crash report from a previous
    /// run, once per session, the report itself riding
    /// the entry so Copy carries its full text and
    /// Report its prefilled issue. Later calls change
    /// nothing, whatever they carry.
    pub fn load_crash_once(&mut self, report: Option<core::crash::CrashReport>) {
        if self.crash_loaded {
            return;
        }
        self.crash_loaded = true;
        if let Some(report) = report {
            let message = report.summary();
            let at_unix = report.timestamp_unix;
            self.record(BugKind::Crash, &message, Severity::Critical, at_unix, Some(report), None);
        }
    }

    /// Entries the user has not seen yet, for the badge:
    /// new entries while the center stands unopened.
    #[must_use]
    pub fn unseen_count(&self) -> usize {
        if self.opened {
            0
        } else {
            self.entries.iter().filter(|e| e.state == IssueState::New).count()
        }
    }

    /// The center was opened: the badge clears, entries keep
    /// their own states until individually seen.
    pub fn mark_opened(&mut self) {
        self.opened = true;
    }

    /// The center was closed: every New entry becomes
    /// Seen, the egui close rule, so the summary and the
    /// New filter describe the next opening honestly
    /// instead of recounting what the user just read.
    /// Other states stand.
    pub fn mark_seen(&mut self) {
        self.opened = true;
        let mut changed = Vec::new();
        for entry in &mut self.entries {
            if entry.state == IssueState::New {
                entry.state = IssueState::Seen;
                changed.push(entry.clone());
            }
        }
        for entry in &changed {
            self.persist_entry(entry);
        }
    }

    /// Cycles one entry's severity one step, wrapping
    /// Critical back to Low: the egui severity chip and
    /// its developer-detail action.
    pub fn cycle_severity(&mut self, index: usize) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.severity = match entry.severity {
                Severity::Low => Severity::Medium,
                Severity::Medium => Severity::High,
                Severity::High => Severity::Critical,
                Severity::Critical => Severity::Low,
            };
            let entry = entry.clone();
            self.persist_entry(&entry);
        }
    }

    /// Moves one entry to a new state. Fixing records the
    /// version; any other state clears it.
    pub fn set_state(&mut self, index: usize, state: IssueState, fixed_in: Option<String>) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.state = state;
            entry.fixed_in = if state == IssueState::Fixed { fixed_in } else { None };
            let entry = entry.clone();
            self.persist_entry(&entry);
        }
    }

    /// Removes one entry. Returns the dismissed
    /// report's timestamp when the entry carried a
    /// previous run's crash report, so the caller
    /// records the dismissal on disk; an index naming
    /// no entry and every other entry answer `None`.
    pub fn dismiss(&mut self, index: usize) -> Option<i64> {
        if index < self.entries.len() {
            let entry = self.entries.remove(index);
            entry.crash.map(|report| report.timestamp_unix)
        } else {
            None
        }
    }

    /// Empties the log. The crash-loaded latch stays: a
    /// cleared crash does not reload this session, and
    /// clearing records no dismissal on disk, so a
    /// pending crash report returns on the next start,
    /// the egui rule. Only dismissing or reporting the
    /// crash entry itself settles it.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.opened = true;
    }

    /// Indices of the entries a filter shows, newest first.
    #[must_use]
    pub fn visible_indices(&self, filter: IssueFilter) -> Vec<usize> {
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| filter.matches(e.state))
            .map(|(i, _)| i)
            .collect()
    }

    /// Indices of the entries a filter and a search query
    /// show, newest first: the set the bug center paints
    /// and the set its bundle actions carry, the egui
    /// visible set. Every query word must match, in any
    /// order, case-insensitively, against the egui
    /// haystack: the message, the group key, the derived
    /// area and likely cause, the state and the severity,
    /// so filtering by a severity word (`critical`), an
    /// area (`media`, `messagesend`) or a cause
    /// (`storage`, `ratelimited`) finds the entries the
    /// egui search finds even when the message itself
    /// names none of those words. A recorded origin
    /// stands in its egui haystack slot, so its
    /// subsystem and operation words filter too. An
    /// empty query hides nothing the filter shows.
    #[must_use]
    pub fn visible_indices_matching(&self, filter: IssueFilter, query: &str) -> Vec<usize> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        self.visible_indices(filter)
            .into_iter()
            .filter(|index| {
                words.is_empty()
                    || self.entries.get(*index).is_some_and(|entry| {
                        let haystack = format!(
                            "{} {} {} {:?} {:?} {} {}",
                            entry.message,
                            entry
                                .origin
                                .as_ref()
                                .map(core::error_report::ErrorOrigin::dedupe_key)
                                .unwrap_or_default(),
                            entry.group_key(),
                            entry.area(),
                            entry.cause(),
                            entry.state.as_str(),
                            entry.severity.as_str(),
                        )
                        .to_lowercase();
                        words.iter().all(|word| haystack.contains(word))
                    })
            })
            .collect()
    }

    /// The visible entries grouped by group key, groups
    /// in first-appearance order over the newest-first
    /// visible set and newest first inside a group, the
    /// egui `visible_groups`: the popup paints one group
    /// header over each run and its visible set flattens
    /// these groups in this order, so the painted list
    /// and the bundle actions carry the same sequence.
    #[must_use]
    pub fn visible_groups(&self, filter: IssueFilter, query: &str) -> Vec<(String, Vec<usize>)> {
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        for index in self.visible_indices_matching(filter, query) {
            let Some(entry) = self.entries.get(index) else {
                continue;
            };
            let key = entry.group_key();
            match groups.iter_mut().find(|(standing, _)| *standing == key) {
                Some((_, members)) => members.push(index),
                None => groups.push((key, vec![index])),
            }
        }
        groups
    }

    /// Counts for the summary line: total, new, critical.
    #[must_use]
    pub fn summary_counts(&self) -> (usize, usize, usize) {
        let new = self.entries.iter().filter(|e| e.state == IssueState::New).count();
        let critical = self.entries.iter().filter(|e| e.severity == Severity::Critical).count();
        (self.entries.len(), new, critical)
    }

    /// The GitHub-ready markdown bundle for the visible
    /// entries `visible` names, and only those, in the
    /// egui `bundle_markdown` format over its visible
    /// set: report-all, copy-bundle and export-bundle
    /// all carry what the filter and query show, never
    /// the entries they hide, while clear-all alone
    /// answers for the whole log. The sections stand
    /// grouped by group key in first-appearance order,
    /// newest first inside a group, because the egui
    /// visible set flattens its groups in that order;
    /// a flat newest-first bundle would interleave the
    /// groups the egui export keeps together. One header
    /// with the visible counts, then each issue as a
    /// heading, the egui field table and the entry's
    /// full report in a code fence. Every field the raw
    /// notice supplied is scrubbed here, so the copied
    /// or exported bundle carries no phone number, chat
    /// identifier or secret the entry message held. An
    /// index naming no entry is skipped, as the egui
    /// bundle skips it, and an empty visible set bundles
    /// as the header alone, the egui empty bundle; the
    /// actions over it stand disabled in both shells.
    #[must_use]
    pub fn bundle_markdown(
        &self,
        version: &str,
        visible: &[usize],
        session: &core::error_report::SessionSummary,
    ) -> String {
        let mut entries: Vec<&BugEntry> =
            visible.iter().filter_map(|index| self.entries.get(*index)).collect();
        // Grouped order, stable inside a group: the
        // first entry of each group fixes the group's
        // place, the egui `visible_groups` flattening.
        let mut group_order: Vec<String> = Vec::new();
        for entry in &entries {
            let key = entry.group_key();
            if !group_order.contains(&key) {
                group_order.push(key);
            }
        }
        entries.sort_by_key(|entry| {
            group_order.iter().position(|key| *key == entry.group_key()).unwrap_or(usize::MAX)
        });
        let critical = entries.iter().filter(|e| e.severity == Severity::Critical).count();
        let mut out = format!(
            "# whatNext bug report bundle\n\n{} issue(s), {} critical. Generated locally; \
             reports contain no phone numbers, chat identifiers, message contents, or \
             contact names. Please check once more before submitting.\n\n",
            entries.len(),
            critical,
        );
        for entry in entries {
            out.push_str(&issue_markdown(entry, &entry.report_text(version, session)));
            out.push('\n');
        }
        out
    }

    /// GitHub-ready markdown for the one entry `index`
    /// names, the egui copy-markdown row action: the same
    /// scrubbed heading, field table and report fence the
    /// bundle carries per issue, without the bundle
    /// header. An index naming no entry answers `None`.
    #[must_use]
    pub fn issue_markdown(
        &self,
        index: usize,
        version: &str,
        session: &core::error_report::SessionSummary,
    ) -> Option<String> {
        self.entries
            .get(index)
            .map(|entry| issue_markdown(entry, &entry.report_text(version, session)))
    }
}

/// One issue's markdown section, shared by the bundle and
/// the single-issue copy so the two can never drift, in
/// the egui `issue_markdown` format: heading, field
/// table, then the full report in a code fence. The
/// report text arrives already scrubbed by
/// `core::error_report`, but the heading and table
/// fields come from the raw notice, so every field is
/// scrubbed again here: the exported bundle must not
/// carry an identifier the report body removed. The
/// origin row names the recorded origin, or the group
/// key for a bare entry, the egui row either way.
fn issue_markdown(entry: &BugEntry, report_text: &str) -> String {
    let scrub = core::crash::scrub_for_display;
    let origin = entry
        .origin
        .as_ref()
        .map(|o| format!("{}/{} ({})", o.subsystem, o.operation, o.kind))
        .unwrap_or_else(|| entry.group_key());
    format!(
        "## {}\n\n\
         | Field | Value |\n\
         |---|---|\n\
         | Fingerprint | `{}` |\n\
         | Group | {} |\n\
         | Origin | {} |\n\
         | Severity | {} |\n\
         | State | {}{} |\n\
         | Occurrences | {} |\n\n\
         ```text\n{}\n```\n",
        scrub(&entry.message),
        entry.fingerprint(),
        scrub(&entry.group_key()),
        scrub(&origin),
        entry.severity.as_str(),
        entry.state.as_str(),
        entry.fixed_in.as_ref().map(|v| format!(" in {}", scrub(v))).unwrap_or_default(),
        entry.count,
        scrub(report_text.trim_end()),
    )
}

/// Where the bug center's expanded detail stands after
/// the entry at `removed` leaves the log: the expanded
/// entry itself collapses, an expansion below it shifts
/// up with its entry, and one above it stands. Without
/// the shift the detail lands on the next entry, a
/// different issue than the one the user opened.
#[must_use]
pub fn bug_expanded_after_removal(expanded: Option<usize>, removed: usize) -> Option<usize> {
    match expanded {
        Some(index) if index == removed => None,
        Some(index) if index > removed => Some(index - 1),
        other => other,
    }
}

impl BugEntry {
    /// The derived area: a crash entry stands under the
    /// app area, the egui crash entry, and every other
    /// entry derives its area from its message text.
    #[must_use]
    pub fn area(&self) -> BugArea {
        if self.kind == BugKind::Crash {
            BugArea::App
        } else {
            error_area(&self.message)
        }
    }

    /// The derived likely cause: unknown for a crash
    /// entry, the egui crash entry, and derived from the
    /// message text for every other entry.
    #[must_use]
    pub fn cause(&self) -> LikelyCause {
        if self.kind == BugKind::Crash {
            LikelyCause::Unknown
        } else {
            likely_cause(&self.message)
        }
    }

    /// Grouping key: crashes under their own group, an
    /// entry with a recorded origin under its exact
    /// subsystem, every other entry under its derived
    /// area, the egui `group_key`.
    #[must_use]
    pub fn group_key(&self) -> String {
        if self.kind == BugKind::Crash {
            "crash".to_owned()
        } else if let Some(origin) = &self.origin {
            origin.subsystem.clone()
        } else {
            format!("{:?}", self.area()).to_lowercase()
        }
    }

    /// One entry's full report text, shared by its Copy,
    /// Report, copy-markdown and bundle actions so they
    /// never drift, the egui `entry_report_text`: a
    /// previous run's crash entry carries its report's
    /// full text, every other entry the auditable core
    /// report with the derived area as its context, the
    /// dedupe count and sighting window, the version and
    /// the session summary. A recorded origin and source
    /// detail ride the report as the egui entry carries
    /// them; a bare entry stands at the egui bare-entry
    /// values, never invented.
    #[must_use]
    pub fn report_text(
        &self,
        version: &str,
        session: &core::error_report::SessionSummary,
    ) -> String {
        match &self.crash {
            Some(report) => report.full_text(),
            None => core::error_report::ErrorReport::capture_detailed(
                &self.message,
                self.detail.as_deref(),
                self.area().label(),
                self.origin.clone(),
                self.count,
                Some(self.first_unix),
                Some(self.last_unix),
                version,
                session.clone(),
            )
            .to_text(),
        }
    }

    /// The prefilled GitHub new-issue URL for this entry,
    /// the egui Report action: a previous run's crash
    /// reports through its own templated issue, every
    /// other entry through the core report's issue URL,
    /// whose title and body parameters carry the same
    /// report text Copy puts on the clipboard. Opening
    /// it sends nothing.
    #[must_use]
    pub fn issue_url(&self, version: &str, session: &core::error_report::SessionSummary) -> String {
        match &self.crash {
            Some(report) => core::crash::crash_issue_url(report),
            None => core::error_report::ErrorReport::capture_detailed(
                &self.message,
                self.detail.as_deref(),
                self.area().label(),
                self.origin.clone(),
                self.count,
                Some(self.first_unix),
                Some(self.last_unix),
                version,
                session.clone(),
            )
            .issue_url(),
        }
    }

    /// Stable identity of one issue: FNV-1a over the
    /// dedupe identity (kind, message and origin
    /// identity, empty for a bare entry), hex, the egui
    /// fingerprint byte for byte, so both shells key the
    /// same issue in the shared store. Carries no
    /// identifier itself.
    #[must_use]
    pub fn fingerprint(&self) -> String {
        let identity = format!(
            "{:?}|{}|{}",
            self.kind,
            self.message,
            self.origin
                .as_ref()
                .map(core::error_report::ErrorOrigin::dedupe_key)
                .unwrap_or_default()
        );
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in identity.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        format!("{hash:016x}")
    }
}

/// Where the failure happened, classified from the
/// message text, the egui `error_area`: the human error
/// sentences name the operation, so the area follows the
/// most specific noun the text carries. The order is
/// most-specific first: an export of an image is an
/// export, a group admin failure is a group failure
/// even when the sentence also says "message".
#[must_use]
pub fn error_area(message: &str) -> BugArea {
    let m = message.to_lowercase();
    if m.contains("export") {
        BugArea::Export
    } else if m.contains("call") {
        BugArea::Calls
    } else if m.contains("sync") {
        BugArea::Sync
    } else if m.contains("group") || m.contains("channel") || m.contains("community") {
        BugArea::Groups
    } else if m.contains("image")
        || m.contains("photo")
        || m.contains("video")
        || m.contains("media")
        || m.contains("sticker")
        || m.contains("file")
        || m.contains("download")
        || m.contains("save")
    {
        BugArea::Media
    } else if m.contains("send") || m.contains("sent") || m.contains("message") {
        BugArea::MessageSend
    } else {
        BugArea::App
    }
}

/// The likely cause, classified from the message text,
/// the egui `likely_cause`. The check order is the same
/// one the human-error sentences are written in: a
/// storage sentence names its cause before any other
/// noun, a connection sentence before a timeout, and a
/// send sentence last, so "The message was not sent"
/// reads Send only when no sharper cause fired first.
#[must_use]
pub fn likely_cause(message: &str) -> LikelyCause {
    let m = message.to_lowercase();
    if m.contains("disk full") || m.contains("no space") || m.contains("storage") {
        LikelyCause::Storage
    } else if m.contains("connection")
        || m.contains("internet")
        || m.contains("offline")
        || m.contains("network")
        || m.contains("dropped")
    {
        LikelyCause::Network
    } else if m.contains("timed out") || m.contains("timeout") || m.contains("took too long") {
        LikelyCause::Timeout
    } else if m.contains("permission")
        || m.contains("denied")
        || m.contains("refused")
        || m.contains("not authorized")
        || m.contains("forbidden")
        || m.contains("admin")
    {
        LikelyCause::Permission
    } else if m.contains("not found") || m.contains("missing") || m.contains("no such") {
        LikelyCause::Missing
    } else if m.contains("rate limit") {
        LikelyCause::RateLimited
    } else if m.contains("not sent") || m.contains("failed to send") || m.contains("could not send")
    {
        LikelyCause::Send
    } else {
        LikelyCause::Unknown
    }
}

/// Severity at capture for a bare error message, the
/// egui `derive_severity` over its derived area and
/// likely cause at the first sighting: failures that
/// block the user's own action (send, sync, calls) are
/// high, a refused, rate-limited or storage failure is
/// medium, the rest low. The fifth sighting bumps one
/// step in the log's dedupe, both shells.
#[must_use]
pub fn derive_error_severity(message: &str) -> Severity {
    if matches!(error_area(message), BugArea::MessageSend | BugArea::Sync | BugArea::Calls) {
        Severity::High
    } else if matches!(
        likely_cause(message),
        LikelyCause::Permission | LikelyCause::RateLimited | LikelyCause::Storage
    ) {
        Severity::Medium
    } else {
        Severity::Low
    }
}

/// The catch-up sync state behind a bug report's session
/// summary, the egui live session's `syncing` and
/// `synced_once` pair: a (re)connect arms an episode only
/// until the first completion latches (a completion can
/// land before the connect that nominally opens the
/// episode, and re-arming then would hold it open), a
/// progress or interrupted report opens or holds the
/// episode, and only a real completion latches synced.
/// An interrupted drain never latches, and a long quiet
/// past the last sync activity ends the episode without
/// latching, the egui quiet-window fallback. The summary
/// reads the pair exactly as the egui
/// `error_session_summary` does, so a report filed right
/// after linking reads syncing, never a guessed synced,
/// and one filed after a drop keeps the synced latch the
/// session earned.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BugSyncTracker {
    syncing: bool,
    synced_once: bool,
    last_activity: Option<std::time::Instant>,
}

impl BugSyncTracker {
    /// A link came up: arm the catch-up episode unless a
    /// completion already latched this session.
    pub fn on_connected(&mut self, now: std::time::Instant) {
        if !self.synced_once {
            self.syncing = true;
            self.last_activity = Some(now);
        }
    }

    /// Sync progress landed: the episode stands open and
    /// its quiet window restamps.
    pub fn on_sync_progress(&mut self, now: std::time::Instant) {
        self.syncing = true;
        self.last_activity = Some(now);
    }

    /// The drain was interrupted: the episode stays open
    /// and synced is never latched by an interruption.
    pub fn on_sync_interrupted(&mut self, now: std::time::Instant) {
        self.syncing = true;
        self.last_activity = Some(now);
    }

    /// App-state arrivals hold a running episode open,
    /// the egui `stamp_sync_activity`; they never open
    /// one of their own.
    pub fn stamp_activity(&mut self, now: std::time::Instant) {
        if self.syncing {
            self.last_activity = Some(now);
        }
    }

    /// The catch-up finished: the one latch of synced.
    pub fn on_sync_completed(&mut self) {
        self.syncing = false;
        self.synced_once = true;
        self.last_activity = None;
    }

    /// The session ended (logout, account switch, demo
    /// entry): the next session earns its own first sync,
    /// so no latch leaks across accounts.
    pub fn on_session_ended(&mut self) {
        *self = Self::default();
    }

    /// The fixed-vocabulary session summary a report
    /// carries, the egui `error_session_summary`: demo
    /// stands alone; a live session names whether it
    /// stands linked and where sync stands, syncing
    /// ahead of the synced latch, with the quiet-window
    /// fallback ending a stale episode without latching.
    #[must_use]
    pub fn summary(
        &self,
        demo: bool,
        linked: bool,
        now: std::time::Instant,
    ) -> core::error_report::SessionSummary {
        if demo {
            return core::error_report::SessionSummary::demo();
        }
        let quiet = self
            .last_activity
            .is_some_and(|last| now.duration_since(last) > std::time::Duration::from_secs(180));
        let sync = if self.syncing && !quiet {
            "syncing"
        } else if self.synced_once {
            "synced"
        } else {
            "not synced"
        };
        core::error_report::SessionSummary::new("live", linked, sync)
    }
}

/// Loads persisted issue state, the egui `load_persisted`
/// over the same JSON shape. A missing or unreadable
/// file, and any entry whose state or severity does not
/// parse, is skipped: management state must never block
/// the log itself.
fn load_persisted_issues(path: &Path) -> std::collections::HashMap<String, PersistedIssue> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return std::collections::HashMap::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return std::collections::HashMap::new();
    };
    let mut out = std::collections::HashMap::new();
    if let Some(map) = value.as_object() {
        for (fingerprint, saved) in map {
            let state = saved.get("state").and_then(|v| v.as_str()).and_then(IssueState::from_str);
            let severity =
                saved.get("severity").and_then(|v| v.as_str()).and_then(Severity::from_str);
            if let (Some(state), Some(severity)) = (state, severity) {
                out.insert(
                    fingerprint.clone(),
                    PersistedIssue {
                        state,
                        fixed_in: saved.get("fixed_in").and_then(|v| v.as_str()).map(str::to_owned),
                        severity,
                    },
                );
            }
        }
    }
    out
}

/// Saves persisted issue state atomically (temp plus
/// rename), owner-only on Unix, the egui
/// `save_persisted`. Best effort: a failed save loses
/// the management state, never the issue itself.
fn save_persisted_issues(
    path: &Path,
    persisted: &std::collections::HashMap<String, PersistedIssue>,
) {
    let mut map = serde_json::Map::new();
    for (fingerprint, saved) in persisted {
        map.insert(
            fingerprint.clone(),
            serde_json::json!({
                "state": saved.state.as_str(),
                "fixed_in": saved.fixed_in,
                "severity": saved.severity.as_str(),
            }),
        );
    }
    let Ok(text) = serde_json::to_string_pretty(&serde_json::Value::Object(map)) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    if write_owner_only(&tmp, text.as_bytes()).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

/// Writes a bug bundle to `bug-reports/` under the data
/// dir, owner-only on Unix, and returns its path: the
/// egui `export_bundle`, same directory and file name,
/// so a bundle exported from either shell lands in the
/// same place under the same name shape.
pub fn export_bug_bundle(
    markdown: &str,
    data_dir: &std::path::Path,
    stamp_unix: i64,
) -> std::io::Result<std::path::PathBuf> {
    let dir = data_dir.join("bug-reports");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("whatnext-bug-bundle-{stamp_unix}.md"));
    write_owner_only(&path, markdown.as_bytes())?;
    Ok(path)
}

/// Debug log files kept under the data dir's `debug/`
/// folder: the egui `init_debug_tracing` prune keeps the
/// seven most recent daily files, so a long-lived install
/// cannot grow the folder without bound.
pub const DEBUG_LOG_KEEP: usize = 7;

/// Whether debug logging runs this launch: the egui
/// launch rule, where `--debug` on the command line or
/// the persisted Advanced debug choice each turn it on
/// alone. The switch applies on restart, as its caption
/// says; the flag is the one-launch spelling.
#[must_use]
pub const fn debug_logging_enabled(flag: bool, persisted: bool) -> bool {
    flag || persisted
}

/// Prunes the debug log folder to the [`DEBUG_LOG_KEEP`]
/// most recent daily log files, the egui startup prune
/// with its selection corrected: the rolling appender
/// names each file `whatNext-debug.log.<date>`, so the
/// date is the extension and an extension check for
/// `log` selects nothing. The name prefix selects the
/// logs, daily names sort oldest first, and everything
/// ahead of the newest seven goes. Other files in the
/// folder (the exported bundle zip) are never touched.
/// Best effort: an unreadable folder prunes nothing.
pub fn prune_debug_logs(dir: &Path) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<std::path::PathBuf> = read
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("whatNext-debug.log"))
        })
        .collect();
    files.sort();
    while files.len() > DEBUG_LOG_KEEP {
        let _ = std::fs::remove_file(files.remove(0));
    }
}

/// Writes `bytes` to `path`, owner-only from creation on
/// Unix (0600 open mode, asserted again after the write
/// for a file that already existed at the path): a bug
/// bundle must never sit at default permissions, not
/// even for the window between a plain write and a later
/// chmod. The egui `write_owner_only`.
fn write_owner_only(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    file.write_all(bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Connect: QR, pairing code, passkey
// ---------------------------------------------------------------------------

/// How the user links this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PairMode {
    #[default]
    Qr,
    Code,
}

/// Where the link flow stands, mirroring the backend's
/// link status one for one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ConnectPhase {
    /// Backend started, nothing heard yet.
    #[default]
    Starting,
    /// A QR payload is on screen, waiting for a scan.
    WaitingQr,
    /// A pairing code is on screen.
    CodeReady,
    /// The server gated the link behind a passkey check;
    /// the assertion step is outstanding.
    PasskeyRequired,
    /// The passkey link is at the verification stage; the
    /// user must confirm the code before the link completes.
    PasskeyConfirm,
    /// Linked and connected.
    Linked,
    /// A log out was confirmed here and is in flight.
    LoggingOut,
    /// Logged out, phone or server side.
    LoggedOut,
    /// Temporarily banned by the server, seconds remaining.
    Banned(u32),
    /// Connection lost; the backend reconnects on its own.
    Lost(String),
    /// The worker crashed; the supervisor restarted it when
    /// possible.
    Crashed(String),
    /// A persistent failure state.
    Failed(String),
}

impl ConnectPhase {
    #[must_use]
    pub const fn is_linked(&self) -> bool {
        matches!(self, Self::Linked)
    }

    /// Whether pairing can still complete from here without
    /// a restart of the flow.
    #[must_use]
    pub const fn is_pairing(&self) -> bool {
        matches!(
            self,
            Self::Starting
                | Self::WaitingQr
                | Self::CodeReady
                | Self::PasskeyRequired
                | Self::PasskeyConfirm
        )
    }
}

/// The passkey gate's stage, when the server presents one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasskeyStage {
    /// The server presented WebAuthn request options; an
    /// assertion from the authenticator holding the
    /// account's passkey is still outstanding. The options
    /// JSON is kept verbatim: the ceremony signs against it,
    /// and reformatting it would break the ceremony.
    AwaitingAssertion { request_options_json: String },
    /// The assertion was accepted; the user must confirm
    /// this verification code matches the primary device
    /// before the link completes.
    AwaitingConfirmation { code: String },
}

/// The connect flow's state. The QR gate is the
/// safety-critical rule: the screen may paint a QR only
/// from a current server-issued payload held by a pairable
/// session, never a stale one after logout, link, or
/// failure.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectState {
    pub phase: ConnectPhase,
    pub pair_mode: PairMode,
    /// The current QR payload, when the server issued one.
    pub qr_payload: Option<String>,
    /// The current pairing code, when one stands.
    pub pair_code: Option<String>,
    /// The passkey stage, when the gate stands.
    pub passkey: Option<PasskeyStage>,
    /// Whether the in-app passkey ceremony is running.
    pub ceremony_running: bool,
}

impl ConnectState {
    /// Whether the QR may paint: pairing by QR, waiting for
    /// a scan, with a current payload in hand.
    #[must_use]
    pub fn can_show_qr(&self) -> bool {
        self.pair_mode == PairMode::Qr
            && self.phase == ConnectPhase::WaitingQr
            && self.qr_payload.is_some()
    }

    /// Whether the connect gate holds: no session is
    /// linked, so no shortcut or deep link may leave the
    /// link flow for the chats.
    #[must_use]
    pub fn gate_holds(&self) -> bool {
        !self.phase.is_linked()
    }

    fn clear_pairing_secrets(&mut self) {
        self.qr_payload = None;
        self.pair_code = None;
        self.passkey = None;
        self.ceremony_running = false;
    }

    /// A fresh QR payload arrived (first issue or rotation).
    /// Refused once linked or ended, so a late payload can
    /// never repaint a QR over a settled session.
    pub fn qr_received(&mut self, payload: String) -> bool {
        if !self.phase.is_pairing() {
            return false;
        }
        self.qr_payload = Some(payload);
        if self.passkey.is_none() {
            self.phase = ConnectPhase::WaitingQr;
        }
        true
    }

    /// A pairing code was issued for the typed number.
    pub fn code_ready(&mut self, code: String) -> bool {
        if !self.phase.is_pairing() {
            return false;
        }
        self.pair_code = Some(code);
        self.pair_mode = PairMode::Code;
        if self.passkey.is_none() {
            self.phase = ConnectPhase::CodeReady;
        }
        true
    }

    /// The server gated the link behind a passkey check.
    /// The QR and code retire: the passkey panel replaces
    /// them, and no stale payload may paint behind it.
    pub fn passkey_required(&mut self, request_options_json: String) -> bool {
        if !self.phase.is_pairing() {
            return false;
        }
        self.qr_payload = None;
        self.pair_code = None;
        self.passkey = Some(PasskeyStage::AwaitingAssertion { request_options_json });
        self.phase = ConnectPhase::PasskeyRequired;
        true
    }

    /// The assertion was accepted; the verification code
    /// now waits for the user's confirmation.
    pub fn passkey_assertion_accepted(&mut self, code: String) -> bool {
        if !matches!(self.passkey, Some(PasskeyStage::AwaitingAssertion { .. })) {
            return false;
        }
        self.ceremony_running = false;
        self.passkey = Some(PasskeyStage::AwaitingConfirmation { code });
        self.phase = ConnectPhase::PasskeyConfirm;
        true
    }

    /// Whether the confirm action may dispatch: only at the
    /// confirmation stage, code in hand.
    #[must_use]
    pub fn can_confirm_passkey(&self) -> bool {
        matches!(self.passkey, Some(PasskeyStage::AwaitingConfirmation { .. }))
    }

    /// The passkey ceremony or gate failed: the stage
    /// retires and the flow settles as failed, so the user
    /// restarts pairing from a clean state.
    pub fn passkey_failed(&mut self, message: String) {
        self.clear_pairing_secrets();
        self.phase = ConnectPhase::Failed(message);
    }

    /// The wire passkey failure, worded by stage exactly
    /// as the egui gate settles it: verification
    /// (`continuation`) and assertion failures read
    /// differently, and a linked session is never
    /// unsettled by a late failure.
    pub fn passkey_failed_stage(&mut self, message: &str, continuation: bool) {
        if self.phase.is_linked() {
            return;
        }
        let stage = if continuation {
            "Passkey confirmation failed"
        } else {
            "Passkey verification failed"
        };
        self.passkey_failed(format!("{stage}: {message}"));
    }

    /// The standing pairing code expired unscanned
    /// (the egui three-minute sweep): the code retires
    /// and the phase leaves CodeReady with it, back to
    /// the pre-code waiting state, so the tiles never
    /// keep painting a dead code as live and the panel
    /// returns to the request form. A code held under a
    /// terminal phase expires without rewriting it.
    /// Returns whether a code was standing.
    pub fn code_expired(&mut self) -> bool {
        if self.pair_code.is_none() || self.phase.is_linked() {
            return false;
        }
        self.pair_code = None;
        if self.phase == ConnectPhase::CodeReady {
            self.phase = ConnectPhase::WaitingQr;
        }
        true
    }

    /// A wire error settled the link attempt, the egui
    /// `Error` arm: the held code and QR retire and the
    /// phase names the failure, so the panel returns to
    /// the number form. A linked session is never
    /// unsettled by it; the caller only forwards the
    /// error while unlinked, and this guard keeps a
    /// late one honest.
    pub fn pairing_failed(&mut self, message: String) {
        if self.phase.is_linked() {
            return;
        }
        self.clear_pairing_secrets();
        self.phase = ConnectPhase::Failed(message);
    }

    /// The server temporarily banned this account, the
    /// egui `apply_temporary_ban`: the QR and any code
    /// on screen retire and the phase names the ban. A
    /// linked session keeps its phase, the crash rule:
    /// egui names the ban in the chat list banner and
    /// never re-raises the connect gate over a linked
    /// account, and the shell's banner speaks here.
    pub fn temporary_ban(&mut self, code: u32) {
        self.clear_pairing_secrets();
        if !self.phase.is_linked() {
            self.phase = ConnectPhase::Banned(code);
        }
    }

    /// The QR rotation budget ran out, the egui
    /// `QrExpired` arm: the payload retires, and unless
    /// a pairing code stands on screen or a code
    /// request is still outstanding (that flow outlives
    /// the QR budget), the attempt settles as failed
    /// instead of waiting forever. Returns whether the
    /// attempt settled, so the caller resets its shown
    /// latch with the same guard.
    pub fn qr_expired(&mut self, code_outstanding: bool) -> bool {
        self.qr_payload = None;
        if self.phase.is_linked()
            || self.phase == ConnectPhase::CodeReady
            || self.pair_code.is_some()
            || code_outstanding
        {
            return false;
        }
        self.clear_pairing_secrets();
        self.phase = ConnectPhase::Failed(
            "The QR code expired before it was scanned. Restart whatNext to link.".to_owned(),
        );
        true
    }

    /// The backend worker crashed: pairing secrets
    /// retire and the phase names the crash. A restarted
    /// worker re-pairs or restores on its own; the shell
    /// offers restart only when the budget is spent. A
    /// linked session keeps its phase: the crash dialog
    /// speaks for the crash, and overwriting Linked
    /// would re-raise the connect gate over a session
    /// the supervisor is restoring, with the account
    /// header naming a crash it is not in.
    pub fn crashed(&mut self, summary: String) {
        if self.phase.is_linked() {
            return;
        }
        self.clear_pairing_secrets();
        self.phase = ConnectPhase::Crashed(summary);
    }

    /// The link completed. Every pairing secret retires
    /// with it.
    pub fn linked(&mut self) {
        self.clear_pairing_secrets();
        self.phase = ConnectPhase::Linked;
    }

    /// A confirmed log out is in flight: the connect
    /// surface names the state while the backend
    /// unlinks the device, and no pairing secret
    /// survives into it.
    pub fn logging_out(&mut self) {
        self.clear_pairing_secrets();
        self.phase = ConnectPhase::LoggingOut;
    }

    /// The session ended logged out. Pairing may start
    /// again from here; nothing stale survives.
    pub fn logged_out(&mut self) {
        self.clear_pairing_secrets();
        self.phase = ConnectPhase::LoggedOut;
        self.pair_mode = PairMode::Qr;
    }

    /// Restarts pairing from a settled state (logged out,
    /// failed, banned, lost): back to Starting, QR mode.
    /// Refused while linked or mid-pairing, where a restart
    /// would tear down a live flow.
    pub fn restart_pairing(&mut self) -> bool {
        if self.phase.is_linked() || self.phase.is_pairing() {
            return false;
        }
        self.clear_pairing_secrets();
        self.phase = ConnectPhase::Starting;
        self.pair_mode = PairMode::Qr;
        true
    }
}

/// The pairing code's eight display tiles: the code's
/// characters in order, dashes and spaces skipped, empty
/// tiles where the code has not reached yet.
#[must_use]
pub fn pair_code_tiles(code: Option<&str>) -> [Option<char>; 8] {
    let mut tiles = [None; 8];
    if let Some(code) = code {
        for (tile, c) in tiles.iter_mut().zip(code.chars().filter(|c| c.is_ascii_alphanumeric())) {
            *tile = Some(c.to_ascii_uppercase());
        }
    }
    tiles
}

// ---------------------------------------------------------------------------
// Attach file picker and drag and drop
// ---------------------------------------------------------------------------

/// Photo extensions the stager recognizes, the egui attach
/// flow's settled set (`crates/app/src/attach.rs`).
pub const PHOTO_EXTS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];
/// Video extensions recognized as staged videos, same source.
pub const VIDEO_EXTS: [&str; 5] = ["mp4", "mkv", "webm", "mov", "avi"];
/// Audio extensions the audio picker accepts, same source.
pub const AUDIO_EXTS: [&str; 7] = ["mp3", "m4a", "ogg", "opus", "wav", "flac", "aac"];
/// Hard cap on one staged file, the egui flow's rule: a send
/// materializes the file in memory, so an oversized pick is
/// refused at staging instead of read whole at send time.
pub const MAX_ATTACH_BYTES: u64 = 512 * 1024 * 1024;

/// What one staged file is, mirroring the media module's
/// staged-kind vocabulary without importing it: this module
/// stays below the surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttachFileKind {
    Photo,
    Video,
    Gif,
    Audio,
    Document,
}

/// The staged kind for a path, by extension, case-insensitive.
/// Anything unrecognized stages as a document, the egui rule.
#[must_use]
pub fn attach_file_kind(path: &Path) -> AttachFileKind {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if ext == "gif" {
        AttachFileKind::Gif
    } else if PHOTO_EXTS.contains(&ext.as_str()) {
        AttachFileKind::Photo
    } else if VIDEO_EXTS.contains(&ext.as_str()) {
        AttachFileKind::Video
    } else if AUDIO_EXTS.contains(&ext.as_str()) {
        AttachFileKind::Audio
    } else {
        AttachFileKind::Document
    }
}

/// Which attach row opened the picker, or a drop onto the
/// conversation. Decides the prompt shape and which kinds
/// may stage, matching the egui pickers: photos and videos
/// as a set, one document, audio as a set, a drop anything.
/// `Picture` is the profile-picture pick (channel, group
/// and community create, channel photo change): one image,
/// the egui picture dialogs' shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttachPick {
    PhotoVideo,
    Document,
    Audio,
    Drop,
    /// The status composer's Photos & videos row: one
    /// photo or video stages, the egui status picker's
    /// single file.
    StatusMedia,
    Picture,
}

impl AttachPick {
    /// The platform prompt for this pick. GPUI's options have
    /// no extension filter, so the dialog shows every file
    /// and [`classify_attach_paths`] refuses wrong kinds by
    /// name after the pick.
    #[must_use]
    pub fn prompt_options(self) -> PathPromptOptions {
        PathPromptOptions {
            files: true,
            directories: false,
            multiple: !matches!(self, Self::Document | Self::StatusMedia | Self::Picture),
            prompt: None,
        }
    }

    /// Whether a file of `kind` may stage from this pick.
    #[must_use]
    pub const fn accepts(self, kind: AttachFileKind) -> bool {
        match self {
            Self::PhotoVideo | Self::StatusMedia => {
                matches!(kind, AttachFileKind::Photo | AttachFileKind::Video | AttachFileKind::Gif)
            }
            Self::Audio => matches!(kind, AttachFileKind::Audio),
            // The egui picture dialogs filter png, jpg,
            // jpeg, gif and webp: a photo or a GIF still.
            Self::Picture => matches!(kind, AttachFileKind::Photo | AttachFileKind::Gif),
            Self::Document | Self::Drop => true,
        }
    }
}

/// One file cleared for staging above the composer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedFile {
    pub path: PathBuf,
    pub kind: AttachFileKind,
    /// Size from metadata when readable; `None` keeps the
    /// egui rule that a metadata error does not refuse the
    /// file, the send worker reports it when it reads.
    pub size_bytes: Option<u64>,
}

/// Why one picked or dropped file cannot stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttachRefusal {
    /// The pick row does not take this kind.
    WrongKind(AttachFileKind),
    /// A directory or other non-file was dropped.
    NotAFile,
    /// Zero bytes: nothing to send.
    Empty,
    /// Past [`MAX_ATTACH_BYTES`].
    TooLarge,
}

/// One refused file, named so the shell can say which file
/// was not attached and why, never a silent drop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedFile {
    pub path: PathBuf,
    pub refusal: AttachRefusal,
}

/// The outcome of one pick or drop: files to stage plus the
/// refused remainder, in the order the user chose them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AttachSelection {
    pub staged: Vec<StagedFile>,
    pub refused: Vec<RefusedFile>,
}

/// Classify picked or dropped paths for staging. Pure apart
/// from metadata reads, which follow the egui staging rule:
/// a readable non-file, an empty file, and an oversized file
/// are refused here; an unreadable path still stages and the
/// send worker reports the read failure honestly.
#[must_use]
pub fn classify_attach_paths(pick: AttachPick, paths: &[PathBuf]) -> AttachSelection {
    let mut selection = AttachSelection::default();
    for path in paths {
        let kind = attach_file_kind(path);
        if !pick.accepts(kind) {
            selection
                .refused
                .push(RefusedFile { path: path.clone(), refusal: AttachRefusal::WrongKind(kind) });
            continue;
        }
        let mut size_bytes = None;
        if let Ok(meta) = std::fs::metadata(path) {
            if !meta.is_file() {
                selection
                    .refused
                    .push(RefusedFile { path: path.clone(), refusal: AttachRefusal::NotAFile });
                continue;
            }
            if meta.len() == 0 {
                selection
                    .refused
                    .push(RefusedFile { path: path.clone(), refusal: AttachRefusal::Empty });
                continue;
            }
            if meta.len() > MAX_ATTACH_BYTES {
                selection
                    .refused
                    .push(RefusedFile { path: path.clone(), refusal: AttachRefusal::TooLarge });
                continue;
            }
            size_bytes = Some(meta.len());
        }
        selection.staged.push(StagedFile { path: path.clone(), kind, size_bytes });
    }
    selection
}

/// Open the platform file picker for one attach row and
/// classify the result. `Ok(None)` is a cancelled dialog.
/// The shell adoption is one call from its attach handler,
/// spawned on the app context:
///
/// ```ignore
/// let pick = platform::prompt_attach_files(cx, AttachPick::PhotoVideo);
/// cx.spawn(async move |shell, cx| {
///     if let Ok(Some(selection)) = pick.await {
///         // stage selection.staged, toast selection.refused
///     }
/// }).detach();
/// ```
pub fn prompt_attach_files(
    cx: &App,
    pick: AttachPick,
) -> impl std::future::Future<Output = Result<Option<AttachSelection>, String>> {
    let receiver = cx.prompt_for_paths(pick.prompt_options());
    async move {
        match receiver.await {
            Ok(Ok(Some(paths))) => Ok(Some(classify_attach_paths(pick, &paths))),
            // Cancelled, or the platform dropped the dialog.
            Ok(Ok(None)) | Err(_) => Ok(None),
            Ok(Err(err)) => Err(err.to_string()),
        }
    }
}

/// Classify files dropped onto the conversation. The shell
/// wires this through the conversation element's `on_drop`
/// handler, which GPUI delivers as [`ExternalPaths`] on the
/// Wayland and X11 backends:
///
/// ```ignore
/// div().on_drop(|paths: &ExternalPaths, _window, cx| {
///     let selection = platform::dropped_files(paths);
///     // stage selection.staged, toast selection.refused
/// })
/// ```
#[must_use]
pub fn dropped_files(paths: &ExternalPaths) -> AttachSelection {
    classify_attach_paths(AttachPick::Drop, paths.paths())
}

// ---------------------------------------------------------------------------
// Facade
// ---------------------------------------------------------------------------

/// The platform facade the shell entity owns: one value
/// holding every platform state machine, with the cross
/// cutting decisions (resize, close, logout) in one place.
/// Rendering reads it; handlers mutate it, then notify.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Platform {
    pub window: WindowSize,
    pub mode: LayoutMode,
    pub drawer_open: bool,
    pub tray: TrayState,
    pub notifications: NotificationState,
    pub pending_link: PendingLink,
    pub autostart: AutostartState,
    pub update: UpdateState,
    pub bugs: BugLog,
    pub connect: ConnectState,
}

impl Platform {
    #[must_use]
    pub fn new(window: WindowSize) -> Self {
        Self { mode: window.layout_mode(), window, ..Self::default() }
    }

    /// A resize landed: the mode follows the size, and the
    /// drawer placement derives from both on demand.
    pub fn on_resize(&mut self, width: f32, height: f32) {
        self.window = WindowSize::sanitized(width, height);
        self.mode = self.window.layout_mode();
    }

    /// The drawer placement for the current window.
    #[must_use]
    pub fn drawer(&self) -> DrawerPlacement {
        drawer_layout(
            conversation_zone_width(self.window.width, self.mode),
            self.mode,
            self.drawer_open,
        )
    }

    /// A window close request at `now_ms` on the caller's
    /// monotonic clock, decided by the tray state.
    pub fn on_close_request(&mut self, now_ms: u64) -> CloseDecision {
        let decision = self.tray.decide_close(now_ms);
        if decision == CloseDecision::HideToTray {
            self.tray.record_hide(now_ms);
        }
        decision
    }

    /// Logout cleanup across every machine: queued popups
    /// and a held deep link die with the account, and the
    /// connect flow settles logged out.
    pub fn on_logout(&mut self) {
        self.notifications.clear();
        self.pending_link.discard();
        self.connect.logged_out();
    }
}

/// Opens one sender-stated target in the system
/// handler, on the user's own click only: an event's
/// join link takes this route, the egui
/// `open_external_target` whole.
pub fn open_external_target(target: &str) {
    if external_target_allowed(target) {
        let _ = open::that(target);
    }
}

/// Whether a sender-controlled target may be handed to
/// the system opener: an explicit http, https, tel or
/// mailto scheme and no whitespace or control characters
/// anywhere, so a value padded or split with controls
/// cannot be reinterpreted by the OS handler as a
/// different target than the one checked, the egui
/// rule verbatim.
#[must_use]
pub fn external_target_allowed(target: &str) -> bool {
    if target.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some((scheme, rest)) = target.split_once(':') else {
        return false;
    };
    !rest.is_empty()
        && matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https" | "tel" | "mailto")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::path::PathBuf;

    // -- Window sizing -------------------------------------------------------

    #[test]
    fn layout_mode_bands_and_phone_gate() {
        assert_eq!(layout_mode_for_size(1440.0, 900.0), LayoutMode::TwoPane);
        assert_eq!(layout_mode_for_size(SINGLE_PANE_BREAKPOINT, 600.0), LayoutMode::TwoPane);
        assert_eq!(layout_mode_for_size(803.0, 600.0), LayoutMode::SinglePane);
        // True 9:16 takes the phone arrangement and bottom bar.
        assert_eq!(layout_mode_for_size(405.0, 720.0), LayoutMode::Portrait);
        assert_eq!(layout_mode_for_size(720.0, 1280.0), LayoutMode::Portrait);
        // 480x800 (5:3) was ruled still wide: rail, no bottom bar.
        let ruled_wide = layout_mode_for_size(480.0, 800.0);
        assert_eq!(ruled_wide, LayoutMode::SinglePane);
        assert!(ruled_wide.shows_rail());
        assert!(!ruled_wide.shows_bottom_bar());
        assert!(LayoutMode::Portrait.shows_bottom_bar());
        assert!(!LayoutMode::Portrait.shows_rail());
        // Square and degenerate sizes never go portrait.
        assert_eq!(layout_mode_for_size(600.0, 600.0), LayoutMode::SinglePane);
        assert_eq!(layout_mode_for_size(f32::NAN, 900.0), LayoutMode::TwoPane);
        assert_eq!(layout_mode_for_size(0.0, 0.0), LayoutMode::TwoPane);
    }

    #[test]
    fn list_panel_floor_share_and_yield() {
        // Desktop floor holds across ordinary windows.
        assert_eq!(list_panel_width(1100.0), LIST_PANEL_WIDTH);
        assert_eq!(list_panel_width(1440.0), LIST_PANEL_WIDTH);
        // Wide windows grow the panel at its share.
        assert_eq!(list_panel_width(2000.0), 600.0);
        // Narrow two-pane band: the panel yields so the
        // conversation keeps its floor.
        assert_eq!(list_panel_width(900.0), 900.0 - RAIL_WIDTH - CHAT_FLOOR_WIDTH);
        // At the breakpoint both narrow floors exactly fit.
        assert_eq!(list_panel_width(SINGLE_PANE_BREAKPOINT), LIST_PANEL_MIN_WIDTH);
        assert_eq!(list_panel_width(f32::INFINITY), LIST_PANEL_WIDTH);
    }

    #[test]
    fn window_size_and_placement_sanitize() {
        let size = WindowSize::sanitized(100.0, f32::NAN);
        assert_eq!(size.width, MIN_WINDOW_WIDTH);
        assert_eq!(size.height, DEFAULT_WINDOW_HEIGHT);
        let placement = WindowPlacement::sanitized(f32::NAN, 40.0, 1440.0, 900.0, true);
        assert_eq!(placement.x, 0.0);
        assert_eq!(placement.y, 40.0);
        let options = main_window_options(placement);
        assert!(matches!(options.window_bounds, Some(WindowBounds::Maximized(_))));
        assert!(options.window_min_size.is_some());
        let windowed = main_window_options(WindowPlacement::default());
        assert!(matches!(windowed.window_bounds, Some(WindowBounds::Windowed(_))));
    }

    #[test]
    fn drawer_push_overlay_and_full_screen() {
        // Desktop zone: push column, conversation shrinks.
        let push = drawer_layout(656.0, LayoutMode::TwoPane, true);
        assert_eq!(
            push,
            DrawerPlacement::Push { width: (656.0 * DRAWER_ZONE_SHARE).min(DRAWER_WIDTH) }
        );
        assert!(push.pushes_conversation());
        assert_eq!(conversation_width(656.0, push), 656.0 - push.width());
        // At the chat minimum the drawer is still a column.
        assert!(!drawer_overlays(CHAT_MIN_WIDTH));
        assert!(matches!(
            drawer_layout(CHAT_MIN_WIDTH, LayoutMode::TwoPane, true),
            DrawerPlacement::Push { .. }
        ));
        // One point under the minimum it overlays, list intact.
        assert!(drawer_overlays(CHAT_MIN_WIDTH - 1.0));
        let overlay = drawer_layout(500.0, LayoutMode::TwoPane, true);
        assert!(matches!(overlay, DrawerPlacement::Overlay { .. }));
        assert_eq!(conversation_width(500.0, overlay), 500.0);
        // Wide zone caps at the full drawer width.
        assert_eq!(drawer_layout(1200.0, LayoutMode::TwoPane, true).width(), DRAWER_WIDTH);
        // Single-pane: the drawer is the only screen.
        let full = drawer_layout(405.0, LayoutMode::Portrait, true);
        assert_eq!(full, DrawerPlacement::FullScreen { width: 405.0 });
        assert_eq!(conversation_width(405.0, full), 0.0);
        // Closed takes no width in any band.
        assert_eq!(drawer_layout(656.0, LayoutMode::TwoPane, false), DrawerPlacement::Closed);
    }

    // -- Shortcuts -----------------------------------------------------------

    #[test]
    fn registry_is_consistent_and_complete() {
        assert_eq!(SHORTCUTS.len(), 26);
        let mut ids = HashSet::new();
        let mut chords = HashSet::new();
        let mut actions_seen = HashSet::new();
        for s in SHORTCUTS {
            assert!(ids.insert(s.id), "duplicate id {}", s.id);
            assert!(
                chords.insert((s.keystroke, s.context)),
                "duplicate chord {} in {}",
                s.keystroke,
                s.context
            );
            assert!(actions_seen.insert(s.action), "duplicate action {:?}", s.action);
            assert_eq!(shortcut_for(s.action), Some(s));
            // Calls rows bind under the call context, the rest
            // under the workspace.
            match s.section {
                ShortcutSection::Main => assert_eq!(s.context, CONTEXT_WORKSPACE),
                ShortcutSection::Calls => assert_eq!(s.context, CONTEXT_CALL),
            }
        }
        assert_eq!(key_bindings().len(), SHORTCUTS.len());
    }

    #[test]
    fn shortcut_gate_order() {
        let open = ShortcutGate::default();
        assert_eq!(open.decision(ShortcutAction::NewChat), ShortcutDecision::Run);
        let locked = ShortcutGate { locked: true, ..open };
        assert_eq!(locked.decision(ShortcutAction::CloseChat), ShortcutDecision::Suppress);
        let modal = ShortcutGate { modal_open: true, ..open };
        assert_eq!(modal.decision(ShortcutAction::NewChat), ShortcutDecision::Suppress);
        let dialog = ShortcutGate { shortcuts_dialog_open: true, ..open };
        assert_eq!(
            dialog.decision(ShortcutAction::CloseChat),
            ShortcutDecision::CloseShortcutsDialog
        );
        assert_eq!(dialog.decision(ShortcutAction::NewChat), ShortcutDecision::Suppress);
        // Connect gate suppresses only screen switches.
        let gate = ShortcutGate { connect_gate: true, ..open };
        assert_eq!(gate.decision(ShortcutAction::FocusSearch), ShortcutDecision::Suppress);
        assert_eq!(gate.decision(ShortcutAction::OpenSettings), ShortcutDecision::Suppress);
        assert_eq!(gate.decision(ShortcutAction::NewGroup), ShortcutDecision::Suppress);
        assert_eq!(gate.decision(ShortcutAction::NewChat), ShortcutDecision::Run);
        assert_eq!(gate.decision(ShortcutAction::BlockChat), ShortcutDecision::Run);
    }

    // -- Tray ----------------------------------------------------------------

    fn live_tray() -> TrayState {
        TrayState { enabled: true, hosted: true, ..TrayState::default() }
    }

    #[test]
    fn tray_title_and_menu() {
        let mut tray = live_tray();
        assert_eq!(tray.title(), "whatNext");
        tray.unread = 7;
        assert_eq!(tray.title(), "whatNext (7)");
        tray.unread = 12_345;
        assert_eq!(tray.title(), "whatNext (12K+)");
        let menu = tray.menu();
        assert_eq!(menu[0].action, TrayAction::Open);
        assert_eq!(menu[1].action, TrayAction::Quit);
        assert!(menu.iter().all(|item| item.enabled));
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1_000), "1K+");
        assert_eq!(format_count(2_500_000), "2M+");
    }

    #[test]
    fn tray_close_hide_verify_and_latch() {
        let mut tray = live_tray();
        assert_eq!(tray.decide_close(0), CloseDecision::HideToTray);
        tray.record_hide(0);
        assert!(tray.hidden());
        assert_eq!(tray.decide_close(10), CloseDecision::PassThrough);
        // Hosting disappears while hidden: come back.
        tray.hosted = false;
        assert!(tray.should_unhide());
        tray.hosted = true;
        assert_eq!(tray.apply(TrayAction::Open), TrayEffect::RaiseWindow);
        assert!(tray.window_visible);
        // A hide the platform ignored: still visible past the
        // grace, the next close proves it and quits for real.
        tray.record_hide(1_000);
        tray.window_visible = true;
        assert_eq!(tray.decide_close(1_500), CloseDecision::HideToTray);
        assert_eq!(tray.decide_close(2_500), CloseDecision::Quit);
        assert!(tray.hide_failed);
        // Latched: closes stay real for the rest of the run.
        assert_eq!(tray.decide_close(3_000), CloseDecision::Quit);
    }

    #[test]
    fn tray_quit_and_disabled_close_for_real() {
        let mut tray = live_tray();
        assert_eq!(tray.apply(TrayAction::Quit), TrayEffect::QuitApp);
        assert_eq!(tray.decide_close(0), CloseDecision::Quit);
        let mut off = TrayState::default();
        assert_eq!(off.decide_close(0), CloseDecision::Quit);
    }

    // -- Notifications -------------------------------------------------------

    fn req(chat_id: u64) -> NotifyRequest {
        NotifyRequest {
            chat_id,
            title: "Ada".to_owned(),
            kind: NotifyChatKind::Direct,
            muted: false,
            blocked: false,
            sender: None,
            body: "hello".to_owned(),
            locked: false,
            archived: false,
            mentions_me: false,
        }
    }

    fn strings() -> NotificationStrings<'static> {
        NotificationStrings {
            new_message: "New message",
            group_sender: |sender, title| format!("{sender} in {title}"),
            count_summary: |n| format!("{n} new messages"),
            overflow_summary: |m, c| format!("{m} new messages in {c} chats"),
        }
    }

    #[test]
    fn notification_gates() {
        let settings = NotifySettings::default();
        assert!(should_notify(settings, &req(1), false));
        // The category switches are the whole gate:
        // messages off silences direct chats and leaves
        // groups, calls and status to their own switches.
        let no_messages = NotifySettings { messages: false, ..settings };
        assert!(!should_notify(no_messages, &req(1), false));
        let mut group_req = req(2);
        group_req.kind = NotifyChatKind::Group;
        assert!(should_notify(no_messages, &group_req, false));
        assert!(should_notify_call(no_messages, false, false, false));
        assert!(!should_notify(settings, &req(1), true));
        let mut muted = req(1);
        muted.muted = true;
        assert!(!should_notify(settings, &muted, false));
        let mut group = req(2);
        group.kind = NotifyChatKind::Group;
        let no_groups = NotifySettings { groups: false, ..settings };
        assert!(!should_notify(no_groups, &group, false));
        assert!(conversation_on_screen(true, true, true, false));
        assert!(!conversation_on_screen(true, true, false, false));
        assert!(!conversation_on_screen(false, true, true, false));
        assert!(should_notify_call(settings, false, false, false));
        assert!(!should_notify_call(settings, false, false, true));
        // Status notifications rest off (the egui
        // default); the switch turns them on.
        assert!(!should_notify_status(settings, false, false, false));
        let status_on = NotifySettings { status: true, ..settings };
        assert!(should_notify_status(status_on, false, false, false));
        assert!(!should_notify_status(status_on, true, false, false));
        assert!(!should_notify_status(status_on, false, true, false));
        assert!(!should_notify_status(status_on, false, false, true));
        assert!(is_history(10, Some(20)));
        assert!(!is_history(20, Some(20)));
        assert!(is_history(10, None));
    }

    #[test]
    fn notification_preview_and_compose() {
        assert_eq!(preview_text("  a\n b\tc ").as_deref(), Some("a b c"));
        assert_eq!(preview_text("   "), None);
        let long = "x".repeat(200);
        let cut = preview_text(&long).unwrap();
        assert_eq!(cut.chars().count(), NOTIFICATION_PREVIEW_MAX_CHARS);
        assert!(cut.ends_with('\u{2026}'));
        // Preview rests off (the egui default); this
        // compose is the switched-on standing.
        let settings = NotifySettings { preview: true, ..NotifySettings::default() };
        let popup = compose_popup(settings, &req(9), strings());
        assert_eq!(popup.title, "Ada");
        assert_eq!(popup.body, "hello");
        assert_eq!(popup.tag, "whatnext-chat-9");
        assert_eq!(popup.chat_id, Some(9));
        // Preview off: the text never leaves the app.
        let quiet = NotifySettings { preview: false, ..settings };
        assert_eq!(compose_popup(quiet, &req(9), strings()).body, "New message");
        // Locked: nothing identifies the chat, tag included.
        let mut locked = req(9);
        locked.locked = true;
        let popup = compose_popup(settings, &locked, strings());
        assert_eq!(popup.title, "whatNext");
        assert_eq!(popup.tag, "whatnext-locked");
        assert_eq!(popup.chat_id, None);
        // Group sender rides in the heading.
        let mut group = req(3);
        group.kind = NotifyChatKind::Group;
        group.title = "Team".to_owned();
        group.sender = Some("Bo".to_owned());
        assert_eq!(compose_popup(settings, &group, strings()).title, "Bo in Team");
    }

    #[test]
    fn notification_plan_coalesces_and_caps() {
        let settings = NotifySettings::default();
        let mut archived = req(5);
        archived.archived = true;
        let requests = vec![req(1), req(1), req(2), archived, req(3), req(4)];
        let popups = plan_popups(settings, &requests, None, strings());
        // Chat 1 coalesces, archived stays silent, the tail
        // past the cap folds into one overflow summary.
        assert_eq!(popups.len(), MAX_POPUPS_PER_DRAIN);
        assert_eq!(popups[0].body, "2 new messages");
        assert_eq!(popups[2].tag, "whatnext-overflow");
        assert_eq!(popups[2].body, "2 new messages in 2 chats");
        // An archived mention still notifies.
        let mut mention = req(5);
        mention.archived = true;
        mention.mentions_me = true;
        assert_eq!(plan_popups(settings, &[mention], None, strings()).len(), 1);
        // The looked-at chat never contributes.
        assert!(plan_popups(settings, &[req(1)], Some(1), strings()).is_empty());
        // Queue drains once.
        let mut state = NotificationState::new();
        state.queue(req(1));
        assert_eq!(state.pending(), 1);
        assert_eq!(state.drain(settings, None, strings()).len(), 1);
        assert_eq!(state.pending(), 0);
    }

    // -- Deep links ----------------------------------------------------------

    #[test]
    fn deep_link_parse_fails_closed() {
        assert_eq!(
            parse_link("whatNext://chat/12345@s.whatsapp.net"),
            Some(LinkAction::OpenChat { jid: "12345@s.whatsapp.net".to_owned() })
        );
        assert_eq!(
            parse_link("whatnext://chat/12345%40g.us"),
            Some(LinkAction::OpenChat { jid: "12345@g.us".to_owned() })
        );
        assert_eq!(
            parse_link("whatNext://join/AbCdEfGh12345678"),
            Some(LinkAction::JoinGroup { code: "AbCdEfGh12345678".to_owned() })
        );
        assert_eq!(
            parse_link("https://chat.whatsapp.com/AbCdEfGh12345678"),
            Some(LinkAction::JoinGroup { code: "AbCdEfGh12345678".to_owned() })
        );
        for bad in [
            "",
            "whatNext://chat/12345@s.whatsapp.net?x=1",
            "whatNext://chat/12345@s.whatsapp.net#frag",
            "whatNext://evil/12345@s.whatsapp.net",
            "whatNext://chat/not-a-jid",
            "whatNext://chat/12345@evil.example",
            "whatNext://join/short",
            "whatNext://join/AbCdEfGh12345678/extra",
            "https://chat.whatsapp.com/AbCdEfGh12345678/extra",
            "whatNext://user@chat/12345@s.whatsapp.net",
            "whatNext://chat:443/12345@s.whatsapp.net",
            "other://chat/12345@s.whatsapp.net",
            "whatNext://chat/12345 @s.whatsapp.net",
        ] {
            assert_eq!(parse_link(bad), None, "{bad}");
        }
        assert_eq!(parse_link(&"x".repeat(MAX_LINK_LEN + 1)), None);
    }

    #[test]
    fn pending_link_holds_until_linked() {
        let mut slot = None;
        capture_link_arg(&mut slot, "--flag");
        assert!(slot.is_none());
        capture_link_arg(&mut slot, "whatNext://join/AbCdEfGh12345678");
        capture_link_arg(&mut slot, "whatNext://join/ZzYyXxWw98765432");
        assert_eq!(slot.as_deref(), Some("whatNext://join/AbCdEfGh12345678"));
        let mut pending = PendingLink::new();
        assert!(!pending.hold("nonsense"));
        assert!(pending.hold(slot.as_deref().unwrap()));
        assert_eq!(pending.take_when_linked(false), None);
        assert!(pending.is_held());
        assert!(matches!(pending.take_when_linked(true), Some(LinkAction::JoinGroup { .. })));
        assert!(!pending.is_held());
        assert!(pending.hold("whatNext://join/AbCdEfGh12345678"));
        pending.discard();
        assert_eq!(pending.take_when_linked(true), None);
    }

    // -- Autostart -----------------------------------------------------------

    #[test]
    fn autostart_reconcile_and_revert() {
        let mut state = AutostartState::default();
        assert_eq!(state.reconcile(), AutostartReconcile::None);
        assert_eq!(state.set_desired(true), AutostartReconcile::Register);
        state.record_success();
        assert_eq!(state.reconcile(), AutostartReconcile::None);
        assert_eq!(state.set_desired(false), AutostartReconcile::Unregister);
        // A failed user toggle reverts to the registered state.
        state.record_failure("denied".to_owned(), true);
        assert!(state.desired);
        assert_eq!(state.last_error.as_deref(), Some("denied"));
        // A failed silent reconcile keeps the setting.
        let mut silent =
            AutostartState { desired: true, registered: Some(false), last_error: None };
        silent.record_failure("io".to_owned(), false);
        assert!(silent.desired);
    }

    #[test]
    fn autostart_entry_texts() {
        let plain = linux_autostart_entry(&PathBuf::from("/home/user/whatNext"));
        assert!(plain.contains("Exec=/home/user/whatNext\n"));
        assert!(plain.contains("X-GNOME-Autostart-enabled=true\n"));
        let spaced = linux_autostart_entry(&PathBuf::from("/home/user/My Apps/whatNext"));
        assert!(spaced.contains("Exec=\"/home/user/My Apps/whatNext\"\n"));
        let percent = linux_autostart_entry(&PathBuf::from("/home/user/100%/whatNext"));
        assert!(percent.contains("Exec=/home/user/100%%/whatNext\n"));
        assert_eq!(
            windows_run_value(&PathBuf::from("C:\\My Apps\\whatNext.exe")),
            "\"C:\\My Apps\\whatNext.exe\""
        );
        let plist = macos_launch_agent_plist(&PathBuf::from("/Applications/whatNext.app"));
        assert!(plist.contains("<string>dev.rifan.whatNext</string>"));
        assert!(plist.contains("<true/>"));
    }

    #[test]
    fn desktop_entry_and_protocol_command_texts() {
        let entry = linux_desktop_entry(&PathBuf::from("/home/user/whatNext-gpui"));
        assert!(entry.contains("Exec=/home/user/whatNext-gpui %u\n"));
        assert!(entry.contains("MimeType=x-scheme-handler/whatNext;\n"));
        assert!(entry.contains("Icon=whatNext\n"));
        assert!(entry.contains("StartupWMClass=whatNext\n"));
        // A spaced path stays one Exec argument, the quoting
        // the autostart entry already proves.
        let spaced = linux_desktop_entry(&PathBuf::from("/home/user/My Apps/whatNext-gpui"));
        assert!(spaced.contains("Exec=\"/home/user/My Apps/whatNext-gpui\" %u\n"));
        assert_eq!(
            windows_open_command(&PathBuf::from("C:\\My Apps\\whatNext.exe")),
            "\"C:\\My Apps\\whatNext.exe\" \"%1\""
        );
    }

    // -- Updates -------------------------------------------------------------

    #[test]
    fn update_click_rule_and_auto_check() {
        assert_eq!(update_click(&UpdatePhase::Idle), UpdateClick::CheckInBackground);
        assert_eq!(update_click(&UpdatePhase::Checking), UpdateClick::ReportBusy);
        assert_eq!(update_click(&UpdatePhase::Available), UpdateClick::ShowDialog);
        assert_eq!(update_click(&UpdatePhase::Ready), UpdateClick::ShowDialog);
        let failed = UpdatePhase::Failed(UpdateFailure::new(UpdateErrorKind::Network, "offline"));
        assert_eq!(update_click(&failed), UpdateClick::CheckInBackground);
        assert!(auto_check_due(true, 0, AUTO_CHECK_INTERVAL_SECS));
        assert!(!auto_check_due(true, 0, AUTO_CHECK_INTERVAL_SECS - 1));
        assert!(!auto_check_due(false, 0, u64::MAX));
        assert_eq!(progress_fraction(1, 0), None);
        assert_eq!(progress_fraction(3, 2), Some(1.0));
    }

    #[test]
    fn update_state_machine_refuses_stale_steps() {
        let mut update = UpdateState::default();
        assert!(!update.start_download(10));
        assert!(update.start_check());
        assert!(!update.start_check());
        assert!(update.check_completed(Some("0.3.0".to_owned()), 100));
        assert_eq!(update.phase, UpdatePhase::Available);
        assert_eq!(update.last_check_unix, 100);
        assert!(update.start_download(200));
        update.record_progress(50);
        update.record_progress(10);
        assert_eq!(update.received_bytes, 50);
        assert_eq!(update.fraction(), Some(0.25));
        assert!(update.download_completed());
        assert!(update.can_restart());
        // A staged update does not re-check or fail backwards.
        assert!(!update.start_check());
        assert!(!update.fail(UpdateFailure::new(UpdateErrorKind::Io, "late")));
        assert_eq!(update.phase, UpdatePhase::Ready);
        // Failure from a running step keeps the offer named.
        let mut retry = UpdateState::default();
        assert!(retry.start_check());
        assert!(retry.check_completed(Some("0.3.0".to_owned()), 0));
        assert!(retry.start_download(10));
        assert!(retry.fail(UpdateFailure::new(UpdateErrorKind::Checksum, "mismatch")));
        assert_eq!(retry.offered_version.as_deref(), Some("0.3.0"));
        assert!(retry.start_check());
        assert!(retry.check_completed(None, 200));
        assert_eq!(retry.phase, UpdatePhase::UpToDate);
        assert_eq!(retry.offered_version, None);
    }

    // -- Crash and bug reports ----------------------------------------------

    fn crash_report(message: &str, at_unix: i64) -> core::crash::CrashReport {
        let mut report = core::crash::CrashReport::capture(
            "0.2.0",
            message.to_owned(),
            None,
            "backtrace line".to_owned(),
        );
        report.timestamp_unix = at_unix;
        report
    }

    #[test]
    fn bug_log_dedupes_reopens_and_caps() {
        let mut log = BugLog::new();
        log.log_error("send failed", Severity::Medium, 10);
        log.log_error("send failed", Severity::Medium, 20);
        assert_eq!(log.entries().len(), 1);
        assert_eq!(log.entries()[0].count, 2);
        assert_eq!(log.entries()[0].last_unix, 20);
        assert_eq!(log.unseen_count(), 1);
        log.mark_opened();
        assert_eq!(log.unseen_count(), 0);
        // Fixed, then seen again: a regression reopens it.
        log.set_state(0, IssueState::Fixed, Some("0.3.0".to_owned()));
        assert_eq!(log.entries()[0].fixed_in.as_deref(), Some("0.3.0"));
        log.log_error("send failed", Severity::Medium, 30);
        assert_eq!(log.entries()[0].state, IssueState::New);
        assert_eq!(log.entries()[0].fixed_in, None);
        // Fifth sighting bumps severity.
        log.log_error("send failed", Severity::Medium, 40);
        log.log_error("send failed", Severity::Medium, 50);
        assert_eq!(log.entries()[0].count, 5);
        assert_eq!(log.entries()[0].severity, Severity::High);
        // Crash loads once, critical, and never twice.
        log.load_crash_once(Some(crash_report("panic in sync", 5)));
        log.load_crash_once(Some(crash_report("another panic", 6)));
        assert_eq!(log.entries()[0].kind, BugKind::Crash);
        assert_eq!(log.entries()[0].severity, Severity::Critical);
        assert_eq!(log.summary_counts(), (2, 2, 1));
        assert_eq!(log.visible_indices(IssueFilter::New), vec![0, 1]);
        // The report rides the entry, and dismissing it
        // hands back its timestamp so the caller records
        // the dismissal on disk; a plain entry and an
        // index naming nothing hand back nothing.
        assert_eq!(log.entries()[0].crash.as_ref().map(|r| r.timestamp_unix), Some(5));
        assert_eq!(log.dismiss(0), Some(5));
        assert_eq!(log.entries().len(), 1);
        assert_eq!(log.dismiss(0), None);
        assert_eq!(log.dismiss(99), None);
        // The cap drops the oldest entries.
        let mut storm = BugLog::new();
        for i in 0..(MAX_BUG_ENTRIES + 10) {
            storm.log_error(&format!("failure {i}"), Severity::Low, i as i64);
        }
        assert_eq!(storm.entries().len(), MAX_BUG_ENTRIES);
        assert_eq!(storm.entries()[0].message, format!("failure {}", MAX_BUG_ENTRIES + 9));
    }

    #[test]
    fn bug_bundle_is_github_ready_scrubbed_and_exports_to_a_file() {
        let mut log = BugLog::new();
        log.log_error(
            "Send to 6281234567890@s.whatsapp.net failed token=zzz999888",
            Severity::High,
            10,
        );
        log.load_crash_once(Some(crash_report("panic in sync", 5)));
        let bundle =
            log.bundle_markdown("0.2.0", &[0, 1], &core::error_report::SessionSummary::demo());
        assert!(bundle.contains("# whatNext bug report bundle"), "{bundle}");
        assert!(bundle.contains("2 issue(s), 1 critical"), "{bundle}");
        assert!(bundle.contains("| Fingerprint |"), "{bundle}");
        assert!(bundle.contains("| Severity | critical |"), "{bundle}");
        assert!(bundle.contains("| Occurrences | 1 |"), "{bundle}");
        // The crash section fences the full report, the
        // egui bundle, not the summary line alone.
        assert!(bundle.contains("crash report"), "{bundle}");
        assert!(bundle.contains("backtrace line"), "{bundle}");
        assert!(!bundle.contains("6281234567890"), "identifier leaked: {bundle}");
        assert!(!bundle.contains("@s.whatsapp.net"), "JID leaked: {bundle}");
        assert!(!bundle.contains("zzz999888"), "secret leaked: {bundle}");
        // The fingerprint is stable for the same issue
        // and differs for another.
        let mut again = BugLog::new();
        again.log_error(
            "Send to 6281234567890@s.whatsapp.net failed token=zzz999888",
            Severity::Low,
            99,
        );
        assert_eq!(again.entries()[0].fingerprint(), log.entries()[1].fingerprint());
        assert_ne!(again.entries()[0].fingerprint(), log.entries()[0].fingerprint());
        // Export writes the same bundle to a real file
        // under bug-reports/, owner-only on Unix.
        let dir =
            std::env::temp_dir().join(format!("whatnext-gpui-bug-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = export_bug_bundle(&bundle, &dir, 1_700_000_000).unwrap();
        assert_eq!(path, dir.join("bug-reports").join("whatnext-bug-bundle-1700000000.md"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), bundle);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "the bundle file is owner-only");
        }
        let _ = std::fs::remove_dir_all(&dir);
        // An empty log bundles as the header alone, the
        // egui empty bundle; the actions over it stand
        // disabled in both shells.
        let empty = BugLog::new().bundle_markdown(
            "0.2.0",
            &[],
            &core::error_report::SessionSummary::demo(),
        );
        assert!(empty.contains("0 issue(s), 0 critical"), "{empty}");
        assert!(!empty.contains("## "), "{empty}");
    }

    #[test]
    fn debug_logging_follows_the_flag_or_the_persisted_choice_and_prunes_old_logs() {
        // The egui launch rule: either spelling alone
        // turns debug logging on, neither leaves it off.
        assert!(debug_logging_enabled(true, false));
        assert!(debug_logging_enabled(false, true));
        assert!(debug_logging_enabled(true, true));
        assert!(!debug_logging_enabled(false, false));
        // The startup prune keeps the seven newest daily
        // logs and never touches the bundle zip beside
        // them.
        let dir =
            std::env::temp_dir().join(format!("whatnext-gpui-debug-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // The rolling appender names each daily file
        // with the date as the extension.
        for day in 1..=10 {
            std::fs::write(dir.join(format!("whatNext-debug.log.2026-12-{day:02}")), "x").unwrap();
        }
        std::fs::write(dir.join("whatNext-debug-bundle.zip"), "x").unwrap();
        prune_debug_logs(&dir);
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left.len(), DEBUG_LOG_KEEP + 1, "{left:?}");
        assert!(left.iter().any(|name| name == "whatNext-debug-bundle.zip"));
        assert!(!left.iter().any(|name| name.contains("2026-12-03")), "{left:?}");
        assert!(left.iter().any(|name| name.contains("2026-12-04")), "{left:?}");
        let _ = std::fs::remove_dir_all(&dir);
        // An unreadable folder prunes nothing and never
        // fails the launch.
        prune_debug_logs(&dir);
    }

    #[test]
    fn bug_expansion_follows_its_entry_and_crash_dismissal_names_its_report() {
        // The expanded detail collapses with its own
        // entry, shifts up with an entry below a removal,
        // and stands over a removal below it.
        assert_eq!(bug_expanded_after_removal(Some(1), 1), None);
        assert_eq!(bug_expanded_after_removal(Some(2), 0), Some(1));
        assert_eq!(bug_expanded_after_removal(Some(0), 2), Some(0));
        assert_eq!(bug_expanded_after_removal(None, 0), None);
        // Dismissing by fingerprint settles only that
        // crash and names its report for the disk marker;
        // a worker crash carries no report to settle.
        let mut log = BugLog::new();
        log.load_crash_once(Some(crash_report("panic in sync", 5)));
        let fingerprint = log.entries()[0].fingerprint();
        assert_eq!(log.dismiss_crash("0000000000000000"), None);
        assert_eq!(log.entries().len(), 1);
        assert_eq!(log.dismiss_crash(&fingerprint), Some(5));
        assert!(log.entries().is_empty());
        let worker = log.log_crash("worker died", 9);
        assert_eq!(log.dismiss_crash(&worker), None);
        assert!(log.entries().is_empty());
    }

    #[test]
    fn bug_bundle_carries_only_the_visible_entries() {
        // Three entries stand, newest first: gamma, beta,
        // alpha. A filter or a query hiding part of the log
        // hides it from the bundle too, the egui visible
        // set rule; only clear-all answers for the whole
        // log.
        let mut log = BugLog::new();
        log.log_error("alpha send failed", Severity::Medium, 10);
        log.log_error("beta sync failed", Severity::Critical, 20);
        log.log_error("gamma send failed", Severity::High, 30);
        // The Fixed filter shows one of the three.
        log.set_state(1, IssueState::Fixed, Some("0.3.0".to_owned()));
        let visible = log.visible_indices_matching(IssueFilter::Fixed, "");
        assert_eq!(visible, vec![1]);
        let bundle =
            log.bundle_markdown("0.2.0", &visible, &core::error_report::SessionSummary::demo());
        assert!(bundle.contains("1 issue(s), 1 critical"), "{bundle}");
        assert!(bundle.contains("beta sync failed"), "{bundle}");
        assert!(!bundle.contains("alpha send failed"), "hidden entry bundled: {bundle}");
        assert!(!bundle.contains("gamma send failed"), "hidden entry bundled: {bundle}");
        // The query shows two of the three, trimmed and
        // case-insensitively, and the header counts those
        // two alone.
        let visible = log.visible_indices_matching(IssueFilter::All, " SEND ");
        assert_eq!(visible, vec![0, 2]);
        let bundle =
            log.bundle_markdown("0.2.0", &visible, &core::error_report::SessionSummary::demo());
        assert!(bundle.contains("2 issue(s), 0 critical"), "{bundle}");
        assert!(bundle.contains("alpha send failed"), "{bundle}");
        assert!(bundle.contains("gamma send failed"), "{bundle}");
        assert!(!bundle.contains("beta sync failed"), "hidden entry bundled: {bundle}");
        // Filter and query compose: the fixed entry does
        // not match the query, so nothing stands visible
        // and the bundle stands empty rather than falling
        // back to the whole log.
        let visible = log.visible_indices_matching(IssueFilter::Fixed, "send");
        assert!(visible.is_empty());
        let bundle =
            log.bundle_markdown("0.2.0", &visible, &core::error_report::SessionSummary::demo());
        assert!(bundle.contains("0 issue(s), 0 critical"), "{bundle}");
        assert!(!bundle.contains("## "), "empty bundle carries a section: {bundle}");
        // An index naming no entry is skipped, never a
        // panic and never a stand-in entry.
        let bundle =
            log.bundle_markdown("0.2.0", &[1, 99], &core::error_report::SessionSummary::demo());
        assert!(bundle.contains("1 issue(s), 1 critical"), "{bundle}");
        assert!(bundle.contains("beta sync failed"), "{bundle}");
        // Clear-all still empties the whole log, hidden
        // entries included.
        log.clear();
        assert!(log.entries().is_empty());
    }

    #[test]
    fn bug_close_marks_new_seen_and_severity_cycles() {
        let mut log = BugLog::new();
        log.log_error("alpha send failed", Severity::Low, 10);
        log.log_error("beta sync failed", Severity::Critical, 20);
        log.set_state(0, IssueState::Reported, None);
        // Closing settles only the New entries, the egui
        // rule; a reported issue keeps its state.
        log.mark_seen();
        assert_eq!(log.entries()[0].state, IssueState::Reported);
        assert_eq!(log.entries()[1].state, IssueState::Seen);
        assert_eq!(log.summary_counts(), (2, 0, 1));
        assert_eq!(log.unseen_count(), 0);
        // The severity chip cycles and wraps.
        log.cycle_severity(1);
        assert_eq!(log.entries()[1].severity, Severity::Medium);
        log.cycle_severity(0);
        assert_eq!(log.entries()[0].severity, Severity::Low, "critical wraps to low");
        log.cycle_severity(99);
    }

    #[test]
    fn bug_issue_state_severity_and_fixed_version_persist_by_fingerprint() {
        // The egui persistence rule over the shared store:
        // state, severity and the fixed version survive a
        // restart keyed by fingerprint, a recurrence after
        // the fix reopens and persists the reopen, and the
        // seen-on-close state stands on the next start.
        let dir =
            std::env::temp_dir().join(format!("whatnext-gpui-bug-issues-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("bug-issues.json");
        let mut log = BugLog::with_store(path.clone());
        log.log_error(
            "The message was not sent.",
            derive_error_severity("The message was not sent."),
            10,
        );
        assert_eq!(log.entries()[0].severity, Severity::High, "send failures are high");
        log.cycle_severity(0);
        assert_eq!(log.entries()[0].severity, Severity::Critical);
        log.set_state(0, IssueState::Fixed, Some("0.3.0".to_owned()));
        // The store carries the egui JSON shape under the
        // egui fingerprint, owner-only on Unix.
        let text = std::fs::read_to_string(&path).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let saved = &value[log.entries()[0].fingerprint()];
        assert_eq!(saved["state"], "fixed");
        assert_eq!(saved["fixed_in"], "0.3.0");
        assert_eq!(saved["severity"], "critical");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "the issue store is owner-only");
        }
        // A fresh log over the same store restores the
        // severity, and the recurrence reopens the fixed
        // issue instead of standing fixed.
        let mut reopened = BugLog::with_store(path.clone());
        reopened.log_error("The message was not sent.", Severity::High, 20);
        assert_eq!(reopened.entries()[0].state, IssueState::New, "recurrence reopens");
        assert_eq!(reopened.entries()[0].fixed_in, None);
        assert_eq!(reopened.entries()[0].severity, Severity::Critical, "severity persisted");
        // Closing marks it seen and that persists too: the
        // next start reads Seen, not New.
        reopened.mark_seen();
        let mut next = BugLog::with_store(path.clone());
        next.log_error("The message was not sent.", Severity::High, 30);
        assert_eq!(next.entries()[0].state, IssueState::Seen, "seen persisted");
        assert_eq!(next.entries()[0].severity, Severity::Critical);
        // A reported state and its cleared fixed version
        // persist the same way.
        next.set_state(0, IssueState::Reported, Some("9.9.9".to_owned()));
        let mut reported = BugLog::with_store(path);
        reported.log_error("The message was not sent.", Severity::High, 40);
        assert_eq!(reported.entries()[0].state, IssueState::Reported);
        assert_eq!(reported.entries()[0].fixed_in, None);
        let _ = std::fs::remove_dir_all(&dir);
        // Severity derivation keeps the egui ranking and
        // check order: an export of an image is an export,
        // a refused group request is medium, the rest low.
        assert_eq!(derive_error_severity("Sync failed."), Severity::High);
        assert_eq!(derive_error_severity("The call dropped."), Severity::High);
        assert_eq!(derive_error_severity("Group update refused: admin only."), Severity::Medium);
        assert_eq!(derive_error_severity("Export failed: disk full."), Severity::Medium);
        assert_eq!(derive_error_severity("Export of the image failed."), Severity::Low);
        assert_eq!(derive_error_severity("Something odd happened."), Severity::Low);
    }

    #[test]
    fn bug_search_matches_words_state_and_severity() {
        let mut log = BugLog::new();
        log.log_error("alpha send failed", Severity::Medium, 10);
        log.load_crash_once(Some(crash_report("panic in sync", 5)));
        // Words match in any order, and the state,
        // severity and kind words the egui haystack
        // carries match too.
        assert_eq!(log.visible_indices_matching(IssueFilter::All, "failed alpha"), vec![1]);
        assert_eq!(log.visible_indices_matching(IssueFilter::All, "critical crash"), vec![0]);
        assert_eq!(log.visible_indices_matching(IssueFilter::All, "new medium"), vec![1]);
        assert!(log.visible_indices_matching(IssueFilter::All, "alpha critical").is_empty());
        // The single-issue markdown is the bundle section
        // without the bundle header, scrubbed the same.
        let markdown = log
            .issue_markdown(1, "0.2.0", &core::error_report::SessionSummary::demo())
            .expect("the entry stands");
        assert!(markdown.starts_with("## alpha send failed"), "{markdown}");
        assert!(markdown.contains("| Severity | medium |"), "{markdown}");
        assert!(!markdown.contains("# whatNext bug report bundle"), "{markdown}");
        assert_eq!(
            log.issue_markdown(99, "0.2.0", &core::error_report::SessionSummary::demo()),
            None
        );
    }

    #[test]
    fn bug_export_issue_url_and_severity_filter_match_egui() {
        // PARITY: the export format, the issue URL
        // parameters and the search filter against the
        // egui bug center. Three entries stand newest
        // first, areas interleaved: export, sync, export.
        let session = core::error_report::SessionSummary::new("live", true, "synced");
        let mut log = BugLog::new();
        log.log_error("Export of the oldest chat failed.", Severity::Low, 10);
        log.log_error("Sync failed.", Severity::High, 20);
        log.log_error("Export of the newest chat failed.", Severity::Medium, 30);
        // A repeat dedupes with its sighting window.
        log.log_error("Export of the newest chat failed.", Severity::Medium, 40);
        assert_eq!(log.entries()[0].count, 2);
        // Export: the egui header alone (no version line
        // of its own), sections grouped by area in
        // first-appearance order, so the two export
        // sections stand together ahead of sync, and each
        // section carries the egui field table with the
        // full core report fenced under it.
        let bundle = log.bundle_markdown("0.2.0", &[0, 1, 2], &session);
        assert!(
            bundle.starts_with(
                "# whatNext bug report bundle\n\n3 issue(s), 0 critical. Generated locally; \
                 reports contain no phone numbers, chat identifiers, message contents, or \
                 contact names. Please check once more before submitting.\n\n## "
            ),
            "{bundle}"
        );
        let newest = bundle.find("## Export of the newest").unwrap();
        let oldest = bundle.find("## Export of the oldest").unwrap();
        let sync = bundle.find("## Sync failed.").unwrap();
        assert!(newest < oldest && oldest < sync, "grouped order: {bundle}");
        assert!(bundle.contains("| Group | export |"), "{bundle}");
        assert!(bundle.contains("| Origin | export |"), "{bundle}");
        assert!(bundle.contains("| Group | sync |"), "{bundle}");
        assert!(!bundle.contains("| Kind |"), "{bundle}");
        assert!(!bundle.contains("First seen (unix)"), "{bundle}");
        // The fence is the auditable report: area context,
        // occurrences with the sighting window, version,
        // session and the privacy note.
        assert!(bundle.contains("whatNext error report"), "{bundle}");
        assert!(bundle.contains("Where: Export"), "{bundle}");
        assert!(bundle.contains("Details: none"), "{bundle}");
        assert!(bundle.contains("Occurrences: 2 (first unix 30, last unix 40)"), "{bundle}");
        assert!(bundle.contains("App version: 0.2.0"), "{bundle}");
        assert!(bundle.contains("Session: mode=live, connected=yes, sync=synced"), "{bundle}");
        // Issue URL: the core report URL, title and body
        // parameters only, no template parameter, the
        // title the egui `Error:` shape and the body the
        // same report text the fence carries.
        let url = log.entries()[0].issue_url("0.2.0", &session);
        assert!(
            url.starts_with(
                "https://github.com/t3z4/whatNext/issues/new?title=Error%3A%20Export%20of%20the%20newest%20chat%20failed.&body="
            ),
            "{url}"
        );
        assert!(!url.contains("template="), "{url}");
        assert!(url.contains("whatNext%20error%20report"), "{url}");
        assert!(url.contains("Where%3A%20Export"), "{url}");
        assert!(url.contains("Occurrences%3A%202"), "{url}");
        // A long message truncates in the title at the
        // core cap instead of riding whole.
        let mut long = BugLog::new();
        long.log_error(&"x".repeat(200), Severity::Low, 10);
        let url = long.entries()[0].issue_url("0.2.0", &session);
        assert!(url.contains(&format!("title=Error%3A%20{}...", "x".repeat(120))), "{url}");
        // A crash entry keeps its templated issue URL.
        let mut crashed = BugLog::new();
        crashed.load_crash_once(Some(crash_report("panic in sync", 5)));
        let url = crashed.entries()[0].issue_url("0.2.0", &session);
        assert!(url.contains("template=crash-report.md"), "{url}");
        assert!(url.contains("title=Crash%3A%20"), "{url}");
        // Severity, area and cause filter words: the
        // egui haystack carries the derived area and
        // cause beside state and severity, so a word the
        // message never names still filters, composing
        // with the state filter.
        let mut log = BugLog::new();
        log.log_error("Could not save the pasted image: disk full", Severity::Medium, 10);
        log.log_error("The message was not sent.", Severity::High, 20);
        assert_eq!(log.visible_indices_matching(IssueFilter::All, "media storage"), vec![1]);
        assert_eq!(log.visible_indices_matching(IssueFilter::All, "messagesend send"), vec![0]);
        assert_eq!(log.visible_indices_matching(IssueFilter::All, "high new"), vec![0]);
        assert!(log.visible_indices_matching(IssueFilter::Fixed, "high").is_empty());
        // The kind word is not in the egui haystack: an
        // entry whose message lacks it does not match.
        assert!(log.visible_indices_matching(IssueFilter::All, "error").is_empty());
    }

    #[test]
    fn bug_session_summary_sync_state_matches_egui() {
        // PARITY: the session summary a bug report
        // carries, the egui `error_session_summary` over
        // its syncing and synced_once pair. Linking alone
        // never reads synced, a drop keeps the latch the
        // session earned, and an interruption or a long
        // quiet never latches.
        let t0 = std::time::Instant::now();
        let at = |secs: u64| t0 + std::time::Duration::from_secs(secs);
        let words = |tracker: &BugSyncTracker, demo: bool, linked: bool, secs: u64| {
            let summary = tracker.summary(demo, linked, at(secs));
            (summary.mode, summary.connected, summary.sync_state)
        };
        let mut tracker = BugSyncTracker::default();
        // Demo stands alone whatever the tracker holds,
        // and a live shell with no session yet is not
        // connected and not synced.
        assert_eq!(
            words(&tracker, true, true, 0),
            ("demo".to_owned(), false, "not applicable".to_owned())
        );
        assert_eq!(
            words(&tracker, false, false, 0),
            ("live".to_owned(), false, "not synced".to_owned())
        );
        // The link came up and the catch-up is running:
        // connected, syncing, never a guessed synced.
        tracker.on_connected(t0);
        assert_eq!(
            words(&tracker, false, true, 1),
            ("live".to_owned(), true, "syncing".to_owned())
        );
        // Progress restamps the quiet window; past it the
        // episode ends without latching synced.
        tracker.on_sync_progress(at(100));
        assert_eq!(words(&tracker, false, true, 279).2, "syncing");
        assert_eq!(words(&tracker, false, true, 281).2, "not synced");
        // An interrupted drain holds the episode open and
        // still latches nothing, linked or dropped.
        tracker.on_sync_interrupted(at(300));
        assert_eq!(
            words(&tracker, false, false, 301),
            ("live".to_owned(), false, "syncing".to_owned())
        );
        // Only the real completion latches synced, and
        // the latch survives a drop.
        tracker.on_sync_completed();
        assert_eq!(
            words(&tracker, false, true, 302),
            ("live".to_owned(), true, "synced".to_owned())
        );
        assert_eq!(
            words(&tracker, false, false, 303),
            ("live".to_owned(), false, "synced".to_owned())
        );
        // A reconnect after the latch does not re-arm the
        // episode; a later progress report opens a fresh
        // one that reads syncing ahead of the latch.
        tracker.on_connected(at(400));
        assert_eq!(words(&tracker, false, true, 401).2, "synced");
        tracker.on_sync_progress(at(402));
        assert_eq!(words(&tracker, false, true, 403).2, "syncing");
        // App-state activity holds that episode open past
        // the first stamp, then the quiet fallback ends
        // it back at the earned latch.
        tracker.stamp_activity(at(500));
        assert_eq!(words(&tracker, false, true, 650).2, "syncing");
        assert_eq!(words(&tracker, false, true, 681).2, "synced");
        // The session ending clears the latch whole: the
        // next account earns its own first sync. A
        // completion landing before its connect latches
        // without the connect re-arming the episode.
        tracker.on_session_ended();
        assert_eq!(words(&tracker, false, false, 700).2, "not synced");
        tracker.on_sync_completed();
        tracker.on_connected(at(701));
        assert_eq!(words(&tracker, false, true, 702).2, "synced");
    }

    #[test]
    fn bug_origin_recording_matches_egui() {
        // PARITY: a failure raised with an exact origin,
        // the egui `Notice::error_detailed` entry, against
        // the same sentence raised bare. The one egui
        // production site is the bug bundle export
        // failure, so its origin stands here verbatim.
        let session = core::error_report::SessionSummary::new("live", true, "synced");
        let origin = || {
            core::error_report::ErrorOrigin::new(
                "bug_center",
                "export_bundle",
                "write failed",
                vec!["Permission denied (os error 13)".to_owned()],
            )
        };
        let mut log = BugLog::new();
        log.log_error("Could not export the bug bundle.", Severity::Low, 10);
        log.log_error_detailed(
            "Could not export the bug bundle.",
            Severity::Low,
            20,
            origin(),
            "Permission denied (os error 13)".to_owned(),
        );
        // Same message, different origin identity: two
        // entries, the detailed one newest, never folded
        // into the bare one.
        assert_eq!(log.entries().len(), 2);
        let detailed = &log.entries()[0];
        assert_eq!(detailed.origin.as_ref().map(|o| o.subsystem.as_str()), Some("bug_center"));
        assert_eq!(detailed.detail.as_deref(), Some("Permission denied (os error 13)"));
        assert_eq!(detailed.group_key(), "bug_center");
        assert_eq!(log.entries()[1].group_key(), "export");
        assert_ne!(detailed.fingerprint(), log.entries()[1].fingerprint());
        // A repeat of the detailed failure folds into its
        // entry with a count and a fresh last sighting.
        log.log_error_detailed(
            "Could not export the bug bundle.",
            Severity::Low,
            30,
            origin(),
            "Permission denied (os error 13)".to_owned(),
        );
        assert_eq!(log.entries().len(), 2);
        assert_eq!(log.entries()[0].count, 2);
        assert_eq!(log.entries()[0].last_unix, 30);
        // Search reaches the origin words the message
        // never names, and only the detailed entry.
        assert_eq!(
            log.visible_indices_matching(IssueFilter::All, "bug_center export_bundle"),
            vec![0]
        );
        // The bundle table and the fenced report carry
        // the origin, its cause chain and the source
        // detail; the bare entry keeps its group key in
        // the origin row and no origin line in its report.
        let bundle = log.bundle_markdown("0.2.0", &[0, 1], &session);
        assert!(bundle.contains("| Group | bug_center |"), "{bundle}");
        assert!(
            bundle.contains("| Origin | bug_center/export_bundle (write failed) |"),
            "{bundle}"
        );
        assert!(bundle.contains("Origin: bug_center/export_bundle (write failed)"), "{bundle}");
        assert!(bundle.contains("Cause chain:"), "{bundle}");
        assert!(bundle.contains("  1. Permission denied (os error 13)"), "{bundle}");
        assert!(bundle.contains("Details: Permission denied (os error 13)"), "{bundle}");
        assert!(bundle.contains("| Origin | export |"), "{bundle}");
        assert_eq!(bundle.matches("Origin: bug_center").count(), 1, "{bundle}");
        // The issue URL body carries the same origin.
        let url = log.entries()[0].issue_url("0.2.0", &session);
        assert!(url.contains("Origin%3A%20bug_center%2Fexport_bundle"), "{url}");
    }

    // -- Connect -------------------------------------------------------------

    #[test]
    fn connect_qr_gate_and_link_retires_secrets() {
        let mut connect = ConnectState::default();
        assert!(connect.gate_holds());
        assert!(!connect.can_show_qr());
        assert!(connect.qr_received("payload-1".to_owned()));
        assert!(connect.can_show_qr());
        // Rotation replaces the payload in place.
        assert!(connect.qr_received("payload-2".to_owned()));
        assert_eq!(connect.qr_payload.as_deref(), Some("payload-2"));
        connect.linked();
        assert!(!connect.gate_holds());
        assert!(!connect.can_show_qr());
        assert_eq!(connect.qr_payload, None);
        // A late payload never repaints over a linked session.
        assert!(!connect.qr_received("payload-3".to_owned()));
        assert!(!connect.restart_pairing());
        connect.logged_out();
        assert!(connect.restart_pairing());
        assert_eq!(connect.phase, ConnectPhase::Starting);
    }

    #[test]
    fn connect_passkey_flow() {
        let mut connect = ConnectState::default();
        assert!(connect.qr_received("payload".to_owned()));
        assert!(connect.passkey_required("{\"challenge\":\"x\"}".to_owned()));
        assert_eq!(connect.phase, ConnectPhase::PasskeyRequired);
        assert!(!connect.can_show_qr());
        assert_eq!(connect.qr_payload, None);
        assert!(!connect.can_confirm_passkey());
        connect.ceremony_running = true;
        assert!(connect.passkey_assertion_accepted("ABCD-1234".to_owned()));
        assert_eq!(connect.phase, ConnectPhase::PasskeyConfirm);
        assert!(connect.can_confirm_passkey());
        assert!(!connect.ceremony_running);
        connect.linked();
        assert_eq!(connect.passkey, None);
        // Failure retires the stage and settles the flow.
        let mut failed = ConnectState::default();
        assert!(failed.passkey_required("{}".to_owned()));
        failed.passkey_failed("no credential".to_owned());
        assert_eq!(failed.passkey, None);
        assert!(matches!(failed.phase, ConnectPhase::Failed(_)));
        assert!(failed.restart_pairing());
    }

    #[test]
    fn pair_code_tiles_fill_eight() {
        assert_eq!(pair_code_tiles(None), [None; 8]);
        let tiles = pair_code_tiles(Some("abcd-1234"));
        assert_eq!(
            tiles,
            [
                Some('A'),
                Some('B'),
                Some('C'),
                Some('D'),
                Some('1'),
                Some('2'),
                Some('3'),
                Some('4')
            ]
        );
        assert_eq!(pair_code_tiles(Some("AB"))[2], None);
    }

    // -- Facade --------------------------------------------------------------

    #[test]
    fn platform_resize_close_and_logout() {
        let mut platform = Platform::new(WindowSize::sanitized(1440.0, 900.0));
        assert_eq!(platform.mode, LayoutMode::TwoPane);
        platform.on_resize(405.0, 720.0);
        assert_eq!(platform.mode, LayoutMode::Portrait);
        platform.drawer_open = true;
        assert!(matches!(platform.drawer(), DrawerPlacement::FullScreen { .. }));
        platform.on_resize(1440.0, 900.0);
        assert!(matches!(platform.drawer(), DrawerPlacement::Push { .. }));
        // Close hides only with a live tray.
        assert_eq!(platform.on_close_request(0), CloseDecision::Quit);
        platform.tray = live_tray();
        assert_eq!(platform.on_close_request(0), CloseDecision::HideToTray);
        assert!(platform.tray.hidden());
        // Logout clears account-bound platform state.
        platform.notifications.queue(req(1));
        assert!(platform.pending_link.hold("whatNext://join/AbCdEfGh12345678"));
        platform.connect.linked();
        platform.connect.logging_out();
        assert_eq!(platform.connect.phase, ConnectPhase::LoggingOut);
        platform.on_logout();
        assert_eq!(platform.notifications.pending(), 0);
        assert!(!platform.pending_link.is_held());
        assert_eq!(platform.connect.phase, ConnectPhase::LoggedOut);
    }

    // -- Attach picker and drop ----------------------------------------------

    #[test]
    fn attach_kinds_follow_the_egui_extension_sets() {
        assert_eq!(attach_file_kind(Path::new("a.JPG")), AttachFileKind::Photo);
        assert_eq!(attach_file_kind(Path::new("a.webp")), AttachFileKind::Photo);
        assert_eq!(attach_file_kind(Path::new("a.gif")), AttachFileKind::Gif);
        assert_eq!(attach_file_kind(Path::new("a.MP4")), AttachFileKind::Video);
        assert_eq!(attach_file_kind(Path::new("a.opus")), AttachFileKind::Audio);
        assert_eq!(attach_file_kind(Path::new("a.pdf")), AttachFileKind::Document);
        assert_eq!(attach_file_kind(Path::new("noext")), AttachFileKind::Document);
    }

    #[test]
    fn attach_pick_shapes_match_the_egui_pickers() {
        assert!(AttachPick::PhotoVideo.prompt_options().multiple);
        assert!(!AttachPick::Document.prompt_options().multiple);
        assert!(AttachPick::Audio.prompt_options().multiple);
        for pick in [AttachPick::PhotoVideo, AttachPick::Document, AttachPick::Audio] {
            let options = pick.prompt_options();
            assert!(options.files && !options.directories);
        }
        assert!(AttachPick::PhotoVideo.accepts(AttachFileKind::Gif));
        assert!(!AttachPick::PhotoVideo.accepts(AttachFileKind::Document));
        assert!(AttachPick::Audio.accepts(AttachFileKind::Audio));
        assert!(!AttachPick::Audio.accepts(AttachFileKind::Photo));
        assert!(AttachPick::Drop.accepts(AttachFileKind::Document));
        // The picture pick is one image, never a set.
        assert!(!AttachPick::Picture.prompt_options().multiple);
        assert!(AttachPick::Picture.accepts(AttachFileKind::Photo));
        assert!(AttachPick::Picture.accepts(AttachFileKind::Gif));
        assert!(!AttachPick::Picture.accepts(AttachFileKind::Video));
        assert!(!AttachPick::Picture.accepts(AttachFileKind::Document));
    }

    #[test]
    fn classify_stages_refuses_and_names_every_file() {
        let dir = std::env::temp_dir().join(format!("gpui-attach-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let photo = dir.join("photo.png");
        let empty = dir.join("empty.png");
        let doc = dir.join("notes.pdf");
        std::fs::write(&photo, [1, 2, 3]).expect("photo");
        std::fs::write(&empty, []).expect("empty");
        std::fs::write(&doc, [4]).expect("doc");
        let missing = dir.join("gone.jpg");
        let selection = classify_attach_paths(
            AttachPick::PhotoVideo,
            &[photo.clone(), empty.clone(), doc.clone(), dir.clone(), missing.clone()],
        );
        // The readable photo and the unreadable path stage;
        // empty, wrong kind and the directory are refused by
        // name, in pick order.
        assert_eq!(selection.staged.len(), 2);
        assert_eq!(selection.staged[0].path, photo);
        assert_eq!(selection.staged[0].size_bytes, Some(3));
        assert_eq!(selection.staged[1].path, missing);
        assert_eq!(selection.staged[1].size_bytes, None);
        let refusals: Vec<AttachRefusal> =
            selection.refused.iter().map(|file| file.refusal).collect();
        assert_eq!(
            refusals,
            [
                AttachRefusal::Empty,
                AttachRefusal::WrongKind(AttachFileKind::Document),
                AttachRefusal::WrongKind(AttachFileKind::Document),
            ]
        );
        // A drop takes the document but still refuses the
        // directory itself as a non-file.
        let dropped = classify_attach_paths(AttachPick::Drop, &[doc, dir.clone()]);
        assert_eq!(dropped.staged.len(), 1);
        assert_eq!(dropped.refused[0].refusal, AttachRefusal::NotAFile);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn external_target_allowlist_matches_the_egui_rule() {
        assert!(external_target_allowed("https://meet.example.com/room"));
        assert!(external_target_allowed("http://example.com"));
        assert!(external_target_allowed("tel:+6281200000000"));
        assert!(external_target_allowed("mailto:alex@example.com"));
        assert!(!external_target_allowed("javascript:alert(1)"));
        assert!(!external_target_allowed("file:///etc/passwd"));
        assert!(!external_target_allowed("https://example.com/a b"));
        assert!(!external_target_allowed(""));
    }

    #[test]
    fn pair_code_expiry_retires_the_code_and_phase() {
        let mut connect = ConnectState::default();
        assert!(!connect.code_expired());
        assert!(connect.code_ready("ABCD-1234".to_owned()));
        assert_eq!(connect.phase, ConnectPhase::CodeReady);
        assert!(connect.code_expired());
        assert_eq!(connect.pair_code, None);
        assert_eq!(connect.phase, ConnectPhase::WaitingQr);
        assert!(!connect.code_expired());
    }

    #[test]
    fn pairing_error_ban_and_qr_expiry_settle_like_egui() {
        // A refused pair-code request returns the panel
        // to the number form: code retired, phase failed.
        let mut connect = ConnectState::default();
        assert!(connect.code_ready("ABCD-1234".to_owned()));
        connect.pairing_failed("refused".to_owned());
        assert_eq!(connect.pair_code, None);
        assert_eq!(connect.phase, ConnectPhase::Failed("refused".to_owned()));
        // A linked session is never unsettled by a late
        // pairing error or crash.
        let mut linked = ConnectState::default();
        linked.linked();
        linked.pairing_failed("late".to_owned());
        assert_eq!(linked.phase, ConnectPhase::Linked);
        linked.crashed("worker died".to_owned());
        assert_eq!(linked.phase, ConnectPhase::Linked, "the dialog speaks, the phase stands");
        assert!(!linked.gate_holds());
        // A ban clears the code panel whole.
        let mut banned = ConnectState::default();
        assert!(banned.code_ready("ABCD-1234".to_owned()));
        banned.temporary_ban(401);
        assert_eq!(banned.pair_code, None);
        assert_eq!(banned.phase, ConnectPhase::Banned(401));
        // A ban over a linked session keeps the linked
        // phase: the banner names it, the gate stands
        // down, the egui list surface.
        let mut linked_banned = ConnectState::default();
        linked_banned.linked();
        linked_banned.temporary_ban(401);
        assert_eq!(linked_banned.phase, ConnectPhase::Linked);
        assert!(!linked_banned.gate_holds());
        // QR expiry settles failed, unless a code stands
        // or its request is outstanding.
        let mut waiting = ConnectState::default();
        assert!(waiting.qr_received("payload".to_owned()));
        assert!(waiting.qr_expired(false));
        assert_eq!(waiting.qr_payload, None);
        assert!(
            matches!(waiting.phase, ConnectPhase::Failed(message) if message.contains("QR code expired"))
        );
        let mut coded = ConnectState::default();
        assert!(coded.code_ready("ABCD-1234".to_owned()));
        assert!(!coded.qr_expired(false), "a standing code outlives the QR budget");
        assert_eq!(coded.phase, ConnectPhase::CodeReady);
        let mut outstanding = ConnectState::default();
        assert!(outstanding.qr_received("payload".to_owned()));
        assert!(!outstanding.qr_expired(true), "an outstanding request outlives it too");
        assert_eq!(outstanding.phase, ConnectPhase::WaitingQr);
        // QR expiry with the passkey gate standing settles
        // failed and retires the gate stage, the uniform
        // settle the shell pairs with retiring the
        // ceremony slot.
        let mut gated = ConnectState::default();
        assert!(gated.passkey_required("{}".to_owned()));
        assert!(gated.passkey.is_some());
        assert!(gated.qr_expired(false));
        assert_eq!(gated.passkey, None, "the gate stage retires with the settle");
        assert!(
            matches!(gated.phase, ConnectPhase::Failed(message) if message.contains("QR code expired"))
        );
    }

    #[test]
    fn crash_log_settles_by_identity_not_message() {
        let mut log = BugLog::new();
        log.log_error("worker died", Severity::Critical, 10);
        let fingerprint = log.log_crash("worker died", 20);
        assert_eq!(log.entries()[0].kind, BugKind::Crash);
        // A worker crash carries no report, so no disk
        // dismissal is owed; the entry still leaves.
        assert_eq!(log.dismiss_crash(&fingerprint), None);
        assert_eq!(log.entries().len(), 1);
        assert_eq!(log.entries()[0].kind, BugKind::Error, "the same-message error stands");
        assert_eq!(log.dismiss_crash(&fingerprint), None, "a settled crash settles once");
        assert_eq!(log.entries().len(), 1);
    }

    #[test]
    fn crash_and_passkey_failure_settle_by_stage() {
        let mut connect = ConnectState::default();
        assert!(connect.passkey_required("{}".to_owned()));
        connect.passkey_failed_stage("no credential", false);
        assert_eq!(
            connect.phase,
            ConnectPhase::Failed("Passkey verification failed: no credential".to_owned())
        );
        assert_eq!(connect.passkey, None);
        let mut confirm = ConnectState::default();
        assert!(confirm.passkey_required("{}".to_owned()));
        confirm.passkey_failed_stage("mismatch", true);
        assert_eq!(
            confirm.phase,
            ConnectPhase::Failed("Passkey confirmation failed: mismatch".to_owned())
        );
        let mut linked = ConnectState::default();
        linked.linked();
        linked.passkey_failed_stage("late", false);
        assert_eq!(linked.phase, ConnectPhase::Linked);
        let mut crashed = ConnectState::default();
        assert!(crashed.qr_received("payload".to_owned()));
        crashed.crashed("worker died".to_owned());
        assert_eq!(crashed.phase, ConnectPhase::Crashed("worker died".to_owned()));
        assert_eq!(crashed.qr_payload, None);
        assert!(crashed.restart_pairing());
        assert_eq!(crashed.phase, ConnectPhase::Starting);
    }
}

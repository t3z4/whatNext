//! Screens, layout modes and the layout geometry rules.

use super::*;

/// Top-level screens (the rail switches between them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    Chats,
    Calls,
    Channels,
    Groups,
    Communities,
    Starred,
    Archived,
    Locked,
    Labels,
    Updates,
    BugCenter,
    Settings,
    Connect,
    Debug,
}

impl Screen {
    /// Every top-level screen, for the QA surface catalog and
    /// the dev protocol (RIF-271/RIF-273).
    #[allow(dead_code)]
    pub(crate) const ALL: [Self; 14] = [
        Self::Chats,
        Self::Calls,
        Self::Channels,
        Self::Groups,
        Self::Communities,
        Self::Starred,
        Self::Archived,
        Self::Locked,
        Self::Labels,
        Self::Updates,
        Self::BugCenter,
        Self::Settings,
        Self::Connect,
        Self::Debug,
    ];

    /// The stable machine-readable name (state dump, dev
    /// protocol, `--screen`/`--surface` values).
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Chats => "chats",
            Self::Calls => "calls",
            Self::Channels => "channels",
            Self::Groups => "groups",
            Self::Communities => "communities",
            Self::Starred => "starred",
            Self::Archived => "archived",
            Self::Locked => "locked",
            Self::Labels => "labels",
            Self::Updates => "updates",
            Self::BugCenter => "bug-center",
            Self::Settings => "settings",
            Self::Connect => "connect",
            Self::Debug => "debug",
        }
    }

    pub(crate) fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "chats" | "chat" => Some(Self::Chats),
            "calls" => Some(Self::Calls),
            "channels" => Some(Self::Channels),
            "groups" => Some(Self::Groups),
            "communities" => Some(Self::Communities),
            "starred" => Some(Self::Starred),
            "archived" => Some(Self::Archived),
            "locked" => Some(Self::Locked),
            "labels" => Some(Self::Labels),
            "updates" | "status" => Some(Self::Updates),
            "bug-center" | "bugs" => Some(Self::BugCenter),
            "settings" => Some(Self::Settings),
            "connect" | "link" => Some(Self::Connect),
            "debug" => Some(Self::Debug),
            _ => None,
        }
    }

    pub(crate) fn filter(self) -> ChatFilter {
        match self {
            Self::Channels => ChatFilter::Channels,
            Self::Groups => ChatFilter::Groups,
            Self::Archived => ChatFilter::Archived,
            Self::Locked => ChatFilter::Locked,
            _ => ChatFilter::All,
        }
    }

    /// The rail destinations that are modes of the chat list
    /// rather than screens of their own: the plain list narrowed
    /// to one kind of chat. A filtered destination carries its
    /// own header identity (back chevron plus its own title, no
    /// generic chip row) instead of rendering as the Chats list.
    pub(crate) fn is_filtered_list(self) -> bool {
        matches!(self, Self::Channels | Self::Groups | Self::Archived | Self::Locked)
    }

    /// The locale key for a filtered destination's own header
    /// title. Only meaningful when [`Self::is_filtered_list`].
    pub(crate) fn filtered_title_key(self) -> &'static str {
        match self {
            Self::Channels => "nav.channels",
            Self::Groups => "nav.groups",
            Self::Archived => "nav.archived",
            Self::Locked => "nav.locked",
            _ => "nav.chats",
        }
    }

    pub(crate) fn is_list_screen(self) -> bool {
        // Starred, Calls and Communities are list screens too:
        // their panels replace the chat list on the left while
        // the conversation stays on the right, like every other
        // entry here (the owner's left-panel rule: secondary
        // lists never take the full screen).
        matches!(
            self,
            Self::Chats
                | Self::Channels
                | Self::Groups
                | Self::Archived
                | Self::Locked
                | Self::Starred
                | Self::Calls
                | Self::Communities
                | Self::BugCenter
                | Self::Labels
        )
    }
}

/// How the shell arranges its panes at a given window size.
/// Two-pane is the desktop arrangement: the rail, the list
/// panel and the conversation side by side. Below the
/// breakpoint there is no honest room for both content panes,
/// so the shell goes single-pane: the list and the conversation
/// take turns full-width, like a phone app. A single-pane
/// window that is also phone-shaped (9:16 class, see
/// [`PORTRAIT_MIN_ASPECT`]) goes
/// one step further, to the native phone arrangement: no rail,
/// a bottom navigation bar, and full-screen pages (see
/// portrait.rs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayoutMode {
    TwoPane,
    SinglePane,
    Portrait,
}

/// The shell's width budget, following the reference
/// client's horizontal rule (owner ruling, 5 Dec 2026:
/// the left side follows WA, the horizontal proportions
/// exact). The rail takes its fixed width, the list panel
/// takes the width [`list_panel_width`] computes for the
/// window, and the conversation takes what remains. The
/// yield order when width runs short is fixed: the info
/// dock yields first (it caps itself at a share of the
/// content zone), then the list panel yields (it gives up
/// its desktop width so the conversation keeps its
/// narrow floor), and only when even the panel's narrow
/// floor plus that floor cannot fit does the shell switch
/// to single-pane. The rail width is the native client's
/// measured width: across the owner's native captures the
/// rail spans 80 screenshot px at his 125 percent display
/// scaling, which is 64 points, and its selected circle
/// spans 50 px, which is 40 points (see `rail_button` in
/// ui-kit). An earlier settle took 76 from the rail's
/// share of a desktop window; that proportion anchor was
/// circular in the same way the old panel width was (see
/// [`LIST_PANEL_WIDTH`]).
pub(crate) const RAIL_WIDTH: f32 = 64.0;

/// The list panel's desktop width, in points: the native
/// client's measured panel width. The owner's captures of
/// the native Windows client and of this app come from
/// the same machine at the same 125 percent display
/// scaling (this app's 64 point rail renders 80 px there),
/// so the native panel reads directly in points: across
/// the native settings, account and privacy captures the
/// panel spans 550 screenshot px, which is 440 points. An
/// earlier settle took 532 by multiplying the native
/// panel-to-rail ratio by this shell's rail width; that
/// anchor was circular, because the native rail is 64
/// points, not the 76 this shell carried at the time, and
/// the owner's side-by-side check
/// caught the panel rendering about 92 points too wide.
/// The owner's layout ruling (1 Dec 2026) fixes the panel
/// against dragging: it is not draggable and no stored
/// split position survives. The 440 is the rule's floor,
/// not the whole rule: see [`list_panel_width`].
pub(crate) const LIST_PANEL_WIDTH: f32 = 440.0;

/// The list panel's share of the window width: past the
/// desktop floor the reference client's panel grows at
/// this share of the window. The native evidence on file
/// reads exactly a share with a floor: about 30 percent
/// at the wide end (about 580 px on a 1907 px window,
/// riset-nui report) while holding the 440 floor across
/// the 1077 to 1498 point windows of the fixed-list
/// measurement. WA Web's vendored stylesheet carries the
/// same shape for its side pane (flex-basis 30 percent,
/// with min-width classes at 300 and 440).
pub(crate) const LIST_PANEL_SHARE: f32 = 0.30;

/// The list panel's narrow floor, in points: in the
/// narrow two-pane band the panel yields toward this
/// width before the shell gives up the second pane (WA
/// Web's side-pane min-width, 300, in the vendored
/// stylesheet).
pub(crate) const LIST_PANEL_MIN_WIDTH: f32 = 300.0;

/// The conversation column's minimum width in the
/// desktop band: the narrowest column that still holds
/// the composer pill and readable bubbles, the width the
/// two-pane shell guarantees from the desktop sum up,
/// and the width under which the info dock overlays
/// instead of taking a column.
pub(crate) const CHAT_MIN_WIDTH: f32 = 550.0;

/// The conversation column's narrow floor, in points:
/// in the narrow two-pane band the list panel yields so
/// the conversation never drops under this width (WA
/// Web's conversation min-width class, 440, in the
/// vendored stylesheet).
pub(crate) const CHAT_FLOOR_WIDTH: f32 = 440.0;

/// The list panel's width at a window width, in points:
/// the reference client's rule as the evidence on file
/// states it. The panel is its desktop floor
/// ([`LIST_PANEL_WIDTH`]) or its share of the window
/// ([`LIST_PANEL_SHARE`]), whichever is wider, so wide
/// windows grow the panel past the floor; when the
/// window is too narrow for the floor plus the
/// conversation's narrow floor ([`CHAT_FLOOR_WIDTH`]),
/// the panel yields toward its narrow floor
/// ([`LIST_PANEL_MIN_WIDTH`]) and the conversation
/// keeps the floor instead. Still not draggable: the
/// width is a pure function of the window width, and no
/// stored split position survives (owner ruling,
/// 1 Dec 2026).
pub(crate) fn list_panel_width(window_width: f32) -> f32 {
    let grown = (window_width * LIST_PANEL_SHARE).max(LIST_PANEL_WIDTH);
    let yield_cap = window_width - RAIL_WIDTH - CHAT_FLOOR_WIDTH;
    grown.min(yield_cap).max(LIST_PANEL_MIN_WIDTH)
}

/// The conversation column's left edge: the left edge the
/// composer pill starts at, so the surfaces that hang off
/// the composer (the attach menu, the emoji/sticker picker)
/// anchor to it instead of to a hard-coded screen offset.
/// The old anchor (`screen.left() + 430.0`) assumed the
/// standard list-panel width, so it drifted off the composer
/// on wide windows (where the panel grows at its share) and
/// in the small modes (where there is no list beside the
/// conversation at all). Two-pane is the rail plus the
/// panel's rule width; plain single-pane is beside the rail
/// (the conversation takes the list's place); portrait has
/// no rail, so the conversation starts at the screen's left.
/// Pure, like [`list_panel_width`]: the shell refreshes the
/// mode flags every frame, so a resize re-anchors at once.
pub(crate) fn composer_left(screen: egui::Rect, single_pane: bool, portrait: bool) -> f32 {
    if portrait {
        screen.left()
    } else if single_pane {
        screen.left() + RAIL_WIDTH
    } else {
        screen.left() + RAIL_WIDTH + list_panel_width(screen.width())
    }
}

/// The window width where the two-pane shell stops
/// working: the rail plus the list at its narrow floor
/// ([`LIST_PANEL_MIN_WIDTH`]) plus the conversation at
/// its narrow floor ([`CHAT_FLOOR_WIDTH`]). Above it the
/// two panes always render: from the desktop sum (rail +
/// [`LIST_PANEL_WIDTH`] + [`CHAT_MIN_WIDTH`], 1054) up,
/// the list holds its rule width and the conversation
/// keeps at least its desktop minimum, and in the narrow
/// band between this breakpoint and that sum the list
/// yields instead (see [`list_panel_width`]), so the
/// conversation is never crushed under its narrow floor.
/// Below the breakpoint even the yielded list plus the
/// floored conversation cannot fit, so the shell
/// switches to single-pane instead. (Before the
/// 5 Dec 2026 ruling the breakpoint was the desktop sum
/// itself, 1054, and every window under it fell back to
/// the full-width list: the left side the owner flagged
/// as too wide.)
pub(crate) const SINGLE_PANE_BREAKPOINT: f32 = RAIL_WIDTH + LIST_PANEL_MIN_WIDTH + CHAT_FLOOR_WIDTH;

/// The phone-shape gate for the portrait mode: the height
/// must clear the width by this factor before the window
/// counts as a phone (the owner's ruling, 4 Dec 2026: the
/// bottom bar belongs to true 9:16 windows only; a square
/// window or an ordinary rectangle, portrait or landscape,
/// keeps the rail). 9:16 itself is 16/9 = 1.7778; the 1.75
/// cutoff (7/4) sits a small tolerance under it, so a real
/// 9:16 size clears the gate with room for integer
/// rounding (720x1280: 720 * 1.75 = 1260, under its 1280
/// height), while the wider sizes the owner ruled still
/// wide stay out with margin: 480x800 is 5:3 = 1.6667 and
/// falls a full 40 points short (480 * 1.75 = 840 against
/// its 800 height), and the milder portrait rectangles
/// (3:2 is 1.5, 4:3 is 1.33) are further out still.
pub(crate) const PORTRAIT_MIN_ASPECT: f32 = 1.75;

/// The layout mode for a window of `width` by `height`: the
/// pure decision the shell re-evaluates every frame. Portrait
/// is the phone shape only (see [`PORTRAIT_MIN_ASPECT`]); a
/// square window, and any milder rectangle, keeps the
/// single-pane shell with its rail.
pub(crate) fn layout_mode_for_size(width: f32, height: f32) -> LayoutMode {
    if width >= SINGLE_PANE_BREAKPOINT {
        LayoutMode::TwoPane
    } else if height >= width * PORTRAIT_MIN_ASPECT {
        LayoutMode::Portrait
    } else {
        LayoutMode::SinglePane
    }
}

/// The layout mode for the shell's content rect. The width
/// budget is spent in points, so the mode is decided in
/// points too: the size the budget would see in the two-pane
/// mode (whose density factor is 1.0). The content rect
/// arrives in points rendered under the current mode's
/// density factor, so scaling by that factor recovers the
/// budget-space size. Judging by that size keeps the decision
/// stable (the small modes' density step can never flip the
/// mode back and forth across the breakpoint), and a window
/// on a scaled display whose points fall below the breakpoint
/// goes single-pane instead of crushing both panes against
/// minimums that cannot fit in the points available.
pub(crate) fn layout_mode_for_content(content: egui::Vec2, density_now: f32) -> LayoutMode {
    layout_mode_for_size(content.x * density_now, content.y * density_now)
}

impl LayoutMode {
    /// The mode's density factor, composed with the user's
    /// font-size preference into the render zoom. It is 1.0 in
    /// every mode on purpose: text size never depends on the
    /// window size or the layout mode (WhatsApp keeps text
    /// sizes constant; a smaller window shows less content,
    /// never smaller text). The small modes used to step down
    /// (0.95 single-pane, 0.90 portrait), which shrank every
    /// label and row in exactly the windows the owner grades
    /// hardest; the factor stays as the single composition
    /// point so the mode can never reintroduce a scale of its
    /// own.
    pub(crate) fn density_factor(self) -> f32 {
        1.0
    }
}

/// The zoom factor the shell renders at: the user's font-size
/// preference (a percent, 100 is the designed size) composed
/// with the layout mode's density factor, which is 1.0 in
/// every mode, so the preference is the only scale on the
/// designed size. The shell
/// applies it through `Context::set_zoom_factor`, so egui
/// composes it over the platform's native pixels-per-point
/// (the rendered scale is native x this factor); it must
/// never be applied as an absolute pixels-per-point, which
/// would discard the display's own scaling. One composition
/// point, so the setting and the mode can never disagree
/// about the final scale.
pub(crate) fn effective_pixels_per_point(zoom_percent: u32, mode: LayoutMode) -> f32 {
    zoom_percent as f32 / 100.0 * mode.density_factor()
}

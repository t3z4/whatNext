//! Shell domain state: the active screen and destination,
//! theme tokens and fades, layout mode, the notice and
//! crash surfaces, and modal state. Owned by
//! [`crate::state::App`] as `app.shell`; see MODULES.md
//! rule 1 and docs/STATE-FIELDS.md for the partition map.

use super::{AnimState, DebugState, Notice, Screen, UiConfirm};
use crate::bug_center::BugLog;
use core::theme::{ThemeId, Tokens};

/// Shell state, partitioned out of the root `App` struct at
/// modularization step 3c.
pub(crate) struct ShellState {
    pub(crate) screen: Screen,
    pub(crate) theme_choice: ThemeId,
    pub(crate) tokens: Tokens,
    /// The current frame's layout mode, refreshed by the shell
    /// from the window width on every frame: true below
    /// [`SINGLE_PANE_BREAKPOINT`], where the list and the
    /// conversation take turns instead of sharing the width.
    pub(crate) single_pane: bool,
    /// The current frame's layout mode is the portrait one
    /// (single-pane territory at a phone-shaped aspect, 9:16
    /// class): the rail
    /// gives way to the bottom navigation bar and the screens
    /// follow the native phone arrangement (see portrait.rs).
    /// Refreshed by the shell alongside `single_pane`, which
    /// stays true in portrait mode: every "not two-pane"
    /// behavior (pane swapping, the back chevron, the full-width
    /// profile dock) applies there too.
    pub(crate) portrait: bool,
    /// Single-pane navigation: a conversation is open over the
    /// list. Set whenever a chat is selected, cleared by the
    /// conversation's back affordance and by rail navigation.
    /// Ignored by the two-pane layout, where the conversation
    /// is always on screen.
    pub(crate) conversation_open: bool,
    /// Single-pane Settings navigation: the selected category's
    /// page is showing instead of the category list. Ignored by
    /// the two-pane layout, where nav and page sit side by side.
    pub(crate) settings_page_open: bool,
    /// Two-pane Settings navigation: a panel row has been
    /// selected, so the content area shows that destination's
    /// page. Until a row is picked the content area keeps the
    /// empty conversation placeholder, the native client's
    /// settings landing state. Set by the QA tab and search
    /// flags, which name a destination up front.
    pub(crate) settings_dest_open: bool,
    /// Parents of the current settings page, innermost
    /// last: a page drilled into from another page
    /// (Custom Theme from Advanced, Advanced from the
    /// Privacy app-lock pointer) pushes its parent, and
    /// the back step pops to it. Empty means the parent
    /// is the settings home list. Sub-pages inside a
    /// page (Privacy, Notifications, Help, blocked)
    /// keep their own parent state and never enter
    /// this stack.
    pub(crate) settings_back_stack: Vec<&'static str>,
    /// QA hook (--language-menu): hold the Advanced
    /// language dropdown open (screenshots).
    pub(crate) language_menu_open: bool,
    /// The Keyboard shortcuts modal is standing (opened from
    /// the settings panel's Keyboard shortcuts row or a
    /// settings search jump, dismissed by its OK button or
    /// Escape).
    pub(crate) shortcuts_open: bool,
    /// The Theme chooser modal is standing (opened from the
    /// Settings Chats row or the Appearance page row; the
    /// native client offers this choice as a popup dialog,
    /// not a page).
    pub(crate) theme_dialog_open: bool,
    /// The Theme dialog's staged pick: the radios move this,
    /// OK commits it into `theme_choice`, and Cancel, Escape
    /// and the dim discard it.
    pub(crate) theme_dialog_pick: ThemeId,
    /// The cumulative frame number of the most recent
    /// settings paint. A settings paint that does not
    /// directly follow the previous one is a reopen (the
    /// visit ended while Settings was closed), which is
    /// what releases the own business profile's failed-fetch
    /// latch when Settings reopens straight onto Business.
    pub(crate) settings_painted_frame: Option<u64>,
    pub(crate) account_menu_open: bool,
    /// The egui frame on which the rail avatar toggle last
    /// opened the account menu, if it was opened that way.
    /// The menu's outside-click check runs later in that same
    /// frame and would otherwise read the opening click itself
    /// as a dismissal (the avatar sits outside the modal), so
    /// the check skips the frame recorded here.
    pub(crate) account_menu_open_frame: Option<u64>,
    pub(crate) profile_anchor: Option<egui::Pos2>,
    /// Transient user-facing notice (backend errors, feature
    /// crashes, export results). Shown as a dismissible banner.
    pub(crate) notice: Option<Notice>,
    /// Consecutive UI frames contained by the catch_unwind
    /// boundary; at the budget the fallback surface replaces
    /// the frame until the user retries.
    pub(crate) ui_panic_count: u32,
    /// The bug center's collected error log: every Error notice
    /// the banner pass saw, plus the pending crash report from
    /// a previous run once read off disk. The rail's bug entry
    /// opens it; the log outlives the banner's TTL.
    pub(crate) bug_log: BugLog,
    /// When the user last chose "Copy error details" on an
    /// error surface. The surface shows a short copied
    /// confirmation next to its actions while this is fresh,
    /// and the error itself stays on screen.
    pub(crate) error_copied_at: Option<std::time::Instant>,
    /// A destructive action waiting on the house confirmation
    /// modal (drawn by `rich_ui::menus::draw_ui_confirm`).
    /// Destructive actions never fire from the surface that asked
    /// for them: the row or menu records the intent here, and
    /// the centered modal, away from the click that opened it,
    /// is what confirms.
    pub(crate) ui_confirm: Option<UiConfirm>,
    /// The clear-chat modal's keep-starred checkbox state
    /// (design standard section 24). Defaults OFF, the native
    /// dialog's unmade choice, and is never re-armed at an open
    /// site: whatever the user last left it at is what the
    /// next clear opens with, for the life of the session.
    pub(crate) clear_keep_starred: bool,
    /// Runtime animation state: in-flight runs and their edge-detection flags. The motion setting itself stays on App.
    pub(crate) anim: AnimState,
    /// The disappearing-messages panel is showing in the
    /// profile dock instead of the profile body.
    pub(crate) disappearing_open: bool,
    /// Debug mode state (see debug_ui.rs): the trace ring, its clock and the inspector toggles.
    pub(crate) debug: DebugState,
}

//! Debug, animation and presence fetch state.

/// Debug mode state (see debug_ui.rs): the trace ring, its clock and the inspector toggles.
pub(crate) struct DebugState {
    /// Debug mode (--debug): banner, inspector, tracing.
    pub(crate) mode: bool,
    /// Structured trace ring feeding the debug inspector.
    pub(crate) trace: core::debug::TraceRing,
    /// Flow start for trace timestamps.
    pub(crate) flow_start: std::time::Instant,
    /// Export-bundle dialog open.
    pub(crate) export_open: bool,
    /// Export dialog opt-in: include message bodies (sensitive).
    pub(crate) include_bodies: bool,
    /// Inspector toggle: reveal message bodies locally.
    pub(crate) reveal_bodies: bool,
    /// Dev-agent protocol channel on (--dev-protocol).
    pub(crate) dev_protocol: bool,
    /// Pending --state-dump path, consumed on the first frame.
    pub(crate) pending_state_dump: Option<std::path::PathBuf>,
    /// Pending one-click bundle export (--diagnostic-bundle
    /// or the protocol's export_bundle action).
    pub(crate) pending_bundle: bool,
    /// Last dev-protocol request id handled (dedupe).
    pub(crate) last_dev_request: Option<String>,
    /// Live performance overlay visible (F9 in debug mode).
    pub(crate) overlay: bool,
    /// Recent frame durations in ms, oldest first, capped.
    pub(crate) frame_ms: std::collections::VecDeque<f32>,
    /// Backend event arrival instants inside the rate window.
    pub(crate) event_stamps: std::collections::VecDeque<std::time::Instant>,
    /// Log viewer minimum severity rank (None = all levels).
    pub(crate) log_max_rank: Option<u8>,
    /// Log viewer substring filter over target + message.
    pub(crate) log_filter: String,
    /// QA hook (--language-menu): hold the Advanced
    /// language dropdown open (screenshots).
    pub(crate) language_menu_open: bool,
    /// QA seed (--app-lock-state password): open the lock
    /// screen in password mode for screenshots.
    pub(crate) app_lock_password_qa: bool,
}

/// Runtime animation state: in-flight runs and their edge-detection flags.
pub(crate) struct AnimState {
    /// Running picker open animation.
    pub(crate) picker: Option<crate::motion::Anim>,
    /// Whether the picker was open last frame (open-edge detect).
    pub(crate) picker_was_open: bool,
    /// The picker tab shown last frame (tab-edge detect).
    pub(crate) picker_tab_was: String,
    /// The picker is playing its exit run: still drawn, fading
    /// out, until the run completes.
    pub(crate) picker_closing: bool,
    /// How many animations were started this session (debug).
    pub(crate) started: u32,
    /// Running settings-page switch fade (a tab change or the
    /// blocked page opening or closing), on the motion system's
    /// SWITCH duration.
    pub(crate) settings_fade: Option<crate::motion::Anim>,
    /// The settings page key the last frame drew, as (tab,
    /// blocked page open): a change between frames is what arms
    /// [`Self::settings_fade`]. `None` until the first frame,
    /// which never fades.
    pub(crate) settings_key: Option<(&'static str, bool)>,
    /// Running left-panel page drill (the WA panel slide), one
    /// slot per family: the panel family (settings home and
    /// pages, list-panel pages) and the sub family (a page's own
    /// drill inside itself, the privacy sub-pages). A change of
    /// the family's key between frames arms the run.
    pub(crate) panel_slide: Option<crate::motion::Anim>,
    /// The panel family's (key, depth) the last frame drew, and
    /// the slide direction the armed run travels (+1 forward,
    /// the new page enters from the right; -1 back, from the
    /// left). `None` until the family's first frame, which
    /// never slides.
    pub(crate) panel_key: Option<(u64, u8)>,
    pub(crate) panel_dir: f32,
    /// The sub family's drill state, same shape as the panel
    /// family's.
    pub(crate) subpanel_slide: Option<crate::motion::Anim>,
    pub(crate) subpanel_key: Option<(u64, u8)>,
    pub(crate) subpanel_dir: f32,
}

/// Media state: decoded photo textures, the photo viewer and view-once tracking, and voice-note playback.
/// One live photo fetch's progress, tracked per message in
/// [`MediaState::photo_fetch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PhotoFetchState {
    /// The fetch command was sent; the bytes have not landed.
    Loading,
    /// The fetch answered with a failure (or with bytes that did
    /// not decode); the photo is unavailable until retried.
    Failed,
}

/// One voice fetch's progress, tracked per message in
/// [`MediaState::voice_fetch`]: the same two states as a photo
/// fetch, with the same meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VoiceFetchState {
    /// The fetch command was sent; the bytes have not landed.
    Loading,
    /// The fetch failed, the bytes did not decode, or no output
    /// device would open; the note is unavailable until retried.
    Failed,
}

/// One DM contact's presence, as last reported by the backend
/// for the chat the presence watch is subscribed to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ContactPresence {
    /// The contact is online now.
    pub(crate) online: bool,
    /// When the contact was last seen (unix seconds), when the
    /// report carried it. `None` while online, and when the
    /// contact's privacy settings hide their last seen.
    pub(crate) last_seen: Option<i64>,
}

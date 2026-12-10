//! Headless screenshot and benchmark harness state.
//!
//! Pure state only: the scenario registry, frame budget math,
//! startup, memory and scroll metric records, screenshot capture
//! planning, and the parity checklist runner from `PARITY.md`
//! (screenshot pair in the same framing, light and dark, keyboard
//! focus order, accessibility role label state, frame time,
//! memory, startup, scroll benchmark, unit tests for state
//! transitions, no fake data as final). Nothing here imports
//! GPUI, opens a window, or reads a clock; the caller that owns a
//! window feeds measured values in, so every transition is
//! deterministic under test.
//!
//! What the official GPUI-CE documentation (docs.rs/gpui-ce,
//! the crate this spike depends on as `gpui-ce` 0.2) actually
//! offers for the capture half, read 10 Dec 2026:
//!
//! * `TestApp` is a headless app for tests on a deterministic
//!   scheduler. `TestApp::new()` uses scheduler seed 0 and the
//!   test text system, so text is not shaped by real fonts.
//!   `open_window` opens a window sized to the test display and
//!   returns a `TestAppWindow`; `open_window_with_options`
//!   chooses other bounds. Simulated input drives the view and
//!   state assertions read the entity back.
//! * `TestAppContext` with `#[gpui::test]` is the async form of
//!   the same deterministic scheduler.
//! * `HeadlessAppContext` is the headless app for tests that
//!   need real text layout: the caller supplies the text system
//!   (the docs name `ParleyTextSystem` from `gpui_ce_parley` for
//!   real fonts, and `TestTextSystem` when metrics do not
//!   matter), windows are hidden and unfocused, and
//!   `debug_bounds` plus the `*_bounds` methods report where
//!   things were painted in the last painted frame.
//! * Pixels come from `HeadlessAppContext::capture_screenshot`,
//!   and only when a renderer is configured: the context is
//!   built with a renderer factory, and returning `None` from
//!   that factory draws without a renderer and disables
//!   screenshots. `TestApp` documents no screenshot path.
//! * All of it sits behind the non-default `test-support`
//!   crate feature. This spike's `Cargo.toml` enables no
//!   features on `gpui`, so none of these types are available
//!   to the spike today.
//!
//! UNVERIFIED, deliberately not guessed here: the exact
//! signatures of `HeadlessAppContext::open_window` and
//! `capture_screenshot` in the pinned 0.2 release (the docs
//! read were the latest published), the renderer factory type
//! and which `gpui_platform` entry point supplies a headless
//! renderer on Linux, whether that renderer produces pixels
//! without a GPU on the gate box, and how a screenshot is
//! encoded to a file. Until a batch enables `test-support`,
//! wires a renderer factory, and compiles that call on the
//! gate, every capture this module plans is reported
//! [`CaptureStatus::Unverified`] unless the caller asserts a
//! renderer is configured, and surfaces that need a real
//! window or the operating system stay unverified regardless.
//! Wiring the caller still owes: declare `mod harness;` and
//! drive [`HarnessState`] from the shell or a test binary.

use std::collections::VecDeque;
use std::time::Duration;

// ---------------------------------------------------------------------------
// Budgets and viewports
// ---------------------------------------------------------------------------

/// The frame budget every scenario is judged against: layout,
/// paint and compositing for one frame must fit in 8 ms, half
/// of a 60 Hz frame, leaving the other half to input and the
/// backend. Judged on the 95th percentile, not the mean, so a
/// smooth average cannot hide regular jank; the maximum is
/// still reported.
pub const FRAME_BUDGET: Duration = Duration::from_millis(8);

/// Fewer frame samples than this cannot support a percentile
/// verdict, so the checklist reports insufficient data instead
/// of passing on a handful of frames.
pub const MIN_FRAME_SAMPLES: usize = 30;

/// A frame longer than this misses a 60 Hz refresh outright.
/// Counted separately as jank in scroll metrics; the 8 ms
/// budget above is the stricter pass bar.
pub const JANK_THRESHOLD: Duration = Duration::from_micros(16_667);

/// Desktop framing for screenshot pairs: the shell's default
/// window size (`platform::DEFAULT_WINDOW_WIDTH` by
/// `platform::DEFAULT_WINDOW_HEIGHT`), wide enough for the
/// two-pane layout past `platform::SINGLE_PANE_BREAKPOINT`
/// (804 pt).
pub const DESKTOP_VIEWPORT: Viewport = Viewport { width: 1440, height: 900 };

/// Mobile framing: a true 9:16 portrait shape (height at
/// least `platform::PORTRAIT_MIN_ASPECT`, 1.75, times the
/// width, and under the 804 pt single-pane breakpoint), so
/// the shell takes its portrait bottom-bar mode, inside the
/// 320 by 480 minimum window.
pub const MOBILE_VIEWPORT: Viewport = Viewport { width: 405, height: 720 };

/// Fixed scheduler seed for every scenario, matching
/// `TestApp::new()`'s seed 0, so a failing run replays in the
/// same task order.
pub const SCENARIO_SEED: u64 = 0;

/// A window size in points, the framing a scenario is
/// captured and measured at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
}

impl Viewport {
    /// Height over width; the portrait rule compares this
    /// against 1.75.
    #[must_use]
    pub fn aspect(self) -> f32 {
        if self.width == 0 {
            0.0
        } else {
            self.height as f32 / self.width as f32
        }
    }
}

/// The colour scheme a scenario renders in. Both schemes are
/// captured for every surface; the parity proof is the pair in
/// the same framing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Theme {
    Light,
    Dark,
}

impl Theme {
    pub const ALL: [Self; 2] = [Self::Light, Self::Dark];

    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// The window shape a scenario renders in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FormFactor {
    Desktop,
    Mobile,
}

impl FormFactor {
    pub const ALL: [Self; 2] = [Self::Desktop, Self::Mobile];

    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Mobile => "mobile",
        }
    }

    #[must_use]
    pub const fn viewport(self) -> Viewport {
        match self {
            Self::Desktop => DESKTOP_VIEWPORT,
            Self::Mobile => MOBILE_VIEWPORT,
        }
    }
}

// ---------------------------------------------------------------------------
// Surface registry
// ---------------------------------------------------------------------------

/// How a surface's pixels can be captured, which decides
/// whether a screenshot can ever be evidence or stays
/// unverified until a person or the operating system provides
/// one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CaptureKind {
    /// A hidden headless window can paint it, so
    /// `HeadlessAppContext::capture_screenshot` is the path,
    /// once a renderer factory is configured. UNVERIFIED
    /// until that wiring compiles and runs on the gate.
    HeadlessRenderer,
    /// Needs a real, focused window or live media (a call in
    /// progress), so headless pixels would not prove the
    /// surface. UNVERIFIED until captured on a real window.
    RealWindow,
    /// Painted by the operating system (tray, notification
    /// popup), outside any GPUI window. UNVERIFIED until
    /// captured on the target OS.
    OperatingSystem,
}

impl CaptureKind {
    /// Why a capture of this kind cannot be claimed yet, or
    /// `None` when only the renderer wiring is outstanding.
    #[must_use]
    pub const fn unverified_reason(self) -> Option<&'static str> {
        match self {
            Self::HeadlessRenderer => None,
            Self::RealWindow => {
                Some("UNVERIFIED: needs a real window or live media, not a headless frame")
            }
            Self::OperatingSystem => {
                Some("UNVERIFIED: painted by the operating system, outside any GPUI window")
            }
        }
    }
}

/// The ledger section a surface belongs to, mirroring the
/// grouping in `PARITY.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceGroup {
    Shell,
    Messaging,
    Secondary,
    Settings,
    Media,
    Connect,
    Platform,
    Primitives,
}

/// Static facts about one surface: its stable slug (used in
/// scenario ids and screenshot paths), display title, ledger
/// group, capture kind, and whether a scroll benchmark
/// applies to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceMeta {
    pub slug: &'static str,
    pub title: &'static str,
    pub group: SurfaceGroup,
    pub capture: CaptureKind,
    pub scrollable: bool,
}

const fn meta(
    slug: &'static str,
    title: &'static str,
    group: SurfaceGroup,
    capture: CaptureKind,
    scrollable: bool,
) -> SurfaceMeta {
    SurfaceMeta { slug, title, group, capture, scrollable }
}

/// Every surface in the parity ledger, one variant each. The
/// registry is the checklist's denominator: a surface that is
/// not listed here has no scenarios and cannot be reported
/// done, and adding a surface to the app without adding it
/// here is exactly the drift [`validate_registry`] and the
/// coverage test exist to catch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceId {
    Shell,
    ChatList,
    Conversation,
    Composer,
    AttachMenu,
    Picker,
    StagedPreview,
    LocationShare,
    ContactShare,
    PollComposer,
    EventComposer,
    InfoDock,
    InfoDockSubpages,
    StatusList,
    StatusViewer,
    StatusComposer,
    Channels,
    ChannelDirectory,
    ChannelAdmin,
    Communities,
    CommunityView,
    Calls,
    CallOverlay,
    Archived,
    SearchGlobal,
    SearchInChat,
    Starred,
    Labels,
    Blocked,
    Settings,
    SettingsProfile,
    SettingsPrivacy,
    SettingsChats,
    SettingsNotifications,
    SettingsAppearance,
    SettingsHelp,
    ThemeCustom,
    AppLock,
    Advanced,
    Shortcuts,
    About,
    MediaGallery,
    MediaViewer,
    ProfileGallery,
    BusinessCatalog,
    ConnectQr,
    Passkey,
    AccountMenu,
    Loading,
    ConnectionBanner,
    CrashRecovery,
    BugCenter,
    UpdateDialog,
    TrayMenu,
    NotificationPopup,
    PrimitivesMenu,
    PrimitivesContextMenu,
    PrimitivesPopover,
    PrimitivesDialog,
    PrimitivesCombobox,
    PrimitivesSlider,
    PrimitivesToast,
    PrimitivesTooltip,
    PrimitivesControls,
}

impl SurfaceId {
    pub const ALL: [Self; 64] = [
        Self::Shell,
        Self::ChatList,
        Self::Conversation,
        Self::Composer,
        Self::AttachMenu,
        Self::Picker,
        Self::StagedPreview,
        Self::LocationShare,
        Self::ContactShare,
        Self::PollComposer,
        Self::EventComposer,
        Self::InfoDock,
        Self::InfoDockSubpages,
        Self::StatusList,
        Self::StatusViewer,
        Self::StatusComposer,
        Self::Channels,
        Self::ChannelDirectory,
        Self::ChannelAdmin,
        Self::Communities,
        Self::CommunityView,
        Self::Calls,
        Self::CallOverlay,
        Self::Archived,
        Self::SearchGlobal,
        Self::SearchInChat,
        Self::Starred,
        Self::Labels,
        Self::Blocked,
        Self::Settings,
        Self::SettingsProfile,
        Self::SettingsPrivacy,
        Self::SettingsChats,
        Self::SettingsNotifications,
        Self::SettingsAppearance,
        Self::SettingsHelp,
        Self::ThemeCustom,
        Self::AppLock,
        Self::Advanced,
        Self::Shortcuts,
        Self::About,
        Self::MediaGallery,
        Self::MediaViewer,
        Self::ProfileGallery,
        Self::BusinessCatalog,
        Self::ConnectQr,
        Self::Passkey,
        Self::AccountMenu,
        Self::Loading,
        Self::ConnectionBanner,
        Self::CrashRecovery,
        Self::BugCenter,
        Self::UpdateDialog,
        Self::TrayMenu,
        Self::NotificationPopup,
        Self::PrimitivesMenu,
        Self::PrimitivesContextMenu,
        Self::PrimitivesPopover,
        Self::PrimitivesDialog,
        Self::PrimitivesCombobox,
        Self::PrimitivesSlider,
        Self::PrimitivesToast,
        Self::PrimitivesTooltip,
        Self::PrimitivesControls,
    ];

    #[must_use]
    pub const fn meta(self) -> SurfaceMeta {
        use CaptureKind::{HeadlessRenderer as Headless, OperatingSystem as Os, RealWindow};
        use SurfaceGroup::{
            Connect, Media, Messaging, Platform, Primitives, Secondary, Settings, Shell,
        };
        match self {
            Self::Shell => meta("shell", "Shell rail, list and drawer", Shell, Headless, false),
            Self::ChatList => meta("chat-list", "Chat list", Shell, Headless, true),
            Self::Conversation => {
                meta("conversation", "Conversation bubbles", Messaging, Headless, true)
            }
            Self::Composer => meta("composer", "Composer", Messaging, Headless, false),
            Self::AttachMenu => meta("attach-menu", "Attach menu", Messaging, Headless, false),
            Self::Picker => {
                meta("picker", "Emoji, sticker and gif picker", Messaging, Headless, true)
            }
            Self::StagedPreview => {
                meta("staged-preview", "Staged document preview", Messaging, Headless, false)
            }
            Self::LocationShare => {
                meta("location-share", "Location share", Messaging, Headless, false)
            }
            Self::ContactShare => meta("contact-share", "Contact share", Messaging, Headless, true),
            Self::PollComposer => {
                meta("poll-composer", "Poll composer", Messaging, Headless, false)
            }
            Self::EventComposer => {
                meta("event-composer", "Event composer", Messaging, Headless, false)
            }
            Self::InfoDock => {
                meta("info-dock", "Contact and group info dock", Messaging, Headless, true)
            }
            Self::InfoDockSubpages => {
                meta("info-dock-subpages", "Info dock subpages", Messaging, Headless, true)
            }
            Self::StatusList => meta("status-list", "Status list", Secondary, Headless, true),
            Self::StatusViewer => {
                meta("status-viewer", "Status viewer", Secondary, Headless, false)
            }
            Self::StatusComposer => {
                meta("status-composer", "Status composer", Secondary, Headless, false)
            }
            Self::Channels => meta("channels", "Channels", Secondary, Headless, true),
            Self::ChannelDirectory => {
                meta("channel-directory", "Channel directory", Secondary, Headless, true)
            }
            Self::ChannelAdmin => meta("channel-admin", "Channel admin", Secondary, Headless, true),
            Self::Communities => meta("communities", "Communities", Secondary, Headless, true),
            Self::CommunityView => {
                meta("community-view", "Community view", Secondary, Headless, true)
            }
            Self::Calls => meta("calls", "Calls list and dialpad", Secondary, Headless, true),
            Self::CallOverlay => meta("call-overlay", "Call overlay", Secondary, RealWindow, false),
            Self::Archived => meta("archived", "Archived chats", Secondary, Headless, true),
            Self::SearchGlobal => meta("search-global", "Global search", Secondary, Headless, true),
            Self::SearchInChat => {
                meta("search-in-chat", "Search in chat", Secondary, Headless, true)
            }
            Self::Starred => meta("starred", "Starred messages", Secondary, Headless, true),
            Self::Labels => meta("labels", "Labels", Secondary, Headless, true),
            Self::Blocked => meta("blocked", "Blocked contacts", Secondary, Headless, true),
            Self::Settings => meta("settings", "Settings", Settings, Headless, true),
            Self::SettingsProfile => {
                meta("settings-profile", "Settings profile", Settings, Headless, true)
            }
            Self::SettingsPrivacy => {
                meta("settings-privacy", "Settings privacy", Settings, Headless, true)
            }
            Self::SettingsChats => {
                meta("settings-chats", "Settings chats", Settings, Headless, true)
            }
            Self::SettingsNotifications => {
                meta("settings-notifications", "Settings notifications", Settings, Headless, true)
            }
            Self::SettingsAppearance => {
                meta("settings-appearance", "Settings appearance", Settings, Headless, true)
            }
            Self::SettingsHelp => meta("settings-help", "Settings help", Settings, Headless, true),
            Self::ThemeCustom => meta("theme-custom", "Custom theme", Settings, Headless, true),
            Self::AppLock => meta("app-lock", "App lock PIN", Settings, Headless, false),
            Self::Advanced => meta("advanced", "Advanced settings", Settings, Headless, true),
            Self::Shortcuts => meta("shortcuts", "Keyboard shortcuts", Settings, Headless, true),
            Self::About => meta("about", "About", Settings, Headless, false),
            Self::MediaGallery => meta("media-gallery", "Media gallery", Media, Headless, true),
            Self::MediaViewer => meta("media-viewer", "Media viewer", Media, Headless, false),
            Self::ProfileGallery => {
                meta("profile-gallery", "Profile gallery", Media, Headless, true)
            }
            Self::BusinessCatalog => {
                meta("business-catalog", "Business catalog and hours", Media, Headless, true)
            }
            Self::ConnectQr => meta("connect-qr", "Connect QR", Connect, Headless, false),
            Self::Passkey => meta("passkey", "Passkey ceremony", Connect, Headless, false),
            Self::AccountMenu => meta("account-menu", "Account menu", Connect, Headless, false),
            Self::Loading => meta("loading", "Loading screen", Connect, Headless, false),
            Self::ConnectionBanner => {
                meta("connection-banner", "Connection banner", Connect, Headless, false)
            }
            Self::CrashRecovery => {
                meta("crash-recovery", "Crash recovery", Connect, Headless, false)
            }
            Self::BugCenter => meta("bug-center", "Bug center", Connect, Headless, true),
            Self::UpdateDialog => meta("update-dialog", "Update dialog", Connect, Headless, false),
            Self::TrayMenu => meta("tray-menu", "Tray menu", Platform, Os, false),
            Self::NotificationPopup => {
                meta("notification-popup", "Notification popup", Platform, Os, false)
            }
            Self::PrimitivesMenu => {
                meta("primitives-menu", "Menu primitive", Primitives, Headless, false)
            }
            Self::PrimitivesContextMenu => meta(
                "primitives-context-menu",
                "Context menu primitive",
                Primitives,
                Headless,
                false,
            ),
            Self::PrimitivesPopover => {
                meta("primitives-popover", "Popover primitive", Primitives, Headless, false)
            }
            Self::PrimitivesDialog => {
                meta("primitives-dialog", "Dialog primitive", Primitives, Headless, false)
            }
            Self::PrimitivesCombobox => {
                meta("primitives-combobox", "Combobox primitive", Primitives, Headless, true)
            }
            Self::PrimitivesSlider => {
                meta("primitives-slider", "Slider primitive", Primitives, Headless, false)
            }
            Self::PrimitivesToast => {
                meta("primitives-toast", "Toast primitive", Primitives, Headless, false)
            }
            Self::PrimitivesTooltip => {
                meta("primitives-tooltip", "Tooltip primitive", Primitives, Headless, false)
            }
            Self::PrimitivesControls => meta(
                "primitives-controls",
                "Switch, checkbox, radio and text field primitives",
                Primitives,
                Headless,
                false,
            ),
        }
    }

    #[must_use]
    pub const fn slug(self) -> &'static str {
        self.meta().slug
    }

    /// The surface with this slug, for command line and file
    /// name round trips.
    #[must_use]
    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|surface| surface.slug() == slug)
    }
}

/// Registry invariants, checked as data so a broken registry
/// fails a unit test instead of silently shrinking the parity
/// denominator: slugs unique and non-empty, titles present,
/// the mobile viewport really portrait and under the
/// single-pane breakpoint, the desktop viewport past it.
#[must_use]
pub fn validate_registry() -> Vec<&'static str> {
    let mut errors = Vec::new();
    let mut slugs: Vec<&str> = SurfaceId::ALL.iter().map(|surface| surface.slug()).collect();
    slugs.sort_unstable();
    if slugs.windows(2).any(|pair| pair[0] == pair[1]) {
        errors.push("duplicate surface slug");
    }
    if SurfaceId::ALL.iter().any(|surface| surface.slug().is_empty()) {
        errors.push("empty surface slug");
    }
    if SurfaceId::ALL.iter().any(|surface| surface.meta().title.is_empty()) {
        errors.push("empty surface title");
    }
    if MOBILE_VIEWPORT.aspect() < 1.75 || MOBILE_VIEWPORT.width >= 804 {
        errors.push("mobile viewport is not portrait single-pane");
    }
    if DESKTOP_VIEWPORT.width < 804 {
        errors.push("desktop viewport is under the single-pane breakpoint");
    }
    errors
}

// ---------------------------------------------------------------------------
// Scenarios
// ---------------------------------------------------------------------------

/// One capturable, measurable arrangement: a surface in one
/// theme at one form factor, framed at that form factor's
/// viewport, on the fixed scheduler seed. The full registry
/// is every surface in light and dark, desktop and mobile,
/// so each surface has a same-framing light and dark pair on
/// both shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Scenario {
    pub surface: SurfaceId,
    pub theme: Theme,
    pub form: FormFactor,
    pub viewport: Viewport,
    pub seed: u64,
}

impl Scenario {
    #[must_use]
    pub const fn new(surface: SurfaceId, theme: Theme, form: FormFactor) -> Self {
        Self { surface, theme, form, viewport: form.viewport(), seed: SCENARIO_SEED }
    }

    /// Stable id, also the screenshot file stem:
    /// `chat-list-dark-mobile`.
    #[must_use]
    pub fn id(self) -> String {
        format!("{}-{}-{}", self.surface.slug(), self.theme.slug(), self.form.slug())
    }

    /// Where this scenario's screenshot belongs, relative to
    /// the spike root, grouped so pairs sit side by side.
    #[must_use]
    pub fn screenshot_path(self) -> String {
        format!("evidence/gpui/{}.png", self.id())
    }
}

/// Every scenario in registry order: surfaces in ledger
/// order, then light before dark, desktop before mobile.
#[must_use]
pub fn all_scenarios() -> Vec<Scenario> {
    let mut scenarios = Vec::with_capacity(SurfaceId::ALL.len() * 4);
    for surface in SurfaceId::ALL {
        scenarios.extend(scenarios_for(surface));
    }
    scenarios
}

/// The four scenarios for one surface: light and dark on
/// desktop and mobile.
#[must_use]
pub fn scenarios_for(surface: SurfaceId) -> Vec<Scenario> {
    let mut scenarios = Vec::with_capacity(4);
    for theme in Theme::ALL {
        for form in FormFactor::ALL {
            scenarios.push(Scenario::new(surface, theme, form));
        }
    }
    scenarios
}

/// The scenario with this id, the inverse of [`Scenario::id`].
#[must_use]
pub fn find_scenario(id: &str) -> Option<Scenario> {
    all_scenarios().into_iter().find(|scenario| scenario.id() == id)
}

// ---------------------------------------------------------------------------
// Frame, startup, memory and scroll metrics
// ---------------------------------------------------------------------------

/// A verdict that never claims more than the data supports:
/// missing and insufficient data are distinct from failing,
/// and unverified is distinct from both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Verdict {
    Pass,
    Fail,
    Missing,
    InsufficientData,
    Unverified,
    NotApplicable,
}

/// Summary of measured frame times for one scenario. Built
/// only from real samples the caller measured; there is no
/// default or estimated frame time anywhere in this module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameStats {
    pub samples: usize,
    pub mean: Duration,
    pub p50: Duration,
    pub p95: Duration,
    pub p99: Duration,
    pub max: Duration,
    /// Frames over [`FRAME_BUDGET`].
    pub over_budget: usize,
    /// Frames over [`JANK_THRESHOLD`], a missed refresh.
    pub jank: usize,
}

impl FrameStats {
    /// Summarize frame samples, or `None` when there are
    /// none. Percentiles are nearest-rank on the sorted
    /// samples, so every reported value is a frame that
    /// actually happened.
    #[must_use]
    pub fn from_samples(samples: &[Duration]) -> Option<Self> {
        if samples.is_empty() {
            return None;
        }
        let mut sorted = samples.to_vec();
        sorted.sort_unstable();
        let total: Duration = sorted.iter().sum();
        let percentile = |percent: usize| {
            let rank = (percent * sorted.len()).div_ceil(100).max(1);
            sorted[rank.min(sorted.len()) - 1]
        };
        Some(Self {
            samples: sorted.len(),
            mean: total / sorted.len() as u32,
            p50: percentile(50),
            p95: percentile(95),
            p99: percentile(99),
            max: sorted[sorted.len() - 1],
            over_budget: sorted.iter().filter(|frame| **frame > FRAME_BUDGET).count(),
            jank: sorted.iter().filter(|frame| **frame > JANK_THRESHOLD).count(),
        })
    }

    /// The budget verdict: pass only with enough samples and
    /// a 95th percentile inside [`FRAME_BUDGET`].
    #[must_use]
    pub fn verdict(self) -> Verdict {
        if self.samples < MIN_FRAME_SAMPLES {
            Verdict::InsufficientData
        } else if self.p95 <= FRAME_BUDGET {
            Verdict::Pass
        } else {
            Verdict::Fail
        }
    }
}

/// Startup timing for one launch. No pass threshold is
/// invented here; the checklist asks that startup was
/// recorded, and a budget can be set from recorded numbers
/// once they exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StartupMetrics {
    /// Cold start (no warm caches or resident process) versus
    /// warm, recorded because the two are not comparable.
    pub cold: bool,
    /// Process start to the first painted frame.
    pub to_first_frame: Option<Duration>,
    /// Process start to interactive: input accepted and the
    /// chat list usable.
    pub to_interactive: Option<Duration>,
}

impl StartupMetrics {
    /// Both milestones recorded and in order. Interactive
    /// before the first frame is a measurement bug, not a
    /// fast startup.
    #[must_use]
    pub fn is_complete(self) -> bool {
        match (self.to_first_frame, self.to_interactive) {
            (Some(first), Some(interactive)) => interactive >= first,
            _ => false,
        }
    }
}

/// Memory recorded for one scenario, as the operating system
/// reports it. Fields are optional because GPU memory is not
/// readable on every platform; an unreadable value stays
/// `None` instead of becoming a made-up zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MemoryMetrics {
    pub rss_bytes: Option<u64>,
    pub peak_rss_bytes: Option<u64>,
    pub gpu_bytes: Option<u64>,
}

impl MemoryMetrics {
    /// Recorded at all: a current resident size exists. Peak
    /// and GPU figures strengthen the record but their
    /// absence does not erase it.
    #[must_use]
    pub fn is_recorded(self) -> bool {
        self.rss_bytes.is_some()
    }

    /// Resident growth since a baseline record, signed, or
    /// `None` when either side was not recorded. The leak
    /// check over a scroll or navigation loop is this number
    /// staying near zero.
    #[must_use]
    pub fn rss_growth_since(self, baseline: Self) -> Option<i64> {
        let now = i64::try_from(self.rss_bytes?).ok()?;
        let before = i64::try_from(baseline.rss_bytes?).ok()?;
        Some(now - before)
    }
}

/// One scroll benchmark run: frame times while scrolling a
/// known distance over a known time, with the row count the
/// virtual list actually rendered, so a fast run that
/// rendered nothing cannot pass as a fast list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollMetrics {
    pub frames: FrameStats,
    pub distance_px: f32,
    pub elapsed: Duration,
    pub rows_rendered: usize,
}

impl ScrollMetrics {
    #[must_use]
    pub fn from_samples(
        samples: &[Duration],
        distance_px: f32,
        elapsed: Duration,
        rows_rendered: usize,
    ) -> Option<Self> {
        Some(Self {
            frames: FrameStats::from_samples(samples)?,
            distance_px,
            elapsed,
            rows_rendered,
        })
    }

    /// Frames per second over the run, from the sample count
    /// and elapsed time the caller measured.
    #[must_use]
    pub fn fps(self) -> f32 {
        if self.elapsed.is_zero() {
            0.0
        } else {
            self.frames.samples as f32 / self.elapsed.as_secs_f32()
        }
    }

    #[must_use]
    pub fn px_per_second(self) -> f32 {
        if self.elapsed.is_zero() {
            0.0
        } else {
            self.distance_px / self.elapsed.as_secs_f32()
        }
    }

    /// The scroll verdict is the frame budget verdict, plus
    /// the honesty conditions: the run must have moved and
    /// rendered rows.
    #[must_use]
    pub fn verdict(self) -> Verdict {
        if self.distance_px <= 0.0 || self.rows_rendered == 0 {
            Verdict::InsufficientData
        } else {
            self.frames.verdict()
        }
    }
}

/// All benchmark records for one scenario run. Every field
/// starts empty; a run only ever contains what was measured.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BenchmarkMetrics {
    pub frame: Option<FrameStats>,
    pub startup: StartupMetrics,
    pub memory: MemoryMetrics,
    pub scroll: Option<ScrollMetrics>,
}

// ---------------------------------------------------------------------------
// Screenshot capture planning
// ---------------------------------------------------------------------------

/// A screenshot that exists: where it was written and what
/// the file actually contains, recorded after capture, never
/// planned into existence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenshotArtifact {
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
}

impl ScreenshotArtifact {
    /// The artifact matches the framing it claims: same
    /// viewport dimensions and a non-empty file. A zero-byte
    /// or wrongly framed capture is not evidence.
    #[must_use]
    pub fn matches(self, scenario: Scenario) -> bool {
        self.width == scenario.viewport.width
            && self.height == scenario.viewport.height
            && self.bytes > 0
    }
}

/// Whether a planned capture can be taken headlessly, or why
/// it is still unverified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureStatus {
    /// A renderer is configured, so the caller may open the
    /// hidden window and call `capture_screenshot`. The call
    /// itself stays UNVERIFIED until it compiles and runs on
    /// the gate; this status only records that the documented
    /// preconditions are met.
    ReadyHeadless,
    /// Cannot be claimed yet, with the reason named.
    Unverified(&'static str),
}

/// A planned capture: scenario, destination path, framing,
/// and status. Planning is pure; taking the picture is the
/// window owner's job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturePlan {
    pub scenario: Scenario,
    pub path: String,
    pub viewport: Viewport,
    pub status: CaptureStatus,
}

/// Plan one capture. `renderer_configured` is the caller's
/// assertion that a `HeadlessAppContext` was built with a
/// renderer factory that returns a renderer; without it, and
/// for real-window and operating-system surfaces regardless,
/// the plan is unverified with the reason spelled out.
#[must_use]
pub fn plan_capture(scenario: Scenario, renderer_configured: bool) -> CapturePlan {
    let status = match scenario.surface.meta().capture.unverified_reason() {
        Some(reason) => CaptureStatus::Unverified(reason),
        None if renderer_configured => CaptureStatus::ReadyHeadless,
        None => CaptureStatus::Unverified(
            "UNVERIFIED: no headless renderer configured; capture_screenshot needs a \
             renderer factory, and the test-support feature is not enabled in Cargo.toml",
        ),
    };
    CapturePlan { scenario, path: scenario.screenshot_path(), viewport: scenario.viewport, status }
}

// ---------------------------------------------------------------------------
// Parity checklist
// ---------------------------------------------------------------------------

/// One line of the per-surface proof in `PARITY.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChecklistItem {
    ScreenshotLight,
    ScreenshotDark,
    ScreenshotMobile,
    KeyboardFocusOrder,
    Accessibility,
    FrameBudget,
    StartupRecorded,
    MemoryRecorded,
    ScrollBenchmark,
    UnitTests,
    NoFakeData,
}

impl ChecklistItem {
    pub const ALL: [Self; 11] = [
        Self::ScreenshotLight,
        Self::ScreenshotDark,
        Self::ScreenshotMobile,
        Self::KeyboardFocusOrder,
        Self::Accessibility,
        Self::FrameBudget,
        Self::StartupRecorded,
        Self::MemoryRecorded,
        Self::ScrollBenchmark,
        Self::UnitTests,
        Self::NoFakeData,
    ];

    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::ScreenshotLight => "screenshot-light",
            Self::ScreenshotDark => "screenshot-dark",
            Self::ScreenshotMobile => "screenshot-mobile",
            Self::KeyboardFocusOrder => "keyboard-focus-order",
            Self::Accessibility => "accessibility-role-label-state",
            Self::FrameBudget => "frame-budget-8ms",
            Self::StartupRecorded => "startup-recorded",
            Self::MemoryRecorded => "memory-recorded",
            Self::ScrollBenchmark => "scroll-benchmark",
            Self::UnitTests => "unit-tests-state",
            Self::NoFakeData => "no-fake-data-final",
        }
    }

    /// Whether the item applies to a surface at all. Only the
    /// scroll benchmark is conditional: a surface that does
    /// not scroll owes no scroll run, and asking for one
    /// would invite a fabricated number.
    #[must_use]
    pub const fn applies(self, surface: SurfaceId) -> bool {
        match self {
            Self::ScrollBenchmark => surface.meta().scrollable,
            _ => true,
        }
    }
}

/// The evidence gathered for one surface, across its four
/// scenarios. Booleans mean a person or a run verified the
/// item and the artifact exists; metrics carry their own
/// verdicts. Nothing defaults to true.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Evidence {
    pub screenshot_light: bool,
    pub screenshot_dark: bool,
    pub screenshot_mobile: bool,
    pub keyboard_focus_order: bool,
    pub accessibility: bool,
    pub frame: Option<FrameStats>,
    pub startup: StartupMetrics,
    pub memory: MemoryMetrics,
    pub scroll: Option<ScrollMetrics>,
    pub unit_tests: bool,
    pub no_fake_data: bool,
}

impl Evidence {
    /// Fold one scenario run into the evidence: a matching
    /// screenshot artifact ticks its theme and form factor,
    /// and measured metrics replace earlier ones only when
    /// the run actually recorded them.
    pub fn absorb(&mut self, record: &RunRecord) {
        if let Some(artifact) = &record.screenshot {
            if artifact.clone().matches(record.scenario) {
                match (record.scenario.theme, record.scenario.form) {
                    (Theme::Light, FormFactor::Desktop) => self.screenshot_light = true,
                    (Theme::Dark, FormFactor::Desktop) => self.screenshot_dark = true,
                    (_, FormFactor::Mobile) => self.screenshot_mobile = true,
                }
            }
        }
        if record.metrics.frame.is_some() {
            self.frame = record.metrics.frame;
        }
        if record.metrics.startup.is_complete() {
            self.startup = record.metrics.startup;
        }
        if record.metrics.memory.is_recorded() {
            self.memory = record.metrics.memory;
        }
        if record.metrics.scroll.is_some() {
            self.scroll = record.metrics.scroll;
        }
    }
}

/// One checklist line and its verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckResult {
    pub item: ChecklistItem,
    pub verdict: Verdict,
}

/// The checklist outcome for one surface. Complete means
/// every applicable item passed; unverified and missing
/// items keep a surface open, which is the point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChecklistReport {
    pub surface: SurfaceId,
    pub results: Vec<CheckResult>,
}

impl ChecklistReport {
    #[must_use]
    pub fn passed(&self) -> usize {
        self.results.iter().filter(|result| result.verdict == Verdict::Pass).count()
    }

    #[must_use]
    pub fn applicable(&self) -> usize {
        self.results.iter().filter(|result| result.verdict != Verdict::NotApplicable).count()
    }

    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.applicable() > 0 && self.passed() == self.applicable()
    }

    /// The open items, for the report a person reads: what
    /// still blocks this surface, by slug.
    #[must_use]
    pub fn open_items(&self) -> Vec<&'static str> {
        self.results
            .iter()
            .filter(|result| !matches!(result.verdict, Verdict::Pass | Verdict::NotApplicable))
            .map(|result| result.item.slug())
            .collect()
    }
}

/// Run the parity checklist for one surface against its
/// evidence. Pure: the same evidence always gives the same
/// report. Screenshot items on real-window and
/// operating-system surfaces report unverified rather than
/// missing, because no headless run can close them.
#[must_use]
pub fn run_checklist(surface: SurfaceId, evidence: &Evidence) -> ChecklistReport {
    let screenshot = |present: bool| {
        if surface.meta().capture.unverified_reason().is_some() {
            Verdict::Unverified
        } else if present {
            Verdict::Pass
        } else {
            Verdict::Missing
        }
    };
    let present = |done: bool| if done { Verdict::Pass } else { Verdict::Missing };
    let results = ChecklistItem::ALL
        .into_iter()
        .map(|item| {
            let verdict = if !item.applies(surface) {
                Verdict::NotApplicable
            } else {
                match item {
                    ChecklistItem::ScreenshotLight => screenshot(evidence.screenshot_light),
                    ChecklistItem::ScreenshotDark => screenshot(evidence.screenshot_dark),
                    ChecklistItem::ScreenshotMobile => screenshot(evidence.screenshot_mobile),
                    ChecklistItem::KeyboardFocusOrder => present(evidence.keyboard_focus_order),
                    ChecklistItem::Accessibility => present(evidence.accessibility),
                    ChecklistItem::FrameBudget => {
                        evidence.frame.map_or(Verdict::Missing, FrameStats::verdict)
                    }
                    ChecklistItem::StartupRecorded => present(evidence.startup.is_complete()),
                    ChecklistItem::MemoryRecorded => present(evidence.memory.is_recorded()),
                    ChecklistItem::ScrollBenchmark => {
                        evidence.scroll.map_or(Verdict::Missing, ScrollMetrics::verdict)
                    }
                    ChecklistItem::UnitTests => present(evidence.unit_tests),
                    ChecklistItem::NoFakeData => present(evidence.no_fake_data),
                }
            };
            CheckResult { item, verdict }
        })
        .collect();
    ChecklistReport { surface, results }
}

// ---------------------------------------------------------------------------
// Harness state
// ---------------------------------------------------------------------------

/// One finished scenario run: what was captured and what was
/// measured, either of which may legitimately be absent.
#[derive(Debug, Clone, PartialEq)]
pub struct RunRecord {
    pub scenario: Scenario,
    pub screenshot: Option<ScreenshotArtifact>,
    pub metrics: BenchmarkMetrics,
}

/// Progress over the scenario queue, as counts a report can
/// print without inventing a percentage of done-ness beyond
/// runs recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HarnessSummary {
    pub total: usize,
    pub completed: usize,
    pub pending: usize,
    pub screenshots: usize,
    pub frame_pass: usize,
    pub frame_fail: usize,
}

/// The harness queue: scenarios still to run and the records
/// of runs finished. Recording a scenario removes it from
/// the queue and replaces any earlier record for the same
/// scenario, so a re-run supersedes instead of double
/// counting.
#[derive(Debug, Clone, PartialEq)]
pub struct HarnessState {
    queue: VecDeque<Scenario>,
    results: Vec<RunRecord>,
}

impl Default for HarnessState {
    fn default() -> Self {
        Self::new()
    }
}

impl HarnessState {
    /// The full registry queued in order.
    #[must_use]
    pub fn new() -> Self {
        Self::with_scenarios(all_scenarios())
    }

    #[must_use]
    pub fn with_scenarios(scenarios: Vec<Scenario>) -> Self {
        Self { queue: scenarios.into(), results: Vec::new() }
    }

    /// The next scenario to run, without removing it; it
    /// leaves the queue when its record lands.
    #[must_use]
    pub fn next_scenario(&self) -> Option<Scenario> {
        self.queue.front().copied()
    }

    pub fn record(&mut self, record: RunRecord) {
        self.queue.retain(|scenario| *scenario != record.scenario);
        self.results.retain(|existing| existing.scenario != record.scenario);
        self.results.push(record);
    }

    #[must_use]
    pub fn results(&self) -> &[RunRecord] {
        &self.results
    }

    #[must_use]
    pub fn summary(&self) -> HarnessSummary {
        let frame_verdicts =
            self.results.iter().filter_map(|record| record.metrics.frame).map(FrameStats::verdict);
        let mut summary = HarnessSummary {
            total: self.queue.len() + self.results.len(),
            completed: self.results.len(),
            pending: self.queue.len(),
            screenshots: self.results.iter().filter(|record| record.screenshot.is_some()).count(),
            frame_pass: 0,
            frame_fail: 0,
        };
        for verdict in frame_verdicts {
            match verdict {
                Verdict::Pass => summary.frame_pass += 1,
                Verdict::Fail => summary.frame_fail += 1,
                _ => {}
            }
        }
        summary
    }

    /// Evidence for one surface, folded from every recorded
    /// run of its scenarios, ready for [`run_checklist`].
    /// The human-verified booleans (focus order,
    /// accessibility, unit tests, no fake data) stay false
    /// here; a run cannot tick those for itself.
    #[must_use]
    pub fn evidence_for(&self, surface: SurfaceId) -> Evidence {
        let mut evidence = Evidence::default();
        for record in self.results.iter().filter(|record| record.scenario.surface == surface) {
            evidence.absorb(record);
        }
        evidence
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(count: usize, millis: u64) -> Vec<Duration> {
        vec![Duration::from_millis(millis); count]
    }

    #[test]
    fn registry_is_valid_and_covers_every_surface_four_ways() {
        assert!(validate_registry().is_empty());
        let scenarios = all_scenarios();
        assert_eq!(scenarios.len(), SurfaceId::ALL.len() * 4);
        for surface in SurfaceId::ALL {
            let mine: Vec<_> =
                scenarios.iter().filter(|scenario| scenario.surface == surface).collect();
            assert_eq!(mine.len(), 4, "{}", surface.slug());
            for theme in Theme::ALL {
                for form in FormFactor::ALL {
                    assert!(mine
                        .iter()
                        .any(|scenario| scenario.theme == theme && scenario.form == form));
                }
            }
        }
    }

    #[test]
    fn scenario_ids_are_unique_and_round_trip() {
        let mut ids: Vec<String> = all_scenarios().iter().map(|scenario| scenario.id()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), SurfaceId::ALL.len() * 4);
        let scenario = Scenario::new(SurfaceId::ChatList, Theme::Dark, FormFactor::Mobile);
        assert_eq!(scenario.id(), "chat-list-dark-mobile");
        assert_eq!(find_scenario("chat-list-dark-mobile"), Some(scenario));
        assert_eq!(scenario.screenshot_path(), "evidence/gpui/chat-list-dark-mobile.png");
        assert_eq!(SurfaceId::from_slug("chat-list"), Some(SurfaceId::ChatList));
        assert_eq!(find_scenario("nope-light-desktop"), None);
    }

    #[test]
    fn mobile_viewport_is_portrait_and_desktop_is_two_pane() {
        assert!(MOBILE_VIEWPORT.aspect() >= 1.75);
        assert!(std::hint::black_box(MOBILE_VIEWPORT.width) < 804);
        assert!(std::hint::black_box(DESKTOP_VIEWPORT.width) >= 804);
        assert_eq!(FormFactor::Mobile.viewport(), MOBILE_VIEWPORT);
    }

    #[test]
    fn frame_budget_judges_p95_with_enough_samples() {
        let fast = FrameStats::from_samples(&frames(100, 4)).unwrap();
        assert_eq!(fast.verdict(), Verdict::Pass);
        assert_eq!(fast.over_budget, 0);

        let mut mixed = frames(90, 4);
        mixed.extend(frames(10, 20));
        let mixed = FrameStats::from_samples(&mixed).unwrap();
        assert_eq!(mixed.p95, Duration::from_millis(20));
        assert_eq!(mixed.verdict(), Verdict::Fail);
        assert_eq!(mixed.jank, 10);

        let few = FrameStats::from_samples(&frames(3, 1)).unwrap();
        assert_eq!(few.verdict(), Verdict::InsufficientData);
        assert_eq!(FrameStats::from_samples(&[]), None);
        assert_eq!(FRAME_BUDGET, Duration::from_millis(8));
    }

    #[test]
    fn startup_and_memory_records_stay_honest() {
        let startup = StartupMetrics {
            cold: true,
            to_first_frame: Some(Duration::from_millis(120)),
            to_interactive: Some(Duration::from_millis(300)),
        };
        assert!(startup.is_complete());
        let backwards =
            StartupMetrics { to_interactive: Some(Duration::from_millis(50)), ..startup };
        assert!(!backwards.is_complete());
        assert!(!StartupMetrics::default().is_complete());

        let baseline = MemoryMetrics { rss_bytes: Some(100), ..Default::default() };
        let later = MemoryMetrics { rss_bytes: Some(90), ..Default::default() };
        assert_eq!(later.rss_growth_since(baseline), Some(-10));
        assert_eq!(MemoryMetrics::default().rss_growth_since(baseline), None);
        assert!(!MemoryMetrics::default().is_recorded());
    }

    #[test]
    fn scroll_metrics_derive_rates_and_require_movement() {
        let scroll =
            ScrollMetrics::from_samples(&frames(120, 5), 2400.0, Duration::from_secs(2), 900)
                .unwrap();
        assert_eq!(scroll.fps(), 60.0);
        assert_eq!(scroll.px_per_second(), 1200.0);
        assert_eq!(scroll.verdict(), Verdict::Pass);

        let still =
            ScrollMetrics::from_samples(&frames(120, 5), 0.0, Duration::from_secs(2), 900).unwrap();
        assert_eq!(still.verdict(), Verdict::InsufficientData);
        assert_eq!(ScrollMetrics::from_samples(&[], 10.0, Duration::from_secs(1), 1), None);
    }

    #[test]
    fn capture_plans_name_why_they_are_unverified() {
        let chat = Scenario::new(SurfaceId::ChatList, Theme::Light, FormFactor::Desktop);
        let plan = plan_capture(chat, false);
        assert!(matches!(plan.status, CaptureStatus::Unverified(reason)
            if reason.contains("test-support")));
        assert_eq!(plan_capture(chat, true).status, CaptureStatus::ReadyHeadless);
        assert_eq!(plan.path, "evidence/gpui/chat-list-light-desktop.png");

        let tray = Scenario::new(SurfaceId::TrayMenu, Theme::Dark, FormFactor::Desktop);
        assert!(matches!(plan_capture(tray, true).status, CaptureStatus::Unverified(_)));
        let call = Scenario::new(SurfaceId::CallOverlay, Theme::Dark, FormFactor::Mobile);
        assert!(matches!(plan_capture(call, true).status, CaptureStatus::Unverified(_)));
    }

    #[test]
    fn checklist_passes_only_on_full_evidence() {
        let evidence = Evidence {
            screenshot_light: true,
            screenshot_dark: true,
            screenshot_mobile: true,
            keyboard_focus_order: true,
            accessibility: true,
            frame: FrameStats::from_samples(&frames(60, 4)),
            startup: StartupMetrics {
                cold: false,
                to_first_frame: Some(Duration::from_millis(80)),
                to_interactive: Some(Duration::from_millis(200)),
            },
            memory: MemoryMetrics { rss_bytes: Some(50_000_000), ..Default::default() },
            scroll: ScrollMetrics::from_samples(
                &frames(120, 5),
                2400.0,
                Duration::from_secs(2),
                900,
            ),
            unit_tests: true,
            no_fake_data: true,
        };
        let report = run_checklist(SurfaceId::ChatList, &evidence);
        assert!(report.is_complete());
        assert!(report.open_items().is_empty());

        let empty = run_checklist(SurfaceId::ChatList, &Evidence::default());
        assert!(!empty.is_complete());
        assert_eq!(empty.passed(), 0);
        assert!(empty.open_items().contains(&"screenshot-light"));
        assert!(empty.open_items().contains(&"frame-budget-8ms"));
    }

    #[test]
    fn checklist_marks_os_screenshots_unverified_and_scroll_not_applicable() {
        let tray = run_checklist(SurfaceId::TrayMenu, &Evidence::default());
        let shot = tray
            .results
            .iter()
            .find(|result| result.item == ChecklistItem::ScreenshotLight)
            .unwrap();
        assert_eq!(shot.verdict, Verdict::Unverified);
        let scroll = tray
            .results
            .iter()
            .find(|result| result.item == ChecklistItem::ScrollBenchmark)
            .unwrap();
        assert_eq!(scroll.verdict, Verdict::NotApplicable);
        assert_eq!(tray.applicable(), ChecklistItem::ALL.len() - 1);
    }

    #[test]
    fn harness_queue_records_reruns_and_folds_evidence() {
        let mut harness = HarnessState::with_scenarios(scenarios_for(SurfaceId::ChatList));
        assert_eq!(harness.summary().total, 4);
        let first = harness.next_scenario().unwrap();
        assert_eq!(first.theme, Theme::Light);
        assert_eq!(first.form, FormFactor::Desktop);

        let artifact = ScreenshotArtifact {
            path: first.screenshot_path(),
            width: first.viewport.width,
            height: first.viewport.height,
            bytes: 12_345,
        };
        let record = RunRecord {
            scenario: first,
            screenshot: Some(artifact),
            metrics: BenchmarkMetrics {
                frame: FrameStats::from_samples(&frames(60, 4)),
                ..Default::default()
            },
        };
        harness.record(record.clone());
        harness.record(record);
        let summary = harness.summary();
        assert_eq!(summary.completed, 1);
        assert_eq!(summary.pending, 3);
        assert_eq!(summary.screenshots, 1);
        assert_eq!(summary.frame_pass, 1);

        let evidence = harness.evidence_for(SurfaceId::ChatList);
        assert!(evidence.screenshot_light);
        assert!(!evidence.screenshot_dark);
        assert!(evidence.frame.is_some());
        assert!(!evidence.unit_tests);
    }

    #[test]
    fn wrongly_framed_screenshot_is_not_evidence() {
        let scenario = Scenario::new(SurfaceId::Shell, Theme::Light, FormFactor::Desktop);
        let wrong = ScreenshotArtifact {
            path: scenario.screenshot_path(),
            width: MOBILE_VIEWPORT.width,
            height: MOBILE_VIEWPORT.height,
            bytes: 999,
        };
        assert!(!wrong.clone().matches(scenario));
        let mut evidence = Evidence::default();
        evidence.absorb(&RunRecord {
            scenario,
            screenshot: Some(wrong),
            metrics: BenchmarkMetrics::default(),
        });
        assert!(!evidence.screenshot_light);
    }
}

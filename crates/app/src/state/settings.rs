//! Settings domain state: the settings section navigation
//! and the user preference values the settings pages edit.
//! Owned by [`crate::state::App`] as `app.settings`; see
//! MODULES.md rule 1 and docs/STATE-FIELDS.md for the
//! partition map.

use super::TreatmentOverride;

/// The settings tab navigation state: the page showing and
/// the parents it was drilled into from, innermost last.
/// A page drilled into from another page (Custom Theme from
/// Advanced, Advanced from the Privacy app-lock pointer)
/// pushes its parent, and the back step pops to it. Empty
/// parents mean the parent is the settings home list.
/// Sub-pages inside a page (Privacy, Notifications, Help,
/// blocked) keep their own parent state and never enter
/// this stack.
pub(crate) struct SettingsTabState {
    pub(crate) tab: &'static str,
    pub(crate) parents: Vec<&'static str>,
}

/// Settings state, partitioned out of the root `App` struct
/// at modularization step 3c.
pub(crate) struct SettingsState {
    /// The Settings panel search text; it filters the panel
    /// rows only (settings.rs).
    pub(crate) settings_search: String,
    /// The user's font-size preference (Settings, Appearance):
    /// a percent of the designed UI size, persisted in
    /// settings.json. The shell applies it as the render
    /// zoom, the only scale on the designed size (see
    /// [`effective_pixels_per_point`]).
    #[allow(dead_code)]
    pub(crate) zoom_percent: u32,
    pub(crate) enter_sends: bool,
    /// Composer spell checking: underline
    /// misspellings in the draft. Persisted in settings.json.
    pub(crate) spell_check: bool,
    /// The personal dictionary: words the user
    /// added, persisted in settings.json.
    pub(crate) spell_personal: Vec<String>,
    /// The personal dictionary as edited in Settings: one
    /// comma-separated line; parsed into `spell_personal`
    /// whenever it changes.
    pub(crate) spell_personal_text: String,
    /// The built spell checker, lazily constructed on first
    /// composer use (the dictionaries parse once per run).
    pub(crate) spell_checker: Option<crate::spell::SpellChecker>,
    /// The chat whose names were last seeded into the
    /// checker (chat titles and the session name directory
    /// join the known words per open chat).
    pub(crate) spell_names_chat: Option<u64>,
    /// Replace text emoticons with emoji while typing in
    /// the composer. Persisted in settings.json.
    pub(crate) replace_emoticons: bool,
    /// Animated images move on their own: a GIF in the
    /// viewer starts playing on sight and loops. Off, a
    /// GIF wears the video transport and waits for a play
    /// press like any video. Persisted in settings.json.
    pub(crate) animated_autoplay: bool,
    pub(crate) settings_tab: SettingsTabState,
    pub(crate) notify_messages: bool,
    pub(crate) notify_groups: bool,
    /// Status-post notifications (Settings > Notifications >
    /// Status). Off by default, the native default.
    pub(crate) notify_status: bool,
    /// Incoming-call notifications (Settings > Notifications
    /// > Calls).
    pub(crate) notify_calls: bool,
    pub(crate) notify_sound: bool,
    /// Play a sound when an outgoing message is sent
    /// (Settings > Notifications). Off by default.
    pub(crate) notify_outgoing_sound: bool,
    pub(crate) notify_preview: bool,
    pub(crate) read_receipts: bool,
    /// The account default disappearing-messages timer in
    /// seconds (0 is off), set in Settings > Privacy. Live mode
    /// sends it to WhatsApp; demo mode seeds it onto groups
    /// created here.
    pub(crate) default_ephemeral_secs: u32,
    /// Whether the chat area paints its doodle background
    /// (Settings > Appearance), on by default.
    pub(crate) chat_doodle: bool,
    /// Appearance fine-tuning from the --saturation and
    /// --contrast launch flags (QA captures only), applied over
    /// the active theme's tokens via
    /// `core::theme::Tokens::adjust`. Defaults are 1.0 / 1.0.
    pub(crate) saturation: f32,
    /// See `saturation`.
    pub(crate) contrast: f32,
    /// This run's QA treatment overrides;
    /// all unset outside candidate captures.
    pub(crate) treatment_override: TreatmentOverride,
    /// Link previews for links this user sends (Settings >
    /// Privacy & Security). When ON, the backend fetches the
    /// first URL in an outgoing text message and attaches the
    /// preview other clients expect a sender to generate.
    /// Received links are still never fetched (a fetch would
    /// hand the sender the user's address and online timing);
    /// received previews render only from fields the sender's
    /// client attached.
    pub(crate) link_previews: bool,
    /// The `link_previews` value last handed to the running
    /// backend, so the per-frame sync in `extras` sends the
    /// `SetLinkPreviews` command once per change (and once per
    /// session, on the first frame the session is linked and
    /// synced) instead of on every frame. `None` while no
    /// session has been told yet.
    pub(crate) link_previews_synced: Option<bool>,
    /// Last persisted notification-toggle tuple (persist on change).
    pub(crate) notify_snapshot: Option<(bool, bool, bool, bool, bool, bool, bool)>,
    // ---- whatNext advanced settings (Settings > Advanced,
    // separate from the WhatsApp settings; persisted in
    // settings.json under advanced_* keys) ----
    /// Rendering backend chosen for the next launch:
    /// "glow" (OpenGL) or "wgpu" (Vulkan/Metal/DX12).
    /// Read in main before the window is created.
    pub(crate) advanced_renderer: String,
    /// Render resolution scale in percent (75..150),
    /// applied live as the egui zoom factor over the
    /// display's own scaling.
    pub(crate) advanced_render_scale: u32,
    /// Frame rate cap in fps; 0 is uncapped.
    pub(crate) advanced_frame_cap: u32,
    /// Interface animations on or off (off completes
    /// every animation instantly).
    pub(crate) advanced_animations: bool,
    /// Longest side, in pixels, a decoded display photo
    /// keeps (512, 1024 or 2048): media quality.
    pub(crate) advanced_media_cap: u32,
    /// Texture cache size scale in percent (50..400)
    /// over the built-in entry caps.
    pub(crate) advanced_cache_scale: u32,
    /// Debug logging on the next launch (verbose tracing
    /// to the data dir; the inspector stays a debug-build
    /// surface).
    pub(crate) advanced_debug: bool,
    /// App lock (Settings > Advanced, whatNext's own
    /// settings): when on, the lock screen gates the
    /// whole window at launch and on demand. The code
    /// is the one local lock code (core::lockcode);
    /// only its salted digest persists. This is a
    /// casual-access gate, not encryption.
    pub(crate) app_lock_enabled: bool,
    /// Last frame start, for the frame rate cap throttle.
    pub(crate) advanced_last_frame: Option<std::time::Instant>,
    /// The opt-in Custom Theme choice (whatNext settings,
    /// separate from the WhatsApp settings rows). Default
    /// off: the native tables paint exactly. Persisted in
    /// settings.json under `custom_theme`.
    pub(crate) custom_theme: core::theme::CustomTheme,
}

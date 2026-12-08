//! Settings domain state: the settings section navigation
//! and the user preference values the settings pages edit.
//! Owned by [`crate::state::App`] as `app.settings`; see
//! MODULES.md rule 1 and docs/STATE-FIELDS.md for the
//! partition map.

use super::TreatmentOverride;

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
    pub(crate) settings_tab: &'static str,
    pub(crate) notify_messages: bool,
    pub(crate) notify_groups: bool,
    pub(crate) notify_sound: bool,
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
    /// Media upload quality (Settings > Chats): false is
    /// Standard (photos recompress to a 1600 px long edge
    /// on send), true is HD (4096 px). Persisted.
    pub(crate) media_upload_hd: bool,
    /// Auto-download quality: 0 Auto, 1 Standard (the wire
    /// thumbnail paints, full bytes wait for the viewer),
    /// 2 HD (full bytes fetch on view). Persisted.
    pub(crate) auto_download_quality: u8,
    /// Auto-download media: full photos fetch on view.
    pub(crate) auto_download_photos: bool,
    /// Auto-download media: video posters and, at Auto/HD
    /// quality, video bytes fetch on view.
    pub(crate) auto_download_videos: bool,
    /// Default chat theme: 0 the app theme's own chat
    /// ground, 1..=6 a wallpaper tint (see
    /// [`default_chat_theme_rgb`]). Persisted.
    pub(crate) default_chat_theme: u8,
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
    pub(crate) notify_snapshot: Option<(bool, bool, bool, bool)>,
}

/// The wallpaper tint a default chat theme paints over
/// the conversation ground, per scheme; `None` for the
/// default theme (the app theme's own `bg_chat`).
pub(crate) fn default_chat_theme_rgb(theme: u8, dark: bool) -> Option<(u8, u8, u8)> {
    let (dark_rgb, light_rgb) = match theme {
        1 => ((0x2A, 0x24, 0x1C), (0xF3, 0xE9, 0xD7)), // sand
        2 => ((0x1E, 0x2B, 0x22), (0xE2, 0xEF, 0xE4)), // sage
        3 => ((0x1C, 0x27, 0x33), (0xE0, 0xEC, 0xF7)), // sky
        4 => ((0x33, 0x21, 0x26), (0xF9, 0xE6, 0xEC)), // rose
        5 => ((0x28, 0x22, 0x38), (0xEB, 0xE6, 0xF7)), // lilac
        6 => ((0x24, 0x28, 0x2E), (0xE8, 0xEB, 0xEF)), // slate
        _ => return None,
    };
    Some(if dark { dark_rgb } else { light_rgb })
}

#[cfg(test)]
mod tests {
    use super::default_chat_theme_rgb;

    #[test]
    fn default_chat_theme_tints_resolve_per_scheme() {
        assert_eq!(default_chat_theme_rgb(0, true), None);
        assert_eq!(default_chat_theme_rgb(7, false), None);
        for theme in 1..=6 {
            assert!(default_chat_theme_rgb(theme, true).is_some());
            assert!(default_chat_theme_rgb(theme, false).is_some());
            assert_ne!(
                default_chat_theme_rgb(theme, true),
                default_chat_theme_rgb(theme, false)
            );
        }
    }
}

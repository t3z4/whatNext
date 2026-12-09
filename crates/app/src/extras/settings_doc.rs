//! The settings document round trip: applying a
//! parsed settings.json to the app state and writing
//! it back. Free functions over `App`, called through
//! the thin `impl App` wrappers in `extras.rs` (the
//! impl-App fence freezes new impl blocks).

use super::*;

/// Applies one parsed settings document to the app state:
/// the load half of the settings round trip, exactly what
/// [`App::load_persisted_state`] runs over settings.json.
/// Split out so tests can run a document produced by
/// [`App::settings_json`] through the real load path without
/// touching the real data dir. Keys this build no
/// longer writes (a stored "seed" or "features" entry from
/// before) are ignored, never an error.
pub(super) fn apply_settings_document(app: &mut App, v: &serde_json::Value) {
    apply_basic_settings(app, v);
    apply_advanced_settings(app, v);
    apply_theme_settings(app, v);
    apply_notify_and_services(app, v);
    apply_profile_and_drafts(app, v);
}

/// The WhatsApp-facing preference keys.
fn apply_basic_settings(app: &mut App, v: &serde_json::Value) {
    app.settings.read_receipts = v["read_receipts"].as_bool().unwrap_or(true);
    app.settings.enter_sends = v["enter_sends"].as_bool().unwrap_or(true);
    app.settings.spell_check = v["spell_check"].as_bool().unwrap_or(true);
    if let Some(words) = v["spell_personal"].as_array() {
        app.settings.spell_personal =
            words.iter().filter_map(|w| w.as_str().map(ToOwned::to_owned)).collect();
        app.settings.spell_personal_text = app.settings.spell_personal.join(", ");
    }
    app.settings.replace_emoticons = v["replace_emoticons"].as_bool().unwrap_or(true);
    app.settings.animated_autoplay = v["animated_autoplay"].as_bool().unwrap_or(true);
    app.chatlist.keep_archived = v["keep_archived"].as_bool().unwrap_or(true);
    // Only the protocol's own durations load: any other
    // stored value (hand-edited, or wide enough to wrap a
    // u32) is off, never a timer no surface can show.
    app.settings.default_ephemeral_secs = clamp_choice(
        v["default_ephemeral_secs"].as_u64(),
        &core::model::EPHEMERAL_OPTIONS,
        0,
    );
    app.settings.chat_doodle = v["chat_doodle"].as_bool().unwrap_or(true);
    app.settings.link_previews = v["link_previews"].as_bool().unwrap_or(true);
}

/// The whatNext Advanced keys, clamped on load.
fn apply_advanced_settings(app: &mut App, v: &serde_json::Value) {
    // whatNext advanced settings: every value is
    // clamped to the offered set on load, so a hand
    // edited or stale document can never put the app
    // in a state the Advanced page cannot show.
    app.settings.advanced_renderer = match v["advanced_renderer"].as_str() {
        // Windows builds carry no wgpu renderer, so a
        // stored wgpu choice clamps to glow there.
        Some("wgpu") if cfg!(not(windows)) => "wgpu".to_owned(),
        _ => "glow".to_owned(),
    };
    app.settings.advanced_render_scale =
        clamp_choice(v["advanced_render_scale"].as_u64(), &[75, 90, 100, 110, 125, 150], 100);
    app.settings.advanced_frame_cap =
        clamp_choice(v["advanced_frame_cap"].as_u64(), &[0, 30, 60, 120], 0);
    app.settings.advanced_animations = v["advanced_animations"].as_bool().unwrap_or(true);
    app.settings.advanced_media_cap =
        clamp_choice(v["advanced_media_cap"].as_u64(), &[512, 1024, 2048], 1024);
    app.settings.advanced_cache_scale =
        clamp_choice(v["advanced_cache_scale"].as_u64(), &[50, 100, 200, 400], 100);
    app.settings.advanced_debug = v["advanced_debug"].as_bool().unwrap_or(false);
    if app.settings.advanced_debug {
        app.shell.debug.mode = true;
    }
    crate::media::set_display_photo_cap(app.settings.advanced_media_cap);
    app.apply_cache_scale();
}

/// The theme choice, the opt-in Custom Theme, and
/// the retired-key migrations around them.
fn apply_theme_settings(app: &mut App, v: &serde_json::Value) {
    // A stored "zoom_percent" key (written while the app
    // carried its own 80-120% render zoom) is a retired
    // key now: zoom belongs to the OS, so it is never
    // read, and the next save drops it.
    // A stored "list_panel_width" key (written while the
    // list split could be dragged) is a retired key now:
    // the panel width is fixed at the measured native
    // width, so it is never read, and the next save drops
    // it.
    // The theme choice: ThemeId's own deserialization
    // maps retired palette names and anything unrecognized
    // onto Dark instead of failing, so any string the file
    // carries loads; a non-string value keeps the current
    // choice.
    if let Some(theme) = v
        .get("theme")
        .and_then(|raw| serde_json::from_value::<core::theme::ThemeId>(raw.clone()).ok())
    {
        app.shell.theme_choice = theme;
    }
    // The opt-in Custom Theme: absent in documents from
    // before the feature, which loads as the disabled
    // native theme. A malformed value keeps the current
    // choice instead of failing the load.
    if let Some(theme) = v
        .get("custom_theme")
        .and_then(|raw| serde_json::from_value::<core::theme::CustomTheme>(raw.clone()).ok())
    {
        app.settings.custom_theme = theme;
    }
    // A stored "theme_preset" key (written while presets
    // existed) is a retired key now: it is never read, and
    // the next save drops it. A preset name in the theme
    // field itself already degraded to Dark through the
    // ThemeId load above.
    // A stored "settings_tab" naming the removed
    // Appearance page migrates to the Chats page, where
    // the theme row now lives: the load never leaves the
    // app pointing at a page that no longer exists, and
    // the key is never written back (settings_json does
    // not emit it), so the next save drops it.
    if v["settings_tab"].as_str() == Some("Appearance") {
        app.settings.settings_tab.tab = "Chats";
    }
}

/// Notification toggles, the lock code, tray and
/// autostart, the legacy blocked copy, language,
/// and the update check state.
fn apply_notify_and_services(app: &mut App, v: &serde_json::Value) {
    app.settings.notify_messages = v["notify_messages"].as_bool().unwrap_or(true);
    app.settings.notify_groups = v["notify_groups"].as_bool().unwrap_or(true);
    app.settings.notify_status = v["notify_status"].as_bool().unwrap_or(false);
    app.settings.notify_calls = v["notify_calls"].as_bool().unwrap_or(true);
    app.settings.notify_sound = v["notify_sound"].as_bool().unwrap_or(true);
    app.settings.notify_outgoing_sound = v["notify_outgoing_sound"].as_bool().unwrap_or(false);
    // The constructor default is false (message text
    // in OS notifications is the privacy-sensitive
    // behavior), so the loader fallback must agree: a
    // settings file written without this key must not
    // silently turn previews on.
    app.settings.notify_preview = v["notify_preview"].as_bool().unwrap_or(false);
    // The lock code's persisted parts: salt and digest
    // only, never the code (see core::lockcode). A
    // malformed pair loads as no code, the state every
    // surface treats as "no code set".
    app.session.lock_code = match (v["lock_salt"].as_str(), v["lock_hash"].as_str()) {
        (Some(salt), Some(hash)) => core::lockcode::LockCode::from_parts(salt, hash),
        _ => None,
    };
    // App lock: enabled only counts with a code to
    // unlock with. A stored true with no verifier
    // (hand-edited, or the code removed) loads as
    // off, so the window can never lock itself shut
    // with no way in.
    app.settings.app_lock_enabled =
        v["app_lock_enabled"].as_bool().unwrap_or(false) && app.session.lock_code.is_some();
    if app.settings.app_lock_enabled {
        app.session.app_locked = true;
    }
    // Tray residence is on by default: the constructor
    // default is true, so the loader fallback must agree; a settings
    // file written without this key must not silently turn it off. A
    // stored false is honored only from a stamped
    // document: builds before the stamp
    // emitted the key unconditionally from a default-off
    // constructor and rewrote the document on ordinary
    // settings changes, so an unstamped false is the old
    // default persisted by accident, not a choice. A
    // stamped false is a choice this
    // build's user actually made, and it keeps winning.
    let stamped = v["doc_version"].as_u64().is_some_and(|n| n >= SETTINGS_DOC_VERSION);
    app.services.tray_residence = match v["tray_residence"].as_bool() {
        Some(stored) if stamped => stored,
        _ => true,
    };
    app.services.autostart = v["autostart"].as_bool().unwrap_or(false);
    // Legacy blocked-contact copy: older builds
    // persisted the blocked set here, as
    // chat ids; the set's home is now the encrypted
    // archive (see `App::start_live`, which migrates
    // this copy into the store on the first live
    // start and never writes it back: settings_json
    // no longer emits the field, so the next settings
    // save scrubs it from this file). Reading it here
    // keeps the panel's pre-connect display working
    // until that migration runs. Chat ids are stored,
    // not JIDs: the panel reasons in ids.
    if let Some(blocked) = v["blocked_chats"].as_array() {
        app.session.blocked_chats = blocked.iter().filter_map(serde_json::Value::as_u64).collect();
    }
    // No "motion" read here: the Motion preference was
    // removed in wave 0.6.0 ; a stored key from
    // older builds is ignored by the loader and scrubbed
    // on the next save, like every retired key.
    // The stored language choice is the locale override.
    crate::i18n::note_settings_language(&v["language"]);
    if let Some(u) = v["update_last_check"].as_u64() {
        app.services.update.last_check = u;
    }
    app.services.update.auto_check = v["update_auto_check"].as_bool().unwrap_or(true);
}

/// The my-profile seed, composer drafts, and
/// comment drafts.
fn apply_profile_and_drafts(app: &mut App, v: &serde_json::Value) {
    // "My profile" identity: seed the editor state
    // once from the persisted keys. In live mode these
    // are only a cache of the last account read-back
    // (the editor shows its loading state until the
    // fresh read-back lands, so the cache is never
    // presented as the account's current values); in
    // demo mode they are the values themselves. Absent
    // keys leave the defaults (empty name/about, no
    // photo).
    if let Some(n) = v["my_name"].as_str() {
        app.panels.my_profile.name = n.to_owned();
    }
    if let Some(a) = v["my_about"].as_str() {
        app.panels.my_profile.about = a.to_owned();
    }
    if let Some(e) = v["my_about_emoji"].as_str() {
        app.panels.my_profile.about_emoji = e.to_owned();
    }
    app.panels.my_profile.about_expiry_secs = v["my_about_expiry_secs"].as_u64();
    if let Some(p) = v["my_photo_path"].as_str() {
        if !p.is_empty() {
            app.panels.my_profile.photo_path = Some(p.to_owned());
        }
    }
    // Composer drafts, parked per chat id: the document
    // the writer produces composes the parked map plus the
    // open chat's draft under its own id, and the load puts
    // them all back in the parked map (the open chat's is
    // moved into the composer by restore_open_draft, at the
    // end of the settings load). Whitespace-only entries
    // carry no draft and are skipped, the parking rule in
    // switch_composer_chat applied on the way in.
    if let Some(drafts) = v["drafts"].as_object() {
        for (id, text) in drafts {
            if let (Ok(id), Some(text)) = (id.parse::<u64>(), text.as_str()) {
                if !text.trim().is_empty() {
                    app.conversation.composer.chat_drafts.insert(id, text.to_owned());
                }
            }
        }
    }
    crate::comment_drafts::load(app, v);
}

/// Moves the open chat's draft out of the parked map into
/// the composer. The settings load parks every draft by
/// chat id, the open chat's included, but the composer
/// holds the open one directly (and the chat list reads it
/// from there for the selected row). Runs at the end of the
/// settings load, before any chat switch can park state
/// again. A draft the constructor already placed (the
/// --demo-draft QA hook) wins; the parked copy then stays
/// parked and resurfaces on the next switch back.
pub(super) fn restore_open_draft(app: &mut App) {
    let selected = app.chatlist.selected_chat;
    let mut restored = false;
    if app.conversation.composer.draft.is_empty() {
        if let Some(draft) = app.conversation.composer.chat_drafts.remove(&selected) {
            app.conversation.composer.draft = draft;
            restored = true;
        }
    }
    // The restored draft's comment target rides with
    // it, or the draft's Send would go out as an
    // ordinary post (see comment_drafts).
    if restored {
        crate::comment_drafts::restore_open_target(app, selected);
    }
}

/// Persists the settings the user can change (privacy toggles,
/// appearance fine-tuning, feature configuration). Returns the
/// save error: most callers have nothing to roll back and
/// ignore it, but a caller that already changed OS state on
/// the assumption the save landed (the autostart switch)
/// must revert on failure. The failure is logged here, at
/// the shared boundary, so a caller that ignores the return
/// still leaves a diagnostic; the settings document itself
/// is never logged.
pub(super) fn persist_settings(document: &serde_json::Value) -> std::io::Result<()> {
    let result = write_json_file(&backend::data_dir().join("settings.json"), &document.to_string());
    if let Err(error) = &result {
        tracing::warn!("could not save settings: {error}");
    }
    result
}

/// The settings document exactly as [`App::persist_settings`]
/// writes it. Split out so tests can verify what a state
/// change puts on disk without touching the real data dir.
pub(super) fn settings_json(app: &App) -> serde_json::Value {
    let mut doc = serde_json::json!({
        // The format stamp, written on every save from
        // this build on: its absence is how
        // the loader knows a document predates the stamp
        // and which of its stored values are ambient
        // rather than chosen (see the tray rule in
        // `apply_settings_document`).
        "doc_version": SETTINGS_DOC_VERSION,
        "read_receipts": app.settings.read_receipts,
        "enter_sends": app.settings.enter_sends,
        "spell_check": app.settings.spell_check,
        "spell_personal": app.settings.spell_personal,
        "replace_emoticons": app.settings.replace_emoticons,
        "animated_autoplay": app.settings.animated_autoplay,
        "keep_archived": app.chatlist.keep_archived,
        "default_ephemeral_secs": app.settings.default_ephemeral_secs,
        "chat_doodle": app.settings.chat_doodle,
        "link_previews": app.settings.link_previews,
        "advanced_renderer": app.settings.advanced_renderer,
        "advanced_render_scale": app.settings.advanced_render_scale,
        "advanced_frame_cap": app.settings.advanced_frame_cap,
        "advanced_animations": app.settings.advanced_animations,
        "advanced_media_cap": app.settings.advanced_media_cap,
        "advanced_cache_scale": app.settings.advanced_cache_scale,
        "advanced_debug": app.settings.advanced_debug,
        "theme": app.shell.theme_choice,
        "custom_theme": app.settings.custom_theme,
        "drafts": crate::comment_drafts::drafts_document(app),
        "draft_comment_targets": crate::comment_drafts::document(app),
        // No "seed" here: the built-in
        // schemes are fixed palettes from the canonical
        // seed constant, so there is no user seed to write.
        // Omitting the key also scrubs the stored copy
        // older builds wrote, on the next save; the loader
        // tolerates a stored key by ignoring it.
        "notify_messages": app.settings.notify_messages,
        "notify_groups": app.settings.notify_groups,
        "notify_status": app.settings.notify_status,
        "notify_calls": app.settings.notify_calls,
        "notify_sound": app.settings.notify_sound,
        "notify_outgoing_sound": app.settings.notify_outgoing_sound,
        "notify_preview": app.settings.notify_preview,
        // The lock code's verifier parts (salt + digest;
        // the code itself is never written anywhere) and the
        // tray switch. The lock keys are omitted entirely
        // when no code is set, so removing the code removes
        // its trace.
        "lock_salt": app.session.lock_code.as_ref().map(|c| c.salt()),
        "lock_hash": app.session.lock_code.as_ref().map(|c| c.digest()),
        "tray_residence": app.services.tray_residence, "autostart": app.services.autostart,
        // No "blocked_chats" here: the set persists in the
        // encrypted archive store, not in this plaintext file.
        // Omitting the field also scrubs
        // the legacy copy older builds wrote, on the next
        // save.
        // No "motion" here: the preference was removed in
        // wave 0.6.0 ; omitting the key scrubs the
        // stored copy older builds wrote, on the next save.
        "language": crate::i18n::language_override().map(|l| l.code()),
        // No "list_panel_width" here: the panel width is
        // fixed, so there is no split position to write;
        // a stored key from older builds is ignored by
        // the loader and scrubbed on this save.
        "update_last_check": app.services.update.last_check,
        "update_auto_check": app.services.update.auto_check,
        // No "features" here: the features
        // are built in with no switches, so there are no
        // flags to write; a stored key from older builds is
        // ignored by the loader and scrubbed on this save.
        "my_name": app.panels.my_profile.name,
        "my_about": app.panels.my_profile.about,
        "my_about_emoji": app.panels.my_profile.about_emoji,
        "my_about_expiry_secs": app.panels.my_profile.about_expiry_secs,
        "my_photo_path": app.panels.my_profile.photo_path,
    });
    // Inserted after the macro: the document literal
    // sits at the json macro's recursion limit, and
    // one more key inside it does not compile.
    doc["app_lock_enabled"] = serde_json::json!(app.settings.app_lock_enabled);
    doc
}

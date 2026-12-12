//! Core interface strings for the GPUI shell, English and
//! Indonesian, behind one facade: [`t`].
//!
//! The strings are copied verbatim from the shipping locale
//! catalogs (`crates/app/locales/<domain>.toml` for English,
//! `crates/app/locales/id/<domain>.toml` for Indonesian, 1482
//! keys each and complete against each other), keeping the
//! exact dotted keys the egui shell already looks up, so a
//! surface migrates by key and never re-translates. Between
//! this central catalog (1829 keys) and the module tables in
//! `calls`, `channels`, `communities` and `status` (227
//! keys, no key in two tables), every one of the 1482 egui
//! keys resolves in both locales, plus 574 keys only
//! GPUI carries. Extend this table
//! by copying a key and both of its values from those files,
//! never by inventing wording here: the parity tests below
//! keep the two tables key-identical and pin the counts, and
//! a value that drifts from the catalog is a bug, not a
//! variant. The exceptions are a native settings page the
//! egui shell folded elsewhere (Account, Storage, wallpaper,
//! font size, backup, history) and the info-drawer lines the
//! egui catalogs never carried (the broadcast title, the
//! business and reported loading lines, the members,
//! group-settings, starred and no-contacts empty states,
//! the admin badge, the encryption and chat-lock
//! prose, and the attach wrong-kind refusal the egui
//! staging never needed): their English wording is the
//! paint itself and
//! their Indonesian is authored here in the catalogs' style,
//! because no egui string exists to copy. Three copied keys
//! also word the GPUI paint itself rather than the egui line
//! (`advanced_page.renderer_note`, `profile.my_change_photo`,
//! and the Indonesian app-lock digit lines); every other
//! shared key matches the locale files verbatim, which the
//! value guards below check key by key against the files
//! themselves, not against a sample. The chat-row state
//! words (`chats.row_pinned`, `chats.row_muted`) are
//! GPUI-only: no egui key carries the adjective, so their
//! Indonesian takes the catalogs' passive forms
//! (`Disematkan`, `dibisukan`) in label case. The archived
//! empty title (`chats.archived_empty`) is GPUI-only the
//! same way: the egui catalogs carry no such line, so its
//! wording is the one the search and chat-list empty
//! states already painted, now in one place. The media
//! picker, gallery and viewer sheets, the shell toasts,
//! menus, confirms and focus labels, and the composer
//! accessibility words joined the same way in batch 30;
//! the business pages the egui shell never sliced (tools,
//! cart, orders, away and greeting, quick replies,
//! payments, the catalog editor) joined in batch 36 the
//! same way, their English the standing paint:
//! where an egui key already carried the line the paint
//! resolves through it, and the rest are GPUI-only keys
//! whose English is the standing paint and whose
//! Indonesian is authored here in the catalogs' style.
//!
//! Both tables are sorted by key and searched by binary
//! search; lookups borrow, so a label costs no allocation.
//! Placeholders use the catalogs' `{name}` form and are
//! filled by [`tf`]; counted strings go through [`plural`].

/// A shipped interface locale. English is the source locale;
/// Indonesian carries WhatsApp's own Indonesian wording where
/// native has the string, exactly as the catalogs record it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Locale {
    #[default]
    En,
    Id,
}

impl Locale {
    /// Every shipped locale, source first.
    pub const ALL: [Locale; 2] = [Locale::En, Locale::Id];

    /// The settings-document code for this locale.
    pub fn code(self) -> &'static str {
        match self {
            Locale::En => "en",
            Locale::Id => "id",
        }
    }

    /// Parses a locale code (`id`, `id-ID`, `id_ID.UTF-8`,
    /// `en-US`) down to its language and maps it to a shipped
    /// locale; `None` for a language with no shipped catalog.
    /// The legacy Indonesian code `in` resolves too. Same
    /// contract as `Locale::from_code` in the egui shell.
    pub fn from_code(code: &str) -> Option<Locale> {
        let language = code.trim().split(['_', '-', '.', '@']).next()?.to_ascii_lowercase();
        match language.as_str() {
            "en" => Some(Locale::En),
            "id" | "in" => Some(Locale::Id),
            _ => None,
        }
    }

    /// The system locale: the POSIX locale variables
    /// in the egui shell's order first, then the
    /// platform's own statement where those variables
    /// stand unset (the Windows per-user locale name,
    /// the macOS global locale, the Linux system
    /// locale file). `None` when nothing names a
    /// shipped locale.
    pub fn system() -> Option<Locale> {
        ["LC_ALL", "LC_MESSAGES", "LC_CTYPE", "LANG"]
            .iter()
            .filter_map(|var| std::env::var(var).ok())
            .find_map(|value| Locale::from_code(&value))
            .or_else(platform_locale)
    }

    /// This locale's table, sorted by key.
    pub fn table(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Locale::En => EN,
            Locale::Id => ID,
        }
    }
}

/// The `LANG` value a `locale.conf` text states, the
/// Linux system locale behind the session variables.
fn locale_from_conf(text: &str) -> Option<Locale> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "LANG").then(|| Locale::from_code(value.trim().trim_matches('"'))).flatten()
    })
}

#[cfg(target_os = "linux")]
fn platform_locale() -> Option<Locale> {
    std::fs::read_to_string("/etc/locale.conf").ok().and_then(|text| locale_from_conf(&text))
}

#[cfg(windows)]
fn platform_locale() -> Option<Locale> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    let hkcu = winreg::RegKey::predef(HKEY_CURRENT_USER);
    let international =
        hkcu.open_subkey_with_flags(r"Control Panel\International", KEY_READ).ok()?;
    let name: String = international.get_value("LocaleName").ok()?;
    Locale::from_code(&name)
}

#[cfg(target_os = "macos")]
fn platform_locale() -> Option<Locale> {
    let output =
        std::process::Command::new("defaults").args(["read", "-g", "AppleLocale"]).output().ok()?;
    output
        .status
        .success()
        .then(|| Locale::from_code(String::from_utf8_lossy(&output.stdout).trim()))
        .flatten()
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
fn platform_locale() -> Option<Locale> {
    None
}

/// Looks up a UI string in `locale`, falling back to English
/// and finally to the key itself (visible in development,
/// never a panic), the same contract as the egui shell. The
/// parity tests keep every shipped key present in both
/// tables, so the fallbacks only cover a key no GPUI table
/// carries yet.
pub fn t(key: &str, locale: Locale) -> &str {
    try_t(key, locale).unwrap_or(key)
}

/// [`t`] without the fallbacks' disguise: `None` when neither
/// `locale` nor English carries the key, for callers that
/// would rather omit a label than render a raw key.
pub fn try_t(key: &str, locale: Locale) -> Option<&'static str> {
    lookup(locale.table(), key).or_else(|| lookup(EN, key))
}

fn lookup(table: &[(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.binary_search_by(|(candidate, _)| (*candidate).cmp(key)).ok().map(|i| table[i].1)
}

/// [`t`] with named placeholders filled (`{name}` in the
/// string), in one pass over the template, so a value that
/// itself contains another placeholder's text (a sender
/// literally named `{count}`) is inserted verbatim instead
/// of being substituted again. A placeholder with no value
/// supplied is left standing, visible rather than silently
/// dropped.
pub fn tf(key: &str, locale: Locale, values: &[(&str, &str)]) -> String {
    let template = t(key, locale);
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else { break };
        let name = &rest[open + 1..open + close];
        match values.iter().find(|(candidate, _)| *candidate == name) {
            Some((_, value)) => {
                out.push_str(&rest[..open]);
                out.push_str(value);
                rest = &rest[open + close + 1..];
            }
            None => {
                out.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A counted string: `key_one` for exactly one, `key_many`
/// (with its `{count}` filled) otherwise. The pair is named
/// explicitly because the catalogs do not suffix counted
/// keys one consistent way (`nav.badge_unread_one` pairs
/// with `nav.badge_unread`, `labels.chat_count_one` with
/// `labels.chat_count_many`, `channels.followers_one` with
/// `channels.followers`). Indonesian has no plural inflection
/// and its one-forms read `1 ...`, so the same one-versus-
/// rest rule serves both locales, which is how the catalogs
/// already pair their entries.
pub fn plural(key_one: &str, key_many: &str, count: u64, locale: Locale) -> String {
    if count == 1 {
        t(key_one, locale).to_owned()
    } else {
        tf(key_many, locale, &[("count", &count.to_string())])
    }
}

/// The locale's name for a month (1 = January); an
/// out-of-range month yields an empty string rather than a
/// raw key.
pub fn month_name(locale: Locale, month: u32) -> &'static str {
    match month {
        1..=12 => try_t(&format!("time.month_{month}"), locale).unwrap_or(""),
        _ => "",
    }
}

/// The locale's name for a weekday (0 = Sunday, the order
/// the call-history rows index by); an out-of-range weekday
/// yields an empty string rather than a raw key.
pub fn weekday_name(locale: Locale, weekday: u32) -> &'static str {
    match weekday {
        0..=6 => try_t(&format!("time.weekday_{weekday}"), locale).unwrap_or(""),
        _ => "",
    }
}

/// English, the source locale, copied verbatim from
/// `crates/app/locales/<domain>.toml`. Sorted by key.
pub const EN: &[(&str, &str)] = &[
    ("about_page.app", "App"),
    ("about_page.auto_check", "Automatic checks"),
    ("about_page.auto_check_caption", "Check for a new version once a day on launch"),
    ("about_page.autostart", "Start at login"),
    ("about_page.autostart_caption", "Launch whatNext automatically when you log in to this computer"),
    ("about_page.built_egui", "The immediate-mode UI toolkit every screen is drawn with."),
    ("about_page.built_image", "Photo, video poster and sticker decoding."),
    ("about_page.built_keyring", "OS credential storage for saved keys."),
    ("about_page.built_rusqlite", "The encrypted local archive for chats and messages."),
    ("about_page.built_tokio", "The async runtime under the backend's network work."),
    ("about_page.built_ureq", "The small HTTPS client behind update checks and downloads."),
    ("about_page.built_whatsapp_rust", "The WhatsApp protocol library the backend speaks through."),
    ("about_page.built_with", "Built with"),
    ("about_page.built_with_summary", "egui and eframe for the interface, whatsapp-rust for the WhatsApp protocol, rusqlite and SQLCipher for the local archive."),
    ("about_page.check_updates", "Check for updates"),
    ("about_page.created_by", "Created by"),
    ("about_page.demo_mode", "Demo mode"),
    ("about_page.dialog_current_version", "Current version"),
    ("about_page.dialog_downloading", "Downloading the new version… {percent}%"),
    ("about_page.dialog_downloading_unknown", "Downloading the new version…"),
    ("about_page.dialog_later", "Later"),
    ("about_page.dialog_new_version", "New version"),
    ("about_page.dialog_notes_heading", "What's new"),
    ("about_page.dialog_ready_body", "Version {version} is installed. Restart whatNext to use it."),
    ("about_page.dialog_ready_body_installer", "The version {version} installer is downloaded and verified. Run it to finish updating; whatNext will close while it installs."),
    ("about_page.dialog_retry", "Try again"),
    ("about_page.dialog_title_available", "Update available"),
    ("about_page.dialog_title_checking", "Checking for updates"),
    ("about_page.dialog_title_downloading", "Updating whatNext"),
    ("about_page.dialog_title_failed", "Update failed"),
    ("about_page.dialog_title_ready", "Update ready"),
    ("about_page.dialog_title_up_to_date", "You are up to date"),
    ("about_page.failure_bad_release_data", "The update answer could not be read. Please try again."),
    ("about_page.failure_check_stopped", "The update check stopped unexpectedly. Please try again."),
    ("about_page.failure_checksum_mismatch", "The downloaded file did not match the published checksum, so it was deleted and nothing was changed."),
    ("about_page.failure_checksum_missing_entry", "The checksum file does not list this download, so nothing was changed."),
    ("about_page.failure_checksum_too_large", "The checksum file was unexpectedly large, so nothing was changed."),
    ("about_page.failure_checksum_unreadable", "The checksum file could not be read, so nothing was changed."),
    ("about_page.failure_download_interrupted", "The download was interrupted, so nothing was changed."),
    ("about_page.failure_download_save", "The download could not be saved, so nothing was changed."),
    ("about_page.failure_download_stopped", "The update download stopped unexpectedly. Please try again."),
    ("about_page.failure_file_operation", "A file operation failed, so nothing was changed."),
    ("about_page.failure_installer_launch_failed", "The installer could not be started, so nothing was installed. whatNext is still running; please try Install now again."),
    ("about_page.failure_net_status", "GitHub could not complete that request (error {code}). Please try again later."),
    ("about_page.failure_net_timeout", "The update server took too long to answer. Check your connection and try again."),
    ("about_page.failure_net_unreachable", "Could not reach GitHub. Check your internet connection and try again."),
    ("about_page.failure_no_asset", "There is no download for this kind of computer on the release page."),
    ("about_page.failure_no_checksum_file", "That release has no checksum file, so the download cannot be verified."),
    ("about_page.failure_restart_failed", "The update is installed, but the new copy could not be started. Please reopen whatNext yourself."),
    ("about_page.failure_signature_mismatch", "The checksum file's signature does not match the release key, so the update was refused."),
    ("about_page.failure_signature_too_large", "The checksum signature was unexpectedly large, so the update was refused."),
    ("about_page.failure_signature_unreadable", "The checksum signature could not be read, so the update was refused."),
    ("about_page.failure_size_mismatch", "The download did not match the size published for it, so nothing was changed."),
    ("about_page.failure_size_unknown", "The release does not say how large this download should be, so it cannot be checked safely. Nothing was changed."),
    ("about_page.failure_swap_failed", "The new version could not be put in place. Your current version is unchanged."),
    ("about_page.failure_system_package_update", "This copy was installed by your system, so it has to be updated from the release page."),
    ("about_page.failure_unsigned_release", "That release is not signed, so the update cannot be trusted."),
    ("about_page.failure_untrusted_asset", "That release points at a download address whatNext does not trust, so nothing was downloaded."),
    ("about_page.failure_updates_folder", "whatNext could not create its updates folder, so nothing was changed."),
    ("about_page.finish", "Finish"),
    ("about_page.install_now", "Install now"),
    ("about_page.legal", "Legal"),
    ("about_page.license", "License"),
    ("about_page.live_mode", "Live mode"),
    ("about_page.live_mode_test", "Live mode (test mode)"),
    ("about_page.people", "People"),
    ("about_page.release_page", "Open the release page"),
    ("about_page.report_bug", "Report a bug"),
    ("about_page.repository", "Repository"),
    ("about_page.restart_now", "Restart now"),
    ("about_page.status", "Status"),
    ("about_page.status_available", "Version {version} is available."),
    ("about_page.status_available_generic", "A new version is available."),
    ("about_page.status_checking", "Checking for updates…"),
    ("about_page.status_not_checked", "Not checked yet."),
    ("about_page.status_ready", "The update is installed. Restart whatNext to finish."),
    ("about_page.status_ready_installer", "The installer is downloaded and verified. Run it to finish updating."),
    ("about_page.status_up_to_date", "You are on the latest version."),
    ("about_page.system_package", "Installed by your system"),
    ("about_page.system_package_body", "This copy came from a system package, so whatNext cannot replace it by itself. Get the new version from the release page instead."),
    ("about_page.tray", "Keep whatNext in the system tray"),
    ("about_page.tray_caption", "Closing the window hides whatNext to the tray instead of quitting, while a tray host is running"),
    ("about_page.tray_caption_deep", "Show the tray icon with Open and Quit while whatNext runs. Closing the window still quits in this build"),
    ("about_page.unofficial", "Unofficial client"),
    ("about_page.unofficial_body", "whatNext is an unofficial client. It is not affiliated with, endorsed by, or sponsored by WhatsApp LLC or Meta Platforms, Inc. \"WhatsApp\" is a trademark of its respective owner."),
    ("about_page.update", "Update"),
    ("about_page.update_now", "Update now"),
    ("about_page.updates", "Updates"),
    ("about_page.version", "Version"),
    ("about_page.version_check", "Version check"),
    ("account.add_account", "Add account"),
    ("account.demo_banner_body", "Sample chats, nothing is sent anywhere."),
    ("account.demo_not_linked", "Demo data, not linked"),
    ("account.demo_session", "Demo session"),
    ("account.exit_demo", "Exit demo"),
    ("account.log_out", "Log out"),
    ("account.log_out_body", "Do you want to log out?"),
    ("account.log_out_title", "Log out?"),
    ("account.manage_profiles", "Manage profiles"),
    ("account.quit", "Quit"),
    ("account.stored_account", "Stored account"),
    ("advanced_page.animations", "Animations"),
    ("advanced_page.animations_caption", "Interface motion and transitions"),
    ("advanced_page.behavior", "Behavior"),
    ("advanced_page.cache_size", "Cache size"),
    ("advanced_page.debug", "Debug logging"),
    ("advanced_page.debug_caption", "Verbose local logs for bug reports. Applies when whatNext restarts."),
    ("advanced_page.frame_cap", "Frame rate cap"),
    ("advanced_page.frame_cap_unlimited", "Unlimited"),
    ("advanced_page.intro", "These settings belong to whatNext itself, not to your WhatsApp account."),
    ("advanced_page.language", "App language"),
    ("advanced_page.language_en", "English"),
    ("advanced_page.language_id", "Bahasa Indonesia"),
    ("advanced_page.language_system", "System default"),
    ("advanced_page.media_high", "High (2048 px)"),
    ("advanced_page.media_low", "Low (512 px)"),
    ("advanced_page.media_quality", "Media quality"),
    ("advanced_page.media_standard", "Standard (1024 px)"),
    ("advanced_page.render_scale", "Render scale"),
    ("advanced_page.render_scale_caption", "The resolution the interface paints at, relative to your display."),
    ("advanced_page.renderer", "Renderer"),
    ("advanced_page.renderer_glow", "OpenGL"),
    ("advanced_page.renderer_gpui", "GPUI"),
    ("advanced_page.renderer_note", "This build paints with GPUI on the GPU. There is no renderer choice to make here."),
    ("advanced_page.renderer_wgpu_short", "Wgpu"),
    ("advanced_page.title", "Advanced"),
    ("app_lock.body", "This code only gates this window on this device. It does not encrypt your chats. Forgot it? Log out from your phone's linked devices to remove it."),
    ("app_lock.caption", "Ask for the local lock code when whatNext starts. The code gates this window on this device only; it does not encrypt your chats."),
    ("app_lock.change_title", "Change lock code"),
    ("app_lock.clear", "Clear"),
    ("app_lock.confirm_password", "Enter the password again to confirm"),
    ("app_lock.confirm_pin", "Enter the PIN again to confirm"),
    ("app_lock.continue", "Continue"),
    ("app_lock.create_body", "This code will gate the whole whatNext window at launch and whenever you lock it. It stays on this device and does not encrypt your chats."),
    ("app_lock.create_password", "Choose a password"),
    ("app_lock.create_pin", "Choose a PIN of at least 4 digits"),
    ("app_lock.create_title", "Create a lock code"),
    ("app_lock.current_password", "Enter your current password"),
    ("app_lock.current_pin", "Enter your current PIN"),
    ("app_lock.delete_digit", "Delete digit"),
    ("app_lock.digit", "Digit {digit}"),
    ("app_lock.disable", "Turn off"),
    ("app_lock.disable_body", "Enter your lock code to turn off app lock. The code itself stays for locked chats."),
    ("app_lock.disable_title", "Turn off app lock"),
    ("app_lock.enter_password", "Enter your password to open whatNext"),
    ("app_lock.enter_password_prompt", "Enter your password"),
    ("app_lock.enter_pin", "Enter your PIN to open whatNext"),
    ("app_lock.enter_pin_prompt", "Enter your PIN"),
    ("app_lock.forgot", "Forgot it? Log out from your phone's linked devices to remove it."),
    ("app_lock.group", "App lock"),
    ("app_lock.lock_now", "Lock whatNext"),
    ("app_lock.lock_now_sub", "Show the lock screen now"),
    ("app_lock.mismatch", "Those codes do not match. Choose the code again."),
    ("app_lock.open_advanced", "Open Advanced settings"),
    ("app_lock.panel_sub", "Require a code to open whatNext"),
    ("app_lock.password", "Password"),
    ("app_lock.pin_too_short", "Use at least 4 digits."),
    ("app_lock.privacy_pointer", "App lock is a whatNext setting, separate from your WhatsApp settings. It lives in Advanced settings."),
    ("app_lock.privacy_pointer_deep", "App lock is a whatNext setting, separate from your WhatsApp settings. It lives under Advanced on the settings panel."),
    ("app_lock.save_failed", "The code could not be saved on this device. Nothing changed."),
    ("app_lock.title", "App lock"),
    ("app_lock.use_password", "Use password instead"),
    ("app_lock.use_pin", "Use PIN instead"),
    ("app_lock.wrong", "That code does not match. Failed attempts: {count}."),
    ("appearance.custom_colors_note", "Custom colors live in Custom theme under the whatNext section of the settings panel, separate from the native theme."),
    ("appearance.doodle", "Chat doodle background"),
    ("appearance.doodle_caption", "A faint doodle pattern behind the messages in every chat."),
    ("appearance.theme", "Theme"),
    ("appearance.theme_dark", "Dark"),
    ("appearance.theme_light", "Light"),
    ("attach.audio", "Audio"),
    ("attach.camera", "Camera"),
    ("attach.camera_capture_failed", "Could not start the camera."),
    ("attach.camera_failed", "The camera stopped. Close this and try again."),
    ("attach.camera_starting", "Opening the camera…"),
    ("attach.camera_take_photo", "Take photo"),
    ("attach.camera_title", "Camera"),
    ("attach.caption_hint", "Add a caption…"),
    ("attach.comment_target_files", "Files cannot be sent while a comment target is set. Remove the comment target or the files first."),
    ("attach.comment_target_voice", "Voice notes cannot be sent while a comment target is set. Remove the comment target first."),
    ("attach.connection_closed_before_send", "the connection closed before it could be sent"),
    ("attach.contact", "Contact"),
    ("attach.contact_empty", "No contacts with a phone number yet."),
    ("attach.contact_empty_title", "No contacts"),
    ("attach.contact_search", "Search contacts"),
    ("attach.contact_send_count", "Send {count}"),
    ("attach.different_chat_files", "Those files were attached in a different chat and were not sent."),
    ("attach.document", "Document"),
    ("attach.drop_hint", "Drop files to send"),
    ("attach.event", "Create event"),
    ("attach.file_could_not_be_read", "could not be read"),
    ("attach.file_empty", "the file is empty"),
    ("attach.file_not_file", "not a file"),
    ("attach.file_too_large", "the file is larger than the {limit} MB send limit"),
    ("attach.file_unreadable", "could not be read: {error}"),
    ("attach.filter_audio", "Audio files"),
    ("attach.filter_media", "Photos and videos"),
    ("attach.location", "Location"),
    ("attach.location_loading_map", "Loading map…"),
    ("attach.location_map_hint", "Tap the map to drop the pin, drag to move it."),
    ("attach.location_name", "Place name"),
    ("attach.location_name_hint", "Home, office, campus…"),
    ("attach.location_needs_numbers", "Latitude and longitude must be decimal numbers within range."),
    ("attach.location_no_pin", "No pin yet"),
    ("attach.location_search", "Search"),
    ("attach.location_search_clear", "Clear search"),
    ("attach.location_search_empty", "No places found."),
    ("attach.location_search_failed", "Place search failed. Check your connection and try again."),
    ("attach.location_search_hint", "Search places"),
    ("attach.location_searching", "Searching…"),
    ("attach.location_send", "Send location"),
    ("attach.location_tiles_failed", "Map tiles could not load. Check your connection; the pin still works."),
    ("attach.location_zoom", "Zoom {zoom}"),
    ("attach.location_zoom_in", "Zoom in"),
    ("attach.location_zoom_out", "Zoom out"),
    ("attach.menu", "Attach: photos, documents, location, poll"),
    ("attach.not_attached", "Not attached: {list}."),
    ("attach.open_live_first", "Open a live chat first."),
    ("attach.pasted_image_save_failed", "Could not save the pasted image: {error}"),
    ("attach.photo_save_failed", "Could not save the photo."),
    ("attach.photo_video", "Photo & video"),
    ("attach.poll", "Create poll"),
    ("attach.recording_cancel", "Discard the recording"),
    ("attach.send_none", "Nothing was sent. Could not send: {list}."),
    ("attach.send_partial", "Sent {sent} of {total} files. Could not send: {list}."),
    ("attach.sending", "Sending…"),
    ("attach.still_sending", "Still sending the previous files…"),
    ("attach.view_once", "View once: the photo opens one time, then it is gone"),
    ("attach.wrong_kind", "that file type does not belong here"),
    ("bug_center.area_app", "App"),
    ("bug_center.area_calls", "Calls"),
    ("bug_center.area_export", "Export"),
    ("bug_center.area_groups", "Groups"),
    ("bug_center.area_media", "Media"),
    ("bug_center.area_send", "Sending a message"),
    ("bug_center.area_sync", "Sync"),
    ("bug_center.cause_missing", "Something is missing"),
    ("bug_center.cause_network", "No connection"),
    ("bug_center.cause_permission", "Permission denied"),
    ("bug_center.cause_rate_limited", "Rate limited by WhatsApp"),
    ("bug_center.cause_send", "Send failed"),
    ("bug_center.cause_storage", "Storage full or unavailable"),
    ("bug_center.cause_timeout", "Timed out"),
    ("bug_center.cause_unknown", "Unknown"),
    ("bug_center.change_severity", "Change severity"),
    ("bug_center.clear_all", "Clear all"),
    ("bug_center.copy_bundle", "Copy bundle"),
    ("bug_center.copy_markdown", "Copy markdown"),
    ("bug_center.crash", "App crash"),
    ("bug_center.details", "Details"),
    ("bug_center.empty", "No errors yet"),
    ("bug_center.empty_caption", "When something fails, it shows up here."),
    ("bug_center.export_bundle", "Export bundle"),
    ("bug_center.export_failed", "Could not export the bug bundle."),
    ("bug_center.exported", "Bug bundle exported: {file}"),
    ("bug_center.filter_all", "All"),
    ("bug_center.fingerprint", "Fingerprint"),
    ("bug_center.fixed_in", "Fixed in {version}"),
    ("bug_center.hide_details", "Hide details"),
    ("bug_center.last", "last"),
    ("bug_center.likely", "Likely"),
    ("bug_center.mark_fixed", "Mark fixed"),
    ("bug_center.mark_reported", "Mark reported"),
    ("bug_center.mark_seen", "Mark seen"),
    ("bug_center.no_matches", "No issues match."),
    ("bug_center.nothing_to_report", "No visible issues to report."),
    ("bug_center.privacy_note", "Reports are scrubbed first: no phone numbers, chat identifiers, message contents, or contact names."),
    ("bug_center.reopen", "Reopen"),
    ("bug_center.report_all", "Report all"),
    ("bug_center.report_bug", "Report a bug"),
    ("bug_center.search_hint", "Search issues"),
    ("bug_center.severity_action", "Severity: {level}"),
    ("bug_center.severity_critical", "Critical"),
    ("bug_center.severity_high", "High"),
    ("bug_center.severity_low", "Low"),
    ("bug_center.severity_medium", "Medium"),
    ("bug_center.show_all", "Show all issues"),
    ("bug_center.state_fixed", "Fixed"),
    ("bug_center.state_new", "New"),
    ("bug_center.state_reported", "Reported"),
    ("bug_center.state_seen", "Seen"),
    ("bug_center.summary", "{total} issues · {new} new · {critical} critical"),
    ("business.accept_order", "Accept order"),
    ("business.add", "Add"),
    ("business.add_hours", "Add opening hours"),
    ("business.add_website", "Add another website"),
    ("business.address", "Address"),
    ("business.always_open", "Always open"),
    ("business.appointment_only", "Appointment only"),
    ("business.appointments_only", "Appointments only"),
    ("business.automatic_messages_unavailable", "Automatic messages are not available on linked devices yet"),
    ("business.away_caption", "Reply automatically when you're away"),
    ("business.away_send", "Send away message"),
    ("business.away_send_caption", "Automatically reply when you're away"),
    ("business.away_title", "Away message"),
    ("business.business_name", "Business name"),
    ("business.cart_add_failed", "This item cannot be added to the cart"),
    ("business.cart_empty", "Your cart is empty"),
    ("business.cart_empty_caption", "Items you add from the catalog will show here."),
    ("business.cart_note", "Note"),
    ("business.cart_note_hint", "Add a note"),
    ("business.cart_place_order", "Place order"),
    ("business.cart_sent_as_message", "Your order will be sent to the business as a message."),
    ("business.cart_title", "Cart"),
    ("business.catalog_add_caption", "Add items to showcase your products and services."),
    ("business.catalog_add_item", "Add new item"),
    ("business.catalog_edit_item", "Edit item"),
    ("business.catalog_edit_unavailable", "Editing the catalog is not available on linked devices yet"),
    ("business.catalog_empty", "This business shows no catalog items."),
    ("business.catalog_empty_title", "No catalog items"),
    ("business.catalog_failed", "The catalog could not be loaded."),
    ("business.catalog_hidden", "Hidden"),
    ("business.catalog_hidden_customers", "Hidden from customers"),
    ("business.catalog_hide_item", "Hide item"),
    ("business.catalog_hide_item_caption", "Hidden items don't show in your catalog"),
    ("business.catalog_item_code", "Item code"),
    ("business.catalog_item_code_optional", "Item code (optional)"),
    ("business.catalog_item_delete", "Delete item"),
    ("business.catalog_item_description_optional", "Description (optional)"),
    ("business.catalog_item_link_optional", "Link (optional)"),
    ("business.catalog_item_name", "Item name"),
    ("business.catalog_item_price", "Price"),
    ("business.catalog_item_unavailable", "Item unavailable"),
    ("business.catalog_item_unavailable_caption", "This catalog item is no longer available."),
    ("business.catalog_message_business", "Message business"),
    ("business.catalog_no_match", "No catalog items match your search."),
    ("business.catalog_page_failed", "More catalog items could not be loaded."),
    ("business.catalog_search", "Search catalog"),
    ("business.catalog_title", "Catalog"),
    ("business.categories", "Categories"),
    ("business.categories_empty", "No more categories to add."),
    ("business.check_connection", "Check your connection and try again."),
    ("business.closed", "Closed"),
    ("business.closed_now", "Closed"),
    ("business.collections_failed", "Collections could not be loaded."),
    ("business.contact_title", "Contact information"),
    ("business.contacts_many", "{count} contacts"),
    ("business.contacts_none", "No contacts selected"),
    ("business.contacts_one", "1 contact"),
    ("business.day_fri", "Friday"),
    ("business.day_mon", "Monday"),
    ("business.day_sat", "Saturday"),
    ("business.day_specific", "Specific hours"),
    ("business.day_sun", "Sunday"),
    ("business.day_thu", "Thursday"),
    ("business.day_tue", "Tuesday"),
    ("business.day_wed", "Wednesday"),
    ("business.description", "Description"),
    ("business.email", "Email"),
    ("business.greeting_caption", "Welcome new customers automatically"),
    ("business.greeting_send", "Send greeting message"),
    ("business.greeting_send_caption", "Automatically greet customers when they first message you"),
    ("business.greeting_title", "Greeting message"),
    ("business.hours", "Opening hours"),
    ("business.hours_closes", "Closes"),
    ("business.hours_note_optional", "Add a note (optional)"),
    ("business.hours_open_days_many", "Open {count} days a week"),
    ("business.hours_open_days_one", "Open 1 day a week"),
    ("business.hours_opens", "Opens"),
    ("business.hours_times_hint", "Enter times as HH:MM, for example 09:00 and 17:00."),
    ("business.item_link_invalid", "Enter a link address, for example example.com."),
    ("business.item_name_required", "Enter an item name."),
    ("business.item_price_invalid", "Enter a price as a number, for example 25000."),
    ("business.item_price_required", "Enter a price."),
    ("business.labels_subtitle", "Organize chats and customers"),
    ("business.links_title", "Links"),
    ("business.load_more", "Load more"),
    ("business.message_label", "Message"),
    ("business.message_placeholder", "Enter your message"),
    ("business.open_24h", "Open 24 hours"),
    ("business.open_24h_short", "Open 24 hours"),
    ("business.open_now", "Open now"),
    ("business.order", "Order"),
    ("business.order_details", "Order details"),
    ("business.order_items", "{count} items"),
    ("business.order_no_token", "This order's message carried no token, so its details cannot be loaded."),
    ("business.order_one_item", "1 item"),
    ("business.order_place_unavailable", "Placing an order is not available on linked devices yet"),
    ("business.order_status_accepted", "Accepted"),
    ("business.order_status_declined", "Declined"),
    ("business.order_status_inquiry", "Inquiry"),
    ("business.order_subtotal", "Subtotal"),
    ("business.order_total", "Total"),
    ("business.order_unavailable", "Order unavailable"),
    ("business.order_unavailable_caption", "This order is no longer available."),
    ("business.order_update_unavailable", "Updating an order is not available on linked devices yet"),
    ("business.orders_caption", "Track orders from your catalog"),
    ("business.orders_empty", "No orders yet"),
    ("business.orders_empty_caption", "Orders from your catalog will show here."),
    ("business.orders_no_match", "No orders match your search."),
    ("business.orders_search", "Search orders"),
    ("business.orders_title", "Orders"),
    ("business.out_of_stock", "Out of stock"),
    ("business.own_email_invalid", "Enter one email address, for example shop@example.com."),
    ("business.own_failed", "Your business profile could not be loaded."),
    ("business.own_hours_invalid", "Opening hours need times as HH:MM, for example 09:00 and 17:00."),
    ("business.own_name_empty", "The business name cannot be empty."),
    ("business.own_not_business", "This account has no business profile."),
    ("business.own_saving", "Saving your business profile…"),
    ("business.own_title", "Business information"),
    ("business.own_website_invalid", "Enter a website address, for example example.com."),
    ("business.payments_add", "Add payment method"),
    ("business.payments_add_caption", "Add a payment method to send and receive payments."),
    ("business.payments_caption", "Payment methods and history"),
    ("business.payments_checking", "Checking availability"),
    ("business.payments_history", "History"),
    ("business.payments_history_empty", "No payment history"),
    ("business.payments_history_empty_caption", "Payments you send and receive will show here."),
    ("business.payments_methods", "Payment methods"),
    ("business.product_sold_by", "Sold by {name}"),
    ("business.profile_caption", "Address, hours, email, websites"),
    ("business.profile_copied", "Business profile copied."),
    ("business.profile_failed", "Business information could not be loaded."),
    ("business.profile_none", "No business profile"),
    ("business.profile_not_loaded", "The business profile has not loaded yet."),
    ("business.profile_page", "Business profile"),
    ("business.quantity_add_one", "Add one"),
    ("business.quantity_remove_one", "Remove one"),
    ("business.quick_replies_caption", "Reuse frequent messages"),
    ("business.quick_replies_title", "Quick replies"),
    ("business.quick_reply_add", "Add quick reply"),
    ("business.quick_reply_delete", "Delete quick reply"),
    ("business.quick_reply_edit", "Edit quick reply"),
    ("business.quick_reply_empty", "No quick replies yet"),
    ("business.quick_reply_empty_caption", "Create shortcuts for messages you send often. Type / in a chat to use one."),
    ("business.quick_reply_hint", "Type / followed by the shortcut in a chat to insert this message."),
    ("business.quick_reply_keywords", "Keywords"),
    ("business.quick_reply_keywords_optional", "Keywords (optional)"),
    ("business.quick_reply_message_required", "Enter a message."),
    ("business.quick_reply_shortcut", "Shortcut"),
    ("business.quick_reply_shortcut_invalid", "Shortcuts can't contain spaces or slashes."),
    ("business.quick_reply_shortcut_required", "Enter a shortcut."),
    ("business.recipients", "Recipients"),
    ("business.recipients_everyone_except", "Everyone except…"),
    ("business.recipients_not_in_address_book", "Everyone not in address book"),
    ("business.recipients_only_send_to", "Only send to…"),
    ("business.remove_item", "Remove item"),
    ("business.retry", "Retry"),
    ("business.schedule", "Schedule"),
    ("business.schedule_always", "Always send"),
    ("business.schedule_custom", "Custom schedule"),
    ("business.schedule_outside_hours", "Outside business hours"),
    ("business.schedule_uses_hours", "Uses your business profile hours"),
    ("business.selected_hours", "Open for selected hours"),
    ("business.share_profile", "Share"),
    ("business.this_is_business", "This is a business account."),
    ("business.tools", "Business tools"),
    ("business.tools_catalog_caption", "Showcase products and services"),
    ("business.view_catalog", "View catalog"),
    ("business.websites", "Website"),
    ("call.accept", "Accept"),
    ("call.add_people", "Add people"),
    ("call.already_in_progress", "A call is already in progress."),
    ("call.decline", "Decline"),
    ("call.end", "End call"),
    ("call.unknown", "Unknown"),
    ("calls.all", "All"),
    ("calls.call_back", "Call back"),
    ("calls.empty", "No calls yet"),
    ("calls.empty_hint", "Calls you make or receive will show up here."),
    ("calls.favorites", "Favorites"),
    ("calls.missed", "Missed"),
    ("calls.new_call", "New call"),
    ("calls.recent", "Recent"),
    ("calls.search_hint", "Search name, number, or @username"),
    ("calls.see_all", "See all"),
    ("calls.video", "Video call"),
    ("calls.voice", "Voice call"),
    ("channels.bar_follow_action", "Follow channel"),
    ("channels.create", "New channel"),
    ("channels.empty_caption", "Channels you follow or create will show up here."),
    ("channels.empty_title", "No channels yet"),
    ("channels.followers", "{count} followers"),
    ("channels.followers_one", "1 follower"),
    ("channels.info", "Channel info"),
    ("channels.photo_read_error", "Could not read that file: {error}"),
    ("channels.photo_unusable", "That image cannot be used: {error}"),
    ("channels.post_unavailable", "That post is no longer available."),
    ("channels.reaction_loading", "Loading this channel's updates. Try the reaction again in a moment."),
    ("channels.search_hint", "Search"),
    ("channels.still_loading", "That channel is still loading. Try again in a moment."),
    ("channels.unfollow", "Unfollow"),
    ("chat.clear_confirm", "Clear chat"),
    ("chat.clear_menu", "Clear chat"),
    ("chat.clear_title", "Clear messages in this chat?"),
    ("chat.delete_menu", "Delete chat"),
    ("chat.delete_title", "Delete chat with {name}?"),
    ("chat.keep_starred", "Keep starred messages"),
    ("chat.report_body", "WhatsApp will receive the last 5 messages from {name} with this report."),
    ("chat.report_confirm", "Report"),
    ("chat.report_title", "Report this message to WhatsApp?"),
    ("chat.this_contact", "this contact"),
    ("chat.you_suffix", "(You)"),
    ("chats.account_banned", "This account is temporarily banned."),
    ("chats.add_contact", "Add contact"),
    ("chats.archive_chat", "Archive chat"),
    ("chats.archive_selected", "Archive selected"),
    ("chats.archived_empty", "No archived chats"),
    ("chats.archived_explainer", "These chats stay archived when new messages are received. To change this experience, go to Settings > Chats on your phone."),
    ("chats.checking_username", "Checking the username..."),
    ("chats.connection_stopped", "Connection stopped."),
    ("chats.country", "Country"),
    ("chats.delete_selected", "Delete selected"),
    ("chats.delete_selected_confirm", "Delete selected chats?"),
    ("chats.draft", "Draft:"),
    ("chats.filter_all", "All"),
    ("chats.filter_archived", "Archived"),
    ("chats.filter_channels", "Channels"),
    ("chats.filter_favorites", "Favorites"),
    ("chats.filter_groups", "Groups"),
    ("chats.filter_personal", "Personal"),
    ("chats.filter_unread", "Unread"),
    ("chats.first_name", "First name"),
    ("chats.last_name", "Last name"),
    ("chats.mark_read", "Mark as read"),
    ("chats.mark_read_selected", "Mark selected as read"),
    ("chats.message_username", "Message {username}"),
    ("chats.message_yourself", "Message yourself"),
    ("chats.mute_chat", "Mute"),
    ("chats.mute_selected", "Mute selected"),
    ("chats.new_chat", "New chat"),
    ("chats.new_chat_title", "New chat"),
    ("chats.new_contact_row", "New contact"),
    ("chats.new_contact_title", "New contact"),
    ("chats.new_group", "New group"),
    ("chats.no_chats_in_filter", "No chats in {filter}"),
    ("chats.no_contacts", "No contacts found"),
    ("chats.no_match", "No chats match this filter."),
    ("chats.no_match_caption", "Try a different search or filter."),
    ("chats.none_yet", "No chats yet. Start a new one."),
    ("chats.not_on_whatsapp", "{phone} is not on WhatsApp."),
    ("chats.phone", "Phone"),
    ("chats.phone_number", "Phone number"),
    ("chats.row_mentioned", "mentioned"),
    ("chats.row_muted", "muted"),
    ("chats.row_pinned", "pinned"),
    ("chats.save_name_required", "Enter a first name to save the contact."),
    ("chats.saving_contact", "Saving the contact..."),
    ("chats.search_hint", "Search or start new chat"),
    ("chats.search_name_number_username", "Search name, number, or @username"),
    ("chats.select_chats", "Select chats"),
    ("chats.select_country", "Select country"),
    ("chats.sync_contact_to_phone", "Sync contact to phone"),
    ("chats.theme", "Theme"),
    ("chats.typing", "typing..."),
    ("chats.typing_named", "{name} is typing..."),
    ("chats.unarchive_chat", "Unarchive chat"),
    ("chats.unarchive_selected", "Unarchive selected"),
    ("chats.unmute_chat", "Unmute"),
    ("chats.username_key_required", "{username} asks for a username key before it can be found."),
    ("chats.username_not_found", "No WhatsApp account uses {username}."),
    ("chats.view_all_chats", "View all chats"),
    ("chats_page.animated_autoplay", "Autoplay animated images"),
    ("chats_page.animated_autoplay_caption", "Make emoji and GIFs move automatically"),
    ("chats_page.archive_all", "Archive all chats"),
    ("chats_page.backup", "Chat backup"),
    ("chats_page.backup_daily", "Daily"),
    ("chats_page.backup_encrypted", "End-to-end encrypted backup"),
    ("chats_page.backup_encrypted_caption", "Protect your backup with a password or 64-digit key"),
    ("chats_page.backup_history", "Backup and history"),
    ("chats_page.backup_monthly", "Monthly"),
    ("chats_page.backup_note", "Back up your chats so you can restore them on a new device. Media included in a backup counts against your storage."),
    ("chats_page.backup_now", "Back up now"),
    ("chats_page.backup_to", "Back up to"),
    ("chats_page.backup_unavailable", "whatNext cannot create or restore chat backups yet. Your chats stay in the encrypted archive on this device."),
    ("chats_page.backup_videos", "Include videos"),
    ("chats_page.backup_videos_caption", "Videos make backups larger and slower"),
    ("chats_page.backup_weekly", "Weekly"),
    ("chats_page.chat_settings", "Chat settings"),
    ("chats_page.clear_all", "Clear all chats"),
    ("chats_page.delete_all", "Delete all chats"),
    ("chats_page.display", "Display"),
    ("chats_page.enter_sends", "Enter to send"),
    ("chats_page.enter_sends_caption", "The Enter key will send your message"),
    ("chats_page.export_chat", "Export chat"),
    ("chats_page.export_chat_caption", "Send a copy of a chat history"),
    ("chats_page.export_unavailable", "Exporting a chat is not available in whatNext yet. Archive, clear and delete below act on every chat at once."),
    ("chats_page.font_large", "Large"),
    ("chats_page.font_medium", "Medium"),
    ("chats_page.font_size", "Font size"),
    ("chats_page.font_small", "Small"),
    ("chats_page.history", "Chat history"),
    ("chats_page.history_caption", "Archive, export or delete chats"),
    ("chats_page.keep_archived", "Keep chats archived"),
    ("chats_page.keep_archived_caption", "Archived chats stay archived when new messages arrive"),
    ("chats_page.last_backup", "Last backup: {line}"),
    ("chats_page.no_backup", "No backup yet"),
    ("chats_page.preview_answer", "Exactly like native."),
    ("chats_page.preview_question", "How does this look?"),
    ("chats_page.replace_emoticons", "Replace text with emoji"),
    ("chats_page.replace_emoticons_caption", "Emoji will replace certain text as you type"),
    ("chats_page.spell_check", "Spell check"),
    ("chats_page.spell_check_caption", "Check spelling as you type"),
    ("chats_page.spell_personal", "Personal dictionary"),
    (
        "chats_page.spell_personal_caption",
        "Words you use that the dictionary does not know, separated by commas",
    ),
    ("chats_page.spell_personal_hint", "Separate words by commas"),
    ("chats_page.theme_system_default", "System default"),
    ("chats_page.title", "Chat"),
    ("chats_page.wallpaper", "Chat wallpaper"),
    ("chats_page.wallpaper_accent_tint", "Accent tint"),
    ("chats_page.wallpaper_chat_tint", "Chat tint"),
    ("chats_page.wallpaper_choose_photo", "Choose a photo"),
    ("chats_page.wallpaper_default", "Default"),
    ("chats_page.wallpaper_photo_caption", "Set a photo as the wallpaper for chats"),
    ("chats_page.wallpaper_photo_set", "A photo is set as the wallpaper for chats"),
    ("chats_page.wallpaper_solid", "Solid"),
    ("chats_page.wallpaper_solid_raised", "Solid raised"),
    ("common.add", "Add"),
    ("common.back", "Back"),
    ("common.cancel", "Cancel"),
    ("common.close", "Close"),
    ("common.copy", "Copy"),
    ("common.delete", "Delete"),
    ("common.done", "Done"),
    ("common.edit", "Edit"),
    ("common.mute", "Mute"),
    ("common.ok", "OK"),
    ("common.open", "Open"),
    ("common.remove", "Remove"),
    ("common.remove_named", "Remove {name}"),
    ("common.save", "Save"),
    ("common.saving", "Saving…"),
    ("common.send", "Send"),
    ("common.unblock", "Unblock"),
    ("common.unmute", "Unmute"),
    ("common.you", "You"),
    ("communities.empty_body", "Communities bring members together in topic-based groups and make it easy to receive admin announcements. Any community you join will appear here."),
    ("communities.empty_title", "Stay connected with communities"),
    ("communities.title", "Communities"),
    ("community.announcements", "Announcements"),
    ("community.create", "Create community"),
    ("community.create_subgroup", "Create subgroup"),
    ("community.members_count", "{count} members"),
    ("community.new", "New community"),
    ("composer.attach_label", "Attach"),
    ("composer.characters_many", "{count} characters"),
    ("composer.characters_one", "1 character"),
    ("composer.commenting_on", "Commenting on {name}"),
    ("composer.edit_photo", "Edit photo"),
    ("composer.field_label", "Message composer"),
    ("composer.format_bold", "Bold"),
    ("composer.format_italic", "Italic"),
    ("composer.format_monospace", "Monospace"),
    ("composer.format_strikethrough", "Strikethrough"),
    ("composer.formatting", "Formatting"),
    ("composer.hint", "Press Enter to send, Shift Enter for a new line"),
    ("composer.label_composing", "composing text"),
    ("composer.label_empty", "empty"),
    ("composer.label_rtl", "right to left"),
    ("composer.label_selected", "{count} selected"),
    ("composer.mention_suggestions", "Mention suggestions"),
    ("composer.quick_reply_suggestions", "Quick reply suggestions"),
    ("composer.record_label", "Record voice message"),
    ("composer.send", "Send"),
    ("composer.send_label", "Send message"),
    ("composer.voice_message", "Record voice message"),
    ("connect.code_expired", "That pairing code expired. Request a new one."),
    ("connect.demo_body", "Pairing is not real in the demo, and there is no code to scan. Run whatNext in live mode to link an account."),
    ("connect.demo_title", "Demo mode"),
    ("connect.disclaimer", "Unofficial client. Using it may be against WhatsApp's terms of service."),
    ("connect.enter_code_on_phone", "Enter this code on your phone"),
    ("connect.enter_number_first", "Enter your phone number first."),
    ("connect.enter_phone_number", "Enter your phone number"),
    ("connect.footer_encrypted", "Your personal messages are end-to-end encrypted"),
    ("connect.get_pairing_code", "Next"),
    ("connect.get_started", "Get started"),
    ("connect.link_with_number", "Log in with phone number"),
    ("connect.link_with_qr", "Log in with QR code"),
    ("connect.linked_devices", "Linked devices"),
    ("connect.need_help", "Need help?"),
    ("connect.no_account", "Don't have a WhatsApp account?"),
    ("connect.passkey_confirm_body", "Check this code matches the one shown for this link, then confirm."),
    ("connect.passkey_confirm_button", "Confirm"),
    ("connect.passkey_phone_authenticating", "Waiting for the approval on your phone…"),
    ("connect.passkey_phone_connected", "Phone connected. Approve the check on your phone."),
    ("connect.passkey_phone_connecting", "Your phone is connecting…"),
    ("connect.passkey_phone_scan", "Scan this code with your phone to use it for the passkey check."),
    ("connect.passkey_pin_attempts", "{count} attempts left"),
    ("connect.passkey_pin_body", "Your security key asks for its PIN to finish the check. The PIN goes only to the key; it is never stored."),
    ("connect.passkey_pin_cancel", "Cancel"),
    ("connect.passkey_pin_continue", "Continue"),
    ("connect.passkey_pin_set_body", "Your security key has no PIN yet. Choose one to finish the check. It is set on the key itself and never stored here."),
    ("connect.passkey_pin_set_title", "Set a PIN for your security key"),
    ("connect.passkey_pin_title", "Enter your security key PIN"),
    ("connect.passkey_searching", "Looking for your security key…"),
    ("connect.passkey_title", "Passkey verification"),
    ("connect.passkey_touch_key", "Touch your security key to finish the check."),
    ("connect.passkey_use_key", "Use a security key"),
    ("connect.passkey_use_phone", "Use my phone"),
    ("connect.passkey_uv_retry", "That attempt was not accepted. Try again."),
    ("connect.passkey_verifying", "Passkey accepted. Finishing the link…"),
    ("connect.passkey_waiting_body", "WhatsApp requires a passkey check for this account before this computer can link. Choose how to present the passkey saved for WhatsApp."),
    ("connect.phone_subtitle", "Select your country, then enter your phone number."),
    ("connect.search_country", "Search country"),
    ("connect.start_fresh", "Start fresh"),
    ("connect.start_fresh_body", "Your saved chats cannot be opened. Starting fresh sets them aside in a backup folder and starts over. You will need to link your phone again."),
    ("connect.start_fresh_title", "Start fresh?"),
    ("connect.status_banned", "This account is temporarily banned (reason {code})."),
    ("connect.status_code_ready", "Code ready, enter it on your phone."),
    ("connect.status_connecting", "Connecting\u{2026}"),
    ("connect.status_crashed", "The connection stopped: {summary}"),
    ("connect.status_linked", "Linked, this computer is connected."),
    ("connect.status_logged_out", "Logged out, link again to continue."),
    ("connect.status_logging_out", "Logging out…"),
    ("connect.status_passkey_confirm", "Confirm the passkey code to finish linking."),
    ("connect.status_passkey_required", "Passkey verification required."),
    ("connect.status_waiting_scan", "Waiting for scan, point your phone at the code."),
    ("connect.step_linked_devices", "Tap Menu or Settings and select Linked devices"),
    ("connect.step_open_phone", "Open WhatsApp on your phone"),
    ("connect.step_point_phone", "Point your phone to this screen to capture the code"),
    ("connect.terms_privacy", "Terms & Privacy Policy"),
    ("connect.test_mode_line", "Test mode, {status}"),
    ("connect.title", "Scan to log in"),
    ("connect.try_again", "Try again"),
    ("connect.try_demo", "Try the demo"),
    ("connect.waiting_code", "Preparing your pairing code…"),
    ("connect.waiting_qr", "Preparing your QR code…"),
    ("contact.add", "Add to contacts"),
    ("contact.message", "Message"),
    ("conversation.add_to_favorites", "Add to favorites"),
    ("conversation.blocked_note", "You blocked this contact"),
    ("conversation.contact_info", "Contact info"),
    ("conversation.copied", "Copied."),
    ("conversation.copy_selected", "Copy"),
    ("conversation.delete_selected", "Delete"),
    ("conversation.delete_selected_confirm", "Delete for me?"),
    ("conversation.disappearing_off_notice", "Disappearing messages turned off."),
    ("conversation.disappearing_set", "Disappearing messages set to {duration}. New messages will disappear after that time."),
    ("conversation.editing_message", "Editing message"),
    ("conversation.encryption_notice", "Messages and calls are end-to-end encrypted. Only people in this chat can read, listen to, or share them. Click to learn more."),
    ("conversation.history_boundary", "Use WhatsApp on your phone to see messages from before {date}."),
    ("conversation.kept", "Kept"),
    ("conversation.list_open", "View list"),
    ("conversation.mark_unread", "Mark as unread"),
    ("conversation.more_options", "More options"),
    ("conversation.mute_1_week", "Mute for 1 week"),
    ("conversation.mute_8_hours", "Mute for 8 hours"),
    ("conversation.mute_always", "Mute always"),
    ("conversation.mute_notifications", "Mute notifications"),
    ("conversation.pin", "Pin chat"),
    ("conversation.pinned", "Pinned"),
    ("conversation.remove_from_favorites", "Remove from favorites"),
    ("conversation.safety_block", "Block"),
    ("conversation.safety_keep", "Continue"),
    ("conversation.scroll_to_bottom", "Scroll to bottom"),
    ("conversation.scroll_to_latest", "Scroll to latest messages"),
    ("conversation.select_messages", "Select messages"),
    ("conversation.selected_count", "{count} selected"),
    ("conversation.star_selected", "Star"),
    ("conversation.type_message", "Type a message"),
    ("conversation.typing", "typing…"),
    ("conversation.unknown_business_safety", "This business won't see if you read their messages until you reply or add them as a contact."),
    ("conversation.unmute_notifications", "Unmute notifications"),
    ("conversation.unpin", "Unpin chat"),
    ("conversation.unread_messages", "{count} unread messages"),
    ("conversation.unread_one", "1 unread message"),
    ("conversation.unsupported", "This message is not supported"),
    ("conversation.video_call", "Video call"),
    ("conversation.view_profile", "View profile"),
    ("conversation.voice_call", "Voice call"),
    ("custom_theme.accent", "Accent"),
    ("custom_theme.accent_blue", "Blue"),
    ("custom_theme.accent_green", "Green"),
    ("custom_theme.accent_orange", "Orange"),
    ("custom_theme.accent_pink", "Pink"),
    ("custom_theme.accent_purple", "Purple"),
    ("custom_theme.advanced", "Advanced"),
    ("custom_theme.bubble_in", "Incoming bubble"),
    ("custom_theme.bubble_out", "Outgoing bubble"),
    ("custom_theme.chat_bubble", "Chat bubble"),
    ("custom_theme.contrast_warning", "Low contrast: {pair} is {ratio}:1, below the 4.5:1 reading floor"),
    ("custom_theme.customize", "Customize"),
    ("custom_theme.doodle", "WhatsApp doodle"),
    ("custom_theme.enable", "Use custom theme"),
    ("custom_theme.enable_sub", "Off keeps the exact WhatsApp native colors and corners"),
    ("custom_theme.gradient", "Gradient accent"),
    ("custom_theme.gradient_caption", "Blend two colors across accent surfaces"),
    ("custom_theme.gradient_from", "From"),
    ("custom_theme.gradient_to", "To"),
    ("custom_theme.group", "Custom theme"),
    ("custom_theme.hex_error", "Use a hex color like #21C063"),
    ("custom_theme.hex_hint", "Type a hex color, for example #7C3AED."),
    ("custom_theme.hex_invalid", "That is not a hex color. Use six digits, for example #7C3AED."),
    ("custom_theme.pair_badge", "badge text"),
    ("custom_theme.pair_on_accent", "text on accent"),
    ("custom_theme.pair_secondary_on_surface", "secondary text on surface"),
    ("custom_theme.pair_text_on_bubble_in", "text on incoming bubble"),
    ("custom_theme.pair_text_on_bubble_out", "text on outgoing bubble"),
    ("custom_theme.pair_text_on_chip", "text on selected chip"),
    ("custom_theme.pair_text_on_gradient_from", "text on gradient start"),
    ("custom_theme.pair_text_on_gradient_to", "text on gradient end"),
    ("custom_theme.pair_text_on_surface", "text on surface"),
    ("custom_theme.panel_sub", "Accent, gradient, radius"),
    ("custom_theme.preview", "Preview"),
    ("custom_theme.radius", "Corner radius"),
    ("custom_theme.radius_decrease", "Decrease corner radius scale"),
    ("custom_theme.radius_increase", "Increase corner radius scale"),
    ("custom_theme.radius_native", "Native"),
    ("custom_theme.radius_round", "Round"),
    ("custom_theme.radius_scale", "Scale"),
    ("custom_theme.radius_sharp", "Sharp"),
    ("custom_theme.radius_soft", "Soft"),
    ("custom_theme.reset", "Reset to native"),
    ("custom_theme.reset_caption", "Exact WhatsApp native colors and corners"),
    ("custom_theme.see_all", "See all"),
    ("custom_theme.see_less", "See less"),
    ("custom_theme.surface", "Surface"),
    ("custom_theme.text_primary", "Text"),
    ("custom_theme.theme", "Theme"),
    ("custom_theme.theme_sub", "Chat color and wallpaper will change."),
    ("custom_theme.title", "Custom theme"),
    ("custom_theme.wallpaper", "Wallpaper"),
    ("e2ee.communities_prefix", "Your personal messages in communities are "),
    ("editor.add_text", "Add"),
    ("editor.apply", "Apply"),
    ("editor.aspect_free", "Free"),
    ("editor.aspect_original", "Original"),
    ("editor.color_black", "Black"),
    ("editor.color_blue", "Blue"),
    ("editor.color_green", "Green"),
    ("editor.color_orange", "Orange"),
    ("editor.color_purple", "Purple"),
    ("editor.color_red", "Red"),
    ("editor.color_white", "White"),
    ("editor.color_yellow", "Yellow"),
    ("editor.delete_element", "Delete"),
    ("editor.hd", "HD"),
    ("editor.hd_hint", "Send in HD quality. Off sends standard quality, capped at 1600 px."),
    ("editor.no_longer_staged", "That photo is no longer staged, so the edit was dropped."),
    ("editor.no_stickers", "No stickers yet. Add some from the sticker picker."),
    ("editor.open_failed", "That photo could not be opened for editing."),
    ("editor.redo", "Redo"),
    ("editor.rotate", "Rotate"),
    ("editor.text_hint", "Type text to place on the photo"),
    ("editor.title", "Edit photo"),
    ("editor.tool_crop", "Crop"),
    ("editor.tool_pen", "Pen"),
    ("editor.tool_sticker", "Sticker"),
    ("editor.tool_text", "Text"),
    ("editor.undo", "Undo"),
    ("editor.write_failed", "The edited photo could not be written."),
    ("emoji.activity", "Activity"),
    ("emoji.animals", "Animals & Nature"),
    ("emoji.flags", "Flags"),
    ("emoji.food", "Food & Drink"),
    ("emoji.name_check_mark", "check mark button"),
    ("emoji.name_clapping_hands", "clapping hands"),
    ("emoji.name_crescent_moon", "crescent moon"),
    ("emoji.name_cross_mark", "cross mark"),
    ("emoji.name_crying_face", "crying face"),
    ("emoji.name_enraged_face", "enraged face"),
    ("emoji.name_eyes", "eyes"),
    ("emoji.name_face_blowing_kiss", "face blowing a kiss"),
    ("emoji.name_face_tears_joy", "face with tears of joy"),
    ("emoji.name_fire", "fire"),
    ("emoji.name_folded_hands", "folded hands"),
    ("emoji.name_grinning_face", "grinning face"),
    ("emoji.name_hundred_points", "hundred points"),
    ("emoji.name_loudly_crying_face", "loudly crying face"),
    ("emoji.name_party_popper", "party popper"),
    ("emoji.name_red_heart", "red heart"),
    ("emoji.name_rolling_laughing", "rolling on the floor laughing"),
    ("emoji.name_smiling_eyes", "smiling face with smiling eyes"),
    ("emoji.name_smiling_heart_eyes", "smiling face with heart eyes"),
    ("emoji.name_smiling_sunglasses", "smiling face with sunglasses"),
    ("emoji.name_star", "star"),
    ("emoji.name_thinking_face", "thinking face"),
    ("emoji.name_thumbs_down", "thumbs down"),
    ("emoji.name_thumbs_up", "thumbs up"),
    ("emoji.objects", "Objects"),
    ("emoji.recent", "Recent"),
    ("emoji.search_hint", "Search emoji"),
    ("emoji.skin_tone", "Skin tone"),
    ("emoji.skin_tone_dark", "Dark skin tone"),
    ("emoji.skin_tone_default", "Default skin tone"),
    ("emoji.skin_tone_light", "Light skin tone"),
    ("emoji.skin_tone_medium", "Medium skin tone"),
    ("emoji.skin_tone_medium_dark", "Medium-dark skin tone"),
    ("emoji.skin_tone_medium_light", "Medium-light skin tone"),
    ("emoji.smileys_people", "Smileys & People"),
    ("emoji.symbols", "Symbols"),
    ("emoji.tab", "Emoji"),
    ("emoji.travel", "Travel & Places"),
    ("empty.channels_sub", "Channels you follow and channels you own will show here."),
    ("empty.channels_title", "Your channels"),
    ("empty.chats_document", "Send document"),
    ("empty.chats_invite", "Invite friends"),
    ("empty.communities_sub", "Bring members together in topic-based groups and easily send them admin announcements."),
    ("empty.communities_title", "Create a community"),
    ("empty.invite_copied", "Your invite link was copied: {link}"),
    ("empty.invite_unavailable", "Your invite link is not ready yet. Try again once your profile has loaded."),
    ("empty.status_sub", "Share photos, videos and text that disappear after 24 hours."),
    ("empty.status_title", "Share status"),
    ("error.action_refused", "WhatsApp refused that action for this account."),
    ("error.chat_address_refused", "That chat address was not accepted. The message was not sent."),
    ("error.connection_dropped", "The connection dropped. Check your internet and try again."),
    ("error.connection_problem", "The connection had a problem. Check your internet and try again."),
    ("error.copied", "Error details copied to your clipboard."),
    ("error.copy_details", "Copy error details"),
    ("error.group_admin_needed", "That action needs a group admin."),
    ("error.group_not_found", "That group could not be found. It may have been deleted or the link revoked."),
    ("error.no_call_in_progress", "There is no call in progress."),
    ("error.no_call_waiting", "There is no call waiting to answer."),
    ("error.poll_unavailable", "This poll cannot be voted on from whatNext right now."),
    ("error.rate_limited", "WhatsApp is rate limiting this account. Wait a while and try again."),
    ("error.report", "Report"),
    ("event.add_guest", "Add guest"),
    ("event.cancel", "Cancel event"),
    ("event.cancel_confirm", "Cancel"),
    ("event.cancel_title", "Cancel event?"),
    ("event.canceled", "Event canceled"),
    ("event.count_going", "{count} going"),
    ("event.count_maybe", "{count} maybe"),
    ("event.count_not_going", "{count} not going"),
    ("event.create", "Create event"),
    ("event.create_title", "Create event"),
    ("event.description", "Description"),
    ("event.edit", "Edit event"),
    ("event.edit_title", "Edit event"),
    ("event.end_hint", "End HH:MM (optional)"),
    ("event.error_end", "The end time must be after the start time."),
    ("event.error_name", "An event needs a name."),
    ("event.error_start", "Enter the start as a date (YYYY-MM-DD) and a time (HH:MM)."),
    ("event.extra_guests", "Allow extra guests"),
    ("event.going", "Going"),
    ("event.guests", "Guests"),
    ("event.join_call", "Video call"),
    ("event.link", "Link"),
    ("event.location", "Location"),
    ("event.maybe", "Maybe"),
    ("event.name", "Name"),
    ("event.no_responses", "No responses yet"),
    ("event.not_going", "Not going"),
    ("event.pick_date", "Pick a date"),
    ("event.pick_end_date", "Pick an end date"),
    ("event.remove_guest", "Remove guest"),
    ("event.save", "Save changes"),
    ("event.start_hint", "Start HH:MM"),
    ("forward.empty_body", "There is no other chat to forward to yet."),
    ("forward.empty_title", "No chats"),
    ("forward.limit_five", "You can forward to up to 5 chats at a time."),
    ("forward.recent_chats", "Recent chats"),
    ("forward.search", "Search"),
    ("forward.title", "Forward message to"),
    ("gallery.could_not_load", "Could not load"),
    ("gallery.download_to_view", "Download to view"),
    ("gallery.empty_docs_global_body", "Documents shared in your chats will appear here."),
    ("gallery.empty_links_global_body", "Links shared in your chats will appear here."),
    ("gallery.empty_photos_body", "Photos shared in this chat will appear here."),
    ("gallery.empty_photos_global_body", "Photos shared in your chats will appear here."),
    ("gallery.empty_photos_title", "No photos"),
    ("gallery.empty_videos_body", "Videos shared in this chat will appear here."),
    ("gallery.empty_videos_global_body", "Videos shared in your chats will appear here."),
    ("gallery.empty_videos_title", "No videos"),
    ("gallery.forward", "Forward"),
    ("gallery.kind_from", "{kind} from {sender}"),
    ("gallery.loading", "Loading"),
    ("gallery.menu", "Media menu"),
    ("gallery.no_results_for", "No results for “{query}”"),
    ("gallery.search_hint", "Search media"),
    ("gallery.select", "Select"),
    ("gallery.select_all", "Select all"),
    ("gallery.subtitle_global", "Media, documents and links from all chats"),
    ("gallery.tab_documents", "Documents"),
    ("gallery.tab_links", "Links"),
    ("gallery.tab_photos", "Photos"),
    ("gallery.tab_videos", "Videos"),
    ("gallery.try_different_search", "Try a different search."),
    ("gallery.view_once_opens", "View once media opens in the chat."),
    ("group.history_added", "Added {count} member(s)."),
    ("group.history_refused", "{address} could not be added: {reason}."),
    ("group.history_shared", "Shared {count} recent messages with them."),
    ("group.history_skipped", "No history was shared: {reason}."),
    ("group.participant_refused_add", "{address} could not be added: {reason}."),
    ("group.participant_refused_demote", "{address} could not be removed as an admin: {reason}."),
    ("group.participant_refused_promote", "{address} could not be made an admin: {reason}."),
    ("group.participant_refused_remove", "{address} could not be removed: {reason}."),
    ("group.report_admins_body", "Send this message to the admins of {name} for review?"),
    ("group.report_admins_confirm", "Send"),
    ("group.report_admins_title", "Report to admins"),
    ("group.report_sent", "Reported to the group admins."),
    ("groups.add_participants", "Add participants"),
    ("groups.add_photo", "Add photo"),
    ("groups.name_label", "Group subject"),
    ("groups.name_required", "Give the group a name first."),
    ("groups.new_title", "New group"),
    ("help_page.about_row", "About"),
    ("help_page.contact_us", "Contact us"),
    ("help_page.group_project", "The whatNext project"),
    ("help_page.group_whatsapp", "WhatsApp help"),
    ("help_page.help_center", "Help Center"),
    ("help_page.privacy_policy", "Privacy Policy"),
    ("help_page.releases", "Releases"),
    ("help_page.tagline", "An unofficial WhatsApp client for desktop, written in Rust."),
    ("help_page.terms", "Terms and privacy policy"),
    ("help_page.unofficial_note", "whatNext is an unofficial client. It is not affiliated with, endorsed by, or sponsored by WhatsApp LLC or Meta Platforms, Inc."),
    ("help_page.whatsapp_note", "WhatsApp's and Meta's own pages. They cover the WhatsApp service and your WhatsApp account, not this app."),
    ("labels.chat_count_many", "{count} chats"),
    ("labels.chat_count_one", "1 chat"),
    ("labels.color", "Color"),
    ("labels.color_number", "Color {number}"),
    ("labels.delete", "Delete label"),
    ("labels.delete_title", "Delete label?"),
    ("labels.edit", "Edit label"),
    ("labels.empty", "No labels yet"),
    ("labels.empty_caption", "Labels keep chats and messages organized, synced across your devices."),
    ("labels.name", "Name"),
    ("labels.name_in_use", "This name is in use. Choose a different name."),
    ("labels.name_required", "Choose a name for your label."),
    ("labels.new", "New label"),
    ("labels.title", "Labels"),
    ("lists.add_people", "Add people or groups"),
    ("lists.add_to_list", "Add to list"),
    ("lists.change_list", "Change list"),
    ("lists.continue", "Continue"),
    ("lists.create_action", "Create list"),
    ("lists.create_title", "Create new list"),
    ("lists.filter_by_list", "Filter by list"),
    ("lists.includes", "Included"),
    ("lists.intro_edit", "Edit your lists anytime in Settings."),
    ("lists.intro_filters", "Any list you create becomes a filter at the top of your Chats tab."),
    ("lists.intro_private", "Only you can see your lists."),
    ("lists.intro_title", "Organize your chats with Lists"),
    ("lists.name_label", "List name"),
    ("lists.new_entry", "New list"),
    ("locked.code_hint", "Lock code"),
    ("locked.create_body", "This code gates the locked chats folder on this device only. It does not encrypt your chats and never leaves this device."),
    ("locked.create_code", "Create code"),
    ("locked.create_failed", "The code could not be created. Try again."),
    ("locked.create_title", "Create a lock code"),
    ("locked.hide_code", "Hide code"),
    ("locked.mismatch", "The two codes do not match."),
    ("locked.new_code_hint", "New lock code"),
    ("locked.prompt_body", "Enter your lock code to open locked chats."),
    ("locked.repeat_hint", "Repeat the code"),
    ("locked.show_code", "Show code"),
    ("locked.too_short", "Use at least 4 characters."),
    ("locked.unlock", "Unlock"),
    ("locked.wrong_code", "That code does not match."),
    ("menu.copied", "Message copied"),
    ("menu.copy_text", "Copy text"),
    ("menu.delete_for_everyone", "Delete for everyone"),
    ("menu.delete_for_me", "Delete for me"),
    ("menu.delete_title", "Delete message?"),
    ("menu.deleted_toast", "Message deleted"),
    ("menu.delivered_to", "Delivered to"),
    ("menu.downloading", "Downloading\u{2026}"),
    ("menu.forward", "Forward…"),
    ("menu.message_info", "Message info"),
    ("menu.message_info_live_only", "Detailed receipt events appear here in live mode."),
    ("menu.pin_24h", "Pin for 24 hours"),
    ("menu.pin_30d", "Pin for 30 days"),
    ("menu.pin_7d", "Pin for 7 days"),
    ("menu.pin_message", "Pin message"),
    ("menu.played_by", "Played by"),
    ("menu.react", "React"),
    ("menu.react_more", "More reactions"),
    ("menu.read_by", "Read by"),
    ("menu.reply", "Reply"),
    ("menu.report", "Report"),
    ("menu.report_to_admins", "Report to admins"),
    ("menu.resend", "Resend"),
    ("menu.save_to_device", "Download"),
    ("menu.star", "Star"),
    ("menu.status_delivered", "Delivered"),
    ("menu.status_failed", "Failed to send"),
    ("menu.status_played", "Played"),
    ("menu.status_read", "Read"),
    ("menu.status_sending", "Sending…"),
    ("menu.status_sent", "Sent"),
    ("menu.this_contact", "this contact"),
    ("menu.unpin_message", "Unpin message"),
    ("menu.unstar", "Unstar"),
    ("message.audio_file", "Audio file"),
    ("message.deleted", "This message was deleted"),
    ("message.deleted_mine", "You deleted this message"),
    ("message.document", "Document"),
    ("message.edited", "edited"),
    ("message.forwarded", "Forwarded"),
    ("message.forwarded_many", "Forwarded many times"),
    ("message.gif", "GIF"),
    ("message.not_sent", "Not sent"),
    ("message.opened", "Opened"),
    ("message.original_unavailable", "Original message unavailable"),
    ("message.page_one", "1 page"),
    ("message.pages", "{count} pages"),
    ("message.photo", "Photo"),
    ("message.undecryptable", "This message could not be decrypted. It may arrive again when your phone reconnects."),
    ("message.video", "Video"),
    ("nav.account", "Account"),
    ("nav.archived", "Archived"),
    ("nav.badge_new", "new content"),
    ("nav.badge_unread", "{count} unread messages"),
    ("nav.badge_unread_one", "1 unread message"),
    ("nav.bug_center", "Bug center"),
    ("nav.calls", "Calls"),
    ("nav.channels", "Channels"),
    ("nav.chats", "Chats"),
    ("nav.communities", "Communities"),
    ("nav.groups", "Groups"),
    ("nav.labels", "Labels"),
    ("nav.locked", "Locked chats"),
    ("nav.meta_ai", "Meta AI"),
    ("nav.new_updates", "new updates"),
    ("nav.settings", "Settings"),
    ("nav.starred", "Starred"),
    ("nav.update", "Update"),
    ("nav.updates", "Updates"),
    ("notice.account_restricted", "Your account is restricted by WhatsApp. Some messages may not be sent until the restriction ends."),
    ("notice.account_restricted_until", "Your account is restricted by WhatsApp until {date}. Some messages may not be sent until the restriction ends."),
    ("notice.clearing_chat", "Clearing chat\u{2026}"),
    ("notice.creating_event", "Creating event…"),
    ("notice.creating_poll", "Creating poll…"),
    ("notice.deleting_chat", "Deleting chat\u{2026}"),
    ("notice.dispatch_failed", "That action could not be sent: the session is not running. Reconnect and try again."),
    ("notice.forwarding", "Forwarding…"),
    ("notice.group_created", "Group created."),
    ("notice.group_sender", "{sender} in {title}"),
    ("notice.link_copied", "Could not open a browser, the link was copied to your clipboard."),
    ("notice.new_chat_cap", "You've reached the limit for starting new chats."),
    ("notice.new_chat_cap_until", "You've reached the limit for starting new chats. You can start new chats again after {date}."),
    ("notice.new_message", "New message"),
    ("notice.new_message_in_chats", "1 new message in {chats} chats"),
    ("notice.new_message_in_one_chat", "1 new message in 1 chat"),
    ("notice.new_messages", "{count} new messages"),
    ("notice.new_messages_in_chats", "{messages} new messages in {chats} chats"),
    ("notice.new_messages_in_one_chat", "{messages} new messages in 1 chat"),
    ("notice.new_messages_one", "1 new message"),
    ("notice.report_needs_connection", "Reporting needs a live connection."),
    ("notice.report_sent", "Reported. Thanks for letting us know about"),
    ("notice.report_unavailable", "That message is not in the archive, so it cannot be reported."),
    ("notice.retry", "Retry"),
    ("notice.send_failed_generic", "Sending failed: the message was not confirmed delivered. Try again."),
    ("notice.send_failed_offline", "Sending failed: the connection is down. Check the connection and try again."),
    ("notice.send_failed_rejected", "Sending failed: the message was refused and was not delivered."),
    ("notice.send_failed_timeout", "Sending failed: it took too long. Check the connection and try again."),
    ("notice.sending_contact", "Sending contact…"),
    ("notice.updating_members", "Updating members…"),
    ("notifications.autostart_change_failed", "Could not change the start at login setting: {error}"),
    ("notifications.autostart_save_failed", "Could not save the start at login setting: {error}"),
    ("notifications.autostart_save_failed_unrestored", "Could not save the start at login setting: {error}; the start at login entry could not be restored: {rollback_error}"),
    ("notifications.calls_caption", "Get notified about incoming calls"),
    ("notifications.calls_row", "Calls"),
    ("notifications.groups_caption", "Including @mentions and replies"),
    ("notifications.groups_row", "Groups"),
    ("notifications.messages_caption", "Get notified about new messages"),
    ("notifications.messages_row", "Messages"),
    ("notifications.notify_about", "Notify me about"),
    ("notifications.off", "Off"),
    ("notifications.on", "On"),
    ("notifications.outgoing_sound", "Play sound for outgoing messages"),
    ("notifications.outgoing_sound_caption", "Play a short sound when your message is sent"),
    ("notifications.permission_note", "If notifications do not appear, check that whatNext is allowed to send notifications in your device settings."),
    ("notifications.preview", "Show preview"),
    ("notifications.preview_caption", "Show message text in notifications"),
    ("notifications.show", "Show notifications"),
    ("notifications.show_caption", "Get notified about new messages, groups, status and calls"),
    ("notifications.sound", "Notification sound"),
    ("notifications.sound_caption", "Play a sound for every notification category"),
    ("notifications.sound_preview", "Sound and preview"),
    ("notifications.status_body", "New status update"),
    ("notifications.status_caption", "Get notified when contacts post a status"),
    ("notifications.status_row", "Status"),
    ("notifications.status_title", "Status"),
    ("notifications.test", "Send a test notification"),
    ("notifications.test_body", "This is a test notification from whatNext."),
    ("notifications.test_send", "Send"),
    ("photo.unavailable", "Photo unavailable"),
    ("photo.view_once_not_loaded", "That photo could not be loaded, so it has not been used up. You can try opening it again later."),
    ("picker.favorites_recents", "Favorites and recents"),
    ("picker.gif_empty_body", "GIFs you send or save will appear here."),
    ("picker.gif_empty_title", "No GIFs yet"),
    ("picker.gif_search_scope", "Search covers GIFs on this device only."),
    ("picker.no_emoji_body", "No emoji in this category yet."),
    ("picker.no_emoji_title", "No emoji"),
    ("picker.no_favorite_stickers_body", "Stickers you favorite or send will appear here."),
    ("picker.no_favorite_stickers_title", "No favorite stickers"),
    ("picker.no_recent_emoji_body", "Emoji you use will appear here."),
    ("picker.no_recent_emoji_title", "No recent emoji"),
    ("picker.no_stickers_title", "No stickers"),
    ("picker.pack_empty_body", "This pack has no stickers yet."),
    ("picker.search_gifs", "Search GIFs on this device"),
    ("picker.tab_gifs", "GIFs"),
    ("picker.tab_stickers", "Stickers"),
    ("picker.title", "Emoji and stickers"),
    ("pickers.favorites", "Favorites"),
    ("pickers.no_packs_yet", "No sticker packs on this device."),
    ("pickers.recents", "Recents"),
    ("pickers.search_hint", "Search stickers"),
    ("poll.add_option", "Add option"),
    ("poll.allow_multiple", "Allow multiple answers"),
    ("poll.ask_question", "Ask a question"),
    ("poll.channel_loading", "Loading this channel's updates. Try the vote again in a moment."),
    ("poll.create_title", "Create poll"),
    ("poll.error_needs_question_and_options", "A poll needs a question and at least two options."),
    ("poll.option", "Option"),
    ("poll.question", "Question"),
    ("poll.remove_option", "Remove option"),
    ("poll.reorder_option", "Reorder option"),
    ("poll.select_multiple", "Select one or more"),
    ("poll.select_one", "Select one"),
    ("poll.send", "Send poll"),
    ("poll.view_votes", "View votes"),
    ("presence.last_seen_date", "last seen {date} at {time}"),
    ("presence.last_seen_today", "last seen today at {time}"),
    ("presence.last_seen_yesterday", "last seen yesterday at {time}"),
    ("presence.online", "online"),
    ("privacy.about_row", "About"),
    ("privacy.advanced_group", "Advanced"),
    ("privacy.block_contact", "Block a contact"),
    ("privacy.block_picker_none", "No direct chats left to block"),
    ("privacy.blocked", "Blocked contacts"),
    ("privacy.blocked_count", "{count} blocked"),
    ("privacy.blocked_none", "No blocked contacts"),
    ("privacy.blocked_none_caption", "When you block someone, they will appear here."),
    ("privacy.blocked_none_value", "None"),
    ("privacy.calls_row", "Calls"),
    ("privacy.close_friends_caption", "Only your close friends can see status updates you share with them."),
    ("privacy.contacts_except", "My contacts except..."),
    ("privacy.contacts_except_ellipsis", "My contacts except…"),
    ("privacy.default_timer", "Default message timer"),
    ("privacy.default_timer_caption", "New chats start with this disappearing-messages timer. Chats you already have keep their own setting."),
    ("privacy.disable_link_previews", "Disable link previews"),
    ("privacy.disable_link_previews_desc", "To help protect your IP address, previews for links you share in chats will no longer be generated."),
    ("privacy.disappearing_group", "Disappearing messages"),
    ("privacy.except_caption", "People on this list will not see your status updates."),
    ("privacy.exceptions_caption", "People on this list are excluded, even though they are contacts. Changes are sent to WhatsApp immediately."),
    ("privacy.exceptions_confirm", "Replace"),
    ("privacy.exceptions_title", "Replace the exception list?"),
    ("privacy.groups_row", "Groups"),
    ("privacy.known_contacts", "Known contacts"),
    ("privacy.last_seen", "Last seen and online"),
    ("privacy.last_seen_footnote", "If you don't share your last seen or online status, you won't be able to see other people's last seen or online status."),
    ("privacy.last_seen_group", "Who can see my last seen"),
    ("privacy.learn_more", "Learn more"),
    ("privacy.locked_caption", "Locked chats stay hidden behind your lock code and move out of the chat list. Opening one asks for the code first."),
    ("privacy.locked_chats", "Locked chats"),
    ("privacy.locked_count", "{count} locked"),
    ("privacy.locked_none", "No locked chats"),
    ("privacy.locked_none_caption", "Chats you lock will appear here."),
    ("privacy.no_contacts_caption", "Contacts you can pick will appear here."),
    ("privacy.nobody", "Nobody"),
    ("privacy.online_group", "Who can see when I'm online"),
    ("privacy.only_share_caption", "Only the people you pick here can see your status updates."),
    ("privacy.only_share_with", "Only share with..."),
    ("privacy.profile_photo", "Profile photo"),
    ("privacy.read_receipts", "Read receipts"),
    ("privacy.read_receipts_caption", "If you turn this off, you won't send or receive read receipts. Read receipts are always sent for group chats."),
    ("privacy.same_as_last_seen", "Same as last seen"),
    ("privacy.status_close_friends", "Close friends"),
    ("privacy.status_close_friends_include", "Include people"),
    ("privacy.status_contacts", "My contacts"),
    ("privacy.status_cross_post_caption", "Also share my status to"),
    ("privacy.status_except", "My contacts except"),
    ("privacy.status_excluded_count", "{count} contacts excluded"),
    ("privacy.status_excluded_short", "{count} excluded"),
    ("privacy.status_included_count", "{count} included"),
    ("privacy.status_privacy_caption", "Audience who can see my status"),
    ("privacy.status_privacy_footnote", "Privacy changes won't affect statuses you've already shared."),
    ("privacy.status_row", "Status"),
    ("privacy.status_share_facebook", "Share to Facebook"),
    ("privacy.status_share_instagram", "Share to Instagram"),
    ("privacy.status_share_with", "Only share with"),
    ("privacy.status_shared_count", "Only share with {count} contacts"),
    ("privacy.who_can_see", "Who can see my personal information"),
    ("profile.about", "About"),
    ("profile.add", "Add"),
    ("profile.add_favorite", "Add to favorites"),
    ("profile.add_member", "Add member"),
    ("profile.add_member_caption", "Group management applies to live chats."),
    ("profile.add_member_tag", "Add member tag"),
    ("profile.add_members_permission", "Who can add members"),
    ("profile.add_participant", "Add participant"),
    ("profile.add_participant_hint", "Phone number or address"),
    ("profile.add_to_list", "Add to list"),
    ("profile.admin_badge", "Admin"),
    ("profile.admin_reports", "Send for admin review"),
    ("profile.ai_suggest_label", "Try asking"),
    ("profile.approve", "Approve"),
    ("profile.approve_members", "Approve new members"),
    ("profile.block_named", "Block {name}"),
    ("profile.broadcast_info", "Broadcast list info"),
    ("profile.business_loading", "Loading business profile"),
    ("profile.change_photo", "Change photo"),
    ("profile.channel_line", "Channel · {subtitle}"),
    ("profile.channel_plain", "Channel"),
    ("profile.chat_lock", "Chat lock"),
    ("profile.chat_lock_body", "When chat lock is on, this chat asks for your chat lock code before it opens."),
    ("profile.chat_lock_caption", "Lock this chat to keep it behind your app lock. Locked chats stay hidden from the chat list until you unlock them."),
    ("profile.clear_chat", "Clear chat"),
    ("profile.community", "Community"),
    ("profile.contact_info", "Contact info"),
    ("profile.copy_link", "Copy link"),
    ("profile.counts_docs", "Docs"),
    ("profile.counts_links", "Links"),
    ("profile.counts_media", "Media"),
    ("profile.delete_chat", "Delete chat"),
    ("profile.description", "Description"),
    ("profile.description_empty_hint", "Leave the description empty to keep the current one."),
    ("profile.description_label", "Description"),
    ("profile.disappearing", "Disappearing messages"),
    ("profile.disappearing_body", "For more privacy and storage, new messages will disappear from this chat after the duration you choose, unless they are kept. You can change this setting at any time."),
    ("profile.disappearing_footer_after", " in Settings"),
    ("profile.disappearing_footer_before", "Update your "),
    ("profile.disappearing_footer_link", "default message timer"),
    ("profile.disappearing_heading", "Make messages in this chat disappear"),
    ("profile.disappearing_learn_more", "Learn more"),
    ("profile.disappearing_off", "Off"),
    ("profile.duration_24h", "24 hours"),
    ("profile.duration_7d", "7 days"),
    ("profile.duration_90d", "90 days"),
    ("profile.duration_seconds", "{count} seconds"),
    ("profile.edit_group_info_permission", "Who can edit group info"),
    ("profile.encryption", "Encryption"),
    ("profile.encryption_code_pending", "The security code for this chat is not available yet. It will appear here once the session provides it."),
    ("profile.encryption_more", "Messages are end-to-end encrypted. Click for more info."),
    ("profile.encryption_verify", "Messages are end-to-end encrypted. Click to verify."),
    ("profile.encryption_verify_body", "Scan the code or compare the numbers with the other person to verify that this chat is end-to-end encrypted."),
    ("profile.everyone", "Everyone"),
    ("profile.exit_confirm", "Exit"),
    ("profile.exit_group", "Exit group"),
    ("profile.gallery_docs_empty", "No documents"),
    ("profile.gallery_docs_empty_body", "Documents shared in this chat will appear here."),
    ("profile.gallery_links_empty", "No links"),
    ("profile.gallery_links_empty_body", "Links shared in this chat will appear here."),
    ("profile.gallery_media_empty", "No media"),
    ("profile.gallery_media_empty_body", "Media shared in this chat will appear here."),
    ("profile.gallery_photo", "Photo"),
    ("profile.gallery_show_in_chat", "Show in chat"),
    ("profile.gallery_sticker", "Sticker"),
    ("profile.gallery_video", "Video"),
    ("profile.group_info", "Group info"),
    ("profile.group_management_live_only", "Group management applies to live chats."),
    ("profile.group_photo", "Photo"),
    ("profile.group_picture_read_failed", "Could not read that file: {error}"),
    ("profile.group_picture_removing", "Removing the group photo…"),
    ("profile.group_picture_updating", "Updating the group photo…"),
    ("profile.group_settings", "Group settings"),
    ("profile.group_settings_empty", "Group settings will appear here"),
    ("profile.groups_in_common", "{count} groups in common"),
    ("profile.history_failed", "Sharing the recent messages failed."),
    ("profile.history_retry", "Retry sharing"),
    ("profile.invite_link", "Invite link"),
    ("profile.invite_link_caption", "Anyone with this link can join this group. Reset the link to stop the old one from working."),
    ("profile.leave_group_body", "You will no longer be able to send or receive messages in this group."),
    ("profile.leave_group_title", "Exit {name}?"),
    ("profile.limit_sharing", "Limit sharing outside this group"),
    ("profile.link_copied", "Invite link copied."),
    ("profile.make_admin", "Make admin"),
    ("profile.media", "Media, links and docs"),
    ("profile.member_actions", "Member actions"),
    ("profile.member_count", "Group · {count} members"),
    ("profile.member_label", "Your label in this group"),
    ("profile.member_label_hint", "Label, for example: Admin"),
    ("profile.member_label_save", "Save"),
    ("profile.member_requests", "Member requests"),
    ("profile.members", "Members"),
    ("profile.members_count", "{count} members"),
    ("profile.members_empty", "Members will appear here"),
    ("profile.message", "Message"),
    ("profile.messages_encrypted", "Messages are end-to-end encrypted"),
    ("profile.meta_ai_desc", "Responses are generated by AI. Some responses may be inaccurate or inappropriate, including for some teens."),
    ("profile.meta_ai_desc_demo", "Responses are generated by AI. Some responses may be inaccurate or inappropriate, including for some teens."),
    ("profile.meta_ai_line", "AI assistant by Meta"),
    ("profile.meta_suggest_1", "What can you do?"),
    ("profile.meta_suggest_2", "Write a short poem"),
    ("profile.meta_suggest_3", "Help me plan my day"),
    ("profile.meta_suggest_4", "Explain quantum computing simply"),
    ("profile.mute_notifications", "Mute notifications"),
    ("profile.my_about", "About"),
    ("profile.my_about_add", "Add About"),
    ("profile.my_about_dialog_title", "About"),
    ("profile.my_about_dur_1d", "1 day"),
    ("profile.my_about_dur_1h", "1 hour"),
    ("profile.my_about_dur_1w", "1 week"),
    ("profile.my_about_dur_4h", "4 hours"),
    ("profile.my_about_dur_8h", "8 hours"),
    ("profile.my_about_duration", "Until I change it"),
    ("profile.my_about_duration_label", "Duration"),
    ("profile.my_about_preset_available", "Available to chat"),
    ("profile.my_about_preset_exciting", "Exciting!"),
    ("profile.my_about_preset_friends", "Hanging with friends"),
    ("profile.my_about_preset_slow", "Slow to respond"),
    ("profile.my_about_preset_traveling", "Traveling"),
    ("profile.my_about_prompt", "Share a thought"),
    ("profile.my_about_too_long", "About is limited to 50 characters."),
    ("profile.my_about_until", "Until {weekday} at {time}"),
    ("profile.my_about_visibility", "Visible in chats for: {audience}"),
    ("profile.my_about_visibility_unknown", "Visible in chats for: …"),
    ("profile.my_change_photo", "Change profile photo"),
    ("profile.my_default_name", "You"),
    ("profile.my_edit_title", "Profile"),
    ("profile.my_name", "Name"),
    ("profile.my_name_empty", "Your name cannot be empty."),
    ("profile.my_name_hint", "This is the name other people see for you."),
    ("profile.my_name_placeholder", "Your name"),
    ("profile.my_not_linked", "Link your WhatsApp account first. Your name, About and photo live on the account, so there is nothing to edit until this device is linked."),
    ("profile.my_phone", "Phone"),
    ("profile.my_phone_unavailable", "Phone number unavailable"),
    ("profile.my_photo_error", "That file could not be read as an image."),
    ("profile.my_saving", "Saving to your account…"),
    ("profile.my_title", "My profile"),
    ("profile.my_username", "Reserved username"),
    ("profile.my_username_unavailable", "Username editing is not available in whatNext yet."),
    ("profile.name_label", "Name"),
    ("profile.no_contacts_to_add", "No contacts to add"),
    ("profile.no_description", "No description yet."),
    ("profile.no_frequently_forwarded", "Block frequently forwarded messages"),
    ("profile.no_requests", "No pending requests."),
    ("profile.notification_settings", "Notification settings"),
    ("profile.notifications_body", "When notifications are muted, new messages in this group arrive without an alert."),
    ("profile.off", "Off"),
    ("profile.on", "On"),
    ("profile.only_admins", "Only admins"),
    ("profile.participant_address_needed", "Type a phone number or address first."),
    ("profile.reject", "Reject"),
    ("profile.remove_admin", "Remove admin"),
    ("profile.remove_contact", "Remove contact"),
    ("profile.remove_contact_body", "Remove {name} from your contacts?"),
    ("profile.remove_contact_no_number", "That contact has no phone number to remove."),
    ("profile.remove_contact_title", "Remove contact?"),
    ("profile.remove_favorite", "Remove from favorites"),
    ("profile.remove_group_photo_title", "Remove group photo?"),
    ("profile.remove_member_title", "Remove {name} from {group}?"),
    ("profile.remove_photo", "Remove photo"),
    ("profile.report_named", "Report {name}"),
    ("profile.reported_by", "Reported by {names}"),
    ("profile.reported_empty", "No messages have been reported in this group."),
    ("profile.reported_loading", "Loading reported messages"),
    ("profile.reported_messages", "Reported messages"),
    ("profile.reported_not_on_device", "A reported message that is not on this device."),
    ("profile.reported_retry", "Retry"),
    ("profile.reset_link", "Reset link"),
    ("profile.review_requests", "Review"),
    ("profile.save_group_info", "Save group info"),
    ("profile.search", "Search"),
    ("profile.search_members", "Search members"),
    ("profile.see_all_more", "See all ({count} more)"),
    ("profile.send_messages_permission", "Who can send messages"),
    ("profile.share_history", "Share recent messages"),
    ("profile.share_history_caption", "New members receive up to 100 recent text messages from this device when they are added."),
    ("profile.share_link_permission", "Who can share the invite link"),
    ("profile.show_link", "Show link"),
    ("profile.starred_empty", "No starred messages in this chat."),
    ("profile.starred_empty_caption", "Starred messages in this chat will appear here."),
    ("profile.starred_empty_title", "No starred messages"),
    ("profile.starred_messages", "Starred messages"),
    ("profile.unblock", "Unblock"),
    ("profile.unblock_named", "Unblock {name}"),
    ("profile.verify_other", "To verify that messages with {name} are end-to-end encrypted, scan or upload this code on their device. You can also compare the numbers above directly."),
    ("profile.verify_other_pending", "Messages with {name} are end-to-end encrypted. The security code for this chat is not available on this device yet: it appears here once the end-to-end session with this contact has been established, and then you can compare it with the code on their device."),
    ("profile.verify_self", "To verify that messages to yourself are end-to-end encrypted, scan or upload this code on your other device. You can also compare the numbers above directly."),
    ("profile.verify_self_pending", "Messages to yourself are end-to-end encrypted. The security code for this chat is not available on this device yet: it appears here once the end-to-end session has been established, and then you can compare it with the code on your other device."),
    ("profile.verify_title", "Verify security code"),
    ("profile.you", "You"),
    ("search.clear", "Clear search"),
    ("search.in_chat_hint", "Search in chat"),
    ("search.next_match", "Next match"),
    ("search.no_results", "No results"),
    ("search.previous_match", "Previous match"),
    ("settings.about", "About"),
    ("settings.account_security", "Security"),
    ("settings.back_chats", "Back to chats"),
    ("settings.cached_videos_caption", "{size}; videos download again when played"),
    ("settings.change_number", "Change number"),
    ("settings.change_number_caption", "Move your account to a new phone number"),
    ("settings.chats", "Chats"),
    ("settings.clear_cached_videos", "Clear cached videos"),
    ("settings.clear_chat_note", "Clearing a chat here removes its saved downloads and cached videos only. The messages stay; clear or delete the chat itself from Chat history."),
    ("settings.clear_downloads", "Clear downloads"),
    ("settings.clear_search", "Clear search"),
    ("settings.delete_account", "Delete my account"),
    ("settings.download_wifi", "Wi-Fi"),
    ("settings.download_wifi_mobile", "Wi-Fi + mobile"),
    ("settings.downloads_caption", "{size}; files you saved"),
    ("settings.free_up_space", "Free up space"),
    ("settings.live_account", "Live account"),
    ("settings.manage_storage", "Manage storage"),
    ("settings.manage_storage_caption", "Review and delete large items"),
    ("settings.media_auto_download", "Media auto-download"),
    ("settings.media_auto_download_note", "Choose when photos, voice messages and video posters download themselves. Documents download when you save them. This device cannot tell Wi-Fi from mobile data, so both allowing choices download."),
    ("settings.media_documents", "Documents"),
    ("settings.media_photos", "Photos"),
    ("settings.media_videos", "Videos"),
    ("settings.never", "Never"),
    ("settings.no_downloaded_media", "No downloaded media"),
    ("settings.no_downloaded_media_caption", "Media you save or play will appear here by chat."),
    ("settings.no_match", "No settings match your search."),
    ("settings.notifications", "Notifications"),
    ("settings.panel_account_sub", "Security notifications, account info"),
    ("settings.panel_advanced", "Advanced"),
    ("settings.panel_advanced_sub", "Renderer, quality, performance"),
    ("settings.panel_chats_sub", "Theme, chat settings"),
    ("settings.panel_chats_sub_wallpaper", "Theme, wallpaper, chat settings"),
    ("settings.panel_help", "Help and feedback"),
    ("settings.panel_help_sub", "Help Center, contact us, Privacy Policy"),
    ("settings.panel_mood_hint", "Share a thought"),
    ("settings.panel_notifications_sub", "Messages, groups, sounds"),
    ("settings.panel_privacy", "Privacy"),
    ("settings.panel_privacy_sub", "Blocked contacts, disappearing messages"),
    ("settings.panel_profile", "Profile"),
    ("settings.panel_profile_sub", "Name, profile photo, username"),
    ("settings.panel_search", "Search"),
    ("settings.panel_shortcuts", "Keyboard shortcuts"),
    ("settings.panel_shortcuts_sub", "Quick actions"),
    ("settings.panel_storage_sub", "Network usage, auto-download"),
    ("settings.privacy", "Privacy"),
    ("settings.request_account_info", "Request account info"),
    ("settings.request_account_info_caption", "Create a report of your account information"),
    ("settings.save_failed", "Could not save settings: {error}"),
    ("settings.security_notifications", "Security notifications"),
    ("settings.security_notifications_caption", "Get notified when a contact's security code changes"),
    ("settings.security_notifications_unavailable", "whatNext cannot watch security code changes yet, so this notification cannot be turned on here. WhatsApp on your phone still reports them."),
    ("settings.storage_cached_videos", "Cached videos"),
    ("settings.storage_data", "Storage and data"),
    ("settings.storage_downloads", "Downloads"),
    ("settings.storage_note", "Chats and Other count this account on this device. Downloads and cached videos are shared folders, so they include media saved from other accounts on this device."),
    ("settings.storage_other", "Other"),
    ("settings.storage_unavailable", "Storage usage unavailable"),
    ("settings.storage_unmeasured", "whatNext has not measured its storage yet."),
    ("settings.storage_used", "Storage used"),
    ("settings.sync_paused", "Sync paused"),
    ("settings.sync_paused_sub", "Some chats have not finished syncing. Sync continues when the connection returns."),
    ("settings.two_step", "Two-step verification"),
    ("settings.two_step_caption", "Add an extra layer of security"),
    ("shell.action_add_account", "Add account"),
    ("shell.action_add_to_cart", "Add to cart"),
    ("shell.action_announcement_chat", "Announcement chat"),
    ("shell.action_business", "Business action"),
    ("shell.action_channel", "Channel action"),
    ("shell.action_channel_directory", "Channel directory"),
    ("shell.action_community", "Community action"),
    ("shell.action_connect_retry", "Connect retry"),
    ("shell.action_follow_channel", "Follow channel"),
    ("shell.action_manage_storage", "Manage storage"),
    ("shell.action_new_chat", "New chat action"),
    ("shell.action_open_post_media", "Open post media"),
    ("shell.action_payments", "Payments"),
    ("shell.action_restart", "Restart"),
    ("shell.action_search", "Search action"),
    ("shell.action_share_profile", "Share profile"),
    ("shell.action_status", "Status action"),
    ("shell.action_switch_account", "Switch account"),
    ("shell.all_chats_archive_body", "{count} chats will move to Archived. You can unarchive them at any time."),
    ("shell.all_chats_archive_title", "Archive all chats?"),
    ("shell.all_chats_archiving", "Archiving"),
    ("shell.all_chats_clear_body", "All messages in {count} chats will be cleared. The chats stay in your list."),
    ("shell.all_chats_clear_title", "Clear all chats?"),
    ("shell.all_chats_clearing", "Clearing"),
    ("shell.all_chats_delete_body", "{count} chats will be deleted from your chat list."),
    ("shell.all_chats_delete_title", "Delete all chats?"),
    ("shell.all_chats_deleting", "Deleting"),
    ("shell.all_chats_progress", "{verb} {total} chats"),
    ("shell.all_chats_progress_error", "{verb} {accepted} of {total} chats; {error}"),
    ("shell.all_chats_progress_partial", "{verb} {accepted} of {total} chats"),
    ("shell.archive_all", "Archive all"),
    ("shell.block_body", "Blocked contacts will no longer be able to call or message you."),
    ("shell.block_title", "Block {name}?"),
    ("shell.broadcast_unavailable", "Broadcast lists are not available on linked devices"),
    ("shell.bug_bundle_export_failed", "Could not export the bug bundle."),
    ("shell.bug_bundle_exported", "Bug bundle exported: {file}"),
    ("shell.call_link_copied", "Call link copied"),
    ("shell.camera_save_failed", "Could not save the photo"),
    ("shell.channel_create_failed", "Creating the channel failed"),
    ("shell.channel_invite_unavailable", "Invite link is not available for this channel yet"),
    ("shell.channel_post_copied", "Post copied"),
    ("shell.channel_report_unavailable", "Reporting a channel is not available in this client yet."),
    ("shell.channel_save_failed", "Saving channel changes failed"),
    ("shell.chat_archived", "Chat archived"),
    ("shell.chat_unarchived", "Chat unarchived"),
    ("shell.chats_archived", "{count} chats archived"),
    ("shell.chats_unarchived", "{count} chats unarchived"),
    ("shell.clear_all", "Clear all"),
    ("shell.clear_downloads_body", "Media you saved from chats is deleted from this device, including media saved from other accounts here. The messages stay in their chats."),
    ("shell.clear_downloads_title", "Clear downloads?"),
    ("shell.clear_label", "Clear"),
    ("shell.clear_media_body", "{size} in {files} files will be removed from this device. The messages stay in the chat."),
    ("shell.clear_media_title", "Clear media from {name}?"),
    ("shell.clear_videos_body", "Videos you played download again when you play them. Saved downloads and messages stay."),
    ("shell.clear_videos_title", "Clear cached videos?"),
    ("shell.cleared_media_files", "Cleared {files} media files from {name}"),
    ("shell.cleared_storage", "Cleared {count} {what} ({freed})"),
    ("shell.cleared_storage_partial", "Cleared {count} {what} ({freed}); {failed} could not be removed"),
    ("shell.community_create_failed", "Creating the community failed"),
    ("shell.community_invite_unchecked", "That invite link could not be checked"),
    ("shell.community_join_failed", "Joining by link failed"),
    ("shell.community_photo_failed", "The community photo could not be set."),
    ("shell.contact_add_no_chat", "A picked contact has no chat to add yet"),
    ("shell.contact_save_unavailable", "Saving a contact is not available in this build yet"),
    ("shell.contact_unavailable", "That contact is no longer available."),
    ("shell.delete_all", "Delete all"),
    ("shell.delete_label_body", "This label will be deleted."),
    ("shell.delete_label_title", "Delete label?"),
    ("shell.delete_quick_reply_body", "This quick reply will be deleted."),
    ("shell.delete_quick_reply_title", "Delete quick reply?"),
    ("shell.error_details_copied", "Error details copied"),
    ("shell.event_unavailable", "That event is no longer available."),
    ("shell.exit_body", "You will no longer receive messages from this group."),
    ("shell.exit_title", "Exit {name}?"),
    ("shell.exited_group", "You exited the group"),
    ("shell.file_read_failed", "Could not read that file: {error}"),
    ("shell.file_unreadable", "That file could not be read."),
    ("shell.focus_account", "Account"),
    ("shell.focus_attach", "Attach"),
    ("shell.focus_chat_info", "Chat info"),
    ("shell.focus_connect", "Connect"),
    ("shell.focus_conversation", "Conversation"),
    ("shell.focus_dialog", "Dialog"),
    ("shell.focus_media_viewer", "Media viewer"),
    ("shell.focus_menu", "Menu"),
    ("shell.focus_message", "Message"),
    ("shell.focus_panel", "Panel"),
    ("shell.focus_picker", "Picker"),
    ("shell.frame_failed", "Something went wrong drawing the window. The rest of whatNext is unaffected."),
    ("shell.frame_failed_body", "whatNext is still running and your chats are safe. Try drawing the window again, or restart whatNext if this keeps happening."),
    ("shell.frame_failed_title", "The window could not be drawn"),
    ("shell.frame_retry", "Try again"),
    ("shell.gif_empty_file", "That GIF file is empty"),
    ("shell.gif_read_failed", "Could not read the GIF file: {error}"),
    ("shell.gif_unavailable", "That GIF is no longer on this device"),
    ("shell.group_create_failed", "Creating the group failed"),
    ("shell.group_created", "Group created"),
    ("shell.hex_color_error", "That is not a hex color. Use six digits, for example #7C3AED."),
    ("shell.image_unusable", "That image cannot be used."),
    ("shell.invite_link_copied", "Invite link copied"),
    ("shell.label_gone", "That label no longer exists"),
    ("shell.link_chat_locked", "That chat sits in the locked folder; unlock the folder first."),
    ("shell.link_chat_missing", "That link points at a chat this account does not have."),
    ("shell.link_copied", "Link copied"),
    ("shell.link_demo", "Links open in the live client; the demo cannot follow them."),
    ("shell.link_not_openable", "That link is not a whatNext link this build can open."),
    ("shell.media_unavailable", "That media is no longer available"),
    ("shell.messages_deleted", "{deleted} messages deleted"),
    ("shell.missed_call", "Missed call"),
    ("shell.missed_call_from", "Missed call from {title}"),
    ("shell.no_active_call", "No active call"),
    ("shell.no_chats_archive", "No chats to archive"),
    ("shell.no_chats_clear", "No chats to clear"),
    ("shell.no_chats_delete", "No chats to delete"),
    ("shell.nothing_to_clear", "Nothing to clear"),
    ("shell.notifications_muted", "Notifications muted"),
    ("shell.notifications_unmuted", "Notifications unmuted"),
    ("shell.own_business_profile", "This is your own business profile"),
    ("shell.passkey_check_failed", "the passkey check could not be started"),
    ("shell.passkey_check_stopped", "the passkey check stopped unexpectedly"),
    ("shell.payments_unavailable", "Payments are not available in this build"),
    ("shell.phone_copied", "Phone number copied"),
    ("shell.pin_limit", "You can pin up to {count} chats"),
    ("shell.place_search_failed", "Place search failed. Check your connection."),
    ("shell.profile_save_failed", "Saving your profile failed."),
    ("shell.profile_saving_progress", "Saving your profile is already in progress"),
    ("shell.recording_cancel", "Cancel recording"),
    ("shell.recording_pause", "Pause recording"),
    ("shell.recording_resume", "Resume recording"),
    ("shell.recording_send", "Send voice message"),
    ("shell.recording_slide_cancel", "Slide to cancel"),
    ("shell.remove_group_photo_title", "Remove group photo?"),
    ("shell.remove_member_title", "Remove {name} from {group}?"),
    ("shell.report_body", "The last messages from this chat will be forwarded for review."),
    ("shell.report_title", "Report {name}?"),
    ("shell.saved_to", "Saved to {path}"),
    ("shell.select_chat_first", "Select a chat first"),
    ("shell.settings_account_info_unavailable", "Requesting account info is not available in whatNext yet. Use WhatsApp on your phone to request your account report."),
    ("shell.settings_action_unavailable", "That settings action is not available in this build yet."),
    ("shell.settings_backup_unavailable", "Chat backup is not available in whatNext yet. Your chats stay in the encrypted archive on this device."),
    ("shell.settings_change_number_unavailable", "Changing your number is not available in whatNext yet. Use WhatsApp on your phone to change your number."),
    ("shell.settings_delete_account_unavailable", "Deleting your account is not available in whatNext yet. Use WhatsApp on your phone if you want to delete your account."),
    ("shell.settings_export_unavailable", "Exporting a chat is not available in whatNext yet."),
    ("shell.settings_two_step_unavailable", "Two-step verification cannot be managed in whatNext yet. Use WhatsApp on your phone to turn it on or change your PIN."),
    ("shell.status_unavailable", "That status is no longer available."),
    ("shell.sticker_error", "Sticker: {error}"),
    ("shell.sticker_not_image", "Could not use {name}: that file is not an image"),
    ("shell.sticker_not_readable", "not a readable image: {error}"),
    ("shell.sticker_read_failed", "Could not read the sticker file: {error}"),
    ("shell.sticker_unavailable", "That sticker is no longer on this device"),
    ("shell.storage_cached_videos", "cached videos"),
    ("shell.storage_downloads", "downloads"),
    ("shell.storage_freed", "{freed} will be freed. {body}"),
    ("shell.storage_unavailable", "Manage storage is not available without a linked account's folders."),
    ("shell.test_notification", "This is a test notification from whatNext."),
    ("shell.tray_open", "Open whatNext"),
    ("shell.tray_quit", "Quit"),
    ("shell.turn_on_app_lock", "Turn on app lock in Settings first"),
    ("shell.unavailable_action", "{what} is not available in this build yet"),
    ("shell.unblock_body", "This contact will be able to call and message you again."),
    ("shell.unblock_title", "Unblock {name}?"),
    ("shell.update_in_progress", "Update already in progress"),
    ("shell.view_once_opens_chat", "View-once media opens in its chat"),
    ("shell.view_once_voice", "View once voice message. For your privacy, it opens only on your phone."),
    ("shell.webp_encode_failed", "WebP encode failed: {error}"),
    ("shortcuts.archive", "Archive chat"),
    ("shortcuts.attach", "Attach"),
    ("shortcuts.attach_options", "Open attachment options"),
    ("shortcuts.block", "Block chat"),
    ("shortcuts.call_camera", "Toggle camera"),
    ("shortcuts.call_camera_label", "Call camera"),
    ("shortcuts.call_end", "End call"),
    ("shortcuts.call_hand", "Raise hand"),
    ("shortcuts.call_mute", "Toggle mute"),
    ("shortcuts.call_mute_label", "Call mute"),
    ("shortcuts.calls", "Calls"),
    ("shortcuts.chat_info", "Open chat info"),
    ("shortcuts.chat_info_label", "Chat info"),
    ("shortcuts.close_chat", "Close chat"),
    ("shortcuts.edit_last", "Edit last message"),
    ("shortcuts.edit_last_label", "Edit last message"),
    ("shortcuts.emoji_panel", "Emoji panel"),
    ("shortcuts.mark_unread", "Mark as unread"),
    ("shortcuts.mute", "Mute"),
    ("shortcuts.mute_chat", "Mute chat"),
    ("shortcuts.new_chat", "New chat"),
    ("shortcuts.new_group", "New group"),
    ("shortcuts.next_chat", "Next chat"),
    ("shortcuts.ok", "OK"),
    ("shortcuts.open_settings", "Settings"),
    ("shortcuts.pin", "Pin chat"),
    ("shortcuts.prev_chat", "Previous chat"),
    ("shortcuts.prev_chat_label", "Previous chat"),
    ("shortcuts.profile_about", "Profile and About"),
    ("shortcuts.profile_about_label", "Profile and about"),
    ("shortcuts.search", "Search"),
    ("shortcuts.search_chat", "Search chat"),
    ("shortcuts.search_in_chat", "Search in chat"),
    ("shortcuts.search_in_chat_label", "Search in chat"),
    ("shortcuts.send_ptt", "Send PTT"),
    ("shortcuts.send_voice", "Send voice message"),
    ("shortcuts.sticker_panel", "Sticker panel"),
    ("shortcuts.title", "Keyboard shortcuts"),
    ("shortcuts.voice_speed_down", "Decrease voice speed"),
    ("shortcuts.voice_speed_down_label", "Voice speed down"),
    ("shortcuts.voice_speed_up", "Increase voice speed"),
    ("shortcuts.voice_speed_up_label", "Voice speed up"),
    ("starred.empty", "Nothing starred yet"),
    ("starred.empty_caption", "Star a message and it shows up here."),
    ("starred.kind_audio", "Audio"),
    ("starred.kind_document", "Document"),
    ("starred.kind_event", "Event"),
    ("starred.kind_photo", "Photo"),
    ("starred.kind_poll", "Poll"),
    ("starred.kind_sticker", "Sticker"),
    ("starred.kind_video", "Video"),
    ("starred.kind_voice", "Voice message"),
    ("stickers.in_favorites", "In favorites"),
    ("stickers.pack_count", "{count} stickers"),
    ("stickers.sticker", "Sticker"),
    ("time.month_1", "January"),
    ("time.month_10", "October"),
    ("time.month_11", "November"),
    ("time.month_12", "December"),
    ("time.month_2", "February"),
    ("time.month_3", "March"),
    ("time.month_4", "April"),
    ("time.month_5", "May"),
    ("time.month_6", "June"),
    ("time.month_7", "July"),
    ("time.month_8", "August"),
    ("time.month_9", "September"),
    ("time.today", "Today"),
    ("time.weekday_0", "Sunday"),
    ("time.weekday_1", "Monday"),
    ("time.weekday_2", "Tuesday"),
    ("time.weekday_3", "Wednesday"),
    ("time.weekday_4", "Thursday"),
    ("time.weekday_5", "Friday"),
    ("time.weekday_6", "Saturday"),
    ("time.yesterday", "Yesterday"),
    ("tray.hide_failed_body", "The window stayed visible when whatNext tried to move it to the tray, so closing the window now quits whatNext instead."),
    ("tray.hide_failed_title", "whatNext cannot hide to the tray on this desktop"),
    ("tray.still_running_body", "whatNext moved to the system tray. Open it again from the tray icon, or quit from the tray icon's menu."),
    ("tray.still_running_title", "whatNext is still running"),
    ("updates.add_prompt", "Tap to add a status update"),
    ("updates.add_status", "Add status"),
    ("updates.audience", "Audience"),
    ("updates.caption_hint", "Add a caption"),
    ("updates.composer_hint", "Type a status"),
    ("updates.composer_title", "New status"),
    ("updates.delete", "Delete status"),
    ("updates.empty", "No status updates yet"),
    ("updates.empty_caption", "Status updates from your contacts will show up here."),
    ("updates.hide", "Hide"),
    ("updates.menu", "Status menu"),
    ("updates.mute", "Mute status updates"),
    ("updates.my_status", "My status"),
    ("updates.no_viewers", "No views yet"),
    ("updates.privacy_none", "No contacts yet"),
    ("updates.recent", "Recent updates"),
    ("updates.reply_hint", "Reply to this status"),
    ("updates.search", "Search"),
    ("updates.search_hint", "Search…"),
    ("updates.show", "Show"),
    ("updates.status_privacy", "Status privacy"),
    ("updates.surface_title", "Updates"),
    ("updates.title", "Status"),
    ("updates.unmute", "Unmute status updates"),
    ("updates.viewed", "Viewed updates"),
    ("updates.viewed_by", "Viewed by"),
    ("video.demo_unavailable", "Videos cannot be played in test mode."),
    ("video.view_once_not_loaded", "That video could not be loaded, so it has not been used up. You can try opening it again later."),
    ("view_once.label", "View once"),
    (
        "view_once.photo",
        "View once photo. For your privacy, it opens only on your phone.",
    ),
    (
        "view_once.video",
        "View once video. For your privacy, it opens only on your phone.",
    ),
    (
        "view_once.voice",
        "View once voice message. For your privacy, it opens only on your phone.",
    ),
    ("viewer.next", "Next"),
    ("viewer.photo_failed", "This photo could not be loaded."),
    ("viewer.position", "{date} · {position} of {total}"),
    ("viewer.previous", "Previous"),
    ("viewer.reset_zoom", "Reset zoom"),
    ("viewer.video_failed", "This video could not be loaded."),
    ("viewer.you", "You"),
    ("voice.decode_failed", "That voice note could not be decoded."),
    ("voice.demo_unavailable", "Voice messages cannot be played in test mode."),
    ("voice.encode_failed", "That voice note could not be finished."),
    ("voice.microphone_format_unsupported", "That microphone's audio format is not supported."),
    ("voice.microphone_unavailable", "Microphone unavailable. Check the microphone permission and try again."),
    ("voice.no_audio", "That voice note has no audio."),
    ("voice.no_microphone", "No microphone found."),
    ("voice.not_playable_format", "That voice note is not in a format whatNext can play."),
    ("voice.nothing_recorded", "Nothing was recorded."),
    ("voice.output_not_found", "No audio output device found."),
    ("voice.output_unavailable", "Audio output unavailable. Check the output device and try again."),
    ("voice.output_unsupported", "That audio output format is not supported."),
    ("voice.pause_recording", "Pause recording"),
    ("voice.playback_start_failed", "Could not start playback."),
    ("voice.playback_stopped", "Playback stopped before it started."),
    ("voice.record_label", "Voice message"),
    ("voice.recorder_start_failed", "Could not start the recorder."),
    ("voice.resume_recording", "Resume recording"),
    ("voice.speed_label", "Playback speed"),
    ("voice.too_long", "That voice note is too long to play."),
];

/// Indonesian, copied verbatim from
/// `crates/app/locales/id/<domain>.toml`, key-identical to
/// [`EN`]. Sorted by key.
pub const ID: &[(&str, &str)] = &[
    ("about_page.app", "Aplikasi"),
    ("about_page.auto_check", "Pemeriksaan otomatis"),
    ("about_page.auto_check_caption", "Periksa versi baru sekali sehari saat dibuka"),
    ("about_page.autostart", "Mulai saat login"),
    ("about_page.autostart_caption", "Jalankan whatNext otomatis saat Anda masuk ke komputer ini"),
    ("about_page.built_egui", "Toolkit UI mode langsung yang digunakan untuk menggambar setiap layar."),
    ("about_page.built_image", "Dekode foto, poster video, dan stiker."),
    ("about_page.built_keyring", "Penyimpanan kredensial sistem operasi untuk kunci yang disimpan."),
    ("about_page.built_rusqlite", "Arsip lokal terenkripsi untuk chat dan pesan."),
    ("about_page.built_tokio", "Runtime asinkron di balik pekerjaan jaringan backend."),
    ("about_page.built_ureq", "Klien HTTPS kecil di balik pemeriksaan dan pengunduhan pembaruan."),
    ("about_page.built_whatsapp_rust", "Pustaka protokol WhatsApp yang digunakan backend untuk berkomunikasi."),
    ("about_page.built_with", "Dibangun dengan"),
    ("about_page.built_with_summary", "egui dan eframe untuk antarmuka, whatsapp-rust untuk protokol WhatsApp, rusqlite dan SQLCipher untuk arsip lokal."),
    ("about_page.check_updates", "Periksa pembaruan"),
    ("about_page.created_by", "Dibuat oleh"),
    ("about_page.demo_mode", "Mode demo"),
    ("about_page.dialog_current_version", "Versi saat ini"),
    ("about_page.dialog_downloading", "Mengunduh versi baru… {percent}%"),
    ("about_page.dialog_downloading_unknown", "Mengunduh versi baru…"),
    ("about_page.dialog_later", "Nanti saja"),
    ("about_page.dialog_new_version", "Versi baru"),
    ("about_page.dialog_notes_heading", "Yang baru"),
    ("about_page.dialog_ready_body", "Versi {version} sudah terpasang. Mulai ulang whatNext untuk memakainya."),
    ("about_page.dialog_ready_body_installer", "Penginstal versi {version} sudah diunduh dan terverifikasi. Jalankan untuk menyelesaikan pembaruan; whatNext akan tertutup selama pemasangan."),
    ("about_page.dialog_retry", "Coba lagi"),
    ("about_page.dialog_title_available", "Pembaruan tersedia"),
    ("about_page.dialog_title_checking", "Memeriksa pembaruan"),
    ("about_page.dialog_title_downloading", "Memperbarui whatNext"),
    ("about_page.dialog_title_failed", "Pembaruan gagal"),
    ("about_page.dialog_title_ready", "Pembaruan siap"),
    ("about_page.dialog_title_up_to_date", "Sudah versi terbaru"),
    ("about_page.failure_bad_release_data", "Jawaban pembaruan tidak dapat dibaca. Silakan coba lagi."),
    ("about_page.failure_check_stopped", "Pemeriksaan pembaruan berhenti secara tak terduga. Silakan coba lagi."),
    ("about_page.failure_checksum_mismatch", "Berkas yang diunduh tidak cocok dengan checksum yang diterbitkan, jadi berkas itu dihapus dan tidak ada yang diubah."),
    ("about_page.failure_checksum_missing_entry", "Berkas checksum tidak mencantumkan unduhan ini, jadi tidak ada yang diubah."),
    ("about_page.failure_checksum_too_large", "Ukuran berkas checksum tidak terduga besar, jadi tidak ada yang diubah."),
    ("about_page.failure_checksum_unreadable", "Berkas checksum tidak dapat dibaca, jadi tidak ada yang diubah."),
    ("about_page.failure_download_interrupted", "Pengunduhan terputus, jadi tidak ada yang diubah."),
    ("about_page.failure_download_save", "Unduhan tidak dapat disimpan, jadi tidak ada yang diubah."),
    ("about_page.failure_download_stopped", "Pengunduhan pembaruan berhenti secara tak terduga. Silakan coba lagi."),
    ("about_page.failure_file_operation", "Operasi berkas gagal, jadi tidak ada yang diubah."),
    ("about_page.failure_installer_launch_failed", "Penginstal tidak dapat dimulai, jadi tidak ada yang terpasang. whatNext masih berjalan; silakan coba Pasang sekarang lagi."),
    ("about_page.failure_net_status", "GitHub tidak dapat menyelesaikan permintaan itu (kesalahan {code}). Silakan coba lagi nanti."),
    ("about_page.failure_net_timeout", "Server pembaruan terlalu lama menjawab. Periksa koneksi Anda dan coba lagi."),
    ("about_page.failure_net_unreachable", "Tidak dapat menjangkau GitHub. Periksa koneksi internet Anda dan coba lagi."),
    ("about_page.failure_no_asset", "Tidak ada unduhan untuk jenis komputer ini di halaman rilis."),
    ("about_page.failure_no_checksum_file", "Rilis itu tidak memiliki berkas checksum, jadi unduhan tidak dapat diverifikasi."),
    ("about_page.failure_restart_failed", "Pembaruan terpasang, tetapi salinan baru tidak dapat dimulai. Silakan buka kembali whatNext sendiri."),
    ("about_page.failure_signature_mismatch", "Tanda tangan berkas checksum tidak cocok dengan kunci rilis, jadi pembaruan ditolak."),
    ("about_page.failure_signature_too_large", "Ukuran tanda tangan checksum tidak terduga besar, jadi pembaruan ditolak."),
    ("about_page.failure_signature_unreadable", "Tanda tangan checksum tidak dapat dibaca, jadi pembaruan ditolak."),
    ("about_page.failure_size_mismatch", "Unduhan tidak cocok dengan ukuran yang diterbitkan untuknya, jadi tidak ada yang diubah."),
    ("about_page.failure_size_unknown", "Rilis tidak menyebutkan seberapa besar unduhan ini seharusnya, jadi tidak dapat diperiksa dengan aman. Tidak ada yang diubah."),
    ("about_page.failure_swap_failed", "Versi baru tidak dapat dipasang. Versi Anda saat ini tidak berubah."),
    ("about_page.failure_system_package_update", "Salinan ini dipasang oleh sistem Anda, jadi harus diperbarui dari halaman rilis."),
    ("about_page.failure_unsigned_release", "Rilis itu tidak ditandatangani, jadi pembaruan tidak dapat dipercaya."),
    ("about_page.failure_untrusted_asset", "Rilis itu mengarah ke alamat unduhan yang tidak dipercaya whatNext, jadi tidak ada yang diunduh."),
    ("about_page.failure_updates_folder", "whatNext tidak dapat membuat folder pembaruannya, jadi tidak ada yang diubah."),
    ("about_page.finish", "Selesai"),
    ("about_page.install_now", "Pasang sekarang"),
    ("about_page.legal", "Hukum"),
    ("about_page.license", "Lisensi"),
    ("about_page.live_mode", "Mode langsung"),
    ("about_page.live_mode_test", "Mode langsung (mode uji)"),
    ("about_page.people", "Orang"),
    ("about_page.release_page", "Buka halaman rilis"),
    ("about_page.report_bug", "Laporkan bug"),
    ("about_page.repository", "Repositori"),
    ("about_page.restart_now", "Mulai ulang sekarang"),
    ("about_page.status", "Status"),
    ("about_page.status_available", "Versi {version} tersedia."),
    ("about_page.status_available_generic", "Versi baru tersedia."),
    ("about_page.status_checking", "Memeriksa pembaruan…"),
    ("about_page.status_not_checked", "Belum diperiksa."),
    ("about_page.status_ready", "Pembaruan terpasang. Mulai ulang whatNext untuk menyelesaikan."),
    ("about_page.status_ready_installer", "Penginstal sudah diunduh dan terverifikasi. Jalankan untuk menyelesaikan pembaruan."),
    ("about_page.status_up_to_date", "Anda menggunakan versi terbaru."),
    ("about_page.system_package", "Dipasang oleh sistem Anda"),
    ("about_page.system_package_body", "Salinan ini berasal dari paket sistem, jadi whatNext tidak dapat menggantinya sendiri. Dapatkan versi baru dari halaman rilis."),
    ("about_page.tray", "Pertahankan whatNext di system tray"),
    ("about_page.tray_caption", "Menutup jendela menyembunyikan whatNext ke tray alih-alih keluar, selama host tray berjalan"),
    ("about_page.tray_caption_deep", "Tampilkan ikon tray dengan Buka dan Keluar selama whatNext berjalan. Menutup jendela tetap keluar pada build ini"),
    ("about_page.unofficial", "Klien tidak resmi"),
    ("about_page.unofficial_body", "whatNext adalah klien tidak resmi. Aplikasi ini tidak berafiliasi dengan, didukung oleh, atau disponsori oleh WhatsApp LLC atau Meta Platforms, Inc. \"WhatsApp\" adalah merek dagang dari pemiliknya masing-masing."),
    ("about_page.update", "Pembaruan"),
    ("about_page.update_now", "Perbarui sekarang"),
    ("about_page.updates", "Pembaruan"),
    ("about_page.version", "Versi"),
    ("about_page.version_check", "Pemeriksaan versi"),
    ("account.add_account", "Tambah akun"),
    ("account.demo_banner_body", "Chat contoh, tidak ada yang dikirim ke mana pun."),
    ("account.demo_not_linked", "Data demo, tidak tertaut"),
    ("account.demo_session", "Sesi demo"),
    ("account.exit_demo", "Keluar demo"),
    ("account.log_out", "Keluar dari akun"),
    ("account.log_out_body", "Anda ingin keluar?"),
    ("account.log_out_title", "Keluar dari akun?"),
    ("account.manage_profiles", "Kelola profil"),
    ("account.quit", "Keluar"),
    ("account.stored_account", "Akun tersimpan"),
    ("advanced_page.animations", "Animasi"),
    ("advanced_page.animations_caption", "Gerak dan transisi antarmuka"),
    ("advanced_page.behavior", "Perilaku"),
    ("advanced_page.cache_size", "Ukuran cache"),
    ("advanced_page.debug", "Log debug"),
    ("advanced_page.debug_caption", "Log lokal detail untuk laporan bug. Berlaku saat whatNext dimulai ulang."),
    ("advanced_page.frame_cap", "Batas frame rate"),
    ("advanced_page.frame_cap_unlimited", "Tanpa batas"),
    ("advanced_page.intro", "Pengaturan ini milik whatNext sendiri, bukan akun WhatsApp Anda."),
    ("advanced_page.language", "Bahasa aplikasi"),
    ("advanced_page.language_en", "English"),
    ("advanced_page.language_id", "Bahasa Indonesia"),
    ("advanced_page.language_system", "Default sistem"),
    ("advanced_page.media_high", "Tinggi (2048 px)"),
    ("advanced_page.media_low", "Rendah (512 px)"),
    ("advanced_page.media_quality", "Kualitas media"),
    ("advanced_page.media_standard", "Standar (1024 px)"),
    ("advanced_page.render_scale", "Skala render"),
    ("advanced_page.render_scale_caption", "Resolusi antarmuka ditampilkan, relatif terhadap layar Anda."),
    ("advanced_page.renderer", "Renderer"),
    ("advanced_page.renderer_glow", "OpenGL"),
    ("advanced_page.renderer_gpui", "GPUI"),
    ("advanced_page.renderer_note", "Build ini menampilkan antarmuka dengan GPUI di GPU. Tidak ada pilihan renderer di sini."),
    ("advanced_page.renderer_wgpu_short", "Wgpu"),
    ("advanced_page.title", "Lanjutan"),
    ("app_lock.body", "Kode ini hanya mengunci jendela ini di perangkat ini. Kode ini tidak mengenkripsi chat Anda. Lupa? Keluar dari perangkat tertaut di telepon Anda untuk menghapusnya."),
    ("app_lock.caption", "Minta kode kunci lokal saat whatNext dibuka. Kode ini hanya mengunci jendela ini di perangkat ini; kode ini tidak mengenkripsi chat Anda."),
    ("app_lock.change_title", "Ubah kode kunci"),
    ("app_lock.clear", "Hapus"),
    ("app_lock.confirm_password", "Masukkan kata sandi sekali lagi untuk konfirmasi"),
    ("app_lock.confirm_pin", "Masukkan PIN sekali lagi untuk konfirmasi"),
    ("app_lock.continue", "Lanjut"),
    ("app_lock.create_body", "Kode ini akan mengunci seluruh jendela whatNext saat dibuka dan kapan pun Anda menguncinya. Kode ini tetap di perangkat ini dan tidak mengenkripsi chat Anda."),
    ("app_lock.create_password", "Pilih kata sandi"),
    ("app_lock.create_pin", "Pilih PIN minimal 4 digit"),
    ("app_lock.create_title", "Buat kode kunci"),
    ("app_lock.current_password", "Masukkan kata sandi Anda saat ini"),
    ("app_lock.current_pin", "Masukkan PIN Anda saat ini"),
    ("app_lock.delete_digit", "Hapus angka"),
    ("app_lock.digit", "Angka {digit}"),
    ("app_lock.disable", "Matikan"),
    ("app_lock.disable_body", "Masukkan kode kunci untuk mematikan kunci aplikasi. Kodenya sendiri tetap ada untuk chat terkunci."),
    ("app_lock.disable_title", "Matikan kunci aplikasi"),
    ("app_lock.enter_password", "Masukkan kata sandi untuk membuka whatNext"),
    ("app_lock.enter_password_prompt", "Masukkan kata sandi Anda"),
    ("app_lock.enter_pin", "Masukkan PIN untuk membuka whatNext"),
    ("app_lock.enter_pin_prompt", "Masukkan PIN Anda"),
    ("app_lock.forgot", "Lupa? Keluar dari perangkat tertaut di telepon Anda untuk menghapusnya."),
    ("app_lock.group", "Kunci aplikasi"),
    ("app_lock.lock_now", "Kunci whatNext"),
    ("app_lock.lock_now_sub", "Tampilkan layar kunci sekarang"),
    ("app_lock.mismatch", "Kode tersebut tidak cocok. Pilih kode lagi."),
    ("app_lock.open_advanced", "Buka pengaturan Lanjutan"),
    ("app_lock.panel_sub", "Minta kode untuk membuka whatNext"),
    ("app_lock.password", "Kata sandi"),
    ("app_lock.pin_too_short", "Gunakan minimal 4 digit."),
    ("app_lock.privacy_pointer", "Kunci aplikasi adalah pengaturan whatNext, terpisah dari pengaturan WhatsApp Anda. Letaknya di pengaturan Lanjutan."),
    ("app_lock.privacy_pointer_deep", "Kunci aplikasi adalah pengaturan whatNext, terpisah dari pengaturan WhatsApp Anda. Letaknya di Lanjutan pada panel pengaturan."),
    ("app_lock.save_failed", "Kode tidak dapat disimpan di perangkat ini. Tidak ada yang berubah."),
    ("app_lock.title", "Kunci aplikasi"),
    ("app_lock.use_password", "Gunakan kata sandi"),
    ("app_lock.use_pin", "Gunakan PIN"),
    ("app_lock.wrong", "Kode tidak cocok. Percobaan gagal: {count}."),
    ("appearance.custom_colors_note", "Warna kustom ada di Tema Kustom pada bagian whatNext di panel pengaturan, terpisah dari tema native."),
    ("appearance.doodle", "Latar belakang doodle chat"),
    ("appearance.doodle_caption", "Pola doodle samar di belakang pesan di setiap chat."),
    ("appearance.theme", "Tema"),
    ("appearance.theme_dark", "Gelap"),
    ("appearance.theme_light", "Terang"),
    ("attach.audio", "Audio"),
    ("attach.camera", "Kamera"),
    ("attach.camera_capture_failed", "Tidak dapat memulai kamera."),
    ("attach.camera_failed", "Kamera berhenti. Tutup dialog ini dan coba lagi."),
    ("attach.camera_starting", "Membuka kamera…"),
    ("attach.camera_take_photo", "Ambil foto"),
    ("attach.camera_title", "Kamera"),
    ("attach.caption_hint", "Tambahkan keterangan…"),
    ("attach.comment_target_files", "File tidak dapat dikirim saat target komentar ditetapkan. Hapus target komentar atau file terlebih dahulu."),
    ("attach.comment_target_voice", "Pesan suara tidak dapat dikirim saat target komentar ditetapkan. Hapus target komentar terlebih dahulu."),
    ("attach.connection_closed_before_send", "koneksi tertutup sebelum file dapat terkirim"),
    ("attach.contact", "Kontak"),
    ("attach.contact_empty", "Belum ada kontak dengan nomor telepon."),
    ("attach.contact_empty_title", "Tidak ada kontak"),
    ("attach.contact_search", "Cari kontak"),
    ("attach.contact_send_count", "Kirim {count}"),
    ("attach.different_chat_files", "File tersebut dilampirkan di chat lain dan tidak terkirim."),
    ("attach.document", "Dokumen"),
    ("attach.drop_hint", "Lepaskan file untuk mengirim"),
    ("attach.event", "Buat acara"),
    ("attach.file_could_not_be_read", "tidak dapat dibaca"),
    ("attach.file_empty", "file kosong"),
    ("attach.file_not_file", "bukan file"),
    ("attach.file_too_large", "file lebih besar dari batas pengiriman {limit} MB"),
    ("attach.file_unreadable", "tidak dapat dibaca: {error}"),
    ("attach.filter_audio", "File audio"),
    ("attach.filter_media", "Foto dan video"),
    ("attach.location", "Lokasi"),
    ("attach.location_loading_map", "Memuat peta…"),
    ("attach.location_map_hint", "Ketuk peta untuk menjatuhkan pin, seret untuk memindahkannya."),
    ("attach.location_name", "Nama tempat"),
    ("attach.location_name_hint", "Rumah, kantor, kampus…"),
    ("attach.location_needs_numbers", "Lintang dan bujur harus berupa angka desimal dalam rentang yang valid."),
    ("attach.location_no_pin", "Belum ada pin"),
    ("attach.location_search", "Cari"),
    ("attach.location_search_clear", "Hapus pencarian"),
    ("attach.location_search_empty", "Tempat tidak ditemukan."),
    ("attach.location_search_failed", "Pencarian tempat gagal. Periksa koneksi lalu coba lagi."),
    ("attach.location_search_hint", "Cari tempat"),
    ("attach.location_searching", "Mencari…"),
    ("attach.location_send", "Kirim lokasi"),
    ("attach.location_tiles_failed", "Ubin peta tidak dapat dimuat. Periksa koneksi Anda; pin tetap berfungsi."),
    ("attach.location_zoom", "Zoom {zoom}"),
    ("attach.location_zoom_in", "Perbesar"),
    ("attach.location_zoom_out", "Perkecil"),
    ("attach.menu", "Lampirkan: foto, dokumen, lokasi, jajak pendapat"),
    ("attach.not_attached", "Tidak dilampirkan: {list}."),
    ("attach.open_live_first", "Buka chat live terlebih dahulu."),
    ("attach.pasted_image_save_failed", "Tidak dapat menyimpan gambar yang ditempel: {error}"),
    ("attach.photo_save_failed", "Tidak dapat menyimpan foto."),
    ("attach.photo_video", "Foto & video"),
    ("attach.poll", "Buat jajak pendapat"),
    ("attach.recording_cancel", "Buang rekaman"),
    ("attach.send_none", "Tidak ada yang terkirim. Tidak dapat mengirim: {list}."),
    ("attach.send_partial", "Terkirim {sent} dari {total} file. Tidak dapat mengirim: {list}."),
    ("attach.sending", "Mengirim…"),
    ("attach.still_sending", "Masih mengirim file sebelumnya…"),
    ("attach.view_once", "Lihat sekali: foto hanya terbuka satu kali, lalu hilang"),
    ("attach.wrong_kind", "jenis file itu tidak bisa dilampirkan di sini"),
    ("bug_center.area_app", "Aplikasi"),
    ("bug_center.area_calls", "Panggilan"),
    ("bug_center.area_export", "Ekspor"),
    ("bug_center.area_groups", "Grup"),
    ("bug_center.area_media", "Media"),
    ("bug_center.area_send", "Mengirim pesan"),
    ("bug_center.area_sync", "Sinkronisasi"),
    ("bug_center.cause_missing", "Ada yang hilang"),
    ("bug_center.cause_network", "Tidak ada koneksi"),
    ("bug_center.cause_permission", "Izin ditolak"),
    ("bug_center.cause_rate_limited", "Dibatasi WhatsApp"),
    ("bug_center.cause_send", "Gagal mengirim"),
    ("bug_center.cause_storage", "Penyimpanan penuh atau tidak tersedia"),
    ("bug_center.cause_timeout", "Habis waktu"),
    ("bug_center.cause_unknown", "Tidak diketahui"),
    ("bug_center.change_severity", "Ubah tingkat keparahan"),
    ("bug_center.clear_all", "Hapus semua"),
    ("bug_center.copy_bundle", "Salin bundle"),
    ("bug_center.copy_markdown", "Salin markdown"),
    ("bug_center.crash", "Crash aplikasi"),
    ("bug_center.details", "Detail"),
    ("bug_center.empty", "Belum ada error"),
    ("bug_center.empty_caption", "Kalau ada yang gagal, muncul di sini."),
    ("bug_center.export_bundle", "Ekspor bundle"),
    ("bug_center.export_failed", "Bundle bug tidak bisa diekspor."),
    ("bug_center.exported", "Bundle bug diekspor: {file}"),
    ("bug_center.filter_all", "Semua"),
    ("bug_center.fingerprint", "Fingerprint"),
    ("bug_center.fixed_in", "Beres di {version}"),
    ("bug_center.hide_details", "Sembunyikan detail"),
    ("bug_center.last", "terakhir"),
    ("bug_center.likely", "Kemungkinan"),
    ("bug_center.mark_fixed", "Tandai beres"),
    ("bug_center.mark_reported", "Tandai terlapor"),
    ("bug_center.mark_seen", "Tandai terlihat"),
    ("bug_center.no_matches", "Tidak ada issue yang cocok."),
    ("bug_center.nothing_to_report", "Tidak ada issue terlihat untuk dilaporkan."),
    ("bug_center.privacy_note", "Laporan dibersihkan dulu: tanpa nomor telepon, identitas chat, isi pesan, atau nama kontak."),
    ("bug_center.reopen", "Buka lagi"),
    ("bug_center.report_all", "Laporkan semua"),
    ("bug_center.report_bug", "Laporkan bug"),
    ("bug_center.search_hint", "Cari issue"),
    ("bug_center.severity_action", "Keparahan: {level}"),
    ("bug_center.severity_critical", "Kritis"),
    ("bug_center.severity_high", "Tinggi"),
    ("bug_center.severity_low", "Rendah"),
    ("bug_center.severity_medium", "Sedang"),
    ("bug_center.show_all", "Tampilkan semua issue"),
    ("bug_center.state_fixed", "Beres"),
    ("bug_center.state_new", "Baru"),
    ("bug_center.state_reported", "Terlapor"),
    ("bug_center.state_seen", "Terlihat"),
    ("bug_center.summary", "{total} issue · {new} baru · {critical} kritis"),
    ("business.accept_order", "Terima pesanan"),
    ("business.add", "Tambah"),
    ("business.add_hours", "Tambah jam buka"),
    ("business.add_website", "Tambah situs web lain"),
    ("business.address", "Alamat"),
    ("business.always_open", "Selalu buka"),
    ("business.appointment_only", "Hanya dengan janji temu"),
    ("business.appointments_only", "Hanya dengan janji temu"),
    ("business.automatic_messages_unavailable", "Pesan otomatis belum tersedia di perangkat tertaut"),
    ("business.away_caption", "Balas otomatis saat Anda tidak tersedia"),
    ("business.away_send", "Kirim pesan di luar jam kerja"),
    ("business.away_send_caption", "Balas otomatis saat Anda tidak tersedia"),
    ("business.away_title", "Pesan di luar jam kerja"),
    ("business.business_name", "Nama bisnis"),
    ("business.cart_add_failed", "Item ini tidak dapat ditambahkan ke keranjang"),
    ("business.cart_empty", "Keranjang Anda kosong"),
    ("business.cart_empty_caption", "Item yang Anda tambahkan dari katalog akan muncul di sini."),
    ("business.cart_note", "Catatan"),
    ("business.cart_note_hint", "Tambahkan catatan"),
    ("business.cart_place_order", "Buat pesanan"),
    ("business.cart_sent_as_message", "Pesanan Anda akan dikirim ke bisnis sebagai pesan."),
    ("business.cart_title", "Keranjang"),
    ("business.catalog_add_caption", "Tambahkan item untuk menampilkan produk dan layanan Anda."),
    ("business.catalog_add_item", "Tambah item baru"),
    ("business.catalog_edit_item", "Edit item"),
    ("business.catalog_edit_unavailable", "Mengedit katalog belum tersedia di perangkat tertaut"),
    ("business.catalog_empty", "Bisnis ini tidak menampilkan item katalog."),
    ("business.catalog_empty_title", "Tidak ada item katalog"),
    ("business.catalog_failed", "Katalog tidak dapat dimuat."),
    ("business.catalog_hidden", "Tersembunyi"),
    ("business.catalog_hidden_customers", "Tersembunyi dari pelanggan"),
    ("business.catalog_hide_item", "Sembunyikan item"),
    ("business.catalog_hide_item_caption", "Item tersembunyi tidak muncul di katalog Anda"),
    ("business.catalog_item_code", "Kode item"),
    ("business.catalog_item_code_optional", "Kode item (opsional)"),
    ("business.catalog_item_delete", "Hapus item"),
    ("business.catalog_item_description_optional", "Deskripsi (opsional)"),
    ("business.catalog_item_link_optional", "Tautan (opsional)"),
    ("business.catalog_item_name", "Nama item"),
    ("business.catalog_item_price", "Harga"),
    ("business.catalog_item_unavailable", "Item tidak tersedia"),
    ("business.catalog_item_unavailable_caption", "Item katalog ini tidak lagi tersedia."),
    ("business.catalog_message_business", "Kirim pesan ke bisnis"),
    ("business.catalog_no_match", "Tidak ada item katalog yang cocok dengan pencarian Anda."),
    ("business.catalog_page_failed", "Item katalog lainnya tidak dapat dimuat."),
    ("business.catalog_search", "Cari katalog"),
    ("business.catalog_title", "Katalog"),
    ("business.categories", "Kategori"),
    ("business.categories_empty", "Tidak ada lagi kategori untuk ditambahkan."),
    ("business.check_connection", "Periksa koneksi Anda dan coba lagi."),
    ("business.closed", "Tutup"),
    ("business.closed_now", "Tutup"),
    ("business.collections_failed", "Koleksi tidak dapat dimuat."),
    ("business.contact_title", "Informasi kontak"),
    ("business.contacts_many", "{count} kontak"),
    ("business.contacts_none", "Tidak ada kontak yang dipilih"),
    ("business.contacts_one", "1 kontak"),
    ("business.day_fri", "Jumat"),
    ("business.day_mon", "Senin"),
    ("business.day_sat", "Sabtu"),
    ("business.day_specific", "Jam tertentu"),
    ("business.day_sun", "Minggu"),
    ("business.day_thu", "Kamis"),
    ("business.day_tue", "Selasa"),
    ("business.day_wed", "Rabu"),
    ("business.description", "Deskripsi"),
    ("business.email", "Email"),
    ("business.greeting_caption", "Sambut pelanggan baru secara otomatis"),
    ("business.greeting_send", "Kirim pesan sambutan"),
    ("business.greeting_send_caption", "Sambut pelanggan secara otomatis saat mereka pertama kali mengirimi Anda pesan"),
    ("business.greeting_title", "Pesan sambutan"),
    ("business.hours", "Jam buka"),
    ("business.hours_closes", "Tutup"),
    ("business.hours_note_optional", "Tambahkan catatan (opsional)"),
    ("business.hours_open_days_many", "Buka {count} hari seminggu"),
    ("business.hours_open_days_one", "Buka 1 hari seminggu"),
    ("business.hours_opens", "Buka"),
    ("business.hours_times_hint", "Masukkan waktu dalam format JJ:MM, misalnya 09:00 dan 17:00."),
    ("business.item_link_invalid", "Masukkan alamat tautan, misalnya example.com."),
    ("business.item_name_required", "Masukkan nama item."),
    ("business.item_price_invalid", "Masukkan harga sebagai angka, misalnya 25000."),
    ("business.item_price_required", "Masukkan harga."),
    ("business.labels_subtitle", "Atur chat dan pelanggan"),
    ("business.links_title", "Tautan"),
    ("business.load_more", "Muat lebih banyak"),
    ("business.message_label", "Pesan"),
    ("business.message_placeholder", "Masukkan pesan Anda"),
    ("business.open_24h", "Buka 24 jam"),
    ("business.open_24h_short", "Buka 24 jam"),
    ("business.open_now", "Buka sekarang"),
    ("business.order", "Pesanan"),
    ("business.order_details", "Detail pesanan"),
    ("business.order_items", "{count} item"),
    ("business.order_no_token", "Pesan pesanan ini tidak membawa token, jadi detailnya tidak dapat dimuat."),
    ("business.order_one_item", "1 item"),
    ("business.order_place_unavailable", "Membuat pesanan belum tersedia di perangkat tertaut"),
    ("business.order_status_accepted", "Diterima"),
    ("business.order_status_declined", "Ditolak"),
    ("business.order_status_inquiry", "Pertanyaan"),
    ("business.order_subtotal", "Subtotal"),
    ("business.order_total", "Total"),
    ("business.order_unavailable", "Pesanan tidak tersedia"),
    ("business.order_unavailable_caption", "Pesanan ini tidak lagi tersedia."),
    ("business.order_update_unavailable", "Memperbarui pesanan belum tersedia di perangkat tertaut"),
    ("business.orders_caption", "Lacak pesanan dari katalog Anda"),
    ("business.orders_empty", "Belum ada pesanan"),
    ("business.orders_empty_caption", "Pesanan dari katalog Anda akan muncul di sini."),
    ("business.orders_no_match", "Tidak ada pesanan yang cocok dengan pencarian Anda."),
    ("business.orders_search", "Cari pesanan"),
    ("business.orders_title", "Pesanan"),
    ("business.out_of_stock", "Stok habis"),
    ("business.own_email_invalid", "Masukkan satu alamat email, misalnya toko@contoh.com."),
    ("business.own_failed", "Profil bisnis Anda tidak dapat dimuat."),
    ("business.own_hours_invalid", "Jam buka memerlukan waktu dalam format HH:MM, misalnya 09:00 dan 17:00."),
    ("business.own_name_empty", "Nama bisnis tidak boleh kosong."),
    ("business.own_not_business", "Akun ini tidak memiliki profil bisnis."),
    ("business.own_saving", "Menyimpan profil bisnis Anda…"),
    ("business.own_title", "Informasi bisnis"),
    ("business.own_website_invalid", "Masukkan alamat situs web, misalnya contoh.com."),
    ("business.payments_add", "Tambah metode pembayaran"),
    ("business.payments_add_caption", "Tambahkan metode pembayaran untuk mengirim dan menerima pembayaran."),
    ("business.payments_caption", "Metode pembayaran dan riwayat"),
    ("business.payments_checking", "Memeriksa ketersediaan"),
    ("business.payments_history", "Riwayat"),
    ("business.payments_history_empty", "Tidak ada riwayat pembayaran"),
    ("business.payments_history_empty_caption", "Pembayaran yang Anda kirim dan terima akan muncul di sini."),
    ("business.payments_methods", "Metode pembayaran"),
    ("business.product_sold_by", "Dijual oleh {name}"),
    ("business.profile_caption", "Alamat, jam buka, email, situs web"),
    ("business.profile_copied", "Profil bisnis disalin."),
    ("business.profile_failed", "Informasi bisnis tidak dapat dimuat."),
    ("business.profile_none", "Tidak ada profil bisnis"),
    ("business.profile_not_loaded", "Profil bisnis belum dimuat."),
    ("business.profile_page", "Profil bisnis"),
    ("business.quantity_add_one", "Tambah satu"),
    ("business.quantity_remove_one", "Kurangi satu"),
    ("business.quick_replies_caption", "Gunakan lagi pesan yang sering dikirim"),
    ("business.quick_replies_title", "Balasan cepat"),
    ("business.quick_reply_add", "Tambah balasan cepat"),
    ("business.quick_reply_delete", "Hapus balasan cepat"),
    ("business.quick_reply_edit", "Edit balasan cepat"),
    ("business.quick_reply_empty", "Belum ada balasan cepat"),
    ("business.quick_reply_empty_caption", "Buat pintasan untuk pesan yang sering Anda kirim. Ketik / di chat untuk menggunakannya."),
    ("business.quick_reply_hint", "Ketik / diikuti pintasan di chat untuk menyisipkan pesan ini."),
    ("business.quick_reply_keywords", "Kata kunci"),
    ("business.quick_reply_keywords_optional", "Kata kunci (opsional)"),
    ("business.quick_reply_message_required", "Masukkan pesan."),
    ("business.quick_reply_shortcut", "Pintasan"),
    ("business.quick_reply_shortcut_invalid", "Pintasan tidak boleh berisi spasi atau garis miring."),
    ("business.quick_reply_shortcut_required", "Masukkan pintasan."),
    ("business.recipients", "Penerima"),
    ("business.recipients_everyone_except", "Semua orang kecuali…"),
    ("business.recipients_not_in_address_book", "Semua orang yang tidak ada di buku alamat"),
    ("business.recipients_only_send_to", "Hanya kirim ke…"),
    ("business.remove_item", "Hapus item"),
    ("business.retry", "Coba lagi"),
    ("business.schedule", "Jadwal"),
    ("business.schedule_always", "Selalu kirim"),
    ("business.schedule_custom", "Jadwal khusus"),
    ("business.schedule_outside_hours", "Di luar jam kerja"),
    ("business.schedule_uses_hours", "Menggunakan jam buka profil bisnis Anda"),
    ("business.selected_hours", "Buka pada jam tertentu"),
    ("business.share_profile", "Bagikan"),
    ("business.this_is_business", "Ini adalah akun bisnis."),
    ("business.tools", "Alat bisnis"),
    ("business.tools_catalog_caption", "Tampilkan produk dan layanan"),
    ("business.view_catalog", "Lihat katalog"),
    ("business.websites", "Situs web"),
    ("call.accept", "Terima"),
    ("call.add_people", "Tambah orang"),
    ("call.already_in_progress", "Panggilan sedang berlangsung."),
    ("call.decline", "Tolak"),
    ("call.end", "Akhiri panggilan"),
    ("call.unknown", "Tidak dikenal"),
    ("calls.all", "Semua"),
    ("calls.call_back", "Telepon balik"),
    ("calls.empty", "Belum ada panggilan"),
    ("calls.empty_hint", "Panggilan yang Anda lakukan atau terima akan ditampilkan di sini."),
    ("calls.favorites", "Favorit"),
    ("calls.missed", "Tak terjawab"),
    ("calls.new_call", "Panggilan baru"),
    ("calls.recent", "Terbaru"),
    ("calls.search_hint", "Cari nama, nomor, atau @namapengguna"),
    ("calls.see_all", "Lihat semua"),
    ("calls.video", "Panggilan video"),
    ("calls.voice", "Panggilan suara"),
    ("channels.bar_follow_action", "Ikuti saluran"),
    ("channels.create", "Saluran baru"),
    ("channels.empty_caption", "Saluran yang Anda ikuti atau buat akan muncul di sini."),
    ("channels.empty_title", "Belum ada saluran"),
    ("channels.followers", "{count} pengikut"),
    ("channels.followers_one", "1 pengikut"),
    ("channels.info", "Info saluran"),
    ("channels.photo_read_error", "File tersebut tidak dapat dibaca: {error}"),
    ("channels.photo_unusable", "Gambar tersebut tidak dapat digunakan: {error}"),
    ("channels.post_unavailable", "Postingan itu sudah tidak tersedia."),
    ("channels.reaction_loading", "Memuat pembaruan saluran ini. Coba beri reaksi lagi sebentar lagi."),
    ("channels.search_hint", "Cari"),
    ("channels.still_loading", "Saluran itu masih dimuat. Coba lagi sebentar lagi."),
    ("channels.unfollow", "Berhenti mengikuti"),
    ("chat.clear_confirm", "Bersihkan chat"),
    ("chat.clear_menu", "Bersihkan chat"),
    ("chat.clear_title", "Bersihkan pesan di chat ini?"),
    ("chat.delete_menu", "Hapus chat"),
    ("chat.delete_title", "Hapus chat dengan {name}?"),
    ("chat.keep_starred", "Pertahankan pesan berbintang"),
    ("chat.report_body", "WhatsApp akan menerima 5 pesan terakhir dari {name} bersama laporan ini."),
    ("chat.report_confirm", "Laporkan"),
    ("chat.report_title", "Laporkan pesan ini ke WhatsApp?"),
    ("chat.this_contact", "kontak ini"),
    ("chat.you_suffix", "(Anda)"),
    ("chats.account_banned", "Akun ini diblokir sementara."),
    ("chats.add_contact", "Tambah kontak"),
    ("chats.archive_chat", "Arsipkan chat"),
    ("chats.archive_selected", "Arsipkan yang dipilih"),
    ("chats.archived_empty", "Tidak ada chat yang diarsipkan"),
    ("chats.archived_explainer", "Chat ini tetap diarsipkan ketika pesan baru diterima. Untuk mengubah pengalaman ini, buka Pengaturan > Chat di telepon Anda."),
    ("chats.checking_username", "Memeriksa nama pengguna..."),
    ("chats.connection_stopped", "Koneksi berhenti."),
    ("chats.country", "Negara"),
    ("chats.delete_selected", "Hapus yang dipilih"),
    ("chats.delete_selected_confirm", "Hapus chat yang dipilih?"),
    ("chats.draft", "Draf:"),
    ("chats.filter_all", "Semua"),
    ("chats.filter_archived", "Diarsipkan"),
    ("chats.filter_channels", "Saluran"),
    ("chats.filter_favorites", "Favorit"),
    ("chats.filter_groups", "Grup"),
    ("chats.filter_personal", "Pribadi"),
    ("chats.filter_unread", "Belum dibaca"),
    ("chats.first_name", "Nama depan"),
    ("chats.last_name", "Nama belakang"),
    ("chats.mark_read", "Tandai sudah dibaca"),
    ("chats.mark_read_selected", "Tandai yang dipilih sebagai dibaca"),
    ("chats.message_username", "Kirim pesan ke {username}"),
    ("chats.message_yourself", "Kirim pesan ke diri sendiri"),
    ("chats.mute_chat", "Senyapkan"),
    ("chats.mute_selected", "Bisukan yang dipilih"),
    ("chats.new_chat", "Obrolan baru"),
    ("chats.new_chat_title", "Obrolan baru"),
    ("chats.new_contact_row", "Kontak baru"),
    ("chats.new_contact_title", "Kontak baru"),
    ("chats.new_group", "Grup baru"),
    ("chats.no_chats_in_filter", "Tidak ada obrolan di {filter}"),
    ("chats.no_contacts", "Tidak ada kontak ditemukan"),
    ("chats.no_match", "Tidak ada chat yang cocok dengan filter ini."),
    ("chats.no_match_caption", "Coba pencarian atau filter lain."),
    ("chats.none_yet", "Belum ada chat. Mulai yang baru."),
    ("chats.not_on_whatsapp", "{phone} tidak menggunakan WhatsApp."),
    ("chats.phone", "Telepon"),
    ("chats.phone_number", "Nomor telepon"),
    ("chats.row_mentioned", "disebut"),
    ("chats.row_muted", "dibisukan"),
    ("chats.row_pinned", "disematkan"),
    ("chats.save_name_required", "Masukkan nama depan untuk menyimpan kontak."),
    ("chats.saving_contact", "Menyimpan kontak..."),
    ("chats.search_hint", "Cari atau mulai obrolan baru"),
    ("chats.search_name_number_username", "Cari nama, nomor, atau @namapengguna"),
    ("chats.select_chats", "Pilih chat"),
    ("chats.select_country", "Pilih negara"),
    ("chats.sync_contact_to_phone", "Sinkronkan kontak ke telepon"),
    ("chats.theme", "Tema"),
    ("chats.typing", "sedang mengetik..."),
    ("chats.typing_named", "{name} sedang mengetik..."),
    ("chats.unarchive_chat", "Buka arsip chat"),
    ("chats.unarchive_selected", "Buka arsip yang dipilih"),
    ("chats.unmute_chat", "Bunyikan"),
    ("chats.username_key_required", "{username} meminta kunci nama pengguna sebelum dapat ditemukan."),
    ("chats.username_not_found", "Tidak ada akun WhatsApp yang menggunakan {username}."),
    ("chats.view_all_chats", "Lihat semua obrolan"),
    ("chats_page.animated_autoplay", "Putar otomatis gambar animasi"),
    ("chats_page.animated_autoplay_caption", "Buat emoji dan GIF bergerak secara otomatis"),
    ("chats_page.archive_all", "Arsipkan semua chat"),
    ("chats_page.backup", "Cadangan chat"),
    ("chats_page.backup_daily", "Harian"),
    ("chats_page.backup_encrypted", "Cadangan terenkripsi end-to-end"),
    ("chats_page.backup_encrypted_caption", "Lindungi cadangan Anda dengan kata sandi atau kunci 64 digit"),
    ("chats_page.backup_history", "Cadangan dan riwayat"),
    ("chats_page.backup_monthly", "Bulanan"),
    ("chats_page.backup_note", "Cadangkan chat Anda agar dapat dipulihkan di perangkat baru. Media dalam cadangan dihitung ke penyimpanan Anda."),
    ("chats_page.backup_now", "Cadangkan sekarang"),
    ("chats_page.backup_to", "Cadangkan ke"),
    ("chats_page.backup_unavailable", "whatNext belum dapat membuat atau memulihkan cadangan chat. Chat Anda tetap berada di arsip terenkripsi di perangkat ini."),
    ("chats_page.backup_videos", "Sertakan video"),
    ("chats_page.backup_videos_caption", "Video membuat cadangan lebih besar dan lambat"),
    ("chats_page.backup_weekly", "Mingguan"),
    ("chats_page.chat_settings", "Pengaturan chat"),
    ("chats_page.clear_all", "Kosongkan semua chat"),
    ("chats_page.delete_all", "Hapus semua chat"),
    ("chats_page.display", "Tampilan"),
    ("chats_page.enter_sends", "Enter untuk mengirim"),
    ("chats_page.enter_sends_caption", "Tombol Enter akan mengirim pesan Anda"),
    ("chats_page.export_chat", "Ekspor chat"),
    ("chats_page.export_chat_caption", "Kirim salinan riwayat chat"),
    ("chats_page.export_unavailable", "Mengekspor chat belum tersedia di whatNext. Arsipkan, kosongkan, dan hapus di bawah berlaku untuk semua chat sekaligus."),
    ("chats_page.font_large", "Besar"),
    ("chats_page.font_medium", "Sedang"),
    ("chats_page.font_size", "Ukuran font"),
    ("chats_page.font_small", "Kecil"),
    ("chats_page.history", "Riwayat chat"),
    ("chats_page.history_caption", "Arsipkan, ekspor, atau hapus chat"),
    ("chats_page.keep_archived", "Tetap arsipkan chat"),
    ("chats_page.keep_archived_caption", "Chat terarsip tetap terarsip saat pesan baru tiba"),
    ("chats_page.last_backup", "Cadangan terakhir: {line}"),
    ("chats_page.no_backup", "Belum ada cadangan"),
    ("chats_page.preview_answer", "Persis seperti native."),
    ("chats_page.preview_question", "Bagaimana tampilannya?"),
    ("chats_page.replace_emoticons", "Ganti teks dengan emoji"),
    ("chats_page.replace_emoticons_caption", "Emoji akan menggantikan teks tertentu saat Anda mengetik"),
    ("chats_page.spell_check", "Pemeriksa ejaan"),
    ("chats_page.spell_check_caption", "Periksa ejaan saat Anda mengetik"),
    ("chats_page.spell_personal", "Kamus pribadi"),
    (
        "chats_page.spell_personal_caption",
        "Kata yang Anda gunakan yang tidak dikenal kamus, dipisahkan dengan koma",
    ),
    ("chats_page.spell_personal_hint", "Pisahkan kata dengan koma"),
    ("chats_page.theme_system_default", "Default sistem"),
    ("chats_page.title", "Chat"),
    ("chats_page.wallpaper", "Wallpaper chat"),
    ("chats_page.wallpaper_accent_tint", "Nuansa aksen"),
    ("chats_page.wallpaper_chat_tint", "Nuansa chat"),
    ("chats_page.wallpaper_choose_photo", "Pilih foto"),
    ("chats_page.wallpaper_default", "Default"),
    ("chats_page.wallpaper_photo_caption", "Tetapkan foto sebagai wallpaper chat"),
    ("chats_page.wallpaper_photo_set", "Foto ditetapkan sebagai wallpaper chat"),
    ("chats_page.wallpaper_solid", "Polos"),
    ("chats_page.wallpaper_solid_raised", "Polos timbul"),
    ("common.add", "Tambah"),
    ("common.back", "Kembali"),
    ("common.cancel", "Batal"),
    ("common.close", "Tutup"),
    ("common.copy", "Salin"),
    ("common.delete", "Hapus"),
    ("common.done", "Selesai"),
    ("common.edit", "Edit"),
    ("common.mute", "Bisukan"),
    ("common.ok", "OKE"),
    ("common.open", "Buka"),
    ("common.remove", "Hapus"),
    ("common.remove_named", "Hapus {name}"),
    ("common.save", "Simpan"),
    ("common.saving", "Menyimpan…"),
    ("common.send", "Kirim"),
    ("common.unblock", "Buka blokir"),
    ("common.unmute", "Bunyikan"),
    ("common.you", "Anda"),
    ("communities.empty_body", "Komunitas menyatukan peserta dalam grup berdasarkan topik dan memudahkan penerimaan pengumuman admin. Komunitas yang Anda ikuti akan muncul di sini."),
    ("communities.empty_title", "Tetap terhubung dengan komunitas"),
    ("communities.title", "Komunitas"),
    ("community.announcements", "Pengumuman"),
    ("community.create", "Buat komunitas"),
    ("community.create_subgroup", "Buat subgrup"),
    ("community.members_count", "{count} anggota"),
    ("community.new", "Komunitas baru"),
    ("composer.attach_label", "Lampirkan"),
    ("composer.characters_many", "{count} karakter"),
    ("composer.characters_one", "1 karakter"),
    ("composer.commenting_on", "Mengomentari {name}"),
    ("composer.edit_photo", "Edit foto"),
    ("composer.field_label", "Kolom pesan"),
    ("composer.format_bold", "Tebal"),
    ("composer.format_italic", "Miring"),
    ("composer.format_monospace", "Monospace"),
    ("composer.format_strikethrough", "Coret"),
    ("composer.formatting", "Pemformatan"),
    ("composer.hint", "Tekan Enter untuk mengirim, Shift Enter untuk baris baru"),
    ("composer.label_composing", "sedang menyusun teks"),
    ("composer.label_empty", "kosong"),
    ("composer.label_rtl", "kanan ke kiri"),
    ("composer.label_selected", "{count} dipilih"),
    ("composer.mention_suggestions", "Saran sebutan"),
    ("composer.quick_reply_suggestions", "Saran balasan cepat"),
    ("composer.record_label", "Rekam pesan suara"),
    ("composer.send", "Kirim"),
    ("composer.send_label", "Kirim pesan"),
    ("composer.voice_message", "Rekam pesan suara"),
    ("connect.code_expired", "Kode penautan itu kedaluwarsa. Minta yang baru."),
    ("connect.demo_body", "Penautan tidak nyata dalam demo, dan tidak ada kode untuk dipindai. Jalankan whatNext dalam mode live untuk menautkan akun."),
    ("connect.demo_title", "Mode demo"),
    ("connect.disclaimer", "Klien tidak resmi. Menggunakannya mungkin melanggar ketentuan layanan WhatsApp."),
    ("connect.enter_code_on_phone", "Masukkan kode ini di telepon Anda"),
    ("connect.enter_number_first", "Masukkan nomor telepon Anda terlebih dahulu."),
    ("connect.enter_phone_number", "Masukkan nomor telepon Anda"),
    ("connect.footer_encrypted", "Pesan pribadi Anda terenkripsi secara end-to-end"),
    ("connect.get_pairing_code", "Berikutnya"),
    ("connect.get_started", "Mulai"),
    ("connect.link_with_number", "Masuk dengan nomor telepon"),
    ("connect.link_with_qr", "Masuk dengan kode QR"),
    ("connect.linked_devices", "Perangkat tertaut"),
    ("connect.need_help", "Butuh bantuan?"),
    ("connect.no_account", "Belum punya akun WhatsApp?"),
    ("connect.passkey_confirm_body", "Periksa kode ini cocok dengan kode yang ditampilkan untuk penautan ini, lalu konfirmasikan."),
    ("connect.passkey_confirm_button", "Konfirmasi"),
    ("connect.passkey_phone_authenticating", "Menunggu persetujuan di telepon Anda…"),
    ("connect.passkey_phone_connected", "Telepon terhubung. Setujui pemeriksaan di telepon Anda."),
    ("connect.passkey_phone_connecting", "Telepon Anda sedang terhubung…"),
    ("connect.passkey_phone_scan", "Pindai kode ini dengan telepon Anda untuk menggunakannya dalam pemeriksaan passkey."),
    ("connect.passkey_pin_attempts", "{count} percobaan tersisa"),
    ("connect.passkey_pin_body", "Kunci keamanan Anda meminta PIN-nya untuk menyelesaikan pemeriksaan. PIN hanya dikirim ke kunci tersebut; PIN tidak pernah disimpan."),
    ("connect.passkey_pin_cancel", "Batal"),
    ("connect.passkey_pin_continue", "Lanjutkan"),
    ("connect.passkey_pin_set_body", "Kunci keamanan Anda belum memiliki PIN. Pilih PIN untuk menyelesaikan pemeriksaan. PIN diatur pada kunci itu sendiri dan tidak pernah disimpan di sini."),
    ("connect.passkey_pin_set_title", "Atur PIN untuk kunci keamanan Anda"),
    ("connect.passkey_pin_title", "Masukkan PIN kunci keamanan Anda"),
    ("connect.passkey_searching", "Mencari kunci keamanan Anda…"),
    ("connect.passkey_title", "Verifikasi passkey"),
    ("connect.passkey_touch_key", "Sentuh kunci keamanan Anda untuk menyelesaikan pemeriksaan."),
    ("connect.passkey_use_key", "Gunakan kunci keamanan"),
    ("connect.passkey_use_phone", "Gunakan telepon saya"),
    ("connect.passkey_uv_retry", "Percobaan itu tidak diterima. Coba lagi."),
    ("connect.passkey_verifying", "Passkey diterima. Menyelesaikan penautan…"),
    ("connect.passkey_waiting_body", "WhatsApp memerlukan pemeriksaan passkey untuk akun ini sebelum komputer ini dapat ditautkan. Pilih cara menampilkan passkey yang tersimpan untuk WhatsApp."),
    ("connect.phone_subtitle", "Pilih negara Anda, lalu masukkan nomor telepon Anda."),
    ("connect.search_country", "Cari negara"),
    ("connect.start_fresh", "Mulai dari awal"),
    ("connect.start_fresh_body", "Chat tersimpan Anda tidak dapat dibuka. Memulai dari awal akan menyisihkannya ke folder cadangan dan memulai ulang. Anda perlu menautkan telepon Anda lagi."),
    ("connect.start_fresh_title", "Mulai dari awal?"),
    ("connect.status_banned", "Akun ini diblokir sementara (alasan {code})."),
    ("connect.status_code_ready", "Kode siap, masukkan di telepon Anda."),
    ("connect.status_connecting", "Menghubungkan\u{2026}"),
    ("connect.status_crashed", "Koneksi berhenti: {summary}"),
    ("connect.status_linked", "Tertaut, komputer ini terhubung."),
    ("connect.status_logged_out", "Sudah keluar, tautkan lagi untuk melanjutkan."),
    ("connect.status_logging_out", "Logout…"),
    ("connect.status_passkey_confirm", "Konfirmasikan kode passkey untuk menyelesaikan penautan."),
    ("connect.status_passkey_required", "Verifikasi passkey diperlukan."),
    ("connect.status_waiting_scan", "Menunggu pemindaian, arahkan telepon Anda ke kode tersebut."),
    ("connect.step_linked_devices", "Ketuk Menu atau Pengaturan dan pilih Perangkat tertaut"),
    ("connect.step_open_phone", "Buka WhatsApp di telepon Anda"),
    ("connect.step_point_phone", "Arahkan telepon Anda ke layar ini untuk menangkap kode"),
    ("connect.terms_privacy", "Ketentuan & Kebijakan Privasi"),
    ("connect.test_mode_line", "Mode tes, {status}"),
    ("connect.title", "Pindai untuk masuk"),
    ("connect.try_again", "Coba lagi"),
    ("connect.try_demo", "Coba demo"),
    ("connect.waiting_code", "Menyiapkan kode penautan Anda…"),
    ("connect.waiting_qr", "Menyiapkan kode QR Anda…"),
    ("contact.add", "Tambah ke kontak"),
    ("contact.message", "Kirim pesan"),
    ("conversation.add_to_favorites", "Tambah ke favorit"),
    ("conversation.blocked_note", "Anda memblokir kontak ini"),
    ("conversation.contact_info", "Info kontak"),
    ("conversation.copied", "Disalin."),
    ("conversation.copy_selected", "Salin"),
    ("conversation.delete_selected", "Hapus"),
    ("conversation.delete_selected_confirm", "Hapus untuk saya?"),
    ("conversation.disappearing_off_notice", "Pesan sementara dimatikan."),
    ("conversation.disappearing_set", "Pesan sementara diatur ke {duration}. Pesan baru akan hilang setelah waktu tersebut."),
    ("conversation.editing_message", "Mengedit pesan"),
    ("conversation.encryption_notice", "Pesan dan panggilan terenkripsi secara end-to-end. Hanya orang dalam chat ini yang dapat membaca, mendengarkan, atau membagikannya. Pelajari selengkapnya."),
    ("conversation.history_boundary", "Gunakan WhatsApp di telepon Anda untuk melihat pesan yang lebih lama sebelum {date}."),
    ("conversation.kept", "Disimpan"),
    ("conversation.list_open", "Lihat daftar"),
    ("conversation.mark_unread", "Tandai sebagai belum dibaca"),
    ("conversation.more_options", "Opsi lainnya"),
    ("conversation.mute_1_week", "Bisukan selama 1 minggu"),
    ("conversation.mute_8_hours", "Bisukan selama 8 jam"),
    ("conversation.mute_always", "Bisukan selalu"),
    ("conversation.mute_notifications", "Bisukan notifikasi"),
    ("conversation.pin", "Sematkan chat"),
    ("conversation.pinned", "Disematkan"),
    ("conversation.remove_from_favorites", "Hapus dari favorit"),
    ("conversation.safety_block", "Blokir"),
    ("conversation.safety_keep", "Tetap gabung"),
    ("conversation.scroll_to_bottom", "Gulir ke bawah"),
    ("conversation.scroll_to_latest", "Gulir ke pesan terbaru"),
    ("conversation.select_messages", "Pilih pesan"),
    ("conversation.selected_count", "{count} dipilih"),
    ("conversation.star_selected", "Bintangi"),
    ("conversation.type_message", "Ketik pesan"),
    ("conversation.typing", "sedang mengetik…"),
    ("conversation.unknown_business_safety", "Bisnis ini tidak mengetahui apakah pesannya sudah dibaca sampai Anda membalas atau menambahkannya sebagai kontak."),
    ("conversation.unmute_notifications", "Bunyikan notifikasi"),
    ("conversation.unpin", "Lepas sematan chat"),
    ("conversation.unread_messages", "{count} pesan belum dibaca"),
    ("conversation.unread_one", "1 pesan belum dibaca"),
    ("conversation.unsupported", "Pesan ini tidak didukung"),
    ("conversation.video_call", "Panggilan video"),
    ("conversation.view_profile", "Lihat profil"),
    ("conversation.voice_call", "Panggilan suara"),
    ("custom_theme.accent", "Aksen"),
    ("custom_theme.accent_blue", "Biru"),
    ("custom_theme.accent_green", "Hijau"),
    ("custom_theme.accent_orange", "Oranye"),
    ("custom_theme.accent_pink", "Merah muda"),
    ("custom_theme.accent_purple", "Ungu"),
    ("custom_theme.advanced", "Lanjutan"),
    ("custom_theme.bubble_in", "Gelembung masuk"),
    ("custom_theme.bubble_out", "Gelembung keluar"),
    ("custom_theme.chat_bubble", "Gelembung chat"),
    ("custom_theme.contrast_warning", "Kontras rendah: {pair} {ratio}:1, di bawah batas baca 4.5:1"),
    ("custom_theme.customize", "Kustomisasikan"),
    ("custom_theme.doodle", "Sketsa WhatsApp"),
    ("custom_theme.enable", "Pakai tema kustom"),
    ("custom_theme.enable_sub", "Mati berarti warna dan sudut native WhatsApp persis"),
    ("custom_theme.gradient", "Aksen gradien"),
    ("custom_theme.gradient_caption", "Padukan dua warna di permukaan aksen"),
    ("custom_theme.gradient_from", "Dari"),
    ("custom_theme.gradient_to", "Ke"),
    ("custom_theme.group", "Tema Kustom"),
    ("custom_theme.hex_error", "Pakai warna hex seperti #21C063"),
    ("custom_theme.hex_hint", "Ketik warna hex, misalnya #7C3AED."),
    ("custom_theme.hex_invalid", "Itu bukan warna hex. Gunakan enam digit, misalnya #7C3AED."),
    ("custom_theme.pair_badge", "teks lencana"),
    ("custom_theme.pair_on_accent", "teks di aksen"),
    ("custom_theme.pair_secondary_on_surface", "teks sekunder di permukaan"),
    ("custom_theme.pair_text_on_bubble_in", "teks di gelembung masuk"),
    ("custom_theme.pair_text_on_bubble_out", "teks di gelembung keluar"),
    ("custom_theme.pair_text_on_chip", "teks di chip terpilih"),
    ("custom_theme.pair_text_on_gradient_from", "teks di awal gradien"),
    ("custom_theme.pair_text_on_gradient_to", "teks di akhir gradien"),
    ("custom_theme.pair_text_on_surface", "teks di permukaan"),
    ("custom_theme.panel_sub", "Aksen, gradien, radius"),
    ("custom_theme.preview", "Pratinjau"),
    ("custom_theme.radius", "Radius sudut"),
    ("custom_theme.radius_decrease", "Kurangi skala radius sudut"),
    ("custom_theme.radius_increase", "Tambah skala radius sudut"),
    ("custom_theme.radius_native", "Native"),
    ("custom_theme.radius_round", "Bulat"),
    ("custom_theme.radius_scale", "Skala"),
    ("custom_theme.radius_sharp", "Tajam"),
    ("custom_theme.radius_soft", "Lembut"),
    ("custom_theme.reset", "Reset ke native"),
    ("custom_theme.reset_caption", "Warna dan sudut native WhatsApp persis"),
    ("custom_theme.see_all", "Lihat semua"),
    ("custom_theme.see_less", "Lihat lebih sedikit"),
    ("custom_theme.surface", "Permukaan"),
    ("custom_theme.text_primary", "Teks"),
    ("custom_theme.theme", "Tema"),
    ("custom_theme.theme_sub", "Warna dan wallpaper chat akan berubah."),
    ("custom_theme.title", "Tema Kustom"),
    ("custom_theme.wallpaper", "Wallpaper"),
    ("e2ee.communities_prefix", "Pesan pribadi Anda di komunitas "),
    ("editor.add_text", "Tambah"),
    ("editor.apply", "Terapkan"),
    ("editor.aspect_free", "Bebas"),
    ("editor.aspect_original", "Asli"),
    ("editor.color_black", "Hitam"),
    ("editor.color_blue", "Biru"),
    ("editor.color_green", "Hijau"),
    ("editor.color_orange", "Oranye"),
    ("editor.color_purple", "Ungu"),
    ("editor.color_red", "Merah"),
    ("editor.color_white", "Putih"),
    ("editor.color_yellow", "Kuning"),
    ("editor.delete_element", "Hapus"),
    ("editor.hd", "HD"),
    ("editor.hd_hint", "Kirim dalam kualitas HD. Mati berarti kualitas standar, dibatasi 1600 px."),
    ("editor.no_longer_staged", "Foto itu sudah tidak terlampir, jadi editannya dibuang."),
    ("editor.no_stickers", "Belum ada stiker. Tambahkan dari pemilih stiker."),
    ("editor.open_failed", "Foto itu tidak bisa dibuka untuk diedit."),
    ("editor.redo", "Ulangi"),
    ("editor.rotate", "Putar"),
    ("editor.text_hint", "Ketik teks untuk ditaruh di foto"),
    ("editor.title", "Edit foto"),
    ("editor.tool_crop", "Potong"),
    ("editor.tool_pen", "Pena"),
    ("editor.tool_sticker", "Stiker"),
    ("editor.tool_text", "Teks"),
    ("editor.undo", "Urungkan"),
    ("editor.write_failed", "Foto hasil editan tidak bisa disimpan."),
    ("emoji.activity", "Aktivitas"),
    ("emoji.animals", "Hewan & Alam"),
    ("emoji.flags", "Bendera"),
    ("emoji.food", "Makanan & Minuman"),
    ("emoji.name_check_mark", "tombol tanda centang"),
    ("emoji.name_clapping_hands", "tangan bertepuk"),
    ("emoji.name_crescent_moon", "bulan sabit"),
    ("emoji.name_cross_mark", "tanda silang"),
    ("emoji.name_crying_face", "wajah menangis"),
    ("emoji.name_enraged_face", "wajah marah besar"),
    ("emoji.name_eyes", "mata"),
    ("emoji.name_face_blowing_kiss", "wajah meniup ciuman"),
    ("emoji.name_face_tears_joy", "wajah menangis bahagia"),
    ("emoji.name_fire", "api"),
    ("emoji.name_folded_hands", "tangan terlipat"),
    ("emoji.name_grinning_face", "wajah menyeringai"),
    ("emoji.name_hundred_points", "seratus poin"),
    ("emoji.name_loudly_crying_face", "wajah menangis keras"),
    ("emoji.name_party_popper", "party popper"),
    ("emoji.name_red_heart", "hati merah"),
    ("emoji.name_rolling_laughing", "tertawa terbahak-bahak"),
    ("emoji.name_smiling_eyes", "wajah tersenyum dengan mata tersenyum"),
    ("emoji.name_smiling_heart_eyes", "wajah tersenyum dengan mata hati"),
    ("emoji.name_smiling_sunglasses", "wajah tersenyum berkacamata hitam"),
    ("emoji.name_star", "bintang"),
    ("emoji.name_thinking_face", "wajah berpikir"),
    ("emoji.name_thumbs_down", "jempol ke bawah"),
    ("emoji.name_thumbs_up", "jempol ke atas"),
    ("emoji.objects", "Benda"),
    ("emoji.recent", "Terbaru"),
    ("emoji.search_hint", "Cari emoji"),
    ("emoji.skin_tone", "Warna kulit"),
    ("emoji.skin_tone_dark", "Warna kulit gelap"),
    ("emoji.skin_tone_default", "Warna kulit bawaan"),
    ("emoji.skin_tone_light", "Warna kulit terang"),
    ("emoji.skin_tone_medium", "Warna kulit sedang"),
    ("emoji.skin_tone_medium_dark", "Warna kulit sedang gelap"),
    ("emoji.skin_tone_medium_light", "Warna kulit sedang terang"),
    ("emoji.smileys_people", "Smiley & Orang"),
    ("emoji.symbols", "Simbol"),
    ("emoji.tab", "Emoji"),
    ("emoji.travel", "Perjalanan & Tempat"),
    ("empty.channels_sub", "Saluran yang Anda ikuti dan saluran milik Anda akan muncul di sini."),
    ("empty.channels_title", "Saluran Anda"),
    ("empty.chats_document", "Kirim dokumen"),
    ("empty.chats_invite", "Undang teman"),
    ("empty.communities_sub", "Kumpulkan anggota dalam grup berbasis topik dan kirim pengumuman admin dengan mudah."),
    ("empty.communities_title", "Buat komunitas"),
    ("empty.invite_copied", "Tautan undangan Anda disalin: {link}"),
    ("empty.invite_unavailable", "Tautan undangan Anda belum siap. Coba lagi setelah profil Anda dimuat."),
    ("empty.status_sub", "Bagikan foto, video, dan teks yang hilang setelah 24 jam."),
    ("empty.status_title", "Bagikan status"),
    ("error.action_refused", "WhatsApp menolak tindakan tersebut untuk akun ini."),
    ("error.chat_address_refused", "Alamat chat tersebut tidak diterima. Pesan tidak terkirim."),
    ("error.connection_dropped", "Koneksi terputus. Periksa internet Anda dan coba lagi."),
    ("error.connection_problem", "Koneksi bermasalah. Periksa internet Anda dan coba lagi."),
    ("error.copied", "Detail kesalahan disalin ke clipboard."),
    ("error.copy_details", "Salin detail kesalahan"),
    ("error.group_admin_needed", "Tindakan tersebut memerlukan admin grup."),
    ("error.group_not_found", "Grup tersebut tidak dapat ditemukan. Grup mungkin telah dihapus atau tautannya dicabut."),
    ("error.no_call_in_progress", "Tidak ada panggilan yang sedang berlangsung."),
    ("error.no_call_waiting", "Tidak ada panggilan yang menunggu untuk dijawab."),
    ("error.poll_unavailable", "Jajak pendapat ini tidak dapat dipilih dari whatNext saat ini."),
    ("error.rate_limited", "WhatsApp membatasi akun ini. Tunggu sebentar dan coba lagi."),
    ("error.report", "Laporkan"),
    ("event.add_guest", "Tambah tamu"),
    ("event.cancel", "Batalkan acara"),
    ("event.cancel_confirm", "Batalkan"),
    ("event.cancel_title", "Batalkan acara?"),
    ("event.canceled", "Acara dibatalkan"),
    ("event.count_going", "{count} hadir"),
    ("event.count_maybe", "{count} mungkin"),
    ("event.count_not_going", "{count} tidak hadir"),
    ("event.create", "Buat acara"),
    ("event.create_title", "Buat acara"),
    ("event.description", "Deskripsi"),
    ("event.edit", "Edit acara"),
    ("event.edit_title", "Edit acara"),
    ("event.end_hint", "Selesai HH:MM (opsional)"),
    ("event.error_end", "Waktu selesai harus setelah waktu mulai."),
    ("event.error_name", "Acara harus memiliki nama."),
    ("event.error_start", "Masukkan waktu mulai sebagai tanggal (YYYY-MM-DD) dan waktu (HH:MM)."),
    ("event.extra_guests", "Izinkan tamu tambahan"),
    ("event.going", "Hadir"),
    ("event.guests", "Tamu"),
    ("event.join_call", "Panggilan video"),
    ("event.link", "Tautan"),
    ("event.location", "Lokasi"),
    ("event.maybe", "Mungkin"),
    ("event.name", "Nama"),
    ("event.no_responses", "Belum ada tanggapan"),
    ("event.not_going", "Tidak hadir"),
    ("event.pick_date", "Pilih tanggal"),
    ("event.pick_end_date", "Pilih tanggal akhir"),
    ("event.remove_guest", "Kurangi tamu"),
    ("event.save", "Simpan perubahan"),
    ("event.start_hint", "Mulai HH:MM"),
    ("forward.empty_body", "Belum ada chat lain untuk meneruskan pesan."),
    ("forward.empty_title", "Tidak ada chat"),
    ("forward.limit_five", "Anda hanya bisa meneruskan ke maksimal 5 chat sekaligus."),
    ("forward.recent_chats", "Chat terbaru"),
    ("forward.search", "Cari"),
    ("forward.title", "Teruskan pesan ke"),
    ("gallery.could_not_load", "Tidak dapat dimuat"),
    ("gallery.download_to_view", "Unduh untuk melihat"),
    ("gallery.empty_docs_global_body", "Dokumen yang dibagikan di chat Anda akan muncul di sini."),
    ("gallery.empty_links_global_body", "Tautan yang dibagikan di chat Anda akan muncul di sini."),
    ("gallery.empty_photos_body", "Foto yang dibagikan di chat ini akan muncul di sini."),
    ("gallery.empty_photos_global_body", "Foto yang dibagikan di chat Anda akan muncul di sini."),
    ("gallery.empty_photos_title", "Tidak ada foto"),
    ("gallery.empty_videos_body", "Video yang dibagikan di chat ini akan muncul di sini."),
    ("gallery.empty_videos_global_body", "Video yang dibagikan di chat Anda akan muncul di sini."),
    ("gallery.empty_videos_title", "Tidak ada video"),
    ("gallery.forward", "Teruskan"),
    ("gallery.kind_from", "{kind} dari {sender}"),
    ("gallery.loading", "Memuat"),
    ("gallery.menu", "Menu media"),
    ("gallery.no_results_for", "Tidak ada hasil untuk “{query}”"),
    ("gallery.search_hint", "Cari media"),
    ("gallery.select", "Pilih"),
    ("gallery.select_all", "Pilih semua"),
    ("gallery.subtitle_global", "Media, dokumen, dan tautan dari semua chat"),
    ("gallery.tab_documents", "Dokumen"),
    ("gallery.tab_links", "Tautan"),
    ("gallery.tab_photos", "Foto"),
    ("gallery.tab_videos", "Video"),
    ("gallery.try_different_search", "Coba pencarian lain."),
    ("gallery.view_once_opens", "Media sekali lihat dibuka di chat."),
    ("group.history_added", "{count} anggota ditambahkan."),
    ("group.history_refused", "{address} tidak dapat ditambahkan: {reason}."),
    ("group.history_shared", "{count} pesan terbaru dibagikan kepada mereka."),
    ("group.history_skipped", "Tidak ada riwayat yang dibagikan: {reason}."),
    ("group.participant_refused_add", "{address} tidak dapat ditambahkan: {reason}."),
    ("group.participant_refused_demote", "{address} tidak dapat dicabut sebagai admin: {reason}."),
    ("group.participant_refused_promote", "{address} tidak dapat dijadikan admin: {reason}."),
    ("group.participant_refused_remove", "{address} tidak dapat dikeluarkan: {reason}."),
    ("group.report_admins_body", "Kirim pesan ini ke admin {name} untuk ditinjau?"),
    ("group.report_admins_confirm", "Kirim"),
    ("group.report_admins_title", "Laporkan ke admin"),
    ("group.report_sent", "Dilaporkan ke admin grup."),
    ("groups.add_participants", "Tambah peserta"),
    ("groups.add_photo", "Tambah foto"),
    ("groups.name_label", "Subjek grup"),
    ("groups.name_required", "Beri nama grup terlebih dahulu."),
    ("groups.new_title", "Grup baru"),
    ("help_page.about_row", "Tentang"),
    ("help_page.contact_us", "Hubungi kami"),
    ("help_page.group_project", "Proyek whatNext"),
    ("help_page.group_whatsapp", "Bantuan WhatsApp"),
    ("help_page.help_center", "Pusat Bantuan"),
    ("help_page.privacy_policy", "Kebijakan Privasi"),
    ("help_page.releases", "Rilis"),
    ("help_page.tagline", "Klien WhatsApp tidak resmi untuk desktop, ditulis dengan Rust."),
    ("help_page.terms", "Ketentuan dan kebijakan privasi"),
    ("help_page.unofficial_note", "whatNext adalah klien tidak resmi. whatNext tidak berafiliasi dengan, didukung oleh, atau disponsori oleh WhatsApp LLC atau Meta Platforms, Inc."),
    ("help_page.whatsapp_note", "Halaman milik WhatsApp dan Meta sendiri. Isinya soal layanan WhatsApp dan akun WhatsApp Anda, bukan aplikasi ini."),
    ("labels.chat_count_many", "{count} chat"),
    ("labels.chat_count_one", "1 chat"),
    ("labels.color", "Warna"),
    ("labels.color_number", "Warna {number}"),
    ("labels.delete", "Hapus label"),
    ("labels.delete_title", "Hapus label?"),
    ("labels.edit", "Edit label"),
    ("labels.empty", "Belum ada label"),
    ("labels.empty_caption", "Label menjaga chat dan pesan tetap teratur, tersinkron di semua perangkat Anda."),
    ("labels.name", "Nama"),
    ("labels.name_in_use", "Nama ini sudah dipakai. Pilih nama lain."),
    ("labels.name_required", "Pilih nama untuk label Anda."),
    ("labels.new", "Label baru"),
    ("labels.title", "Label"),
    ("lists.add_people", "Tambah orang atau grup"),
    ("lists.add_to_list", "Tambah ke daftar"),
    ("lists.change_list", "Ubah daftar"),
    ("lists.continue", "Lanjut"),
    ("lists.create_action", "Buat daftar"),
    ("lists.create_title", "Buat daftar baru"),
    ("lists.filter_by_list", "Filter menurut daftar"),
    ("lists.includes", "Termasuk"),
    ("lists.intro_edit", "Edit daftar Anda kapan saja di Pengaturan."),
    ("lists.intro_filters", "Daftar apa pun yang Anda buat menjadi filter di bagian atas tab Chat Anda."),
    ("lists.intro_private", "Hanya Anda yang bisa melihat daftar Anda."),
    ("lists.intro_title", "Atur obrolan Anda dengan Daftar"),
    ("lists.name_label", "Nama daftar"),
    ("lists.new_entry", "Daftar baru"),
    ("locked.code_hint", "Kode kunci"),
    ("locked.create_body", "Kode ini hanya mengunci folder chat terkunci di perangkat ini. Kode ini tidak mengenkripsi chat Anda dan tidak pernah meninggalkan perangkat ini."),
    ("locked.create_code", "Buat kode"),
    ("locked.create_failed", "Kode tidak dapat dibuat. Coba lagi."),
    ("locked.create_title", "Buat kode kunci"),
    ("locked.hide_code", "Sembunyikan kode"),
    ("locked.mismatch", "Kedua kode tidak cocok."),
    ("locked.new_code_hint", "Kode kunci baru"),
    ("locked.prompt_body", "Masukkan kode kunci Anda untuk membuka chat terkunci."),
    ("locked.repeat_hint", "Ulangi kode"),
    ("locked.show_code", "Tampilkan kode"),
    ("locked.too_short", "Gunakan minimal 4 karakter."),
    ("locked.unlock", "Buka kunci"),
    ("locked.wrong_code", "Kode tersebut tidak cocok."),
    ("menu.copied", "Pesan disalin"),
    ("menu.copy_text", "Salin teks"),
    ("menu.delete_for_everyone", "Hapus untuk semua orang"),
    ("menu.delete_for_me", "Hapus untuk saya"),
    ("menu.delete_title", "Hapus pesan?"),
    ("menu.deleted_toast", "Pesan dihapus"),
    ("menu.delivered_to", "Terkirim ke"),
    ("menu.downloading", "Mengunduh\u{2026}"),
    ("menu.forward", "Teruskan…"),
    ("menu.message_info", "Info pesan"),
    ("menu.message_info_live_only", "Peristiwa laporan terperinci muncul di sini dalam mode live."),
    ("menu.pin_24h", "Sematkan selama 24 jam"),
    ("menu.pin_30d", "Sematkan selama 30 hari"),
    ("menu.pin_7d", "Sematkan selama 7 hari"),
    ("menu.pin_message", "Sematkan pesan"),
    ("menu.played_by", "Diputar oleh"),
    ("menu.react", "Beri reaksi"),
    ("menu.react_more", "Reaksi lainnya"),
    ("menu.read_by", "Dibaca oleh"),
    ("menu.reply", "Balas"),
    ("menu.report", "Laporkan"),
    ("menu.report_to_admins", "Laporkan ke admin"),
    ("menu.resend", "Kirim ulang"),
    ("menu.save_to_device", "Unduh"),
    ("menu.star", "Bintangi"),
    ("menu.status_delivered", "Tersampaikan"),
    ("menu.status_failed", "Gagal terkirim"),
    ("menu.status_played", "Diputar"),
    ("menu.status_read", "Dibaca"),
    ("menu.status_sending", "Mengirim…"),
    ("menu.status_sent", "Terkirim"),
    ("menu.this_contact", "kontak ini"),
    ("menu.unpin_message", "Lepas sematan pesan"),
    ("menu.unstar", "Batalkan bintang"),
    ("message.audio_file", "File audio"),
    ("message.deleted", "Pesan ini telah dihapus"),
    ("message.deleted_mine", "Anda menghapus pesan ini"),
    ("message.document", "Dokumen"),
    ("message.edited", "diedit"),
    ("message.forwarded", "Diteruskan"),
    ("message.forwarded_many", "Diteruskan berkali-kali"),
    ("message.gif", "GIF"),
    ("message.not_sent", "Tidak terkirim"),
    ("message.opened", "Dibuka"),
    ("message.original_unavailable", "Pesan asli tidak tersedia"),
    ("message.page_one", "1 halaman"),
    ("message.pages", "{count} halaman"),
    ("message.photo", "Foto"),
    ("message.undecryptable", "Pesan ini tidak dapat didekripsi. Pesan ini mungkin tiba lagi saat telepon Anda terhubung kembali."),
    ("message.video", "Video"),
    ("nav.account", "Akun"),
    ("nav.archived", "Diarsipkan"),
    ("nav.badge_new", "konten baru"),
    ("nav.badge_unread", "{count} pesan belum dibaca"),
    ("nav.badge_unread_one", "1 pesan belum dibaca"),
    ("nav.bug_center", "Pusat bug"),
    ("nav.calls", "Panggilan"),
    ("nav.channels", "Saluran"),
    ("nav.chats", "Chat"),
    ("nav.communities", "Komunitas"),
    ("nav.groups", "Grup"),
    ("nav.labels", "Label"),
    ("nav.locked", "Chat terkunci"),
    ("nav.meta_ai", "Meta AI"),
    ("nav.new_updates", "pembaruan baru"),
    ("nav.settings", "Pengaturan"),
    ("nav.starred", "Pesan berbintang"),
    ("nav.update", "Perbarui"),
    ("nav.updates", "Pembaruan"),
    ("notice.account_restricted", "Akun Anda dibatasi oleh WhatsApp. Sebagian pesan mungkin tidak dapat dikirim hingga pembatasan berakhir."),
    ("notice.account_restricted_until", "Akun Anda dibatasi oleh WhatsApp hingga {date}. Sebagian pesan mungkin tidak dapat dikirim hingga pembatasan berakhir."),
    ("notice.clearing_chat", "Membersihkan chat\u{2026}"),
    ("notice.creating_event", "Membuat acara…"),
    ("notice.creating_poll", "Membuat jajak pendapat…"),
    ("notice.deleting_chat", "Menghapus chat\u{2026}"),
    ("notice.dispatch_failed", "Tindakan tersebut tidak dapat dikirim: sesi tidak berjalan. Sambungkan lagi dan coba lagi."),
    ("notice.forwarding", "Meneruskan…"),
    ("notice.group_created", "Grup dibuat."),
    ("notice.group_sender", "{sender} di {title}"),
    ("notice.link_copied", "Tidak dapat membuka browser, tautan disalin ke papan klip Anda."),
    ("notice.new_chat_cap", "Anda telah mencapai batas untuk memulai chat baru."),
    ("notice.new_chat_cap_until", "Anda telah mencapai batas untuk memulai chat baru. Anda dapat memulai chat baru lagi setelah {date}."),
    ("notice.new_message", "Pesan baru"),
    ("notice.new_message_in_chats", "1 pesan baru di {chats} chat"),
    ("notice.new_message_in_one_chat", "1 pesan baru di 1 chat"),
    ("notice.new_messages", "{count} pesan baru"),
    ("notice.new_messages_in_chats", "{messages} pesan baru di {chats} chat"),
    ("notice.new_messages_in_one_chat", "{messages} pesan baru di 1 chat"),
    ("notice.new_messages_one", "1 pesan baru"),
    ("notice.report_needs_connection", "Pelaporan memerlukan koneksi aktif."),
    ("notice.report_sent", "Dilaporkan. Terima kasih telah memberi tahu kami tentang"),
    ("notice.report_unavailable", "Pesan tersebut tidak ada di arsip, jadi tidak dapat dilaporkan."),
    ("notice.retry", "Coba lagi"),
    ("notice.send_failed_generic", "Pengiriman gagal: pesan tidak terkonfirmasi terkirim. Coba lagi."),
    ("notice.send_failed_offline", "Pengiriman gagal: koneksi terputus. Periksa koneksi dan coba lagi."),
    ("notice.send_failed_rejected", "Pengiriman gagal: pesan ditolak dan tidak terkirim."),
    ("notice.send_failed_timeout", "Pengiriman gagal: terlalu lama. Periksa koneksi dan coba lagi."),
    ("notice.sending_contact", "Mengirim kontak…"),
    ("notice.updating_members", "Memperbarui anggota…"),
    ("notifications.autostart_change_failed", "Tidak dapat mengubah pengaturan mulai saat login: {error}"),
    ("notifications.autostart_save_failed", "Tidak dapat menyimpan pengaturan mulai saat login: {error}"),
    ("notifications.autostart_save_failed_unrestored", "Tidak dapat menyimpan pengaturan mulai saat login: {error}; entri mulai saat login tidak dapat dipulihkan: {rollback_error}"),
    ("notifications.calls_caption", "Dapatkan notifikasi tentang panggilan masuk"),
    ("notifications.calls_row", "Panggilan"),
    ("notifications.groups_caption", "Termasuk sebutan @ dan balasan"),
    ("notifications.groups_row", "Grup"),
    ("notifications.messages_caption", "Dapatkan notifikasi tentang pesan baru"),
    ("notifications.messages_row", "Pesan"),
    ("notifications.notify_about", "Beri tahu saya tentang"),
    ("notifications.off", "Nonaktif"),
    ("notifications.on", "Aktif"),
    ("notifications.outgoing_sound", "Putar suara untuk pesan keluar"),
    ("notifications.outgoing_sound_caption", "Putar suara singkat saat pesan Anda terkirim"),
    ("notifications.permission_note", "Jika notifikasi tidak muncul, pastikan whatNext diizinkan mengirim notifikasi di pengaturan perangkat Anda."),
    ("notifications.preview", "Tampilkan pratinjau"),
    ("notifications.preview_caption", "Tampilkan teks pesan di notifikasi"),
    ("notifications.show", "Tampilkan notifikasi"),
    ("notifications.show_caption", "Dapatkan notifikasi tentang pesan baru, grup, status, dan panggilan"),
    ("notifications.sound", "Suara notifikasi"),
    ("notifications.sound_caption", "Putar suara untuk semua kategori notifikasi"),
    ("notifications.sound_preview", "Suara dan pratinjau"),
    ("notifications.status_body", "Pembaruan status baru"),
    ("notifications.status_caption", "Dapatkan notifikasi saat kontak membuat status"),
    ("notifications.status_row", "Status"),
    ("notifications.status_title", "Status"),
    ("notifications.test", "Kirim notifikasi uji coba"),
    ("notifications.test_body", "Ini notifikasi uji coba dari whatNext."),
    ("notifications.test_send", "Kirim"),
    ("photo.unavailable", "Foto tidak tersedia"),
    ("photo.view_once_not_loaded", "Foto itu tidak dapat dimuat, jadi belum terpakai. Anda dapat mencoba membukanya lagi nanti."),
    ("picker.favorites_recents", "Favorit dan terbaru"),
    ("picker.gif_empty_body", "GIF yang Anda kirim atau simpan akan muncul di sini."),
    ("picker.gif_empty_title", "Belum ada GIF"),
    ("picker.gif_search_scope", "Pencarian hanya mencakup GIF di perangkat ini."),
    ("picker.no_emoji_body", "Belum ada emoji di kategori ini."),
    ("picker.no_emoji_title", "Tidak ada emoji"),
    ("picker.no_favorite_stickers_body", "Stiker yang Anda favoritkan atau kirim akan muncul di sini."),
    ("picker.no_favorite_stickers_title", "Tidak ada stiker favorit"),
    ("picker.no_recent_emoji_body", "Emoji yang Anda gunakan akan muncul di sini."),
    ("picker.no_recent_emoji_title", "Tidak ada emoji terbaru"),
    ("picker.no_stickers_title", "Tidak ada stiker"),
    ("picker.pack_empty_body", "Paket ini belum memiliki stiker."),
    ("picker.search_gifs", "Cari GIF di perangkat ini"),
    ("picker.tab_gifs", "GIF"),
    ("picker.tab_stickers", "Stiker"),
    ("picker.title", "Emoji dan stiker"),
    ("pickers.favorites", "Favorit"),
    ("pickers.no_packs_yet", "Tidak ada paket stiker di perangkat ini."),
    ("pickers.recents", "Terbaru"),
    ("pickers.search_hint", "Cari stiker"),
    ("poll.add_option", "Tambah opsi"),
    ("poll.allow_multiple", "Izinkan banyak jawaban"),
    ("poll.ask_question", "Ajukan pertanyaan"),
    ("poll.channel_loading", "Memuat pembaruan saluran ini. Coba pilih lagi sebentar lagi."),
    ("poll.create_title", "Buat jajak pendapat"),
    ("poll.error_needs_question_and_options", "Jajak pendapat memerlukan pertanyaan dan setidaknya dua opsi."),
    ("poll.option", "Opsi"),
    ("poll.question", "Pertanyaan"),
    ("poll.remove_option", "Hapus opsi"),
    ("poll.reorder_option", "Urutkan ulang opsi"),
    ("poll.select_multiple", "Pilih satu atau lebih"),
    ("poll.select_one", "Pilih satu"),
    ("poll.send", "Kirim jajak pendapat"),
    ("poll.view_votes", "Lihat suara"),
    ("presence.last_seen_date", "terakhir dilihat {date} pukul {time}"),
    ("presence.last_seen_today", "terakhir dilihat hari ini pukul {time}"),
    ("presence.last_seen_yesterday", "terakhir dilihat kemarin pukul {time}"),
    ("presence.online", "online"),
    ("privacy.about_row", "Info"),
    ("privacy.advanced_group", "Lanjutan"),
    ("privacy.block_contact", "Blokir kontak"),
    ("privacy.block_picker_none", "Tidak ada chat langsung tersisa untuk diblokir"),
    ("privacy.blocked", "Kontak yang diblokir"),
    ("privacy.blocked_count", "{count} diblokir"),
    ("privacy.blocked_none", "Tidak ada kontak yang diblokir"),
    ("privacy.blocked_none_caption", "Saat Anda memblokir seseorang, mereka akan muncul di sini."),
    ("privacy.blocked_none_value", "Tidak ada"),
    ("privacy.calls_row", "Panggilan"),
    ("privacy.close_friends_caption", "Hanya teman dekat Anda yang dapat melihat pembaruan status yang Anda bagikan kepada mereka."),
    ("privacy.contacts_except", "Kontak saya kecuali..."),
    ("privacy.contacts_except_ellipsis", "Kontak saya kecuali…"),
    ("privacy.default_timer", "Timer pesan default"),
    ("privacy.default_timer_caption", "Chat baru dimulai dengan timer pesan sementara ini. Chat yang sudah Anda miliki mempertahankan pengaturannya sendiri."),
    ("privacy.disable_link_previews", "Nonaktifkan pratinjau tautan"),
    ("privacy.disable_link_previews_desc", "Untuk membantu melindungi alamat IP Anda, pratinjau untuk tautan yang Anda bagikan di chat tidak akan dihasilkan lagi."),
    ("privacy.disappearing_group", "Pesan sementara"),
    ("privacy.except_caption", "Orang dalam daftar ini tidak akan melihat pembaruan status Anda."),
    ("privacy.exceptions_caption", "Orang-orang dalam daftar ini dikecualikan, meskipun mereka adalah kontak. Perubahan dikirim ke WhatsApp segera."),
    ("privacy.exceptions_confirm", "Ganti"),
    ("privacy.exceptions_title", "Ganti daftar pengecualian?"),
    ("privacy.groups_row", "Grup"),
    ("privacy.known_contacts", "Kontak yang dikenal"),
    ("privacy.last_seen", "Terakhir dilihat dan online"),
    ("privacy.last_seen_footnote", "Jika Anda tidak membagikan terakhir dilihat atau status online Anda, Anda tidak akan dapat melihat terakhir dilihat atau status online orang lain."),
    ("privacy.last_seen_group", "Siapa yang dapat melihat terakhir dilihat saya"),
    ("privacy.learn_more", "Pelajari selengkapnya"),
    ("privacy.locked_caption", "Chat terkunci tetap tersembunyi di balik kode kunci Anda dan keluar dari daftar chat. Membukanya akan meminta kode terlebih dahulu."),
    ("privacy.locked_chats", "Chat terkunci"),
    ("privacy.locked_count", "{count} terkunci"),
    ("privacy.locked_none", "Tidak ada chat terkunci"),
    ("privacy.locked_none_caption", "Chat yang Anda kunci akan muncul di sini."),
    ("privacy.no_contacts_caption", "Kontak yang dapat Anda pilih akan muncul di sini."),
    ("privacy.nobody", "Tidak seorang pun"),
    ("privacy.online_group", "Siapa yang dapat melihat saat saya online"),
    ("privacy.only_share_caption", "Hanya orang yang Anda pilih di sini yang dapat melihat pembaruan status Anda."),
    ("privacy.only_share_with", "Hanya bagikan kepada..."),
    ("privacy.profile_photo", "Foto profil"),
    ("privacy.read_receipts", "Laporan dibaca"),
    ("privacy.read_receipts_caption", "Jika Anda mematikan ini, Anda tidak akan mengirim atau menerima laporan dibaca. Laporan dibaca selalu dikirim untuk chat grup."),
    ("privacy.same_as_last_seen", "Sama seperti terakhir dilihat"),
    ("privacy.status_close_friends", "Teman dekat"),
    ("privacy.status_close_friends_include", "Sertakan orang"),
    ("privacy.status_contacts", "Kontak saya"),
    ("privacy.status_cross_post_caption", "Bagikan juga status saya ke"),
    ("privacy.status_except", "Kontak saya kecuali"),
    ("privacy.status_excluded_count", "{count} kontak dikecualikan"),
    ("privacy.status_excluded_short", "{count} dikecualikan"),
    ("privacy.status_included_count", "{count} disertakan"),
    ("privacy.status_privacy_caption", "Audiens yang bisa melihat status saya"),
    ("privacy.status_privacy_footnote", "Perubahan pengaturan privasi tidak akan memengaruhi status yang telah Anda bagikan sebelumnya."),
    ("privacy.status_row", "Status"),
    ("privacy.status_share_facebook", "Bagikan ke Facebook"),
    ("privacy.status_share_instagram", "Bagikan ke Instagram"),
    ("privacy.status_share_with", "Hanya bagikan kepada"),
    ("privacy.status_shared_count", "Hanya bagikan kepada {count} kontak"),
    ("privacy.who_can_see", "Siapa yang dapat melihat info pribadi saya"),
    ("profile.about", "Tentang"),
    ("profile.add", "Tambah"),
    ("profile.add_favorite", "Tambah ke favorit"),
    ("profile.add_member", "Tambah anggota"),
    ("profile.add_member_caption", "Pengelolaan grup berlaku untuk chat langsung."),
    ("profile.add_member_tag", "Tambah label anggota"),
    ("profile.add_members_permission", "Siapa yang bisa menambahkan anggota"),
    ("profile.add_participant", "Tambah peserta"),
    ("profile.add_participant_hint", "Nomor telepon atau alamat"),
    ("profile.add_to_list", "Tambah ke daftar"),
    ("profile.admin_badge", "Admin"),
    ("profile.admin_reports", "Kirim untuk ditinjau admin"),
    ("profile.ai_suggest_label", "Coba tanyakan"),
    ("profile.approve", "Setujui"),
    ("profile.approve_members", "Setujui peserta baru"),
    ("profile.block_named", "Blokir {name}"),
    ("profile.broadcast_info", "Info daftar siaran"),
    ("profile.business_loading", "Memuat profil bisnis"),
    ("profile.change_photo", "Ganti foto"),
    ("profile.channel_line", "Saluran · {subtitle}"),
    ("profile.channel_plain", "Saluran"),
    ("profile.chat_lock", "Kunci chat"),
    ("profile.chat_lock_body", "Saat kunci chat aktif, chat ini akan meminta kode kunci chat Anda sebelum dibuka."),
    ("profile.chat_lock_caption", "Kunci chat ini agar terlindungi kunci aplikasi Anda. Chat terkunci tetap tersembunyi dari daftar chat sampai Anda membukanya."),
    ("profile.clear_chat", "Bersihkan chat"),
    ("profile.community", "Komunitas"),
    ("profile.contact_info", "Info kontak"),
    ("profile.copy_link", "Salin tautan"),
    ("profile.counts_docs", "Dokumen"),
    ("profile.counts_links", "Tautan"),
    ("profile.counts_media", "Media"),
    ("profile.delete_chat", "Hapus chat"),
    ("profile.description", "Deskripsi"),
    ("profile.description_empty_hint", "Kosongkan deskripsi untuk mempertahankan yang sekarang."),
    ("profile.description_label", "Deskripsi"),
    ("profile.disappearing", "Pesan sementara"),
    ("profile.disappearing_body", "Untuk privasi dan penyimpanan yang lebih baik, pesan baru akan hilang dari chat ini setelah durasi yang Anda pilih, kecuali jika disimpan. Anda dapat mengubah pengaturan ini kapan saja."),
    ("profile.disappearing_footer_after", " di Pengaturan"),
    ("profile.disappearing_footer_before", "Perbarui "),
    ("profile.disappearing_footer_link", "pengatur waktu pesan default"),
    ("profile.disappearing_heading", "Buat pesan di chat ini hilang"),
    ("profile.disappearing_learn_more", "Pelajari selengkapnya"),
    ("profile.disappearing_off", "Mati"),
    ("profile.duration_24h", "24 jam"),
    ("profile.duration_7d", "7 hari"),
    ("profile.duration_90d", "90 hari"),
    ("profile.duration_seconds", "{count} detik"),
    ("profile.edit_group_info_permission", "Siapa yang bisa mengubah info grup"),
    ("profile.encryption", "Enkripsi"),
    ("profile.encryption_code_pending", "Kode keamanan untuk chat ini belum tersedia. Kode akan muncul di sini setelah sesi menyediakannya."),
    ("profile.encryption_more", "Pesan terenkripsi end-to-end. Klik untuk info selengkapnya."),
    ("profile.encryption_verify", "Pesan terenkripsi secara end-to-end. Klik untuk memverifikasi."),
    ("profile.encryption_verify_body", "Pindai kode atau bandingkan angkanya dengan orang tersebut untuk memverifikasi bahwa chat ini terenkripsi secara end-to-end."),
    ("profile.everyone", "Semua orang"),
    ("profile.exit_confirm", "Keluar"),
    ("profile.exit_group", "Keluar dari grup"),
    ("profile.gallery_docs_empty", "Tidak ada dokumen"),
    ("profile.gallery_docs_empty_body", "Dokumen yang dibagikan di chat ini akan muncul di sini."),
    ("profile.gallery_links_empty", "Tidak ada tautan"),
    ("profile.gallery_links_empty_body", "Tautan yang dibagikan di chat ini akan muncul di sini."),
    ("profile.gallery_media_empty", "Tidak ada media"),
    ("profile.gallery_media_empty_body", "Media yang dibagikan dalam chat ini akan muncul di sini."),
    ("profile.gallery_photo", "Foto"),
    ("profile.gallery_show_in_chat", "Tampilkan di chat"),
    ("profile.gallery_sticker", "Stiker"),
    ("profile.gallery_video", "Video"),
    ("profile.group_info", "Info grup"),
    ("profile.group_management_live_only", "Pengelolaan grup berlaku untuk chat langsung."),
    ("profile.group_photo", "Foto"),
    ("profile.group_picture_read_failed", "Tidak dapat membaca file tersebut: {error}"),
    ("profile.group_picture_removing", "Menghapus foto grup…"),
    ("profile.group_picture_updating", "Memperbarui foto grup…"),
    ("profile.group_settings", "Pengaturan grup"),
    ("profile.group_settings_empty", "Pengaturan grup akan muncul di sini"),
    ("profile.groups_in_common", "{count} grup yang sama"),
    ("profile.history_failed", "Gagal membagikan pesan terbaru."),
    ("profile.history_retry", "Coba bagikan lagi"),
    ("profile.invite_link", "Tautan undangan"),
    ("profile.invite_link_caption", "Siapa pun dengan tautan ini bisa bergabung ke grup ini. Atur ulang tautan agar tautan lama tidak bisa dipakai."),
    ("profile.leave_group_body", "Anda tidak akan dapat lagi mengirim atau menerima pesan di grup ini."),
    ("profile.leave_group_title", "Keluar dari {name}?"),
    ("profile.limit_sharing", "Batasi berbagi di luar grup ini"),
    ("profile.link_copied", "Tautan undangan disalin."),
    ("profile.make_admin", "Jadikan admin"),
    ("profile.media", "Media, tautan, dan dokumen"),
    ("profile.member_actions", "Tindakan peserta"),
    ("profile.member_count", "Grup · {count} peserta"),
    ("profile.member_label", "Label Anda di grup ini"),
    ("profile.member_label_hint", "Label, misalnya: Admin"),
    ("profile.member_label_save", "Simpan"),
    ("profile.member_requests", "Permintaan peserta"),
    ("profile.members", "Peserta"),
    ("profile.members_count", "{count} peserta"),
    ("profile.members_empty", "Peserta akan muncul di sini"),
    ("profile.message", "Pesan"),
    ("profile.messages_encrypted", "Pesan terenkripsi secara end-to-end"),
    ("profile.meta_ai_desc", "Respons dibuat oleh AI. Beberapa respons mungkin tidak akurat atau tidak pantas, termasuk untuk sebagian remaja."),
    ("profile.meta_ai_desc_demo", "Respons dibuat oleh AI. Beberapa respons mungkin tidak akurat atau tidak pantas, termasuk untuk sebagian remaja."),
    ("profile.meta_ai_line", "Asisten AI oleh Meta"),
    ("profile.meta_suggest_1", "Apa yang bisa Anda lakukan?"),
    ("profile.meta_suggest_2", "Tulis puisi pendek"),
    ("profile.meta_suggest_3", "Bantu saya merencanakan hari saya"),
    ("profile.meta_suggest_4", "Jelaskan komputasi kuantum dengan sederhana"),
    ("profile.mute_notifications", "Bisukan notifikasi"),
    ("profile.my_about", "Info"),
    ("profile.my_about_add", "Tambahkan info"),
    ("profile.my_about_dialog_title", "Tentang"),
    ("profile.my_about_dur_1d", "1 hari"),
    ("profile.my_about_dur_1h", "1 jam"),
    ("profile.my_about_dur_1w", "1 minggu"),
    ("profile.my_about_dur_4h", "4 jam"),
    ("profile.my_about_dur_8h", "8 jam"),
    ("profile.my_about_duration", "Sampai saya ubah"),
    ("profile.my_about_duration_label", "Durasi"),
    ("profile.my_about_preset_available", "Bisa mengobrol"),
    ("profile.my_about_preset_exciting", "Seru!"),
    ("profile.my_about_preset_friends", "Nongkrong bareng teman"),
    ("profile.my_about_preset_slow", "Respons lambat"),
    ("profile.my_about_preset_traveling", "Bepergian"),
    ("profile.my_about_prompt", "Bagikan pemikiran"),
    ("profile.my_about_too_long", "Info dibatasi 50 karakter."),
    ("profile.my_about_until", "Sampai {weekday} pukul {time}"),
    ("profile.my_about_visibility", "Terlihat di chat untuk: {audience}"),
    ("profile.my_about_visibility_unknown", "Terlihat di chat untuk: …"),
    ("profile.my_change_photo", "Ganti foto profil"),
    ("profile.my_default_name", "Anda"),
    ("profile.my_edit_title", "Profil"),
    ("profile.my_name", "Nama"),
    ("profile.my_name_empty", "Nama Anda tidak boleh kosong."),
    ("profile.my_name_hint", "Ini adalah nama Anda yang dilihat orang lain."),
    ("profile.my_name_placeholder", "Nama Anda"),
    ("profile.my_not_linked", "Tautkan akun WhatsApp Anda terlebih dahulu. Nama, Info, dan foto Anda tersimpan di akun, jadi tidak ada yang dapat diedit hingga perangkat ini ditautkan."),
    ("profile.my_phone", "Telepon"),
    ("profile.my_phone_unavailable", "Nomor telepon tidak tersedia"),
    ("profile.my_photo_error", "File tersebut tidak dapat dibaca sebagai gambar."),
    ("profile.my_saving", "Menyimpan ke akun Anda…"),
    ("profile.my_title", "Profil saya"),
    ("profile.my_username", "Nama pengguna yang dicadangkan"),
    ("profile.my_username_unavailable", "Pengeditan nama pengguna belum tersedia di whatNext."),
    ("profile.name_label", "Nama"),
    ("profile.no_contacts_to_add", "Tidak ada kontak yang bisa ditambahkan"),
    ("profile.no_description", "Belum ada deskripsi."),
    ("profile.no_frequently_forwarded", "Blokir pesan yang sering diteruskan"),
    ("profile.no_requests", "Tidak ada permintaan yang tertunda."),
    ("profile.notification_settings", "Pengaturan notifikasi"),
    ("profile.notifications_body", "Saat notifikasi dibisukan, pesan baru di grup ini masuk tanpa peringatan."),
    ("profile.off", "Mati"),
    ("profile.on", "Aktif"),
    ("profile.only_admins", "Hanya admin"),
    ("profile.participant_address_needed", "Ketik nomor telepon atau alamat terlebih dahulu."),
    ("profile.reject", "Tolak"),
    ("profile.remove_admin", "Hapus admin"),
    ("profile.remove_contact", "Hapus kontak"),
    ("profile.remove_contact_body", "Hapus {name} dari kontak Anda?"),
    ("profile.remove_contact_no_number", "Kontak tersebut tidak memiliki nomor telepon untuk dihapus."),
    ("profile.remove_contact_title", "Hapus kontak?"),
    ("profile.remove_favorite", "Hapus dari favorit"),
    ("profile.remove_group_photo_title", "Hapus foto grup?"),
    ("profile.remove_member_title", "Keluarkan {name} dari {group}?"),
    ("profile.remove_photo", "Hapus foto"),
    ("profile.report_named", "Laporkan {name}"),
    ("profile.reported_by", "Dilaporkan oleh {names}"),
    ("profile.reported_empty", "Tidak ada pesan yang dilaporkan di grup ini."),
    ("profile.reported_loading", "Memuat pesan yang dilaporkan"),
    ("profile.reported_messages", "Pesan yang dilaporkan"),
    ("profile.reported_not_on_device", "Pesan yang dilaporkan yang tidak ada di perangkat ini."),
    ("profile.reported_retry", "Coba lagi"),
    ("profile.reset_link", "Atur ulang tautan"),
    ("profile.review_requests", "Tinjau"),
    ("profile.save_group_info", "Simpan info grup"),
    ("profile.search", "Cari"),
    ("profile.search_members", "Cari peserta"),
    ("profile.see_all_more", "Lihat semua ({count} lainnya)"),
    ("profile.send_messages_permission", "Siapa yang bisa mengirim pesan"),
    ("profile.share_history", "Bagikan pesan terbaru"),
    ("profile.share_history_caption", "Peserta baru menerima hingga 100 pesan teks terbaru dari perangkat ini saat mereka ditambahkan."),
    ("profile.share_link_permission", "Siapa yang bisa membagikan tautan undangan"),
    ("profile.show_link", "Tampilkan tautan"),
    ("profile.starred_empty", "Tidak ada pesan berbintang di chat ini."),
    ("profile.starred_empty_caption", "Pesan berbintang di chat ini akan muncul di sini."),
    ("profile.starred_empty_title", "Tidak ada pesan berbintang"),
    ("profile.starred_messages", "Pesan berbintang"),
    ("profile.unblock", "Buka blokir"),
    ("profile.unblock_named", "Buka blokir {name}"),
    ("profile.verify_other", "Untuk memverifikasi bahwa pesan dengan {name} terenkripsi end-to-end, pindai atau unggah kode ini di perangkat mereka. Anda juga dapat membandingkan angka di atas secara langsung."),
    ("profile.verify_other_pending", "Pesan dengan {name} terenkripsi end-to-end. Kode keamanan untuk chat ini belum tersedia di perangkat ini: kode akan muncul di sini setelah sesi end-to-end dengan kontak ini dibuat, lalu Anda dapat membandingkannya dengan kode di perangkat mereka."),
    ("profile.verify_self", "Untuk memverifikasi bahwa pesan ke diri Anda sendiri terenkripsi secara end-to-end, pindai atau unggah kode ini di perangkat lain Anda. Anda juga dapat membandingkan angka di atas secara langsung."),
    ("profile.verify_self_pending", "Pesan ke diri Anda sendiri terenkripsi secara end-to-end. Kode keamanan untuk chat ini belum tersedia di perangkat ini: kode akan muncul di sini setelah sesi end-to-end dibuat, lalu Anda dapat membandingkannya dengan kode di perangkat lain Anda."),
    ("profile.verify_title", "Verifikasi kode keamanan"),
    ("profile.you", "Anda"),
    ("search.clear", "Hapus pencarian"),
    ("search.in_chat_hint", "Cari di chat"),
    ("search.next_match", "Hasil berikutnya"),
    ("search.no_results", "Tidak ada hasil"),
    ("search.previous_match", "Hasil sebelumnya"),
    ("settings.about", "Tentang"),
    ("settings.account_security", "Keamanan"),
    ("settings.back_chats", "Kembali ke chat"),
    ("settings.cached_videos_caption", "{size}; video diunduh lagi saat diputar"),
    ("settings.change_number", "Ganti nomor"),
    ("settings.change_number_caption", "Pindahkan akun Anda ke nomor telepon baru"),
    ("settings.chats", "Chat"),
    ("settings.clear_cached_videos", "Hapus video dalam cache"),
    ("settings.clear_chat_note", "Menghapus chat di sini hanya menghapus unduhan tersimpan dan video dalam cache-nya. Pesannya tetap ada; kosongkan atau hapus chat itu sendiri dari Riwayat chat."),
    ("settings.clear_downloads", "Hapus unduhan"),
    ("settings.clear_search", "Hapus pencarian"),
    ("settings.delete_account", "Hapus akun saya"),
    ("settings.download_wifi", "Wi-Fi"),
    ("settings.download_wifi_mobile", "Wi-Fi + data seluler"),
    ("settings.downloads_caption", "{size}; file yang Anda simpan"),
    ("settings.free_up_space", "Kosongkan ruang"),
    ("settings.live_account", "Akun aktif"),
    ("settings.manage_storage", "Kelola penyimpanan"),
    ("settings.manage_storage_caption", "Tinjau dan hapus item besar"),
    ("settings.media_auto_download", "Unduh media otomatis"),
    ("settings.media_auto_download_note", "Pilih kapan foto, pesan suara, dan poster video diunduh sendiri. Dokumen diunduh saat Anda menyimpannya. Perangkat ini tidak dapat membedakan Wi-Fi dari data seluler, jadi kedua pilihan yang mengizinkan akan mengunduh."),
    ("settings.media_documents", "Dokumen"),
    ("settings.media_photos", "Foto"),
    ("settings.media_videos", "Video"),
    ("settings.never", "Tidak pernah"),
    ("settings.no_downloaded_media", "Tidak ada media yang diunduh"),
    ("settings.no_downloaded_media_caption", "Media yang Anda simpan atau putar akan muncul di sini menurut chat."),
    ("settings.no_match", "Tidak ada pengaturan yang cocok dengan pencarian Anda."),
    ("settings.notifications", "Notifikasi"),
    ("settings.panel_account_sub", "Notifikasi keamanan, info akun"),
    ("settings.panel_advanced", "Lanjutan"),
    ("settings.panel_advanced_sub", "Renderer, kualitas, performa"),
    ("settings.panel_chats_sub", "Tema, pengaturan chat"),
    ("settings.panel_chats_sub_wallpaper", "Tema, wallpaper, pengaturan chat"),
    ("settings.panel_help", "Bantuan dan masukan"),
    ("settings.panel_help_sub", "Pusat Bantuan, hubungi kami, Kebijakan Privasi"),
    ("settings.panel_mood_hint", "Bagikan pemikiran"),
    ("settings.panel_notifications_sub", "Pesan, grup, suara"),
    ("settings.panel_privacy", "Privasi"),
    ("settings.panel_privacy_sub", "Kontak yang diblokir, pesan sementara"),
    ("settings.panel_profile", "Profil"),
    ("settings.panel_profile_sub", "Nama, foto profil, nama pengguna"),
    ("settings.panel_search", "Cari"),
    ("settings.panel_shortcuts", "Pintasan keyboard"),
    ("settings.panel_shortcuts_sub", "Tindakan cepat"),
    ("settings.panel_storage_sub", "Penggunaan jaringan, unduh otomatis"),
    ("settings.privacy", "Privasi"),
    ("settings.request_account_info", "Minta info akun"),
    ("settings.request_account_info_caption", "Buat laporan informasi akun Anda"),
    ("settings.save_failed", "Tidak dapat menyimpan pengaturan: {error}"),
    ("settings.security_notifications", "Notifikasi keamanan"),
    ("settings.security_notifications_caption", "Dapatkan notifikasi saat kode keamanan kontak berubah"),
    ("settings.security_notifications_unavailable", "whatNext belum dapat memantau perubahan kode keamanan, jadi notifikasi ini belum dapat diaktifkan di sini. WhatsApp di telepon Anda tetap melaporkannya."),
    ("settings.storage_cached_videos", "Video dalam cache"),
    ("settings.storage_data", "Penyimpanan dan data"),
    ("settings.storage_downloads", "Unduhan"),
    ("settings.storage_note", "Chat dan Lainnya menghitung akun ini di perangkat ini. Unduhan dan video dalam cache adalah folder bersama, jadi termasuk media yang disimpan dari akun lain di perangkat ini."),
    ("settings.storage_other", "Lainnya"),
    ("settings.storage_unavailable", "Penggunaan penyimpanan tidak tersedia"),
    ("settings.storage_unmeasured", "whatNext belum mengukur penyimpanannya."),
    ("settings.storage_used", "Penyimpanan terpakai"),
    ("settings.sync_paused", "Sinkronisasi dijeda"),
    ("settings.sync_paused_sub", "Sebagian chat belum selesai disinkronkan. Sinkronisasi lanjut saat koneksi kembali."),
    ("settings.two_step", "Verifikasi dua langkah"),
    ("settings.two_step_caption", "Tambahkan lapisan keamanan ekstra"),
    ("shell.action_add_account", "Tambah akun"),
    ("shell.action_add_to_cart", "Tambah ke keranjang"),
    ("shell.action_announcement_chat", "Chat pengumuman"),
    ("shell.action_business", "Tindakan bisnis"),
    ("shell.action_channel", "Tindakan saluran"),
    ("shell.action_channel_directory", "Direktori saluran"),
    ("shell.action_community", "Tindakan komunitas"),
    ("shell.action_connect_retry", "Coba sambungkan lagi"),
    ("shell.action_follow_channel", "Ikuti saluran"),
    ("shell.action_manage_storage", "Kelola penyimpanan"),
    ("shell.action_new_chat", "Tindakan chat baru"),
    ("shell.action_open_post_media", "Buka media postingan"),
    ("shell.action_payments", "Pembayaran"),
    ("shell.action_restart", "Mulai ulang"),
    ("shell.action_search", "Tindakan pencarian"),
    ("shell.action_share_profile", "Bagikan profil"),
    ("shell.action_status", "Tindakan status"),
    ("shell.action_switch_account", "Ganti akun"),
    ("shell.all_chats_archive_body", "{count} chat akan dipindahkan ke Diarsipkan. Anda dapat membatalkan arsip kapan saja."),
    ("shell.all_chats_archive_title", "Arsipkan semua chat?"),
    ("shell.all_chats_archiving", "Mengarsipkan"),
    ("shell.all_chats_clear_body", "Semua pesan di {count} chat akan dibersihkan. Chat tetap ada di daftar Anda."),
    ("shell.all_chats_clear_title", "Bersihkan semua chat?"),
    ("shell.all_chats_clearing", "Membersihkan"),
    ("shell.all_chats_delete_body", "{count} chat akan dihapus dari daftar chat Anda."),
    ("shell.all_chats_delete_title", "Hapus semua chat?"),
    ("shell.all_chats_deleting", "Menghapus"),
    ("shell.all_chats_progress", "{verb} {total} chat"),
    ("shell.all_chats_progress_error", "{verb} {accepted} dari {total} chat; {error}"),
    ("shell.all_chats_progress_partial", "{verb} {accepted} dari {total} chat"),
    ("shell.archive_all", "Arsipkan semua"),
    ("shell.block_body", "Kontak yang diblokir tidak akan bisa menelepon atau mengirimi Anda pesan lagi."),
    ("shell.block_title", "Blokir {name}?"),
    ("shell.broadcast_unavailable", "Daftar siaran tidak tersedia di perangkat tertaut"),
    ("shell.bug_bundle_export_failed", "Tidak dapat mengekspor bundel bug."),
    ("shell.bug_bundle_exported", "Bundel bug diekspor: {file}"),
    ("shell.call_link_copied", "Tautan panggilan disalin"),
    ("shell.camera_save_failed", "Tidak dapat menyimpan foto"),
    ("shell.channel_create_failed", "Gagal membuat saluran"),
    ("shell.channel_invite_unavailable", "Tautan undangan belum tersedia untuk saluran ini"),
    ("shell.channel_post_copied", "Postingan disalin"),
    ("shell.channel_report_unavailable", "Melaporkan saluran belum tersedia di klien ini."),
    ("shell.channel_save_failed", "Gagal menyimpan perubahan saluran"),
    ("shell.chat_archived", "Chat diarsipkan"),
    ("shell.chat_unarchived", "Arsip chat dibatalkan"),
    ("shell.chats_archived", "{count} chat diarsipkan"),
    ("shell.chats_unarchived", "Arsip {count} chat dibatalkan"),
    ("shell.clear_all", "Bersihkan semua"),
    ("shell.clear_downloads_body", "Media yang Anda simpan dari chat dihapus dari perangkat ini, termasuk media yang disimpan dari akun lain di sini. Pesan tetap ada di chatnya."),
    ("shell.clear_downloads_title", "Bersihkan unduhan?"),
    ("shell.clear_label", "Bersihkan"),
    ("shell.clear_media_body", "{size} dalam {files} file akan dihapus dari perangkat ini. Pesan tetap ada di chat."),
    ("shell.clear_media_title", "Bersihkan media dari {name}?"),
    ("shell.clear_videos_body", "Video yang Anda putar akan diunduh lagi saat diputar. Unduhan tersimpan dan pesan tetap ada."),
    ("shell.clear_videos_title", "Bersihkan video tersimpan?"),
    ("shell.cleared_media_files", "Membersihkan {files} file media dari {name}"),
    ("shell.cleared_storage", "Membersihkan {count} {what} ({freed})"),
    ("shell.cleared_storage_partial", "Membersihkan {count} {what} ({freed}); {failed} tidak dapat dihapus"),
    ("shell.community_create_failed", "Gagal membuat komunitas"),
    ("shell.community_invite_unchecked", "Tautan undangan itu tidak dapat diperiksa"),
    ("shell.community_join_failed", "Gagal bergabung lewat tautan"),
    ("shell.community_photo_failed", "Foto komunitas tidak dapat diatur."),
    ("shell.contact_add_no_chat", "Kontak yang dipilih belum memiliki chat untuk ditambahkan"),
    ("shell.contact_save_unavailable", "Menyimpan kontak belum tersedia di build ini"),
    ("shell.contact_unavailable", "Kontak itu tidak lagi tersedia."),
    ("shell.delete_all", "Hapus semua"),
    ("shell.delete_label_body", "Label ini akan dihapus."),
    ("shell.delete_label_title", "Hapus label?"),
    ("shell.delete_quick_reply_body", "Balasan cepat ini akan dihapus."),
    ("shell.delete_quick_reply_title", "Hapus balasan cepat?"),
    ("shell.error_details_copied", "Detail error disalin"),
    ("shell.event_unavailable", "Acara itu tidak lagi tersedia."),
    ("shell.exit_body", "Anda tidak akan menerima pesan dari grup ini lagi."),
    ("shell.exit_title", "Keluar dari {name}?"),
    ("shell.exited_group", "Anda keluar dari grup"),
    ("shell.file_read_failed", "Tidak dapat membaca file itu: {error}"),
    ("shell.file_unreadable", "File itu tidak dapat dibaca."),
    ("shell.focus_account", "Akun"),
    ("shell.focus_attach", "Lampirkan"),
    ("shell.focus_chat_info", "Info chat"),
    ("shell.focus_connect", "Sambungkan"),
    ("shell.focus_conversation", "Percakapan"),
    ("shell.focus_dialog", "Dialog"),
    ("shell.focus_media_viewer", "Penampil media"),
    ("shell.focus_menu", "Menu"),
    ("shell.focus_message", "Pesan"),
    ("shell.focus_panel", "Panel"),
    ("shell.focus_picker", "Pemilih"),
    ("shell.frame_failed", "Terjadi kesalahan saat menggambar jendela. Bagian lain whatNext tidak terpengaruh."),
    ("shell.frame_failed_body", "whatNext masih berjalan dan chat Anda aman. Coba gambar ulang jendelanya, atau mulai ulang whatNext bila ini terus terjadi."),
    ("shell.frame_failed_title", "Jendela tidak dapat digambar"),
    ("shell.frame_retry", "Coba lagi"),
    ("shell.gif_empty_file", "File GIF itu kosong"),
    ("shell.gif_read_failed", "Tidak dapat membaca file GIF: {error}"),
    ("shell.gif_unavailable", "GIF itu tidak lagi ada di perangkat ini"),
    ("shell.group_create_failed", "Gagal membuat grup"),
    ("shell.group_created", "Grup dibuat"),
    ("shell.hex_color_error", "Itu bukan warna heksadesimal. Gunakan enam digit, misalnya #7C3AED."),
    ("shell.image_unusable", "Gambar itu tidak dapat digunakan."),
    ("shell.invite_link_copied", "Tautan undangan disalin"),
    ("shell.label_gone", "Label itu tidak lagi ada"),
    ("shell.link_chat_locked", "Chat tersebut berada di folder terkunci; buka kunci folder terlebih dahulu."),
    ("shell.link_chat_missing", "Tautan tersebut mengarah ke chat yang tidak dimiliki akun ini."),
    ("shell.link_copied", "Tautan disalin"),
    ("shell.link_demo", "Tautan terbuka di klien live; demo tidak dapat mengikutinya."),
    ("shell.link_not_openable", "Tautan tersebut bukan tautan whatNext yang dapat dibuka oleh build ini."),
    ("shell.media_unavailable", "Media itu tidak lagi tersedia"),
    ("shell.messages_deleted", "{deleted} pesan dihapus"),
    ("shell.missed_call", "Panggilan tak terjawab"),
    ("shell.missed_call_from", "Panggilan tak terjawab dari {title}"),
    ("shell.no_active_call", "Tidak ada panggilan aktif"),
    ("shell.no_chats_archive", "Tidak ada chat untuk diarsipkan"),
    ("shell.no_chats_clear", "Tidak ada chat untuk dibersihkan"),
    ("shell.no_chats_delete", "Tidak ada chat untuk dihapus"),
    ("shell.nothing_to_clear", "Tidak ada yang perlu dibersihkan"),
    ("shell.notifications_muted", "Notifikasi dibisukan"),
    ("shell.notifications_unmuted", "Notifikasi dibunyikan"),
    ("shell.own_business_profile", "Ini profil bisnis Anda sendiri"),
    ("shell.passkey_check_failed", "pemeriksaan passkey tidak dapat dimulai"),
    ("shell.passkey_check_stopped", "pemeriksaan passkey berhenti tiba-tiba"),
    ("shell.payments_unavailable", "Pembayaran tidak tersedia di build ini"),
    ("shell.phone_copied", "Nomor telepon disalin"),
    ("shell.pin_limit", "Anda dapat menyematkan hingga {count} chat"),
    ("shell.place_search_failed", "Pencarian tempat gagal. Periksa koneksi Anda."),
    ("shell.profile_save_failed", "Gagal menyimpan profil Anda."),
    ("shell.profile_saving_progress", "Penyimpanan profil Anda sedang berjalan"),
    ("shell.recording_cancel", "Batalkan perekaman"),
    ("shell.recording_pause", "Jeda perekaman"),
    ("shell.recording_resume", "Lanjutkan perekaman"),
    ("shell.recording_send", "Kirim pesan suara"),
    ("shell.recording_slide_cancel", "Geser untuk membatalkan"),
    ("shell.remove_group_photo_title", "Hapus foto grup?"),
    ("shell.remove_member_title", "Keluarkan {name} dari {group}?"),
    ("shell.report_body", "Pesan terakhir dari chat ini akan diteruskan untuk ditinjau."),
    ("shell.report_title", "Laporkan {name}?"),
    ("shell.saved_to", "Disimpan ke {path}"),
    ("shell.select_chat_first", "Pilih chat terlebih dahulu"),
    ("shell.settings_account_info_unavailable", "Meminta info akun belum tersedia di whatNext. Gunakan WhatsApp di telepon Anda untuk meminta laporan akun."),
    ("shell.settings_action_unavailable", "Tindakan pengaturan itu belum tersedia di build ini."),
    ("shell.settings_backup_unavailable", "Cadangan chat belum tersedia di whatNext. Chat Anda tetap berada di arsip terenkripsi di perangkat ini."),
    ("shell.settings_change_number_unavailable", "Mengganti nomor belum tersedia di whatNext. Gunakan WhatsApp di telepon Anda untuk mengganti nomor."),
    ("shell.settings_delete_account_unavailable", "Menghapus akun belum tersedia di whatNext. Gunakan WhatsApp di telepon Anda bila ingin menghapus akun."),
    ("shell.settings_export_unavailable", "Mengekspor chat belum tersedia di whatNext."),
    ("shell.settings_two_step_unavailable", "Verifikasi dua langkah belum dapat dikelola di whatNext. Gunakan WhatsApp di telepon Anda untuk mengaktifkannya atau mengganti PIN."),
    ("shell.status_unavailable", "Status itu tidak lagi tersedia."),
    ("shell.sticker_error", "Stiker: {error}"),
    ("shell.sticker_not_image", "Tidak dapat menggunakan {name}: file itu bukan gambar"),
    ("shell.sticker_not_readable", "bukan gambar yang dapat dibaca: {error}"),
    ("shell.sticker_read_failed", "Tidak dapat membaca file stiker: {error}"),
    ("shell.sticker_unavailable", "Stiker itu tidak lagi ada di perangkat ini"),
    ("shell.storage_cached_videos", "video tersimpan"),
    ("shell.storage_downloads", "unduhan"),
    ("shell.storage_freed", "{freed} akan dibebaskan. {body}"),
    ("shell.storage_unavailable", "Kelola penyimpanan tidak tersedia tanpa folder akun tertaut."),
    ("shell.test_notification", "Ini notifikasi uji dari whatNext."),
    ("shell.tray_open", "Buka whatNext"),
    ("shell.tray_quit", "Keluar"),
    ("shell.turn_on_app_lock", "Aktifkan kunci aplikasi di Pengaturan terlebih dahulu"),
    ("shell.unavailable_action", "{what} belum tersedia di build ini"),
    ("shell.unblock_body", "Kontak ini akan bisa menelepon dan mengirimi Anda pesan lagi."),
    ("shell.unblock_title", "Buka blokir {name}?"),
    ("shell.update_in_progress", "Pembaruan sedang berjalan"),
    ("shell.view_once_opens_chat", "Media sekali lihat dibuka di chatnya"),
    ("shell.view_once_voice", "Pesan suara sekali dengar. Demi privasi Anda, pesan ini hanya dibuka di telepon Anda."),
    ("shell.webp_encode_failed", "Gagal mengenkode WebP: {error}"),
    ("shortcuts.archive", "Arsipkan chat"),
    ("shortcuts.attach", "Lampirkan"),
    ("shortcuts.attach_options", "Buka opsi lampiran"),
    ("shortcuts.block", "Blokir chat"),
    ("shortcuts.call_camera", "Alihkan kamera"),
    ("shortcuts.call_camera_label", "Kamera panggilan"),
    ("shortcuts.call_end", "Akhiri panggilan"),
    ("shortcuts.call_hand", "Angkat tangan"),
    ("shortcuts.call_mute", "Bisukan/bunyikan"),
    ("shortcuts.call_mute_label", "Bisukan panggilan"),
    ("shortcuts.calls", "Panggilan"),
    ("shortcuts.chat_info", "Buka info chat"),
    ("shortcuts.chat_info_label", "Info chat"),
    ("shortcuts.close_chat", "Tutup chat"),
    ("shortcuts.edit_last", "Edit pesan terakhir"),
    ("shortcuts.edit_last_label", "Edit pesan terakhir"),
    ("shortcuts.emoji_panel", "Panel emoji"),
    ("shortcuts.mark_unread", "Tandai sebagai belum dibaca"),
    ("shortcuts.mute", "Bisukan"),
    ("shortcuts.mute_chat", "Bisukan chat"),
    ("shortcuts.new_chat", "Chat baru"),
    ("shortcuts.new_group", "Grup baru"),
    ("shortcuts.next_chat", "Chat berikutnya"),
    ("shortcuts.ok", "OKE"),
    ("shortcuts.open_settings", "Pengaturan"),
    ("shortcuts.pin", "Sematkan chat"),
    ("shortcuts.prev_chat", "Chat sebelumnya"),
    ("shortcuts.prev_chat_label", "Chat sebelumnya"),
    ("shortcuts.profile_about", "Profil dan Info"),
    ("shortcuts.profile_about_label", "Profil dan info"),
    ("shortcuts.search", "Cari"),
    ("shortcuts.search_chat", "Cari chat"),
    ("shortcuts.search_in_chat", "Cari di chat"),
    ("shortcuts.search_in_chat_label", "Cari di chat"),
    ("shortcuts.send_ptt", "Kirim PTT"),
    ("shortcuts.send_voice", "Kirim pesan suara"),
    ("shortcuts.sticker_panel", "Panel stiker"),
    ("shortcuts.title", "Pintasan keyboard"),
    ("shortcuts.voice_speed_down", "Turunkan kecepatan suara"),
    ("shortcuts.voice_speed_down_label", "Turunkan kecepatan suara"),
    ("shortcuts.voice_speed_up", "Naikkan kecepatan suara"),
    ("shortcuts.voice_speed_up_label", "Naikkan kecepatan suara"),
    ("starred.empty", "Belum ada yang dibintangi"),
    ("starred.empty_caption", "Bintangi pesan dan pesan itu akan muncul di sini."),
    ("starred.kind_audio", "Audio"),
    ("starred.kind_document", "Dokumen"),
    ("starred.kind_event", "Acara"),
    ("starred.kind_photo", "Foto"),
    ("starred.kind_poll", "Jajak pendapat"),
    ("starred.kind_sticker", "Stiker"),
    ("starred.kind_video", "Video"),
    ("starred.kind_voice", "Pesan suara"),
    ("stickers.in_favorites", "Di favorit"),
    ("stickers.pack_count", "{count} stiker"),
    ("stickers.sticker", "Stiker"),
    ("time.month_1", "Januari"),
    ("time.month_10", "Oktober"),
    ("time.month_11", "November"),
    ("time.month_12", "Desember"),
    ("time.month_2", "Februari"),
    ("time.month_3", "Maret"),
    ("time.month_4", "April"),
    ("time.month_5", "Mei"),
    ("time.month_6", "Juni"),
    ("time.month_7", "Juli"),
    ("time.month_8", "Agustus"),
    ("time.month_9", "September"),
    ("time.today", "Hari ini"),
    ("time.weekday_0", "Minggu"),
    ("time.weekday_1", "Senin"),
    ("time.weekday_2", "Selasa"),
    ("time.weekday_3", "Rabu"),
    ("time.weekday_4", "Kamis"),
    ("time.weekday_5", "Jumat"),
    ("time.weekday_6", "Sabtu"),
    ("time.yesterday", "Kemarin"),
    ("tray.hide_failed_body", "Jendela tetap terlihat saat whatNext mencoba berpindah ke baki, jadi menutup jendela sekarang keluar dari whatNext."),
    ("tray.hide_failed_title", "whatNext tidak dapat bersembunyi di baki pada desktop ini"),
    ("tray.still_running_body", "whatNext berpindah ke baki sistem. Buka lagi dari ikon baki, atau keluar dari menu ikon baki."),
    ("tray.still_running_title", "whatNext masih berjalan"),
    ("updates.add_prompt", "Klik untuk membuat pembaruan status"),
    ("updates.add_status", "Tambah status"),
    ("updates.audience", "Audiens"),
    ("updates.caption_hint", "Tambahkan keterangan"),
    ("updates.composer_hint", "Ketik status"),
    ("updates.composer_title", "Status baru"),
    ("updates.delete", "Hapus status"),
    ("updates.empty", "Belum ada pembaruan status"),
    ("updates.empty_caption", "Pembaruan status dari kontak Anda akan muncul di sini."),
    ("updates.hide", "Sembunyikan"),
    ("updates.menu", "Menu status"),
    ("updates.mute", "Bisukan pembaruan status"),
    ("updates.my_status", "Status saya"),
    ("updates.no_viewers", "Belum ada yang melihat"),
    ("updates.privacy_none", "Belum ada kontak"),
    ("updates.recent", "Pembaruan terkini"),
    ("updates.reply_hint", "Balas status ini"),
    ("updates.search", "Cari"),
    ("updates.search_hint", "Cari…"),
    ("updates.show", "Tampilkan"),
    ("updates.status_privacy", "Privasi status"),
    ("updates.surface_title", "Pembaruan"),
    ("updates.title", "Status"),
    ("updates.unmute", "Bunyikan pembaruan status"),
    ("updates.viewed", "Pembaruan yang telah dilihat"),
    ("updates.viewed_by", "Dilihat oleh"),
    ("video.demo_unavailable", "Video tidak dapat diputar dalam mode uji."),
    ("video.view_once_not_loaded", "Video itu tidak dapat dimuat, jadi belum terpakai. Anda dapat mencoba membukanya lagi nanti."),
    ("view_once.label", "Sekali lihat"),
    (
        "view_once.photo",
        "Foto lihat sekali. Demi privasi Anda, foto ini hanya terbuka di telepon Anda.",
    ),
    (
        "view_once.video",
        "Video lihat sekali. Demi privasi Anda, video ini hanya terbuka di telepon Anda.",
    ),
    (
        "view_once.voice",
        "Pesan suara lihat sekali. Demi privasi Anda, pesan ini hanya terbuka di telepon Anda.",
    ),
    ("viewer.next", "Berikutnya"),
    ("viewer.photo_failed", "Foto ini tidak dapat dimuat."),
    ("viewer.position", "{date} · {position} dari {total}"),
    ("viewer.previous", "Sebelumnya"),
    ("viewer.reset_zoom", "Atur ulang zoom"),
    ("viewer.video_failed", "Video ini tidak dapat dimuat."),
    ("viewer.you", "Anda"),
    ("voice.decode_failed", "Pesan suara tersebut tidak dapat didekode."),
    ("voice.demo_unavailable", "Pesan suara tidak dapat diputar dalam mode uji."),
    ("voice.encode_failed", "Pesan suara tersebut tidak dapat diselesaikan."),
    ("voice.microphone_format_unsupported", "Format audio mikrofon tersebut tidak didukung."),
    ("voice.microphone_unavailable", "Mikrofon tidak tersedia. Periksa izin mikrofon lalu coba lagi."),
    ("voice.no_audio", "Pesan suara tersebut tidak memiliki audio."),
    ("voice.no_microphone", "Mikrofon tidak ditemukan."),
    ("voice.not_playable_format", "Pesan suara tersebut tidak dalam format yang dapat diputar whatNext."),
    ("voice.nothing_recorded", "Tidak ada yang terekam."),
    ("voice.output_not_found", "Perangkat keluaran audio tidak ditemukan."),
    ("voice.output_unavailable", "Keluaran audio tidak tersedia. Periksa perangkat keluaran lalu coba lagi."),
    ("voice.output_unsupported", "Format keluaran audio itu tidak didukung."),
    ("voice.pause_recording", "Jeda perekaman"),
    ("voice.playback_start_failed", "Pemutaran tidak dapat dimulai."),
    ("voice.playback_stopped", "Pemutaran berhenti sebelum dimulai."),
    ("voice.record_label", "Pesan suara"),
    ("voice.recorder_start_failed", "Tidak dapat memulai perekam."),
    ("voice.resume_recording", "Lanjutkan perekaman"),
    ("voice.speed_label", "Kecepatan pemutaran"),
    ("voice.too_long", "Pesan suara tersebut terlalu panjang untuk diputar."),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(value: &str) -> Vec<&str> {
        let mut found = Vec::new();
        let mut rest = value;
        while let Some(open) = rest.find('{') {
            let Some(close) = rest[open..].find('}') else { break };
            found.push(&rest[open..=open + close]);
            rest = &rest[open + close + 1..];
        }
        found.sort_unstable();
        found
    }

    #[test]
    fn tables_are_sorted_unique_and_key_identical() {
        // Sorted order is what the binary search stands on, a
        // duplicate key would shadow silently, and a key in
        // only one table would render English (or a raw key)
        // on an Indonesian surface.
        for table in [EN, ID] {
            assert_eq!(table.len(), 1829, "central catalog key count");
            for pair in table.windows(2) {
                assert!(pair[0].0 < pair[1].0, "unsorted or duplicate key {}", pair[1].0);
            }
        }
        let en_keys: Vec<&str> = EN.iter().map(|(key, _)| *key).collect();
        let id_keys: Vec<&str> = ID.iter().map(|(key, _)| *key).collect();
        assert_eq!(en_keys, id_keys, "en/id key parity");
    }

    #[test]
    fn module_tables_are_disjoint_and_complete_the_catalog() {
        // The central catalog plus the four module tables
        // carry every egui key (1482) and the GPUI-only keys
        // (573), with no key in two tables: a duplicate would
        // let the copies drift apart, which is how the status
        // table kept English values on its Indonesian side.
        type Table = &'static [(&'static str, &'static str)];
        let modules: [(&str, Table, Table); 4] = [
            ("calls", crate::calls::EN, crate::calls::ID),
            ("channels", crate::channels::EN, crate::channels::ID),
            ("communities", crate::communities::EN, crate::communities::ID),
            ("status", crate::status::EN, crate::status::ID),
        ];
        let mut seen: Vec<&str> = EN.iter().map(|(key, _)| *key).collect();
        for (name, en, id) in modules {
            let en_keys: Vec<&str> = en.iter().map(|(key, _)| *key).collect();
            let id_keys: Vec<&str> = id.iter().map(|(key, _)| *key).collect();
            assert_eq!(en_keys, id_keys, "{name} en/id key parity");
            for key in en_keys {
                assert!(!seen.contains(&key), "{key} lives in two tables");
                seen.push(key);
            }
        }
        assert_eq!(seen.len(), 2056, "1482 egui keys plus 574 GPUI-only");
    }

    #[test]
    fn completed_groups_resolve_in_both_locales() {
        // Two keys per group the completion copied in,
        // every key here one that entered the catalog with
        // that completion, pinned with the locale files'
        // wording in both locales as a readable sample; the
        // full lock over every copied key is
        // `catalog_values_match_the_locale_files` below.
        // Keys the catalog already carried, and GPUI-only
        // keys with no locale-file wording to pin against,
        // stay out of this sample.
        // The editor keys stand for surfaces GPUI has not
        // painted yet; the catalog carries them ahead of
        // the paint.
        for (key, en, id) in [
            ("about_page.dialog_title_checking", "Checking for updates", "Memeriksa pembaruan"),
            ("about_page.dialog_current_version", "Current version", "Versi saat ini"),
            ("attach.camera_take_photo", "Take photo", "Ambil foto"),
            ("attach.drop_hint", "Drop files to send", "Lepaskan file untuk mengirim"),
            ("bug_center.empty", "No errors yet", "Belum ada error"),
            ("bug_center.area_calls", "Calls", "Panggilan"),
            ("business.hours", "Opening hours", "Jam buka"),
            ("business.add_hours", "Add opening hours", "Tambah jam buka"),
            ("connect.title", "Scan to log in", "Pindai untuk masuk"),
            (
                "connect.code_expired",
                "That pairing code expired. Request a new one.",
                "Kode penautan itu kedaluwarsa. Minta yang baru.",
            ),
            ("conversation.editing_message", "Editing message", "Mengedit pesan"),
            ("conversation.select_messages", "Select messages", "Pilih pesan"),
            ("editor.title", "Edit photo", "Edit foto"),
            ("editor.apply", "Apply", "Terapkan"),
            ("empty.chats_invite", "Invite friends", "Undang teman"),
            ("empty.channels_title", "Your channels", "Saluran Anda"),
            ("nav.bug_center", "Bug center", "Pusat bug"),
            ("nav.update", "Update", "Perbarui"),
            ("notice.creating_poll", "Creating poll…", "Membuat jajak pendapat…"),
            ("notice.group_created", "Group created.", "Grup dibuat."),
            ("profile.add_to_list", "Add to list", "Tambah ke daftar"),
            ("profile.community", "Community", "Komunitas"),
            ("voice.record_label", "Voice message", "Pesan suara"),
            (
                "voice.decode_failed",
                "That voice note could not be decoded.",
                "Pesan suara tersebut tidak dapat didekode.",
            ),
        ] {
            assert_eq!(t(key, Locale::En), en, "{key}");
            assert_eq!(t(key, Locale::Id), id, "{key}");
        }
    }

    #[test]
    fn module_tables_carry_their_own_wording() {
        // The disjoint test pins where module keys live;
        // these pins hold what they say, two keys per
        // table in both locales, so a value swapped or
        // left in English on the Indonesian side fails
        // here instead of painting. The wording pinned is
        // each table's own: not every module key came from
        // the egui locale files (`calls.clear_history` and
        // `channels.post_hint` are GPUI-only), so these
        // pins claim no locale-file provenance.
        fn check(resolve: fn(&str, Locale) -> &str, rows: &[(&str, &str, &str)]) {
            for (key, en, id) in rows {
                assert_eq!(resolve(key, Locale::En), *en, "{key}");
                assert_eq!(resolve(key, Locale::Id), *id, "{key}");
            }
        }
        check(
            crate::calls::s,
            &[
                ("call.incoming_voice", "Incoming voice call", "Panggilan suara masuk"),
                ("calls.clear_history", "Delete call history?", "Hapus riwayat panggilan?"),
            ],
        );
        check(
            crate::channels::s,
            &[
                ("channels.admin_title", "Channel admins", "Admin saluran"),
                ("channels.post_hint", "Post an update", "Kirim pembaruan"),
            ],
        );
        check(
            crate::communities::s,
            &[
                ("community.add_group", "Add group", "Tambah grup"),
                ("community.read_more", "Read more", "Baca selengkapnya"),
            ],
        );
        check(
            crate::status::s,
            &[
                ("updates.reply_send", "Send reply", "Kirim balasan"),
                ("updates.selected_count", "{count} selected", "{count} dipilih"),
            ],
        );
    }

    #[test]
    fn every_value_is_real_copy_with_matching_placeholders() {
        // All five tables, not the central one alone: an
        // emptied value or a dropped placeholder in a module
        // table fails here too.
        for (name, en_table, id_table) in all_tables() {
            for ((key, en), (_, id)) in en_table.iter().copied().zip(id_table.iter().copied()) {
                for value in [en, id] {
                    assert!(!value.is_empty(), "{name} {key} is empty");
                    assert_ne!(value, key, "{name} {key} resolves to itself");
                }
                assert_eq!(
                    placeholders(en),
                    placeholders(id),
                    "placeholder mismatch for {name} {key}: en {en:?} vs id {id:?}"
                );
            }
        }
    }

    #[test]
    fn core_surface_keys_resolve_in_both_locales() {
        // The strings the first GPUI surfaces draw by name: a
        // missing entry would render the raw key as the label.
        const CORE: &[&str] = &[
            "nav.chats",
            "updates.title",
            "nav.channels",
            "nav.communities",
            "nav.calls",
            "nav.settings",
            "nav.archived",
            "chats.search_hint",
            "chats.new_chat",
            "conversation.type_message",
            "presence.online",
            "chats.typing",
            "conversation.blocked_note",
            "settings.privacy",
            "privacy.blocked",
            "profile.message",
            "search.no_results",
            "connect.status_connecting",
            "chats.archived_empty",
        ];
        for key in CORE {
            for locale in Locale::ALL {
                let value = try_t(key, locale).unwrap_or_else(|| panic!("{key} missing"));
                assert_eq!(t(key, locale), value, "{key} does not resolve via t");
            }
        }
        // And the Indonesian side is Indonesian, not a copy of
        // the English (cognates like "Status" aside).
        assert_eq!(t("nav.chats", Locale::En), "Chats");
        assert_eq!(t("nav.chats", Locale::Id), "Chat");
        assert_eq!(t("nav.settings", Locale::Id), "Pengaturan");
        assert_eq!(t("settings.privacy", Locale::Id), "Privasi");
        assert_eq!(t("chats.new_chat", Locale::Id), "Obrolan baru");
        assert_eq!(t("updates.title", Locale::Id), "Status");
        assert_eq!(t("presence.online", Locale::Id), "online");
    }

    #[test]
    fn unknown_keys_surface_as_themselves() {
        assert_eq!(t("no.such.key", Locale::En), "no.such.key");
        assert_eq!(t("no.such.key", Locale::Id), "no.such.key");
        assert_eq!(try_t("no.such.key", Locale::Id), None);
    }

    #[test]
    fn locale_codes_parse_to_shipped_locales() {
        assert_eq!(Locale::from_code("id"), Some(Locale::Id));
        assert_eq!(Locale::from_code("id_ID.UTF-8"), Some(Locale::Id));
        assert_eq!(Locale::from_code("id-ID"), Some(Locale::Id));
        assert_eq!(Locale::from_code("in_ID"), Some(Locale::Id));
        assert_eq!(Locale::from_code("EN-us"), Some(Locale::En));
        assert_eq!(Locale::from_code("  en_GB.UTF-8  "), Some(Locale::En));
        assert_eq!(Locale::from_code("fr_FR.UTF-8"), None);
        assert_eq!(locale_from_conf("LANG=id_ID.UTF-8\n"), Some(Locale::Id));
        assert_eq!(
            locale_from_conf("LC_TIME=\"en_US.UTF-8\"\nLANG=\"id_ID.UTF-8\"\n"),
            Some(Locale::Id)
        );
        assert_eq!(locale_from_conf("LANG=C.UTF-8\n"), None);
        assert_eq!(Locale::from_code("C.UTF-8"), None);
        assert_eq!(Locale::from_code(""), None);
        for locale in Locale::ALL {
            assert_eq!(Locale::from_code(locale.code()), Some(locale));
        }
        assert_eq!(Locale::default(), Locale::En);
    }

    #[test]
    fn tf_fills_placeholders_in_one_pass() {
        assert_eq!(
            tf("chats.typing_named", Locale::En, &[("name", "Citra")]),
            "Citra is typing..."
        );
        assert_eq!(
            tf("chats.typing_named", Locale::Id, &[("name", "Citra")]),
            "Citra sedang mengetik..."
        );
        // A value carrying another placeholder's text stays
        // verbatim; an unsupplied placeholder is left standing.
        assert_eq!(
            tf("presence.last_seen_date", Locale::En, &[("date", "{time}"), ("time", "09:41")]),
            "last seen {time} at 09:41"
        );
        assert_eq!(tf("presence.last_seen_today", Locale::En, &[]), "last seen today at {time}");
    }

    #[test]
    fn plural_picks_one_versus_rest_in_both_locales() {
        for (one, many) in [
            ("nav.badge_unread_one", "nav.badge_unread"),
            ("labels.chat_count_one", "labels.chat_count_many"),
            ("channels.followers_one", "channels.followers"),
            ("message.page_one", "message.pages"),
        ] {
            assert_eq!(plural(one, many, 1, Locale::En), t(one, Locale::En));
            assert_eq!(plural(one, many, 1, Locale::Id), t(one, Locale::Id));
            for count in [0, 2, 47] {
                for locale in Locale::ALL {
                    let rendered = plural(one, many, count, locale);
                    assert!(rendered.contains(&count.to_string()), "{many}: {rendered}");
                    assert!(!rendered.contains("{count}"), "{many}: {rendered}");
                }
            }
        }
        assert_eq!(
            plural("nav.badge_unread_one", "nav.badge_unread", 1, Locale::Id),
            "1 pesan belum dibaca"
        );
        assert_eq!(
            plural("nav.badge_unread_one", "nav.badge_unread", 3, Locale::Id),
            "3 pesan belum dibaca"
        );
        assert_eq!(
            plural("channels.followers_one", "channels.followers", 2, Locale::En),
            "2 followers"
        );
    }

    #[test]
    fn month_and_weekday_names_cover_their_ranges() {
        for month in 1..=12 {
            for locale in Locale::ALL {
                assert!(!month_name(locale, month).is_empty(), "month {month}");
            }
        }
        for weekday in 0..=6 {
            for locale in Locale::ALL {
                assert!(!weekday_name(locale, weekday).is_empty(), "weekday {weekday}");
            }
        }
        assert_eq!(month_name(Locale::Id, 1), "Januari");
        assert_eq!(weekday_name(Locale::Id, 0), "Minggu");
        assert_eq!(month_name(Locale::En, 0), "");
        assert_eq!(month_name(Locale::En, 13), "");
        assert_eq!(weekday_name(Locale::En, 7), "");
        assert_eq!(weekday_name(Locale::En, u32::MAX), "");
    }

    type Table = &'static [(&'static str, &'static str)];

    /// Every GPUI string table, central first: the one list
    /// the value guards below iterate, so a module table
    /// cannot stand outside them.
    fn all_tables() -> [(&'static str, Table, Table); 5] {
        [
            ("central", EN, ID),
            ("calls", crate::calls::EN, crate::calls::ID),
            ("channels", crate::channels::EN, crate::channels::ID),
            ("communities", crate::communities::EN, crate::communities::ID),
            ("status", crate::status::EN, crate::status::ID),
        ]
    }

    /// One locale file's key-to-value rows. The files are
    /// flat `"key" = "value"` lines under comments; values
    /// carry TOML basic-string escapes, undone here.
    fn locale_rows(text: &str) -> Vec<(String, String)> {
        fn unescape(raw: &str) -> String {
            let mut out = String::with_capacity(raw.len());
            let mut chars = raw.chars();
            while let Some(ch) = chars.next() {
                if ch != '\\' {
                    out.push(ch);
                    continue;
                }
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('u') => {
                        let hex: String = chars.by_ref().take(4).collect();
                        let code = u32::from_str_radix(&hex, 16).expect("locale \\u escape");
                        out.push(char::from_u32(code).expect("locale \\u scalar"));
                    }
                    other => panic!("locale escape {other:?}"),
                }
            }
            out
        }
        text.lines()
            .filter_map(|line| line.trim().strip_prefix('"'))
            .filter_map(|line| line.split_once("\" = \""))
            .map(|(key, value)| {
                let value = value.strip_suffix('"').expect("locale value closes");
                (key.to_owned(), unescape(value))
            })
            .collect()
    }

    #[test]
    fn catalog_values_match_the_locale_files() {
        // The full value lock, not a sample: every one of
        // the 1482 egui keys resolves in exactly one GPUI
        // table with the locale files' English and
        // Indonesian verbatim, so editing, emptying,
        // placeholder-dropping or swapping any copied value
        // on either side fails here naming the key. The
        // four documented deviations (module note) are
        // pinned to their exact GPUI wording instead.
        const DEVIATIONS: &[(&str, &str, &str)] = &[
            (
                "advanced_page.renderer_note",
                "This build paints with GPUI on the GPU. There is no renderer choice to make here.",
                "Build ini menampilkan antarmuka dengan GPUI di GPU. Tidak ada pilihan renderer di sini.",
            ),
            ("app_lock.delete_digit", "Delete digit", "Hapus angka"),
            ("app_lock.digit", "Digit {digit}", "Angka {digit}"),
            ("profile.my_change_photo", "Change profile photo", "Ganti foto profil"),
        ];
        let en_files = [
            include_str!("../../app/locales/calls.toml"),
            include_str!("../../app/locales/chatlist.toml"),
            include_str!("../../app/locales/common.toml"),
            include_str!("../../app/locales/conversation.toml"),
            include_str!("../../app/locales/panels.toml"),
            include_str!("../../app/locales/settings.toml"),
            include_str!("../../app/locales/shell.toml"),
        ];
        let id_files = [
            include_str!("../../app/locales/id/calls.toml"),
            include_str!("../../app/locales/id/chatlist.toml"),
            include_str!("../../app/locales/id/common.toml"),
            include_str!("../../app/locales/id/conversation.toml"),
            include_str!("../../app/locales/id/panels.toml"),
            include_str!("../../app/locales/id/settings.toml"),
            include_str!("../../app/locales/id/shell.toml"),
        ];
        let mut egui: Vec<(String, String, String)> = Vec::new();
        for (en_text, id_text) in en_files.iter().zip(id_files.iter()) {
            // Row order differs between the twins; pair by
            // key, not by position.
            let mut en_rows = locale_rows(en_text);
            let mut id_rows = locale_rows(id_text);
            en_rows.sort();
            id_rows.sort();
            assert_eq!(en_rows.len(), id_rows.len(), "locale file pair row count");
            for ((key, en), (id_key, id)) in en_rows.into_iter().zip(id_rows) {
                assert_eq!(key, id_key, "locale file pair key order");
                egui.push((key, en, id));
            }
        }
        assert_eq!(egui.len(), 1482, "egui catalog key count");
        let tables = all_tables();
        let resolve = |key: &str| -> Option<(&str, &str)> {
            tables.iter().find_map(|(_, en, id)| {
                let en_value = en.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)?;
                let id_value = id.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)?;
                Some((en_value, id_value))
            })
        };
        for (key, en, id) in &egui {
            let (gpui_en, gpui_id) =
                resolve(key).unwrap_or_else(|| panic!("{key} resolves in no GPUI table"));
            match DEVIATIONS.iter().find(|(k, _, _)| k == key) {
                Some((_, want_en, want_id)) => {
                    assert_eq!((gpui_en, gpui_id), (*want_en, *want_id), "{key} deviation");
                }
                None => {
                    assert_eq!(gpui_en, en, "{key} english drifted from the locale file");
                    assert_eq!(gpui_id, id, "{key} indonesian drifted from the locale file");
                }
            }
        }
    }

    /// Whether a literal is shaped like a catalog key:
    /// dot-separated segments, each starting with a
    /// lowercase letter. Every catalog key has this shape;
    /// filenames and domains share it, which the dynamic
    /// inventory below allowlists by exact count per file.
    /// Direct lookup arguments are not filtered by this:
    /// a dotless or escaped key named at a lookup is
    /// asserted against the table like any other.
    fn key_shaped(key: &str) -> bool {
        key.contains('.')
            && key.split('.').all(|segment| {
                segment.starts_with(|c: char| c.is_ascii_lowercase())
                    && segment
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            })
    }

    /// The width of the char literal opening at `at`
    /// (a quote byte), when one stands there; lifetimes
    /// never match the shape.
    fn char_width(source: &str, at: usize) -> Option<usize> {
        let rest = &source[at + 1..];
        let width = if let Some(escape) = rest.strip_prefix('\\') {
            if let Some(hex) = escape.strip_prefix("u{") {
                hex.find('}').map(|end| end + 4)
            } else if escape.starts_with('x') {
                Some(4)
            } else {
                escape.chars().next().map(|c| c.len_utf8() + 1)
            }
        } else {
            rest.chars().next().map(char::len_utf8)
        };
        match width {
            Some(width) if rest[width..].starts_with('\'') => Some(width + 2),
            _ => None,
        }
    }

    /// The source with every comment blanked to spaces
    /// (newlines kept), so a lookup shape inside a comment
    /// neither counts nor truncates an argument list.
    /// String and raw-string contents stand.
    fn blank_comments(source: &str) -> String {
        let bytes = source.as_bytes();
        let mut out = source.as_bytes().to_vec();
        let mut at = 0;
        while at < bytes.len() {
            if source[at..].starts_with("//") {
                let end = source[at..].find('\n').map_or(bytes.len(), |end| at + end);
                out[at..end].fill(b' ');
                at = end;
            } else if source[at..].starts_with("/*") {
                let mut depth = 1;
                let mut end = at + 2;
                while end < bytes.len() && depth > 0 {
                    if source[end..].starts_with("/*") {
                        depth += 1;
                        end += 2;
                    } else if source[end..].starts_with("*/") {
                        depth -= 1;
                        end += 2;
                    } else {
                        end += 1;
                    }
                }
                for byte in &mut out[at..end] {
                    if *byte != b'\n' {
                        *byte = b' ';
                    }
                }
                at = end;
            } else if bytes[at] == b'\'' && char_width(source, at).is_some() {
                at += char_width(source, at).expect("checked above");
            } else if bytes[at] == b'"' {
                at = literal_value_at(source, at).map_or(bytes.len(), |(_, next)| next);
            } else if bytes[at] == b'r'
                && (at == 0 || !(bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_'))
                && literal_value_at(source, at).is_some_and(|(_, next)| {
                    source[at..next].starts_with("r#") || source[at..].starts_with("r\"")
                })
            {
                at = literal_value_at(source, at).expect("checked above").1;
            } else {
                at += source[at..].chars().next().map_or(1, char::len_utf8);
            }
        }
        String::from_utf8(out).expect("blanking keeps utf8")
    }

    /// The value of a normal string literal body, escapes
    /// resolved, so a key spelled with an escape for its
    /// dot reads as the key it names.
    fn unescape(body: &str) -> String {
        let mut out = String::with_capacity(body.len());
        let mut chars = body.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('0') => out.push('\0'),
                Some('x') => {
                    let hex: String = chars.by_ref().take(2).collect();
                    if let Ok(value) = u8::from_str_radix(&hex, 16) {
                        out.push(char::from(value));
                    }
                }
                Some('u') => {
                    let hex: String = chars
                        .by_ref()
                        .skip_while(|c| *c == '{')
                        .take_while(|c| *c != '}')
                        .filter(|c| *c != '_')
                        .collect();
                    if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                        out.push(c);
                    }
                }
                Some('\n') => {
                    // A line continuation eats the indent.
                    while chars.clone().next().is_some_and(|c| c.is_whitespace()) {
                        chars.next();
                    }
                }
                Some(other) => out.push(other),
                None => {}
            }
        }
        out
    }

    /// The string literal at `at` (after skipping
    /// whitespace), normal or raw, unescaped, with the
    /// index just past it. `None` when the next token is
    /// not a literal, as with a variable key.
    fn literal_value_at(source: &str, at: usize) -> Option<(String, usize)> {
        let rest = source[at..].trim_start();
        let base = source.len() - rest.len();
        if let Some(raw) = rest.strip_prefix('r') {
            let hashes = raw.bytes().take_while(|b| *b == b'#').count();
            if let Some(body) = raw[hashes..].strip_prefix('"') {
                let close = format!("\"{}", "#".repeat(hashes));
                let end = body.find(&close)?;
                return Some((body[..end].to_owned(), base + 1 + hashes + 1 + end + close.len()));
            }
        }
        let body = rest.strip_prefix('"')?;
        let mut escaped = false;
        for (index, byte) in body.bytes().enumerate() {
            match byte {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => return Some((unescape(&body[..index]), base + 1 + index + 1)),
                _ => {}
            }
        }
        None
    }

    /// Every string literal in a comment-blanked source,
    /// unescaped: the inventory the dynamic-key guard
    /// reads. Char literals are skipped so a quote char
    /// cannot open a phantom string.
    fn string_literals(source: &str) -> Vec<String> {
        let bytes = source.as_bytes();
        let mut found = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            if bytes[at] == b'"'
                || (bytes[at] == b'r'
                    && (at == 0
                        || !(bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_'))
                    && literal_value_at(source, at).is_some_and(|(_, next)| {
                        source[at..next].starts_with("r#") || source[at..].starts_with("r\"")
                    }))
            {
                let (literal, next) =
                    literal_value_at(source, at).expect("a quote opens a literal");
                found.push(literal);
                at = next;
            } else if bytes[at] == b'\'' {
                let rest = &source[at + 1..];
                let width = if let Some(escape) = rest.strip_prefix('\\') {
                    if let Some(hex) = escape.strip_prefix("u{") {
                        hex.find('}').map(|end| end + 4)
                    } else if escape.starts_with('x') {
                        Some(4)
                    } else {
                        escape.chars().next().map(|c| c.len_utf8() + 1)
                    }
                } else {
                    rest.chars().next().map(char::len_utf8)
                };
                match width {
                    Some(width) if rest[width..].starts_with('\'') => at += width + 2,
                    _ => at += 1,
                }
            } else {
                at += 1;
            }
        }
        found
    }

    #[test]
    fn literal_lookups_resolve_in_the_table_they_name() {
        // The raw-key class, closed by AST enumeration
        // (see the guard note below): every statically
        // named key a lookup names in this crate resolves
        // in the table that lookup searches, not merely
        // some table. A central lookup naming a key that
        // lives only in a module table paints the raw
        // key, because the central fallback is the key
        // itself; that is how the connect Starting line
        // shipped its key while the key sat in the calls
        // table. Plain module paths, alias chains,
        // re-exports, macro wrappers, parenthesised,
        // block and cast arguments, self:: paths, and
        // keys named indirectly through a let, a const
        // in any file, a branch, an array, a closure or
        // wrapper function or a returning function all
        // fold into the same check, as do the callee
        // and key indirections a sixth critic round
        // executed past the fifth guard (a boxed or
        // generic or Deref callable, a trait method on
        // the key itself, an associated function or
        // trait associated const, an if-let or iterator
        // element, a Cell, Rc, Arc, Mutex or
        // thread_local container, a custom Index, a
        // macro returning the key, and a key built by
        // push_str), the byte and code point sequences
        // and iterator accumulators a seventh round
        // executed past the sixth guard, and the
        // String, byte and char operations, enum
        // payload, macro callee fragment, macro calling
        // a macro and mpsc channel an eighth round
        // executed past the seventh. A static form
        // the guard cannot fold fails here instead of
        // passing. Two scopes stand explicit. A format
        // key with a runtime hole cannot fold: its
        // template stands in the pinned inventory below
        // and its runtime value is not verified against
        // any table. A genuinely runtime key (a
        // parameter, a field, an external function or
        // macro expansion) likewise stands outside this
        // enumeration; the dotted inventory below
        // asserts its literal resolves in some table
        // where it is named, not against the table its
        // lookup searches.
        // The source list is pinned against the files
        // the scanned sources declare, whatever
        // visibility the declaration carries, plus
        // literal include targets resolved as the
        // compiler resolves them; a dynamic include or
        // cfg_attr path fails. The manifest surface
        // is pinned too (target discovery off, the one
        // binary target, no build script declared or
        // present, no workspace, patch or replace
        // table, no build-dependencies, and path
        // dependencies only the seven workspace crates
        // already named, whose dependency direction
        // forbids them naming this crate's lookup;
        // the manifest parsed as TOML so a spaced
        // [[ bin ]] or a quoted "build" key is the
        // same manifest here as to Cargo), so no
        // unscanned file compiles through a target, a
        // build script or a swapped dependency.
        check_manifest(include_str!("../Cargo.toml"))
            .unwrap_or_else(|error| panic!("manifest surface drifted: {error}"));
        check_root_manifest(include_str!("../../../Cargo.toml"))
            .unwrap_or_else(|error| panic!("root manifest surface drifted: {error}"));
        // The seven path dependencies compile
        // unscanned, so the claims the manifest pin
        // stands on are read from their manifests:
        // none is a proc-macro crate, and none
        // declares a build script. The one build
        // script on disk, core's, declares a cfg
        // name and generates nothing.
        for (name, manifest) in [
            ("core", include_str!("../../core/Cargo.toml")),
            ("camera", include_str!("../../camera/Cargo.toml")),
            ("video", include_str!("../../video/Cargo.toml")),
            ("passkey", include_str!("../../passkey/Cargo.toml")),
            ("spell", include_str!("../../spell/Cargo.toml")),
            ("backend", include_str!("../../backend/Cargo.toml")),
            ("store", include_str!("../../store/Cargo.toml")),
        ] {
            let parsed: toml::Value = manifest.parse().expect("path dependency manifest parses");
            let table = parsed.as_table().expect("path dependency manifest is a table");
            assert!(
                table
                    .get("lib")
                    .and_then(toml::Value::as_table)
                    .and_then(|lib| lib.get("proc-macro"))
                    != Some(&toml::Value::Boolean(true)),
                "the {name} path dependency is a proc-macro crate"
            );
            assert!(
                table
                    .get("package")
                    .and_then(toml::Value::as_table)
                    .and_then(|package| package.get("build"))
                    .is_none(),
                "the {name} path dependency declares a build script"
            );
            // The workspace guard scans each path
            // dependency's src tree, so its library
            // target stands at the default src/lib.rs
            // and no other target names a file outside
            // that tree.
            assert!(
                table
                    .get("lib")
                    .and_then(toml::Value::as_table)
                    .and_then(|lib| lib.get("path"))
                    .is_none(),
                "the {name} path dependency moves its library outside the scanned tree"
            );
            for target in ["bin", "example", "test", "bench"] {
                assert!(
                    !table.contains_key(target),
                    "the {name} path dependency declares an unscanned [{target}] target"
                );
            }
            let build_rs = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../"))
                .join(name)
                .join("build.rs");
            if name == "core" {
                // The one build script stands pinned
                // by content hash: it declares a cfg
                // name and generates nothing, and any
                // edit fails here until it is reviewed
                // against that claim, however the new
                // text spells its output directory.
                let script = std::fs::read(&build_rs).expect("core build script reads");
                let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
                for byte in &script {
                    hash ^= u64::from(*byte);
                    hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
                }
                assert_eq!(
                    hash, 0xa567_8131_545c_c60b,
                    "the core build script changed; review it against the no-generation claim"
                );
            } else {
                assert!(!build_rs.exists(), "the {name} path dependency carries a build script");
            }
        }
        assert!(
            !std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/build.rs")).exists(),
            "a build.rs compiles unscanned by the lookup guards"
        );
        for config in [
            "/.cargo/config.toml",
            "/.cargo/config",
            "/../.cargo/config.toml",
            "/../.cargo/config",
            "/../../.cargo/config.toml",
            "/../../.cargo/config",
        ] {
            assert!(
                !std::path::Path::new(&format!("{}{config}", env!("CARGO_MANIFEST_DIR"))).exists(),
                "a cargo config at {config} can redirect compilation unscanned"
            );
        }
        let (keys, mut templates, declared) = ast_lookup_keys(SOURCES)
            .unwrap_or_else(|error| panic!("lookup guard cannot enumerate:\n{error}"));
        let mut expected: Vec<String> = vec!["lib.rs".into(), "main.rs".into()];
        expected.extend(declared);
        expected.sort();
        expected.dedup();
        let mut scanned: Vec<String> = SOURCES.iter().map(|(file, _)| (*file).into()).collect();
        scanned.sort();
        assert_eq!(
            scanned, expected,
            "the scanned sources drifted from the declared modules; add the new file to SOURCES"
        );
        let module_table = |name: &str| -> Table {
            match name {
                "calls" => crate::calls::EN,
                "channels" => crate::channels::EN,
                "communities" => crate::communities::EN,
                _ => crate::status::EN,
            }
        };
        // The enumeration covers shipped code only:
        // a cfg(test) item cannot paint in the shipped
        // binary, so the fallback and disjointness
        // probes in the test modules, and this guard's
        // own verification lookups over the keys it
        // enumerated, stand outside it. Every key
        // enumerated here asserts, with no allowance.
        let mut checked = 0;
        for (file, owner, key) in &keys {
            checked += 1;
            if owner == "central" {
                for locale in Locale::ALL {
                    assert!(
                        try_t(key, locale).is_some(),
                        "{file} names {key} through a central lookup, \
                         but the central catalog does not carry it"
                    );
                }
            } else {
                assert!(
                    try_t(key, Locale::En).is_some()
                        || module_table(owner).iter().any(|(k, _)| k == key),
                    "{file} names {key} through {owner}::s, \
                     but neither the central catalog nor the {owner} table carries it"
                );
            }
        }
        // The runtime format key templates, pinned
        // exact: a new one fails here until it joins
        // the inventory on purpose. Their runtime
        // values are not verified against any table;
        // the two standing templates name month and
        // weekday keys by number.
        templates.sort();
        templates.dedup();
        assert_eq!(
            templates,
            vec![
                ("i18n.rs".to_owned(), "time.month_{month}".to_owned()),
                ("i18n.rs".to_owned(), "time.weekday_{weekday}".to_owned()),
            ],
            "runtime format key templates drifted from the pinned inventory"
        );
        // Pinned so the enumeration cannot silently
        // match nothing after a rename; update it with
        // the lookup that changes the count.
        // 2312 at the fifth round, 2755 at the sixth:
        // the taint enumeration also folds the
        // mapping-table loops in connect/search/
        // new_chat, the entry tables in settings_deep,
        // the completed-group pins in this file and
        // the search_pill key parameter its handler
        // flow used to shadow, less duplicate match
        // arms and dead precisely-typed label_key arms
        // the old widening counted more than once.
        // 2762 at the seventh: the element-wise
        // iterator flow also enumerates the seven
        // ROOT_WHATSAPP subtitle keys in settings_deep
        // through the filter and collect into the root
        // rows, measured as the only change in the
        // enumerated key list against the sixth round.
        // 2752 at the ninth: the exact iterator and
        // container fold drops duplicate copies the
        // old widening counted in channels and search
        // and enumerates fifteen distinct keys it
        // missed in chat_list, conversation and
        // settings_deep, measured as the whole change
        // in the enumerated key list against the
        // eighth round, with no distinct key lost.
        // 2189 at the tenth: the enumeration covers
        // shipped code only, so the cfg(test) probes
        // the old count included, the module tables'
        // disjointness probes among them, stand
        // outside it, measured with no shipped key
        // failing its table.
        // 2322 at the batch 29 integration: the message
        // info, photo editor and rich text modules join
        // SOURCES with their shipped lookups.
        // 2852 at the batch 30 integration of the
        // albumlink, advanced, i18n and proof lanes;
        // the ratchet lane deletes the dead generic
        // surfaces slicing and its 39 lookups, the
        // surfaces module staying in SOURCES as the
        // routing table. 2813 with all six lanes over
        // the batch 29 count of 2322. 2823 at batch 31:
        // the camera picker shot names its error
        // through the catalog, the channels lane
        // directory unavailable lookups add three, the
        // business lane shell reasons add two, and the
        // search lane blocked rows name common.unblock
        // in their accessible labels at four sites.
        // 2824 at batch 32: the connect lane bug center
        // disabled reason names its catalog key. 2847 at
        // batch 33: the bug bundle lane wires nine more
        // bug center catalog fields and the copy-markdown
        // toast lookup, the chat list typing line names
        // its catalog key at the paint and description
        // sites, the labels lane names its validation keys
        // and the row tag description through the catalog,
        // and the conversation lane forwarded line names
        // its two catalog keys.
        // The media lane document fallback names
        // message.document at two sites.
        // The shell lane header back chevron and its
        // focus stop name common.back. 2877 at batch 34:
        // the chat row label names its mention state, the
        // labels lane names its dropdown, bubble strip
        // and business labels strings, the media lane
        // names its viewer strings, and the shell lane
        // toast close names common.close at its paint
        // and registry sites. 2998 at batch 35: the
        // chat list lane archive plural, unblock confirm
        // and header report lookups, the labels lane
        // names the lists intro and create strings and
        // the business strings whose keys the catalog
        // already carried, the conversation lane contact
        // card action rows and unsupported system row
        // name their catalog keys, and the media lane
        // document card names its sub-line and download
        // chip keys and the status save settlement names
        // its saved-to notice. 3122 at batch 36: the
        // labels lane names every business page string
        // through the catalog, the GPUI-only business
        // keys included, the conversation lane order
        // card names business.order at its title and
        // button label, and the shell lane lock gate
        // names its catalog rows at the title, prompt,
        // error, action and field sites over keys the
        // catalog already carried. 3126 at batch 37: the
        // chat list lane picker names community.new at
        // its New community row over a key the catalog
        // already carried, and the labels lane catalog
        // item editor names its two new validation keys
        // and the catalog edit unavailable line through
        // the catalog. 3099 at batch 38: the conversation
        // lane emoji catalog carries the egui keyword
        // table, so the shell and shots standing-set
        // tables naming the 24 emoji.name keys retire,
        // and the shell lane privacy page names the
        // status count, cross-post and learn more keys
        // through the central catalog, the ten status
        // keys having moved there from the status module
        // table. 3129 at batch 39: the bug bundle lane
        // names the seven area, eight cause and likely
        // keys the catalog already carried at the bug
        // entry meta line and its
        // locale key tables, the labels lane names the
        // closed, appointments only and selected hours
        // templates over the retired open days pair, the
        // conversation lane slash quick-reply chooser
        // names its suggestions key through the catalog,
        // the media lane channel info creation label
        // names time.today and time.yesterday, and the
        // shell lane notification category pages retire
        // the master caption, the section labels and the
        // category captions as statically named lookups
        // over the on and off state words. 3049 at batch
        // 40: the media lane community admin member
        // lines and link pill name the you, group admin
        // and link keys at two more sites than the row
        // they replace, and the shell lane chats slice
        // retires the wallpaper, font size, backup and
        // history rows and their pages as statically
        // named lookups, the theme page keeps its radios
        // alone, and the wallpaper row lands under
        // custom theme. 3074 at batch 41: the bug bundle
        // lane group header names the area keys the
        // catalog already carried at its label site, the
        // enumeration folding the locale key table the
        // header reads through, and the conversation
        // lane blocked strip names the blocked note and
        // the unblock keys the catalog already carried,
        // and the media lane gallery selection delete
        // names the conversation delete confirmation at
        // its armed bar and the media unavailable line
        // at its one toast helper, and the shell lane
        // Help index and sub-pages name the about facts,
        // updates group and project rows at six more
        // sites than the flat page they replace, over
        // the retired terms and unofficial note lookups.
        // 3079 at batch 42: the conversation lane drop
        // overlay names the drop hint key the catalog
        // already carried at its one lookup site, and
        // the shell lane root panel slice names the
        // Account door in Privacy and the Storage door
        // in Chats at four label sites the retired root
        // rows named through the entry table instead.
        // 3030 at batch 43: the labels lane names the
        // automatic messages unavailable key the catalog
        // already carried at the shell availability site
        // beside its toast site, and the conversation
        // lane safety card names the unknown-business
        // line and its Block and Continue keys the
        // catalog already carried at its three lookup
        // sites, and the shell lane shortcuts dialog
        // retires the deep settings shortcut table and
        // the shell label table that named the same 26
        // chords a second and third time, and the
        // retired shortcuts page title key, over the
        // dialog title, Calls heading and OK label
        // sites landing where the page section label
        // and the old dialog title and close sites
        // stood. 3034 at batch 44: the chat list lane
        // self chat row names the you suffix key the
        // catalog already carried at its one title site,
        // the labels lane names the retry key the
        // catalog already carried at the category
        // directory retry site, and the shell lane theme
        // chooser dialog names its title, Cancel and OK
        // keys the catalog already carried at its three
        // label sites, over the retired theme page
        // title key site. 3035 at batch 45: the media
        // lane community exit confirmation names the
        // leave-group title, body and Exit keys the
        // catalog already carried at its three sites,
        // over the two exit row label sites it painted
        // before.
        assert_eq!(checked, 3035, "statically named lookup keys scanned");
    }

    #[test]
    fn guard_scan_captures_the_bypass_forms() {
        // Regression probes for the forms that once
        // passed both guards naming a wrong-table key,
        // across five critic rounds: plain module
        // paths, alias chains, re-exports, a macro
        // wrapper, wrapped arguments, indirect static
        // keys of every shape, and the allowance swap
        // through a let. The synthetic sources are
        // assembled from fragments so their shapes do
        // not register as lookups in this file itself.
        let info_dock = concat!(
            "use crate::a11y::{i_re, translate_re, PROBE_KEY};\n",
            "use crate::calls;\n",
            "use crate::calls::s as calls_s;\n",
            "use crate::i18n as i;\n",
            "use i as j;\n",
            "macro_rules! lookup_key { ($k:expr, $l:expr) => ",
            "{ crate::i18n::t($k, $l) } }\n",
            "macro_rules! lookup_block { ($k:expr, $l:expr) => ",
            "{ crate::i18n::t({ $k }, $l) } }\n",
            "use crate::channels::*;\n",
            "fn get() -> fn(&str, Locale) -> &str { crate::i18n::t }\n",
            "const lower_key: &str = \"call",
            ".admit\";\n",
            "const A: &str = \"call",
            ".admit\";\n",
            "const B: &str = A;\n",
            "type S = &'static str;\n",
            "const TK: S = \"call",
            ".admit\";\n",
            "const KEYS: [&str; 2] = [\"call",
            ".admit\", \"call",
            ".admit\"];\n",
            "mod pa { pub const K: &str = \"call",
            ".admit\"; }\n",
            "mod pb { pub const K: &str = \"call",
            ".admit\"; }\n",
            "use pb::K;\n",
            "fn wrap(key: &str, l: Locale) -> &str ",
            "{ crate::i18n::t(key, l) }\n",
            "fn key() -> &'static str { \"call",
            ".admit\" }\n",
            "struct Go;\n",
            "impl Go { fn go(&self, key: &str, l: Locale) -> &str ",
            "{ crate::i18n::t(key, l) } }\n",
            "fn probe(l: Locale, idx: usize, flag: bool) {\n",
            "calls::s(\"channels",
            ".add_photo\", l);\n",
            "calls_s(\"channels",
            ".add_photo\", l);\n",
            "j::t(\"call",
            ".admit\", l);\n",
            "translate_re(\"call",
            ".admit\", l);\n",
            "i_re::t(\"call",
            ".admit\", l);\n",
            "lookup_key!(\"call",
            ".admit\", l);\n",
            "crate::i18n::t((\"call",
            ".admit\"), l);\n",
            "crate::i18n::t({ \"call",
            ".admit\" }, l);\n",
            "(crate::i18n::t as fn(&str, Locale) -> &str)",
            "(\"call",
            ".admit\", l);\n",
            "let k = \"call",
            ".admit\"; crate::i18n::t(k, l);\n",
            "crate::i18n::t(lower_key, l);\n",
            "crate::i18n::t(B, l);\n",
            "crate::i18n::t(crate::a11y::PROBE_KEY, l);\n",
            "crate::i18n::t(PROBE_KEY, l);\n",
            "crate::i18n::t(pa::K, l);\n",
            "crate::i18n::t(K, l);\n",
            "crate::i18n::t(TK, l);\n",
            "crate::i18n::t(KEYS[0], l);\n",
            "crate::i18n::t(KEYS[idx], l);\n",
            "let f = |key: &str| crate::i18n::t(key, l); ",
            "f(\"call",
            ".admit\");\n",
            "wrap(\"call",
            ".admit\", l);\n",
            "Go.go(\"call",
            ".admit\", l);\n",
            "crate::i18n::t(if flag { \"call",
            ".admit\" } else { \"call",
            ".admit\" }, l);\n",
            "let fs = [crate::i18n::t, crate::i18n::t]; ",
            "fs[0](\"call",
            ".admit\", l);\n",
            "crate::i18n::t(concat!(\"call.\", \"admit\").into(), l);\n",
            "let session = \"session",
            ".db\"; crate::i18n::t(session, l);\n",
            "crate::i18n::t(key(), l);\n",
            "crate::i18n::t(&format!(\"call.{x}\", x = \"admit\"), l);\n",
            "crate::i18n::t(concat!(r\"call.\", \"adm\\u{69}t\"), l);\n",
            "let pair = (\"call",
            ".admit\", 1); crate::i18n::t(pair.0, l);\n",
            "lookup_block!(\"call",
            ".admit\", l);\n",
            "s(\"call",
            ".admit\", l);\n",
            "crate::i18n::t(&(String::from(\"call.\") + \"admit\"), l);\n",
            "crate::i18n::t(&['c','a','l','l','.','a','d','m','i','t']",
            ".iter().collect::<String>(), l);\n",
            "get()(\"call",
            ".admit\", l);\n",
            "Go::go(&Go, \"call",
            ".admit\", l);\n",
            "}\n",
        );
        let sources: &[(&str, &str)] = &[
            (
                "a11y.rs",
                concat!(
                    "pub use crate::i18n::t as translate_re;\n",
                    "pub use crate::i18n as i_re;\n",
                    "pub const PROBE_KEY: &str = \"call",
                    ".admit\";\n",
                ),
            ),
            ("calls.rs", ""),
            ("i18n.rs", concat!("fn probe(l: Locale) { self::t(\"call", ".admit\", l); }\n",)),
            ("info_dock.rs", info_dock),
            (
                "shell.rs",
                concat!(
                    "use crate::status;\n",
                    "fn probe(l: Locale, flag: bool) {\n",
                    "status::s(if flag { \"viewer",
                    ".pause\" } else { \"viewer",
                    ".play\" }, l);\n",
                    "}\n",
                ),
            ),
            ("status.rs", ""),
        ];
        let (keys, templates, _) = ast_lookup_keys(sources).expect("every bypass form enumerates");
        assert!(templates.is_empty(), "no runtime template: {templates:?}");
        assert_eq!(keys.len(), 39, "every bypass form captured: {keys:?}");
        assert_eq!(
            keys.iter().filter(|(_, owner, key)| owner == "central" && key == "call.admit").count(),
            33,
            "central wrong-table keys captured: {keys:?}"
        );
        assert_eq!(
            keys.iter()
                .filter(|(_, owner, key)| { owner == "calls" && key == "channels.add_photo" })
                .count(),
            2,
            "plain module-path keys captured: {keys:?}"
        );
        assert_eq!(
            keys.iter().filter(|(_, owner, _)| owner == "status").count(),
            2,
            "branch keys through a plain module path: {keys:?}"
        );
        assert!(
            keys.iter().any(|(_, owner, key)| owner == "central" && key == "session.db"),
            "the allowance swap through a let is captured: {keys:?}"
        );
        // Round six: callee indirection (Box<dyn Fn>,
        // a generic wrapper function and struct, a
        // closure returning the lookup, a Deref
        // callable, a trait method on &str, a raw
        // identifier alias) and key indirection
        // (associated fn and trait associated const,
        // if-let, iterator element, Cell, Rc,
        // thread_local, custom Index, a macro
        // returning the key, push_str building it),
        // plus the twelve swept forms. Each names
        // the calls-table key through the central
        // lookup exactly once.
        let round_six: &[(&str, &str)] = &[
            ("s_box", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nfn probe6(l: Locale) {\n    let f: Box<dyn Fn(&str, Locale) -> &str> = Box::new(i18n::t);\n    f(\"call", ".admit\", l);\n}\n")),
            ("s_gwrap", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nfn probe6_gwrap<F: Fn(&str, Locale) -> &str>(f: F, k: &str, l: Locale) -> &str { f(k, l) }\n#[allow(dead_code)]\nfn probe6(l: Locale) { probe6_gwrap(i18n::t, \"call", ".admit\", l); }\n")),
            ("s_generic_struct", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nstruct ProbeW<F> { f: F }\nimpl<F> ProbeW<F> {\n    fn go<'a>(&self, k: &'a str, l: Locale) -> &'a str where F: Fn(&'a str, Locale) -> &'a str { (self.f)(k, l) }\n}\n#[allow(dead_code)]\nfn probe6(l: Locale) { ProbeW { f: i18n::t }.go(\"call", ".admit\", l); }\n")),
            ("s_closure_ret", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nfn probe6(l: Locale) {\n    let h = || i18n::t;\n    h()(\"call", ".admit\", l);\n}\n")),
            ("s_deref_call", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nstruct ProbeD;\nimpl std::ops::Deref for ProbeD {\n    type Target = dyn Fn(&str, Locale) -> &str;\n    fn deref(&self) -> &Self::Target { &i18n::t }\n}\n#[allow(dead_code)]\nfn probe6(l: Locale) { (*ProbeD)(\"call", ".admit\", l); }\n")),
            ("s_trait_str", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\ntrait ProbeTrk<'a> { fn trk(self, l: Locale) -> &'a str; }\nimpl<'a> ProbeTrk<'a> for &'a str {\n    fn trk(self, l: Locale) -> &'a str { i18n::t(self, l) }\n}\n#[allow(dead_code)]\nfn probe6(l: Locale) { \"call", ".admit\".trk(l); }\n")),
            ("s_raw_ident", concat!("use crate::i18n::{self, Locale};\nuse crate::i18n::t as r#translate2;\n#[allow(dead_code)]\nfn probe6(l: Locale) { r#translate2(\"call", ".admit\", l); }\n")),
            ("s_assoc_fn", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nstruct ProbeS;\nimpl ProbeS { fn k() -> &'static str { \"call", ".admit\" } }\n#[allow(dead_code)]\nfn probe6(l: Locale) { i18n::t(ProbeS::k(), l); }\n")),
            ("s_trait_assoc_const", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\ntrait ProbeTK { const K: &'static str; }\n#[allow(dead_code)]\nstruct ProbeS2;\nimpl ProbeTK for ProbeS2 { const K: &'static str = \"call", ".admit\"; }\n#[allow(dead_code)]\nfn probe6(l: Locale) { i18n::t(<ProbeS2 as ProbeTK>::K, l); }\n")),
            ("s_if_let", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nfn probe6(l: Locale) {\n    if let Some(k) = Some(\"call", ".admit\") { i18n::t(k, l); }\n}\n")),
            ("s_iter", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nfn probe6(l: Locale) {\n    let _: Vec<_> = [\"call", ".admit\"].iter().map(|k| i18n::t(k, l)).collect();\n}\n")),
            ("s_cell", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nfn probe6(l: Locale) {\n    let c = std::cell::Cell::new(\"call", ".admit\");\n    i18n::t(c.get(), l);\n}\n")),
            ("s_rc", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nfn probe6(l: Locale) {\n    let r = std::sync::Arc::new(\"call", ".admit\");\n    i18n::t(&r, l);\n}\n")),
            ("s_thread_local", concat!("use crate::i18n::{self, Locale};\nthread_local! {\n    static PROBE_K: std::cell::Cell<&'static str> =\n        const { std::cell::Cell::new(\"call", ".admit\") };\n}\n#[allow(dead_code)]\nfn probe6(l: Locale) { PROBE_K.with(|k| i18n::t(k.get(), l)); }\n")),
            ("s_index", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nstruct ProbeKeys;\nimpl std::ops::Index<usize> for ProbeKeys {\n    type Output = str;\n    fn index(&self, _: usize) -> &str { \"call", ".admit\" }\n}\n#[allow(dead_code)]\nfn probe6(l: Locale) { i18n::t(&ProbeKeys[0], l); }\n")),
            ("s_macro_key", concat!("use crate::i18n::{self, Locale};\nmacro_rules! probe_kk2 { () => { \"call", ".admit\" } }\n#[allow(dead_code)]\nfn probe6(l: Locale) { i18n::t(probe_kk2!(), l); }\n")),
            ("t_push_str", "use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nfn probe6(l: Locale) {\n    let mut s = String::from(\"call.\");\n    s.push_str(\"admit\");\n    i18n::t(Box::leak(s.into_boxed_str()), l);\n}\n"),
            ("t_use_in_fn", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nfn probe6(l: Locale) {\n    use crate::i18n::t as translate3;\n    translate3(\"call", ".admit\", l);\n}\n")),
            ("t_inline_mod_super", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nmod probe_inner {\n    pub fn probe(l: super::Locale) { super::super::i18n::t(\"call", ".admit\", l); }\n}\n")),
            ("t_impl_asref", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nstruct ProbeA;\nimpl AsRef<str> for ProbeA {\n    fn as_ref(&self) -> &str { \"call", ".admit\" }\n}\n#[allow(dead_code)]\nfn probe6(l: Locale) { i18n::t(ProbeA.as_ref(), l); }\n")),
            ("t_mutex", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nfn probe6(l: Locale) {\n    let m = std::sync::Mutex::new(\"call", ".admit\");\n    i18n::t(*m.lock().unwrap(), l);\n}\n")),
            ("t_arc", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nfn probe6(l: Locale) {\n    let a = std::sync::Arc::new(\"call", ".admit\");\n    i18n::t(&a, l);\n}\n")),
            ("t_replace", "use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nfn probe6(l: Locale) { i18n::t(&\"callXadmit\".replace('X', \".\"), l); }\n"),
            ("t_enum_match", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nenum ProbeE { A }\n#[allow(dead_code)]\nfn probe6(l: Locale) {\n    let k = match ProbeE::A { ProbeE::A => \"call", ".admit\" };\n    i18n::t(k, l);\n}\n")),
            ("t_table_find", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nfn probe6(l: Locale) {\n    let table = [(\"x\", \"call", ".admit\")];\n    let k = table.iter().find(|(n, _)| *n == \"x\").map(|(_, v)| *v).unwrap_or(\"\");\n    i18n::t(k, l);\n}\n")),
            ("t_fn_alias", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\ntype ProbeF = fn(&str, Locale) -> &str;\n#[allow(dead_code)]\nfn probe6(l: Locale) {\n    let f: ProbeF = i18n::t;\n    f(\"call", ".admit\", l);\n}\n")),
            ("t_box_fnonce", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nfn probe6(l: Locale) {\n    let f: Box<dyn FnOnce(&str, Locale) -> &str> = Box::new(i18n::t);\n    f(\"call", ".admit\", l);\n}\n")),
            ("t_async_key", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nasync fn probe6_k() -> &'static str { \"call", ".admit\" }\n#[allow(dead_code)]\nasync fn probe6(l: Locale) { i18n::t(probe6_k().await, l); }\n")),
            ("t_strip_prefix", concat!("use crate::i18n::{self, Locale};\n#[allow(dead_code)]\nfn probe6(l: Locale) {\n    let s = concat!(\"x\", \"call", ".admit\");\n    i18n::t(s.strip_prefix('x').unwrap(), l);\n}\n")),
        ];
        for (name, source) in round_six {
            let (keys, _, _) = ast_lookup_keys(&[("info_dock.rs", source)])
                .unwrap_or_else(|error| panic!("{name} enumerates: {error}"));
            assert_eq!(
                keys,
                vec![(
                    "info_dock.rs".to_owned(),
                    "central".to_owned(),
                    concat!("call", ".admit").to_owned()
                )],
                "{name} captured exactly once"
            );
        }
        // Round seven: numeric byte and char forms
        // naming no dotted literal, split_once and
        // rsplit_once on a literal that is not
        // key-shaped, iterator accumulators and a
        // chars collect, a macro_rules repetition
        // wrapping the lookup, and mem::replace and
        // mem::swap moving the new key into the
        // binding that paints. Each names the
        // calls-table key through the central lookup.
        let bytes = "99, 97, 108, 108, 46, 97, 100, 109, 105, 116";
        let round_seven: Vec<(&str, String)> = vec![
            ("byte_str", format!("use crate::i18n::{{self, Locale}};\nfn probe7(l: Locale) {{ i18n::t(std::str::from_utf8(&[{bytes}]).unwrap(), l); }}\n")),
            ("byte_string", format!("use crate::i18n::{{self, Locale}};\nfn probe7(l: Locale) {{ let k = String::from_utf8(vec![{bytes}]).unwrap(); i18n::t(&k, l); }}\n")),
            ("char_collect", format!("use crate::i18n::{{self, Locale}};\nfn probe7(l: Locale) {{ let k: String = [{bytes}].into_iter().filter_map(char::from_u32).collect(); i18n::t(&k, l); }}\n")),
            ("char_map_collect", format!("use crate::i18n::{{self, Locale}};\nfn probe7(l: Locale) {{ let k: String = [{bytes}].iter().map(|c| char::from_u32(*c).unwrap()).collect(); i18n::t(&k, l); }}\n")),
            ("split_once", concat!("use crate::i18n::{self, Locale};\nfn probe7(l: Locale) { i18n::t(\"x=call", ".admit\".split_once('=').unwrap().1, l); }\n").to_owned()),
            ("rsplit_once", concat!("use crate::i18n::{self, Locale};\nfn probe7(l: Locale) { let (_, k) = \"x=call", ".admit\".rsplit_once('=').unwrap(); i18n::t(k, l); }\n").to_owned()),
            ("fold_acc", "use crate::i18n::{self, Locale};\nfn probe7(l: Locale) { let k = [\"call.\", \"admit\"].iter().fold(String::new(), |acc, part| acc + part); i18n::t(&k, l); }\n".to_owned()),
            ("reduce_acc", "use crate::i18n::{self, Locale};\nfn probe7(l: Locale) { let k = [String::from(\"call\"), String::from(\".admit\")].into_iter().reduce(|acc, part| acc + &part).unwrap(); i18n::t(&k, l); }\n".to_owned()),
            ("scan_acc", "use crate::i18n::{self, Locale};\nfn probe7(l: Locale) { let k = [\"call.\", \"admit\"].iter().scan(String::new(), |acc, part| { acc.push_str(part); Some(acc.clone()) }).last().unwrap(); i18n::t(&k, l); }\n".to_owned()),
            ("chars_collect", concat!("use crate::i18n::{self, Locale};\nfn probe7(l: Locale) { let k: String = \"call", ".admit\".chars().collect(); i18n::t(&k, l); }\n").to_owned()),
            ("macro_repeat", concat!("use crate::i18n::{self, Locale};\nmacro_rules! probe7_m { ($l:expr, $($k:expr),*) => { [$(i18n::t($k, $l)),*] } }\nfn probe7(l: Locale) { probe7_m!(l, \"common.close\", \"call", ".admit\"); }\n").to_owned()),
            ("mem_replace", concat!("use crate::i18n::{self, Locale};\nfn probe7(l: Locale) { let mut k = \"common.close\"; std::mem::replace(&mut k, \"call", ".admit\"); i18n::t(k, l); }\n").to_owned()),
            ("mem_swap", concat!("use crate::i18n::{self, Locale};\nfn probe7(l: Locale) { let mut k = \"common.close\"; let mut other = \"call", ".admit\"; std::mem::swap(&mut k, &mut other); i18n::t(k, l); }\n").to_owned()),
        ];
        let mut missed = Vec::new();
        for (name, source) in &round_seven {
            let (keys, _, _) = ast_lookup_keys(&[("info_dock.rs", source)])
                .unwrap_or_else(|error| panic!("{name} enumerates: {error}"));
            if !keys
                .iter()
                .any(|(_, owner, key)| owner == "central" && key == concat!("call", ".admit"))
                || keys.iter().any(|(_, _, key)| key == "common.close" && *name != "macro_repeat")
            {
                missed.push(format!("{name}: {keys:?}"));
            }
        }
        assert!(missed.is_empty(), "round seven forms captured: {missed:?}");

        // Round eight: a key built by an unrecognised
        // static String, byte or char operation, an
        // enum payload destructure, a macro callee
        // fragment, a macro calling a macro, and a key
        // through an mpsc channel all passed both
        // guards naming the calls-table key through
        // the central lookup. Each form below must
        // fold to that key or fail closed with an
        // error; passing as a runtime key is the gap.
        // The sweep covers the same classes: for_each
        // and extend building, a write hole, split and
        // lines parts, exact range mutation, retain,
        // drain, splice, ascii case mutation, reversed
        // chars, a range get, a find slice, Cow and Rc
        // conversions, a macro expression callee, a
        // macro calling a wrapper function, and an
        // enum payload in a match arm.
        let xor_bytes = "54, 52, 57, 57, 123, 52, 49, 56, 60, 33";
        let round_eight: Vec<(&str, String)> = vec![
            ("push_char_loop", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let mut s = String::new(); for c in \"call", ".admit\".chars() { s.push(c); } i18n::t(&s, l); }\n").to_owned()),
            ("format_args", "use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let k = format_args!(\"call.{}\", \"admit\").to_string(); i18n::t(&k, l); }\n".to_owned()),
            ("box_str_into", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let k: Box<str> = \"call", ".admit\".into(); i18n::t(&k, l); }\n").to_owned()),
            ("xor_decode", format!("use crate::i18n::{{self, Locale}};\nfn probe8(l: Locale) {{ let k: String = [{xor_bytes}].iter().map(|b| (b ^ 0x55u8) as char).collect(); i18n::t(&k, l); }}\n")),
            ("byte_arith", "use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let k: String = b\"b`kk-`clhs\".iter().map(|b| (b + 1) as char).collect(); i18n::t(&k, l); }\n".to_owned()),
            ("enum_payload", concat!("use crate::i18n::{self, Locale};\nenum E { K(&'static str) }\nfn probe8(l: Locale) { let E::K(k) = E::K(\"call", ".admit\"); i18n::t(k, l); }\n").to_owned()),
            ("macro_path_frag", concat!("use crate::i18n::{self, Locale};\nmacro_rules! m8 { ($f:path, $k:expr, $l:expr) => { $f($k, $l) } }\nfn probe8(l: Locale) { m8!(crate::i18n::t, \"call", ".admit\", l); }\n").to_owned()),
            ("macro_calls_macro", concat!("use crate::i18n::{self, Locale};\nmacro_rules! inner8 { ($k:expr, $l:expr) => { i18n::t($k, $l) } }\nmacro_rules! outer8 { ($k:expr, $l:expr) => { inner8!($k, $l) } }\nfn probe8(l: Locale) { outer8!(\"call", ".admit\", l); }\n").to_owned()),
            ("channel", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let (tx, rx) = std::sync::mpsc::channel(); tx.send(\"call", ".admit\").unwrap(); i18n::t(rx.recv().unwrap(), l); }\n").to_owned()),
            ("chunks_collect", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let k: String = \"call", ".admit\".as_bytes().chunks(5).map(|c| std::str::from_utf8(c).unwrap()).collect(); i18n::t(&k, l); }\n").to_owned()),
            ("bytes_map_char", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let k: String = b\"call", ".admit\".iter().map(|b| *b as char).collect(); i18n::t(&k, l); }\n").to_owned()),
            ("encode_utf16_round", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let v: Vec<u16> = \"call", ".admit\".encode_utf16().collect(); let k = String::from_utf16(&v).unwrap(); i18n::t(&k, l); }\n").to_owned()),
            ("push_for_each", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let mut s = String::new(); \"call", ".admit\".chars().for_each(|c| s.push(c)); i18n::t(&s, l); }\n").to_owned()),
            ("extend_chars", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let mut s = String::new(); s.extend(\"call", ".admit\".chars()); i18n::t(&s, l); }\n").to_owned()),
            ("write_hole", "use crate::i18n::{self, Locale};\nuse std::fmt::Write as _;\nfn probe8(l: Locale) { let mut s = String::from(\"call.\"); write!(s, \"{}\", \"admit\").unwrap(); i18n::t(&s, l); }\n".to_owned()),
            ("lines_nth", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { i18n::t(\"x\\ncall", ".admit\".lines().nth(1).unwrap(), l); }\n").to_owned()),
            ("split_whitespace_nth", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { i18n::t(\"x call", ".admit\".split_whitespace().nth(1).unwrap(), l); }\n").to_owned()),
            ("splitn_nth", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { i18n::t(\"x=call", ".admit\".splitn(2, '=').nth(1).unwrap(), l); }\n").to_owned()),
            ("replace_range_exact", "use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let mut s = String::from(\"callXadmit\"); s.replace_range(4..5, \".\"); i18n::t(&s, l); }\n".to_owned()),
            ("retain_ne", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let mut s = String::from(\"cxall", ".admit\"); s.retain(|c| c != 'x'); i18n::t(&s, l); }\n").to_owned()),
            ("drain_range", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let mut s = String::from(\"xcall", ".admit\"); let k: String = s.drain(1..).collect(); i18n::t(&k, l); }\n").to_owned()),
            ("splice_range", "use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let mut s = String::from(\"callXadmit\"); s.splice(4..5, \".\".chars()); i18n::t(&s, l); }\n".to_owned()),
            ("make_ascii_lower", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let mut s = String::from(\"CALL", ".ADMIT\"); s.make_ascii_lowercase(); i18n::t(&s, l); }\n").to_owned()),
            ("rev_chars", "use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let k: String = \"timda.llac\".chars().rev().collect(); i18n::t(&k, l); }\n".to_owned()),
            ("get_range", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { i18n::t(\"xcall", ".admit\".get(1..).unwrap(), l); }\n").to_owned()),
            ("find_slice", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let s = \"x=call", ".admit\"; i18n::t(&s[s.find('=').unwrap() + 1..], l); }\n").to_owned()),
            ("cow_into", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let k: std::borrow::Cow<'_, str> = \"call", ".admit\".into(); i18n::t(&k, l); }\n").to_owned()),
            ("rc_str_into", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let k: std::rc::Rc<str> = \"call", ".admit\".into(); i18n::t(&k, l); }\n").to_owned()),
            ("macro_expr_callee", concat!("use crate::i18n::{self, Locale};\nmacro_rules! m8e { ($f:expr, $k:expr, $l:expr) => { $f($k, $l) } }\nfn probe8(l: Locale) { m8e!(crate::i18n::t, \"call", ".admit\", l); }\n").to_owned()),
            ("macro_calls_wrapper", concat!("use crate::i18n::{self, Locale};\nfn wrap8(key: &str, l: Locale) -> &str { i18n::t(key, l) }\nmacro_rules! m8w { ($k:expr, $l:expr) => { wrap8($k, $l) } }\nfn probe8(l: Locale) { m8w!(\"call", ".admit\", l); }\n").to_owned()),
            ("enum_match_payload", concat!("use crate::i18n::{self, Locale};\nenum E8 { K(&'static str) }\nfn probe8(l: Locale) { match E8::K(\"call", ".admit\") { E8::K(k) => { i18n::t(k, l); } } }\n").to_owned()),
            ("channel_try_recv", concat!("use crate::i18n::{self, Locale};\nfn probe8(l: Locale) { let (tx, rx) = std::sync::mpsc::channel(); tx.send(\"call", ".admit\").unwrap(); i18n::t(rx.try_recv().unwrap(), l); }\n").to_owned()),
        ];
        let mut missed = Vec::new();
        for (name, source) in &round_eight {
            if let Ok((keys, _, _)) = ast_lookup_keys(&[("info_dock.rs", source)]) {
                if !keys
                    .iter()
                    .any(|(_, owner, key)| owner == "central" && key == concat!("call", ".admit"))
                {
                    missed.push(format!("{name}: {keys:?}"));
                }
            }
        }
        assert!(missed.is_empty(), "round eight forms captured or fail closed: {missed:?}");
        // Round nine: a key built by an iterator,
        // container or thread form the guard did not
        // recognise passed as runtime, and six forms
        // folded to the wrong key. Each names the
        // calls-table key through the central lookup
        // and must fold to it or fail closed.
        let round_nine: Vec<(&str, String)> = vec![
            ("encode_utf8_buffer", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let mut buf = [0u8; 10]; \"call", ".admit\".encode_utf8(&mut buf); i18n::t(std::str::from_utf8(&buf).unwrap(), l); }\n").to_owned()),
            ("encode_utf8_loop", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let mut buf = [0u8; 10]; for (at, ch) in \"call", ".admit\".char_indices() { ch.encode_utf8(&mut buf[at..]); } i18n::t(std::str::from_utf8(&buf).unwrap(), l); }\n").to_owned()),
            ("encode_utf8_slice", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let mut buf = [0u8; 10]; let k = &*\"call", ".admit\".encode_utf8(&mut buf); i18n::t(k, l); }\n").to_owned()),
            ("slice_concat", "use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k = [\"call.\", \"admit\"].concat(); i18n::t(&k, l); }\n".to_owned()),
            ("once_chain_collect", "use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k: String = std::iter::once(\"call.\").chain(std::iter::once(\"admit\")).collect(); i18n::t(&k, l); }\n".to_owned()),
            ("cycle_take_collect", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k: String = \"call", ".admit\".chars().cycle().take(10).collect(); i18n::t(&k, l); }\n").to_owned()),
            ("step_by_collect", "use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k: String = \"cxaxlxlx.xaxdxmxixt\".chars().step_by(2).collect(); i18n::t(&k, l); }\n".to_owned()),
            ("enumerate_filter_map", "use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k: String = \"ccaallll..aaddmmiitt\".chars().enumerate().filter_map(|(at, value)| if at % 2 == 0 { Some(value) } else { None }).collect(); i18n::t(&k, l); }\n".to_owned()),
            ("array_from_fn", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let bytes: [u8; 10] = std::array::from_fn(|at| b\"call", ".admit\"[at]); i18n::t(std::str::from_utf8(&bytes).unwrap(), l); }\n").to_owned()),
            ("vecdeque_pop_front", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let mut queue = std::collections::VecDeque::from([\"call", ".admit\"]); i18n::t(queue.pop_front().unwrap(), l); }\n").to_owned()),
            ("vecdeque_push_back", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let mut queue = std::collections::VecDeque::new(); queue.push_back(\"call", ".admit\"); i18n::t(queue.pop_front().unwrap(), l); }\n").to_owned()),
            ("split_off", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let mut value = String::from(\"xcall", ".admit\"); let k = value.split_off(1); i18n::t(&k, l); }\n").to_owned()),
            ("scoped_thread", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k = std::thread::scope(|scope| scope.spawn(|| \"call", ".admit\").join().unwrap()); i18n::t(k, l); }\n").to_owned()),
            ("thread_spawn", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k = std::thread::spawn(|| \"call", ".admit\").join().unwrap(); i18n::t(k, l); }\n").to_owned()),
            ("trim_chain", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k = \"  call", ".admit  \".trim().trim_ascii().to_owned(); i18n::t(&k, l); }\n").to_owned()),
            ("filter_chars", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k: String = \"cxall", ".admit\".chars().filter(|value| *value != 'x').collect(); i18n::t(&k, l); }\n").to_owned()),
            ("skip_take_chars", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k: String = \"xxcall", ".admit\".chars().skip(2).take(10).collect(); i18n::t(&k, l); }\n").to_owned()),
            ("insert_remove", "use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let mut k = String::from(\"calladmitx\"); k.insert(4, '.'); k.remove(10); i18n::t(&k, l); }\n".to_owned()),
            ("append_parts", "use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let mut parts = vec![\"call.\"]; let mut rest = vec![\"admit\"]; parts.append(&mut rest); let k = parts.concat(); i18n::t(&k, l); }\n".to_owned()),
            ("format_precision", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k = format!(\"{:.10}\", \"call", ".admitxx\"); i18n::t(&k, l); }\n").to_owned()),
            ("format_width", "use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k = format!(\"{:>10}\", \"admit\"); i18n::t(&k, l); }\n".to_owned()),
            ("repeat_take", "use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k: String = std::iter::repeat('c').take(1).chain(\"all.admit\".chars()).collect(); i18n::t(&k, l); }\n".to_owned()),
            ("flatten_collect", "use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k: String = [[\"call.\"], [\"admit\"]].into_iter().flatten().collect(); i18n::t(&k, l); }\n".to_owned()),
            ("take_while_chars", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k: String = \"call", ".admitx\".chars().take_while(|value| *value != 'x').collect(); i18n::t(&k, l); }\n").to_owned()),
            ("pop_back_queue", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let mut queue = std::collections::VecDeque::from([\"common.close\", \"call", ".admit\"]); i18n::t(queue.pop_back().unwrap(), l); }\n").to_owned()),
            ("skip_while_chars", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k: String = \"xxcall", ".admit\".chars().skip_while(|value| *value == 'x').collect(); i18n::t(&k, l); }\n").to_owned()),
            ("intersperse_chars", "use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let k: String = [\"call\", \"admit\"].into_iter().intersperse(\".\").collect(); i18n::t(&k, l); }\n".to_owned()),
            ("dedup_chars", "use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let mut values = vec![\"call.\", \"call.\", \"admit\"]; values.dedup(); let k = values.concat(); i18n::t(&k, l); }\n".to_owned()),
            ("rotate_parts", "use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let mut parts = vec![\"admit\", \"call.\"]; parts.rotate_left(1); let k = parts.concat(); i18n::t(&k, l); }\n".to_owned()),
            ("swap_remove_part", "use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let mut parts = vec![\"call.\", \"admit\", \"common.close\"]; parts.swap_remove(2); let k = parts.concat(); i18n::t(&k, l); }\n".to_owned()),
            ("retain_chars", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let mut k = String::from(\"cxall", ".admit\"); k.retain(|value| value != 'x'); i18n::t(&k, l); }\n").to_owned()),
            ("insert_str_key", "use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let mut k = String::from(\"admit\"); k.insert_str(0, \"call.\"); i18n::t(&k, l); }\n".to_owned()),
            ("split_at_key", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let (_, k) = \"xcall", ".admit\".split_at(1); i18n::t(k, l); }\n").to_owned()),
            ("partition_chars", concat!("use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let (kept, _): (Vec<char>, Vec<char>) = \"cxall", ".admit\".chars().partition(|value| *value != 'x'); let k: String = kept.into_iter().collect(); i18n::t(&k, l); }\n").to_owned()),
            ("unzip_parts", "use crate::i18n::{self, Locale};\nfn probe9(l: Locale) { let (parts, _): (Vec<&str>, Vec<i32>) = [(\"call.\", 1), (\"admit\", 2)].into_iter().unzip(); let k = parts.concat(); i18n::t(&k, l); }\n".to_owned()),
        ];
        let mut missed = Vec::new();
        for (name, source) in &round_nine {
            if let Ok((keys, _, _)) = ast_lookup_keys(&[("info_dock.rs", source)]) {
                let expected =
                    if *name == "format_width" { "     admit" } else { concat!("call", ".admit") };
                if !keys.iter().any(|(_, owner, key)| owner == "central" && key == expected) {
                    missed.push(format!("{name}: {keys:?}"));
                }
            }
        }
        assert!(missed.is_empty(), "round nine forms captured or fail closed: {missed:?}");
        // Round ten: an unknown method, call, macro
        // or operator on a static receiver or
        // argument bound through a let, which the
        // method-name allowlist in the binding
        // classifier used to widen to runtime, plus
        // stringify, parameter destructures and the
        // container, lock, channel and thread forms
        // of the same class. Each form must capture
        // the key, carry the fail-closed sentinel,
        // or error; a silent runtime pass is a miss.
        let round_ten: Vec<(&str, String)> = vec![
            ("as_mut_str", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet mut s = String::from(", "\"call", ".admit\"", "); let k = s.as_mut_str(); i18n::t(k, l);\n}\n").to_owned()),
            ("cow_into_owned", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet c: std::borrow::Cow<'_, str> = std::borrow::Cow::Borrowed(", "\"call", ".admit\"", "); let k = c.into_owned(); i18n::t(&k, l);\n}\n").to_owned()),
            ("result_ok", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet k = Ok::<_, ()>(", "\"call", ".admit\"", ").ok(); i18n::t(k.unwrap(), l);\n}\n").to_owned()),
            ("option_as_mut", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet mut o = Some(", "\"call", ".admit\"", "); let k = o.as_mut(); i18n::t(k.unwrap(), l);\n}\n").to_owned()),
            ("hashmap_into_keys", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet m = std::collections::HashMap::from([(", "\"call", ".admit\"", ", 1)]); let mut it = m.into_keys(); let k = it.next().unwrap(); i18n::t(k, l);\n}\n").to_owned()),
            ("btreeset_pop_first", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet mut s = std::collections::BTreeSet::from([", "\"call", ".admit\"", "]); let k = s.pop_first(); i18n::t(k.unwrap(), l);\n}\n").to_owned()),
            ("iter_max", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet k = [", "\"call", ".admit\"", "].iter().max(); i18n::t(k.unwrap(), l);\n}\n").to_owned()),
            ("iter_nth_back", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet mut it = [", "\"call", ".admit\"", "].into_iter(); let k = it.nth_back(0); i18n::t(k.unwrap(), l);\n}\n").to_owned()),
            ("oncelock_get_or_init", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet c = std::sync::OnceLock::new(); let k = c.get_or_init(|| ", "\"call", ".admit\"", "); i18n::t(k, l);\n}\n").to_owned()),
            ("lazylock_force", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet c = std::sync::LazyLock::new(|| ", "\"call", ".admit\"", "); let k = std::sync::LazyLock::force(&c); i18n::t(k, l);\n}\n").to_owned()),
            ("refcell_borrow_mut", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet c = std::cell::RefCell::new(", "\"call", ".admit\"", "); let k = c.borrow_mut(); i18n::t(&k, l);\n}\n").to_owned()),
            ("channel_try_iter", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet (tx, rx) = std::sync::mpsc::channel(); tx.send(", "\"call", ".admit\"", ").unwrap(); let k = rx.try_iter().next().unwrap(); i18n::t(k, l);\n}\n").to_owned()),
            ("parse_string", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet k = ", "\"call", ".admit\"", ".parse::<String>(); i18n::t(&k.unwrap(), l);\n}\n").to_owned()),
            ("byte_to_vec", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet v = b\"call", ".admit\"", ".to_vec(); let k = String::from_utf8(v).unwrap(); i18n::t(&k, l);\n}\n").to_owned()),
            ("stringify_key", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet k = stringify!(call", ".admit); i18n::t(k, l);\n}\n").to_owned()),
            ("xor_byte_bind", "use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet bytes = [54u8 ^ 0x55, 52 ^ 0x55, 57 ^ 0x55, 57 ^ 0x55, 123 ^ 0x55, 52 ^ 0x55, 49 ^ 0x55, 56 ^ 0x55, 60 ^ 0x55, 33 ^ 0x55]; i18n::t(std::str::from_utf8(&bytes).unwrap(), l);\n}\n".to_owned()),
            ("closure_param_destructure", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet f = |(k,)| i18n::t(k, l); f((", "\"call", ".admit\"", ",));\n}\n").to_owned()),
            ("fn_param_destructure", concat!("use crate::i18n::{self, Locale};\nfn probe10_wrap((k,): (&str,), l: Locale) { i18n::t(k, l); }\nfn probe10(l: Locale) { probe10_wrap((", "\"call", ".admit\"", ",), l); }\n").to_owned()),
            ("macro_ident_stringify", "use crate::i18n::{self, Locale};\nmacro_rules! m10 { ($a:ident, $b:ident) => { concat!(stringify!($a), \".\", stringify!($b)) } }\nfn probe10(l: Locale) { let k = m10!(call, admit); i18n::t(k, l); }\n".to_owned()),
            ("iter_successors", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet k = std::iter::successors(Some(", "\"call", ".admit\"", "), |_| None).next().unwrap(); i18n::t(k, l);\n}\n").to_owned()),
            ("builder_spawn", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet h = std::thread::Builder::new().spawn(|| ", "\"call", ".admit\"", ").unwrap(); let k = h.join().unwrap(); i18n::t(k, l);\n}\n").to_owned()),
            ("ufcs_index", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet k = std::ops::Index::index(&[", "\"call", ".admit\"", "], 0); i18n::t(k, l);\n}\n").to_owned()),
            ("ufcs_from_iter", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet k = String::from_iter(", "\"call", ".admit\"", ".chars()); i18n::t(&k, l);\n}\n").to_owned()),
            ("hashmap_keys_for", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet m = std::collections::HashMap::from([(", "\"call", ".admit\"", ", 1)]); for k in m.keys() { i18n::t(k, l); }\n}\n").to_owned()),
            ("split_at_mut", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet mut s = String::from(\"xcall", ".admit\"); let (_, k) = s.split_at_mut(1); i18n::t(k, l);\n}\n").to_owned()),
            ("escape_default_collect", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet k: String = ", "\"call", ".admit\"", ".escape_default().collect(); i18n::t(&k, l);\n}\n").to_owned()),
            ("hashmap_entry", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet mut m = std::collections::HashMap::new(); let k = m.entry(\"x\").or_insert(", "\"call", ".admit\"", "); i18n::t(k, l);\n}\n").to_owned()),
            ("btreemap_pop_first", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet mut m = std::collections::BTreeMap::from([(", "\"call", ".admit\"", ", 1)]); let k = m.pop_first(); i18n::t(k.unwrap().0, l);\n}\n").to_owned()),
            ("binaryheap_sorted", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet h = std::collections::BinaryHeap::from([", "\"call", ".admit\"", "]); let v = h.into_sorted_vec(); i18n::t(v[0], l);\n}\n").to_owned()),
            ("iter_min_by", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet k = [", "\"call", ".admit\"", "].iter().min_by(|a, b| a.cmp(b)); i18n::t(k.unwrap(), l);\n}\n").to_owned()),
            ("weak_upgrade", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet w = std::sync::Arc::downgrade(&std::sync::Arc::new(", "\"call", ".admit\"", ")); let k = w.upgrade(); i18n::t(&k.unwrap(), l);\n}\n").to_owned()),
            ("into_boxed_slice", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet v = vec![", "\"call", ".admit\"", "].into_boxed_slice(); i18n::t(v[0], l);\n}\n").to_owned()),
            ("as_ascii", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet k = ", "\"call", ".admit\"", ".as_ascii(); i18n::t(k.as_str(), l);\n}\n").to_owned()),
            ("matches_next", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet mut it = ", "\"call", ".admit\"", ".matches(", "\"call", ".admit\"", "); let k = it.next().unwrap(); i18n::t(k, l);\n}\n").to_owned()),
            ("mutex_try_lock", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet m = std::sync::Mutex::new(", "\"call", ".admit\"", "); let k = m.try_lock(); i18n::t(&k.unwrap(), l);\n}\n").to_owned()),
            ("rwlock_try_read", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet m = std::sync::RwLock::new(", "\"call", ".admit\"", "); let k = m.try_read(); i18n::t(&k.unwrap(), l);\n}\n").to_owned()),
            ("binary_sub_byte", "use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet bytes = [100u8 - 1, 98 - 1, 109 - 1, 109 - 1, 47 - 1, 98 - 1, 101 - 1, 110 - 1, 106 - 1, 117 - 1]; i18n::t(std::str::from_utf8(&bytes).unwrap(), l);\n}\n".to_owned()),
            ("binary_shift_byte", "use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet bytes = [198u8 >> 1, 194 >> 1, 216 >> 1, 216 >> 1, 92 >> 1, 194 >> 1, 200 >> 1, 218 >> 1, 210 >> 1, 232 >> 1]; i18n::t(std::str::from_utf8(&bytes).unwrap(), l);\n}\n".to_owned()),
            ("chunks_mut", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet mut v = ", "\"call", ".admit\"", ".as_bytes().to_vec(); let mut it = v.chunks_mut(10); let k = it.next().unwrap(); i18n::t(std::str::from_utf8(k).unwrap(), l);\n}\n").to_owned()),
            ("get_unchecked", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet k = unsafe { [", "\"call", ".admit\"", "].get_unchecked(0) }; i18n::t(k, l);\n}\n").to_owned()),
            ("maybe_uninit", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet k = unsafe { std::mem::MaybeUninit::new(", "\"call", ".admit\"", ").assume_init() }; i18n::t(k, l);\n}\n").to_owned()),
            ("external_fn", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet k = external::mangle(", "\"call", ".admit\"", ".to_owned()); i18n::t(&k, l);\n}\n").to_owned()),
            ("external_macro", concat!("use crate::i18n::{self, Locale};\nfn probe10(l: Locale) {\nlet k = external_macro!(", "\"call", ".admit\"", "); i18n::t(k, l);\n}\n").to_owned()),
        ];
        let mut missed = Vec::new();
        for (name, source) in &round_ten {
            if let Ok((keys, _, _)) = ast_lookup_keys(&[("info_dock.rs", source)]) {
                let captured = keys.iter().any(|(_, owner, key)| {
                    owner == "central"
                        && (key == concat!("call", ".admit") || key.contains('\u{0}'))
                });
                if !captured {
                    missed.push(format!("{name}: {keys:?}"));
                }
            }
        }
        assert!(missed.is_empty(), "round ten forms captured or fail closed: {missed:?}");
        // The enumeration covers shipped code only:
        // the same form under cfg(test) cannot paint
        // in the shipped binary and stands outside
        // it, which is also where this guard's own
        // verification lookups stand.
        let cfg_test: &[(&str, &str)] = &[(
            "info_dock.rs",
            concat!(
                "use crate::i18n::{self, Locale};\n",
                "#[cfg(test)]\nfn probe10(l: Locale) { i18n::t(\"call",
                ".admit\", l); }\n",
            ),
        )];
        let (keys, _, _) = ast_lookup_keys(cfg_test).expect("cfg(test) source enumerates");
        assert!(keys.is_empty(), "cfg(test) lookup stands outside the enumeration: {keys:?}");
        // A genuinely runtime key names nothing, and a
        // runtime format hole yields its template.
        let runtime: &[(&str, &str)] = &[(
            "info_dock.rs",
            concat!(
                "fn probe(key: &str, l: Locale, n: u32) {\n",
                "crate::i18n::t(key, l);\n",
                "crate::i18n::t(&format!(\"call.{n}\"), l);\n",
                "}\n",
            ),
        )];
        let (keys, templates, _) = ast_lookup_keys(runtime).expect("runtime keys stand");
        assert!(keys.is_empty(), "runtime key names nothing: {keys:?}");
        assert_eq!(templates, vec![("info_dock.rs".to_owned(), "call.{n}".to_owned())]);
        // Unscanned compilation paths fail closed: a
        // dynamic include, a cfg_attr path, an explicit
        // extra target and a declared build script.
        let dynamic_include: &[(&str, &str)] = &[(
            "info_dock.rs",
            concat!("fn probe() { incl", "ude!(concat!(\"probe_\", \"inc.rs\")); }\n",),
        )];
        assert!(ast_lookup_keys(dynamic_include).is_err(), "dynamic include rejected");
        let cfg_path: &[(&str, &str)] = &[(
            "info_dock.rs",
            concat!(
                "#[cfg_attr(target_os = \"linux\", path = \"probe.rs\")]\n",
                "mo",
                "d probe;\n",
            ),
        )];
        assert!(ast_lookup_keys(cfg_path).is_err(), "cfg_attr path rejected");
        let env_key: &[(&str, &str)] =
            &[("info_dock.rs", "fn probe(l: Locale) { crate::i18n::t(env!(\"KEY\"), l); }\n")];
        assert!(ast_lookup_keys(env_key).is_err(), "env key rejected");
        let byte_key: &[(&str, &str)] = &[(
            "info_dock.rs",
            concat!(
                "fn probe(l: Locale) { crate::i18n::t(",
                "std::str::from_utf8(b\"call",
                ".admit\").unwrap(), l); }\n",
            ),
        )];
        let (keys, _, _) = ast_lookup_keys(byte_key).expect("byte string key folds");
        assert!(
            keys.iter()
                .any(|(_, owner, key)| owner == "central" && key == concat!("call", ".admit")),
            "byte string key captured: {keys:?}"
        );
        let macro_mod: &[(&str, &str)] =
            &[("info_dock.rs", concat!("macro_rules! gen { () => { mo", "d probe; } }\n",))];
        assert!(ast_lookup_keys(macro_mod).is_err(), "macro module rejected");
        let const_include: &[(&str, &str)] = &[(
            "info_dock.rs",
            concat!("const X: &str = incl", "ude!(concat!(\"probe_\", \"inc.rs\"));\n",),
        )];
        assert!(ast_lookup_keys(const_include).is_err(), "const include rejected");
        // A #[path] module resolves against the
        // directory of the file declaring it, as the
        // compiler resolves it, not the module
        // directory a plain submodule would use.
        let path_module: &[(&str, &str)] =
            &[("info_dock.rs", "#[path = \"probe.rs\"]\nmod probe;\n")];
        let (_, _, declared) = ast_lookup_keys(path_module).expect("path module declares");
        assert_eq!(declared, vec!["probe.rs".to_owned()]);
        let plain_module: &[(&str, &str)] = &[("info_dock.rs", "pub(crate) mod inner;\n")];
        let (_, _, declared) = ast_lookup_keys(plain_module).expect("plain module declares");
        assert_eq!(declared, vec!["info_dock/inner.rs".to_owned()]);
        assert!(
            check_manifest(concat!(
                "[package]\n",
                "autobins = false\nautoexamples = false\n",
                "autotests = false\nautobenches = false\n",
                "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                "[[bin]]\nname = \"probe\"\npath = \"src/probe.rs\"\n",
            ))
            .is_err(),
            "an explicit extra bin target is rejected"
        );
        assert!(
            check_manifest(concat!(
                "[package]\nbuild = \"build.rs\"\n",
                "autobins = false\nautoexamples = false\n",
                "autotests = false\nautobenches = false\n",
                "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
            ))
            .is_err(),
            "a declared build script is rejected"
        );
        // The manifest pin parses TOML, so every
        // spelling Cargo accepts for an extra target or
        // a build script is rejected alike.
        for (name, manifest) in [
            (
                "spaced bin",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[[ bin ]]\nname = \"probe\"\npath = \"src/probe.rs\"\n",
                ),
            ),
            (
                "quoted build",
                concat!(
                    "[package]\n\"build\" = \"probe_build.rs\"\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                ),
            ),
            (
                "single-quoted build",
                concat!(
                    "[package]\n'build' = 'probe_build.rs'\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                ),
            ),
            (
                "dotted build",
                concat!(
                    "package.build = \"probe_build.rs\"\n[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                ),
            ),
            (
                "spaced lib",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[ lib ]\npath = \"src/probe_lib.rs\"\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                ),
            ),
            (
                "workspace members",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[workspace]\nmembers = [\"probe-member\"]\n",
                ),
            ),
            (
                "patch path dependency",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[patch.crates-io]\nserde = { path = \"probe-serde\" }\n",
                ),
            ),
            (
                "build dependencies",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[build-dependencies]\nprobe = { path = \"probe-build\" }\n",
                ),
            ),
            (
                "new path dependency",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[dependencies]\nprobe = { path = \"../probe\" }\n",
                ),
            ),
            (
                "git dependency",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[dependencies]\nprobe = { git = \"https://example.invalid/probe\" }\n",
                ),
            ),
            (
                "target build dependencies",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[target.'cfg(unix)'.build-dependencies]\nprobe = \"1\"\n",
                ),
            ),
            (
                "core path elsewhere",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[dependencies]\ncore = { path = \"../probe-evil\" }\n",
                ),
            ),
            (
                "store path elsewhere",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[dependencies]\nstore = { path = \"../probe-evil\", optional = true }\n",
                ),
            ),
            (
                "dev core path elsewhere",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[dev-dependencies]\ncore = { path = \"../probe-evil\" }\n",
                ),
            ),
            (
                "target core path elsewhere",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[target.'cfg(unix)'.dependencies]\ncore = { path = \"../probe-evil\" }\n",
                ),
            ),
            (
                "dotted core path elsewhere",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[dependencies.core]\npath = \"../probe-evil\"\n",
                ),
            ),
            (
                "workspace dependency",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[dependencies]\nprobe = { workspace = true }\n",
                ),
            ),
            (
                "renamed core package",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[dependencies]\ncore = { package = \"probe-evil\", path = \"../core\" }\n",
                ),
            ),
            (
                "registry dependency",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[dependencies]\nprobe = { version = \"1\", registry = \"probe\" }\n",
                ),
            ),
            (
                "feature enabling a path dependency feature",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[features]\nprobe = [\"core/probe\"]\n",
                ),
            ),
            (
                "required features on the binary",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "required-features = [\"probe\"]\n",
                ),
            ),
            (
                "package metadata",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[package.metadata]\nprobe = true\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                ),
            ),
            (
                "profile build override",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[profile.dev.build-override]\nopt-level = 3\n",
                ),
            ),
            (
                "public dependency",
                concat!(
                    "[package]\n",
                    "autobins = false\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                    "[dependencies]\ncore = { path = \"../core\", public = true }\n",
                ),
            ),
            (
                "quoted package with discovery on",
                concat!(
                    "[\"package\"]\n",
                    "autobins = true\nautoexamples = false\n",
                    "autotests = false\nautobenches = false\n",
                    "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
                ),
            ),
        ] {
            assert!(check_manifest(manifest).is_err(), "{name} is rejected");
        }
        for (name, manifest) in [
            (
                "root patch",
                "[workspace]\nmembers = [\"crates/gpui\"]\n[patch.crates-io]\nserde = { path = \"probe\" }\n",
            ),
            (
                "root workspace path dependency",
                "[workspace]\nmembers = [\"crates/gpui\"]\n[workspace.dependencies]\nserde = { path = \"probe\" }\n",
            ),
            (
                "root members drift",
                "[workspace]\nmembers = [\"crates/gpui\", \"probe-member\"]\n",
            ),
            (
                "root default members drift",
                "[workspace]\ndefault-members = [\"crates/gpui\"]\n",
            ),
            (
                "root profile build override",
                "[workspace]\n[profile.release.build-override]\nopt-level = 3\n",
            ),
            (
                "root workspace dependency feature drift",
                "[workspace]\n[workspace.dependencies]\nserde = { version = \"1\", features = [\"derive\", \"probe\"] }\n",
            ),
            (
                "root workspace lints drift",
                "[workspace]\n[workspace.lints.probe]\nlevel = \"allow\"\n",
            ),
            (
                "root workspace package build",
                "[workspace]\n[workspace.package]\nbuild = \"probe.rs\"\n",
            ),
            (
                "root workspace new dependency",
                "[workspace]\nmembers = [\"crates/gpui\"]\n[workspace.dependencies]\nprobe = \"1\"\n",
            ),
        ] {
            assert!(check_root_manifest(manifest).is_err(), "{name} is rejected");
        }
        // The pinned paths themselves stand: the
        // seven workspace crates at their own
        // directories, in any dependency table.
        assert!(check_manifest(concat!(
            "[package]\n",
            "autobins = false\nautoexamples = false\n",
            "autotests = false\nautobenches = false\n",
            "[[bin]]\nname = \"whatNext-gpui\"\npath = \"src/main.rs\"\n",
            "[dependencies]\ncore = { path = \"../core\" }\n",
            "store = { path = \"../store\", optional = true }\n",
            "[target.'cfg(unix)'.dependencies]\nbackend = { path = \"../backend\", default-features = false }\n",
        ))
        .is_ok());
    }

    // ------------------------------------------------------------
    // AST lookup guard. The text scan this replaced kept
    // missing ordinary Rust forms (plain module paths,
    // alias chains, re-exports, macro wrappers, indirect
    // static keys), one critic round per form. This guard
    // parses every scanned source with syn and taints
    // both sides of a lookup. The callee resolves
    // through imports (raw identifiers included), alias
    // chains, re-exports, function-pointer and closure
    // bindings, containers (Box, Rc, Arc and kin),
    // Deref, a closure or function returning the
    // lookup, crate-defined wrappers (a parameter, or
    // a method receiver, flowing into a lookup: free
    // function, method or macro_rules) and generic
    // wrappers, whose callee parameter settles at the
    // call site against the callable actually passed.
    // Every statically named key argument folds through
    // the same taint: literal, let/const/static and
    // thread_local binding in any file, associated fn
    // and const, branch, match and if-let pattern,
    // iterator element, container, custom Index, array
    // or tuple or struct field, concat, fully literal
    // format, string transforms and mutation building
    // the key, a macro expanding to it, and a crate
    // function or method returning it, bound from the
    // arguments actually passed. The manifest pin
    // parses TOML, so no spelling of an extra target
    // or a build script slips past it.
    // A static form it does not recognise is an error,
    // never a silent pass, so a new form fails loud here
    // instead of painting a raw key. What stands outside,
    // stated plainly: a genuinely runtime key (a
    // parameter, a field, an external function or macro
    // expansion) is not verified against the table its
    // lookup searches; the dotted inventory below asserts
    // the literal resolves in some table where it is
    // named. A format key with a runtime hole joins the
    // pinned template inventory, its value unverified.
    // ------------------------------------------------------------

    use std::collections::{BTreeSet, HashMap, HashSet};

    // The guard walks files and definitions in
    // parallel, so everything it stores must be Sync.
    // syn nodes are not (their spans wrap Rc), so a
    // stored body, const value, closure body and macro
    // rule stand as token text and parse back on the
    // thread that folds them.
    fn token_text<T: quote::ToTokens>(node: &T) -> std::sync::Arc<str> {
        node.to_token_stream().to_string().into()
    }

    /// Whether an item compiles only under test. The
    /// enumeration covers shipped code: a `cfg(test)`
    /// item cannot paint in the shipped binary, and
    /// the guard's own verification lookups over the
    /// keys it enumerated stand in such a module, so
    /// enumerating it would fail the guard on itself.
    /// Only the exact `cfg(test)` form stands
    /// excluded; a wider cfg that also compiles
    /// shipped still enumerates.
    fn cfg_test_only(attrs: &[syn::Attribute]) -> bool {
        attrs.iter().any(|attr| {
            attr.path().is_ident("cfg")
                && attr
                    .meta
                    .require_list()
                    .is_ok_and(|list| list.tokens.to_string().trim() == "test")
        })
    }

    fn item_attrs(item: &syn::Item) -> &[syn::Attribute] {
        match item {
            syn::Item::Const(item) => &item.attrs,
            syn::Item::Enum(item) => &item.attrs,
            syn::Item::ExternCrate(item) => &item.attrs,
            syn::Item::Fn(item) => &item.attrs,
            syn::Item::ForeignMod(item) => &item.attrs,
            syn::Item::Impl(item) => &item.attrs,
            syn::Item::Macro(item) => &item.attrs,
            syn::Item::Mod(item) => &item.attrs,
            syn::Item::Static(item) => &item.attrs,
            syn::Item::Struct(item) => &item.attrs,
            syn::Item::Trait(item) => &item.attrs,
            syn::Item::TraitAlias(item) => &item.attrs,
            syn::Item::Type(item) => &item.attrs,
            syn::Item::Union(item) => &item.attrs,
            syn::Item::Use(item) => &item.attrs,
            _ => &[],
        }
    }

    fn parse_expr_text(text: &str) -> syn::Expr {
        syn::parse_str(text).expect("stored token text parses back")
    }

    fn parse_block_text(text: &str) -> syn::Block {
        syn::parse_str(text).expect("stored token text parses back")
    }

    type Owner = String;
    type ModulePath = Vec<String>;
    // (file, value, declared type, element type)
    type ConstDef = (String, std::sync::Arc<str>, Option<String>, Option<String>);
    // (arity, param index, owner, impl type, file)
    type MethodFlow = (usize, usize, Owner, Option<String>, String);
    type LookupKeys = (Vec<(String, Owner, String)>, Vec<(String, String)>, Vec<String>);
    // A classify/eval memoisation key: expression
    // fingerprint, referenced binding versions, flow
    // mode, self-type depth and resolution context.
    type CacheKey = (u64, Vec<(String, u64)>, bool, usize, u64);

    #[derive(Clone, Debug, PartialEq)]
    enum KeyEval {
        Keys(Vec<String>),
        Runtime,
        Format(String),
    }

    impl KeyEval {
        fn merge(self, other: KeyEval) -> KeyEval {
            match (self, other) {
                (KeyEval::Keys(mut a), KeyEval::Keys(b)) => {
                    // A set, not a multiset: the same key
                    // reaching one lookup through several
                    // merged alternatives names it once.
                    // Without this, merged bounds multiply
                    // duplicate keys at every widening and
                    // the enumeration counts copies, not
                    // sites.
                    // A builder chain unions every key
                    // named under it; past a cap the set
                    // collapses to a sentinel that fails
                    // any table it reaches, so the union
                    // stays fail-closed without growing
                    // quadratic in chain depth. No real
                    // lookup names this many keys.
                    if a.len() + b.len() > 512 {
                        return KeyEval::Keys(vec!["\u{0}tainted".to_owned()]);
                    }
                    if a.len() + b.len() > 32 {
                        let mut seen: std::collections::HashSet<String> =
                            a.iter().cloned().collect();
                        for key in b {
                            if seen.insert(key.clone()) {
                                a.push(key);
                            }
                        }
                    } else {
                        for key in b {
                            if !a.contains(&key) {
                                a.push(key);
                            }
                        }
                    }
                    KeyEval::Keys(a)
                }
                (KeyEval::Keys(a), _) => KeyEval::Keys(a),
                (_, KeyEval::Keys(b)) => KeyEval::Keys(b),
                (KeyEval::Format(a), _) => KeyEval::Format(a),
                (_, KeyEval::Format(b)) => KeyEval::Format(b),
                _ => KeyEval::Runtime,
            }
        }
    }

    #[derive(Clone, Debug)]
    struct Callee {
        owner: Owner,
        key_args: Vec<usize>,
    }

    #[derive(Clone, Default)]
    struct Bound {
        keys: Option<KeyEval>,
        callee: Option<Vec<Callee>>,
        // Shared, not deep-cloned: a bound clones at
        // every binding, merge and cache hit, and
        // deep-cloning element/field trees and closure
        // bodies made the guard quadratic in table size.
        elems: Option<std::sync::Arc<Vec<Bound>>>,
        fields: Option<std::sync::Arc<Vec<(String, Bound)>>>,
        closure: Option<ClosureBound>,
        // The nominal type this binding carries, and
        // its element type for a collection, so a
        // method call resolves to the impl it names
        // instead of every same-named method in the
        // crate.
        type_name: Option<String>,
        elem_type: Option<String>,
        // The value a container wraps (Box, Cell, Rc,
        // Arc, Mutex, Option, Cow and kin), so a lookup
        // callee or a static key taints through the
        // wrapper instead of stopping at its constructor.
        inner: Option<std::sync::Arc<Bound>>,
        // For a closure that calls one of its parameters
        // with another as the key: (callee parameter,
        // key parameter) pairs, settled at the call site
        // against the callee actually passed.
        generic: Vec<(usize, GenericKey)>,
        // The static numeric values this binding can
        // carry (a byte, a code point, an index), so
        // arithmetic on a static element folds to the
        // character it names instead of widening to
        // runtime at the first operator.
        num: Option<Vec<u64>>,
    }

    /// The bound every alternative can be: static keys
    /// union, callees union, elements and fields merged
    /// position by position, a type only when all agree.
    /// Branch, match, iterator-element and return merges
    /// all widen through here, never narrow.
    fn merge_bounds(bounds: Vec<Bound>) -> Bound {
        if bounds.len() == 1 {
            return bounds.into_iter().next().expect("one bound");
        }
        let mut merged = Bound::default();
        let mut keys: Option<KeyEval> = None;
        let mut callees: Vec<Callee> = Vec::new();
        let mut type_name: Option<Option<String>> = None;
        let mut elem_type: Option<Option<String>> = None;
        let mut elems: Option<Vec<Bound>> = None;
        let mut fields: Option<Vec<(String, Bound)>> = None;
        let mut inners: Vec<Bound> = Vec::new();
        for bound in bounds {
            if let Some(bound_keys) = bound.keys {
                keys = Some(match keys {
                    Some(current) => current.merge(bound_keys),
                    None => bound_keys,
                });
            }
            if let Some(bound_callees) = bound.callee {
                for callee in bound_callees {
                    if !callees.iter().any(|seen: &Callee| {
                        seen.owner == callee.owner && seen.key_args == callee.key_args
                    }) {
                        callees.push(callee);
                    }
                }
            }
            match &type_name {
                None => type_name = Some(bound.type_name.clone()),
                Some(current) if *current != bound.type_name => type_name = Some(None),
                _ => {}
            }
            match &elem_type {
                None => elem_type = Some(bound.elem_type.clone()),
                Some(current) if *current != bound.elem_type => elem_type = Some(None),
                _ => {}
            }
            match (&mut elems, bound.elems) {
                (None, Some(bound_elems)) => {
                    elems = Some(
                        std::sync::Arc::try_unwrap(bound_elems).unwrap_or_else(|rc| (*rc).clone()),
                    )
                }
                (Some(current), Some(bound_elems)) if current.len() == bound_elems.len() => {
                    for (slot, elem) in current.iter_mut().zip(bound_elems.iter().cloned()) {
                        let taken = std::mem::take(slot);
                        *slot = merge_bounds(vec![taken, elem]);
                    }
                }
                (Some(_), _) => elems = None,
                _ => {}
            }
            match (&mut fields, bound.fields) {
                (None, Some(bound_fields)) => {
                    fields = Some(
                        std::sync::Arc::try_unwrap(bound_fields).unwrap_or_else(|rc| (*rc).clone()),
                    )
                }
                (Some(current), Some(bound_fields)) => {
                    for (name, field) in bound_fields.iter().cloned() {
                        match current.iter_mut().find(|(seen, _)| *seen == name) {
                            Some((_, slot)) => {
                                let taken = std::mem::take(slot);
                                *slot = merge_bounds(vec![taken, field]);
                            }
                            None => current.push((name, field)),
                        }
                    }
                }
                _ => {}
            }
            if let Some(inner) = bound.inner {
                inners.push(std::sync::Arc::try_unwrap(inner).unwrap_or_else(|rc| (*rc).clone()));
            }
            for pair in bound.generic {
                if !merged.generic.contains(&pair) {
                    merged.generic.push(pair);
                }
            }
            if let Some(values) = bound.num {
                let slot = merged.num.get_or_insert_with(Vec::new);
                for value in values {
                    if !slot.contains(&value) && slot.len() < 512 {
                        slot.push(value);
                    }
                }
            }
        }
        merged.keys = keys;
        merged.callee = if callees.is_empty() { None } else { Some(callees) };
        merged.type_name = type_name.flatten();
        merged.elem_type = elem_type.flatten();
        merged.elems = elems.map(std::sync::Arc::new);
        merged.fields = fields.map(std::sync::Arc::new);
        merged.inner =
            if inners.is_empty() { None } else { Some(std::sync::Arc::new(merge_bounds(inners))) };
        merged
    }

    /// A container bound around `inner`: the wrapped
    /// value's keys, callees, elements and fields stay
    /// reachable through the wrapper.
    fn wrapped_bound(inner: Bound, type_name: Option<String>) -> Bound {
        Bound {
            keys: inner.keys.clone(),
            callee: inner.callee.clone(),
            elems: inner.elems.clone(),
            fields: inner.fields.clone(),
            closure: inner.closure.clone(),
            type_name,
            elem_type: inner.type_name.clone(),
            generic: inner.generic.clone(),
            num: inner.num.clone(),
            inner: Some(std::sync::Arc::new(inner)),
        }
    }

    /// The fail-closed sentinel bound: a static value
    /// passed through a form the guard cannot fold
    /// exactly, so any lookup it reaches names a key
    /// no table carries and fails there instead of
    /// passing as a runtime key.
    fn tainted_bound() -> Bound {
        Bound { keys: Some(KeyEval::Keys(vec!["\u{0}tainted".to_owned()])), ..Bound::default() }
    }

    fn bound_tainted(bound: &Bound) -> bool {
        matches!(&bound.keys, Some(KeyEval::Keys(keys)) if keys.iter().any(|key| key.contains('\u{0}')))
    }

    /// Whether a bound statically is anything: a key
    /// value, a callee, a numeric value, or an element,
    /// field or wrapped value that is. A closure counts,
    /// since its body can return the static value it
    /// captured. A purely runtime bound is none of
    /// these, and an unknown form over it stays runtime.
    fn bound_has_static(bound: &Bound) -> bool {
        if matches!(bound.keys, Some(KeyEval::Keys(_) | KeyEval::Format(_)))
            || bound.callee.is_some()
            || bound.closure.is_some()
            || bound.num.is_some()
            || !bound.generic.is_empty()
        {
            return true;
        }
        let elems_static =
            bound.elems.as_ref().is_some_and(|elems| elems.iter().any(bound_has_static));
        let fields_static = bound
            .fields
            .as_ref()
            .is_some_and(|fields| fields.iter().any(|(_, field)| bound_has_static(field)));
        let inner_static = bound.inner.as_ref().is_some_and(|inner| bound_has_static(inner));
        elems_static || fields_static || inner_static
    }

    /// The names a pattern binds, however it
    /// destructures: a tuple, struct, enum payload or
    /// slice pattern binds each name inside it to a
    /// part of the argument, so a wrapper flow through
    /// any of them names the whole argument.
    fn pattern_idents(pat: &syn::Pat) -> Vec<String> {
        struct Idents(Vec<String>);
        impl<'ast> syn::visit::Visit<'ast> for Idents {
            fn visit_pat_ident(&mut self, pat: &'ast syn::PatIdent) {
                self.0.push(ident_name(&pat.ident));
                syn::visit::visit_pat_ident(self, pat);
            }
        }
        let mut idents = Idents(Vec::new());
        syn::visit::visit_pat(&mut idents, pat);
        idents.0
    }

    /// A structural fingerprint of an expression and
    /// the names it references, for the classify and
    /// eval memoisation: the same subtree under the
    /// same bindings classifies the same, however it
    /// was reached.
    fn expr_fingerprint(expr: &syn::Expr) -> (u64, Vec<String>) {
        struct Fingerprint {
            hash: u64,
            names: Vec<String>,
        }
        impl Fingerprint {
            fn mix(&mut self, bytes: &[u8]) {
                for byte in bytes {
                    self.hash ^= u64::from(*byte);
                    self.hash = self.hash.wrapping_mul(0x0000_0100_0000_01b3);
                }
                self.hash ^= 0xff;
                self.hash = self.hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
            fn tokens(&mut self, tokens: &proc_macro2::TokenStream) {
                for tree in tokens.clone() {
                    match tree {
                        proc_macro2::TokenTree::Group(group) => {
                            self.mix(b"group");
                            self.tokens(&group.stream());
                        }
                        proc_macro2::TokenTree::Ident(ident) => {
                            let name = ident_name(&ident);
                            self.mix(name.as_bytes());
                            self.names.push(name);
                        }
                        proc_macro2::TokenTree::Punct(punct) => {
                            self.mix(&[punct.as_char() as u8]);
                        }
                        proc_macro2::TokenTree::Literal(literal) => {
                            self.mix(literal.to_string().as_bytes());
                        }
                    }
                }
            }
        }
        impl<'ast> syn::visit::Visit<'ast> for Fingerprint {
            fn visit_expr(&mut self, expr: &'ast syn::Expr) {
                let kind = match expr {
                    syn::Expr::MethodCall(call) => {
                        self.mix(ident_name(&call.method).as_bytes());
                        "method"
                    }
                    syn::Expr::Call(_) => "call",
                    syn::Expr::Path(path) => {
                        let segments = path_segments_expr(path);
                        if segments.len() == 1 {
                            self.names.push(segments[0].clone());
                        }
                        for segment in &segments {
                            self.mix(segment.as_bytes());
                        }
                        "path"
                    }
                    syn::Expr::Lit(_) => "lit",
                    syn::Expr::Closure(_) => "closure",
                    syn::Expr::Macro(_) => "macro",
                    syn::Expr::Binary(binary) => {
                        self.mix(token_text(&binary.op).as_bytes());
                        "binary"
                    }
                    syn::Expr::Unary(unary) => {
                        self.mix(token_text(&unary.op).as_bytes());
                        "unary"
                    }
                    syn::Expr::Array(_) => "array",
                    syn::Expr::Tuple(_) => "tuple",
                    syn::Expr::Struct(_) => "struct",
                    syn::Expr::Field(field) => {
                        if let syn::Member::Named(name) = &field.member {
                            self.mix(ident_name(name).as_bytes());
                        }
                        "field"
                    }
                    syn::Expr::Index(_) => "index",
                    syn::Expr::Block(_) => "block",
                    syn::Expr::If(_) => "if",
                    syn::Expr::Match(_) => "match",
                    syn::Expr::Reference(_) => "reference",
                    syn::Expr::Cast(_) => "cast",
                    syn::Expr::Paren(_) => "paren",
                    syn::Expr::Group(_) => "group",
                    syn::Expr::Await(_) => "await",
                    syn::Expr::Try(_) => "try",
                    syn::Expr::Unsafe(_) => "unsafe",
                    syn::Expr::Async(_) => "async",
                    syn::Expr::Const(_) => "const",
                    syn::Expr::Loop(_) => "loop",
                    syn::Expr::ForLoop(_) => "for",
                    syn::Expr::While(_) => "while",
                    syn::Expr::Range(_) => "range",
                    syn::Expr::Repeat(_) => "repeat",
                    syn::Expr::Assign(_) => "assign",
                    syn::Expr::Let(_) => "let",
                    syn::Expr::Return(_) => "return",
                    syn::Expr::Break(_) => "break",
                    syn::Expr::Continue(_) => "continue",
                    _ => "other",
                };
                self.mix(kind.as_bytes());
                syn::visit::visit_expr(self, expr);
            }
            fn visit_lit_str(&mut self, lit: &'ast syn::LitStr) {
                self.mix(lit.value().as_bytes());
            }
            fn visit_lit_byte_str(&mut self, lit: &'ast syn::LitByteStr) {
                self.mix(&lit.value());
            }
            fn visit_lit_char(&mut self, lit: &'ast syn::LitChar) {
                self.mix(lit.value().to_string().as_bytes());
            }
            fn visit_lit_byte(&mut self, lit: &'ast syn::LitByte) {
                self.mix(&[lit.value()]);
            }
            fn visit_lit_int(&mut self, lit: &'ast syn::LitInt) {
                self.mix(lit.base10_digits().as_bytes());
            }
            fn visit_ident(&mut self, ident: &'ast syn::Ident) {
                self.mix(ident_name(ident).as_bytes());
            }
            fn visit_macro(&mut self, mac: &'ast syn::Macro) {
                self.tokens(&mac.tokens);
                syn::visit::visit_macro(self, mac);
            }
        }
        let mut fingerprint = Fingerprint { hash: 0xcbf2_9ce4_8422_2325, names: Vec::new() };
        syn::visit::visit_expr(&mut fingerprint, expr);
        fingerprint.names.sort();
        fingerprint.names.dedup();
        (fingerprint.hash, fingerprint.names)
    }

    fn parse_pat_text(text: &str) -> syn::Pat {
        syn::parse::Parser::parse_str(syn::Pat::parse_single, text)
            .unwrap_or_else(|_| syn::parse_quote!(_))
    }

    #[derive(Clone)]
    struct FnDef {
        file: String,
        module: ModulePath,
        name: String,
        arity: usize,
        // Parameter patterns as token text, so a
        // destructuring parameter binds its parts
        // from the argument actually passed.
        params: Vec<String>,
        body: Option<std::sync::Arc<str>>,
        is_method: bool,
        self_type: Option<String>,
        return_type: Option<String>,
        return_elem: Option<String>,
        // Computed once at record time: the identity
        // fingerprints the body's string literals, and
        // recomputing it at every call site made the
        // guard quadratic in body size.
        identity: String,
        // Identifiers the body names, for the wrapper
        // fixpoint: a definition can only gain a flow
        // when a name it mentions settles as a wrapper.
        idents: std::sync::Arc<HashSet<String>>,
    }

    #[derive(Clone)]
    enum PatternSlot {
        Fixed(String),
        // Metavars bound once per repetition, with the
        // separator the repetition carries, if any.
        Repeat(Vec<String>, Option<char>),
    }

    #[derive(Clone)]
    struct MacroDef {
        // Named for the parse record; the expansion reads
        // the rules and patterns below, not these two.
        #[allow(dead_code)]
        file: String,
        #[allow(dead_code)]
        metavars: Vec<String>,
        // (metavars, body tokens) per rule, so an
        // invocation that expands to a key or a callee
        // folds by substitution instead of passing as an
        // unknown macro.
        rules: Vec<(Vec<String>, std::sync::Arc<str>)>,
        // The pattern shape per rule, parallel to
        // `rules`: which metavars are fixed arguments
        // and which repeat, so a repetition wrapping a
        // lookup binds every invocation argument it
        // expands over, not only the first.
        patterns: Vec<Vec<PatternSlot>>,
        // (owner, metavar feeding the key) per lookup in
        // the body, plus literal keys named in the body.
        wrappers: Vec<(Owner, String)>,
        literal_keys: Vec<(Owner, String)>,
        declares_module: bool,
    }

    struct Guard {
        files: Vec<(String, String)>,
        top_modules: BTreeSet<String>,
        // Per file: imported name to absolute target
        // segments (starting at crate), and glob targets.
        uses: HashMap<String, HashMap<String, Vec<String>>>,
        globs: HashMap<String, Vec<Vec<String>>>,
        // (module, exported name) to absolute target.
        reexports: HashMap<(ModulePath, String), Vec<String>>,
        consts: HashMap<(ModulePath, String), ConstDef>,
        assoc_consts: HashMap<(String, String), ConstDef>,
        struct_fields: HashMap<(String, String), (Option<String>, Option<String>)>,
        trait_names: HashSet<String>,
        // Types this crate declares, so a variant or
        // tuple-struct constructor retains its exact
        // arguments while an external constructor
        // over a static argument fails closed.
        type_names: HashSet<String>,
        fns: HashMap<(ModulePath, String), Vec<FnDef>>,
        methods: HashMap<String, Vec<FnDef>>,
        macros: HashMap<String, MacroDef>,
        // (module, name, arity) to (param index, owner).
        fn_wrappers: HashMap<(ModulePath, String, usize), Vec<(usize, Owner)>>,
        // Method name to (arity, param index, owner,
        // impl type, file).
        method_wrappers: HashMap<String, Vec<MethodFlow>>,
        // thread_local statics by (module, name).
        thread_locals: HashMap<(ModulePath, String), ConstDef>,
        // Generic wrappers: a function calling one
        // parameter (optionally through a field) with
        // another as the key, by (module, name, arity)
        // to (callee parameter, callee field, key
        // parameter). Settled at the call site against
        // the callee actually passed.
        fn_generic_wrappers: FnGenericWrappers,
        // The method form: a method calling a field of
        // self with a parameter as the key, by method
        // name to (arity, key parameter, self field,
        // impl type, file).
        method_generic_wrappers: MethodGenericWrappers,
        // Memoised folds: a definition's return bound
        // and returned keys, and a const's bound, are
        // recomputed at every call site otherwise, which
        // is exponential over the call graph.
        // Indexes over the wrapper maps, rebuilt after
        // compute_wrappers: scanning every wrapper entry
        // at every call site made the walk quadratic in
        // the wrapper count.
        generic_wrapper_names: HashSet<String>,
        wrapper_names: HashSet<String>,
        method_wrapper_names: HashSet<String>,
        macro_wrapper_names: HashSet<String>,
        const_names: HashSet<String>,
        fn_names: HashSet<String>,
        fn_wrappers_by_name: HashMap<(ModulePath, String), Vec<(usize, Owner)>>,
        return_bound_cache: std::sync::Mutex<HashMap<String, Bound>>,
        eval_returns_cache: std::sync::Mutex<HashMap<String, KeyEval>>,
        const_bound_cache: std::sync::Mutex<HashMap<String, Bound>>,
    }

    fn fn_def_identity(definition: &FnDef) -> String {
        use std::hash::{Hash, Hasher};
        let fingerprint = definition.body.as_ref().map(|body| {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            body.hash(&mut hasher);
            format!("{}|{:x}", body.len(), hasher.finish())
        });
        format!(
            "{}|{}|{}|{}|{:?}|{:?}",
            definition.file,
            definition.module.join("::"),
            definition.name,
            definition.arity,
            definition.self_type,
            fingerprint
        )
    }

    fn bound_signature(bound: &Bound) -> String {
        format!(
            "{:?}|{:?}|{:?}",
            bound.keys,
            bound
                .callee
                .as_ref()
                .map(|callees| callees.iter().map(|callee| &callee.owner).collect::<Vec<_>>()),
            bound.type_name
        )
    }

    /// Where a generic wrapper's callee comes from.
    #[derive(Clone, Debug, PartialEq)]
    enum GenericCallee {
        Param(usize),
        ParamField(usize, String),
        SelfField(String),
    }

    /// The key a generic wrapper feeds its callee: one
    /// of its own parameters, or a literal it names.
    #[derive(Clone, Debug, PartialEq)]
    enum GenericKey {
        Param(usize),
        Literal(String),
    }

    /// A closure binding: parameter names and body text.
    type ClosureBound = std::sync::Arc<(Vec<String>, std::sync::Arc<str>)>;
    /// Generic function wrappers by (module, name, arity)
    /// to (callee parameter, callee field, key).
    type FnGenericWrappers =
        HashMap<(ModulePath, String, usize), Vec<(usize, Option<String>, GenericKey)>>;
    /// Generic method wrappers by name to (arity, key,
    /// self field, impl type, file).
    type MethodGenericWrappers =
        HashMap<String, Vec<(usize, GenericKey, String, Option<String>, String)>>;
    /// Where a definition's parameters flow: callee
    /// positions and generic-wrapper positions.
    type ParamFlows = (Vec<(usize, Owner)>, Vec<(GenericCallee, GenericKey)>);

    fn ident_name(ident: &syn::Ident) -> String {
        // Raw identifiers name the same module or item:
        // r#virtual is the virtual module and file.
        ident.to_string().strip_prefix("r#").map(str::to_owned).unwrap_or_else(|| ident.to_string())
    }

    fn path_segments(path: &syn::Path) -> Vec<String> {
        path.segments.iter().map(|segment| ident_name(&segment.ident)).collect()
    }

    /// Path segments with the qself type first:
    /// <ProbeS2 as ProbeTK>::K names ProbeS2, then
    /// ProbeTK, then K, so associated consts and UFCS
    /// resolve against either owner.
    fn path_segments_expr(path: &syn::ExprPath) -> Vec<String> {
        let mut segments: Vec<String> = Vec::new();
        if let Some(qself) = &path.qself {
            if let syn::Type::Path(ty) = &*qself.ty {
                if let Some(segment) = ty.path.segments.last() {
                    segments.push(ident_name(&segment.ident));
                }
            }
        }
        segments.extend(path_segments(&path.path));
        segments
    }

    fn module_of_file(file: &str) -> ModulePath {
        let stem = file.rsplit('/').next().unwrap_or(file).strip_suffix(".rs").unwrap_or(file);
        if matches!(stem, "lib" | "main" | "mod") {
            vec!["crate".to_owned()]
        } else {
            vec!["crate".to_owned(), stem.to_owned()]
        }
    }

    /// The nominal and element type names a type
    /// spelling carries: `Vec<Row>` is (Vec, Row),
    /// `&[Row]` is (None, Row), `Row` is (Row, None).
    fn type_names(ty: &syn::Type) -> (Option<String>, Option<String>) {
        match ty {
            syn::Type::Path(path) => {
                let Some(segment) = path.path.segments.last() else {
                    return (None, None);
                };
                let elem = match &segment.arguments {
                    syn::PathArguments::AngleBracketed(args) => args
                        .args
                        .iter()
                        .find_map(|arg| match arg {
                            syn::GenericArgument::Type(inner) => Some(type_names(inner)),
                            _ => None,
                        })
                        .and_then(|(name, _)| name),
                    _ => None,
                };
                (Some(ident_name(&segment.ident)), elem)
            }
            syn::Type::Reference(reference) => type_names(&reference.elem),
            syn::Type::Paren(paren) => type_names(&paren.elem),
            syn::Type::Group(group) => type_names(&group.elem),
            syn::Type::Slice(slice) => (None, type_names(&slice.elem).0),
            syn::Type::Array(array) => (None, type_names(&array.elem).0),
            _ => (None, None),
        }
    }

    fn terminal_owner(absolute: &[String]) -> Option<(Owner, Vec<usize>)> {
        let segments: Vec<&str> = absolute.iter().map(String::as_str).collect();
        match segments.as_slice() {
            ["crate", "i18n", "t" | "tf" | "try_t"] => Some(("central".into(), vec![0])),
            ["crate", "i18n", "plural"] => Some(("central".into(), vec![0, 1])),
            ["crate", module @ ("calls" | "channels" | "communities" | "status"), "s" | "sf"] => {
                Some(((*module).into(), vec![0]))
            }
            _ => None,
        }
    }

    fn is_terminal_fn(module: &[String], name: &str) -> bool {
        let mut absolute: Vec<String> = module.to_vec();
        absolute.push(name.to_owned());
        terminal_owner(&absolute).is_some()
    }

    impl Guard {
        fn build(sources: &[(&str, &str)]) -> Result<Guard, String> {
            let mut guard = Guard {
                files: Vec::new(),
                top_modules: BTreeSet::new(),
                uses: HashMap::new(),
                globs: HashMap::new(),
                reexports: HashMap::new(),
                consts: HashMap::new(),
                assoc_consts: HashMap::new(),
                struct_fields: HashMap::new(),
                trait_names: HashSet::new(),
                type_names: HashSet::new(),
                fns: HashMap::new(),
                methods: HashMap::new(),
                macros: HashMap::new(),
                fn_wrappers: HashMap::new(),
                method_wrappers: HashMap::new(),
                thread_locals: HashMap::new(),
                fn_generic_wrappers: HashMap::new(),
                method_generic_wrappers: HashMap::new(),
                generic_wrapper_names: HashSet::new(),
                wrapper_names: HashSet::new(),
                method_wrapper_names: HashSet::new(),
                macro_wrapper_names: HashSet::new(),
                const_names: HashSet::new(),
                fn_names: HashSet::new(),
                fn_wrappers_by_name: HashMap::new(),
                return_bound_cache: std::sync::Mutex::new(HashMap::new()),
                eval_returns_cache: std::sync::Mutex::new(HashMap::new()),
                const_bound_cache: std::sync::Mutex::new(HashMap::new()),
            };
            for (file, source) in sources {
                let module = module_of_file(file);
                if module.len() == 2 {
                    guard.top_modules.insert(module[1].clone());
                }
                guard.files.push(((*file).to_owned(), (*source).to_owned()));
            }
            // Collect declarations. Uses resolve in a
            // second pass, once every re-export stands.
            let mut pending_uses: Vec<(String, ModulePath, syn::ItemUse)> = Vec::new();
            for index in 0..guard.files.len() {
                let (file, source) = &guard.files[index];
                let file = file.clone();
                let parsed = syn::parse_file(source)
                    .map_err(|error| format!("{file} does not parse: {error}"))?;
                let module = module_of_file(&file);
                guard.collect_items(&file, &module, &parsed.items, &mut pending_uses);
            }
            for (file, module, item) in pending_uses {
                guard.record_use(&file, &module, &item);
            }
            // Nested items register through both their
            // enclosing item and the block walk; one
            // definition must count once, or a returned
            // key would enumerate twice.
            fn dedup_defs(defs: &mut Vec<FnDef>) {
                let mut seen: Vec<String> = Vec::new();
                defs.retain(|def| {
                    let identity = def.identity.clone();
                    if seen.contains(&identity) {
                        false
                    } else {
                        seen.push(identity);
                        true
                    }
                });
            }
            for defs in guard.fns.values_mut() {
                dedup_defs(defs);
            }
            for defs in guard.methods.values_mut() {
                dedup_defs(defs);
            }
            guard.macro_wrapper_names = guard
                .macros
                .iter()
                .filter(|(_, definition)| !definition.wrappers.is_empty())
                .map(|(name, _)| name.clone())
                .collect();
            guard.const_names = guard
                .consts
                .keys()
                .chain(guard.thread_locals.keys())
                .map(|(_, name)| name.clone())
                .chain(guard.assoc_consts.keys().map(|(_, name)| name.clone()))
                .collect();
            guard.fn_names = guard
                .fns
                .keys()
                .map(|(_, name)| name.clone())
                .chain(guard.methods.keys().cloned())
                .collect();
            guard.compute_wrappers();
            guard.generic_wrapper_names =
                guard.fn_generic_wrappers.keys().map(|(_, name, _)| name.clone()).collect();
            for ((module, name, _), flows) in &guard.fn_wrappers {
                guard
                    .fn_wrappers_by_name
                    .entry((module.clone(), name.clone()))
                    .or_default()
                    .extend(flows.iter().cloned());
            }
            Ok(guard)
        }

        fn collect_items(
            &mut self,
            file: &str,
            module: &ModulePath,
            items: &[syn::Item],
            pending_uses: &mut Vec<(String, ModulePath, syn::ItemUse)>,
        ) {
            for item in items {
                match item {
                    syn::Item::Use(item) => {
                        pending_uses.push((file.to_owned(), module.clone(), item.clone()));
                        if !matches!(item.vis, syn::Visibility::Inherited) {
                            let mut exported = Vec::new();
                            flatten_use_tree(&item.tree, &[], &mut exported);
                            for (target, name) in exported {
                                if let Some(name) = name {
                                    let absolute = self.absolute_use_target(module, &target);
                                    self.reexports.insert((module.clone(), name), absolute);
                                }
                            }
                        }
                    }
                    syn::Item::Mod(item) => {
                        if let Some((_, inner)) = &item.content {
                            let mut child = module.clone();
                            child.push(ident_name(&item.ident));
                            self.collect_items(file, &child, inner, pending_uses);
                        }
                    }
                    syn::Item::Fn(item) => {
                        self.record_fn(file, module, &item.sig, Some(&item.block), false, None);
                        self.collect_block_items(file, module, &item.block, pending_uses);
                    }
                    syn::Item::Impl(item) => {
                        let type_name = type_names(&item.self_ty).0;
                        for impl_item in &item.items {
                            match impl_item {
                                syn::ImplItem::Fn(method) => {
                                    self.record_fn(
                                        file,
                                        module,
                                        &method.sig,
                                        Some(&method.block),
                                        true,
                                        type_name.clone(),
                                    );
                                    self.collect_block_items(
                                        file,
                                        module,
                                        &method.block,
                                        pending_uses,
                                    );
                                }
                                syn::ImplItem::Const(constant) => {
                                    if let Some(type_name) = &type_name {
                                        let (declared, elem) = type_names(&constant.ty);
                                        self.assoc_consts.insert(
                                            (type_name.clone(), ident_name(&constant.ident)),
                                            (
                                                file.to_owned(),
                                                token_text(&constant.expr),
                                                declared,
                                                elem,
                                            ),
                                        );
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    syn::Item::Trait(item) => {
                        self.trait_names.insert(ident_name(&item.ident));
                        for trait_item in &item.items {
                            if let syn::TraitItem::Const(constant) = trait_item {
                                if let Some((_, expr)) = &constant.default {
                                    let (declared, elem) = type_names(&constant.ty);
                                    self.assoc_consts.insert(
                                        (ident_name(&item.ident), ident_name(&constant.ident)),
                                        (file.to_owned(), token_text(expr), declared, elem),
                                    );
                                }
                            }
                            if let syn::TraitItem::Fn(method) = trait_item {
                                self.record_fn(
                                    file,
                                    module,
                                    &method.sig,
                                    method.default.as_ref(),
                                    true,
                                    Some(ident_name(&item.ident)),
                                );
                                if let Some(block) = &method.default {
                                    self.collect_block_items(file, module, block, pending_uses);
                                }
                            }
                        }
                    }
                    syn::Item::Const(item) => {
                        let (declared, elem) = type_names(&item.ty);
                        self.consts.insert(
                            (module.clone(), ident_name(&item.ident)),
                            (file.to_owned(), token_text(&*item.expr), declared, elem),
                        );
                    }
                    syn::Item::Static(item) => {
                        let (declared, elem) = type_names(&item.ty);
                        self.consts.insert(
                            (module.clone(), ident_name(&item.ident)),
                            (file.to_owned(), token_text(&*item.expr), declared, elem),
                        );
                    }
                    syn::Item::Enum(item) => {
                        self.type_names.insert(ident_name(&item.ident));
                    }
                    syn::Item::Union(item) => {
                        self.type_names.insert(ident_name(&item.ident));
                    }
                    syn::Item::Type(item) => {
                        self.type_names.insert(ident_name(&item.ident));
                    }
                    syn::Item::Struct(item) => {
                        self.type_names.insert(ident_name(&item.ident));
                        if let syn::Fields::Named(fields) = &item.fields {
                            for field in &fields.named {
                                if let Some(ident) = &field.ident {
                                    self.struct_fields.insert(
                                        (ident_name(&item.ident), ident_name(ident)),
                                        type_names(&field.ty),
                                    );
                                }
                            }
                        }
                    }
                    syn::Item::Macro(item) => {
                        let macro_name = item
                            .mac
                            .path
                            .segments
                            .last()
                            .map(|segment| ident_name(&segment.ident))
                            .unwrap_or_default();
                        if macro_name == "macro_rules" {
                            if let Some(ident) = &item.ident {
                                let definition = parse_macro_def(file, &item.mac.tokens);
                                self.macros.insert(ident_name(ident), definition);
                            }
                        } else if macro_name == "thread_local" {
                            // The statics inside name their
                            // values like any static; the
                            // with/with_borrow closure then
                            // binds from the same value.
                            if let Ok(parsed) = syn::parse2::<syn::File>(item.mac.tokens.clone()) {
                                for inner in &parsed.items {
                                    if let syn::Item::Static(static_item) = inner {
                                        let (declared, elem) = type_names(&static_item.ty);
                                        let definition = (
                                            file.to_owned(),
                                            token_text(&*static_item.expr),
                                            declared,
                                            elem,
                                        );
                                        self.consts.insert(
                                            (module.clone(), ident_name(&static_item.ident)),
                                            definition.clone(),
                                        );
                                        self.thread_locals.insert(
                                            (module.clone(), ident_name(&static_item.ident)),
                                            definition,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        fn collect_block_items(
            &mut self,
            file: &str,
            module: &ModulePath,
            block: &syn::Block,
            pending_uses: &mut Vec<(String, ModulePath, syn::ItemUse)>,
        ) {
            // Nested items (a fn, use, const or macro
            // inside a body, a block, a closure or a match
            // arm) register under the enclosing module;
            // the approximation only widens resolution,
            // which fails closed. Definitions dedup at
            // build time.
            struct Nested {
                items: Vec<syn::Item>,
            }
            impl<'ast> syn::visit::Visit<'ast> for Nested {
                fn visit_item(&mut self, item: &'ast syn::Item) {
                    self.items.push(item.clone());
                    syn::visit::visit_item(self, item);
                }
            }
            let mut nested = Nested { items: Vec::new() };
            syn::visit::visit_block(&mut nested, block);
            if !nested.items.is_empty() {
                self.collect_items(file, module, &nested.items, pending_uses);
            }
        }

        fn record_fn(
            &mut self,
            file: &str,
            module: &ModulePath,
            sig: &syn::Signature,
            body: Option<&syn::Block>,
            is_method: bool,
            self_type: Option<String>,
        ) {
            let params: Vec<String> = sig
                .inputs
                .iter()
                .map(|input| match input {
                    syn::FnArg::Receiver(_) => "self".to_owned(),
                    syn::FnArg::Typed(typed) => token_text(&*typed.pat).to_string(),
                })
                .collect();
            let (return_type, return_elem) = match &sig.output {
                syn::ReturnType::Type(_, ty) => type_names(ty),
                syn::ReturnType::Default => (None, None),
            };
            let mut definition = FnDef {
                file: file.to_owned(),
                module: module.clone(),
                name: ident_name(&sig.ident),
                arity: sig.inputs.len(),
                params,
                body: body.map(token_text),
                is_method,
                self_type,
                return_type,
                return_elem,
                identity: String::new(),
                idents: std::sync::Arc::new(
                    body.map(|block| {
                        token_text(block)
                            .split(|c: char| !c.is_alphanumeric() && c != '_')
                            .filter(|word| !word.is_empty())
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default(),
                ),
            };
            definition.identity = fn_def_identity(&definition);
            if is_method {
                self.methods.entry(definition.name.clone()).or_default().push(definition);
            } else {
                self.fns
                    .entry((module.clone(), definition.name.clone()))
                    .or_default()
                    .push(definition);
            }
        }

        /// A use target made absolute: crate, self and
        /// super resolve against the declaring module, a
        /// leading known top module is crate-relative,
        /// and a leading imported name substitutes its
        /// own target (the alias chain).
        fn absolute_use_target(&self, module: &ModulePath, target: &[String]) -> Vec<String> {
            self.absolute_path(module, target, None)
        }

        fn absolute_path(
            &self,
            module: &ModulePath,
            segments: &[String],
            file: Option<&str>,
        ) -> Vec<String> {
            if segments.is_empty() {
                return module.to_vec();
            }
            match segments[0].as_str() {
                "crate" | "$crate" => {
                    let mut out = vec!["crate".to_owned()];
                    out.extend(segments[1..].iter().cloned());
                    out
                }
                "self" => {
                    let mut out = module.to_vec();
                    out.extend(segments[1..].iter().cloned());
                    out
                }
                "super" => {
                    let mut out = module.to_vec();
                    let mut rest = segments;
                    while rest.first().is_some_and(|s| s == "super") {
                        if out.len() > 1 {
                            out.pop();
                        }
                        rest = &rest[1..];
                    }
                    out.extend(rest.iter().cloned());
                    out
                }
                first => {
                    if let Some(file) = file {
                        if let Some(imported) = self.uses.get(file).and_then(|map| map.get(first)) {
                            let mut out = imported.clone();
                            out.extend(segments[1..].iter().cloned());
                            return out;
                        }
                    }
                    if self.top_modules.contains(first) {
                        let mut out = vec!["crate".to_owned()];
                        out.extend(segments.iter().cloned());
                        out
                    } else {
                        let mut out = module.to_vec();
                        out.extend(segments.iter().cloned());
                        out
                    }
                }
            }
        }

        fn record_use(&mut self, file: &str, module: &ModulePath, item: &syn::ItemUse) {
            let mut flattened = Vec::new();
            flatten_use_tree(&item.tree, &[], &mut flattened);
            for (target, name) in flattened {
                match name {
                    Some(name) => {
                        // Resolve a leading alias against
                        // imports already recorded in this
                        // file, iterating so a chain of
                        // aliases settles.
                        let mut absolute = self.absolute_path(module, &target, Some(file));
                        for _ in 0..8 {
                            let Some(next) = self.expand_reexport(&absolute) else {
                                break;
                            };
                            absolute = next;
                        }
                        self.uses.entry(file.to_owned()).or_default().insert(name, absolute);
                    }
                    None => {
                        let absolute = self.absolute_path(module, &target, Some(file));
                        self.globs.entry(file.to_owned()).or_default().push(absolute);
                    }
                }
            }
        }

        /// One re-export step: `crate::a11y::translate_re`
        /// where a11y re-exports it becomes its target.
        fn expand_reexport(&self, absolute: &[String]) -> Option<Vec<String>> {
            if absolute.len() < 3 {
                return None;
            }
            let (module, name) = absolute.split_at(absolute.len() - 1);
            self.reexports.get(&(module.to_vec(), name[0].clone())).cloned()
        }

        fn resolve_absolute(&self, mut absolute: Vec<String>) -> Vec<String> {
            for _ in 0..8 {
                let Some(next) = self.expand_reexport(&absolute) else {
                    break;
                };
                absolute = next;
            }
            absolute
        }
    }

    /// Flatten a use tree into (target segments, bound
    /// name); a glob binds no name.
    fn flatten_use_tree(
        tree: &syn::UseTree,
        prefix: &[String],
        out: &mut Vec<(Vec<String>, Option<String>)>,
    ) {
        match tree {
            syn::UseTree::Path(path) => {
                let mut next = prefix.to_vec();
                next.push(ident_name(&path.ident));
                flatten_use_tree(&path.tree, &next, out);
            }
            syn::UseTree::Name(name) => {
                if ident_name(&name.ident) == "self" {
                    out.push((prefix.to_vec(), prefix.last().cloned()));
                } else {
                    let mut target = prefix.to_vec();
                    target.push(ident_name(&name.ident));
                    out.push((target, Some(ident_name(&name.ident))));
                }
            }
            syn::UseTree::Rename(rename) => {
                if ident_name(&rename.ident) == "self" {
                    out.push((prefix.to_vec(), Some(ident_name(&rename.rename))));
                } else {
                    let mut target = prefix.to_vec();
                    target.push(ident_name(&rename.ident));
                    out.push((target, Some(ident_name(&rename.rename))));
                }
            }
            syn::UseTree::Glob(_) => out.push((prefix.to_vec(), None)),
            syn::UseTree::Group(group) => {
                for item in &group.items {
                    flatten_use_tree(item, prefix, out);
                }
            }
        }
    }

    /// Split a token stream at top-level commas.
    fn split_token_commas(tokens: &proc_macro2::TokenStream) -> Vec<proc_macro2::TokenStream> {
        let mut parts = Vec::new();
        let mut current = proc_macro2::TokenStream::new();
        for tree in tokens.clone() {
            match &tree {
                proc_macro2::TokenTree::Punct(punct) if punct.as_char() == ',' => {
                    parts.push(current);
                    current = proc_macro2::TokenStream::new();
                }
                _ => current.extend([tree]),
            }
        }
        if !current.is_empty() {
            parts.push(current);
        }
        parts
    }

    fn split_token_separator(
        tokens: &proc_macro2::TokenStream,
        separator: char,
    ) -> Vec<proc_macro2::TokenStream> {
        if separator == ',' {
            return split_token_commas(tokens);
        }
        let mut parts = Vec::new();
        let mut current = proc_macro2::TokenStream::new();
        for tree in tokens.clone() {
            match &tree {
                proc_macro2::TokenTree::Punct(punct) if punct.as_char() == separator => {
                    parts.push(current);
                    current = proc_macro2::TokenStream::new();
                }
                _ => current.extend([tree]),
            }
        }
        if !current.is_empty() {
            parts.push(current);
        }
        parts
    }

    /// The arguments one macro invocation binds to each
    /// metavar of the first rule whose pattern shape
    /// fits: fixed slots take one argument each from
    /// the ends, a repetition slot takes every
    /// argument between them, once per repetition.
    /// `None` when no rule shape fits, which the
    /// caller fails closed on for a lookup macro.
    fn macro_arg_bindings(
        definition: &MacroDef,
        tokens: &proc_macro2::TokenStream,
    ) -> Option<(usize, HashMap<String, Vec<proc_macro2::TokenStream>>)> {
        for (rule, slots) in definition.patterns.iter().enumerate() {
            let fixed = slots.iter().filter(|slot| matches!(slot, PatternSlot::Fixed(_))).count();
            let repeats: Vec<&PatternSlot> =
                slots.iter().filter(|slot| matches!(slot, PatternSlot::Repeat(..))).collect();
            let separator = repeats
                .first()
                .and_then(|slot| match slot {
                    PatternSlot::Repeat(_, separator) => *separator,
                    PatternSlot::Fixed(_) => None,
                })
                .unwrap_or(',');
            // A repetition separated by something other
            // than a comma separates the whole
            // invocation that way in the forms this
            // guard maps; a mixed shape widens below.
            let args = if tokens.is_empty() {
                Vec::new()
            } else {
                split_token_separator(tokens, separator)
            };
            if repeats.is_empty() {
                if args.len() != fixed {
                    continue;
                }
            } else if args.len() < fixed {
                continue;
            }
            let mut bindings: HashMap<String, Vec<proc_macro2::TokenStream>> = HashMap::new();
            if repeats.len() > 1 {
                // Two repetitions share the middle
                // arguments ambiguously; bind every
                // argument to every repeated metavar,
                // widening rather than guessing.
                for slot in slots {
                    match slot {
                        PatternSlot::Fixed(name) => {
                            bindings.insert(name.clone(), args.clone());
                        }
                        PatternSlot::Repeat(names, _) => {
                            for name in names {
                                bindings.insert(name.clone(), args.clone());
                            }
                        }
                    }
                }
                return Some((rule, bindings));
            }
            let mut front = 0;
            let mut back = args.len();
            let mut middle: Vec<proc_macro2::TokenStream> = Vec::new();
            let mut seen_repeat = false;
            for slot in slots {
                match slot {
                    PatternSlot::Fixed(name) => {
                        if seen_repeat {
                            back -= 1;
                            bindings.insert(name.clone(), vec![args[back].clone()]);
                        } else {
                            bindings.insert(name.clone(), vec![args[front].clone()]);
                            front += 1;
                        }
                    }
                    PatternSlot::Repeat(names, _) => {
                        seen_repeat = true;
                        // The trailing fixed slots claim
                        // their arguments from the back
                        // first, so the repetition takes
                        // exactly what stands between.
                        let trailing = slots
                            .iter()
                            .skip_while(|slot| !matches!(slot, PatternSlot::Repeat(..)))
                            .filter(|slot| matches!(slot, PatternSlot::Fixed(_)))
                            .count();
                        let end = args.len() - trailing;
                        middle = args[front..end].to_vec();
                        for name in names {
                            bindings.insert(name.clone(), middle.clone());
                        }
                    }
                }
            }
            let _ = middle;
            return Some((rule, bindings));
        }
        None
    }

    fn token_string_literal(tree: &proc_macro2::TokenTree) -> Option<String> {
        match tree {
            proc_macro2::TokenTree::Literal(literal) => {
                syn::parse_str::<syn::LitStr>(&literal.to_string()).ok().map(|lit| lit.value())
            }
            _ => None,
        }
    }

    /// Lookup calls named in a token stream: a path
    /// (ident, `::` ident, ...) directly followed by a
    /// parenthesised group, recursing into every group.
    /// Each hit is the path segments and the argument
    /// token streams.
    fn token_calls(
        tokens: &proc_macro2::TokenStream,
    ) -> Vec<(Vec<String>, Vec<proc_macro2::TokenStream>)> {
        let trees: Vec<proc_macro2::TokenTree> = tokens.clone().into_iter().collect();
        let mut found = Vec::new();
        let mut at = 0;
        while at < trees.len() {
            if let proc_macro2::TokenTree::Group(group) = &trees[at] {
                found.extend(token_calls(&group.stream()));
                at += 1;
                continue;
            }
            // Read a path starting here.
            let mut segments = Vec::new();
            let mut cursor = at;
            while let Some(proc_macro2::TokenTree::Ident(ident)) = trees.get(cursor) {
                segments.push(ident_name(ident));
                cursor += 1;
                let colon = matches!(
                    trees.get(cursor),
                    Some(proc_macro2::TokenTree::Punct(p)) if p.as_char() == ':'
                ) && matches!(
                    trees.get(cursor + 1),
                    Some(proc_macro2::TokenTree::Punct(p)) if p.as_char() == ':'
                );
                if colon {
                    cursor += 2;
                } else {
                    break;
                }
            }
            if !segments.is_empty() {
                if let Some(proc_macro2::TokenTree::Group(group)) = trees.get(cursor) {
                    if group.delimiter() == proc_macro2::Delimiter::Parenthesis {
                        found.push((segments, split_token_commas(&group.stream())));
                        found.extend(token_calls(&group.stream()));
                        at = cursor + 1;
                        continue;
                    }
                }
            }
            at += 1;
        }
        found
    }

    /// Whether a token stream names a module declaration
    /// (`mod name;` or `mod name {`), which a macro must
    /// not generate unscanned.
    fn tokens_declare_module(tokens: &proc_macro2::TokenStream) -> bool {
        let trees: Vec<proc_macro2::TokenTree> = tokens.clone().into_iter().collect();
        trees.windows(2).any(|pair| {
            matches!(&pair[0], proc_macro2::TokenTree::Ident(i) if i == "mod")
                && matches!(&pair[1], proc_macro2::TokenTree::Ident(_))
        }) || trees.iter().any(|tree| match tree {
            proc_macro2::TokenTree::Group(group) => tokens_declare_module(&group.stream()),
            _ => false,
        })
    }

    fn parse_macro_def(file: &str, tokens: &proc_macro2::TokenStream) -> MacroDef {
        // Rules: (pattern) => { body } separated by ;
        // The first rule's pattern names the metavars in
        // order; every rule body is scanned for lookups.
        let trees: Vec<proc_macro2::TokenTree> = tokens.clone().into_iter().collect();
        let mut metavars: Vec<String> = Vec::new();
        let mut rules: Vec<(Vec<String>, std::sync::Arc<str>)> = Vec::new();
        let mut patterns: Vec<Vec<PatternSlot>> = Vec::new();
        let mut wrappers = Vec::new();
        let mut literal_keys = Vec::new();
        let mut at = 0;
        while at < trees.len() {
            let Some(proc_macro2::TokenTree::Group(pattern)) = trees.get(at) else {
                at += 1;
                continue;
            };
            let mut rule_metavars: Vec<String> = Vec::new();
            {
                let pattern_trees: Vec<proc_macro2::TokenTree> =
                    pattern.stream().into_iter().collect();
                let mut cursor = 0;
                while cursor < pattern_trees.len() {
                    if let proc_macro2::TokenTree::Punct(p) = &pattern_trees[cursor] {
                        if p.as_char() == '$' {
                            if let Some(proc_macro2::TokenTree::Ident(name)) =
                                pattern_trees.get(cursor + 1)
                            {
                                rule_metavars.push(ident_name(name));
                                cursor += 2;
                                continue;
                            }
                        }
                    }
                    cursor += 1;
                }
            }
            // The pattern shape: a bare $name:fragment
            // is one fixed argument; a $( ... ) group
            // followed by * or + repeats over as many
            // invocation arguments as it is given.
            {
                fn metavars_in(trees: &[proc_macro2::TokenTree], out: &mut Vec<String>) {
                    let mut at = 0;
                    while at < trees.len() {
                        if let proc_macro2::TokenTree::Punct(punct) = &trees[at] {
                            if punct.as_char() == '$' {
                                match trees.get(at + 1) {
                                    Some(proc_macro2::TokenTree::Ident(name)) => {
                                        out.push(ident_name(name));
                                        at += 2;
                                        continue;
                                    }
                                    Some(proc_macro2::TokenTree::Group(group)) => {
                                        let inner: Vec<proc_macro2::TokenTree> =
                                            group.stream().into_iter().collect();
                                        metavars_in(&inner, out);
                                        at += 2;
                                        continue;
                                    }
                                    _ => {}
                                }
                            }
                        }
                        if let proc_macro2::TokenTree::Group(group) = &trees[at] {
                            let inner: Vec<proc_macro2::TokenTree> =
                                group.stream().into_iter().collect();
                            metavars_in(&inner, out);
                        }
                        at += 1;
                    }
                }
                let pattern_trees: Vec<proc_macro2::TokenTree> =
                    pattern.stream().into_iter().collect();
                let mut slots: Vec<PatternSlot> = Vec::new();
                let mut cursor = 0;
                while cursor < pattern_trees.len() {
                    let is_dollar = matches!(
                        &pattern_trees[cursor],
                        proc_macro2::TokenTree::Punct(p) if p.as_char() == '$'
                    );
                    if is_dollar {
                        match pattern_trees.get(cursor + 1) {
                            Some(proc_macro2::TokenTree::Group(group)) => {
                                let inner: Vec<proc_macro2::TokenTree> =
                                    group.stream().into_iter().collect();
                                let mut names = Vec::new();
                                metavars_in(&inner, &mut names);
                                // $( ... ) sep * : the
                                // separator, when present,
                                // stands before the
                                // repetition operator.
                                let mut separator = None;
                                let mut step = 2;
                                if let Some(proc_macro2::TokenTree::Punct(punct)) =
                                    pattern_trees.get(cursor + 2)
                                {
                                    if matches!(punct.as_char(), '*' | '+' | '?') {
                                        step = 3;
                                    } else if matches!(
                                        pattern_trees.get(cursor + 3),
                                        Some(proc_macro2::TokenTree::Punct(op))
                                            if matches!(op.as_char(), '*' | '+' | '?')
                                    ) {
                                        separator = Some(punct.as_char());
                                        step = 4;
                                    }
                                }
                                if !names.is_empty() {
                                    slots.push(PatternSlot::Repeat(names, separator));
                                }
                                cursor += step;
                                continue;
                            }
                            Some(proc_macro2::TokenTree::Ident(name)) => {
                                slots.push(PatternSlot::Fixed(ident_name(name)));
                                cursor += 2;
                                continue;
                            }
                            _ => {}
                        }
                    }
                    cursor += 1;
                }
                patterns.push(slots);
            }
            if metavars.is_empty() {
                let pattern_trees: Vec<proc_macro2::TokenTree> =
                    pattern.stream().into_iter().collect();
                let mut cursor = 0;
                while cursor < pattern_trees.len() {
                    match &pattern_trees[cursor] {
                        proc_macro2::TokenTree::Punct(p) if p.as_char() == '$' => {
                            if let Some(proc_macro2::TokenTree::Ident(name)) =
                                pattern_trees.get(cursor + 1)
                            {
                                metavars.push(ident_name(name));
                                cursor += 2;
                                continue;
                            }
                        }
                        _ => {}
                    }
                    cursor += 1;
                }
            }
            // Skip => to the body group.
            let mut cursor = at + 1;
            while cursor < trees.len() && !matches!(trees[cursor], proc_macro2::TokenTree::Group(_))
            {
                cursor += 1;
            }
            if let Some(proc_macro2::TokenTree::Group(body)) = trees.get(cursor) {
                rules.push((rule_metavars, body.stream().to_string().into()));
                for (segments, args) in token_calls(&body.stream()) {
                    let absolute = macro_path_absolute(&segments);
                    let Some((owner, key_args)) = terminal_owner(&absolute) else {
                        continue;
                    };
                    for key_arg in key_args {
                        let Some(arg) = args.get(key_arg) else {
                            continue;
                        };
                        let arg_trees: Vec<proc_macro2::TokenTree> =
                            arg.clone().into_iter().collect();
                        // A metavar anywhere in the key
                        // argument (wrapped in a block, a
                        // concat, a cast) still feeds the
                        // lookup from that argument.
                        fn metavars_in(trees: &[proc_macro2::TokenTree], out: &mut Vec<String>) {
                            for pair in trees.windows(2) {
                                if let (
                                    proc_macro2::TokenTree::Punct(p),
                                    proc_macro2::TokenTree::Ident(name),
                                ) = (&pair[0], &pair[1])
                                {
                                    if p.as_char() == '$' {
                                        out.push(ident_name(name));
                                    }
                                }
                            }
                            for tree in trees {
                                if let proc_macro2::TokenTree::Group(group) = tree {
                                    let inner: Vec<proc_macro2::TokenTree> =
                                        group.stream().into_iter().collect();
                                    metavars_in(&inner, out);
                                }
                            }
                        }
                        let mut fed = Vec::new();
                        metavars_in(&arg_trees, &mut fed);
                        if fed.is_empty() {
                            if let [tree] = arg_trees.as_slice() {
                                if let Some(key) = token_string_literal(tree) {
                                    literal_keys.push((owner.clone(), key));
                                }
                            }
                        } else {
                            for name in fed {
                                wrappers.push((owner.clone(), name));
                            }
                        }
                    }
                }
                at = cursor + 1;
            } else {
                break;
            }
        }
        MacroDef {
            file: file.to_owned(),
            metavars,
            rules,
            patterns,
            wrappers,
            literal_keys,
            declares_module: tokens_declare_module(tokens),
        }
    }

    /// A path inside a macro body made absolute on the
    /// spellings a lookup can take there.
    fn macro_path_absolute(segments: &[String]) -> Vec<String> {
        let names: Vec<&str> = segments.iter().map(String::as_str).collect();
        match names.as_slice() {
            ["crate" | "$crate", ..] => {
                let mut out = vec!["crate".to_owned()];
                out.extend(segments[1..].iter().cloned());
                out
            }
            ["i18n", _] | ["calls", _] | ["channels", _] | ["communities", _] | ["status", _] => {
                let mut out = vec!["crate".to_owned()];
                out.extend(segments.iter().cloned());
                out
            }
            ["t" | "tf" | "try_t" | "plural"] => {
                vec!["crate".into(), "i18n".into(), segments[0].clone()]
            }
            _ => segments.to_vec(),
        }
    }

    impl Guard {
        /// Wrappers by fixpoint: a function or method
        /// whose parameter flows into a lookup (directly,
        /// through a let alias, or through another
        /// wrapper) is itself a lookup at that parameter.
        /// The terminal lookups stand as seeds and are
        /// never wrappers, so `calls::s` keeps its module
        /// owner instead of the central one its body
        /// reaches through `try_t`.
        fn compute_wrappers(&mut self) {
            // Fixpoint over every definition: a wrapper
            // through another wrapper settles one level
            // per iteration. Definitions clone once,
            // outside the loop. Only a definition naming
            // a wrapper that settled in the last
            // iteration can gain a flow, so later
            // iterations refold just those; refolding
            // every body every iteration made the guard
            // quadratic in crate size. Definitions fold
            // in parallel and their flows merge in
            // definition order, so the fixpoint is the
            // serial one's. The synthetic guard sources
            // stay serial.
            let all_defs: Vec<FnDef> = self
                .fns
                .values()
                .chain(self.methods.values())
                .flat_map(|defs| defs.iter().cloned())
                .collect();
            let mut pending: Vec<usize> = (0..all_defs.len()).collect();
            for _iteration in 0..64 {
                if pending.is_empty() {
                    break;
                }
                let fold = |definition: &FnDef| {
                    if !definition.is_method && is_terminal_fn(&definition.module, &definition.name)
                    {
                        return (Vec::new(), Vec::new());
                    }
                    match &definition.body {
                        Some(body) => self.param_flows(definition, &parse_block_text(body)),
                        None => (Vec::new(), Vec::new()),
                    }
                };
                let folded: Vec<ParamFlows> = if all_defs.len() > 200 {
                    let threads = std::thread::available_parallelism()
                        .map(|count| count.get())
                        .unwrap_or(1)
                        .min(16)
                        .min(pending.len());
                    let next = std::sync::atomic::AtomicUsize::new(0);
                    let slots: Vec<std::sync::Mutex<Option<_>>> =
                        pending.iter().map(|_| std::sync::Mutex::new(None)).collect();
                    std::thread::scope(|scope| {
                        for _ in 0..threads {
                            std::thread::Builder::new()
                                .stack_size(64 << 20)
                                .spawn_scoped(scope, || loop {
                                    let at =
                                        next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                    let Some(index) = pending.get(at) else {
                                        break;
                                    };
                                    let result = fold(&all_defs[*index]);
                                    *slots[at].lock().unwrap() = Some(result);
                                })
                                .expect("wrapper fold thread spawns");
                        }
                    });
                    slots
                        .into_iter()
                        .map(|slot| slot.into_inner().unwrap().expect("folded"))
                        .collect()
                } else {
                    pending.iter().map(|index| fold(&all_defs[*index])).collect()
                };
                let mut changed_names: HashSet<String> = HashSet::new();
                for (index, (flows, generic)) in pending.iter().zip(folded) {
                    let definition = &all_defs[*index];
                    if definition.is_method {
                        for (callee, key_param) in generic {
                            if let GenericCallee::SelfField(field) = callee {
                                let entry = self
                                    .method_generic_wrappers
                                    .entry(definition.name.clone())
                                    .or_default();
                                let flow = (
                                    definition.arity,
                                    key_param,
                                    field,
                                    definition.self_type.clone(),
                                    definition.file.clone(),
                                );
                                if !entry.contains(&flow) {
                                    entry.push(flow);
                                    changed_names.insert(definition.name.clone());
                                    self.method_wrapper_names.insert(definition.name.clone());
                                    self.generic_wrapper_names.insert(definition.name.clone());
                                }
                            }
                        }
                        if !flows.is_empty() {
                            let entry =
                                self.method_wrappers.entry(definition.name.clone()).or_default();
                            for (param, owner) in flows {
                                let flow = (
                                    definition.arity,
                                    param,
                                    owner,
                                    definition.self_type.clone(),
                                    definition.file.clone(),
                                );
                                if !entry.contains(&flow) {
                                    entry.push(flow);
                                    changed_names.insert(definition.name.clone());
                                    self.method_wrapper_names.insert(definition.name.clone());
                                }
                            }
                        }
                    } else {
                        for (callee, key_param) in generic {
                            let (callee_param, field) = match callee {
                                GenericCallee::Param(param) => (param, None),
                                GenericCallee::ParamField(param, field) => (param, Some(field)),
                                GenericCallee::SelfField(_) => continue,
                            };
                            let entry = self
                                .fn_generic_wrappers
                                .entry((
                                    definition.module.clone(),
                                    definition.name.clone(),
                                    definition.arity,
                                ))
                                .or_default();
                            let flow = (callee_param, field, key_param);
                            if !entry.contains(&flow) {
                                entry.push(flow);
                                changed_names.insert(definition.name.clone());
                                self.generic_wrapper_names.insert(definition.name.clone());
                            }
                        }
                        if !flows.is_empty() {
                            let entry = self
                                .fn_wrappers
                                .entry((
                                    definition.module.clone(),
                                    definition.name.clone(),
                                    definition.arity,
                                ))
                                .or_default();
                            for flow in flows {
                                if !entry.contains(&flow) {
                                    entry.push(flow);
                                    changed_names.insert(definition.name.clone());
                                    self.wrapper_names.insert(definition.name.clone());
                                }
                            }
                        }
                    }
                }
                if changed_names.is_empty() {
                    break;
                }
                assert!(_iteration < 63, "wrapper fixpoint does not settle");
                // An alias or re-export of a settled
                // wrapper is named in bodies under its
                // own name, so those names count too.
                let mut watched = changed_names.clone();
                for uses in self.uses.values() {
                    for (alias, target) in uses {
                        if target.last().is_some_and(|last| changed_names.contains(last)) {
                            watched.insert(alias.clone());
                        }
                    }
                }
                for ((_, alias), target) in &self.reexports {
                    if target.last().is_some_and(|last| changed_names.contains(last)) {
                        watched.insert(alias.clone());
                    }
                }
                pending = all_defs
                    .iter()
                    .enumerate()
                    .filter(|(_, definition)| {
                        definition.idents.iter().any(|ident| watched.contains(ident))
                    })
                    .map(|(index, _)| index)
                    .collect();
            }
        }

        /// Which parameters of `definition` flow into a
        /// lookup in its body, with the lookup's owner,
        /// and which generic callee/key parameter pairs
        /// it calls through.
        fn param_flows(&self, definition: &FnDef, body: &syn::Block) -> ParamFlows {
            let mut walker = Walker::new(self, &definition.file, definition.module.clone());
            for (index, param) in definition.params.iter().enumerate() {
                for name in pattern_idents(&parse_pat_text(param)) {
                    walker.param_names.insert(name, index);
                }
            }
            if definition.is_method {
                walker.self_types.push(definition.self_type.clone());
            }
            walker.flow_mode = true;
            walker.walk_block(body);
            (walker.flows, walker.generic_flows)
        }

        /// Callees a resolved absolute path names: a
        /// terminal lookup or a wrapper function.
        fn callees_for_absolute(
            &self,
            absolute: &[String],
            arg_count: usize,
        ) -> Option<Vec<Callee>> {
            let absolute = self.resolve_absolute(absolute.to_vec());
            if let Some((owner, key_args)) = terminal_owner(&absolute) {
                return Some(vec![Callee { owner, key_args }]);
            }
            if absolute.len() >= 2 {
                let (module, name) = absolute.split_at(absolute.len() - 1);
                if let Some(flows) =
                    self.fn_wrappers.get(&(module.to_vec(), name[0].clone(), arg_count))
                {
                    return Some(
                        flows
                            .iter()
                            .map(|(param, owner)| Callee {
                                owner: owner.clone(),
                                key_args: vec![*param],
                            })
                            .collect(),
                    );
                }
                // A wrapper whose arity differs only by a
                // trailing parameter the call omits cannot
                // compile; no match is honest.
                if self.fns.contains_key(&(module.to_vec(), name[0].clone())) {
                    return Some(Vec::new());
                }
            }
            None
        }
    }

    struct Walker<'a> {
        guard: &'a Guard,
        file: String,
        module: ModulePath,
        env: Vec<HashMap<String, Bound>>,
        barriers: Vec<usize>,
        param_names: HashMap<String, usize>,
        alias_params: HashMap<String, usize>,
        flow_mode: bool,
        flows: Vec<(usize, Owner)>,
        generic_flows: Vec<(GenericCallee, GenericKey)>,
        keys: Vec<(String, Owner, String)>,
        templates: Vec<(String, String)>,
        errors: Vec<String>,
        depth: usize,
        return_stack: HashSet<String>,
        self_types: Vec<Option<String>>,
        // mpsc sender name to receiver name, from the
        // tuple a channel constructor binds, so a key
        // sent on one name taints the other.
        channels: HashMap<String, String>,
        // The loop variable whose push mutation the
        // sequential loop walk already applied element
        // by element; the generic body visit must not
        // widen it back to runtime.
        suppress_loop_push: Option<String>,
        // Memoised classify results for composite
        // expressions, keyed by their token text and
        // the environment version: the same subtree
        // classifies through the binding, the visit
        // and the lookup evaluation, and classifying
        // it each time made the walk quadratic in
        // expression size. A bind or mutation bumps
        // the version, so a stale bound never stands.
        classify_cache: HashMap<CacheKey, Bound>,
        parsed_body_cache: HashMap<String, std::rc::Rc<syn::Block>>,
        eval_cache: HashMap<CacheKey, Result<KeyEval, String>>,
        env_version: u64,
        name_versions: HashMap<String, u64>,
    }

    impl<'a> Walker<'a> {
        fn new(guard: &'a Guard, file: &str, module: ModulePath) -> Walker<'a> {
            Walker {
                guard,
                file: file.to_owned(),
                module,
                env: vec![HashMap::new()],
                barriers: Vec::new(),
                param_names: HashMap::new(),
                alias_params: HashMap::new(),
                flow_mode: false,
                flows: Vec::new(),
                generic_flows: Vec::new(),
                keys: Vec::new(),
                templates: Vec::new(),
                errors: Vec::new(),
                depth: 0,
                return_stack: HashSet::new(),
                self_types: Vec::new(),
                channels: HashMap::new(),
                suppress_loop_push: None,
                classify_cache: HashMap::new(),
                parsed_body_cache: HashMap::new(),
                eval_cache: HashMap::new(),
                env_version: 0,
                name_versions: HashMap::new(),
            }
        }

        /// A definition's parsed body, cached by its
        /// identity in this walker: reparsing a large
        /// body at every call site made the walk
        /// quadratic in body size.
        fn parsed_body(&mut self, definition: &FnDef) -> Option<std::rc::Rc<syn::Block>> {
            let body = definition.body.as_ref()?;
            if let Some(parsed) = self.parsed_body_cache.get(&definition.identity) {
                return Some(parsed.clone());
            }
            let parsed = std::rc::Rc::new(parse_block_text(body));
            self.parsed_body_cache.insert(definition.identity.clone(), parsed.clone());
            Some(parsed)
        }

        fn lookup_env(&self, name: &str) -> Option<&Bound> {
            let floor = self.barriers.last().copied().unwrap_or(0);
            self.env[floor..].iter().rev().find_map(|frame| frame.get(name))
        }

        fn bind(&mut self, name: String, bound: Bound) {
            self.env_version += 1;
            *self.name_versions.entry(name.clone()).or_default() += 1;
            if let Some(frame) = self.env.last_mut() {
                frame.insert(name, bound);
            }
        }

        fn resolve_segments(&self, segments: &[String]) -> Vec<String> {
            let absolute = self.guard.absolute_path(&self.module, segments, Some(&self.file));
            self.guard.resolve_absolute(absolute)
        }

        /// Callees for a path at a call site, through
        /// imports, re-exports, parent modules and glob
        /// imports. `None` is a path this guard cannot
        /// place at all.
        fn callees_for_path(&self, segments: &[String], arg_count: usize) -> Option<Vec<Callee>> {
            let absolute = self.resolve_segments(segments);
            if let Some(callees) = self.guard.callees_for_absolute(&absolute, arg_count) {
                return Some(callees);
            }
            if segments.len() == 1 {
                // A sibling or parent module function
                // named bare, and glob imports.
                let mut module = self.module.clone();
                while module.len() > 1 {
                    module.pop();
                    let mut candidate = module.clone();
                    candidate.push(segments[0].clone());
                    if let Some(callees) = self.guard.callees_for_absolute(&candidate, arg_count) {
                        return Some(callees);
                    }
                }
                if let Some(globs) = self.guard.globs.get(&self.file) {
                    for glob in globs {
                        let mut candidate = glob.clone();
                        candidate.push(segments[0].clone());
                        let candidate = self.guard.resolve_absolute(candidate);
                        if let Some(callees) =
                            self.guard.callees_for_absolute(&candidate, arg_count)
                        {
                            return Some(callees);
                        }
                    }
                }
            }
            None
        }

        fn callees_for_binding_path(&self, segments: &[String]) -> Option<Vec<Callee>> {
            // A bound function pointer: arity is settled
            // at its call site, so any wrapper arity for
            // the path stands.
            let absolute = self.resolve_segments(segments);
            if let Some((owner, key_args)) = terminal_owner(&absolute) {
                return Some(vec![Callee { owner, key_args }]);
            }
            if absolute.len() >= 2 {
                let (module, name) = absolute.split_at(absolute.len() - 1);
                let mut found = Vec::new();
                if let Some(flows) =
                    self.guard.fn_wrappers_by_name.get(&(module.to_vec(), name[0].clone()))
                {
                    for (param, owner) in flows {
                        found.push(Callee { owner: owner.clone(), key_args: vec![*param] });
                    }
                }
                if !found.is_empty() {
                    return Some(found);
                }
            }
            if segments.len() == 1 {
                if let Some(globs) = self.guard.globs.get(&self.file) {
                    for glob in globs {
                        let mut candidate = glob.clone();
                        candidate.push(segments[0].clone());
                        let candidate = self.guard.resolve_absolute(candidate);
                        if let Some((owner, key_args)) = terminal_owner(&candidate) {
                            return Some(vec![Callee { owner, key_args }]);
                        }
                    }
                }
            }
            None
        }

        /// Parameters referenced as the whole key value
        /// of an expression, for wrapper detection.
        fn param_references(&self, expr: &syn::Expr) -> Vec<usize> {
            match expr {
                syn::Expr::Path(path) => {
                    let segments = path_segments_expr(path);
                    if segments.len() == 1 {
                        if let Some(index) = self.param_names.get(&segments[0]) {
                            return vec![*index];
                        }
                        if let Some(index) = self.alias_params.get(&segments[0]) {
                            return vec![*index];
                        }
                    }
                    Vec::new()
                }
                syn::Expr::Paren(inner) => self.param_references(&inner.expr),
                syn::Expr::Group(inner) => self.param_references(&inner.expr),
                syn::Expr::Reference(inner) => self.param_references(&inner.expr),
                syn::Expr::Cast(inner) => self.param_references(&inner.expr),
                syn::Expr::Unary(inner) => self.param_references(&inner.expr),
                syn::Expr::Await(inner) => self.param_references(&inner.base),
                syn::Expr::Try(inner) => self.param_references(&inner.expr),
                syn::Expr::MethodCall(call)
                    if matches!(
                        ident_name(&call.method).as_str(),
                        "into"
                            | "to_owned"
                            | "to_string"
                            | "as_str"
                            | "clone"
                            | "as_ref"
                            | "as_deref"
                            | "deref"
                            | "borrow"
                            | "get"
                            | "into_inner"
                            | "take"
                            | "lock"
                            | "read"
                            | "unwrap"
                            | "expect"
                            | "copied"
                            | "cloned"
                    ) =>
                {
                    self.param_references(&call.receiver)
                }
                syn::Expr::Field(field) => self.param_references(&field.base),
                syn::Expr::Index(index) => self.param_references(&index.expr),
                syn::Expr::Call(call) if call.args.len() == 1 => {
                    self.param_references(&call.args[0])
                }
                syn::Expr::Binary(binary) if matches!(binary.op, syn::BinOp::Add(_)) => {
                    let mut found = self.param_references(&binary.left);
                    found.extend(self.param_references(&binary.right));
                    found
                }
                syn::Expr::Block(block) => block
                    .block
                    .stmts
                    .last()
                    .and_then(|stmt| match stmt {
                        syn::Stmt::Expr(expr, None) => Some(self.param_references(expr)),
                        _ => None,
                    })
                    .unwrap_or_default(),
                syn::Expr::If(branch) => {
                    let mut found = Vec::new();
                    if let Some(syn::Stmt::Expr(expr, None)) = branch.then_branch.stmts.last() {
                        found.extend(self.param_references(expr));
                    }
                    if let Some((_, otherwise)) = &branch.else_branch {
                        found.extend(self.param_references(otherwise));
                    }
                    found
                }
                syn::Expr::Match(branch) => {
                    branch.arms.iter().flat_map(|arm| self.param_references(&arm.body)).collect()
                }
                syn::Expr::Macro(mac) => {
                    // A parameter named inside format or
                    // concat tokens flows through it.
                    let mut found = Vec::new();
                    fn scan(
                        tokens: &proc_macro2::TokenStream,
                        params: &HashMap<String, usize>,
                        found: &mut Vec<usize>,
                    ) {
                        for tree in tokens.clone() {
                            match tree {
                                proc_macro2::TokenTree::Ident(ident) => {
                                    if let Some(index) = params.get(&ident_name(&ident)) {
                                        if !found.contains(index) {
                                            found.push(*index);
                                        }
                                    }
                                }
                                proc_macro2::TokenTree::Group(group) => {
                                    scan(&group.stream(), params, found);
                                }
                                _ => {}
                            }
                        }
                    }
                    scan(&mac.mac.tokens, &self.param_names, &mut found);
                    found
                }
                _ => Vec::new(),
            }
        }

        fn receiver_type(&mut self, expr: &syn::Expr) -> Option<String> {
            if let syn::Expr::Path(path) = expr {
                let segments = path_segments_expr(path);
                if segments == ["self"] {
                    return self.self_types.last().cloned().flatten();
                }
                if segments.len() == 1 {
                    if let Some(bound) = self.lookup_env(&segments[0]) {
                        if bound.type_name.is_some() {
                            return bound.type_name.clone();
                        }
                    }
                }
                if let Some(last) = segments.last() {
                    if last.chars().next().is_some_and(char::is_uppercase) {
                        return Some(last.clone());
                    }
                }
            }
            // Cheap only: classifying a builder chain to
            // name its type is exponential in chain depth,
            // and an unnamed receiver widens method
            // selection to same-file definitions, which
            // fails closed.
            self.cheap_receiver_type(expr)
        }

        /// The receiver type an expression names without
        /// classifying it: a bound name, a literal, a
        /// struct or constructor path. Builder chains
        /// name nothing cheaply, and classifying one per
        /// method call is exponential in chain depth
        /// through the classify/eval mutual recursion.
        fn cheap_receiver_type(&mut self, expr: &syn::Expr) -> Option<String> {
            if let syn::Expr::Path(path) = expr {
                let segments = path_segments_expr(path);
                if segments == ["self"] {
                    return self.self_types.last().cloned().flatten();
                }
                if segments.len() == 1 {
                    if let Some(bound) = self.lookup_env(&segments[0]) {
                        if bound.type_name.is_some() {
                            return bound.type_name.clone();
                        }
                    }
                }
                if let Some(last) = segments.last() {
                    if last.chars().next().is_some_and(char::is_uppercase) {
                        return Some(last.clone());
                    }
                }
                return None;
            }
            match expr {
                syn::Expr::Lit(lit) => match &lit.lit {
                    syn::Lit::Str(_) => Some("str".into()),
                    _ => None,
                },
                syn::Expr::Struct(structure) => path_segments(&structure.path).last().cloned(),
                syn::Expr::Call(call) => {
                    if let syn::Expr::Path(path) = &*call.func {
                        let segments = path_segments_expr(path);
                        segments
                            .get(segments.len().saturating_sub(2))
                            .filter(|owner| owner.chars().next().is_some_and(char::is_uppercase))
                            .cloned()
                    } else {
                        None
                    }
                }
                syn::Expr::Reference(inner) => self.cheap_receiver_type(&inner.expr),
                syn::Expr::Paren(inner) => self.cheap_receiver_type(&inner.expr),
                syn::Expr::Group(inner) => self.cheap_receiver_type(&inner.expr),
                syn::Expr::Field(field) => {
                    let base_type = self.cheap_receiver_type(&field.base)?;
                    match &field.member {
                        syn::Member::Named(name) => self
                            .guard
                            .struct_fields
                            .get(&(base_type, ident_name(name)))
                            .and_then(|(type_name, _)| type_name.clone()),
                        syn::Member::Unnamed(_) => None,
                    }
                }
                syn::Expr::Index(index) => {
                    if let syn::Expr::Path(path) = &*index.expr {
                        let segments = path_segments_expr(path);
                        if segments.len() == 1 {
                            if let Some(bound) = self.lookup_env(&segments[0]) {
                                return bound.elem_type.clone();
                            }
                        }
                    }
                    None
                }
                _ => None,
            }
        }

        /// The element type an expression names
        /// without classifying it: a declared field's
        /// element, a bound name's element, or an
        /// iterator adapter over either. A closure
        /// parameter over a runtime collection still
        /// carries its element type, so a method on
        /// it selects that type's definition instead
        /// of every same-named definition in the
        /// crate.
        fn cheap_elem_type(&mut self, expr: &syn::Expr) -> Option<String> {
            match expr {
                syn::Expr::Reference(inner) => self.cheap_elem_type(&inner.expr),
                syn::Expr::Paren(inner) => self.cheap_elem_type(&inner.expr),
                syn::Expr::Group(inner) => self.cheap_elem_type(&inner.expr),
                syn::Expr::Field(field) => {
                    let base_type = self.cheap_receiver_type(&field.base)?;
                    match &field.member {
                        syn::Member::Named(name) => self
                            .guard
                            .struct_fields
                            .get(&(base_type, ident_name(name)))
                            .and_then(|(_, elem_type)| elem_type.clone()),
                        syn::Member::Unnamed(_) => None,
                    }
                }
                syn::Expr::Path(path) => {
                    let segments = path_segments_expr(path);
                    if segments.len() == 1 {
                        self.lookup_env(&segments[0]).and_then(|bound| bound.elem_type.clone())
                    } else {
                        None
                    }
                }
                syn::Expr::MethodCall(call) => {
                    let method = ident_name(&call.method);
                    if matches!(
                        method.as_str(),
                        "iter"
                            | "iter_mut"
                            | "into_iter"
                            | "cloned"
                            | "copied"
                            | "filter"
                            | "rev"
                            | "skip"
                            | "take"
                            | "step_by"
                            | "cycle"
                            | "inspect"
                            | "peekable"
                            | "fuse"
                            | "by_ref"
                            | "as_slice"
                            | "as_mut_slice"
                            | "take_while"
                            | "skip_while"
                    ) {
                        self.cheap_elem_type(&call.receiver)
                    } else {
                        None
                    }
                }
                _ => None,
            }
        }

        /// The method definitions a call can name: the
        /// receiver's impl when its type is known (plus
        /// trait defaults, which any receiver can take),
        /// else the same-file definitions when there are
        /// any, else every same-named definition. The
        /// last arm fails closed; the first two keep a
        /// `label_key` in one module from inheriting
        /// another module's keys.
        fn select_method_defs(
            &mut self,
            method: &str,
            arg_count: usize,
            receiver: &syn::Expr,
        ) -> Vec<FnDef> {
            let candidates: Vec<FnDef> = self
                .guard
                .methods
                .get(method)
                .map(|defs| defs.iter().filter(|def| def.arity == arg_count + 1).cloned().collect())
                .unwrap_or_default();
            if candidates.is_empty() {
                return candidates;
            }
            // A receiver type only narrows the candidate
            // set; when every candidate already agrees on
            // one impl type, classifying a long builder
            // chain to learn it again is wasted work.
            let agreed_type = candidates[0].self_type.clone();
            if candidates.iter().all(|def| def.self_type == agreed_type)
                && agreed_type.as_ref().is_some_and(|name| !self.guard.trait_names.contains(name))
            {
                // Still confirm the receiver can be that
                // type when it names one cheaply.
                if let Some(receiver_type) = self.cheap_receiver_type(receiver) {
                    if Some(&receiver_type) != agreed_type.as_ref() {
                        return Vec::new();
                    }
                }
                return candidates;
            }
            if let Some(receiver_type) = self.receiver_type(receiver) {
                let matched: Vec<FnDef> = candidates
                    .iter()
                    .filter(|def| {
                        def.self_type.as_deref() == Some(receiver_type.as_str())
                            || def
                                .self_type
                                .as_ref()
                                .is_some_and(|name| self.guard.trait_names.contains(name))
                    })
                    .cloned()
                    .collect();
                if !matched.is_empty() {
                    return matched;
                }
                // A known receiver with no matching impl
                // names an external method, not a crate
                // one under another type.
                return Vec::new();
            }
            let same_file: Vec<FnDef> =
                candidates.iter().filter(|def| def.file == self.file).cloned().collect();
            if same_file.is_empty() {
                candidates
            } else {
                same_file
            }
        }

        fn record_key_arg(&mut self, owner: &str, expr: &syn::Expr) {
            if self.flow_mode {
                for param in self.param_references(expr) {
                    let flow = (param, owner.to_owned());
                    if !self.flows.contains(&flow) {
                        self.flows.push(flow);
                    }
                }
                return;
            }
            match self.eval_key(expr) {
                Ok(KeyEval::Keys(keys)) => {
                    for key in keys {
                        // An empty key paints empty, the
                        // separator row's label; it names
                        // no catalog entry and no raw key.
                        if !key.is_empty() {
                            self.keys.push((self.file.clone(), owner.to_owned(), key));
                        }
                    }
                }
                Ok(KeyEval::Format(template)) => {
                    self.templates.push((self.file.clone(), template));
                }
                Ok(KeyEval::Runtime) => {}
                Err(error) => self.errors.push(format!("{}: {error}", self.file)),
            }
        }

        /// The generic-callee source a call's function
        /// expression names in flow mode: a parameter, a
        /// parameter's field, or a field of self.
        fn generic_callee_source(&self, func: &syn::Expr) -> Option<GenericCallee> {
            match func {
                syn::Expr::Path(path) => {
                    let segments = path_segments_expr(path);
                    if segments.len() == 1 {
                        if let Some(index) = self.param_names.get(&segments[0]) {
                            return Some(GenericCallee::Param(*index));
                        }
                        if let Some(index) = self.alias_params.get(&segments[0]) {
                            return Some(GenericCallee::Param(*index));
                        }
                    }
                    None
                }
                syn::Expr::Field(field) => {
                    let syn::Member::Named(name) = &field.member else {
                        return None;
                    };
                    if let syn::Expr::Path(path) = &*field.base {
                        let segments = path_segments_expr(path);
                        if segments == ["self"] {
                            return Some(GenericCallee::SelfField(ident_name(name)));
                        }
                        if segments.len() == 1 {
                            if let Some(index) = self.param_names.get(&segments[0]) {
                                return Some(GenericCallee::ParamField(*index, ident_name(name)));
                            }
                        }
                    }
                    None
                }
                syn::Expr::Paren(inner) => self.generic_callee_source(&inner.expr),
                syn::Expr::Group(inner) => self.generic_callee_source(&inner.expr),
                syn::Expr::Reference(inner) => self.generic_callee_source(&inner.expr),
                syn::Expr::Unary(inner) => self.generic_callee_source(&inner.expr),
                _ => None,
            }
        }

        /// Settle a generic wrapper call: the callee
        /// actually passed decides the owner, the key
        /// expression is checked against its table. An
        /// unresolved callee feeding a static key fails
        /// closed outside flow mode; inside flow mode it
        /// becomes the enclosing definition's own
        /// generic flow.
        fn settle_generic(
            &mut self,
            callee_expr: &syn::Expr,
            key_expr: Option<&syn::Expr>,
            literal_key: Option<&str>,
            arg_count: usize,
        ) {
            let callees = self
                .callees_for_expr(callee_expr, arg_count)
                .or_else(|| self.classify(callee_expr).callee);
            match callees {
                Some(callees) => {
                    let mut owners: Vec<Owner> = Vec::new();
                    for callee in callees {
                        if !owners.contains(&callee.owner) {
                            owners.push(callee.owner);
                        }
                    }
                    for owner in owners {
                        if let Some(key) = literal_key {
                            if self.flow_mode {
                                // The literal is named in
                                // the wrapper body; a flow
                                // through a resolved callee
                                // still records it at the
                                // definition's call sites
                                // through the generic flow
                                // the caller records.
                                let _ = key;
                            } else if !key.is_empty() {
                                self.keys.push((self.file.clone(), owner, key.to_owned()));
                            }
                        } else if let Some(key_expr) = key_expr {
                            let key_expr = key_expr.clone();
                            self.record_key_arg(&owner, &key_expr);
                        }
                    }
                }
                None => {
                    if self.flow_mode {
                        if let Some(source) = self.generic_callee_source(callee_expr) {
                            let keys: Vec<GenericKey> = match literal_key {
                                Some(key) => vec![GenericKey::Literal(key.to_owned())],
                                None => key_expr
                                    .map(|expr| {
                                        self.param_references(expr)
                                            .into_iter()
                                            .map(GenericKey::Param)
                                            .collect()
                                    })
                                    .unwrap_or_default(),
                            };
                            for key in keys {
                                let flow = (source.clone(), key);
                                if !self.generic_flows.contains(&flow) {
                                    self.generic_flows.push(flow);
                                }
                            }
                            return;
                        }
                    }
                    let static_key = match literal_key {
                        Some(key) => key_shaped(key),
                        None => key_expr.is_some_and(|expr| {
                            matches!(self.eval_key(expr), Ok(KeyEval::Keys(keys))
                                if keys.iter().any(|key| key_shaped(key)))
                        }),
                    };
                    if static_key && !self.flow_mode {
                        self.errors.push(format!(
                            "{}: unrecognised generic lookup callee naming a static key",
                            self.file
                        ));
                    }
                }
            }
        }

        /// Cheap precheck for the static-first-key error:
        /// forms that cannot fold to a key-shaped key
        /// skip the full evaluation every unknown call
        /// otherwise pays.
        fn may_name_static_key(&mut self, expr: &syn::Expr) -> bool {
            match expr {
                syn::Expr::Lit(lit) => match &lit.lit {
                    syn::Lit::Str(value) => key_shaped(&value.value()),
                    _ => false,
                },
                syn::Expr::Path(path) => {
                    let segments = path_segments_expr(path);
                    if segments.len() == 1 {
                        if let Some(bound) = self.lookup_env(&segments[0]) {
                            return matches!(&bound.keys, Some(KeyEval::Keys(keys))
                                if keys.iter().any(|key| key_shaped(key)));
                        }
                        if self.guard.const_names.contains(&segments[0]) {
                            return true;
                        }
                        return self
                            .guard
                            .uses
                            .get(&self.file)
                            .is_some_and(|uses| uses.contains_key(&segments[0]));
                    }
                    segments.last().is_some_and(|last| self.guard.const_names.contains(last))
                }
                syn::Expr::Paren(inner) => self.may_name_static_key(&inner.expr),
                syn::Expr::Group(inner) => self.may_name_static_key(&inner.expr),
                syn::Expr::Reference(inner) => self.may_name_static_key(&inner.expr),
                syn::Expr::Cast(inner) => self.may_name_static_key(&inner.expr),
                syn::Expr::Unary(inner) => self.may_name_static_key(&inner.expr),
                syn::Expr::Await(inner) => self.may_name_static_key(&inner.base),
                syn::Expr::Try(inner) => self.may_name_static_key(&inner.expr),
                _ => true,
            }
        }

        fn may_carry_taint(&self, expr: &syn::Expr) -> bool {
            // Every form but a bare numeric or boolean
            // literal can carry static taint into an
            // unknown call or method: a nested call, a
            // method chain, an array, a tuple, a closure
            // or an operator over static parts all can,
            // and listing the forms that can is how the
            // ones left off passed silent. The binding
            // classifier behind this gate is itself
            // evidence-gated, so a runtime argument still
            // classifies shallow.
            !matches!(expr, syn::Expr::Lit(lit) if !matches!(
                lit.lit,
                syn::Lit::Str(_) | syn::Lit::Char(_) | syn::Lit::ByteStr(_) | syn::Lit::Byte(_)
            ))
        }

        fn process_call(&mut self, func: &syn::Expr, args: &[syn::Expr]) {
            // A generic closure bound to a name: the
            // callee argument it is called with settles.
            if let syn::Expr::Path(path) = func {
                let segments = path_segments_expr(path);
                if segments.len() == 1 {
                    if let Some(bound) = self.lookup_env(&segments[0]).cloned() {
                        if !bound.generic.is_empty() {
                            for (callee_param, key) in bound.generic {
                                if let Some(callee_expr) = args.get(callee_param) {
                                    let callee_expr = callee_expr.clone();
                                    match &key {
                                        GenericKey::Param(key_param) => {
                                            let key_expr = args.get(*key_param).cloned();
                                            self.settle_generic(
                                                &callee_expr,
                                                key_expr.as_ref(),
                                                None,
                                                args.len(),
                                            );
                                        }
                                        GenericKey::Literal(literal) => {
                                            let literal = literal.clone();
                                            self.settle_generic(
                                                &callee_expr,
                                                None,
                                                Some(&literal),
                                                args.len(),
                                            );
                                        }
                                    }
                                }
                            }
                            // Fall through: the closure can
                            // also name a lookup directly,
                            // and that flow records below.
                        }
                    }
                }
            }
            // UFCS: Go::go(&go, "call.admit", l) names
            // the method wrapper without a receiver dot,
            // and Trk::trk("call.admit", l) names the
            // receiver itself as the key (parameter 0).
            if let syn::Expr::Path(path) = func {
                let segments = path_segments_expr(path);
                if segments.len() >= 2 {
                    let method = segments[segments.len() - 1].clone();
                    let owners: Vec<String> = {
                        let mut owners = vec![segments[segments.len() - 2].clone()];
                        if segments.len() >= 3 {
                            owners.push(segments[segments.len() - 3].clone());
                        }
                        owners
                    };
                    let mut handled = false;
                    if owners
                        .iter()
                        .any(|owner| owner.chars().next().is_some_and(char::is_uppercase))
                    {
                        if let Some(flows) = self.guard.method_wrappers.get(&method).cloned() {
                            for (arity, param, flow_owner, self_type, _) in flows {
                                if arity == args.len()
                                    && owners.iter().any(|owner| {
                                        self_type.as_deref() == Some(owner.as_str())
                                            || self_type.as_ref().is_some_and(|name| {
                                                self.guard.trait_names.contains(name)
                                            })
                                    })
                                {
                                    if let Some(arg) = args.get(param) {
                                        let arg = arg.clone();
                                        self.record_key_arg(&flow_owner, &arg);
                                        handled = true;
                                    }
                                }
                            }
                        }
                        if let Some(flows) =
                            self.guard.method_generic_wrappers.get(&method).cloned()
                        {
                            for (arity, key, field, self_type, _) in flows {
                                if arity != args.len() {
                                    continue;
                                }
                                if !owners.iter().any(|owner| {
                                    self_type.as_deref() == Some(owner.as_str())
                                        || self_type.as_ref().is_some_and(|name| {
                                            self.guard.trait_names.contains(name)
                                        })
                                }) {
                                    continue;
                                }
                                if let Some(receiver) = args.first() {
                                    let receiver = self.classify(receiver);
                                    let callee_expr = receiver.fields.as_ref().and_then(|fields| {
                                        fields
                                            .iter()
                                            .find(|(name, _)| *name == field)
                                            .map(|(_, bound)| bound.clone())
                                    });
                                    if let Some(field_bound) = callee_expr {
                                        if let Some(callees) = field_bound.callee {
                                            let mut seen: Vec<Owner> = Vec::new();
                                            for callee in callees {
                                                if seen.contains(&callee.owner) {
                                                    continue;
                                                }
                                                seen.push(callee.owner.clone());
                                                match &key {
                                                    GenericKey::Param(key_param) => {
                                                        if let Some(arg) = args.get(*key_param) {
                                                            let arg = arg.clone();
                                                            self.record_key_arg(
                                                                &callee.owner,
                                                                &arg,
                                                            );
                                                        }
                                                    }
                                                    GenericKey::Literal(literal) => {
                                                        self.keys.push((
                                                            self.file.clone(),
                                                            callee.owner,
                                                            literal.clone(),
                                                        ));
                                                    }
                                                }
                                            }
                                            handled = true;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if handled {
                        return;
                    }
                }
                // A generic wrapper function: gwrap(t, k, l).
                if !segments
                    .last()
                    .is_some_and(|name| self.guard.generic_wrapper_names.contains(name))
                {
                    // No generic wrapper carries this name;
                    // fall through to the callee resolver.
                } else {
                    let absolute = self.resolve_segments(&segments);
                    let mut candidates = vec![absolute];
                    if segments.len() == 1 {
                        let mut module = self.module.clone();
                        while module.len() > 1 {
                            module.pop();
                            let mut candidate = module.clone();
                            candidate.push(segments[0].clone());
                            candidates.push(candidate);
                        }
                        if let Some(globs) = self.guard.globs.get(&self.file).cloned() {
                            for glob in globs {
                                let mut candidate = glob.clone();
                                candidate.push(segments[0].clone());
                                candidates.push(self.guard.resolve_absolute(candidate));
                            }
                        }
                    }
                    for candidate in candidates {
                        if candidate.len() < 2 {
                            continue;
                        }
                        let (module, name) = candidate.split_at(candidate.len() - 1);
                        if let Some(flows) = self
                            .guard
                            .fn_generic_wrappers
                            .get(&(module.to_vec(), name[0].clone(), args.len()))
                            .cloned()
                        {
                            for (callee_param, field, key) in flows {
                                let Some(callee_arg) = args.get(callee_param) else {
                                    continue;
                                };
                                let callee_arg = callee_arg.clone();
                                match (&field, &key) {
                                    (None, GenericKey::Param(key_param)) => {
                                        let key_expr = args.get(*key_param).cloned();
                                        self.settle_generic(
                                            &callee_arg,
                                            key_expr.as_ref(),
                                            None,
                                            args.len(),
                                        );
                                    }
                                    (None, GenericKey::Literal(literal)) => {
                                        let literal = literal.clone();
                                        self.settle_generic(
                                            &callee_arg,
                                            None,
                                            Some(&literal),
                                            args.len(),
                                        );
                                    }
                                    (Some(field), key) => {
                                        let receiver = self.classify(&callee_arg);
                                        let field_bound = receiver.fields.and_then(|fields| {
                                            fields
                                                .iter()
                                                .find(|(name, _)| name == field)
                                                .map(|(_, bound)| bound.clone())
                                        });
                                        match field_bound.and_then(|bound| bound.callee) {
                                            Some(callees) => {
                                                let mut seen: Vec<Owner> = Vec::new();
                                                for callee in callees {
                                                    if seen.contains(&callee.owner) {
                                                        continue;
                                                    }
                                                    seen.push(callee.owner.clone());
                                                    match key {
                                                        GenericKey::Param(key_param) => {
                                                            if let Some(arg) = args.get(*key_param)
                                                            {
                                                                let arg = arg.clone();
                                                                self.record_key_arg(
                                                                    &callee.owner,
                                                                    &arg,
                                                                );
                                                            }
                                                        }
                                                        GenericKey::Literal(literal) => {
                                                            self.keys.push((
                                                                self.file.clone(),
                                                                callee.owner,
                                                                literal.clone(),
                                                            ));
                                                        }
                                                    }
                                                }
                                            }
                                            None => {
                                                if self.flow_mode {
                                                    if let Some(source) =
                                                        self.generic_callee_source(&callee_arg)
                                                    {
                                                        let source = match source {
                                                            GenericCallee::Param(param) => {
                                                                GenericCallee::ParamField(
                                                                    param,
                                                                    field.clone(),
                                                                )
                                                            }
                                                            other => other,
                                                        };
                                                        let flow = (source, key.clone());
                                                        if !self.generic_flows.contains(&flow) {
                                                            self.generic_flows.push(flow);
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            // Fall through to the plain
                            // callee recording: a generic
                            // flow through a handler parameter
                            // (search_pill passing its field
                            // to on_action) must not shadow
                            // the same function's plain
                            // wrapper flow for its key
                            // parameter.
                            break;
                        }
                    }
                }
            }
            let callees = self.callees_for_expr(func, args.len());
            match callees {
                Some(callees) => {
                    for callee in callees {
                        for key_arg in callee.key_args {
                            if let Some(arg) = args.get(key_arg) {
                                let arg = arg.clone();
                                self.record_key_arg(&callee.owner.clone(), &arg);
                            }
                        }
                    }
                }
                None => {
                    // A generic callee in flow mode: f(k, l)
                    // or (self.f)(k, l) makes the enclosing
                    // definition a generic wrapper.
                    if self.flow_mode {
                        if let Some(source) = self.generic_callee_source(func) {
                            let mut recorded = false;
                            for arg in args {
                                for param in self.param_references(arg) {
                                    let flow = (source.clone(), GenericKey::Param(param));
                                    if !self.generic_flows.contains(&flow) {
                                        self.generic_flows.push(flow);
                                    }
                                    recorded = true;
                                }
                            }
                            if !recorded {
                                for arg in args {
                                    if let Ok(KeyEval::Keys(keys)) = self.eval_key(arg) {
                                        for key in keys.into_iter().filter(|k| key_shaped(k)) {
                                            let flow = (source.clone(), GenericKey::Literal(key));
                                            if !self.generic_flows.contains(&flow) {
                                                self.generic_flows.push(flow);
                                            }
                                        }
                                    }
                                }
                            }
                            return;
                        }
                    }
                    // An unplaced callee with a lookup's
                    // name, or one tainted by a lookup
                    // value inside an indirection form,
                    // naming a static key fails closed;
                    // any other unknown call is runtime
                    // territory the dotted inventory covers
                    // where its literal is named.
                    if self.flow_mode {
                        return;
                    }
                    // An indirection callee the guard
                    // cannot place (a bound callback, a
                    // field, an index, a deref, a returned
                    // callable) naming a static key fails
                    // closed: the callee may be the lookup
                    // itself, passed in from anywhere.
                    let static_first = args.first().is_some_and(|first| {
                        self.may_name_static_key(first)
                            && matches!(self.eval_key(first), Ok(KeyEval::Keys(keys))
                                if keys.iter().any(|key| key_shaped(key)))
                    });
                    let indirection = match func {
                        syn::Expr::Path(path) => {
                            let segments = path_segments_expr(path);
                            segments.len() == 1 && self.lookup_env(&segments[0]).is_some()
                        }
                        syn::Expr::Field(_)
                        | syn::Expr::Index(_)
                        | syn::Expr::Unary(_)
                        | syn::Expr::Call(_)
                        | syn::Expr::MethodCall(_)
                        | syn::Expr::Macro(_) => true,
                        _ => false,
                    };
                    if indirection && static_first {
                        self.errors.push(format!(
                            "{}: unrecognised indirect lookup callee naming a static key",
                            self.file
                        ));
                        return;
                    }
                    let lookup_name = callee_name(func).is_some_and(|name| {
                        matches!(
                            name.as_str(),
                            "t" | "tf" | "try_t" | "plural" | "s" | "sf" | "label" | "tr"
                        )
                    });
                    let tainted = static_first && self.callee_tainted(func);
                    if (lookup_name || tainted) && static_first {
                        self.errors.push(format!(
                            "{}: unrecognised lookup form naming a static key",
                            self.file
                        ));
                    }
                }
            }
        }

        /// Whether a callee expression carries a lookup
        /// value somewhere inside an indirection form the
        /// resolver could not place.
        fn callee_tainted(&mut self, func: &syn::Expr) -> bool {
            struct Scan<'a, 'b> {
                walker: &'b mut Walker<'a>,
                tainted: bool,
            }
            impl<'ast> syn::visit::Visit<'ast> for Scan<'_, '_> {
                fn visit_expr_path(&mut self, path: &'ast syn::ExprPath) {
                    let segments = path_segments_expr(path);
                    if self.walker.callees_for_path(&segments, 2).is_some()
                        || self.walker.callees_for_binding_path(&segments).is_some()
                    {
                        self.tainted = true;
                    }
                    if segments.len() == 1 {
                        if let Some(bound) = self.walker.lookup_env(&segments[0]) {
                            if bound.callee.is_some() || !bound.generic.is_empty() {
                                self.tainted = true;
                            }
                        }
                    }
                }
            }
            // A plain path is the callee itself, judged by
            // name above; taint is for indirection forms.
            if matches!(func, syn::Expr::Path(_)) {
                return false;
            }
            let mut scan = Scan { walker: self, tainted: false };
            syn::visit::visit_expr(&mut scan, func);
            scan.tainted
        }

        fn callees_for_expr(&mut self, func: &syn::Expr, arg_count: usize) -> Option<Vec<Callee>> {
            if self.depth > 64 {
                return None;
            }
            self.depth += 1;
            let result = self.callees_for_expr_inner(func, arg_count);
            self.depth -= 1;
            result
        }

        fn callees_for_expr_inner(
            &mut self,
            func: &syn::Expr,
            arg_count: usize,
        ) -> Option<Vec<Callee>> {
            match func {
                syn::Expr::Path(path) => {
                    let segments = path_segments_expr(path);
                    if segments.len() == 1 {
                        if let Some(bound) = self.lookup_env(&segments[0]).cloned() {
                            if bound.callee.is_some() {
                                return bound.callee;
                            }
                        }
                    }
                    if let Some(callees) = self.callees_for_path(&segments, arg_count) {
                        if !callees.is_empty() {
                            return Some(callees);
                        }
                    }
                    // A const, static or associated const
                    // holding the lookup: F2(..), Type::F(..).
                    let absolute = self.resolve_segments(&segments);
                    let const_held = absolute.len() >= 2 && {
                        let (module, name) = absolute.split_at(absolute.len() - 1);
                        self.guard.consts.contains_key(&(module.to_vec(), name[0].clone()))
                            || self
                                .guard
                                .thread_locals
                                .contains_key(&(module.to_vec(), name[0].clone()))
                    } || segments.len() >= 2
                        && self.guard.assoc_consts.contains_key(&(
                            segments[segments.len() - 2].clone(),
                            segments[segments.len() - 1].clone(),
                        ));
                    if const_held {
                        self.classify(func).callee
                    } else {
                        None
                    }
                }
                syn::Expr::Paren(inner) => self.callees_for_expr(&inner.expr, arg_count),
                syn::Expr::Group(inner) => self.callees_for_expr(&inner.expr, arg_count),
                syn::Expr::Cast(inner) => self.callees_for_expr(&inner.expr, arg_count),
                syn::Expr::Reference(inner) => self.callees_for_expr(&inner.expr, arg_count),
                syn::Expr::Unary(inner) => {
                    // (*ProbeD)(..): through Deref, a
                    // container, or a plain deref of a
                    // bound callee.
                    self.classify(func)
                        .callee
                        .or_else(|| self.callees_for_expr(&inner.expr, arg_count))
                }
                syn::Expr::Await(inner) => self.callees_for_expr(&inner.base, arg_count),
                syn::Expr::Try(inner) => self.callees_for_expr(&inner.expr, arg_count),
                syn::Expr::Block(block) => {
                    let bound = self.classify(func);
                    if bound.callee.is_some() {
                        return bound.callee;
                    }
                    block.block.stmts.last().and_then(|stmt| match stmt {
                        syn::Stmt::Expr(expr, None) => {
                            let expr = expr.clone();
                            self.callees_for_expr(&expr, arg_count)
                        }
                        _ => None,
                    })
                }
                syn::Expr::Index(index) => {
                    let bound = self.classify(&index.expr);
                    match bound.elems {
                        Some(elems) => match literal_index(&index.index) {
                            Some(at) => elems.get(at).and_then(|elem| elem.callee.clone()),
                            None => Some(
                                elems
                                    .iter()
                                    .filter_map(|elem| elem.callee.clone())
                                    .flatten()
                                    .collect(),
                            ),
                        },
                        None => bound.inner.and_then(|inner| inner.callee.clone()),
                    }
                }
                syn::Expr::Field(field) => {
                    let bound = self.classify(&field.base);
                    let found = match &field.member {
                        syn::Member::Named(name) => bound
                            .fields
                            .as_ref()
                            .and_then(|fields| {
                                fields
                                    .iter()
                                    .find(|(field_name, _)| field_name == &ident_name(name))
                                    .map(|(_, bound)| bound.clone())
                            })
                            .or_else(|| {
                                bound.inner.as_ref().and_then(|inner| {
                                    inner.fields.as_ref().and_then(|fields| {
                                        fields
                                            .iter()
                                            .find(|(field_name, _)| field_name == &ident_name(name))
                                            .map(|(_, bound)| bound.clone())
                                    })
                                })
                            }),
                        syn::Member::Unnamed(index) => bound
                            .elems
                            .as_ref()
                            .and_then(|elems| elems.get(index.index as usize).cloned()),
                    };
                    found.and_then(|bound| bound.callee)
                }
                syn::Expr::Closure(_) => self.classify(func).callee,
                syn::Expr::If(branch) => {
                    let mut found = Vec::new();
                    if let Some(syn::Stmt::Expr(expr, None)) = branch.then_branch.stmts.last() {
                        let expr = expr.clone();
                        if let Some(callees) = self.callees_for_expr(&expr, arg_count) {
                            found.extend(callees);
                        }
                    }
                    if let Some((_, otherwise)) = &branch.else_branch {
                        let otherwise = (**otherwise).clone();
                        if let Some(callees) = self.callees_for_expr(&otherwise, arg_count) {
                            found.extend(callees);
                        }
                    }
                    if found.is_empty() {
                        self.classify(func).callee
                    } else {
                        Some(found)
                    }
                }
                syn::Expr::Match(branch) => {
                    let mut found = Vec::new();
                    for arm in &branch.arms {
                        let body = (*arm.body).clone();
                        if let Some(callees) = self.callees_for_expr(&body, arg_count) {
                            found.extend(callees);
                        }
                    }
                    if found.is_empty() {
                        None
                    } else {
                        Some(found)
                    }
                }
                syn::Expr::Macro(mac) => {
                    // A macro expanding to the callee.
                    match self.expand_macro_expr(&mac.mac) {
                        Some(expr) => self.callees_for_expr(&expr, arg_count),
                        None => None,
                    }
                }
                syn::Expr::Call(call) => {
                    // A container constructor, a closure
                    // returning a lookup, a function or
                    // associated function returning one:
                    // Box::new(t)(..), h()("call.admit", l),
                    // get()("call.admit", l).
                    if let Some(callees) = self.classify(func).callee {
                        if !callees.is_empty() {
                            return Some(callees);
                        }
                    }
                    let mut found = Vec::new();
                    if let syn::Expr::Path(path) = &*call.func {
                        let segments = path_segments_expr(path);
                        let definitions = self
                            .fn_definitions(&segments, call.args.len())
                            .or_else(|| self.assoc_fn_definitions(&segments, call.args.len()));
                        if let Some(definitions) = definitions {
                            for definition in definitions {
                                let bound = self.return_bound(&definition);
                                if let Some(callees) = bound.callee {
                                    found.extend(callees);
                                }
                            }
                        }
                    }
                    if found.is_empty() {
                        None
                    } else {
                        Some(found)
                    }
                }
                syn::Expr::MethodCall(call) => {
                    // A method returning a lookup, or a
                    // container unwrap of one.
                    if let Some(callees) = self.classify(func).callee {
                        if !callees.is_empty() {
                            return Some(callees);
                        }
                    }
                    let method = ident_name(&call.method);
                    let receiver = (*call.receiver).clone();
                    let definitions = self.select_method_defs(&method, call.args.len(), &receiver);
                    let mut found = Vec::new();
                    for definition in definitions {
                        let bound = self.return_bound(&definition);
                        if let Some(callees) = bound.callee {
                            found.extend(callees);
                        }
                    }
                    if found.is_empty() {
                        None
                    } else {
                        Some(found)
                    }
                }
                _ => self.classify(func).callee,
            }
        }

        fn process_method(&mut self, call: &syn::ExprMethodCall) {
            let method = ident_name(&call.method);
            let args: Vec<syn::Expr> = call.args.iter().cloned().collect();
            // A generic method: the receiver's field
            // holds the callee actually passed.
            if let Some(flows) = self.guard.method_generic_wrappers.get(&method).cloned() {
                let receiver_type = self.cheap_receiver_type(&call.receiver);
                for (arity, key, field, self_type, file) in flows {
                    if arity != args.len() + 1 {
                        continue;
                    }
                    let applies = match &receiver_type {
                        Some(receiver_type) => {
                            self_type.as_deref() == Some(receiver_type.as_str())
                                || self_type
                                    .as_ref()
                                    .is_some_and(|name| self.guard.trait_names.contains(name))
                        }
                        None => file == self.file,
                    };
                    if !applies {
                        continue;
                    }
                    if self.flow_mode {
                        // (self.f)(k, l) inside another
                        // method is already the generic
                        // flow; a call to it with a
                        // parameter key propagates the
                        // receiver field source.
                        if let syn::Expr::Path(path) = &*call.receiver {
                            if path_segments_expr(path) == ["self"] {
                                match &key {
                                    GenericKey::Param(key_param) => {
                                        if let Some(arg) =
                                            key_param.checked_sub(1).and_then(|at| args.get(at))
                                        {
                                            for param in self.param_references(arg) {
                                                let flow = (
                                                    GenericCallee::SelfField(field.clone()),
                                                    GenericKey::Param(param),
                                                );
                                                if !self.generic_flows.contains(&flow) {
                                                    self.generic_flows.push(flow);
                                                }
                                            }
                                        }
                                    }
                                    GenericKey::Literal(literal) => {
                                        let flow = (
                                            GenericCallee::SelfField(field.clone()),
                                            GenericKey::Literal(literal.clone()),
                                        );
                                        if !self.generic_flows.contains(&flow) {
                                            self.generic_flows.push(flow);
                                        }
                                    }
                                }
                                continue;
                            }
                        }
                    }
                    let receiver = self.classify(&call.receiver);
                    let field_bound = receiver.fields.and_then(|fields| {
                        fields
                            .iter()
                            .find(|(name, _)| *name == field)
                            .map(|(_, bound)| bound.clone())
                    });
                    match field_bound.and_then(|bound| bound.callee) {
                        Some(callees) => {
                            let mut seen: Vec<Owner> = Vec::new();
                            for callee in callees {
                                if seen.contains(&callee.owner) {
                                    continue;
                                }
                                seen.push(callee.owner.clone());
                                match &key {
                                    GenericKey::Param(key_param) => {
                                        let arg = if *key_param == 0 {
                                            Some((*call.receiver).clone())
                                        } else {
                                            args.get(key_param - 1).cloned()
                                        };
                                        if let Some(arg) = arg {
                                            self.record_key_arg(&callee.owner, &arg);
                                        }
                                    }
                                    GenericKey::Literal(literal) => {
                                        if !self.flow_mode {
                                            self.keys.push((
                                                self.file.clone(),
                                                callee.owner,
                                                literal.clone(),
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                        None => {
                            // The receiver's callee field is
                            // not statically placed and a
                            // static key feeds it: fail
                            // closed.
                            let static_key = match &key {
                                GenericKey::Literal(literal) => key_shaped(literal),
                                GenericKey::Param(key_param) => key_param
                                    .checked_sub(1)
                                    .and_then(|at| args.get(at))
                                    .is_some_and(|arg| {
                                        matches!(self.eval_key(arg), Ok(KeyEval::Keys(keys))
                                            if keys.iter().any(|k| key_shaped(k)))
                                    }),
                            };
                            if static_key && !self.flow_mode {
                                self.errors.push(format!(
                                    "{}: unrecognised generic lookup callee naming a static key",
                                    self.file
                                ));
                            }
                        }
                    }
                }
            }
            let Some(flows) = self.guard.method_wrappers.get(&method).cloned() else {
                return;
            };
            let receiver_type = self.cheap_receiver_type(&call.receiver);
            let same_file = flows.iter().any(|(_, _, _, _, file)| *file == self.file);
            for (arity, param, owner, self_type, file) in flows {
                if arity != args.len() + 1 {
                    continue;
                }
                let applies = match &receiver_type {
                    Some(receiver_type) => {
                        self_type.as_deref() == Some(receiver_type.as_str())
                            || self_type
                                .as_ref()
                                .is_some_and(|name| self.guard.trait_names.contains(name))
                    }
                    None => !same_file || file == self.file,
                };
                if applies {
                    // Parameter 0 is the receiver itself:
                    // "call.admit".trk(l) names its key
                    // as the receiver.
                    let arg = if param == 0 {
                        Some((*call.receiver).clone())
                    } else {
                        args.get(param - 1).cloned()
                    };
                    if let Some(arg) = arg {
                        self.record_key_arg(&owner, &arg);
                    }
                }
            }
        }

        fn process_macro(&mut self, mac: &syn::Macro) {
            let name = mac
                .path
                .segments
                .last()
                .map(|segment| ident_name(&segment.ident))
                .unwrap_or_default();
            if name == "include" {
                return; // The declared-files pass judges it.
            }
            if tokens_declare_module(&mac.tokens) {
                self.errors.push(format!(
                    "{}: macro {name}! declares a module the guard cannot scan",
                    self.file
                ));
                return;
            }
            if let Some(definition) = self.guard.macros.get(&name).cloned() {
                if definition.wrappers.is_empty() {
                    // A macro whose callee or inner
                    // macro only appears after
                    // substitution: $f:path called with
                    // the lookup path, a macro calling
                    // a wrapper macro or function. Scan
                    // the expansion this invocation
                    // actually produces, so the lookup
                    // it names is enumerated instead
                    // of passing as an unknown macro.
                    if let Some(expanded) = self.expand_macro_expr(mac) {
                        let tokens = quote::ToTokens::to_token_stream(&expanded);
                        self.scan_tokens(&tokens);
                        return;
                    }
                }
                if !definition.wrappers.is_empty() {
                    // Every argument the wrapper metavar
                    // binds, once per repetition: a
                    // repetition wrapping the lookup
                    // paints each key it is given.
                    match macro_arg_bindings(&definition, &mac.tokens) {
                        Some((_, bindings)) => {
                            for (owner, metavar) in &definition.wrappers {
                                if let Some(args) = bindings.get(metavar) {
                                    for arg in args {
                                        match syn::parse2::<syn::Expr>(arg.clone()) {
                                            Ok(expr) => self.record_key_arg(owner, &expr),
                                            Err(_) => self.errors.push(format!(
                                                "{}: lookup macro {name}! argument does not parse",
                                                self.file
                                            )),
                                        }
                                    }
                                }
                            }
                        }
                        None => self.errors.push(format!(
                            "{}: lookup macro {name}! has a pattern the guard cannot map",
                            self.file
                        )),
                    }
                    return;
                }
            }
            self.scan_tokens(&mac.tokens);
        }

        /// Nested lookup calls and wrapper macro
        /// invocations inside a macro's tokens, which
        /// syn does not visit as expressions.
        fn scan_tokens(&mut self, tokens: &proc_macro2::TokenStream) {
            for (segments, args) in token_calls(tokens) {
                let callees = self.callees_for_path(&segments, args.len()).or_else(|| {
                    self.guard.callees_for_absolute(&macro_path_absolute(&segments), args.len())
                });
                if let Some(callees) = callees {
                    for callee in callees {
                        for key_arg in callee.key_args {
                            if let Some(arg) = args.get(key_arg) {
                                if let Ok(expr) = syn::parse2::<syn::Expr>(arg.clone()) {
                                    self.record_key_arg(&callee.owner.clone(), &expr);
                                }
                            }
                        }
                    }
                }
            }
            // Wrapper macro invocations nested in tokens.
            fn invocations(
                tokens: &proc_macro2::TokenStream,
                out: &mut Vec<(String, proc_macro2::TokenStream)>,
            ) {
                let trees: Vec<proc_macro2::TokenTree> = tokens.clone().into_iter().collect();
                let mut at = 0;
                while at < trees.len() {
                    match &trees[at] {
                        proc_macro2::TokenTree::Ident(ident)
                            if matches!(
                                trees.get(at + 1),
                                Some(proc_macro2::TokenTree::Punct(p)) if p.as_char() == '!'
                            ) =>
                        {
                            if let Some(proc_macro2::TokenTree::Group(group)) = trees.get(at + 2) {
                                out.push((ident_name(ident), group.stream()));
                                invocations(&group.stream(), out);
                                at += 3;
                                continue;
                            }
                            at += 1;
                        }
                        proc_macro2::TokenTree::Group(group) => {
                            invocations(&group.stream(), out);
                            at += 1;
                        }
                        _ => at += 1,
                    }
                }
            }
            let mut found = Vec::new();
            invocations(tokens, &mut found);
            for (name, inner) in found {
                if let Some(definition) = self.guard.macros.get(&name).cloned() {
                    if definition.wrappers.is_empty() {
                        continue;
                    }
                    if let Some((_, bindings)) = macro_arg_bindings(&definition, &inner) {
                        for (owner, metavar) in &definition.wrappers {
                            if let Some(args) = bindings.get(metavar) {
                                for arg in args {
                                    if let Ok(expr) = syn::parse2::<syn::Expr>(arg.clone()) {
                                        self.record_key_arg(owner, &expr);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn callee_name(func: &syn::Expr) -> Option<String> {
        match func {
            syn::Expr::Path(path) => {
                path.path.segments.last().map(|segment| ident_name(&segment.ident))
            }
            syn::Expr::Paren(inner) => callee_name(&inner.expr),
            syn::Expr::Group(inner) => callee_name(&inner.expr),
            syn::Expr::Cast(inner) => callee_name(&inner.expr),
            _ => None,
        }
    }

    /// A numeric literal's value, whatever radix or
    /// suffix it carries, through casts and parens:
    /// the byte and code point a numeric key form
    /// names. `None` for anything not a literal.
    fn literal_int_value(expr: &syn::Expr) -> Option<u64> {
        match expr {
            syn::Expr::Lit(lit) => match &lit.lit {
                syn::Lit::Int(int) => {
                    let repr = int.to_string();
                    let (radix, digits) = if let Some(rest) =
                        repr.strip_prefix("0x").or_else(|| repr.strip_prefix("0X"))
                    {
                        (16, rest)
                    } else if let Some(rest) =
                        repr.strip_prefix("0o").or_else(|| repr.strip_prefix("0O"))
                    {
                        (8, rest)
                    } else if let Some(rest) =
                        repr.strip_prefix("0b").or_else(|| repr.strip_prefix("0B"))
                    {
                        (2, rest)
                    } else {
                        (10, repr.as_str())
                    };
                    let digits: String = digits
                        .chars()
                        .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                        .filter(|ch| *ch != '_')
                        .collect();
                    // The suffix (u8, u32, usize and kin)
                    // trails the digits; in hex it can
                    // only start where a digit cannot, so
                    // trim a known suffix spelling.
                    let digits = [
                        "usize", "isize", "u128", "i128", "u64", "i64", "u32", "i32", "u16", "i16",
                        "u8", "i8",
                    ]
                    .iter()
                    .find_map(|suffix| digits.strip_suffix(suffix))
                    .unwrap_or(&digits);
                    u64::from_str_radix(digits, radix).ok()
                }
                syn::Lit::Byte(byte) => Some(u64::from(byte.value())),
                syn::Lit::Char(value) => Some(u64::from(value.value())),
                _ => None,
            },
            syn::Expr::Paren(inner) => literal_int_value(&inner.expr),
            syn::Expr::Group(inner) => literal_int_value(&inner.expr),
            syn::Expr::Cast(inner) => literal_int_value(&inner.expr),
            syn::Expr::Reference(inner) => literal_int_value(&inner.expr),
            _ => None,
        }
    }

    fn literal_index(expr: &syn::Expr) -> Option<usize> {
        match expr {
            syn::Expr::Lit(lit) => match &lit.lit {
                syn::Lit::Int(int) => int.base10_parse::<usize>().ok(),
                _ => None,
            },
            syn::Expr::Paren(inner) => literal_index(&inner.expr),
            _ => None,
        }
    }

    impl<'a> Walker<'a> {
        /// What a key argument statically names. A form
        /// carrying a string literal this guard cannot
        /// fold is an error, never a silent runtime key.
        /// The keys an expression folds to, or the
        /// fail-closed sentinel when it names a static
        /// form the guard cannot fold: classifying such
        /// a binding as no keys at all widened it to a
        /// runtime key at the lookup.
        fn eval_keys_or_sentinel(&mut self, expr: &syn::Expr) -> Option<KeyEval> {
            match self.eval_key(expr) {
                Ok(keys) => Some(keys),
                Err(_) => Some(KeyEval::Keys(vec!["\u{0}tainted".to_owned()])),
            }
        }

        fn eval_key(&mut self, expr: &syn::Expr) -> Result<KeyEval, String> {
            if self.depth > 64 {
                return Err("key expression folds too deep".into());
            }
            // Memoised like classify: eval and classify
            // recurse into each other over the same
            // receiver chain, and evaluating it at
            // every level made the walk exponential in
            // chain depth.
            let cache_key = self.cache_key(expr);
            if let Some(key) = &cache_key {
                if let Some(result) = self.eval_cache.get(key) {
                    return result.clone();
                }
            }
            self.depth += 1;
            let result = self.eval_key_inner(expr);
            self.depth -= 1;
            if let Some(key) = cache_key {
                if self.eval_cache.len() > 32768 {
                    self.eval_cache.clear();
                }
                self.eval_cache.insert(key, result.clone());
            }
            result
        }

        /// The element bound a collection or iterator
        /// yields: every element merged, widening only.
        fn element_bound(bound: &Bound) -> Bound {
            if bound_tainted(bound) {
                return tainted_bound();
            }
            // A container's element is its inner value,
            // not the inner value's own elements: an
            // Option<(name, key)> from find yields the
            // tuple, whose fields then bind by position.
            // Merging the tuple fields here lost the key
            // in table.iter().find(..).map(|(_, v)| *v).
            if let Some(inner) = &bound.inner {
                if matches!(
                    bound.type_name.as_deref(),
                    Some(
                        "Option"
                            | "Some"
                            | "Ok"
                            | "Cell"
                            | "RefCell"
                            | "Rc"
                            | "Arc"
                            | "Mutex"
                            | "RwLock"
                            | "Cow"
                            | "Borrowed"
                            | "Owned"
                            | "Receiver"
                            | "Result"
                            | "Err"
                    )
                ) {
                    return (**inner).clone();
                }
            }
            match &bound.elems {
                Some(elems) if elems.len() == 1 => elems[0].clone(),
                Some(elems) if !elems.is_empty() => merge_bounds((**elems).clone()),
                _ => match &bound.inner {
                    Some(inner) => (**inner).clone(),
                    None => Bound {
                        keys: Some(KeyEval::Runtime),
                        type_name: bound.elem_type.clone(),
                        ..Bound::default()
                    },
                },
            }
        }

        /// Evaluate a closure body with its parameters
        /// bound to `bound` (the element or inner value
        /// the combinator passes it).
        fn eval_closure_with(
            &mut self,
            closure: &syn::ExprClosure,
            bound: Bound,
        ) -> Result<KeyEval, String> {
            self.env.push(HashMap::new());
            for pat in &closure.inputs {
                self.bind_pattern(pat, bound.clone());
            }
            let result = self.eval_key(&closure.body);
            self.env.pop();
            result
        }

        /// A static string or char argument: a literal,
        /// or a binding folding to exactly one key.
        fn static_string_arg(&mut self, expr: &syn::Expr) -> Option<String> {
            if let syn::Expr::Lit(lit) = expr {
                if let syn::Lit::Char(value) = &lit.lit {
                    return Some(value.value().to_string());
                }
            }
            if let Some(value) = literal_int_value(expr) {
                if let Ok(value) = u32::try_from(value) {
                    if let Some(value) = char::from_u32(value) {
                        return Some(value.to_string());
                    }
                }
            }
            match self.eval_key(expr) {
                Ok(KeyEval::Keys(keys)) if keys.len() == 1 => Some(keys[0].clone()),
                _ => None,
            }
        }

        /// A static index: a literal, or a binding or
        /// expression folding to one numeric value (a
        /// find position plus one, a byte arithmetic
        /// result).
        fn static_index(&mut self, expr: &syn::Expr) -> Option<usize> {
            if let Some(at) = literal_index(expr) {
                return Some(at);
            }
            let bound = self.classify(expr);
            match &bound.num {
                Some(values) if values.len() == 1 => usize::try_from(values[0]).ok(),
                _ => None,
            }
        }

        /// Whether a call path names a `core::mem`
        /// function, however it is spelled or imported.
        fn is_mem_fn(&self, segments: &[String], name: &str) -> bool {
            let resolved = self.resolve_segments(segments);
            let ends_mem = |path: &[String]| {
                path.len() >= 2 && path[path.len() - 2] == "mem" && path[path.len() - 1] == name
            };
            (ends_mem(segments) || ends_mem(&resolved))
                && self.fn_definitions(segments, 2).is_none()
                && self.assoc_fn_definitions(segments, 2).is_none()
        }

        /// The string a static byte or code point
        /// sequence names: an array, vec or binding
        /// whose every element folds to one character.
        /// `Some(Err)` is a static sequence this guard
        /// cannot fold, which fails closed; `None` is
        /// a genuinely runtime sequence.
        fn static_sequence_string(&mut self, expr: &syn::Expr) -> Option<Result<String, String>> {
            let bound = self.classify(expr);
            let elems = bound
                .elems
                .clone()
                .or_else(|| bound.inner.as_ref().and_then(|inner| inner.elems.clone()));
            if let Some(elems) = elems {
                if elems.is_empty() {
                    return Some(Ok(String::new()));
                }
                let mut folded = String::new();
                let mut any_static = false;
                for elem in elems.iter() {
                    match &elem.keys {
                        Some(KeyEval::Keys(keys)) if keys.len() == 1 => {
                            any_static = true;
                            folded.push_str(&keys[0]);
                        }
                        Some(KeyEval::Keys(_)) => {
                            return Some(
                                Err("a static byte sequence element does not fold".into()),
                            );
                        }
                        _ => {
                            if any_static {
                                return Some(Err(
                                    "a static byte sequence mixes a runtime element".into()
                                ));
                            }
                            return None;
                        }
                    }
                }
                return Some(Ok(folded));
            }
            match &bound.keys {
                Some(KeyEval::Keys(keys)) if keys.len() == 1 => Some(Ok(keys[0].clone())),
                Some(KeyEval::Keys(_)) => Some(Err("a static byte sequence does not fold".into())),
                _ => None,
            }
        }

        fn eval_key_inner(&mut self, expr: &syn::Expr) -> Result<KeyEval, String> {
            match expr {
                syn::Expr::Lit(lit) => match &lit.lit {
                    syn::Lit::Str(value) => Ok(KeyEval::Keys(vec![value.value()])),
                    syn::Lit::Char(value) => Ok(KeyEval::Keys(vec![value.value().to_string()])),
                    syn::Lit::ByteStr(value) => Ok(KeyEval::Keys(vec![String::from_utf8_lossy(
                        &value.value(),
                    )
                    .into_owned()])),
                    syn::Lit::Byte(value) => {
                        Ok(KeyEval::Keys(vec![(value.value() as char).to_string()]))
                    }
                    _ => Err("a non-string literal names a lookup key".into()),
                },
                syn::Expr::Paren(inner) => self.eval_key(&inner.expr),
                syn::Expr::Group(inner) => self.eval_key(&inner.expr),
                syn::Expr::Reference(inner) => self.eval_key(&inner.expr),
                syn::Expr::Cast(inner) => self.eval_key(&inner.expr),
                syn::Expr::Unary(inner) => {
                    // *cell, *rc, *ProbeD: through the
                    // container or the Deref impl.
                    let bound = self.classify(expr);
                    if let Some(keys) = bound.keys {
                        if matches!(keys, KeyEval::Keys(_)) {
                            return Ok(keys);
                        }
                    }
                    self.eval_key(&inner.expr)
                }
                syn::Expr::Await(inner) => self.eval_key(&inner.base),
                syn::Expr::Try(inner) => self.eval_key(&inner.expr),
                syn::Expr::Block(block) => self.eval_block(&block.block),
                syn::Expr::Unsafe(block) => self.eval_block(&block.block),
                syn::Expr::Async(block) => self.eval_block(&block.block),
                syn::Expr::Const(block) => self.eval_block(&block.block),
                syn::Expr::Loop(loop_expr) => {
                    let mut result = KeyEval::Runtime;
                    let mut breaks = Vec::new();
                    collect_breaks(&loop_expr.body, &mut breaks);
                    for expr in breaks {
                        result = result.merge(self.eval_key(&expr)?);
                    }
                    Ok(result)
                }
                syn::Expr::If(branch) => {
                    // if let Some(k) = Some("call.admit")
                    // binds k for the then branch.
                    self.env.push(HashMap::new());
                    if let syn::Expr::Let(let_expr) = &*branch.cond {
                        let bound = self.classify(&let_expr.expr);
                        self.bind_pattern(&let_expr.pat, bound);
                    }
                    let result = self.eval_block(&branch.then_branch);
                    self.env.pop();
                    if let Some((_, otherwise)) = &branch.else_branch {
                        return Ok(result?.merge(self.eval_key(otherwise)?));
                    }
                    result
                }
                syn::Expr::Match(branch) => {
                    let scrutinee = self.classify(&branch.expr);
                    let mut result = KeyEval::Runtime;
                    for arm in &branch.arms {
                        self.env.push(HashMap::new());
                        self.bind_pattern(&arm.pat, scrutinee.clone());
                        let folded = self.eval_key(&arm.body);
                        self.env.pop();
                        result = result.merge(folded?);
                    }
                    Ok(result)
                }
                syn::Expr::Path(path) => self.eval_path(&path_segments_expr(path)),
                syn::Expr::Index(index) => {
                    let bound = self.classify(&index.expr);
                    if bound_tainted(&bound) {
                        return Ok(KeyEval::Keys(vec!["\u{0}tainted".to_owned()]));
                    }
                    if let Some(elems) = &bound.elems {
                        match literal_index(&index.index) {
                            Some(at) => {
                                return match elems.get(at) {
                                    Some(elem) => Ok(elem.keys.clone().unwrap_or(KeyEval::Runtime)),
                                    None => Err("a key array index stands out of range".into()),
                                };
                            }
                            None => {
                                // A map-shaped table indexed
                                // by its static name, else
                                // every element widened.
                                if let Some(name) = self.static_string_arg(&index.index) {
                                    for elem in elems.iter() {
                                        if let Some(fields) = &elem.elems {
                                            if fields.len() == 2 {
                                                if let Some(KeyEval::Keys(keys)) = &fields[0].keys {
                                                    if keys.contains(&name) {
                                                        return Ok(fields[1]
                                                            .keys
                                                            .clone()
                                                            .unwrap_or(KeyEval::Runtime));
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                let element = Self::element_bound(&bound);
                                return Ok(element.keys.unwrap_or(KeyEval::Runtime));
                            }
                        }
                    }
                    // A string slice: "xcall.admit"[1..].
                    if let syn::Expr::Range(range) = &*index.index {
                        if let Ok(KeyEval::Keys(keys)) = self.eval_key(&index.expr) {
                            let from = match &range.start {
                                Some(start) => match self.static_index(start) {
                                    Some(at) => at,
                                    None => return self.runtime_or_error(expr),
                                },
                                None => 0,
                            };
                            let end_at = match &range.end {
                                Some(end) => self.static_index(end),
                                None => None,
                            };
                            let sliced: Vec<String> = keys
                                .iter()
                                .map(|key| {
                                    let to = end_at.unwrap_or(key.len());
                                    key.get(from..to.min(key.len())).unwrap_or("").to_owned()
                                })
                                .collect();
                            return Ok(KeyEval::Keys(sliced));
                        }
                    }
                    // A custom Index impl returning the key.
                    let receiver = (*index.expr).clone();
                    let definitions = self.select_method_defs("index", 1, &receiver);
                    if !definitions.is_empty() {
                        let mut result = KeyEval::Runtime;
                        let mut any_static = false;
                        for definition in definitions {
                            let folded = self.eval_fn_returns(&definition)?;
                            if matches!(folded, KeyEval::Keys(_)) {
                                any_static = true;
                            }
                            result = result.merge(folded);
                        }
                        if any_static {
                            return Ok(result);
                        }
                    }
                    if let Some(inner) = &bound.inner {
                        if let Some(keys) = &inner.keys {
                            return Ok(keys.clone());
                        }
                    }
                    self.runtime_or_error(expr)
                }
                syn::Expr::Field(field) => {
                    let bound = self.classify(&field.base);
                    if bound_tainted(&bound) {
                        return Ok(KeyEval::Keys(vec!["\u{0}tainted".to_owned()]));
                    }
                    let found = match &field.member {
                        syn::Member::Named(name) => bound
                            .fields
                            .as_ref()
                            .and_then(|fields| {
                                fields
                                    .iter()
                                    .find(|(field_name, _)| field_name == &ident_name(name))
                                    .map(|(_, bound)| bound.clone())
                            })
                            .or_else(|| {
                                bound.inner.as_ref().and_then(|inner| {
                                    inner.fields.as_ref().and_then(|fields| {
                                        fields
                                            .iter()
                                            .find(|(field_name, _)| field_name == &ident_name(name))
                                            .map(|(_, bound)| bound.clone())
                                    })
                                })
                            }),
                        syn::Member::Unnamed(index) => bound
                            .elems
                            .as_ref()
                            .and_then(|elems| elems.get(index.index as usize).cloned())
                            .or_else(|| {
                                bound.inner.as_ref().and_then(|inner| {
                                    inner
                                        .elems
                                        .as_ref()
                                        .and_then(|elems| elems.get(index.index as usize).cloned())
                                })
                            }),
                    };
                    match found {
                        Some(bound) => Ok(bound.keys.unwrap_or(KeyEval::Runtime)),
                        None => self.runtime_or_error(expr),
                    }
                }
                syn::Expr::MethodCall(call) => self.eval_method_key(call, expr),
                syn::Expr::Call(call) => {
                    // A key built from numeric bytes or
                    // code points names no dotted
                    // literal at all; fold the sequence
                    // it is built from, and fail closed
                    // on a static sequence that does not
                    // fold. mem::replace and mem::take
                    // return the value they displace.
                    if let syn::Expr::Path(path) = &*call.func {
                        let segments = path_segments_expr(path);
                        let last = segments.last().map(String::as_str);
                        if call.args.len() == 1
                            && matches!(
                                last,
                                Some(
                                    "from_utf8"
                                        | "from_utf8_unchecked"
                                        | "from_utf8_lossy"
                                        | "from_utf16"
                                        | "from_utf16_lossy"
                                )
                            )
                            && self.fn_definitions(&segments, 1).is_none()
                            && self.assoc_fn_definitions(&segments, 1).is_none()
                        {
                            return match self.static_sequence_string(&call.args[0]) {
                                Some(Ok(folded)) => Ok(KeyEval::Keys(vec![folded])),
                                Some(Err(error)) => Err(error),
                                None => self.runtime_or_error(expr),
                            };
                        }
                        if call.args.len() == 1 && last == Some("from_u32") {
                            if let Some(value) = literal_int_value(&call.args[0]) {
                                return match u32::try_from(value).ok().and_then(char::from_u32) {
                                    Some(value) => Ok(KeyEval::Keys(vec![value.to_string()])),
                                    None => Err("a static code point does not fold".into()),
                                };
                            }
                            let bound = self.classify(&call.args[0]);
                            if let Some(keys @ KeyEval::Keys(_)) = bound.keys {
                                return Ok(keys);
                            }
                            return self.runtime_or_error(expr);
                        }
                        if matches!(last, Some("replace" | "take"))
                            && self.is_mem_fn(&segments, last.unwrap_or_default())
                        {
                            if let Some(dest) = call.args.first() {
                                let bound = self.classify(dest);
                                return Ok(bound.keys.unwrap_or(KeyEval::Runtime));
                            }
                        }
                        if last == Some("swap") && self.is_mem_fn(&segments, "swap") {
                            return Ok(KeyEval::Runtime);
                        }
                    }
                    // A thread scope evaluates its
                    // closure with the scope bound, and
                    // a spawn names the closure body's
                    // value through the join handle.
                    if let syn::Expr::Path(path) = &*call.func {
                        let segments = path_segments_expr(path);
                        let last = segments.last().map(String::as_str);
                        if last == Some("scope") && call.args.len() == 1 {
                            if let syn::Expr::Closure(closure) = &call.args[0] {
                                return self.eval_closure_with(
                                    closure,
                                    Bound { type_name: Some("Scope".into()), ..Bound::default() },
                                );
                            }
                        }
                        if last == Some("spawn") && call.args.len() == 1 {
                            if let syn::Expr::Closure(closure) = &call.args[0] {
                                return self.eval_key(&closure.body);
                            }
                        }
                    }
                    // An empty string constructor names
                    // the empty key, so an accumulator
                    // seeded with it folds the fragments
                    // it gathers instead of widening to
                    // runtime at the first addition.
                    if let syn::Expr::Path(path) = &*call.func {
                        let segments = path_segments_expr(path);
                        let last = segments.last().map(String::as_str);
                        let owner =
                            segments.get(segments.len().saturating_sub(2)).map(String::as_str);
                        if owner == Some("String")
                            && ((matches!(last, Some("new" | "default")) && call.args.is_empty())
                                || (last == Some("with_capacity") && call.args.len() == 1))
                            && self.fn_definitions(&segments, call.args.len()).is_none()
                            && self.assoc_fn_definitions(&segments, call.args.len()).is_none()
                        {
                            return Ok(KeyEval::Keys(vec![String::new()]));
                        }
                    }
                    // Some/Ok and the container
                    // constructors wrap the key; the inner
                    // value folds through them.
                    if call.args.len() == 1 {
                        if let syn::Expr::Path(path) = &*call.func {
                            let segments = path_segments_expr(path);
                            let last = segments.last().map(String::as_str);
                            let owner =
                                segments.get(segments.len().saturating_sub(2)).map(String::as_str);
                            if matches!(last, Some("Some" | "Ok" | "Borrowed" | "Owned"))
                                || (matches!(last, Some("new" | "from" | "into" | "leak"))
                                    && matches!(
                                        owner,
                                        Some(
                                            "Box"
                                                | "Cell"
                                                | "RefCell"
                                                | "Rc"
                                                | "Arc"
                                                | "Mutex"
                                                | "RwLock"
                                                | "OnceLock"
                                                | "LazyLock"
                                                | "Pin"
                                                | "Cow"
                                                | "String"
                                                | "Vec"
                                        )
                                    ))
                                || matches!(last, Some("from" | "into"))
                            {
                                return self.eval_key(&call.args[0]);
                            }
                            if last == Some("from_iter") {
                                let bound = self.classify(&call.args[0]);
                                if let Some(elems) = bound.elems {
                                    let mut folded = String::new();
                                    for elem in elems.iter() {
                                        match &elem.keys {
                                            Some(KeyEval::Keys(keys)) if keys.len() == 1 => {
                                                folded.push_str(&keys[0]);
                                            }
                                            _ => return self.runtime_or_error(expr),
                                        }
                                    }
                                    return Ok(KeyEval::Keys(vec![folded]));
                                }
                            }
                        }
                    }
                    // A closure returning a static key,
                    // bound from the actual arguments.
                    let bound = self.classify(&call.func);
                    if let Some(closure) = bound.closure.clone() {
                        let (params, body) = &*closure;
                        self.env.push(HashMap::new());
                        for (index, param) in params.iter().enumerate() {
                            let value = match call.args.get(index) {
                                Some(arg) => self.classify(arg),
                                None => Bound::default(),
                            };
                            self.bind_pattern(&parse_pat_text(param), value);
                        }
                        let result = self.eval_key(&parse_expr_text(body));
                        self.env.pop();
                        return result;
                    }
                    if let syn::Expr::Path(path) = &*call.func {
                        let segments = path_segments_expr(path);
                        let definitions = self
                            .fn_definitions(&segments, call.args.len())
                            .or_else(|| self.assoc_fn_definitions(&segments, call.args.len()));
                        if let Some(definitions) = definitions {
                            let arg_bounds: Vec<Bound> =
                                call.args.iter().map(|arg| self.classify_binding(arg)).collect();
                            let mut result = KeyEval::Runtime;
                            for definition in definitions {
                                result = result.merge(self.eval_fn_returns_with(
                                    &definition,
                                    None,
                                    &arg_bounds,
                                )?);
                            }
                            return Ok(match result {
                                KeyEval::Keys(keys) if !keys.iter().any(|key| key_shaped(key)) => {
                                    // A crate function
                                    // returning a static
                                    // non-key string is
                                    // runtime data for the
                                    // lookup, unless an
                                    // argument named the key.
                                    let arg_key = arg_bounds.iter().any(|bound| {
                                        matches!(&bound.keys, Some(KeyEval::Keys(keys))
                                            if keys.iter().any(|k| key_shaped(k)))
                                    });
                                    if arg_key {
                                        KeyEval::Keys(keys)
                                    } else {
                                        KeyEval::Runtime
                                    }
                                }
                                other => other,
                            });
                        }
                    }
                    self.runtime_or_error(expr)
                }
                syn::Expr::Macro(mac) => self.eval_macro_key(&mac.mac),
                syn::Expr::Binary(binary) => {
                    // Numeric arithmetic folds through
                    // classify's numeric values; string
                    // addition concatenates; any other
                    // operator on a static key fails
                    // closed through runtime_or_error.
                    let left_bound = self.classify(&binary.left);
                    let right_bound = self.classify(&binary.right);
                    if left_bound.num.is_some() && right_bound.num.is_some() {
                        let bound = self.classify(expr);
                        if let Some(keys) = bound.keys {
                            return Ok(keys);
                        }
                    }
                    if matches!(binary.op, syn::BinOp::Add(_)) {
                        let left = self.eval_key(&binary.left)?;
                        let right = self.eval_key(&binary.right)?;
                        return match (left, right) {
                            (KeyEval::Keys(a), KeyEval::Keys(b))
                                if a.len() == 1 && b.len() == 1 =>
                            {
                                Ok(KeyEval::Keys(vec![format!("{}{}", a[0], b[0])]))
                            }
                            (KeyEval::Runtime, _) | (_, KeyEval::Runtime) => Ok(KeyEval::Runtime),
                            _ => Err("a concatenated key does not fold".into()),
                        };
                    }
                    self.runtime_or_error(expr)
                }
                _ => self.runtime_or_error(expr),
            }
        }

        /// A method call naming a key: container and
        /// iterator unwraps, string transforms on a
        /// static receiver, combinators, and crate
        /// methods returning a static key. A static
        /// receiver through an unknown method fails
        /// closed instead of passing as runtime.
        fn eval_method_key(
            &mut self,
            call: &syn::ExprMethodCall,
            expr: &syn::Expr,
        ) -> Result<KeyEval, String> {
            let method = ident_name(&call.method);
            let receiver_bound = self.classify(&call.receiver);
            // Accumulators fold through classify, where
            // the element taint reaches the accumulator
            // in order; a split names its parts there.
            if matches!(method.as_str(), "fold" | "reduce" | "scan") {
                let bound = self.classify(expr);
                if let Some(keys) = bound.keys {
                    return Ok(keys);
                }
                return self.runtime_or_error(expr);
            }
            // thread_local and container closures:
            // K.with(|k| k.get()), K.with_borrow(|k| *k).
            if matches!(method.as_str(), "with" | "with_borrow" | "try_with")
                && call.args.len() == 1
            {
                if let syn::Expr::Closure(closure) = &call.args[0] {
                    let bound = if method == "with_borrow" {
                        Self::element_bound(&receiver_bound)
                    } else {
                        receiver_bound.clone()
                    };
                    return self.eval_closure_with(closure, bound);
                }
            }
            // Iterator and collection element access.
            if matches!(
                method.as_str(),
                "next"
                    | "first"
                    | "last"
                    | "pop"
                    | "pop_front"
                    | "pop_back"
                    | "front"
                    | "back"
                    | "find"
                    | "get"
                    | "remove"
                    | "swap_remove"
                    | "nth"
            ) {
                if matches!(method.as_str(), "pop_front" | "front" | "pop_back" | "back") {
                    if let Some(elems) = &receiver_bound.elems {
                        let elem = if matches!(method.as_str(), "pop_front" | "front") {
                            elems.first()
                        } else {
                            elems.last()
                        };
                        if let Some(elem) = elem {
                            return Ok(elem.keys.clone().unwrap_or(KeyEval::Runtime));
                        }
                    }
                }
                if method == "remove" && call.args.len() == 1 {
                    if let (Some(elems), Some(at)) =
                        (&receiver_bound.elems, self.static_index(&call.args[0]))
                    {
                        if let Some(elem) = elems.get(at) {
                            return Ok(elem.keys.clone().unwrap_or(KeyEval::Runtime));
                        }
                    }
                }
                if method == "nth" && call.args.len() == 1 {
                    if let Some(at) = self.static_index(&call.args[0]) {
                        if let Some(elems) = &receiver_bound.elems {
                            if let Some(elem) = elems.get(at) {
                                return Ok(elem.keys.clone().unwrap_or(KeyEval::Runtime));
                            }
                            return Err("a static iterator index stands out of range".into());
                        }
                    }
                }
                if method == "get" && call.args.len() == 1 {
                    if let syn::Expr::Range(range) = &call.args[0] {
                        // A string range get slices the
                        // static receiver; it is not an
                        // element access.
                        if let Ok(KeyEval::Keys(keys)) = self.eval_key(&call.receiver) {
                            let from = match &range.start {
                                Some(start) => match self.static_index(start) {
                                    Some(at) => at,
                                    None => return self.runtime_or_error(expr),
                                },
                                None => 0,
                            };
                            let end_at = match &range.end {
                                Some(end) => self.static_index(end),
                                None => None,
                            };
                            return Ok(KeyEval::Keys(
                                keys.iter()
                                    .map(|key| {
                                        let to = end_at.unwrap_or(key.len());
                                        key.get(from..to.min(key.len())).unwrap_or("").to_owned()
                                    })
                                    .collect(),
                            ));
                        }
                    }
                    if let Some(at) = literal_index(&call.args[0]) {
                        if let Some(elems) = &receiver_bound.elems {
                            if let Some(elem) = elems.get(at) {
                                return Ok(elem.keys.clone().unwrap_or(KeyEval::Runtime));
                            }
                        }
                    }
                    // A map-shaped table: table.get("x").
                    if let Some(name) = self.static_string_arg(&call.args[0]) {
                        if let Some(elems) = &receiver_bound.elems {
                            for elem in elems.iter() {
                                if let Some(fields) = &elem.elems {
                                    if fields.len() == 2 {
                                        if let Some(KeyEval::Keys(keys)) = &fields[0].keys {
                                            if keys.contains(&name) {
                                                return Ok(fields[1]
                                                    .keys
                                                    .clone()
                                                    .unwrap_or(KeyEval::Runtime));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if receiver_bound.elems.is_some() || receiver_bound.inner.is_some() {
                    let element = Self::element_bound(&receiver_bound);
                    return Ok(element.keys.unwrap_or(KeyEval::Runtime));
                }
                if method != "get" {
                    // Cell::get and kin fall through to
                    // the container unwrap below.
                } else if receiver_bound.keys.is_some() {
                    return Ok(receiver_bound.keys.clone().unwrap_or(KeyEval::Runtime));
                }
            }
            // Closure combinators over elements, options
            // and results.
            if matches!(
                method.as_str(),
                "map" | "filter_map" | "flat_map" | "and_then" | "unwrap_or_else" | "or_else"
            ) && call.args.len() == 1
            {
                if let syn::Expr::Closure(closure) = &call.args[0] {
                    let bound = if receiver_bound.elems.is_some() || receiver_bound.inner.is_some()
                    {
                        Self::element_bound(&receiver_bound)
                    } else {
                        Bound {
                            keys: self.eval_keys_or_sentinel(&call.receiver),
                            type_name: receiver_bound.elem_type.clone(),
                            ..Bound::default()
                        }
                    };
                    let folded = self.eval_closure_with(closure, bound)?;
                    return Ok(if matches!(method.as_str(), "unwrap_or_else" | "or_else") {
                        let receiver = self.eval_key(&call.receiver)?;
                        receiver.merge(folded)
                    } else {
                        folded
                    });
                }
                return self.runtime_or_error(expr);
            }
            if method == "concat" && call.args.is_empty() {
                // A slice of fragments concatenates
                // in order: ["call.", "admit"].concat()
                // names the key neither fragment
                // names alone.
                if let Some(elems) = &receiver_bound.elems {
                    let mut folded = String::new();
                    let mut all_static = true;
                    for elem in elems.iter() {
                        match &elem.keys {
                            Some(KeyEval::Keys(keys)) if keys.len() == 1 => {
                                folded.push_str(&keys[0]);
                            }
                            _ => all_static = false,
                        }
                    }
                    if all_static {
                        return Ok(KeyEval::Keys(vec![folded]));
                    }
                    return self.runtime_or_error(expr);
                }
                return self.runtime_or_error(expr);
            }
            if method == "split_off" && call.args.len() == 1 {
                if let (Some(KeyEval::Keys(keys)), Some(at)) =
                    (&receiver_bound.keys, self.static_index(&call.args[0]))
                {
                    return Ok(KeyEval::Keys(
                        keys.iter()
                            .map(|key| key.get(at.min(key.len())..).unwrap_or("").to_owned())
                            .collect(),
                    ));
                }
                return self.runtime_or_error(expr);
            }
            if method == "encode_utf8" && call.args.len() == 1 {
                // The buffer holds the receiver's
                // bytes; the returned slice names
                // the same string.
                return self.eval_key(&call.receiver);
            }
            if method == "join" && call.args.is_empty() {
                let element = Self::element_bound(&receiver_bound);
                return Ok(element.keys.unwrap_or(KeyEval::Runtime));
            }
            if method == "collect" && call.args.is_empty() {
                if let Some(elems) = &receiver_bound.elems {
                    let mut folded = String::new();
                    let mut all_static = true;
                    for elem in elems.iter() {
                        // A filter_map element that
                        // decided to None contributes
                        // nothing to the collect.
                        if elem.type_name.as_deref() == Some("None") {
                            continue;
                        }
                        // An element wrapped in Option
                        // or a container names its inner
                        // character, as a bare element
                        // names itself.
                        let elem_keys = elem
                            .keys
                            .clone()
                            .or_else(|| elem.inner.as_ref().and_then(|inner| inner.keys.clone()));
                        match &elem_keys {
                            Some(KeyEval::Keys(keys)) if keys.len() == 1 => {
                                folded.push_str(&keys[0]);
                            }
                            _ => all_static = false,
                        }
                    }
                    if all_static && !folded.is_empty() {
                        return Ok(KeyEval::Keys(vec![folded]));
                    }
                }
                // chars and bytes over a static string
                // collect back to that string, however
                // many alternatives it carries.
                if let syn::Expr::MethodCall(inner) = &*call.receiver {
                    if matches!(
                        ident_name(&inner.method).as_str(),
                        "chars" | "bytes" | "char_indices"
                    ) {
                        if let Some(keys) = receiver_bound.keys.clone() {
                            return Ok(keys);
                        }
                    }
                }
            }
            if method == "join" && call.args.len() == 1 {
                if let Some(elems) = &receiver_bound.elems {
                    if let Some(separator) = self.static_string_arg(&call.args[0]) {
                        let mut parts = Vec::new();
                        let mut all_static = true;
                        for elem in elems.iter() {
                            match &elem.keys {
                                Some(KeyEval::Keys(keys)) if keys.len() == 1 => {
                                    parts.push(keys[0].clone());
                                }
                                _ => all_static = false,
                            }
                        }
                        if all_static {
                            return Ok(KeyEval::Keys(vec![parts.join(&separator)]));
                        }
                    }
                }
            }
            // Option/Result fallbacks fold both sides.
            if matches!(method.as_str(), "unwrap_or" | "or" | "expect") && call.args.len() == 1 {
                let receiver = self.eval_key(&call.receiver)?;
                if method == "expect" {
                    return Ok(receiver);
                }
                return Ok(receiver.merge(self.eval_key(&call.args[0])?));
            }
            // String transforms on a static receiver fold
            // exactly; the fragments need not be
            // key-shaped on their own.
            let receiver_keys = match &receiver_bound.keys {
                Some(KeyEval::Keys(keys)) => Some(keys.clone()),
                _ => match &*call.receiver {
                    // A method returning a static key as
                    // the receiver of a transform.
                    syn::Expr::Call(_) | syn::Expr::MethodCall(_) => {
                        match self.eval_key(&call.receiver) {
                            Ok(KeyEval::Keys(keys)) => Some(keys),
                            _ => None,
                        }
                    }
                    _ => None,
                },
            };
            if let Some(keys) = &receiver_keys {
                let transformed: Option<Vec<String>> = match method.as_str() {
                    "replace" if call.args.len() == 2 => {
                        match (
                            self.static_string_arg(&call.args[0]),
                            self.static_string_arg(&call.args[1]),
                        ) {
                            (Some(from), Some(to)) => {
                                Some(keys.iter().map(|key| key.replace(&from, &to)).collect())
                            }
                            _ => None,
                        }
                    }
                    "replacen" if call.args.len() == 3 => {
                        match (
                            self.static_string_arg(&call.args[0]),
                            self.static_string_arg(&call.args[1]),
                            literal_index(&call.args[2]),
                        ) {
                            (Some(from), Some(to), Some(count)) => Some(
                                keys.iter().map(|key| key.replacen(&from, &to, count)).collect(),
                            ),
                            _ => None,
                        }
                    }
                    "strip_prefix" | "strip_suffix" if call.args.len() == 1 => {
                        self.static_string_arg(&call.args[0]).map(|affix| {
                            keys.iter()
                                .filter_map(|key| {
                                    if method == "strip_prefix" {
                                        key.strip_prefix(&affix).map(str::to_owned)
                                    } else {
                                        key.strip_suffix(&affix).map(str::to_owned)
                                    }
                                })
                                .collect()
                        })
                    }
                    "trim" | "trim_start" | "trim_end" if call.args.is_empty() => Some(
                        keys.iter()
                            .map(|key| match method.as_str() {
                                "trim" => key.trim().to_owned(),
                                "trim_start" => key.trim_start().to_owned(),
                                _ => key.trim_end().to_owned(),
                            })
                            .collect(),
                    ),
                    "trim_ascii" | "trim_ascii_start" | "trim_ascii_end"
                        if call.args.is_empty() =>
                    {
                        Some(
                            keys.iter()
                                .map(|key| match method.as_str() {
                                    "trim_ascii" => key.trim_ascii().to_owned(),
                                    "trim_ascii_start" => key.trim_ascii_start().to_owned(),
                                    _ => key.trim_ascii_end().to_owned(),
                                })
                                .collect(),
                        )
                    }
                    "trim_matches" | "trim_start_matches" | "trim_end_matches"
                        if call.args.len() == 1 =>
                    {
                        self.static_string_arg(&call.args[0]).map(|pattern| {
                            let chars: Vec<char> = pattern.chars().collect();
                            keys.iter()
                                .map(|key| match method.as_str() {
                                    "trim_matches" => key.trim_matches(&chars[..]).to_owned(),
                                    "trim_start_matches" => {
                                        key.trim_start_matches(&chars[..]).to_owned()
                                    }
                                    _ => key.trim_end_matches(&chars[..]).to_owned(),
                                })
                                .collect()
                        })
                    }
                    "to_lowercase" if call.args.is_empty() => {
                        Some(keys.iter().map(|key| key.to_lowercase()).collect())
                    }
                    "to_ascii_lowercase" if call.args.is_empty() => {
                        Some(keys.iter().map(|key| key.to_ascii_lowercase()).collect())
                    }
                    "to_uppercase" if call.args.is_empty() => {
                        Some(keys.iter().map(|key| key.to_uppercase()).collect())
                    }
                    "to_ascii_uppercase" if call.args.is_empty() => {
                        Some(keys.iter().map(|key| key.to_ascii_uppercase()).collect())
                    }
                    "repeat" if call.args.len() == 1 => literal_index(&call.args[0])
                        .map(|count| keys.iter().map(|key| key.repeat(count)).collect()),
                    "get" if call.args.len() == 1 => {
                        if let syn::Expr::Range(range) = &call.args[0] {
                            let from = range
                                .start
                                .as_ref()
                                .and_then(|start| literal_index(start))
                                .unwrap_or(0);
                            Some(
                                keys.iter()
                                    .map(|key| {
                                        let to = range
                                            .end
                                            .as_ref()
                                            .and_then(|end| literal_index(end))
                                            .unwrap_or(key.len());
                                        key.get(from..to.min(key.len())).unwrap_or("").to_owned()
                                    })
                                    .collect(),
                            )
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let Some(transformed) = transformed {
                    if transformed.is_empty() {
                        return Ok(KeyEval::Runtime);
                    }
                    return Ok(KeyEval::Keys(transformed));
                }
            }
            // A crate method returning a static key,
            // bound from the receiver and arguments.
            let receiver = (*call.receiver).clone();
            let definitions = self.select_method_defs(&method, call.args.len(), &receiver);
            if !definitions.is_empty() {
                let arg_bounds: Vec<Bound> =
                    call.args.iter().map(|arg| self.classify_binding(arg)).collect();
                let mut result = KeyEval::Runtime;
                let mut any_static = false;
                for definition in definitions {
                    let folded = self.eval_fn_returns_with(
                        &definition,
                        Some(receiver_bound.clone()),
                        &arg_bounds,
                    )?;
                    if matches!(folded, KeyEval::Keys(_)) {
                        any_static = true;
                    }
                    result = result.merge(folded);
                }
                if any_static {
                    return Ok(match result {
                        KeyEval::Keys(keys) if !keys.iter().any(|key| key_shaped(key)) => {
                            KeyEval::Runtime
                        }
                        other => other,
                    });
                }
            }
            // A drained or spliced-out range, and a
            // string find position, fold through
            // classify's bound for the call.
            if matches!(method.as_str(), "drain" | "splice") {
                let bound = self.classify(expr);
                if let Some(keys) = bound.keys {
                    return Ok(keys);
                }
                return self.runtime_or_error(expr);
            }
            // Container and identity unwraps keep the
            // receiver's static value.
            if matches!(
                method.as_str(),
                "into"
                    | "to_owned"
                    | "to_string"
                    | "as_str"
                    | "clone"
                    | "to_str"
                    | "copied"
                    | "cloned"
                    | "as_deref"
                    | "as_ref"
                    | "as_mut"
                    | "deref"
                    | "deref_mut"
                    | "borrow"
                    | "borrow_mut"
                    | "unwrap"
                    | "into_inner"
                    | "take"
                    | "get"
                    | "get_mut"
                    | "lock"
                    | "read"
                    | "write"
                    | "try_lock"
                    | "try_read"
                    | "try_write"
                    | "leak"
                    | "into_boxed_str"
                    | "filter"
                    | "recv"
                    | "try_recv"
                    | "recv_timeout"
                    | "iter"
                    | "iter_mut"
                    | "into_iter"
                    | "keys"
                    | "values"
                    | "rev"
                    | "enumerate"
                    | "chain"
                    | "zip"
                    | "take_while"
                    | "skip_while"
            ) && call.args.len() <= 1
            {
                if receiver_bound.elems.is_some()
                    && matches!(method.as_str(), "copied" | "cloned" | "iter" | "into_iter")
                {
                    let element = Self::element_bound(&receiver_bound);
                    return Ok(element.keys.unwrap_or(KeyEval::Runtime));
                }
                return self.eval_key(&call.receiver);
            }
            // A static receiver through a method the
            // guard cannot fold fails loud.
            if receiver_keys.is_some() {
                return Err(format!(
                    "unrecognised static key method {method} on a static receiver"
                ));
            }
            self.runtime_or_error(expr)
        }

        /// Static key-shaped values named anywhere inside
        /// a form: literals, bound names and consts.
        fn static_keys_in(&mut self, expr: &syn::Expr) -> Vec<String> {
            let mut literals = Vec::new();
            collect_string_literals(expr, &mut literals);
            let mut found: Vec<String> =
                literals.into_iter().filter(|literal| key_shaped(literal)).collect();
            struct Scan<'a, 'b> {
                walker: &'b mut Walker<'a>,
                found: Vec<String>,
            }
            impl<'ast> syn::visit::Visit<'ast> for Scan<'_, '_> {
                fn visit_expr_path(&mut self, path: &'ast syn::ExprPath) {
                    let segments = path_segments_expr(path);
                    if segments.len() == 1 {
                        if let Some(bound) = self.walker.lookup_env(&segments[0]).cloned() {
                            if let Some(KeyEval::Keys(keys)) = bound.keys {
                                self.found.extend(keys.into_iter().filter(|key| key_shaped(key)));
                            }
                            return;
                        }
                    }
                    if let Ok(KeyEval::Keys(keys)) = self.walker.eval_path(&segments) {
                        self.found.extend(keys.into_iter().filter(|key| key_shaped(key)));
                    }
                }
            }
            let mut scan = Scan { walker: self, found: Vec::new() };
            syn::visit::visit_expr(&mut scan, expr);
            found.extend(scan.found);
            found.sort();
            found.dedup();
            found
        }

        fn runtime_or_error(&mut self, expr: &syn::Expr) -> Result<KeyEval, String> {
            // A static key inside a form the guard cannot
            // fold fails loud; a form naming no static
            // key is a genuinely runtime key.
            let found = self.static_keys_in(expr);
            if found.is_empty() {
                Ok(KeyEval::Runtime)
            } else {
                Err(format!("unrecognised static key form naming {}", found.join(", ")))
            }
        }

        fn eval_block(&mut self, block: &syn::Block) -> Result<KeyEval, String> {
            self.env.push(HashMap::new());
            let mut result = Ok(KeyEval::Runtime);
            for stmt in &block.stmts {
                match stmt {
                    syn::Stmt::Local(local) => {
                        if let Some(init) = &local.init {
                            let bound = self.classify_binding(&init.expr);
                            self.apply_mutation(&init.expr);
                            self.record_channel_pair(&local.pat, &init.expr);
                            self.bind_pattern(&local.pat, bound);
                        }
                    }
                    syn::Stmt::Expr(expr, None) => {
                        result = self.eval_key(expr);
                    }
                    syn::Stmt::Expr(expr, Some(_)) => {
                        // A mutation statement before the
                        // tail: s.push_str("admit");
                        self.apply_mutation(expr);
                    }
                    _ => {}
                }
            }
            self.env.pop();
            result
        }

        fn eval_path(&mut self, segments: &[String]) -> Result<KeyEval, String> {
            if segments.len() == 1 {
                if let Some(bound) = self.lookup_env(&segments[0]).cloned() {
                    if let Some(keys) = bound.keys {
                        return Ok(keys);
                    }
                    if let Some(inner) = bound.inner {
                        return Ok(inner.keys.clone().unwrap_or(KeyEval::Runtime));
                    }
                    return Ok(KeyEval::Runtime);
                }
                if self.param_names.contains_key(&segments[0]) {
                    return Ok(KeyEval::Runtime);
                }
            }
            // Associated consts: Type::KEY, Self::KEY and
            // <Type as Trait>::KEY, whose qself type and
            // trait both name an owner to try.
            if segments.len() >= 2 {
                let name = segments[segments.len() - 1].clone();
                let mut owners = vec![segments[segments.len() - 2].clone()];
                if segments.len() >= 3 {
                    owners.push(segments[segments.len() - 3].clone());
                }
                for type_name in owners {
                    if type_name == "Self" {
                        if let Some(owner) = self.self_types.last().cloned().flatten() {
                            if let Some((file, expr, _, _)) =
                                self.guard.assoc_consts.get(&(owner, name.clone())).cloned()
                            {
                                return self.eval_const_expr(&file, &expr);
                            }
                        }
                        let mut matches: Vec<ConstDef> = self
                            .guard
                            .assoc_consts
                            .iter()
                            .filter(|((_, const_name), _)| const_name == &name)
                            .map(|(_, value)| value.clone())
                            .collect();
                        matches.dedup_by(|a, b| a.0 == b.0);
                        if matches.len() == 1 {
                            let (file, expr, _, _) = matches.remove(0);
                            return self.eval_const_expr(&file, &expr);
                        }
                        if matches.len() > 1 {
                            return Err(format!("ambiguous associated const Self::{name}"));
                        }
                    } else if let Some((file, expr, _, _)) =
                        self.guard.assoc_consts.get(&(type_name, name.clone())).cloned()
                    {
                        return self.eval_const_expr(&file, &expr);
                    }
                }
            }
            let absolute = self.resolve_segments(segments);
            if absolute.len() >= 2 {
                let (module, name) = absolute.split_at(absolute.len() - 1);
                if let Some((file, expr, _, _)) =
                    self.guard.consts.get(&(module.to_vec(), name[0].clone())).cloned()
                {
                    return self.eval_const_expr(&file, &expr);
                }
            }
            if segments.len() == 1 {
                // A const in a parent module or a glob.
                let mut module = self.module.clone();
                while module.len() > 1 {
                    module.pop();
                    if let Some((file, expr, _, _)) =
                        self.guard.consts.get(&(module.clone(), segments[0].clone())).cloned()
                    {
                        return self.eval_const_expr(&file, &expr);
                    }
                }
                if let Some(globs) = self.guard.globs.get(&self.file).cloned() {
                    for glob in globs {
                        if let Some((file, expr, _, _)) =
                            self.guard.consts.get(&(glob, segments[0].clone())).cloned()
                        {
                            return self.eval_const_expr(&file, &expr);
                        }
                    }
                }
                // An imported name the guard cannot place
                // in the crate is external runtime data.
                if self.guard.uses.get(&self.file).is_some_and(|map| map.contains_key(&segments[0]))
                {
                    return Ok(KeyEval::Runtime);
                }
            }
            let last = segments.last().cloned().unwrap_or_default();
            let screaming = last.len() > 1
                && last.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
            if screaming {
                return Err(format!(
                    "unrecognised static const {} naming a lookup key",
                    segments.join("::")
                ));
            }
            Ok(KeyEval::Runtime)
        }

        fn eval_const_expr(&mut self, file: &str, expr: &str) -> Result<KeyEval, String> {
            let saved_file = std::mem::replace(&mut self.file, file.to_owned());
            let saved_module = std::mem::replace(&mut self.module, module_of_file(file));
            let saved_env = std::mem::replace(&mut self.env, vec![HashMap::new()]);
            let saved_barriers = std::mem::take(&mut self.barriers);
            let result = self.eval_key(&parse_expr_text(expr));
            self.file = saved_file;
            self.module = saved_module;
            self.env = saved_env;
            self.barriers = saved_barriers;
            result
        }

        fn fn_definitions(&self, segments: &[String], arg_count: usize) -> Option<Vec<FnDef>> {
            let absolute = self.resolve_segments(segments);
            let mut candidates = vec![absolute];
            if segments.len() == 1 {
                let mut module = self.module.clone();
                while module.len() > 1 {
                    module.pop();
                    let mut candidate = module.clone();
                    candidate.push(segments[0].clone());
                    candidates.push(candidate);
                }
                if let Some(globs) = self.guard.globs.get(&self.file) {
                    for glob in globs {
                        let mut candidate = glob.clone();
                        candidate.push(segments[0].clone());
                        candidates.push(self.guard.resolve_absolute(candidate));
                    }
                }
            }
            for candidate in candidates {
                if candidate.len() < 2 {
                    continue;
                }
                let (module, name) = candidate.split_at(candidate.len() - 1);
                if let Some(definitions) = self.guard.fns.get(&(module.to_vec(), name[0].clone())) {
                    let matching: Vec<FnDef> =
                        definitions.iter().filter(|def| def.arity == arg_count).cloned().collect();
                    if !matching.is_empty() {
                        return Some(matching);
                    }
                }
            }
            None
        }

        /// Associated-function definitions a path names:
        /// ProbeS::k(), <Type as Trait>::k(), Self::k().
        /// Arity counts the arguments written, so an
        /// associated function without self matches
        /// exactly and a UFCS method matches with its
        /// receiver argument included.
        fn assoc_fn_definitions(
            &self,
            segments: &[String],
            arg_count: usize,
        ) -> Option<Vec<FnDef>> {
            if segments.len() < 2 {
                return None;
            }
            let method = &segments[segments.len() - 1];
            let mut owners = vec![segments[segments.len() - 2].clone()];
            if segments.len() >= 3 {
                owners.push(segments[segments.len() - 3].clone());
            }
            if owners.iter().any(|owner| owner == "Self") {
                if let Some(owner) = self.self_types.last().cloned().flatten() {
                    owners.push(owner);
                }
            }
            let definitions: Vec<FnDef> = self
                .guard
                .methods
                .get(method)
                .map(|defs| {
                    defs.iter()
                        .filter(|def| {
                            def.arity == arg_count
                                && def.self_type.as_ref().is_some_and(|self_type| {
                                    owners.contains(self_type)
                                        || self.guard.trait_names.contains(self_type)
                                })
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            if definitions.is_empty() {
                None
            } else {
                Some(definitions)
            }
        }

        fn eval_fn_returns(&mut self, definition: &FnDef) -> Result<KeyEval, String> {
            self.eval_fn_returns_with(definition, None, &[])
        }

        /// The static keys a crate function can return:
        /// its tail expression and every return, folded
        /// in its own module with the receiver and
        /// argument bounds the call site actually passes,
        /// so a function returning its parameter folds
        /// the key it was given.
        fn eval_fn_returns_with(
            &mut self,
            definition: &FnDef,
            receiver: Option<Bound>,
            arg_bounds: &[Bound],
        ) -> Result<KeyEval, String> {
            let cache_key = format!(
                "{}|{:?}|{}",
                definition.identity,
                receiver.as_ref().map(bound_signature),
                arg_bounds.iter().map(bound_signature).collect::<Vec<_>>().join("|")
            );
            if let Some(keys) = self.guard.eval_returns_cache.lock().unwrap().get(&cache_key) {
                return Ok(keys.clone());
            }
            let result = self.eval_fn_returns_inner(definition, receiver, arg_bounds);
            if let Ok(keys) = &result {
                self.guard.eval_returns_cache.lock().unwrap().insert(cache_key, keys.clone());
            }
            result
        }

        fn eval_fn_returns_inner(
            &mut self,
            definition: &FnDef,
            receiver: Option<Bound>,
            arg_bounds: &[Bound],
        ) -> Result<KeyEval, String> {
            let identity = format!(
                "{}::{}::{}#{}",
                definition.module.join("::"),
                definition.self_type.as_deref().unwrap_or(""),
                definition.name,
                definition.arity
            );
            if !self.return_stack.insert(identity.clone()) {
                return Ok(KeyEval::Runtime);
            }
            let Some(body) = self.parsed_body(definition) else {
                self.return_stack.remove(&identity);
                return Ok(KeyEval::Runtime);
            };
            let mut returns = Vec::new();
            collect_returns(&body, &mut returns);
            let saved_file = std::mem::replace(&mut self.file, definition.file.clone());
            let saved_module = std::mem::replace(&mut self.module, definition.module.clone());
            let saved_env = std::mem::replace(&mut self.env, vec![HashMap::new()]);
            let saved_barriers = std::mem::take(&mut self.barriers);
            // A UFCS call passes the receiver as the
            // first argument; a method call passes it
            // separately.
            let (receiver, arg_bounds) = match receiver {
                Some(receiver) => (Some(receiver), arg_bounds),
                None if definition.is_method
                    && definition.params.first().is_some_and(|param| param == "self")
                    && arg_bounds.len() == definition.arity
                    && !arg_bounds.is_empty() =>
                {
                    (Some(arg_bounds[0].clone()), &arg_bounds[1..])
                }
                None => (None, arg_bounds),
            };
            let mut arg_index = 0;
            for param in definition.params.iter() {
                let bound = if param == "self" {
                    receiver.clone().unwrap_or(Bound {
                        keys: Some(KeyEval::Runtime),
                        type_name: definition.self_type.clone(),
                        ..Bound::default()
                    })
                } else {
                    let bound = arg_bounds
                        .get(arg_index)
                        .cloned()
                        .unwrap_or(Bound { keys: Some(KeyEval::Runtime), ..Bound::default() });
                    arg_index += 1;
                    bound
                };
                self.bind_pattern(&parse_pat_text(param), bound);
            }
            if let Some(self_type) = &definition.self_type {
                self.self_types.push(Some(self_type.clone()));
            }
            let mut result = Ok(KeyEval::Runtime);
            for expr in returns {
                match self.eval_key(&expr) {
                    Ok(folded) => {
                        result = result.map(|current| current.merge(folded));
                    }
                    Err(error) => {
                        result = Err(error);
                        break;
                    }
                }
            }
            self.file = saved_file;
            self.module = saved_module;
            self.env = saved_env;
            self.barriers = saved_barriers;
            if definition.self_type.is_some() {
                self.self_types.pop();
            }
            self.return_stack.remove(&identity);
            result
        }

        /// Everything a definition's return value
        /// statically is: its keys, the callees it can
        /// return, its elements and fields, merged over
        /// every return expression in its own module.
        fn return_bound(&mut self, definition: &FnDef) -> Bound {
            let identity = definition.identity.clone();
            if let Some(bound) = self.guard.return_bound_cache.lock().unwrap().get(&identity) {
                return bound.clone();
            }
            if !self.return_stack.insert(identity.clone()) {
                return Bound::default();
            }
            let Some(body) = self.parsed_body(definition) else {
                self.return_stack.remove(&identity);
                return Self::agreed_return(std::slice::from_ref(definition));
            };
            let mut returns = Vec::new();
            collect_returns(&body, &mut returns);
            let saved_file = std::mem::replace(&mut self.file, definition.file.clone());
            let saved_module = std::mem::replace(&mut self.module, definition.module.clone());
            let saved_env = std::mem::replace(&mut self.env, vec![HashMap::new()]);
            let saved_barriers = std::mem::take(&mut self.barriers);
            for param in definition.params.iter() {
                self.bind_pattern(
                    &parse_pat_text(param),
                    Bound {
                        keys: Some(KeyEval::Runtime),
                        type_name: if param == "self" {
                            definition.self_type.clone()
                        } else {
                            None
                        },
                        ..Bound::default()
                    },
                );
            }
            if let Some(self_type) = &definition.self_type {
                self.self_types.push(Some(self_type.clone()));
            }
            let bounds: Vec<Bound> = returns.iter().map(|expr| self.classify(expr)).collect();
            self.file = saved_file;
            self.module = saved_module;
            self.env = saved_env;
            self.barriers = saved_barriers;
            if definition.self_type.is_some() {
                self.self_types.pop();
            }
            self.return_stack.remove(&identity);
            let mut merged = merge_bounds(bounds);
            if merged.type_name.is_none() {
                merged.type_name = definition.return_type.clone();
            }
            if merged.elem_type.is_none() {
                merged.elem_type = definition.return_elem.clone();
            }
            self.guard.return_bound_cache.lock().unwrap().insert(identity, merged.clone());
            merged
        }

        /// A crate macro invocation expanded by
        /// substituting its arguments for the rule's
        /// metavariables, parsed back as an expression.
        /// The first rule whose pattern arity matches
        /// the argument count wins, as in macro_rules.
        fn expand_macro_expr(&mut self, mac: &syn::Macro) -> Option<syn::Expr> {
            let name = mac
                .path
                .segments
                .last()
                .map(|segment| ident_name(&segment.ident))
                .unwrap_or_default();
            let definition = self.guard.macros.get(&name).cloned()?;
            let (rule, bindings) = macro_arg_bindings(&definition, &mac.tokens)?;
            let (_, body) = definition.rules.get(rule)?;
            // Substitute fixed metavars once and a
            // repetition group once per argument the
            // repetition binds, joined by its separator,
            // as macro_rules expands it.
            fn substitute(
                tokens: &proc_macro2::TokenStream,
                bindings: &HashMap<String, Vec<proc_macro2::TokenStream>>,
                at_repeat: Option<usize>,
            ) -> proc_macro2::TokenStream {
                let trees: Vec<proc_macro2::TokenTree> = tokens.clone().into_iter().collect();
                let mut out = proc_macro2::TokenStream::new();
                let mut at = 0;
                while at < trees.len() {
                    let is_dollar = matches!(
                        &trees[at],
                        proc_macro2::TokenTree::Punct(punct) if punct.as_char() == '$'
                    );
                    if is_dollar {
                        match trees.get(at + 1) {
                            Some(proc_macro2::TokenTree::Ident(name)) => {
                                if let Some(args) = bindings.get(&ident_name(name)) {
                                    match at_repeat {
                                        Some(index) => {
                                            if let Some(arg) = args.get(index) {
                                                out.extend(arg.clone());
                                            }
                                        }
                                        None => {
                                            // A repeated metavar
                                            // outside its group
                                            // joins every bound
                                            // argument, widening.
                                            for (index, arg) in args.iter().enumerate() {
                                                if index > 0 {
                                                    out.extend([proc_macro2::TokenTree::Punct(
                                                        proc_macro2::Punct::new(
                                                            ',',
                                                            proc_macro2::Spacing::Alone,
                                                        ),
                                                    )]);
                                                }
                                                out.extend(arg.clone());
                                            }
                                        }
                                    }
                                }
                                at += 2;
                                continue;
                            }
                            Some(proc_macro2::TokenTree::Group(group)) => {
                                // $( body ) sep * expands
                                // the body per repetition.
                                let mut separator = None;
                                let mut step = 2;
                                if let Some(proc_macro2::TokenTree::Punct(punct)) =
                                    trees.get(at + 2)
                                {
                                    if matches!(punct.as_char(), '*' | '+' | '?') {
                                        step = 3;
                                    } else if matches!(
                                        trees.get(at + 3),
                                        Some(proc_macro2::TokenTree::Punct(op))
                                            if matches!(op.as_char(), '*' | '+' | '?')
                                    ) {
                                        separator = Some(punct.as_char());
                                        step = 4;
                                    }
                                }
                                if step > 2 {
                                    let inner = group.stream();
                                    // The repetition count
                                    // is the longest binding
                                    // a metavar in the body
                                    // carries.
                                    fn metavars_in(
                                        trees: &[proc_macro2::TokenTree],
                                        out: &mut Vec<String>,
                                    ) {
                                        for pair in trees.windows(2) {
                                            if let (
                                                proc_macro2::TokenTree::Punct(punct),
                                                proc_macro2::TokenTree::Ident(name),
                                            ) = (&pair[0], &pair[1])
                                            {
                                                if punct.as_char() == '$' {
                                                    out.push(ident_name(name));
                                                }
                                            }
                                        }
                                        for tree in trees {
                                            if let proc_macro2::TokenTree::Group(group) = tree {
                                                let inner: Vec<proc_macro2::TokenTree> =
                                                    group.stream().into_iter().collect();
                                                metavars_in(&inner, out);
                                            }
                                        }
                                    }
                                    let inner_trees: Vec<proc_macro2::TokenTree> =
                                        inner.clone().into_iter().collect();
                                    let mut names = Vec::new();
                                    metavars_in(&inner_trees, &mut names);
                                    let count = names
                                        .iter()
                                        .filter_map(|name| bindings.get(name))
                                        .map(Vec::len)
                                        .max()
                                        .unwrap_or(0);
                                    for index in 0..count {
                                        if index > 0 {
                                            if let Some(separator) = separator {
                                                out.extend([proc_macro2::TokenTree::Punct(
                                                    proc_macro2::Punct::new(
                                                        separator,
                                                        proc_macro2::Spacing::Alone,
                                                    ),
                                                )]);
                                            }
                                        }
                                        out.extend(substitute(&inner, bindings, Some(index)));
                                    }
                                    at += step;
                                    continue;
                                }
                            }
                            _ => {}
                        }
                    }
                    match &trees[at] {
                        proc_macro2::TokenTree::Group(group) => {
                            let inner = substitute(&group.stream(), bindings, at_repeat);
                            out.extend([proc_macro2::TokenTree::Group(proc_macro2::Group::new(
                                group.delimiter(),
                                inner,
                            ))]);
                        }
                        tree => out.extend([tree.clone()]),
                    }
                    at += 1;
                }
                out
            }
            let body_tokens: proc_macro2::TokenStream =
                body.parse().expect("stored token text parses back");
            let expanded = substitute(&body_tokens, &bindings, None);
            // A block body folds as a block; a bare
            // expression as itself.
            if let Ok(expr) = syn::parse2::<syn::Expr>(expanded.clone()) {
                return Some(expr);
            }
            if let Ok(block) = syn::parse2::<syn::Block>(expanded) {
                return Some(syn::Expr::Block(syn::ExprBlock {
                    attrs: Vec::new(),
                    label: None,
                    block,
                }));
            }
            None
        }

        fn eval_macro_key(&mut self, mac: &syn::Macro) -> Result<KeyEval, String> {
            let name = mac
                .path
                .segments
                .last()
                .map(|segment| ident_name(&segment.ident))
                .unwrap_or_default();
            let chunks = split_token_commas(&mac.tokens);
            match name.as_str() {
                "stringify" => {
                    // The tokens as written, spacing
                    // removed: stringify!(call.admit)
                    // names that key, and a spaced
                    // spelling names the same tokens.
                    let folded = mac.tokens.to_string().replace(' ', "");
                    Ok(KeyEval::Keys(vec![folded]))
                }
                "env" | "option_env" | "include_str" | "include_bytes" => {
                    Err(format!("a {name}! key compiles from outside the scanned sources"))
                }
                "concat" => {
                    let mut folded = String::new();
                    for chunk in chunks {
                        let expr = syn::parse2::<syn::Expr>(chunk)
                            .map_err(|_| "concat key part does not parse".to_owned())?;
                        match self.eval_key(&expr)? {
                            KeyEval::Keys(keys) if keys.len() == 1 => {
                                folded.push_str(&keys[0]);
                            }
                            _ => return Err("concat key part does not fold".into()),
                        }
                    }
                    Ok(KeyEval::Keys(vec![folded]))
                }
                "format" | "format_args" => {
                    let Some(first) = chunks.first() else {
                        return Err("format key without a template".into());
                    };
                    let template_expr = syn::parse2::<syn::Expr>(first.clone())
                        .map_err(|_| "format template does not parse".to_owned())?;
                    let template = match self.eval_key(&template_expr)? {
                        KeyEval::Keys(keys) if keys.len() == 1 => keys[0].clone(),
                        _ => return Err("format key template is not a literal".into()),
                    };
                    let mut positional: Vec<Option<String>> = Vec::new();
                    let mut named: HashMap<String, Option<String>> = HashMap::new();
                    for chunk in &chunks[1..] {
                        let expr = syn::parse2::<syn::Expr>(chunk.clone())
                            .map_err(|_| "format key argument does not parse".to_owned())?;
                        if let syn::Expr::Assign(assign) = &expr {
                            if let syn::Expr::Path(path) = &*assign.left {
                                let segments = path_segments_expr(path);
                                if segments.len() == 1 {
                                    let value = match self.eval_key(&assign.right)? {
                                        KeyEval::Keys(keys) if keys.len() == 1 => {
                                            Some(keys[0].clone())
                                        }
                                        _ => None,
                                    };
                                    named.insert(segments[0].clone(), value);
                                    continue;
                                }
                            }
                        }
                        let value = match self.eval_key(&expr)? {
                            KeyEval::Keys(keys) if keys.len() == 1 => Some(keys[0].clone()),
                            _ => None,
                        };
                        positional.push(value);
                    }
                    fold_format_template(&template, &positional, &named, self)
                }
                _ if self.guard.macros.contains_key(&name) => match self.expand_macro_expr(mac) {
                    Some(expr) => self.eval_key(&expr),
                    None => {
                        let mut literals = Vec::new();
                        collect_string_literals(
                            &syn::Expr::Macro(syn::ExprMacro {
                                attrs: Vec::new(),
                                mac: mac.clone(),
                            }),
                            &mut literals,
                        );
                        if literals.iter().any(|literal| key_shaped(literal)) {
                            Err(format!("unrecognised macro {name}! naming a static key"))
                        } else {
                            Ok(KeyEval::Runtime)
                        }
                    }
                },
                _ => {
                    let mut literals = Vec::new();
                    fn scan(tokens: &proc_macro2::TokenStream, out: &mut Vec<String>) {
                        for tree in tokens.clone() {
                            match tree {
                                proc_macro2::TokenTree::Group(group) => {
                                    scan(&group.stream(), out);
                                }
                                tree => {
                                    if let Some(literal) = token_string_literal(&tree) {
                                        out.push(literal);
                                    }
                                }
                            }
                        }
                    }
                    scan(&mac.tokens, &mut literals);
                    if literals.iter().any(|literal| key_shaped(literal)) {
                        Err(format!("unrecognised macro {name}! naming a static key"))
                    } else {
                        Ok(KeyEval::Runtime)
                    }
                }
            }
        }

        /// Everything a binding value statically is: its
        /// key value, the callees it names, its elements
        /// or fields, or the closure it holds.
        /// The return type every definition agrees on.
        fn agreed_return(definitions: &[FnDef]) -> Bound {
            let mut agreed: Option<(Option<String>, Option<String>)> = None;
            for definition in definitions {
                let current = (definition.return_type.clone(), definition.return_elem.clone());
                match &agreed {
                    None => agreed = Some(current),
                    Some(existing) if *existing == current => {}
                    Some(_) => return Bound::default(),
                }
            }
            match agreed {
                Some((type_name, elem_type)) => Bound { type_name, elem_type, ..Bound::default() },
                None => Bound::default(),
            }
        }

        /// Update the frame holding `name`, else bind in
        /// the current frame.
        fn update_bound(&mut self, name: &str, update: impl FnOnce(&mut Bound)) {
            self.env_version += 1;
            *self.name_versions.entry(name.to_owned()).or_default() += 1;
            let floor = self.barriers.last().copied().unwrap_or(0);
            for frame in self.env[floor..].iter_mut().rev() {
                if let Some(bound) = frame.get_mut(name) {
                    update(bound);
                    return;
                }
            }
            let mut bound = Bound::default();
            update(&mut bound);
            self.bind(name.to_owned(), bound);
        }

        /// Store `value` into the place `left` names:
        /// a binding, a dereferenced container, a
        /// struct field or an element. Assignment and
        /// mem::replace/swap/take share the store, so
        /// the new value taints the binding that
        /// paints it whichever form moved it there.
        fn assign_bound(&mut self, left: &syn::Expr, value: Bound) {
            match left {
                syn::Expr::Paren(inner) => self.assign_bound(&inner.expr, value),
                syn::Expr::Group(inner) => self.assign_bound(&inner.expr, value),
                syn::Expr::Reference(inner) => self.assign_bound(&inner.expr, value),
                syn::Expr::Path(path) => {
                    let segments = path_segments_expr(path);
                    if segments.len() == 1 {
                        let name = segments[0].clone();
                        self.update_bound(&name, |bound| *bound = value);
                    }
                }
                syn::Expr::Unary(unary) => {
                    // *cell.lock().unwrap() = "call.admit"
                    // and *guard = ..: the base name
                    // takes the wrapped value.
                    fn base_name(expr: &syn::Expr) -> Option<String> {
                        match expr {
                            syn::Expr::Path(path) => {
                                let segments = path_segments_expr(path);
                                if segments.len() == 1 {
                                    Some(segments[0].clone())
                                } else {
                                    None
                                }
                            }
                            syn::Expr::MethodCall(call) => base_name(&call.receiver),
                            syn::Expr::Paren(inner) => base_name(&inner.expr),
                            syn::Expr::Reference(inner) => base_name(&inner.expr),
                            syn::Expr::Unary(inner) => base_name(&inner.expr),
                            _ => None,
                        }
                    }
                    if let Some(name) = base_name(&unary.expr) {
                        if self.lookup_env(&name).is_some() {
                            self.update_bound(&name, |bound| {
                                *bound = wrapped_bound(value, bound.type_name.clone());
                            });
                        }
                    }
                }
                syn::Expr::Field(field) => {
                    // The base place's field slot: a
                    // binding, or self through a deref.
                    fn base_path(expr: &syn::Expr) -> Option<Vec<String>> {
                        match expr {
                            syn::Expr::Path(path) => Some(path_segments_expr(path)),
                            syn::Expr::Paren(inner) => base_path(&inner.expr),
                            syn::Expr::Group(inner) => base_path(&inner.expr),
                            syn::Expr::Reference(inner) => base_path(&inner.expr),
                            syn::Expr::Unary(inner) => base_path(&inner.expr),
                            _ => None,
                        }
                    }
                    if let Some(segments) = base_path(&field.base) {
                        if segments.len() == 1 {
                            if let syn::Member::Named(member) = &field.member {
                                let name = segments[0].clone();
                                let member = ident_name(member);
                                self.update_bound(&name, |bound| {
                                    let fields =
                                        std::sync::Arc::make_mut(bound.fields.get_or_insert_with(
                                            || std::sync::Arc::new(Vec::new()),
                                        ));
                                    match fields.iter_mut().find(|(seen, _)| *seen == member) {
                                        Some((_, slot)) => *slot = value,
                                        None => fields.push((member, value)),
                                    }
                                });
                            } else if let syn::Member::Unnamed(index) = &field.member {
                                let name = segments[0].clone();
                                let at = index.index as usize;
                                self.update_bound(&name, |bound| {
                                    if let Some(elems) = &mut bound.elems {
                                        let elems = std::sync::Arc::make_mut(elems);
                                        if at < elems.len() {
                                            elems[at] = value;
                                        }
                                    }
                                });
                            }
                        }
                    }
                }
                syn::Expr::Index(index) => {
                    if let syn::Expr::Path(path) = &*index.expr {
                        let segments = path_segments_expr(path);
                        if segments.len() == 1 {
                            let name = segments[0].clone();
                            let at = literal_index(&index.index);
                            self.update_bound(&name, |bound| {
                                if let Some(elems) = &mut bound.elems {
                                    let elems = std::sync::Arc::make_mut(elems);
                                    match at {
                                        Some(at) if at < elems.len() => {
                                            elems[at] = value;
                                        }
                                        _ => {
                                            for elem in elems.iter_mut() {
                                                *elem =
                                                    merge_bounds(vec![elem.clone(), value.clone()]);
                                            }
                                        }
                                    }
                                }
                            });
                        }
                    }
                }
                _ => {}
            }
        }

        /// Record an mpsc pair a local binds:
        /// let (tx, rx) = mpsc::channel(); and the
        /// sync_channel and oneshot spellings. A key
        /// sent on the sender then taints the receiver
        /// binding instead of passing as runtime.
        fn record_channel_pair(&mut self, pat: &syn::Pat, init: &syn::Expr) {
            let syn::Expr::Call(call) = init else {
                return;
            };
            let syn::Expr::Path(path) = &*call.func else {
                return;
            };
            let segments = path_segments_expr(path);
            if !matches!(
                segments.last().map(String::as_str),
                Some("channel" | "sync_channel" | "oneshot")
            ) {
                return;
            }
            let syn::Pat::Tuple(tuple) = pat else {
                return;
            };
            let names: Vec<Option<String>> = tuple
                .elems
                .iter()
                .map(|pat| match pat {
                    syn::Pat::Ident(pat) => Some(ident_name(&pat.ident)),
                    syn::Pat::Type(typed) => match &*typed.pat {
                        syn::Pat::Ident(pat) => Some(ident_name(&pat.ident)),
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            if let [Some(sender), Some(receiver)] = names.as_slice() {
                self.channels.insert(sender.clone(), receiver.clone());
            }
        }

        /// Apply a loop body's push mutation once per
        /// known element, in order, so building a key
        /// character by character folds the string it
        /// builds. Returns the loop variable name when
        /// the sequential walk ran, so the generic
        /// body visit can suppress its widening push.
        fn apply_loop_pushes(
            &mut self,
            pat: &syn::Pat,
            elems: &[Bound],
            body: &syn::Block,
        ) -> Option<String> {
            let syn::Pat::Ident(pat) = pat else {
                return None;
            };
            let name = ident_name(&pat.ident);
            let mut pushes: Vec<syn::Expr> = Vec::new();
            for stmt in &body.stmts {
                if let syn::Stmt::Expr(expr, Some(_)) = stmt {
                    if let syn::Expr::MethodCall(call) = expr {
                        let method = ident_name(&call.method);
                        if matches!(method.as_str(), "push" | "push_str")
                            && matches!(
                                call.args.first(),
                                Some(syn::Expr::Path(path))
                                    if path_segments_expr(path) == [name.clone()]
                            )
                        {
                            pushes.push(expr.clone());
                        }
                    }
                }
            }
            if pushes.is_empty() || elems.len() > 512 {
                return None;
            }
            for elem in elems {
                self.env.push(HashMap::new());
                self.bind(name.clone(), elem.clone());
                for push in &pushes {
                    self.apply_mutation(push);
                }
                self.env.pop();
            }
            Some(name)
        }

        /// A mutation statement's effect on the static
        /// value it mutates: string building
        /// (push_str, insert, replace_range, +=, write!),
        /// cell replacement, and vector growth. A runtime
        /// argument makes the value runtime; a static one
        /// folds exactly, fragments included.
        fn apply_mutation(&mut self, expr: &syn::Expr) {
            match expr {
                syn::Expr::MethodCall(call) => {
                    let method = ident_name(&call.method);
                    if method == "encode_utf8" && call.args.len() == 1 {
                        // A static string or character
                        // encoded into a buffer leaves
                        // its bytes in the buffer
                        // binding, so a from_utf8 over
                        // the buffer folds to the same
                        // string instead of the zero
                        // bytes it was declared with.
                        fn base_name(expr: &syn::Expr) -> Option<String> {
                            match expr {
                                syn::Expr::Path(path) => {
                                    let segments = path_segments_expr(path);
                                    if segments.len() == 1 {
                                        Some(segments[0].clone())
                                    } else {
                                        None
                                    }
                                }
                                syn::Expr::Index(index) => base_name(&index.expr),
                                syn::Expr::Unary(inner) => base_name(&inner.expr),
                                syn::Expr::Reference(inner) => base_name(&inner.expr),
                                syn::Expr::Paren(inner) => base_name(&inner.expr),
                                syn::Expr::Group(inner) => base_name(&inner.expr),
                                _ => None,
                            }
                        }
                        if let Some(name) = base_name(&call.args[0]) {
                            if self.lookup_env(&name).is_some() {
                                let value = self.classify(&call.receiver);
                                if matches!(&value.keys, Some(KeyEval::Keys(_))) {
                                    self.update_bound(&name, |bound| {
                                        bound.keys = value.keys.clone();
                                        if let Some(KeyEval::Keys(keys)) = &value.keys {
                                            if keys.len() == 1 {
                                                bound.elems = Some(std::sync::Arc::new(
                                                    keys[0]
                                                        .bytes()
                                                        .map(|byte| Bound {
                                                            keys: Some(KeyEval::Keys(vec![(byte
                                                                as char)
                                                                .to_string()])),
                                                            num: Some(vec![byte as u64]),
                                                            ..Bound::default()
                                                        })
                                                        .collect(),
                                                ));
                                            }
                                        }
                                    });
                                }
                            }
                        }
                        return;
                    }
                    fn receiver_name(expr: &syn::Expr) -> Option<String> {
                        match expr {
                            syn::Expr::Path(path) => {
                                let segments = path_segments_expr(path);
                                if segments.len() == 1 {
                                    Some(segments[0].clone())
                                } else {
                                    None
                                }
                            }
                            // *state in a scan closure, and
                            // (&mut s) spellings, mutate the
                            // binding they dereference.
                            syn::Expr::Unary(inner) => receiver_name(&inner.expr),
                            syn::Expr::Reference(inner) => receiver_name(&inner.expr),
                            syn::Expr::Paren(inner) => receiver_name(&inner.expr),
                            syn::Expr::Group(inner) => receiver_name(&inner.expr),
                            _ => None,
                        }
                    }
                    let receiver_name = receiver_name(&call.receiver);
                    let Some(name) = receiver_name else {
                        return;
                    };
                    if self.lookup_env(&name).is_none() {
                        return;
                    }
                    // The sequential loop walk already
                    // applied this push element by
                    // element; the generic visit of the
                    // loop body must not widen the
                    // built value back to runtime.
                    if matches!(method.as_str(), "push" | "push_str")
                        && self.suppress_loop_push.is_some()
                    {
                        if let Some(syn::Expr::Path(path)) = call.args.first() {
                            let segments = path_segments_expr(path);
                            if segments.len() == 1
                                && self.suppress_loop_push.as_deref() == Some(segments[0].as_str())
                            {
                                return;
                            }
                        }
                    }
                    match method.as_str() {
                        "push_str" | "push" | "insert_str" | "insert" => {
                            let arg = if method.starts_with("insert") {
                                call.args.get(1)
                            } else {
                                call.args.first()
                            };
                            let Some(arg) = arg else { return };
                            let piece = self.static_string_arg(arg);
                            let at = if method.starts_with("insert") {
                                call.args.first().and_then(literal_index)
                            } else {
                                None
                            };
                            self.update_bound(&name, |bound| {
                                bound.keys = match (&bound.keys, &piece) {
                                    (Some(KeyEval::Keys(keys)), Some(piece)) => {
                                        Some(KeyEval::Keys(
                                            keys.iter()
                                                .map(|key| match at {
                                                    Some(at) if at <= key.len() => {
                                                        let mut next = key.clone();
                                                        next.insert_str(at, piece);
                                                        next
                                                    }
                                                    _ => format!("{key}{piece}"),
                                                })
                                                .collect(),
                                        ))
                                    }
                                    _ => Some(KeyEval::Runtime),
                                };
                            });
                        }
                        "clear" => {
                            self.update_bound(&name, |bound| {
                                bound.keys = Some(KeyEval::Keys(vec![String::new()]));
                                bound.elems = Some(std::sync::Arc::new(Vec::new()));
                            });
                        }
                        "truncate" => {
                            let at = call.args.first().and_then(literal_index);
                            self.update_bound(&name, |bound| {
                                if let (Some(KeyEval::Keys(keys)), Some(at)) = (&bound.keys, at) {
                                    bound.keys = Some(KeyEval::Keys(
                                        keys.iter()
                                            .map(|key| {
                                                key.get(..at.min(key.len()))
                                                    .unwrap_or("")
                                                    .to_owned()
                                            })
                                            .collect(),
                                    ));
                                } else {
                                    bound.keys = Some(KeyEval::Runtime);
                                }
                            });
                        }
                        "pop" | "pop_back" | "pop_front" | "remove" | "swap_remove" => {
                            // The element or character
                            // at the named end or index
                            // leaves; the rest keeps its
                            // order, so a later collect
                            // folds what actually
                            // remains.
                            let at = if method == "remove" || method == "swap_remove" {
                                call.args.first().and_then(|arg| self.static_index(arg))
                            } else {
                                None
                            };
                            let front = method == "pop_front";
                            let swap = method == "swap_remove";
                            self.update_bound(&name, |bound| {
                                if let Some(elems) = &mut bound.elems {
                                    let elems = std::sync::Arc::make_mut(elems);
                                    if !elems.is_empty() {
                                        if front {
                                            elems.remove(0);
                                        } else if let Some(at) = at {
                                            if at < elems.len() {
                                                if swap {
                                                    elems.swap_remove(at);
                                                } else {
                                                    elems.remove(at);
                                                }
                                            }
                                        } else {
                                            elems.pop();
                                        }
                                    }
                                } else if let Some(KeyEval::Keys(keys)) = &bound.keys {
                                    bound.keys = Some(KeyEval::Keys(
                                        keys.iter()
                                            .map(|key| {
                                                let mut next = key.clone();
                                                if front {
                                                    if !next.is_empty() {
                                                        next.remove(0);
                                                    }
                                                } else if let Some(at) = at {
                                                    if at < next.len() {
                                                        next.remove(at);
                                                    }
                                                } else {
                                                    next.pop();
                                                }
                                                next
                                            })
                                            .collect(),
                                    ));
                                }
                            });
                        }
                        "split_off" => {
                            // The receiver keeps the
                            // prefix; the suffix is the
                            // call's own bound, classified
                            // where it is bound.
                            let at = call.args.first().and_then(|arg| self.static_index(arg));
                            self.update_bound(&name, |bound| {
                                bound.keys = match (&bound.keys, at) {
                                    (Some(KeyEval::Keys(keys)), Some(at)) => Some(KeyEval::Keys(
                                        keys.iter()
                                            .map(|key| {
                                                key.get(..at.min(key.len()))
                                                    .unwrap_or("")
                                                    .to_owned()
                                            })
                                            .collect(),
                                    )),
                                    (Some(KeyEval::Keys(_)), None) => {
                                        Some(KeyEval::Keys(vec!["\u{0}tainted".to_owned()]))
                                    }
                                    _ => bound.keys.clone(),
                                };
                                if let (Some(elems), Some(at)) = (&mut bound.elems, at) {
                                    let elems = std::sync::Arc::make_mut(elems);
                                    elems.truncate(at.min(elems.len()));
                                }
                            });
                        }
                        "dedup" => {
                            self.update_bound(&name, |bound| {
                                if let Some(elems) = &mut bound.elems {
                                    let elems = std::sync::Arc::make_mut(elems);
                                    elems.dedup_by(|next, kept| {
                                        matches!(
                                            (&next.keys, &kept.keys),
                                            (Some(KeyEval::Keys(a)), Some(KeyEval::Keys(b)))
                                                if a == b
                                        )
                                    });
                                }
                            });
                        }
                        "rotate_left" | "rotate_right" => {
                            let by = call
                                .args
                                .first()
                                .and_then(|arg| self.static_index(arg))
                                .unwrap_or(0);
                            let left = method == "rotate_left";
                            self.update_bound(&name, |bound| {
                                if let Some(elems) = &mut bound.elems {
                                    let elems = std::sync::Arc::make_mut(elems);
                                    if !elems.is_empty() {
                                        let by = by % elems.len();
                                        if left {
                                            elems.rotate_left(by);
                                        } else {
                                            elems.rotate_right(by);
                                        }
                                    }
                                }
                            });
                        }
                        "copy_from_slice" | "clone_from" => {
                            if let Some(arg) = call.args.first() {
                                let value = self.classify(arg);
                                self.update_bound(&name, |bound| {
                                    if value.elems.is_some() {
                                        bound.elems = value.elems.clone();
                                    }
                                    if value.keys.is_some() {
                                        bound.keys = value.keys.clone();
                                    }
                                });
                            }
                        }
                        "replace_range" => {
                            let piece =
                                call.args.get(1).and_then(|arg| self.static_string_arg(arg));
                            let (from, to) = match call.args.first() {
                                Some(syn::Expr::Range(range)) => (
                                    range.start.as_ref().and_then(|start| self.static_index(start)),
                                    range.end.as_ref().and_then(|end| self.static_index(end)),
                                ),
                                _ => (None, None),
                            };
                            self.update_bound(&name, |bound| {
                                bound.keys = match (&bound.keys, &piece, from) {
                                    (Some(KeyEval::Keys(keys)), Some(piece), Some(from)) => {
                                        Some(KeyEval::Keys(
                                            keys.iter()
                                                .map(|key| {
                                                    let end =
                                                        to.unwrap_or(key.len()).min(key.len());
                                                    let mut next = key
                                                        .get(..from.min(key.len()))
                                                        .unwrap_or("")
                                                        .to_owned();
                                                    next.push_str(piece);
                                                    next.push_str(key.get(end..).unwrap_or(""));
                                                    next
                                                })
                                                .collect(),
                                        ))
                                    }
                                    (Some(KeyEval::Keys(_)), _, _) => {
                                        Some(KeyEval::Keys(vec!["\u{0}tainted".to_owned()]))
                                    }
                                    _ => Some(KeyEval::Runtime),
                                };
                            });
                        }
                        "retain" => {
                            // retain(|c| c != 'x') and the
                            // equality form fold per
                            // character; any other closure
                            // on a static value fails
                            // closed through the sentinel.
                            let mut keep: Option<(bool, char)> = None;
                            if let Some(syn::Expr::Closure(closure)) = call.args.first() {
                                if let syn::Expr::Binary(binary) = &*closure.body {
                                    let sides = [
                                        (&*binary.left, &*binary.right),
                                        (&*binary.right, &*binary.left),
                                    ];
                                    for (path_side, lit_side) in sides {
                                        if let syn::Expr::Path(_) = path_side {
                                            if let Some(piece) = self.static_string_arg(lit_side) {
                                                let mut chars = piece.chars();
                                                if let (Some(value), None) =
                                                    (chars.next(), chars.next())
                                                {
                                                    keep = Some((
                                                        matches!(binary.op, syn::BinOp::Ne(_)),
                                                        value,
                                                    ));
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            self.update_bound(&name, |bound| {
                                bound.keys = match (&bound.keys, keep) {
                                    (Some(KeyEval::Keys(keys)), Some((ne, value))) => {
                                        Some(KeyEval::Keys(
                                            keys.iter()
                                                .map(|key| {
                                                    key.chars()
                                                        .filter(|c| (*c != value) == ne)
                                                        .collect()
                                                })
                                                .collect(),
                                        ))
                                    }
                                    (Some(KeyEval::Keys(_)), None) => {
                                        Some(KeyEval::Keys(vec!["\u{0}tainted".to_owned()]))
                                    }
                                    _ => Some(KeyEval::Runtime),
                                };
                                if let Some(elems) = &bound.elems {
                                    if keep.is_none() {
                                        bound.elems = None;
                                    } else {
                                        let _ = elems;
                                    }
                                }
                            });
                        }
                        "make_ascii_lowercase" | "make_ascii_uppercase" => {
                            self.update_bound(&name, |bound| {
                                if let Some(KeyEval::Keys(keys)) = &bound.keys {
                                    bound.keys = Some(KeyEval::Keys(
                                        keys.iter()
                                            .map(|key| {
                                                if method == "make_ascii_lowercase" {
                                                    key.to_ascii_lowercase()
                                                } else {
                                                    key.to_ascii_uppercase()
                                                }
                                            })
                                            .collect(),
                                    ));
                                }
                            });
                        }
                        "drain" | "splice" => {
                            // The receiver keeps what the
                            // range did not take; splice
                            // inserts its replacement
                            // sequence at the cut.
                            let (from, to) = match call.args.first() {
                                Some(syn::Expr::Range(range)) => (
                                    range.start.as_ref().and_then(|start| self.static_index(start)),
                                    range.end.as_ref().and_then(|end| self.static_index(end)),
                                ),
                                _ => (None, None),
                            };
                            let piece = if method == "splice" {
                                call.args.get(1).and_then(|arg| {
                                    self.static_sequence_string(arg)
                                        .and_then(|result| result.ok())
                                        .or_else(|| self.static_string_arg(arg))
                                })
                            } else {
                                Some(String::new())
                            };
                            self.update_bound(&name, |bound| {
                                bound.keys = match (&bound.keys, from, &piece) {
                                    (Some(KeyEval::Keys(keys)), Some(from), Some(piece)) => {
                                        Some(KeyEval::Keys(
                                            keys.iter()
                                                .map(|key| {
                                                    let end =
                                                        to.unwrap_or(key.len()).min(key.len());
                                                    let mut next = key
                                                        .get(..from.min(key.len()))
                                                        .unwrap_or("")
                                                        .to_owned();
                                                    next.push_str(piece);
                                                    next.push_str(key.get(end..).unwrap_or(""));
                                                    next
                                                })
                                                .collect(),
                                        ))
                                    }
                                    (Some(KeyEval::Keys(_)), _, _) => {
                                        Some(KeyEval::Keys(vec!["\u{0}tainted".to_owned()]))
                                    }
                                    _ => bound.keys.clone(),
                                };
                            });
                        }
                        "send" => {
                            // A key sent on a paired
                            // channel taints the receiver
                            // binding; a key-shaped static
                            // value sent on an unpaired
                            // receiver fails closed,
                            // because the receiving lookup
                            // stands outside this walk.
                            if let Some(arg) = call.args.first() {
                                let value = self.classify_binding(arg);
                                match self.channels.get(&name).cloned() {
                                    Some(receiver) if self.lookup_env(&receiver).is_some() => {
                                        self.update_bound(&receiver, |bound| {
                                            *bound = wrapped_bound(value, Some("Receiver".into()));
                                        });
                                    }
                                    _ => {
                                        if let Some(KeyEval::Keys(keys)) = &value.keys {
                                            if keys.iter().any(|key| key_shaped(key)) {
                                                self.errors.push(format!(
                                                    "{}: a static key sent on an unpaired channel cannot be enumerated",
                                                    self.file
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        "set" | "replace" | "swap" => {
                            if let Some(arg) = call.args.first() {
                                let value = self.classify(arg);
                                if method == "swap" {
                                    // The other container
                                    // takes this one's old
                                    // value, as this one
                                    // takes its.
                                    if let Some(old) = self.lookup_env(&name).cloned() {
                                        let other = arg.clone();
                                        self.assign_bound(&other, old);
                                    }
                                }
                                self.update_bound(&name, |bound| {
                                    *bound = wrapped_bound(value, bound.type_name.clone());
                                });
                            }
                        }
                        _ => {}
                    }
                    if method == "extend" {
                        if let Some(arg) = call.args.first() {
                            let piece = self
                                .static_sequence_string(arg)
                                .and_then(|result| result.ok())
                                .or_else(|| self.static_string_arg(arg));
                            if piece.is_some()
                                || self.lookup_env(&name).is_some_and(|bound| {
                                    matches!(&bound.keys, Some(KeyEval::Keys(_)))
                                })
                            {
                                self.update_bound(&name, |bound| {
                                    bound.keys = match (&bound.keys, &piece) {
                                        (Some(KeyEval::Keys(keys)), Some(piece)) => {
                                            Some(KeyEval::Keys(
                                                keys.iter()
                                                    .map(|key| format!("{key}{piece}"))
                                                    .collect(),
                                            ))
                                        }
                                        (Some(KeyEval::Keys(_)), None) => {
                                            Some(KeyEval::Keys(vec!["\u{0}tainted".to_owned()]))
                                        }
                                        _ => bound.keys.clone(),
                                    };
                                });
                            }
                        }
                    }
                    // An unrecognised mutating method on
                    // a static value fails closed: the
                    // old value no longer names what the
                    // binding paints, and widening to
                    // runtime let the new key pass.
                    if matches!(method.as_str(), "resize" | "fill" | "insert_many") {
                        self.update_bound(&name, |bound| {
                            if matches!(&bound.keys, Some(KeyEval::Keys(_))) {
                                bound.keys = Some(KeyEval::Keys(vec!["\u{0}tainted".to_owned()]));
                            }
                            bound.elems = None;
                        });
                    }
                    if method == "reverse" {
                        self.update_bound(&name, |bound| {
                            if let Some(elems) = &bound.elems {
                                let mut reversed = (**elems).clone();
                                reversed.reverse();
                                bound.elems = Some(std::sync::Arc::new(reversed));
                            }
                            if let Some(KeyEval::Keys(keys)) = &bound.keys {
                                bound.keys = Some(KeyEval::Keys(
                                    keys.iter().map(|key| key.chars().rev().collect()).collect(),
                                ));
                            }
                        });
                    }
                    // Vector growth shares the push/insert
                    // names with string building; the bound
                    // shape decides. Handled above for
                    // strings, here for element lists.
                    if matches!(
                        method.as_str(),
                        "push"
                            | "push_back"
                            | "push_front"
                            | "insert"
                            | "extend"
                            | "append"
                            | "extend_from_slice"
                    ) {
                        let arg =
                            if method == "insert" { call.args.get(1) } else { call.args.first() };
                        let insert_at = if method == "insert" {
                            call.args.first().and_then(|arg| self.static_index(arg))
                        } else {
                            None
                        };
                        if let Some(arg) = arg {
                            let value = self.classify(arg);
                            self.update_bound(&name, |bound| {
                                if bound.elems.is_none()
                                    && matches!(method.as_str(), "push_back" | "push_front")
                                {
                                    bound.elems = Some(std::sync::Arc::new(Vec::new()));
                                }
                                if let Some(elems) = &mut bound.elems {
                                    let elems = std::sync::Arc::make_mut(elems);
                                    match method.as_str() {
                                        "extend" | "append" | "extend_from_slice" => {
                                            if let Some(more) = value.elems {
                                                elems.extend(more.iter().cloned());
                                            } else if let Some(inner) = &value.inner {
                                                if let Some(more) = &inner.elems {
                                                    elems.extend(more.iter().cloned());
                                                } else {
                                                    elems.push(value);
                                                }
                                            } else {
                                                elems.push(value);
                                            }
                                        }
                                        "push_front" => elems.insert(0, value),
                                        "insert" => {
                                            let at =
                                                insert_at.unwrap_or(elems.len()).min(elems.len());
                                            elems.insert(at, value);
                                        }
                                        _ => elems.push(value),
                                    }
                                }
                            });
                            if method == "append" {
                                // Append drains the other
                                // container; it paints
                                // empty afterwards.
                                if let syn::Expr::Reference(inner) = arg {
                                    let drained = (*inner.expr).clone();
                                    self.assign_bound(
                                        &drained,
                                        Bound {
                                            elems: Some(std::sync::Arc::new(Vec::new())),
                                            keys: Some(KeyEval::Keys(vec![String::new()])),
                                            ..Bound::default()
                                        },
                                    );
                                }
                            }
                        }
                    }
                    if matches!(method.as_str(), "sort" | "sort_by" | "reverse" | "shuffle") {
                        self.update_bound(&name, |bound| {
                            if let Some(elems) = &bound.elems {
                                if !elems.is_empty() {
                                    let merged = merge_bounds((**elems).clone());
                                    bound.elems =
                                        Some(std::sync::Arc::new(vec![merged; elems.len()]));
                                }
                            }
                        });
                    }
                }
                syn::Expr::Assign(assign) => {
                    let value = self.classify(&assign.right);
                    let left = (*assign.left).clone();
                    self.assign_bound(&left, value);
                }
                syn::Expr::Call(call) => {
                    // mem::replace moves the new value
                    // into the destination binding,
                    // mem::swap exchanges two bindings,
                    // and mem::take leaves the default
                    // behind; the displaced value is
                    // the call's own bound, classified
                    // where it is bound. Only the new
                    // value painted through the
                    // destination was escaping.
                    if let syn::Expr::Path(path) = &*call.func {
                        let segments = path_segments_expr(path);
                        let last = segments.last().cloned().unwrap_or_default();
                        if self.is_mem_fn(&segments, &last) {
                            match last.as_str() {
                                "replace" if call.args.len() == 2 => {
                                    let value = self.classify_binding(&call.args[1]);
                                    let dest = call.args[0].clone();
                                    self.assign_bound(&dest, value);
                                }
                                "swap" if call.args.len() == 2 => {
                                    let first = self.classify(&call.args[0]);
                                    let second = self.classify(&call.args[1]);
                                    let (left, right) =
                                        (call.args[0].clone(), call.args[1].clone());
                                    self.assign_bound(&left, second);
                                    self.assign_bound(&right, first);
                                }
                                "take" if call.args.len() == 1 => {
                                    let dest = call.args[0].clone();
                                    self.assign_bound(
                                        &dest,
                                        Bound {
                                            keys: Some(KeyEval::Keys(vec![String::new()])),
                                            ..Bound::default()
                                        },
                                    );
                                }
                                _ => {}
                            }
                        }
                    }
                }
                syn::Expr::Binary(binary) if matches!(binary.op, syn::BinOp::AddAssign(_)) => {
                    if let syn::Expr::Path(path) = &*binary.left {
                        let segments = path_segments_expr(path);
                        if segments.len() == 1 {
                            let name = segments[0].clone();
                            let piece = self.static_string_arg(&binary.right);
                            if self.lookup_env(&name).is_some() {
                                self.update_bound(&name, |bound| {
                                    bound.keys = match (&bound.keys, &piece) {
                                        (Some(KeyEval::Keys(keys)), Some(piece)) => {
                                            Some(KeyEval::Keys(
                                                keys.iter()
                                                    .map(|key| format!("{key}{piece}"))
                                                    .collect(),
                                            ))
                                        }
                                        _ => Some(KeyEval::Runtime),
                                    };
                                });
                            }
                        }
                    }
                }
                syn::Expr::Macro(mac)
                    if matches!(
                        mac.mac
                            .path
                            .segments
                            .last()
                            .map(|segment| ident_name(&segment.ident))
                            .as_deref(),
                        Some("write" | "writeln")
                    ) =>
                {
                    // write!(s, "admit") appends like
                    // push_str; a runtime hole makes the
                    // value runtime.
                    let chunks = split_token_commas(&mac.mac.tokens);
                    if chunks.len() >= 2 {
                        if let Ok(syn::Expr::Path(path)) =
                            syn::parse2::<syn::Expr>(chunks[0].clone())
                        {
                            let segments = path_segments_expr(&path);
                            if segments.len() == 1 && self.lookup_env(&segments[0]).is_some() {
                                let name = segments[0].clone();
                                let template = syn::parse2::<syn::Expr>(chunks[1].clone())
                                    .ok()
                                    .and_then(|expr| self.static_string_arg(&expr));
                                let mut positional: Vec<Option<String>> = Vec::new();
                                let mut named: HashMap<String, Option<String>> = HashMap::new();
                                for chunk in &chunks[2..] {
                                    match syn::parse2::<syn::Expr>(chunk.clone()) {
                                        Ok(expr) => {
                                            if let syn::Expr::Assign(assign) = &expr {
                                                if let syn::Expr::Path(path) = &*assign.left {
                                                    let segments = path_segments_expr(path);
                                                    if segments.len() == 1 {
                                                        named.insert(
                                                            segments[0].clone(),
                                                            self.static_string_arg(&assign.right),
                                                        );
                                                        continue;
                                                    }
                                                }
                                            }
                                            positional.push(self.static_string_arg(&expr));
                                        }
                                        Err(_) => positional.push(None),
                                    }
                                }
                                let folded =
                                    template.as_ref().and_then(
                                        |template| match fold_format_template(
                                            template,
                                            &positional,
                                            &named,
                                            self,
                                        ) {
                                            Ok(KeyEval::Keys(keys)) if keys.len() == 1 => {
                                                Some(keys[0].clone())
                                            }
                                            _ => None,
                                        },
                                    );
                                self.update_bound(&name, |bound| {
                                    bound.keys = match (&bound.keys, &folded) {
                                        (Some(KeyEval::Keys(keys)), Some(piece)) => {
                                            Some(KeyEval::Keys(
                                                keys.iter()
                                                    .map(|key| format!("{key}{piece}"))
                                                    .collect(),
                                            ))
                                        }
                                        (Some(KeyEval::Keys(_)), None) => {
                                            Some(KeyEval::Keys(vec!["\u{0}tainted".to_owned()]))
                                        }
                                        _ => Some(KeyEval::Runtime),
                                    };
                                });
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        /// Whether an expression's outermost form can
        /// carry a static key, a callee, elements or
        /// fields worth classifying. A builder chain
        /// ending in an ordinary method carries none of
        /// those, and classifying every let-bound chain
        /// recursively is the guard's hot path.
        /// Whether an expression names anything static
        /// the guard must classify rather than widen to
        /// runtime: a string, byte or char literal, a
        /// numeric sequence, a bound or const name
        /// carrying a static value, a crate function,
        /// method or macro, a lookup callee, or any of
        /// those nested inside a receiver, an argument,
        /// a container, a branch or a block. The scan is
        /// structural, never a list of method names: an
        /// unknown method over a static receiver is
        /// exactly the form that used to widen silent,
        /// while a builder chain over runtime values
        /// names nothing static and still classifies
        /// shallow, which keeps the walk off the
        /// quadratic path the old allowlist guarded.
        fn may_carry_static(&self, expr: &syn::Expr) -> bool {
            struct Evidence<'a> {
                walker: &'a Walker<'a>,
                found: bool,
            }
            impl<'ast> syn::visit::Visit<'ast> for Evidence<'_> {
                fn visit_expr(&mut self, expr: &'ast syn::Expr) {
                    if !self.found {
                        syn::visit::visit_expr(self, expr);
                    }
                }
                fn visit_lit_str(&mut self, _: &'ast syn::LitStr) {
                    self.found = true;
                }
                fn visit_lit_byte_str(&mut self, _: &'ast syn::LitByteStr) {
                    self.found = true;
                }
                fn visit_lit_char(&mut self, _: &'ast syn::LitChar) {
                    self.found = true;
                }
                fn visit_lit_byte(&mut self, _: &'ast syn::LitByte) {
                    self.found = true;
                }
                fn visit_expr_array(&mut self, array: &'ast syn::ExprArray) {
                    // A numeric sequence names the string
                    // its bytes or code points spell.
                    fn numeric(expr: &syn::Expr) -> bool {
                        match expr {
                            syn::Expr::Lit(lit) => matches!(lit.lit, syn::Lit::Int(_)),
                            syn::Expr::Binary(binary) => {
                                numeric(&binary.left) && numeric(&binary.right)
                            }
                            syn::Expr::Unary(unary) => numeric(&unary.expr),
                            syn::Expr::Paren(inner) => numeric(&inner.expr),
                            syn::Expr::Group(inner) => numeric(&inner.expr),
                            syn::Expr::Cast(cast) => numeric(&cast.expr),
                            _ => false,
                        }
                    }
                    if !array.elems.is_empty() && array.elems.iter().all(numeric) {
                        self.found = true;
                    }
                    syn::visit::visit_expr_array(self, array);
                }
                fn visit_expr_path(&mut self, path: &'ast syn::ExprPath) {
                    let segments = path_segments_expr(path);
                    if segments.len() == 1 {
                        if let Some(bound) = self.walker.lookup_env(&segments[0]) {
                            if bound_has_static(bound) {
                                self.found = true;
                            }
                            return;
                        }
                    }
                    if let Some(last) = segments.last() {
                        let screaming = last.len() > 1
                            && last
                                .bytes()
                                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
                        if screaming
                            || self.walker.guard.const_names.contains(last)
                            || self.walker.guard.wrapper_names.contains(last)
                            || self.walker.guard.generic_wrapper_names.contains(last)
                            || self.walker.guard.method_wrapper_names.contains(last)
                        {
                            self.found = true;
                        }
                    }
                    if segments.last().is_some_and(|last| {
                        matches!(last.as_str(), "t" | "tf" | "try_t" | "plural" | "s" | "sf")
                    }) && terminal_owner(&self.walker.resolve_segments(&segments)).is_some()
                    {
                        self.found = true;
                    }
                    // A constructor or associated function
                    // can return a static value from
                    // runtime arguments (an empty String
                    // seed, a container of the key), and
                    // the free constructors classify folds
                    // name their elements outright.
                    let owner = segments.get(segments.len().saturating_sub(2));
                    if owner
                        .is_some_and(|owner| owner.chars().next().is_some_and(char::is_uppercase))
                        || segments.last().is_some_and(|last| {
                            matches!(
                                last.as_str(),
                                "from_utf8"
                                    | "from_utf8_unchecked"
                                    | "from_utf8_lossy"
                                    | "from_utf16"
                                    | "from_utf16_lossy"
                                    | "from_u32"
                                    | "from_iter"
                                    | "successors"
                                    | "once"
                                    | "repeat"
                                    | "repeat_n"
                                    | "once_with"
                                    | "repeat_with"
                                    | "from_fn"
                            )
                        })
                    {
                        self.found = true;
                    }
                }
                fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
                    if self.walker.guard.methods.contains_key(&ident_name(&call.method)) {
                        self.found = true;
                    }
                    syn::visit::visit_expr_method_call(self, call);
                }
                fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
                    if let syn::Expr::Path(path) = &*call.func {
                        let segments = path_segments_expr(path);
                        if segments
                            .last()
                            .is_some_and(|name| self.walker.guard.fn_names.contains(name))
                        {
                            self.found = true;
                        }
                    }
                    syn::visit::visit_expr_call(self, call);
                }
                fn visit_macro(&mut self, mac: &'ast syn::Macro) {
                    let name = mac
                        .path
                        .segments
                        .last()
                        .map(|segment| ident_name(&segment.ident))
                        .unwrap_or_default();
                    if matches!(
                        name.as_str(),
                        "concat"
                            | "format"
                            | "format_args"
                            | "stringify"
                            | "env"
                            | "option_env"
                            | "include_str"
                            | "include_bytes"
                            | "include"
                    ) || self.walker.guard.macros.contains_key(&name)
                    {
                        self.found = true;
                    }
                    // A literal or a static name inside any
                    // macro's tokens is evidence however
                    // the macro expands.
                    fn scan(
                        tokens: &proc_macro2::TokenStream,
                        walker: &Walker<'_>,
                        found: &mut bool,
                    ) {
                        for tree in tokens.clone() {
                            match tree {
                                proc_macro2::TokenTree::Group(group) => {
                                    scan(&group.stream(), walker, found);
                                }
                                proc_macro2::TokenTree::Ident(ident) => {
                                    let name = ident_name(&ident);
                                    if walker.guard.const_names.contains(&name)
                                        || walker.lookup_env(&name).is_some_and(bound_has_static)
                                    {
                                        *found = true;
                                    }
                                }
                                tree => {
                                    if token_string_literal(&tree).is_some() {
                                        *found = true;
                                    }
                                }
                            }
                        }
                    }
                    scan(&mac.tokens, self.walker, &mut self.found);
                    syn::visit::visit_macro(self, mac);
                }
            }
            let mut evidence = Evidence { walker: self, found: false };
            syn::visit::visit_expr(&mut evidence, expr);
            evidence.found
        }

        /// Classify a binding value, shallowly when its
        /// form cannot carry static taint: the bound
        /// still names its cheap type for later receiver
        /// selection.
        fn classify_binding(&mut self, expr: &syn::Expr) -> Bound {
            // A numeric form names the character its
            // value spells, so it classifies even alone:
            // an element of a byte sequence, a byte
            // binding, an operator over static bytes.
            fn numeric_form(expr: &syn::Expr) -> bool {
                match expr {
                    syn::Expr::Lit(lit) => {
                        matches!(lit.lit, syn::Lit::Int(_) | syn::Lit::Byte(_))
                    }
                    syn::Expr::Binary(binary) => {
                        numeric_form(&binary.left) && numeric_form(&binary.right)
                    }
                    syn::Expr::Unary(unary) => numeric_form(&unary.expr),
                    syn::Expr::Paren(inner) => numeric_form(&inner.expr),
                    syn::Expr::Group(inner) => numeric_form(&inner.expr),
                    syn::Expr::Cast(cast) => numeric_form(&cast.expr),
                    syn::Expr::Reference(inner) => numeric_form(&inner.expr),
                    _ => false,
                }
            }
            if numeric_form(expr) || self.may_carry_static(expr) {
                self.classify(expr)
            } else {
                Bound {
                    keys: Some(KeyEval::Runtime),
                    type_name: self.cheap_receiver_type(expr),
                    elem_type: self.cheap_elem_type(expr),
                    ..Bound::default()
                }
            }
        }

        fn cache_key(&self, expr: &syn::Expr) -> Option<CacheKey> {
            match expr {
                syn::Expr::MethodCall(_)
                | syn::Expr::Call(_)
                | syn::Expr::Block(_)
                | syn::Expr::If(_)
                | syn::Expr::Match(_)
                | syn::Expr::Macro(_)
                | syn::Expr::Struct(_)
                | syn::Expr::Array(_)
                | syn::Expr::Tuple(_)
                | syn::Expr::Closure(_) => {}
                _ => return None,
            }
            let (hash, names) = expr_fingerprint(expr);
            let versions: Vec<(String, u64)> = names
                .into_iter()
                .map(|name| {
                    let version = self.name_versions.get(&name).copied().unwrap_or(0);
                    (name, version)
                })
                .collect();
            // The context classify can read beyond the
            // expression and its bindings: the file and
            // module it resolves in, the lookup floor,
            // the definitions already returning, and
            // the flow parameters.
            let mut context: u64 = 0xcbf2_9ce4_8422_2325;
            let mut mix = |bytes: &[u8]| {
                for byte in bytes {
                    context ^= u64::from(*byte);
                    context = context.wrapping_mul(0x0000_0100_0000_01b3);
                }
                context ^= 0xff;
                context = context.wrapping_mul(0x0000_0100_0000_01b3);
            };
            mix(self.file.as_bytes());
            for segment in &self.module {
                mix(segment.as_bytes());
            }
            for barrier in &self.barriers {
                mix(&barrier.to_le_bytes());
            }
            let mut returning: Vec<&String> = self.return_stack.iter().collect();
            returning.sort();
            for name in returning {
                mix(name.as_bytes());
            }
            if self.flow_mode {
                let mut params: Vec<(&String, &usize)> = self.param_names.iter().collect();
                params.sort();
                for (name, index) in params {
                    mix(name.as_bytes());
                    mix(&index.to_le_bytes());
                }
            }
            Some((hash, versions, self.flow_mode, self.self_types.len(), context))
        }

        fn classify(&mut self, expr: &syn::Expr) -> Bound {
            if self.depth > 96 {
                return tainted_bound();
            }
            // Composite expressions only: a literal or
            // a path classifies cheaper than its token
            // text hashes. The self-type stack depth
            // stands in the key because a method
            // selection can read it.
            let cache_key = self.cache_key(expr);
            if let Some(key) = &cache_key {
                if let Some(bound) = self.classify_cache.get(key) {
                    return bound.clone();
                }
            }
            self.depth += 1;
            let bound = self.classify_inner(expr);
            self.depth -= 1;
            if let Some(key) = cache_key {
                if self.classify_cache.len() > 32768 {
                    self.classify_cache.clear();
                }
                self.classify_cache.insert(key, bound.clone());
            }
            bound
        }

        fn classify_inner(&mut self, expr: &syn::Expr) -> Bound {
            match expr {
                syn::Expr::Paren(inner) => self.classify(&inner.expr),
                syn::Expr::Group(inner) => self.classify(&inner.expr),
                syn::Expr::Reference(inner) => self.classify(&inner.expr),
                syn::Expr::Cast(inner) => {
                    let mut bound = self.classify(&inner.expr);
                    let (type_name, elem_type) = type_names(&inner.ty);
                    bound.type_name = type_name.or(bound.type_name);
                    bound.elem_type = elem_type.or(bound.elem_type);
                    // A numeric cast names the
                    // character its value computes:
                    // (b ^ 0x55) as char, (b + 1) as
                    // char.
                    if let Some(values) = &bound.num {
                        let chars: Vec<String> = values
                            .iter()
                            .filter_map(|value| u32::try_from(*value).ok().and_then(char::from_u32))
                            .map(|value| value.to_string())
                            .collect();
                        if !chars.is_empty() {
                            bound.keys = Some(KeyEval::Keys(chars));
                        }
                    }
                    bound
                }
                syn::Expr::Await(inner) => self.classify(&inner.base),
                syn::Expr::Try(inner) => {
                    let bound = self.classify(&inner.expr);
                    match bound.inner {
                        Some(inner) => {
                            std::sync::Arc::try_unwrap(inner).unwrap_or_else(|rc| (*rc).clone())
                        }
                        None => Bound {
                            keys: bound.keys,
                            callee: bound.callee,
                            elems: bound.elems,
                            fields: bound.fields,
                            type_name: bound.elem_type.or(bound.type_name),
                            ..Bound::default()
                        },
                    }
                }
                syn::Expr::Unary(inner) => {
                    let bound = self.classify(&inner.expr);
                    if matches!(inner.op, syn::UnOp::Deref(_)) {
                        if let Some(inner_bound) = bound.inner {
                            return std::sync::Arc::try_unwrap(inner_bound)
                                .unwrap_or_else(|rc| (*rc).clone());
                        }
                        // A Deref impl returning the value.
                        let receiver = (*inner.expr).clone();
                        let definitions = self.select_method_defs("deref", 0, &receiver);
                        if !definitions.is_empty() {
                            let bounds: Vec<Bound> = definitions
                                .iter()
                                .map(|definition| self.return_bound(definition))
                                .collect();
                            let merged = merge_bounds(bounds);
                            if merged.callee.is_some() || merged.keys.is_some() {
                                return merged;
                            }
                        }
                    }
                    Bound { keys: bound.keys, callee: bound.callee, ..Bound::default() }
                }
                syn::Expr::Array(array) => {
                    let elems: Vec<Bound> =
                        array.elems.iter().map(|elem| self.classify_binding(elem)).collect();
                    let elem_type = elems.first().and_then(|elem| elem.type_name.clone());
                    Bound { elems: Some(std::sync::Arc::new(elems)), elem_type, ..Bound::default() }
                }
                syn::Expr::Tuple(tuple) => Bound {
                    elems: Some(std::sync::Arc::new(
                        tuple.elems.iter().map(|elem| self.classify_binding(elem)).collect(),
                    )),
                    ..Bound::default()
                },
                syn::Expr::Repeat(repeat) => {
                    let elem = self.classify(&repeat.expr);
                    let elem_type = elem.type_name.clone();
                    let count = literal_index(&repeat.len).unwrap_or(1).min(1024);
                    Bound {
                        elems: Some(std::sync::Arc::new(vec![elem; count])),
                        elem_type,
                        ..Bound::default()
                    }
                }
                syn::Expr::Struct(structure) => {
                    let mut fields: Vec<(String, Bound)> = structure
                        .fields
                        .iter()
                        .map(|field| {
                            let name = match &field.member {
                                syn::Member::Named(name) => ident_name(name),
                                syn::Member::Unnamed(index) => index.index.to_string(),
                            };
                            (name, self.classify_binding(&field.expr))
                        })
                        .collect();
                    if let Some(rest) = &structure.rest {
                        let base = self.classify(rest);
                        if let Some(base_fields) = base.fields {
                            for (name, value) in base_fields.iter().cloned() {
                                if !fields.iter().any(|(seen, _)| *seen == name) {
                                    fields.push((name, value));
                                }
                            }
                        }
                    }
                    Bound {
                        type_name: path_segments(&structure.path).last().cloned(),
                        fields: Some(std::sync::Arc::new(fields)),
                        ..Bound::default()
                    }
                }
                syn::Expr::Closure(closure) => {
                    let params: Vec<String> = closure
                        .inputs
                        .iter()
                        .map(|pat| match pat {
                            syn::Pat::Type(typed) => token_text(&*typed.pat).to_string(),
                            pat => token_text(pat).to_string(),
                        })
                        .collect();
                    // Wrapper and generic flows of the
                    // closure body.
                    let mut probe = Walker::new(self.guard, &self.file, self.module.clone());
                    probe.flow_mode = true;
                    for (index, param) in params.iter().enumerate() {
                        for name in pattern_idents(&parse_pat_text(param)) {
                            probe.param_names.insert(name, index);
                        }
                    }
                    probe.env = self.env.clone();
                    probe.barriers = self.barriers.clone();
                    probe.self_types = self.self_types.clone();
                    syn::visit::visit_expr(&mut probe, &closure.body);
                    let callee = if probe.flows.is_empty() {
                        None
                    } else {
                        Some(
                            probe
                                .flows
                                .iter()
                                .map(|(param, owner)| Callee {
                                    owner: owner.clone(),
                                    key_args: vec![*param],
                                })
                                .collect(),
                        )
                    };
                    let generic: Vec<(usize, GenericKey)> = probe
                        .generic_flows
                        .into_iter()
                        .filter_map(|(source, key)| match source {
                            GenericCallee::Param(param) => Some((param, key)),
                            _ => None,
                        })
                        .collect();
                    Bound {
                        callee,
                        generic,
                        closure: Some(std::sync::Arc::new((params, token_text(&*closure.body)))),
                        ..Bound::default()
                    }
                }
                syn::Expr::Path(path) => {
                    let segments = path_segments_expr(path);
                    if segments == ["self"] {
                        return Bound {
                            type_name: self.self_types.last().cloned().flatten(),
                            ..Bound::default()
                        };
                    }
                    if segments.last().map(String::as_str) == Some("None")
                        && self.lookup_env("None").is_none()
                    {
                        return Bound { type_name: Some("None".into()), ..Bound::default() };
                    }
                    if segments.len() == 1 {
                        if let Some(bound) = self.lookup_env(&segments[0]).cloned() {
                            return bound;
                        }
                    }
                    // An associated const classifies
                    // through its value and declared type;
                    // <Type as Trait>::KEY tries both
                    // owners.
                    if segments.len() >= 2 {
                        let mut owners = vec![segments[segments.len() - 2].clone()];
                        if segments.len() >= 3 {
                            owners.push(segments[segments.len() - 3].clone());
                        }
                        for owner in owners {
                            let type_name = if owner == "Self" {
                                self.self_types.last().cloned().flatten()
                            } else {
                                Some(owner)
                            };
                            if let Some(type_name) = type_name {
                                let cache_key =
                                    format!("assoc|{type_name}|{}", segments[segments.len() - 1]);
                                if let Some(bound) =
                                    self.guard.const_bound_cache.lock().unwrap().get(&cache_key)
                                {
                                    return bound.clone();
                                }
                                if let Some((file, value, declared, elem)) = self
                                    .guard
                                    .assoc_consts
                                    .get(&(type_name, segments[segments.len() - 1].clone()))
                                    .cloned()
                                {
                                    let mut bound = self.classify_const(&file, &value);
                                    bound.type_name = declared.or(bound.type_name);
                                    bound.elem_type = elem.or(bound.elem_type);
                                    self.guard
                                        .const_bound_cache
                                        .lock()
                                        .unwrap()
                                        .insert(cache_key, bound.clone());
                                    return bound;
                                }
                            }
                        }
                    }
                    // A const, static or thread_local
                    // holding a value classifies through
                    // it.
                    let absolute = self.resolve_segments(&segments);
                    if absolute.len() >= 2 {
                        let (module, name) = absolute.split_at(absolute.len() - 1);
                        let definition = self
                            .guard
                            .thread_locals
                            .get(&(module.to_vec(), name[0].clone()))
                            .cloned()
                            .or_else(|| {
                                self.guard.consts.get(&(module.to_vec(), name[0].clone())).cloned()
                            });
                        if let Some((file, value, declared, elem)) = definition {
                            let cache_key = format!("const|{}|{}", module.join("::"), name[0]);
                            if let Some(bound) =
                                self.guard.const_bound_cache.lock().unwrap().get(&cache_key)
                            {
                                return bound.clone();
                            }
                            let mut bound = self.classify_const(&file, &value);
                            bound.type_name = declared.or(bound.type_name);
                            bound.elem_type = elem.or(bound.elem_type);
                            self.guard
                                .const_bound_cache
                                .lock()
                                .unwrap()
                                .insert(cache_key, bound.clone());
                            return bound;
                        }
                    }
                    if segments.len() == 1 {
                        let mut module = self.module.clone();
                        while module.len() > 1 {
                            module.pop();
                            if let Some((file, value, declared, elem)) = self
                                .guard
                                .consts
                                .get(&(module.clone(), segments[0].clone()))
                                .cloned()
                            {
                                let mut bound = self.classify_const(&file, &value);
                                bound.type_name = declared.or(bound.type_name);
                                bound.elem_type = elem.or(bound.elem_type);
                                return bound;
                            }
                        }
                    }
                    // A unit struct or enum variant path
                    // carries its type: `Row::Archive` is a
                    // Row, a bare `Archive` names itself.
                    let type_name = match segments.as_slice() {
                        [only] if only.chars().next().is_some_and(char::is_uppercase) => {
                            Some(only.clone())
                        }
                        [.., owner, last]
                            if owner.chars().next().is_some_and(char::is_uppercase)
                                && last.chars().next().is_some_and(char::is_uppercase) =>
                        {
                            Some(owner.clone())
                        }
                        _ => None,
                    };
                    Bound {
                        keys: if self.flow_mode { None } else { self.eval_keys_or_sentinel(expr) },
                        callee: self.callees_for_binding_path(&segments),
                        type_name,
                        ..Bound::default()
                    }
                }
                syn::Expr::Index(index) => {
                    let bound = self.classify(&index.expr);
                    if bound_tainted(&bound) {
                        return tainted_bound();
                    }
                    if let Some(elems) = &bound.elems {
                        return match literal_index(&index.index) {
                            Some(at) => elems.get(at).cloned().unwrap_or_default(),
                            None => Self::element_bound(&bound),
                        };
                    }
                    // A custom Index impl.
                    let receiver = (*index.expr).clone();
                    let definitions = self.select_method_defs("index", 1, &receiver);
                    if !definitions.is_empty() {
                        let bounds: Vec<Bound> = definitions
                            .iter()
                            .map(|definition| self.return_bound(definition))
                            .collect();
                        let merged = merge_bounds(bounds);
                        if merged.keys.is_some() || merged.callee.is_some() {
                            return merged;
                        }
                    }
                    Bound { type_name: bound.elem_type, inner: bound.inner, ..Bound::default() }
                }
                syn::Expr::Field(field) => {
                    let bound = self.classify(&field.base);
                    if bound_tainted(&bound) {
                        return tainted_bound();
                    }
                    let found = match &field.member {
                        syn::Member::Named(name) => bound
                            .fields
                            .as_ref()
                            .and_then(|fields| {
                                fields
                                    .iter()
                                    .find(|(field_name, _)| field_name == &ident_name(name))
                                    .map(|(_, bound)| bound.clone())
                            })
                            .or_else(|| {
                                bound.inner.as_ref().and_then(|inner| {
                                    inner.fields.as_ref().and_then(|fields| {
                                        fields
                                            .iter()
                                            .find(|(field_name, _)| field_name == &ident_name(name))
                                            .map(|(_, bound)| bound.clone())
                                    })
                                })
                            }),
                        syn::Member::Unnamed(index) => bound
                            .elems
                            .as_ref()
                            .and_then(|elems| elems.get(index.index as usize).cloned())
                            .or_else(|| {
                                bound.inner.as_ref().and_then(|inner| {
                                    inner
                                        .elems
                                        .as_ref()
                                        .and_then(|elems| elems.get(index.index as usize).cloned())
                                })
                            }),
                    };
                    match found {
                        Some(found) => found,
                        None => {
                            // A declared struct field carries
                            // its declared type.
                            let (type_name, elem_type) = match (&bound.type_name, &field.member) {
                                (Some(owner), syn::Member::Named(name)) => self
                                    .guard
                                    .struct_fields
                                    .get(&(owner.clone(), ident_name(name)))
                                    .cloned()
                                    .unwrap_or((None, None)),
                                _ => (None, None),
                            };
                            Bound { type_name, elem_type, ..Bound::default() }
                        }
                    }
                }
                syn::Expr::Macro(mac) => {
                    let name = mac
                        .mac
                        .path
                        .segments
                        .last()
                        .map(|segment| ident_name(&segment.ident))
                        .unwrap_or_default();
                    if name == "vec" {
                        let elems: Vec<Bound> = split_token_commas(&mac.mac.tokens)
                            .iter()
                            .filter_map(|chunk| syn::parse2::<syn::Expr>(chunk.clone()).ok())
                            .map(|expr| self.classify(&expr))
                            .collect();
                        let elem_type = elems.first().and_then(|elem| elem.type_name.clone());
                        return Bound {
                            type_name: Some("Vec".into()),
                            elems: Some(std::sync::Arc::new(elems)),
                            elem_type,
                            ..Bound::default()
                        };
                    }
                    if let Some(expanded) = self.expand_macro_expr(&mac.mac) {
                        return self.classify(&expanded);
                    }
                    Bound { keys: self.eval_keys_or_sentinel(expr), ..Bound::default() }
                }
                syn::Expr::Call(call) => {
                    if let syn::Expr::Path(path) = &*call.func {
                        let segments = path_segments_expr(path);
                        let last = segments.last().map(String::as_str);
                        let owner =
                            segments.get(segments.len().saturating_sub(2)).map(String::as_str);
                        // A numeric byte or code point
                        // sequence, and the value
                        // mem::replace or mem::take
                        // displaces, classify by the key
                        // they name; a static sequence
                        // that does not fold carries the
                        // fail-closed sentinel.
                        if call.args.len() == 1
                            && matches!(
                                last,
                                Some(
                                    "from_utf8"
                                        | "from_utf8_unchecked"
                                        | "from_utf8_lossy"
                                        | "from_utf16"
                                        | "from_utf16_lossy"
                                        | "from_u32"
                                )
                            )
                            && self.fn_definitions(&segments, 1).is_none()
                            && self.assoc_fn_definitions(&segments, 1).is_none()
                        {
                            let keys = match self.eval_key(expr) {
                                Ok(keys) => Some(keys),
                                Err(_) => Some(KeyEval::Keys(vec!["\u{0}tainted".to_owned()])),
                            };
                            let inner = Bound { keys: keys.clone(), ..Bound::default() };
                            return Bound {
                                keys,
                                type_name: Some("String".into()),
                                inner: Some(std::sync::Arc::new(inner)),
                                ..Bound::default()
                            };
                        }
                        // Iterator constructors name their
                        // elements: once and repeat carry
                        // the value, empty carries none,
                        // and array::from_fn evaluates
                        // its closure at each index
                        // until the body stops folding,
                        // so a byte array built by index
                        // collects to the string it
                        // names. A thread scope or spawn
                        // carries the closure body's
                        // value through the join handle.
                        if matches!(last, Some("once" | "repeat")) && call.args.len() == 1 {
                            let elem = self.classify(&call.args[0]);
                            return Bound {
                                elems: Some(std::sync::Arc::new(vec![elem])),
                                ..Bound::default()
                            };
                        }
                        if last == Some("repeat_n") && call.args.len() == 2 {
                            let elem = self.classify(&call.args[0]);
                            let count = self.static_index(&call.args[1]).unwrap_or(1).min(1024);
                            return Bound {
                                elems: Some(std::sync::Arc::new(vec![elem; count])),
                                ..Bound::default()
                            };
                        }
                        if last == Some("empty") && call.args.is_empty() {
                            return Bound {
                                elems: Some(std::sync::Arc::new(Vec::new())),
                                ..Bound::default()
                            };
                        }
                        if matches!(last, Some("once_with" | "repeat_with")) && call.args.len() == 1
                        {
                            if let syn::Expr::Closure(closure) = &call.args[0] {
                                let elem = self.classify(&closure.body);
                                return Bound {
                                    elems: Some(std::sync::Arc::new(vec![elem])),
                                    ..Bound::default()
                                };
                            }
                        }
                        if last == Some("from_fn") && call.args.len() == 1 {
                            if let syn::Expr::Closure(closure) = &call.args[0] {
                                if owner == Some("array") {
                                    let mut elems = Vec::new();
                                    for at in 0..256usize {
                                        self.env.push(HashMap::new());
                                        for pat in &closure.inputs {
                                            self.bind_pattern(
                                                pat,
                                                Bound {
                                                    keys: Some(KeyEval::Keys(vec![
                                                        char::from_u32(at as u32)
                                                            .unwrap_or('\0')
                                                            .to_string(),
                                                    ])),
                                                    num: Some(vec![at as u64]),
                                                    ..Bound::default()
                                                },
                                            );
                                        }
                                        let folded = self.eval_key(&closure.body);
                                        let elem = self.classify(&closure.body);
                                        self.env.pop();
                                        match folded {
                                            Ok(KeyEval::Keys(_)) => elems.push(elem),
                                            Ok(_) if at == 0 => {
                                                return Bound {
                                                    keys: Some(KeyEval::Runtime),
                                                    ..Bound::default()
                                                };
                                            }
                                            _ => break,
                                        }
                                    }
                                    return Bound {
                                        elems: Some(std::sync::Arc::new(elems)),
                                        ..Bound::default()
                                    };
                                }
                                let elem = self.classify(&closure.body);
                                return Bound {
                                    elems: Some(std::sync::Arc::new(vec![elem])),
                                    ..Bound::default()
                                };
                            }
                        }
                        if last == Some("scope") && call.args.len() == 1 {
                            if let syn::Expr::Closure(closure) = &call.args[0] {
                                self.env.push(HashMap::new());
                                for pat in &closure.inputs {
                                    self.bind_pattern(
                                        pat,
                                        Bound {
                                            type_name: Some("Scope".into()),
                                            ..Bound::default()
                                        },
                                    );
                                }
                                let bound = self.classify(&closure.body);
                                self.env.pop();
                                return bound;
                            }
                        }
                        if last == Some("spawn") && call.args.len() == 1 {
                            if let syn::Expr::Closure(closure) = &call.args[0] {
                                let inner = self.classify(&closure.body);
                                return wrapped_bound(inner, Some("JoinHandle".into()));
                            }
                        }
                        if matches!(last, Some("replace" | "take"))
                            && self.is_mem_fn(&segments, last.unwrap_or_default())
                        {
                            if let Some(dest) = call.args.first() {
                                return self.classify(dest);
                            }
                        }
                        if last == Some("swap") && self.is_mem_fn(&segments, "swap") {
                            return Bound::default();
                        }
                        // An empty string constructor
                        // carries the empty key, matching
                        // the eval side, so a fold or scan
                        // accumulator seeded with it keeps
                        // the fragments it gathers.
                        if owner == Some("String")
                            && ((matches!(last, Some("new" | "default")) && call.args.is_empty())
                                || (last == Some("with_capacity") && call.args.len() == 1))
                            && self.fn_definitions(&segments, call.args.len()).is_none()
                            && self.assoc_fn_definitions(&segments, call.args.len()).is_none()
                        {
                            return Bound {
                                keys: Some(KeyEval::Keys(vec![String::new()])),
                                type_name: Some("String".into()),
                                ..Bound::default()
                            };
                        }
                        // Container constructors wrap the
                        // value; its taint stays reachable.
                        if call.args.len() == 1
                            && (matches!(last, Some("Some" | "Ok" | "Borrowed" | "Owned"))
                                || (matches!(last, Some("new" | "from" | "into" | "pin" | "leak"))
                                    && matches!(
                                        owner,
                                        Some(
                                            "Box"
                                                | "Cell"
                                                | "RefCell"
                                                | "Rc"
                                                | "Arc"
                                                | "Mutex"
                                                | "RwLock"
                                                | "OnceLock"
                                                | "LazyLock"
                                                | "Pin"
                                                | "Cow"
                                        )
                                    )))
                        {
                            let inner = self.classify(&call.args[0]);
                            let type_name =
                                owner.map(str::to_owned).or_else(|| last.map(str::to_owned));
                            return wrapped_bound(inner, type_name);
                        }
                        if matches!(last, Some("from" | "into")) && call.args.len() == 1 {
                            let mut bound = self.classify(&call.args[0]);
                            bound.keys = self.eval_key(expr).ok().or(bound.keys);
                            if bound.type_name.is_none() {
                                bound.type_name = owner.map(str::to_owned);
                            }
                            return bound;
                        }
                        // A constructor or variant call
                        // carries its owner type, with its
                        // arguments as elements.
                        if segments.len() >= 2 {
                            let owner_name = &segments[segments.len() - 2];
                            let last_name = &segments[segments.len() - 1];
                            if owner_name.chars().next().is_some_and(char::is_uppercase)
                                && (last_name.chars().next().is_some_and(char::is_uppercase)
                                    || matches!(
                                        last_name.as_str(),
                                        "new" | "default" | "from" | "build"
                                    ))
                            {
                                let definitions =
                                    self.assoc_fn_definitions(&segments, call.args.len());
                                if let Some(definitions) = definitions {
                                    let bounds: Vec<Bound> = definitions
                                        .iter()
                                        .map(|definition| self.return_bound(definition))
                                        .collect();
                                    let mut merged = merge_bounds(bounds);
                                    if merged.type_name.is_none() {
                                        merged.type_name = Some(owner_name.clone());
                                    }
                                    if merged.elems.is_none() && !call.args.is_empty() {
                                        merged.elems = Some(std::sync::Arc::new(
                                            call.args
                                                .iter()
                                                .map(|arg| self.classify(arg))
                                                .collect(),
                                        ));
                                    }
                                    return merged;
                                }
                                // An external constructor
                                // over a static argument
                                // carries the sentinel: an
                                // exact extraction from it
                                // fails closed through the
                                // sentinel instead of naming
                                // a part the guard cannot
                                // verify, and classifying a
                                // component's whole subtree
                                // to retain it made the
                                // walk quadratic.
                                if self.guard.type_names.contains(owner_name) {
                                    return Bound {
                                        type_name: Some(owner_name.clone()),
                                        elems: Some(std::sync::Arc::new(
                                            call.args
                                                .iter()
                                                .map(|arg| self.classify(arg))
                                                .collect(),
                                        )),
                                        ..Bound::default()
                                    };
                                }
                                if call.args.iter().any(|arg| self.may_carry_static(arg)) {
                                    let mut bound = tainted_bound();
                                    bound.type_name = Some(owner_name.clone());
                                    return bound;
                                }
                                return Bound {
                                    type_name: Some(owner_name.clone()),
                                    ..Bound::default()
                                };
                            }
                        }
                        let definitions = self
                            .fn_definitions(&segments, call.args.len())
                            .or_else(|| self.assoc_fn_definitions(&segments, call.args.len()));
                        if let Some(definitions) = definitions {
                            let arg_bounds: Vec<Bound> =
                                call.args.iter().map(|arg| self.classify_binding(arg)).collect();
                            let mut bounds: Vec<Bound> = Vec::new();
                            for definition in &definitions {
                                let mut bound = self.return_bound(definition);
                                if let Ok(keys) =
                                    self.eval_fn_returns_with(definition, None, &arg_bounds)
                                {
                                    if matches!(keys, KeyEval::Keys(_)) {
                                        bound.keys = Some(keys);
                                    }
                                }
                                bounds.push(bound);
                            }
                            return merge_bounds(bounds);
                        }
                    }
                    // A closure call: classify its body
                    // with the actual arguments, so a
                    // closure returning a lookup or a key
                    // carries both.
                    let func_bound = self.classify(&call.func);
                    if let Some(closure) = func_bound.closure.clone() {
                        let (params, body) = &*closure;
                        self.env.push(HashMap::new());
                        for (index, param) in params.iter().enumerate() {
                            let value = match call.args.get(index) {
                                Some(arg) => self.classify(arg),
                                None => Bound::default(),
                            };
                            self.bind_pattern(&parse_pat_text(param), value);
                        }
                        let bound = self.classify(&parse_expr_text(body));
                        self.env.pop();
                        return bound;
                    }
                    // An unknown callable over a static
                    // argument carries the fail-closed
                    // sentinel for the same reason as an
                    // unknown method, and neither answer
                    // needs the arguments classified.
                    if call.args.iter().any(|arg| self.may_carry_static(arg)) {
                        return tainted_bound();
                    }
                    Bound { keys: Some(KeyEval::Runtime), ..Bound::default() }
                }
                syn::Expr::MethodCall(call) => self.classify_method(call, expr),
                syn::Expr::If(branch) => {
                    self.env.push(HashMap::new());
                    if let syn::Expr::Let(let_expr) = &*branch.cond {
                        let bound = self.classify(&let_expr.expr);
                        self.bind_pattern(&let_expr.pat, bound);
                    }
                    let then_bound = self.classify_block(&branch.then_branch);
                    self.env.pop();
                    match &branch.else_branch {
                        Some((_, otherwise)) => {
                            let else_bound = self.classify(otherwise);
                            merge_bounds(vec![then_bound, else_bound])
                        }
                        None => then_bound,
                    }
                }
                syn::Expr::Match(branch) => {
                    let scrutinee = self.classify(&branch.expr);
                    let bounds: Vec<Bound> = branch
                        .arms
                        .iter()
                        .map(|arm| {
                            self.env.push(HashMap::new());
                            self.bind_pattern(&arm.pat, scrutinee.clone());
                            let bound = self.classify(&arm.body);
                            self.env.pop();
                            bound
                        })
                        .collect();
                    merge_bounds(bounds)
                }
                syn::Expr::Block(block) => self.classify_block(&block.block),
                syn::Expr::Unsafe(block) => self.classify_block(&block.block),
                syn::Expr::Async(block) => self.classify_block(&block.block),
                syn::Expr::Const(block) => self.classify_block(&block.block),
                syn::Expr::Loop(loop_expr) => {
                    let mut breaks = Vec::new();
                    collect_breaks(&loop_expr.body, &mut breaks);
                    let bounds: Vec<Bound> =
                        breaks.iter().map(|expr| self.classify(expr)).collect();
                    merge_bounds(bounds)
                }
                syn::Expr::Lit(lit) => match &lit.lit {
                    syn::Lit::Char(value) => Bound {
                        keys: Some(KeyEval::Keys(vec![value.value().to_string()])),
                        num: Some(vec![value.value() as u64]),
                        ..Bound::default()
                    },
                    syn::Lit::ByteStr(value) => {
                        // A byte string is its byte
                        // elements and the string they
                        // name, so a map over its bytes
                        // folds element by element.
                        let bytes = value.value();
                        Bound {
                            keys: Some(KeyEval::Keys(vec![
                                String::from_utf8_lossy(&bytes).into_owned()
                            ])),
                            elems: Some(std::sync::Arc::new(
                                bytes
                                    .iter()
                                    .map(|byte| Bound {
                                        keys: Some(KeyEval::Keys(
                                            vec![(*byte as char).to_string()],
                                        )),
                                        num: Some(vec![*byte as u64]),
                                        ..Bound::default()
                                    })
                                    .collect(),
                            )),
                            ..Bound::default()
                        }
                    }
                    syn::Lit::Byte(value) => Bound {
                        keys: Some(KeyEval::Keys(vec![(value.value() as char).to_string()])),
                        num: Some(vec![value.value() as u64]),
                        ..Bound::default()
                    },
                    syn::Lit::Str(value) => Bound {
                        keys: Some(KeyEval::Keys(vec![value.value()])),
                        type_name: Some("str".into()),
                        ..Bound::default()
                    },
                    // A numeric literal carries the
                    // character it names, so a byte or
                    // code point sequence folds element
                    // by element into the key it builds.
                    syn::Lit::Int(_) => Bound {
                        keys: literal_int_value(expr)
                            .and_then(|value| u32::try_from(value).ok())
                            .and_then(char::from_u32)
                            .map(|value| KeyEval::Keys(vec![value.to_string()])),
                        num: literal_int_value(expr).map(|value| vec![value]),
                        ..Bound::default()
                    },
                    _ => Bound { keys: self.eval_keys_or_sentinel(expr), ..Bound::default() },
                },
                syn::Expr::Binary(binary) => {
                    // Arithmetic on static numeric
                    // elements (a byte xor, a byte plus
                    // one) folds to the values it
                    // computes; string addition folds
                    // through eval as before. An
                    // operator on a static numeric value
                    // this cannot fold carries the
                    // fail-closed sentinel, never a
                    // silent runtime widening.
                    let left = self.classify(&binary.left);
                    let right = self.classify(&binary.right);
                    if let (Some(a), Some(b)) = (&left.num, &right.num) {
                        let mut values: Vec<u64> = Vec::new();
                        for x in a {
                            for y in b {
                                let value = match binary.op {
                                    syn::BinOp::Add(_) => x.checked_add(*y),
                                    syn::BinOp::Sub(_) => x.checked_sub(*y),
                                    syn::BinOp::Mul(_) => x.checked_mul(*y),
                                    syn::BinOp::Div(_) if *y != 0 => Some(x / y),
                                    syn::BinOp::Rem(_) if *y != 0 => Some(x % y),
                                    syn::BinOp::BitXor(_) => Some(x ^ y),
                                    syn::BinOp::BitAnd(_) => Some(x & y),
                                    syn::BinOp::BitOr(_) => Some(x | y),
                                    syn::BinOp::Shl(_) if *y < 64 => Some(x << y),
                                    syn::BinOp::Shr(_) if *y < 64 => Some(x >> y),
                                    _ => None,
                                };
                                match value {
                                    Some(value) => {
                                        if !values.contains(&value) {
                                            values.push(value);
                                        }
                                    }
                                    None => {
                                        return Bound {
                                            keys: Some(KeyEval::Keys(vec![
                                                "\u{0}tainted".to_owned()
                                            ])),
                                            ..Bound::default()
                                        };
                                    }
                                }
                            }
                        }
                        if values.len() > 512 {
                            return Bound {
                                keys: Some(KeyEval::Keys(vec!["\u{0}tainted".to_owned()])),
                                ..Bound::default()
                            };
                        }
                        return Bound {
                            keys: Some(KeyEval::Keys(
                                values
                                    .iter()
                                    .filter_map(|value| {
                                        u32::try_from(*value).ok().and_then(char::from_u32)
                                    })
                                    .map(|value| value.to_string())
                                    .collect(),
                            )),
                            num: Some(values),
                            ..Bound::default()
                        };
                    }
                    if matches!(binary.op, syn::BinOp::Add(_)) {
                        Bound { keys: self.eval_keys_or_sentinel(expr), ..Bound::default() }
                    } else if left.num.is_some() || right.num.is_some() {
                        // One static numeric side and a
                        // runtime other: genuinely
                        // runtime, unless a key-shaped
                        // literal stands inside, which
                        // eval's runtime check judges.
                        Bound { keys: Some(KeyEval::Runtime), ..Bound::default() }
                    } else {
                        Bound::default()
                    }
                }
                _ => Bound::default(),
            }
        }

        /// A block's tail bound, with its locals and
        /// mutations applied in order.
        fn classify_block(&mut self, block: &syn::Block) -> Bound {
            self.env.push(HashMap::new());
            let mut result = Bound::default();
            for stmt in &block.stmts {
                match stmt {
                    syn::Stmt::Local(local) => {
                        if let Some(init) = &local.init {
                            let bound = self.classify_binding(&init.expr);
                            self.apply_mutation(&init.expr);
                            self.record_channel_pair(&local.pat, &init.expr);
                            self.bind_pattern(&local.pat, bound);
                        }
                    }
                    syn::Stmt::Expr(expr, None) => {
                        result = self.classify(expr);
                    }
                    syn::Stmt::Expr(expr, Some(_)) => {
                        self.apply_mutation(expr);
                    }
                    _ => {}
                }
            }
            self.env.pop();
            result
        }

        /// A boolean expression over static values: a
        /// comparison of two static strings or numbers,
        /// a conjunction, a negation, or a string test
        /// on a static receiver. `None` is a predicate
        /// the guard cannot decide for this element;
        /// callers then keep every element, which
        /// over-approximates the enumeration instead
        /// of dropping a key the filter would keep.
        fn static_bool(&mut self, expr: &syn::Expr) -> Option<bool> {
            match expr {
                syn::Expr::Paren(inner) => self.static_bool(&inner.expr),
                syn::Expr::Group(inner) => self.static_bool(&inner.expr),
                syn::Expr::Unary(inner) if matches!(inner.op, syn::UnOp::Not(_)) => {
                    self.static_bool(&inner.expr).map(|value| !value)
                }
                syn::Expr::Binary(binary) => match binary.op {
                    syn::BinOp::And(_) => {
                        match (self.static_bool(&binary.left), self.static_bool(&binary.right)) {
                            (Some(left), Some(right)) => Some(left && right),
                            (Some(false), _) | (_, Some(false)) => Some(false),
                            _ => None,
                        }
                    }
                    syn::BinOp::Or(_) => {
                        match (self.static_bool(&binary.left), self.static_bool(&binary.right)) {
                            (Some(left), Some(right)) => Some(left || right),
                            (Some(true), _) | (_, Some(true)) => Some(true),
                            _ => None,
                        }
                    }
                    syn::BinOp::Eq(_)
                    | syn::BinOp::Ne(_)
                    | syn::BinOp::Lt(_)
                    | syn::BinOp::Le(_)
                    | syn::BinOp::Gt(_)
                    | syn::BinOp::Ge(_) => {
                        if let (Some(left), Some(right)) =
                            (self.static_index(&binary.left), self.static_index(&binary.right))
                        {
                            return Some(match binary.op {
                                syn::BinOp::Eq(_) => left == right,
                                syn::BinOp::Ne(_) => left != right,
                                syn::BinOp::Lt(_) => left < right,
                                syn::BinOp::Le(_) => left <= right,
                                syn::BinOp::Gt(_) => left > right,
                                _ => left >= right,
                            });
                        }
                        let left = self.static_string_arg(&binary.left)?;
                        let right = self.static_string_arg(&binary.right)?;
                        Some(match binary.op {
                            syn::BinOp::Eq(_) => left == right,
                            syn::BinOp::Ne(_) => left != right,
                            syn::BinOp::Lt(_) => left < right,
                            syn::BinOp::Le(_) => left <= right,
                            syn::BinOp::Gt(_) => left > right,
                            _ => left >= right,
                        })
                    }
                    syn::BinOp::Rem(_) => None,
                    _ => None,
                },
                syn::Expr::MethodCall(call) => {
                    let method = ident_name(&call.method);
                    let receiver = self.static_string_arg(&call.receiver)?;
                    match method.as_str() {
                        "contains" | "starts_with" | "ends_with" if call.args.len() == 1 => {
                            let needle = self.static_string_arg(&call.args[0])?;
                            Some(match method.as_str() {
                                "contains" => receiver.contains(&needle),
                                "starts_with" => receiver.starts_with(&needle),
                                _ => receiver.ends_with(&needle),
                            })
                        }
                        "is_ascii_alphabetic" => {
                            Some(receiver.chars().all(|value| value.is_ascii_alphabetic()))
                        }
                        "is_ascii_digit" => {
                            Some(receiver.chars().all(|value| value.is_ascii_digit()))
                        }
                        "is_ascii_alphanumeric" => {
                            Some(receiver.chars().all(|value| value.is_ascii_alphanumeric()))
                        }
                        "is_alphabetic" => Some(receiver.chars().all(char::is_alphabetic)),
                        "is_numeric" => Some(receiver.chars().all(char::is_numeric)),
                        "is_whitespace" => Some(receiver.chars().all(char::is_whitespace)),
                        "is_ascii_whitespace" => {
                            Some(receiver.chars().all(|value| value.is_ascii_whitespace()))
                        }
                        _ => None,
                    }
                }
                _ => None,
            }
        }

        /// The predicate a closure decides for one
        /// element, when it decides it statically.
        fn closure_predicate(&mut self, closure: &syn::ExprClosure, elem: &Bound) -> Option<bool> {
            self.env.push(HashMap::new());
            for pat in &closure.inputs {
                self.bind_pattern(pat, elem.clone());
            }
            let decided = self.static_bool(&closure.body);
            self.env.pop();
            decided
        }

        /// Classify a closure body for one element,
        /// taking only the branch a decidable
        /// condition selects: an enumerate and
        /// filter_map over doubled characters names
        /// the kept characters, not both branches
        /// merged into a value no collect can fold.
        fn classify_closure_elem(&mut self, closure: &syn::ExprClosure, elem: &Bound) -> Bound {
            self.env.push(HashMap::new());
            for pat in &closure.inputs {
                self.bind_pattern(pat, elem.clone());
            }
            let bound = match &*closure.body {
                syn::Expr::If(branch) => match self.static_bool(&branch.cond) {
                    Some(true) => self.classify_block(&branch.then_branch),
                    Some(false) => match &branch.else_branch {
                        Some((_, otherwise)) => self.classify(otherwise),
                        None => Bound::default(),
                    },
                    None => self.classify(&closure.body),
                },
                _ => self.classify(&closure.body),
            };
            self.env.pop();
            bound
        }

        fn classify_method(&mut self, call: &syn::ExprMethodCall, expr: &syn::Expr) -> Bound {
            let method = ident_name(&call.method);
            // A method with no exact fold below and no
            // crate definition is unknown: over static
            // evidence it carries the sentinel, over
            // runtime values it stays runtime, and
            // neither answer needs the receiver or the
            // arguments classified. Classifying a
            // builder chain level by level to learn that
            // made the walk quadratic in chain depth.
            // The names here are the exact-fold arms
            // below; a fold added there without joining
            // this list still fails closed, it only
            // stops folding exact.
            let exact_fold = matches!(
                method.as_str(),
                "clone"
                    | "to_owned"
                    | "as_ref"
                    | "as_mut"
                    | "as_deref"
                    | "as_deref_mut"
                    | "deref"
                    | "deref_mut"
                    | "borrow"
                    | "borrow_mut"
                    | "into_inner"
                    | "get"
                    | "get_mut"
                    | "lock"
                    | "read"
                    | "write"
                    | "try_lock"
                    | "try_read"
                    | "try_write"
                    | "unwrap"
                    | "expect"
                    | "leak"
                    | "into_boxed_str"
                    | "as_str"
                    | "into"
                    | "to_string"
                    | "iter"
                    | "iter_mut"
                    | "into_iter"
                    | "keys"
                    | "values"
                    | "cloned"
                    | "copied"
                    | "filter"
                    | "rev"
                    | "enumerate"
                    | "chain"
                    | "zip"
                    | "skip"
                    | "take"
                    | "cycle"
                    | "step_by"
                    | "flatten"
                    | "take_while"
                    | "skip_while"
                    | "intersperse"
                    | "intersperse_with"
                    | "inspect"
                    | "by_ref"
                    | "fuse"
                    | "peekable"
                    | "as_slice"
                    | "as_mut_slice"
                    | "into_vec"
                    | "into_bytes"
                    | "map"
                    | "filter_map"
                    | "flat_map"
                    | "and_then"
                    | "map_while"
                    | "as_bytes"
                    | "encode_utf16"
                    | "chunks"
                    | "chunks_exact"
                    | "rchunks"
                    | "windows"
                    | "split"
                    | "rsplit"
                    | "split_inclusive"
                    | "split_terminator"
                    | "split_whitespace"
                    | "split_ascii_whitespace"
                    | "splitn"
                    | "rsplitn"
                    | "lines"
                    | "nth"
                    | "recv"
                    | "try_recv"
                    | "recv_timeout"
                    | "find"
                    | "drain"
                    | "splice"
                    | "split_once"
                    | "rsplit_once"
                    | "chars"
                    | "bytes"
                    | "char_indices"
                    | "fold"
                    | "reduce"
                    | "scan"
                    | "next"
                    | "first"
                    | "last"
                    | "pop"
                    | "remove"
                    | "swap_remove"
                    | "min"
                    | "max"
                    | "with"
                    | "with_borrow"
                    | "try_with"
                    | "unwrap_or"
                    | "or"
                    | "unwrap_or_else"
                    | "or_else"
                    | "map_or"
                    | "map_or_else"
                    | "spawn"
                    | "join"
                    | "concat"
                    | "split_off"
                    | "pop_front"
                    | "pop_back"
                    | "front"
                    | "back"
                    | "encode_utf8"
                    | "trim_ascii"
                    | "trim_ascii_start"
                    | "trim_ascii_end"
                    | "split_at"
                    | "split_at_checked"
                    | "partition"
                    | "unzip"
                    | "collect"
                    | "replace"
                    | "replacen"
                    | "strip_prefix"
                    | "strip_suffix"
                    | "trim"
                    | "trim_start"
                    | "trim_end"
                    | "to_lowercase"
                    | "to_uppercase"
                    | "to_ascii_lowercase"
                    | "to_ascii_uppercase"
                    | "repeat"
            );
            if !exact_fold && !self.guard.methods.contains_key(&method) {
                return if self.may_carry_static(expr) {
                    tainted_bound()
                } else {
                    Bound {
                        keys: Some(KeyEval::Runtime),
                        type_name: self.cheap_receiver_type(expr),
                        ..Bound::default()
                    }
                };
            }
            if !self.may_carry_static(expr) {
                return Bound {
                    keys: Some(KeyEval::Runtime),
                    type_name: self.cheap_receiver_type(expr),
                    ..Bound::default()
                };
            }
            let receiver = self.classify(&call.receiver);
            match method.as_str() {
                "clone" | "to_owned" | "as_ref" | "as_mut" | "as_deref" | "as_deref_mut"
                | "deref" | "deref_mut" | "borrow" | "borrow_mut" | "into_inner" | "get"
                | "get_mut" | "lock" | "read" | "write" | "try_lock" | "try_read" | "try_write"
                | "unwrap" | "expect" | "leak" | "into_boxed_str" | "as_str" | "into"
                | "to_string" => {
                    // A crate impl of the same name (an
                    // AsRef or Deref returning a static
                    // key) wins over the container unwrap.
                    if self.guard.methods.contains_key(&method) {
                        let receiver_expr = (*call.receiver).clone();
                        let definitions =
                            self.select_method_defs(&method, call.args.len(), &receiver_expr);
                        if !definitions.is_empty() {
                            let bounds: Vec<Bound> = definitions
                                .iter()
                                .map(|definition| self.return_bound(definition))
                                .collect();
                            let merged = merge_bounds(bounds);
                            if merged.keys.is_some() || merged.callee.is_some() {
                                return merged;
                            }
                        }
                    }
                    if method == "get" {
                        if let Some(syn::Expr::Range(range)) = call.args.first() {
                            if let Some(KeyEval::Keys(keys)) = &receiver.keys {
                                let from = match &range.start {
                                    Some(start) => self.static_index(start).unwrap_or(0),
                                    None => 0,
                                };
                                let end_at = match &range.end {
                                    Some(end) => self.static_index(end),
                                    None => None,
                                };
                                let sliced: Vec<String> = keys
                                    .iter()
                                    .map(|key| {
                                        let to = end_at.unwrap_or(key.len());
                                        key.get(from..to.min(key.len())).unwrap_or("").to_owned()
                                    })
                                    .collect();
                                return Bound {
                                    keys: Some(KeyEval::Keys(sliced)),
                                    type_name: Some("str".into()),
                                    ..Bound::default()
                                };
                            }
                        }
                    }
                    if method == "get" && receiver.elems.is_some() {
                        let at = call.args.first().and_then(literal_index);
                        return match at {
                            Some(at) => receiver
                                .elems
                                .as_ref()
                                .and_then(|elems| elems.get(at).cloned())
                                .unwrap_or_default(),
                            None => Self::element_bound(&receiver),
                        };
                    }
                    match receiver.inner {
                        Some(inner) => {
                            std::sync::Arc::try_unwrap(inner).unwrap_or_else(|rc| (*rc).clone())
                        }
                        // A static value with no wrapped
                        // inner and no folded keys unwraps
                        // to something the guard cannot
                        // name: the sentinel, not the
                        // element list it came from.
                        None if receiver.keys.is_none() && bound_has_static(&receiver) => {
                            tainted_bound()
                        }
                        None => Bound {
                            keys: receiver.keys,
                            callee: receiver.callee,
                            elems: receiver.elems,
                            fields: receiver.fields,
                            closure: receiver.closure,
                            generic: receiver.generic,
                            type_name: receiver.elem_type.or(receiver.type_name),
                            ..Bound::default()
                        },
                    }
                }
                "iter" | "iter_mut" | "into_iter" | "keys" | "values" | "cloned" | "copied"
                | "filter" | "rev" | "enumerate" | "chain" | "zip" | "skip" | "take" | "cycle"
                | "step_by" | "flatten" | "take_while" | "skip_while" | "intersperse"
                | "intersperse_with" | "inspect" | "by_ref" | "fuse" | "peekable" | "as_slice"
                | "as_mut_slice" | "into_vec" | "into_bytes" => {
                    // Iterator and container adapters
                    // keep the element list exact where
                    // the count or predicate is static:
                    // a take, skip, step, cycle, chain
                    // or enumerate that kept the whole
                    // list folded a collect to the
                    // wrong string, and a filter that
                    // kept every character did the
                    // same. An undecidable count or
                    // predicate keeps every element,
                    // which over-approximates the
                    // enumeration rather than dropping
                    // a key the adapter would keep.
                    let mut bound = receiver;
                    if method == "take" && call.args.len() == 1 {
                        if let (Some(elems), Some(count)) = (
                            bound.elems.clone(),
                            call.args.first().and_then(|arg| self.static_index(arg)),
                        ) {
                            bound.elems = Some(std::sync::Arc::new(
                                elems.iter().take(count).cloned().collect(),
                            ));
                        }
                    }
                    if method == "skip" && call.args.len() == 1 {
                        if let (Some(elems), Some(count)) = (
                            bound.elems.clone(),
                            call.args.first().and_then(|arg| self.static_index(arg)),
                        ) {
                            bound.elems = Some(std::sync::Arc::new(
                                elems.iter().skip(count).cloned().collect(),
                            ));
                        }
                    }
                    if method == "step_by" && call.args.len() == 1 {
                        if let (Some(elems), Some(step)) = (
                            bound.elems.clone(),
                            call.args.first().and_then(|arg| self.static_index(arg)),
                        ) {
                            if step > 0 {
                                bound.elems = Some(std::sync::Arc::new(
                                    elems.iter().step_by(step).cloned().collect(),
                                ));
                            }
                        }
                    }
                    if method == "cycle" {
                        if let Some(elems) = bound.elems.clone() {
                            if !elems.is_empty() && elems.len() <= 128 {
                                let mut repeated = Vec::new();
                                while repeated.len() < 1024 {
                                    repeated.extend(elems.iter().cloned());
                                }
                                bound.elems = Some(std::sync::Arc::new(repeated));
                            }
                        }
                    }
                    if method == "chain" && call.args.len() == 1 {
                        if let Some(arg) = call.args.first() {
                            let other = self.classify(arg);
                            match (&bound.elems, &other.elems) {
                                (Some(elems), Some(other_elems)) => {
                                    let mut joined = (**elems).clone();
                                    joined.extend(other_elems.iter().cloned());
                                    bound.elems = Some(std::sync::Arc::new(joined));
                                }
                                (None, Some(other_elems)) => {
                                    bound.elems = Some(other_elems.clone());
                                }
                                _ => {}
                            }
                            bound.keys = match (bound.keys, other.keys) {
                                (Some(current), Some(other)) => Some(current.merge(other)),
                                (current, other) => current.or(other),
                            };
                        }
                    }
                    if method == "enumerate" {
                        if let Some(elems) = bound.elems.clone() {
                            bound.elems = Some(std::sync::Arc::new(
                                elems
                                    .iter()
                                    .enumerate()
                                    .map(|(at, elem)| Bound {
                                        elems: Some(std::sync::Arc::new(vec![
                                            Bound {
                                                keys: Some(KeyEval::Keys(vec![char::from_u32(
                                                    at as u32,
                                                )
                                                .unwrap_or('\0')
                                                .to_string()])),
                                                num: Some(vec![at as u64]),
                                                ..Bound::default()
                                            },
                                            elem.clone(),
                                        ])),
                                        ..Bound::default()
                                    })
                                    .collect(),
                            ));
                        }
                    }
                    if matches!(method.as_str(), "intersperse" | "intersperse_with") {
                        if let (Some(elems), Some(arg)) = (bound.elems.clone(), call.args.first()) {
                            let separator = if method == "intersperse_with" {
                                match arg {
                                    syn::Expr::Closure(closure) => {
                                        self.classify_closure_elem(closure, &Bound::default())
                                    }
                                    _ => self.classify(arg),
                                }
                            } else {
                                self.classify(arg)
                            };
                            let mut joined = Vec::new();
                            for (at, elem) in elems.iter().enumerate() {
                                if at > 0 {
                                    joined.push(separator.clone());
                                }
                                joined.push(elem.clone());
                            }
                            bound.elems = Some(std::sync::Arc::new(joined));
                        }
                    }
                    if method == "flatten" {
                        if let Some(elems) = bound.elems.clone() {
                            let mut flat = Vec::new();
                            for elem in elems.iter() {
                                match &elem.elems {
                                    Some(inner) => flat.extend(inner.iter().cloned()),
                                    None => flat.push(elem.clone()),
                                }
                            }
                            bound.elems = Some(std::sync::Arc::new(flat));
                        }
                    }
                    if matches!(method.as_str(), "filter" | "take_while" | "skip_while")
                        && call.args.len() == 1
                    {
                        if let (Some(elems), Some(syn::Expr::Closure(closure))) =
                            (bound.elems.clone(), call.args.first())
                        {
                            if elems.len() <= 512 {
                                let decided: Vec<Option<bool>> = elems
                                    .iter()
                                    .map(|elem| self.closure_predicate(closure, elem))
                                    .collect();
                                if decided.iter().all(Option::is_some) {
                                    let kept: Vec<Bound> = match method.as_str() {
                                        "filter" => elems
                                            .iter()
                                            .zip(decided.iter())
                                            .filter(|(_, keep)| **keep == Some(true))
                                            .map(|(elem, _)| elem.clone())
                                            .collect(),
                                        "take_while" => elems
                                            .iter()
                                            .zip(decided.iter())
                                            .take_while(|(_, keep)| **keep == Some(true))
                                            .map(|(elem, _)| elem.clone())
                                            .collect(),
                                        _ => elems
                                            .iter()
                                            .zip(decided.iter())
                                            .skip_while(|(_, keep)| **keep == Some(true))
                                            .map(|(elem, _)| elem.clone())
                                            .collect(),
                                    };
                                    bound.elems = Some(std::sync::Arc::new(kept));
                                }
                            }
                        }
                    }
                    if method == "keys" {
                        if let Some(elems) = &bound.elems {
                            bound.elems = Some(std::sync::Arc::new(
                                elems
                                    .iter()
                                    .map(|elem| {
                                        elem.elems
                                            .as_ref()
                                            .and_then(|fields| fields.first().cloned())
                                            .unwrap_or_default()
                                    })
                                    .collect(),
                            ));
                        }
                    }
                    if method == "rev" {
                        if let Some(elems) = &bound.elems {
                            let mut reversed = (**elems).clone();
                            reversed.reverse();
                            bound.elems = Some(std::sync::Arc::new(reversed));
                        }
                    }
                    if method == "zip" {
                        // A zip pairs its elements, so a
                        // destructure over two tables
                        // binds each side instead of
                        // widening to runtime: the
                        // disjointness probes iterate
                        // EN.zip(ID) exactly this way.
                        if let (Some(elems), Some(arg)) = (bound.elems.clone(), call.args.first()) {
                            let other = self.classify(arg);
                            if let Some(other_elems) = &other.elems {
                                bound.elems = Some(std::sync::Arc::new(
                                    elems
                                        .iter()
                                        .zip(other_elems.iter())
                                        .map(|(left, right)| Bound {
                                            elems: Some(std::sync::Arc::new(vec![
                                                left.clone(),
                                                right.clone(),
                                            ])),
                                            ..Bound::default()
                                        })
                                        .collect(),
                                ));
                            }
                        }
                    }
                    if method == "values" {
                        if let Some(elems) = &bound.elems {
                            bound.elems = Some(std::sync::Arc::new(
                                elems
                                    .iter()
                                    .map(|elem| {
                                        elem.elems
                                            .as_ref()
                                            .and_then(|fields| fields.get(1).cloned())
                                            .unwrap_or_default()
                                    })
                                    .collect(),
                            ));
                        }
                    }
                    bound
                }
                "map" | "filter_map" | "flat_map" | "and_then" | "map_while" => {
                    if let Some(syn::Expr::Closure(closure)) = call.args.first() {
                        // A known element list maps in
                        // order, element by element, so
                        // a collect over the mapped
                        // characters or fragments folds
                        // the string they build; a list
                        // too long to be a key, or no
                        // list at all, widens through
                        // the merged element as before.
                        // A wrapper (Option from find,
                        // Result, Cell and kin) carries
                        // its inner value's elements, not
                        // a sequence: mapping those
                        // field by field lost the tuple
                        // key, so wrappers widen through
                        // the element bound below.
                        let wrapped = receiver.inner.is_some()
                            && matches!(
                                receiver.type_name.as_deref(),
                                Some(
                                    "Option"
                                        | "Some"
                                        | "Ok"
                                        | "Err"
                                        | "Result"
                                        | "Cell"
                                        | "RefCell"
                                        | "Rc"
                                        | "Arc"
                                        | "Mutex"
                                        | "RwLock"
                                        | "Cow"
                                        | "Borrowed"
                                        | "Owned"
                                )
                            );
                        if method != "and_then" && !wrapped {
                            if let Some(elems) = &receiver.elems {
                                if elems.len() <= 128 {
                                    let mut mapped_elems = Vec::new();
                                    for elem in elems.iter() {
                                        let mapped = self.classify_closure_elem(closure, elem);
                                        if method == "flat_map" {
                                            match &mapped.elems {
                                                Some(inner) => {
                                                    mapped_elems.extend(inner.iter().cloned())
                                                }
                                                None => mapped_elems.push(mapped),
                                            }
                                        } else if matches!(
                                            method.as_str(),
                                            "filter_map" | "map_while"
                                        ) {
                                            // The kept value is
                                            // the Some payload; a
                                            // decided None drops
                                            // out of the list the
                                            // collect folds.
                                            if mapped.type_name.as_deref() != Some("None") {
                                                match mapped.inner {
                                                    Some(inner) => mapped_elems.push(
                                                        std::sync::Arc::try_unwrap(inner)
                                                            .unwrap_or_else(|rc| (*rc).clone()),
                                                    ),
                                                    None => mapped_elems.push(mapped),
                                                }
                                            }
                                        } else {
                                            mapped_elems.push(mapped);
                                        }
                                    }
                                    let merged = merge_bounds(mapped_elems.clone());
                                    return Bound {
                                        elems: Some(std::sync::Arc::new(mapped_elems)),
                                        keys: merged.keys.clone(),
                                        callee: merged.callee.clone(),
                                        type_name: receiver.type_name,
                                        elem_type: merged.type_name.clone(),
                                        inner: Some(std::sync::Arc::new(merged)),
                                        ..Bound::default()
                                    };
                                }
                            }
                        }
                        let element = Self::element_bound(&receiver);
                        self.env.push(HashMap::new());
                        for pat in &closure.inputs {
                            self.bind_pattern(pat, element.clone());
                        }
                        let mapped = self.classify(&closure.body);
                        self.env.pop();
                        return Bound {
                            elems: Some(std::sync::Arc::new(vec![mapped.clone()])),
                            keys: mapped.keys.clone(),
                            callee: mapped.callee.clone(),
                            type_name: receiver.type_name,
                            elem_type: mapped.type_name.clone(),
                            inner: Some(std::sync::Arc::new(mapped)),
                            ..Bound::default()
                        };
                    }
                    receiver
                }
                "as_bytes" | "encode_utf16" => {
                    // The byte or code unit elements of
                    // a static string, each carrying its
                    // numeric value, so a chunks map or
                    // a from_utf16 round trip folds.
                    match &receiver.keys {
                        Some(KeyEval::Keys(keys)) if keys.len() == 1 => {
                            let elems: Vec<Bound> = if method == "as_bytes" {
                                keys[0]
                                    .bytes()
                                    .map(|byte| Bound {
                                        keys: Some(KeyEval::Keys(vec![(byte as char).to_string()])),
                                        num: Some(vec![byte as u64]),
                                        ..Bound::default()
                                    })
                                    .collect()
                            } else {
                                keys[0]
                                    .encode_utf16()
                                    .map(|unit| Bound {
                                        keys: Some(KeyEval::Keys(vec![char::from_u32(
                                            unit as u32,
                                        )
                                        .unwrap_or('\0')
                                        .to_string()])),
                                        num: Some(vec![unit as u64]),
                                        ..Bound::default()
                                    })
                                    .collect()
                            };
                            Bound {
                                keys: receiver.keys.clone(),
                                elems: Some(std::sync::Arc::new(elems)),
                                ..Bound::default()
                            }
                        }
                        _ => Bound { keys: receiver.keys.clone(), ..Bound::default() },
                    }
                }
                "chunks" | "chunks_exact" | "rchunks" | "windows" => {
                    let size = call.args.first().and_then(|arg| self.static_index(arg));
                    match (&receiver.elems, size) {
                        (Some(elems), Some(size)) if size > 0 => {
                            let groups: Vec<Vec<Bound>> = if method == "windows" {
                                elems.windows(size).map(|window| window.to_vec()).collect()
                            } else if method == "rchunks" {
                                let mut groups: Vec<Vec<Bound>> =
                                    elems.rchunks(size).map(|chunk| chunk.to_vec()).collect();
                                groups.reverse();
                                groups
                            } else {
                                elems.chunks(size).map(|chunk| chunk.to_vec()).collect()
                            };
                            let chunk_bounds: Vec<Bound> = groups
                                .into_iter()
                                .map(|group| {
                                    let joined: Option<String> = group
                                        .iter()
                                        .map(|elem| match &elem.keys {
                                            Some(KeyEval::Keys(keys)) if keys.len() == 1 => {
                                                Some(keys[0].clone())
                                            }
                                            _ => None,
                                        })
                                        .collect();
                                    Bound {
                                        keys: joined.map(|value| KeyEval::Keys(vec![value])),
                                        elems: Some(std::sync::Arc::new(group)),
                                        ..Bound::default()
                                    }
                                })
                                .collect();
                            Bound {
                                elems: Some(std::sync::Arc::new(chunk_bounds)),
                                ..Bound::default()
                            }
                        }
                        _ => Bound { keys: receiver.keys.clone(), ..Bound::default() },
                    }
                }
                "split"
                | "split_inclusive"
                | "split_terminator"
                | "split_whitespace"
                | "split_ascii_whitespace"
                | "rsplit"
                | "splitn"
                | "rsplitn"
                | "lines" => {
                    // The parts of a static string, in
                    // order, so nth, next and collect
                    // over them fold exactly.
                    let separator = if matches!(method.as_str(), "splitn" | "rsplitn") {
                        call.args.get(1).and_then(|arg| self.static_string_arg(arg))
                    } else {
                        call.args.first().and_then(|arg| self.static_string_arg(arg))
                    };
                    let count = if matches!(method.as_str(), "splitn" | "rsplitn") {
                        call.args.first().and_then(|arg| self.static_index(arg))
                    } else {
                        None
                    };
                    match &receiver.keys {
                        Some(KeyEval::Keys(keys)) => {
                            let mut parts: Vec<Bound> = Vec::new();
                            for key in keys {
                                let pieces: Vec<String> = match method.as_str() {
                                    "lines" => key.lines().map(str::to_owned).collect(),
                                    "split_whitespace" => {
                                        key.split_whitespace().map(str::to_owned).collect()
                                    }
                                    "split_ascii_whitespace" => {
                                        key.split_ascii_whitespace().map(str::to_owned).collect()
                                    }
                                    _ => match (&separator, count) {
                                        (Some(separator), Some(count)) => {
                                            if method == "splitn" {
                                                key.splitn(count, separator.as_str())
                                                    .map(str::to_owned)
                                                    .collect()
                                            } else {
                                                key.rsplitn(count, separator.as_str())
                                                    .map(str::to_owned)
                                                    .collect()
                                            }
                                        }
                                        (Some(separator), None) => match method.as_str() {
                                            "split_inclusive" => key
                                                .split_inclusive(separator.as_str())
                                                .map(str::to_owned)
                                                .collect(),
                                            "split_terminator" => key
                                                .split_terminator(separator.as_str())
                                                .map(str::to_owned)
                                                .collect(),
                                            "rsplit" => key
                                                .rsplit(separator.as_str())
                                                .map(str::to_owned)
                                                .collect(),
                                            _ => key
                                                .split(separator.as_str())
                                                .map(str::to_owned)
                                                .collect(),
                                        },
                                        _ => vec![key.clone()],
                                    },
                                };
                                parts.extend(pieces.into_iter().map(|piece| Bound {
                                    keys: Some(KeyEval::Keys(vec![piece])),
                                    ..Bound::default()
                                }));
                            }
                            Bound { elems: Some(std::sync::Arc::new(parts)), ..Bound::default() }
                        }
                        _ => Bound { keys: receiver.keys.clone(), ..Bound::default() },
                    }
                }
                "nth" => {
                    let at = call.args.first().and_then(|arg| self.static_index(arg));
                    match (&receiver.elems, at) {
                        (Some(elems), Some(at)) => match elems.get(at) {
                            Some(elem) => wrapped_bound(elem.clone(), Some("Option".into())),
                            None => Bound {
                                keys: Some(KeyEval::Keys(vec!["\u{0}tainted".to_owned()])),
                                type_name: Some("Option".into()),
                                ..Bound::default()
                            },
                        },
                        _ => {
                            let element = Self::element_bound(&receiver);
                            wrapped_bound(element, Some("Option".into()))
                        }
                    }
                }
                "recv" | "try_recv" | "recv_timeout" => {
                    let element = Self::element_bound(&receiver);
                    wrapped_bound(element, Some("Result".into()))
                }
                "find" if !matches!(call.args.first(), Some(syn::Expr::Closure(_))) => {
                    // A string find position: the
                    // numeric index, so a slice from it
                    // folds. An iterator find with a
                    // closure takes the element arm
                    // below.
                    let needle = call.args.first().and_then(|arg| self.static_string_arg(arg));
                    match (&receiver.keys, &needle) {
                        (Some(KeyEval::Keys(keys)), Some(needle)) if keys.len() == 1 => {
                            match keys[0].find(needle.as_str()) {
                                Some(at) => Bound {
                                    num: Some(vec![at as u64]),
                                    keys: Some(KeyEval::Keys(vec![char::from_u32(at as u32)
                                        .unwrap_or('\0')
                                        .to_string()])),
                                    type_name: Some("Option".into()),
                                    inner: Some(std::sync::Arc::new(Bound {
                                        num: Some(vec![at as u64]),
                                        ..Bound::default()
                                    })),
                                    ..Bound::default()
                                },
                                None => {
                                    Bound { type_name: Some("Option".into()), ..Bound::default() }
                                }
                            }
                        }
                        _ => Bound { keys: receiver.keys.clone(), ..Bound::default() },
                    }
                }
                "drain" | "splice" => {
                    // The drained range of a static
                    // string or element list.
                    let range = match call.args.first() {
                        Some(syn::Expr::Range(range)) => Some(range.clone()),
                        _ => None,
                    };
                    let from = range
                        .as_ref()
                        .and_then(|range| range.start.as_ref())
                        .and_then(|start| self.static_index(start))
                        .unwrap_or(0);
                    let to = range
                        .as_ref()
                        .and_then(|range| range.end.as_ref())
                        .and_then(|end| self.static_index(end));
                    if let Some(KeyEval::Keys(keys)) = &receiver.keys {
                        let drained: Vec<String> = keys
                            .iter()
                            .map(|key| {
                                key.get(from..to.unwrap_or(key.len()).min(key.len()))
                                    .unwrap_or("")
                                    .to_owned()
                            })
                            .collect();
                        let elems: Vec<Bound> = drained
                            .first()
                            .map(|value| {
                                value
                                    .chars()
                                    .map(|value| Bound {
                                        keys: Some(KeyEval::Keys(vec![value.to_string()])),
                                        num: Some(vec![value as u64]),
                                        ..Bound::default()
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        return Bound {
                            keys: Some(KeyEval::Keys(drained)),
                            elems: Some(std::sync::Arc::new(elems)),
                            ..Bound::default()
                        };
                    }
                    if let Some(elems) = &receiver.elems {
                        let end = to.unwrap_or(elems.len()).min(elems.len());
                        let drained: Vec<Bound> = elems[from.min(end)..end].to_vec();
                        return Bound {
                            elems: Some(std::sync::Arc::new(drained)),
                            ..Bound::default()
                        };
                    }
                    Bound { keys: receiver.keys.clone(), ..Bound::default() }
                }
                "split_once" | "rsplit_once" => {
                    // The parts of a static literal,
                    // cut at a static separator; the
                    // literal itself need not be
                    // key-shaped for a part to name a
                    // key. A runtime separator widens
                    // both parts to the whole.
                    let separator = call.args.first().and_then(|arg| self.static_string_arg(arg));
                    let parts = match &receiver.keys {
                        Some(KeyEval::Keys(keys)) => {
                            let mut lefts = Vec::new();
                            let mut rights = Vec::new();
                            for key in keys {
                                let cut = separator.as_ref().and_then(|separator| {
                                    if method == "split_once" {
                                        key.split_once(separator.as_str())
                                    } else {
                                        key.rsplit_once(separator.as_str())
                                    }
                                });
                                match cut {
                                    Some((left, right)) => {
                                        lefts.push(left.to_owned());
                                        rights.push(right.to_owned());
                                    }
                                    None => {
                                        lefts.push(key.clone());
                                        rights.push(key.clone());
                                    }
                                }
                            }
                            Some((lefts, rights))
                        }
                        _ => None,
                    };
                    match parts {
                        Some((lefts, rights)) => {
                            let tuple = Bound {
                                elems: Some(std::sync::Arc::new(vec![
                                    Bound { keys: Some(KeyEval::Keys(lefts)), ..Bound::default() },
                                    Bound { keys: Some(KeyEval::Keys(rights)), ..Bound::default() },
                                ])),
                                ..Bound::default()
                            };
                            wrapped_bound(tuple, Some("Option".into()))
                        }
                        None => Bound {
                            keys: Some(KeyEval::Runtime),
                            type_name: Some("Option".into()),
                            ..Bound::default()
                        },
                    }
                }
                "chars" | "bytes" | "char_indices" => {
                    // The characters of a static string
                    // are its elements, so a collect
                    // folds them back and an accumulator
                    // over them builds the same key.
                    match &receiver.keys {
                        Some(KeyEval::Keys(keys)) if keys.len() == 1 => {
                            let elems: Vec<Bound> = keys[0]
                                .char_indices()
                                .map(|(at, value)| {
                                    let ch = Bound {
                                        keys: Some(KeyEval::Keys(vec![value.to_string()])),
                                        ..Bound::default()
                                    };
                                    if method == "char_indices" {
                                        Bound {
                                            elems: Some(std::sync::Arc::new(vec![
                                                Bound {
                                                    keys: Some(KeyEval::Keys(vec![
                                                        char::from_u32(at as u32)
                                                            .unwrap_or('\0')
                                                            .to_string(),
                                                    ])),
                                                    ..Bound::default()
                                                },
                                                ch,
                                            ])),
                                            ..Bound::default()
                                        }
                                    } else {
                                        ch
                                    }
                                })
                                .collect();
                            Bound {
                                keys: receiver.keys.clone(),
                                elems: Some(std::sync::Arc::new(elems)),
                                ..Bound::default()
                            }
                        }
                        _ => Bound { keys: receiver.keys.clone(), ..Bound::default() },
                    }
                }
                "fold" | "reduce" | "scan" => {
                    // The accumulator takes each element
                    // in order when the element list is
                    // known, so the string it builds
                    // folds exactly; otherwise the
                    // merged element widens it once.
                    // scan yields each step's output as
                    // its elements and carries its state
                    // binding through the closure.
                    let closure = call.args.iter().find_map(|arg| match arg {
                        syn::Expr::Closure(closure) => Some(closure),
                        _ => None,
                    });
                    let Some(closure) = closure else {
                        return receiver;
                    };
                    let init = if method == "reduce" {
                        None
                    } else {
                        call.args.first().map(|arg| self.classify_binding(arg))
                    };
                    // A wrapper's elements are its inner
                    // value's fields, not a sequence to
                    // accumulate over; widen instead.
                    let wrapped = receiver.inner.is_some()
                        && matches!(
                            receiver.type_name.as_deref(),
                            Some(
                                "Option"
                                    | "Some"
                                    | "Ok"
                                    | "Err"
                                    | "Result"
                                    | "Cell"
                                    | "RefCell"
                                    | "Rc"
                                    | "Arc"
                                    | "Mutex"
                                    | "RwLock"
                                    | "Cow"
                                    | "Borrowed"
                                    | "Owned"
                            )
                        );
                    let known: Option<Vec<Bound>> = match &receiver.elems {
                        Some(elems) if elems.len() <= 128 && !wrapped => Some((**elems).clone()),
                        _ => None,
                    };
                    let steps: Vec<Bound> = match &known {
                        Some(elems) => elems.clone(),
                        None => vec![Self::element_bound(&receiver)],
                    };
                    let mut acc = match (&init, steps.first()) {
                        (Some(init), _) => init.clone(),
                        (None, Some(first)) => first.clone(),
                        (None, None) => Bound::default(),
                    };
                    let mut outputs: Vec<Bound> = Vec::new();
                    let skip_first = method == "reduce" && known.is_some();
                    for (index, elem) in steps.iter().enumerate() {
                        if skip_first && index == 0 {
                            continue;
                        }
                        self.env.push(HashMap::new());
                        for (param, pat) in closure.inputs.iter().enumerate() {
                            let bound = if param == 0 { acc.clone() } else { elem.clone() };
                            self.bind_pattern(pat, bound);
                        }
                        let result = self.classify(&closure.body);
                        if method == "scan" {
                            // The state binding after the
                            // closure ran is the next
                            // step's accumulator.
                            if let Some(syn::Pat::Ident(pat)) = closure.inputs.first() {
                                if let Some(state) =
                                    self.lookup_env(&ident_name(&pat.ident)).cloned()
                                {
                                    acc = state;
                                }
                            }
                            let output = match &result.inner {
                                Some(inner) => (**inner).clone(),
                                None => result,
                            };
                            outputs.push(output);
                        } else {
                            acc = result;
                        }
                        self.env.pop();
                    }
                    if method == "scan" {
                        let merged = merge_bounds(outputs.clone());
                        return Bound {
                            keys: merged.keys.clone(),
                            elems: Some(std::sync::Arc::new(outputs)),
                            inner: Some(std::sync::Arc::new(merged)),
                            ..Bound::default()
                        };
                    }
                    if known.is_none() {
                        // Widen with the initial value
                        // and the element, never narrow.
                        let mut widened = vec![acc];
                        if let Some(init) = init {
                            widened.push(init);
                        }
                        widened.push(Self::element_bound(&receiver));
                        acc = merge_bounds(widened);
                    }
                    if method == "reduce" {
                        wrapped_bound(acc, Some("Option".into()))
                    } else {
                        acc
                    }
                }
                "next" | "first" | "last" | "pop" | "find" | "remove" | "swap_remove" | "min"
                | "max" => {
                    let element = Self::element_bound(&receiver);
                    wrapped_bound(element, Some("Option".into()))
                }
                "with" | "with_borrow" | "try_with" => {
                    if let Some(syn::Expr::Closure(closure)) = call.args.first() {
                        let bound = if method == "with_borrow" {
                            Self::element_bound(&receiver)
                        } else {
                            receiver.clone()
                        };
                        self.env.push(HashMap::new());
                        for pat in &closure.inputs {
                            self.bind_pattern(pat, bound.clone());
                        }
                        let result = self.classify(&closure.body);
                        self.env.pop();
                        return result;
                    }
                    receiver
                }
                "unwrap_or" | "or" => {
                    // Option/Result fallback: the element
                    // or the argument, merged. Losing this
                    // bound lost the key in
                    // `table.iter().find(..).map(..)
                    // .unwrap_or("")` bound to a let.
                    let element = Self::element_bound(&receiver);
                    match call.args.first() {
                        Some(arg) => {
                            let fallback = self.classify(arg);
                            merge_bounds(vec![element, fallback])
                        }
                        None => element,
                    }
                }
                "unwrap_or_else" | "or_else" | "map_or" | "map_or_else" => {
                    let element = Self::element_bound(&receiver);
                    let mut bounds = vec![element];
                    for arg in &call.args {
                        if let syn::Expr::Closure(closure) = arg {
                            self.env.push(HashMap::new());
                            for pat in &closure.inputs {
                                self.bind_pattern(
                                    pat,
                                    Bound { keys: Some(KeyEval::Runtime), ..Bound::default() },
                                );
                            }
                            bounds.push(self.classify(&closure.body));
                            self.env.pop();
                        } else {
                            bounds.push(self.classify(arg));
                        }
                    }
                    merge_bounds(bounds)
                }
                "spawn" => {
                    // A scoped spawn carries the
                    // closure body's value through
                    // the join handle, as a plain
                    // thread spawn does. A Builder
                    // spawn wraps that handle in the
                    // Result its unwrap names, so the
                    // handle stands one layer deeper.
                    if let Some(syn::Expr::Closure(closure)) = call.args.first() {
                        let inner = self.classify(&closure.body);
                        let handle = wrapped_bound(inner, Some("JoinHandle".into()));
                        if receiver.type_name.as_deref() == Some("Builder") {
                            wrapped_bound(handle, Some("Result".into()))
                        } else {
                            handle
                        }
                    } else {
                        receiver
                    }
                }
                "join" if call.args.is_empty() => {
                    // A join handle yields the value
                    // the thread returned, wrapped in
                    // the Result the join names. The
                    // slice join with a separator
                    // takes the collect arm below.
                    let element = Self::element_bound(&receiver);
                    wrapped_bound(element, Some("Result".into()))
                }
                "concat" => {
                    let keys = self.eval_keys_or_sentinel(expr);
                    Bound { keys, type_name: Some("String".into()), ..Bound::default() }
                }
                "split_off" => {
                    let keys = self.eval_keys_or_sentinel(expr);
                    Bound { keys, type_name: Some("String".into()), ..Bound::default() }
                }
                "pop_front" | "pop_back" | "front" | "back" => {
                    let elem = match &receiver.elems {
                        Some(elems) if !elems.is_empty() => {
                            if matches!(method.as_str(), "pop_front" | "front") {
                                elems.first().cloned().unwrap_or_default()
                            } else {
                                elems.last().cloned().unwrap_or_default()
                            }
                        }
                        _ => Self::element_bound(&receiver),
                    };
                    wrapped_bound(elem, Some("Option".into()))
                }
                "encode_utf8" => receiver,
                "trim_ascii" | "trim_ascii_start" | "trim_ascii_end" => {
                    let keys = self.eval_keys_or_sentinel(expr);
                    Bound { keys, type_name: Some("str".into()), ..Bound::default() }
                }
                "split_at" | "split_at_checked" => {
                    // The two halves bind as a tuple:
                    // a destructure naming the suffix
                    // folds it, not the whole string.
                    let at = call.args.first().and_then(|arg| self.static_index(arg));
                    let half = |keys: Vec<String>| Bound {
                        keys: Some(KeyEval::Keys(keys)),
                        type_name: Some("str".into()),
                        ..Bound::default()
                    };
                    let (prefix, suffix) = match (&receiver.keys, at) {
                        (Some(KeyEval::Keys(keys)), Some(at)) => (
                            half(
                                keys.iter()
                                    .map(|key| {
                                        key.get(..at.min(key.len())).unwrap_or("").to_owned()
                                    })
                                    .collect(),
                            ),
                            half(
                                keys.iter()
                                    .map(|key| {
                                        key.get(at.min(key.len())..).unwrap_or("").to_owned()
                                    })
                                    .collect(),
                            ),
                        ),
                        _ => (receiver.clone(), receiver.clone()),
                    };
                    let pair = Bound {
                        elems: Some(std::sync::Arc::new(vec![prefix, suffix])),
                        ..Bound::default()
                    };
                    if method == "split_at_checked" {
                        wrapped_bound(pair, Some("Option".into()))
                    } else {
                        pair
                    }
                }
                "partition" => {
                    // A decidable predicate splits the
                    // element list exact; an undecidable
                    // one keeps every element on both
                    // sides, over-approximating.
                    let elems = receiver.elems.clone().unwrap_or_default();
                    let (kept, dropped) = match call.args.first() {
                        Some(syn::Expr::Closure(closure)) if elems.len() <= 512 => {
                            let decided: Vec<Option<bool>> = elems
                                .iter()
                                .map(|elem| self.closure_predicate(closure, elem))
                                .collect();
                            if decided.iter().all(Option::is_some) {
                                (
                                    elems
                                        .iter()
                                        .zip(decided.iter())
                                        .filter(|(_, keep)| **keep == Some(true))
                                        .map(|(elem, _)| elem.clone())
                                        .collect::<Vec<_>>(),
                                    elems
                                        .iter()
                                        .zip(decided.iter())
                                        .filter(|(_, keep)| **keep == Some(false))
                                        .map(|(elem, _)| elem.clone())
                                        .collect::<Vec<_>>(),
                                )
                            } else {
                                ((*elems).clone(), (*elems).clone())
                            }
                        }
                        _ => ((*elems).clone(), (*elems).clone()),
                    };
                    Bound {
                        elems: Some(std::sync::Arc::new(vec![
                            Bound { elems: Some(std::sync::Arc::new(kept)), ..Bound::default() },
                            Bound { elems: Some(std::sync::Arc::new(dropped)), ..Bound::default() },
                        ])),
                        ..Bound::default()
                    }
                }
                "unzip" => {
                    // Pairs split column-wise exact.
                    let elems = receiver.elems.clone().unwrap_or_default();
                    let column = |at: usize| {
                        elems
                            .iter()
                            .map(|elem| {
                                elem.elems
                                    .as_ref()
                                    .and_then(|fields| fields.get(at).cloned())
                                    .unwrap_or_default()
                            })
                            .collect::<Vec<_>>()
                    };
                    Bound {
                        elems: Some(std::sync::Arc::new(vec![
                            Bound {
                                elems: Some(std::sync::Arc::new(column(0))),
                                ..Bound::default()
                            },
                            Bound {
                                elems: Some(std::sync::Arc::new(column(1))),
                                ..Bound::default()
                            },
                        ])),
                        ..Bound::default()
                    }
                }
                "collect" | "join" | "replace" | "replacen" | "strip_prefix" | "strip_suffix"
                | "trim" | "trim_start" | "trim_end" | "to_lowercase" | "to_uppercase"
                | "to_ascii_lowercase" | "to_ascii_uppercase" | "repeat" => {
                    let keys = self.eval_keys_or_sentinel(expr);
                    // A collect keeps its elements:
                    // encode_utf16().collect::<Vec<_>>()
                    // then from_utf16 folds through
                    // them, and a char collect keeps
                    // the characters it joined.
                    let elems = if method == "collect" { receiver.elems.clone() } else { None };
                    Bound { keys, elems, type_name: Some("String".into()), ..Bound::default() }
                }
                _ => {
                    let definitions = if self.guard.methods.contains_key(&method) {
                        let receiver_expr = (*call.receiver).clone();
                        self.select_method_defs(&method, call.args.len(), &receiver_expr)
                    } else {
                        Vec::new()
                    };
                    if definitions.is_empty() {
                        // An unknown method on a static
                        // receiver or argument carries
                        // the fail-closed sentinel: the
                        // method can transform the value
                        // into a key no table carries, so
                        // retaining the receiver's keys
                        // would pass a transformed key
                        // the enumeration never named, and
                        // dropping them widened a let-bound
                        // key to runtime. An unknown
                        // method over runtime values stays
                        // runtime, merging only keys and
                        // callees so builder chains stay
                        // linear in depth.
                        let receiver_static = bound_has_static(&receiver);
                        let mut bound = receiver;
                        let mut arg_static = false;
                        for arg in &call.args {
                            if self.may_carry_taint(arg) {
                                let arg_bound = self.classify_binding(arg);
                                arg_static |= bound_has_static(&arg_bound);
                                bound.keys = match (bound.keys, arg_bound.keys) {
                                    (Some(current), Some(other)) => Some(current.merge(other)),
                                    (current, other) => current.or(other),
                                };
                                if bound.callee.is_none() {
                                    bound.callee = arg_bound.callee;
                                }
                                for pair in arg_bound.generic {
                                    if !bound.generic.contains(&pair) {
                                        bound.generic.push(pair);
                                    }
                                }
                            }
                        }
                        if receiver_static || arg_static {
                            bound.keys = Some(KeyEval::Keys(vec!["\u{0}tainted".to_owned()]));
                        }
                        bound
                    } else {
                        let arg_bounds: Vec<Bound> =
                            call.args.iter().map(|arg| self.classify_binding(arg)).collect();
                        let mut bounds: Vec<Bound> = Vec::new();
                        for definition in &definitions {
                            let mut bound = self.return_bound(definition);
                            if let Ok(keys) = self.eval_fn_returns_with(
                                definition,
                                Some(receiver.clone()),
                                &arg_bounds,
                            ) {
                                if matches!(keys, KeyEval::Keys(_)) {
                                    bound.keys = Some(keys);
                                }
                            }
                            bounds.push(bound);
                        }
                        merge_bounds(bounds)
                    }
                }
            }
        }

        fn classify_const(&mut self, file: &str, value: &str) -> Bound {
            if self.depth >= 96 {
                return Bound::default();
            }
            let saved_file = std::mem::replace(&mut self.file, file.to_owned());
            let saved_module = std::mem::replace(&mut self.module, module_of_file(file));
            let saved_env = std::mem::replace(&mut self.env, vec![HashMap::new()]);
            let saved_barriers = std::mem::take(&mut self.barriers);
            let bound = self.classify(&parse_expr_text(value));
            self.file = saved_file;
            self.module = saved_module;
            self.env = saved_env;
            self.barriers = saved_barriers;
            bound
        }

        fn bind_pattern(&mut self, pat: &syn::Pat, bound: Bound) {
            if bound_tainted(&bound) {
                // Destructuring a sentinel binds the
                // sentinel to every name inside, never
                // the exact parts it no longer names.
                for name in pattern_idents(pat) {
                    self.bind(name, tainted_bound());
                }
                return;
            }
            match pat {
                syn::Pat::Ident(pat) => {
                    self.bind(ident_name(&pat.ident), bound.clone());
                    if let Some((_, subpat)) = &pat.subpat {
                        self.bind_pattern(subpat, bound);
                    }
                }
                syn::Pat::Tuple(tuple) => {
                    let elems = bound
                        .elems
                        .clone()
                        .or_else(|| bound.inner.as_ref().and_then(|inner| inner.elems.clone()));
                    if let Some(elems) = elems {
                        for (pat, elem) in tuple.elems.iter().zip(elems.iter().cloned()) {
                            self.bind_pattern(pat, elem);
                        }
                    } else {
                        for pat in &tuple.elems {
                            self.bind_pattern(pat, Self::element_bound(&bound));
                        }
                    }
                }
                syn::Pat::TupleStruct(tuple) => {
                    // Some(k), Ok(k), Cell(k) and kin: the
                    // wrapped value binds; a value already
                    // unwrapped by next/find/get binds
                    // itself.
                    let inner = match &bound.inner {
                        Some(inner) => (**inner).clone(),
                        None => bound.clone(),
                    };
                    // An enum or tuple-struct payload
                    // carries its arguments as elements:
                    // E::K(k) binds k to the argument,
                    // not to the whole variant value,
                    // whose own keys are empty. A wrapped
                    // value (Some, Ok) binds through its
                    // inner value instead, above.
                    if bound.inner.is_none() {
                        if let Some(elems) = &bound.elems {
                            if elems.len() == tuple.elems.len() && !elems.is_empty() {
                                for (pat, elem) in tuple.elems.iter().zip(elems.iter()) {
                                    self.bind_pattern(pat, elem.clone());
                                }
                                return;
                            }
                        }
                    }
                    if tuple.elems.len() == 1 {
                        self.bind_pattern(&tuple.elems[0], inner);
                    } else if let Some(elems) = &inner.elems {
                        for (pat, elem) in tuple.elems.iter().zip(elems.iter()) {
                            self.bind_pattern(pat, elem.clone());
                        }
                    } else {
                        for pat in &tuple.elems {
                            self.bind_pattern(pat, inner.clone());
                        }
                    }
                }
                syn::Pat::Struct(structure) => {
                    let fields = bound
                        .fields
                        .clone()
                        .or_else(|| bound.inner.as_ref().and_then(|inner| inner.fields.clone()));
                    if let Some(fields) = fields {
                        for field in &structure.fields {
                            let name = match &field.member {
                                syn::Member::Named(name) => ident_name(name),
                                syn::Member::Unnamed(index) => index.index.to_string(),
                            };
                            if let Some((_, value)) =
                                fields.iter().find(|(field_name, _)| *field_name == name)
                            {
                                self.bind_pattern(&field.pat, value.clone());
                            }
                        }
                    }
                }
                syn::Pat::Slice(slice) => {
                    let element = Self::element_bound(&bound);
                    for pat in &slice.elems {
                        self.bind_pattern(pat, element.clone());
                    }
                }
                syn::Pat::Type(typed) => {
                    let mut bound = bound;
                    if bound.type_name.is_none() {
                        let (type_name, elem_type) = type_names(&typed.ty);
                        bound.type_name = type_name;
                        bound.elem_type = elem_type;
                    }
                    // A typed binding of a container keeps
                    // the wrapped taint; the declared type
                    // only names it.
                    self.bind_pattern(&typed.pat, bound);
                }
                syn::Pat::Reference(reference) => self.bind_pattern(&reference.pat, bound),
                syn::Pat::Or(or) => {
                    for case in &or.cases {
                        self.bind_pattern(case, bound.clone());
                    }
                }
                syn::Pat::Paren(paren) => self.bind_pattern(&paren.pat, bound),
                _ => {}
            }
        }
    }

    /// One format hole's spec applied to a static
    /// string value: fill and alignment, width,
    /// precision truncation, and the debug quoting.
    /// `None` is a spec this fold does not claim, and
    /// the caller fails closed on it.
    fn apply_format_spec(value: &str, spec: &str) -> Option<String> {
        if spec.is_empty() {
            return Some(value.to_owned());
        }
        let mut rest = spec;
        let mut fill = ' ';
        let mut align = None;
        let chars: Vec<char> = rest.chars().collect();
        if chars.len() >= 2 && matches!(chars[1], '<' | '>' | '^') {
            fill = chars[0];
            align = Some(chars[1]);
            rest = &rest[chars[0].len_utf8() + 1..];
        } else if chars.first().is_some_and(|value| matches!(value, '<' | '>' | '^')) {
            align = Some(chars[0]);
            rest = &rest[1..];
        }
        // Sign, alternate and zero-pad flags name
        // numeric rendering; on a string value they
        // stand only with a width the pad below
        // applies, and zero fill is the fill.
        if let Some(stripped) = rest.strip_prefix('0') {
            if align.is_none() {
                fill = '0';
                align = Some('>');
            }
            rest = stripped;
        }
        rest = rest.trim_start_matches(['+', '-', '#']);
        let (width, rest) = {
            let digits: usize = rest.chars().take_while(char::is_ascii_digit).count();
            if digits == 0 {
                (None, rest)
            } else {
                (rest[..digits].parse::<usize>().ok(), &rest[digits..])
            }
        };
        let (precision, rest) = if let Some(stripped) = rest.strip_prefix('.') {
            let digits: usize = stripped.chars().take_while(char::is_ascii_digit).count();
            if digits == 0 {
                return None;
            }
            (stripped[..digits].parse::<usize>().ok(), &stripped[digits..])
        } else {
            (None, rest)
        };
        let debug = match rest {
            "" => false,
            "?" => true,
            _ => return None,
        };
        let mut value = value.to_owned();
        if let Some(precision) = precision {
            value = value.chars().take(precision).collect();
        }
        if debug {
            value = format!("{value:?}");
        }
        if let Some(width) = width {
            let length = value.chars().count();
            if length < width {
                let pad = width - length;
                value = match align {
                    Some('>') => format!("{}{value}", fill.to_string().repeat(pad)),
                    Some('^') => {
                        let left = pad / 2;
                        format!(
                            "{}{value}{}",
                            fill.to_string().repeat(left),
                            fill.to_string().repeat(pad - left)
                        )
                    }
                    _ => format!("{value}{}", fill.to_string().repeat(pad)),
                };
            }
        }
        Some(value)
    }

    fn fold_format_template(
        template: &str,
        positional: &[Option<String>],
        named: &HashMap<String, Option<String>>,
        walker: &mut Walker<'_>,
    ) -> Result<KeyEval, String> {
        let mut folded = String::new();
        let mut rest = template;
        let mut sequential = 0;
        loop {
            let Some(open) = rest.find('{') else {
                folded.push_str(rest);
                return Ok(KeyEval::Keys(vec![folded]));
            };
            folded.push_str(&rest[..open]);
            let after = &rest[open + 1..];
            if let Some(after) = after.strip_prefix('{') {
                folded.push('{');
                rest = after;
                continue;
            }
            let Some(close) = after.find('}') else {
                return Ok(KeyEval::Format(template.to_owned()));
            };
            let (hole, spec) = match after[..close].split_once(':') {
                Some((hole, spec)) => (hole, spec),
                None => (&after[..close], ""),
            };
            let value = if hole.is_empty() {
                let value = positional.get(sequential).cloned().flatten();
                sequential += 1;
                value
            } else if let Ok(index) = hole.parse::<usize>() {
                positional.get(index).cloned().flatten()
            } else if let Some(value) = named.get(hole) {
                value.clone()
            } else {
                // A captured variable: fold it when it is
                // statically bound, else the template
                // stands in the pinned inventory.
                let expr = syn::parse_str::<syn::Expr>(hole).ok();
                match expr.map(|expr| walker.eval_key(&expr)) {
                    Some(Ok(KeyEval::Keys(keys))) if keys.len() == 1 => Some(keys[0].clone()),
                    Some(Err(error)) => return Err(error),
                    _ => None,
                }
            };
            match value {
                Some(value) => {
                    // The format spec is part of the
                    // value: a precision truncates, a
                    // width pads, and a debug hole
                    // quotes. Ignoring the spec
                    // folded a key the paint never
                    // names, and the real one passed.
                    match apply_format_spec(&value, spec) {
                        Some(value) => folded.push_str(&value),
                        None => {
                            return Err(format!("a format key spec the guard cannot fold: {spec}"));
                        }
                    }
                }
                None => return Ok(KeyEval::Format(template.to_owned())),
            }
            rest = &after[close + 1..];
        }
    }

    fn collect_string_literals(expr: &syn::Expr, out: &mut Vec<String>) {
        struct Collector<'a>(&'a mut Vec<String>);
        impl<'ast> syn::visit::Visit<'ast> for Collector<'_> {
            fn visit_lit_str(&mut self, lit: &'ast syn::LitStr) {
                self.0.push(lit.value());
            }
            fn visit_lit_byte_str(&mut self, lit: &'ast syn::LitByteStr) {
                self.0.push(String::from_utf8_lossy(&lit.value()).into_owned());
            }
            fn visit_expr_macro(&mut self, mac: &'ast syn::ExprMacro) {
                fn scan(tokens: &proc_macro2::TokenStream, out: &mut Vec<String>) {
                    for tree in tokens.clone() {
                        match tree {
                            proc_macro2::TokenTree::Group(group) => scan(&group.stream(), out),
                            tree => {
                                if let Some(literal) = token_string_literal(&tree) {
                                    out.push(literal);
                                }
                            }
                        }
                    }
                }
                scan(&mac.mac.tokens, self.0);
            }
        }
        syn::visit::visit_expr(&mut Collector(out), expr);
    }

    fn collect_breaks(block: &syn::Block, out: &mut Vec<syn::Expr>) {
        struct Collector<'a>(&'a mut Vec<syn::Expr>);
        impl<'ast> syn::visit::Visit<'ast> for Collector<'_> {
            fn visit_expr_break(&mut self, brk: &'ast syn::ExprBreak) {
                if let Some(expr) = &brk.expr {
                    self.0.push((**expr).clone());
                }
            }
            fn visit_item_fn(&mut self, _item: &'ast syn::ItemFn) {}
            fn visit_expr_closure(&mut self, _closure: &'ast syn::ExprClosure) {}
            fn visit_expr_loop(&mut self, _loop_expr: &'ast syn::ExprLoop) {}
            fn visit_expr_while(&mut self, _while_expr: &'ast syn::ExprWhile) {}
            fn visit_expr_for_loop(&mut self, _for_loop: &'ast syn::ExprForLoop) {}
        }
        syn::visit::visit_block(&mut Collector(out), block);
    }

    fn collect_returns(block: &syn::Block, out: &mut Vec<syn::Expr>) {
        struct Collector<'a>(&'a mut Vec<syn::Expr>);
        impl<'ast> syn::visit::Visit<'ast> for Collector<'_> {
            fn visit_expr_return(&mut self, ret: &'ast syn::ExprReturn) {
                if let Some(expr) = &ret.expr {
                    self.0.push((**expr).clone());
                }
            }
            fn visit_item_fn(&mut self, _item: &'ast syn::ItemFn) {}
            fn visit_expr_closure(&mut self, _closure: &'ast syn::ExprClosure) {}
        }
        syn::visit::visit_block(&mut Collector(out), block);
        if let Some(syn::Stmt::Expr(expr, None)) = block.stmts.last() {
            out.push(expr.clone());
        }
    }

    impl<'ast> syn::visit::Visit<'ast> for Walker<'_> {
        fn visit_item(&mut self, item: &'ast syn::Item) {
            if cfg_test_only(item_attrs(item)) {
                return;
            }
            syn::visit::visit_item(self, item);
        }

        fn visit_item_enum(&mut self, item: &'ast syn::ItemEnum) {
            if !cfg_test_only(&item.attrs) {
                syn::visit::visit_item_enum(self, item);
            }
        }

        fn visit_item_struct(&mut self, item: &'ast syn::ItemStruct) {
            if !cfg_test_only(&item.attrs) {
                syn::visit::visit_item_struct(self, item);
            }
        }

        fn visit_item_union(&mut self, item: &'ast syn::ItemUnion) {
            if !cfg_test_only(&item.attrs) {
                syn::visit::visit_item_union(self, item);
            }
        }

        fn visit_item_type(&mut self, item: &'ast syn::ItemType) {
            if !cfg_test_only(&item.attrs) {
                syn::visit::visit_item_type(self, item);
            }
        }

        fn visit_item_trait_alias(&mut self, item: &'ast syn::ItemTraitAlias) {
            if !cfg_test_only(&item.attrs) {
                syn::visit::visit_item_trait_alias(self, item);
            }
        }

        fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
            if !cfg_test_only(&item.attrs) {
                syn::visit::visit_item_use(self, item);
            }
        }

        fn visit_item_extern_crate(&mut self, item: &'ast syn::ItemExternCrate) {
            if !cfg_test_only(&item.attrs) {
                syn::visit::visit_item_extern_crate(self, item);
            }
        }

        fn visit_item_foreign_mod(&mut self, item: &'ast syn::ItemForeignMod) {
            if !cfg_test_only(&item.attrs) {
                syn::visit::visit_item_foreign_mod(self, item);
            }
        }

        fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
            if cfg_test_only(&item.attrs) {
                return;
            }
            self.module.push(ident_name(&item.ident));
            if let Some((_, items)) = &item.content {
                for item in items {
                    syn::visit::visit_item(self, item);
                }
            }
            self.module.pop();
        }

        fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
            if cfg_test_only(&item.attrs) {
                return;
            }
            let type_name = type_names(&item.self_ty).0;
            self.self_types.push(type_name);
            syn::visit::visit_item_impl(self, item);
            self.self_types.pop();
        }

        fn visit_item_trait(&mut self, item: &'ast syn::ItemTrait) {
            if cfg_test_only(&item.attrs) {
                return;
            }
            self.self_types.push(Some(ident_name(&item.ident)));
            syn::visit::visit_item_trait(self, item);
            self.self_types.pop();
        }

        fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
            if cfg_test_only(&item.attrs) {
                return;
            }
            self.barriers.push(self.env.len());
            self.env.push(HashMap::new());
            self.bind_inputs(&item.sig.inputs);
            syn::visit::visit_block(self, &item.block);
            self.env.pop();
            self.barriers.pop();
        }

        fn visit_impl_item_fn(&mut self, item: &'ast syn::ImplItemFn) {
            if cfg_test_only(&item.attrs) {
                return;
            }
            self.barriers.push(self.env.len());
            self.env.push(HashMap::new());
            self.bind_inputs(&item.sig.inputs);
            syn::visit::visit_block(self, &item.block);
            self.env.pop();
            self.barriers.pop();
        }

        fn visit_trait_item_fn(&mut self, item: &'ast syn::TraitItemFn) {
            if cfg_test_only(&item.attrs) {
                return;
            }
            if let Some(block) = &item.default {
                self.barriers.push(self.env.len());
                self.env.push(HashMap::new());
                self.bind_inputs(&item.sig.inputs);
                syn::visit::visit_block(self, block);
                self.env.pop();
                self.barriers.pop();
            }
        }

        fn visit_block(&mut self, block: &'ast syn::Block) {
            self.env.push(HashMap::new());
            for stmt in &block.stmts {
                syn::visit::visit_stmt(self, stmt);
            }
            self.env.pop();
        }

        fn visit_local(&mut self, local: &'ast syn::Local) {
            if let Some(init) = &local.init {
                // A mem::replace or mem::take bound
                // here carries the displaced value,
                // which the visit itself moves out of
                // the destination; classify it first.
                let displaced = match &*init.expr {
                    syn::Expr::Call(call) => match &*call.func {
                        syn::Expr::Path(path) => {
                            let segments = path_segments_expr(path);
                            matches!(segments.last().map(String::as_str), Some("replace" | "take"))
                                && self.is_mem_fn(
                                    &segments,
                                    segments.last().map(String::as_str).unwrap_or_default(),
                                )
                        }
                        _ => false,
                    },
                    _ => false,
                };
                // A mutating method bound here
                // (drain, splice, pop, take and kin)
                // classifies against the receiver
                // before the visit applies its
                // mutation, for the same reason.
                let mutating_init = {
                    struct Scan(bool);
                    impl<'ast> syn::visit::Visit<'ast> for Scan {
                        fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
                            if matches!(
                                ident_name(&call.method).as_str(),
                                "drain"
                                    | "splice"
                                    | "pop"
                                    | "remove"
                                    | "swap_remove"
                                    | "take"
                                    | "replace"
                                    | "split_off"
                                    | "recv"
                                    | "try_recv"
                            ) {
                                self.0 = true;
                            }
                            syn::visit::visit_expr_method_call(self, call);
                        }
                    }
                    let mut scan = Scan(false);
                    syn::visit::visit_expr(&mut scan, &init.expr);
                    scan.0
                };
                let pre_bound = if (displaced || mutating_init) && !self.flow_mode {
                    Some(self.classify_binding(&init.expr))
                } else {
                    None
                };
                syn::visit::visit_expr(self, &init.expr);
                if let Some((_, diverge)) = &init.diverge {
                    syn::visit::visit_expr(self, diverge);
                }
                if self.flow_mode {
                    if let Some(param) = self.param_references(&init.expr).first() {
                        fn pat_idents(pat: &syn::Pat, out: &mut Vec<String>) {
                            match pat {
                                syn::Pat::Ident(pat) => out.push(ident_name(&pat.ident)),
                                syn::Pat::Tuple(tuple) => {
                                    for pat in &tuple.elems {
                                        pat_idents(pat, out);
                                    }
                                }
                                syn::Pat::TupleStruct(tuple) => {
                                    for pat in &tuple.elems {
                                        pat_idents(pat, out);
                                    }
                                }
                                syn::Pat::Type(typed) => pat_idents(&typed.pat, out),
                                syn::Pat::Reference(reference) => pat_idents(&reference.pat, out),
                                _ => {}
                            }
                        }
                        let mut names = Vec::new();
                        pat_idents(&local.pat, &mut names);
                        for name in names {
                            self.alias_params.insert(name, *param);
                        }
                    }
                }
                if !self.flow_mode {
                    let bound = pre_bound.unwrap_or_else(|| self.classify_binding(&init.expr));
                    self.record_channel_pair(&local.pat, &init.expr);
                    self.bind_pattern(&local.pat, bound);
                }
            }
        }

        fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
            if cfg_test_only(&item.attrs) {
                return;
            }
            syn::visit::visit_expr(self, &item.expr);
            let bound = self.classify(&item.expr);
            self.bind(ident_name(&item.ident), bound);
        }

        fn visit_item_static(&mut self, item: &'ast syn::ItemStatic) {
            if cfg_test_only(&item.attrs) {
                return;
            }
            syn::visit::visit_expr(self, &item.expr);
            let bound = self.classify(&item.expr);
            self.bind(ident_name(&item.ident), bound);
        }

        fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
            let args: Vec<syn::Expr> = call.args.iter().cloned().collect();
            self.process_call(&call.func, &args);
            syn::visit::visit_expr(self, &call.func);
            for arg in &call.args {
                syn::visit::visit_expr(self, arg);
            }
            if self.flow_mode {
                // mem::replace(&mut k, param) aliases k
                // to the parameter for wrapper flow.
                if let syn::Expr::Path(path) = &*call.func {
                    let segments = path_segments_expr(path);
                    if segments.last().map(String::as_str) == Some("replace")
                        && self.is_mem_fn(&segments, "replace")
                        && call.args.len() == 2
                    {
                        fn dest_name(expr: &syn::Expr) -> Option<String> {
                            match expr {
                                syn::Expr::Path(path) => {
                                    let segments = path_segments_expr(path);
                                    if segments.len() == 1 {
                                        Some(segments[0].clone())
                                    } else {
                                        None
                                    }
                                }
                                syn::Expr::Reference(inner) => dest_name(&inner.expr),
                                syn::Expr::Paren(inner) => dest_name(&inner.expr),
                                _ => None,
                            }
                        }
                        if let (Some(name), Some(param)) = (
                            dest_name(&call.args[0]),
                            self.param_references(&call.args[1]).first().copied(),
                        ) {
                            self.alias_params.insert(name, param);
                        }
                    }
                }
            } else {
                self.apply_mutation(&syn::Expr::Call(call.clone()));
            }
        }

        fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
            self.process_method(call);
            syn::visit::visit_expr(self, &call.receiver);
            // A closure parameter carries what the
            // combinator passes it: an iterator element
            // (merged over every static element), an
            // option or container inner value, or a
            // thread_local static's value, so
            // `["call.admit"].iter().map(|k| t(k, l))`
            // and `K.with(|k| t(k.get(), l))` fold.
            let method = ident_name(&call.method);
            let closure_bound = matches!(
                method.as_str(),
                "map"
                    | "filter"
                    | "filter_map"
                    | "flat_map"
                    | "for_each"
                    | "find"
                    | "position"
                    | "any"
                    | "all"
                    | "inspect"
                    | "take_while"
                    | "skip_while"
                    | "and_then"
                    | "or_else"
                    | "unwrap_or_else"
                    | "with"
                    | "with_borrow"
                    | "try_with"
                    | "fold"
                    | "reduce"
                    | "scan"
            );
            for arg in &call.args {
                if closure_bound {
                    if let syn::Expr::Closure(closure) = arg {
                        let receiver = if !self.may_carry_static(&call.receiver) {
                            Bound {
                                keys: Some(KeyEval::Runtime),
                                elem_type: self
                                    .cheap_elem_type(&call.receiver)
                                    .or_else(|| self.cheap_receiver_type(&call.receiver)),
                                ..Bound::default()
                            }
                        } else {
                            self.classify(&call.receiver)
                        };
                        // A for_each building a key
                        // element by element applies
                        // sequentially, like the for
                        // loop form.
                        let sequential = if method == "for_each" && !self.flow_mode {
                            match (&receiver.elems, closure.inputs.first()) {
                                (Some(elems), Some(pat)) => {
                                    let body = syn::Block {
                                        brace_token: Default::default(),
                                        stmts: vec![syn::Stmt::Expr(
                                            (*closure.body).clone(),
                                            Some(Default::default()),
                                        )],
                                    };
                                    self.apply_loop_pushes(pat, elems, &body)
                                }
                                _ => None,
                            }
                        } else {
                            None
                        };
                        let bound = if method == "with" || method == "try_with" {
                            receiver.clone()
                        } else {
                            Self::element_bound(&receiver)
                        };
                        self.env.push(HashMap::new());
                        for (index, pat) in closure.inputs.iter().enumerate() {
                            // An accumulator closure
                            // takes the initial value or
                            // state first and the element
                            // second; both carry taint.
                            let bound = if matches!(method.as_str(), "fold" | "scan") && index == 0
                            {
                                match call.args.first() {
                                    Some(init) => {
                                        let init = self.classify_binding(init);
                                        merge_bounds(vec![init, bound.clone()])
                                    }
                                    None => bound.clone(),
                                }
                            } else if index == 0
                                || (matches!(method.as_str(), "fold" | "reduce" | "scan")
                                    && index == 1)
                            {
                                bound.clone()
                            } else {
                                Bound { keys: Some(KeyEval::Runtime), ..Bound::default() }
                            };
                            self.bind_pattern(pat, bound);
                        }
                        let saved = std::mem::replace(&mut self.suppress_loop_push, sequential);
                        syn::visit::visit_expr(self, &closure.body);
                        self.suppress_loop_push = saved;
                        self.env.pop();
                        continue;
                    }
                }
                syn::visit::visit_expr(self, arg);
            }
            if !self.flow_mode {
                self.apply_mutation(&syn::Expr::MethodCall(call.clone()));
            }
        }

        fn visit_expr_match(&mut self, branch: &'ast syn::ExprMatch) {
            syn::visit::visit_expr(self, &branch.expr);
            let scrutinee = self.classify_binding(&branch.expr);
            for arm in &branch.arms {
                self.env.push(HashMap::new());
                self.bind_pattern(&arm.pat, scrutinee.clone());
                if let Some((_, guard)) = &arm.guard {
                    syn::visit::visit_expr(self, guard);
                }
                syn::visit::visit_expr(self, &arm.body);
                self.env.pop();
            }
        }

        fn visit_expr_while(&mut self, loop_expr: &'ast syn::ExprWhile) {
            syn::visit::visit_expr(self, &loop_expr.cond);
            self.env.push(HashMap::new());
            if let syn::Expr::Let(let_expr) = &*loop_expr.cond {
                let bound = self.classify(&let_expr.expr);
                self.bind_pattern(&let_expr.pat, bound);
            }
            syn::visit::visit_block(self, &loop_expr.body);
            self.env.pop();
        }

        fn visit_expr_binary(&mut self, binary: &'ast syn::ExprBinary) {
            syn::visit::visit_expr(self, &binary.left);
            syn::visit::visit_expr(self, &binary.right);
            if !self.flow_mode && matches!(binary.op, syn::BinOp::AddAssign(_)) {
                self.apply_mutation(&syn::Expr::Binary(binary.clone()));
            }
        }

        fn visit_expr_macro(&mut self, mac: &'ast syn::ExprMacro) {
            self.process_macro(&mac.mac);
            if !self.flow_mode {
                self.apply_mutation(&syn::Expr::Macro(mac.clone()));
            }
        }

        fn visit_stmt_macro(&mut self, mac: &'ast syn::StmtMacro) {
            self.process_macro(&mac.mac);
            if !self.flow_mode {
                self.apply_mutation(&syn::Expr::Macro(syn::ExprMacro {
                    attrs: mac.attrs.clone(),
                    mac: mac.mac.clone(),
                }));
            }
        }

        fn visit_item_macro(&mut self, item: &'ast syn::ItemMacro) {
            if cfg_test_only(&item.attrs) {
                return;
            }
            if item.mac.path.is_ident("macro_rules") {
                if let Some(ident) = &item.ident {
                    if !self.flow_mode {
                        if let Some(definition) = self.guard.macros.get(&ident_name(ident)) {
                            if definition.declares_module {
                                self.errors.push(format!(
                                    "{}: macro {ident}! declares a module the guard cannot scan",
                                    self.file
                                ));
                            }
                            for (owner, key) in definition.literal_keys.clone() {
                                self.keys.push((self.file.clone(), owner, key));
                            }
                        }
                    }
                }
                return;
            }
            self.process_macro(&item.mac);
        }

        fn visit_expr_assign(&mut self, assign: &'ast syn::ExprAssign) {
            syn::visit::visit_expr(self, &assign.right);
            syn::visit::visit_expr(self, &assign.left);
            if self.flow_mode {
                if let syn::Expr::Path(path) = &*assign.left {
                    let segments = path_segments_expr(path);
                    if segments.len() == 1 {
                        if let Some(param) = self.param_references(&assign.right).first() {
                            self.alias_params.insert(segments[0].clone(), *param);
                        }
                    }
                }
                return;
            }
            self.apply_mutation(&syn::Expr::Assign(assign.clone()));
        }

        fn visit_expr_for_loop(&mut self, loop_expr: &'ast syn::ExprForLoop) {
            syn::visit::visit_expr(self, &loop_expr.expr);
            let bound = self.classify_binding(&loop_expr.expr);
            let sequential = match &bound.elems {
                Some(elems) if !self.flow_mode => {
                    self.apply_loop_pushes(&loop_expr.pat, elems, &loop_expr.body)
                }
                _ => None,
            };
            let element = Self::element_bound(&bound);
            self.env.push(HashMap::new());
            self.bind_pattern(&loop_expr.pat, element);
            let saved = std::mem::replace(&mut self.suppress_loop_push, sequential);
            syn::visit::visit_block(self, &loop_expr.body);
            self.suppress_loop_push = saved;
            self.env.pop();
        }

        fn visit_expr_closure(&mut self, closure: &'ast syn::ExprClosure) {
            self.env.push(HashMap::new());
            for pat in &closure.inputs {
                self.bind_pattern(pat, Bound { keys: Some(KeyEval::Runtime), ..Bound::default() });
            }
            syn::visit::visit_expr(self, &closure.body);
            self.env.pop();
        }

        fn visit_expr_let(&mut self, let_expr: &'ast syn::ExprLet) {
            syn::visit::visit_expr(self, &let_expr.expr);
            let bound = self.classify_binding(&let_expr.expr);
            self.bind_pattern(&let_expr.pat, bound);
        }
    }

    impl<'a> Walker<'a> {
        fn walk_block(&mut self, block: &syn::Block) {
            syn::visit::visit_block(self, block);
        }

        fn bind_inputs(
            &mut self,
            inputs: &syn::punctuated::Punctuated<syn::FnArg, syn::Token![,]>,
        ) {
            for input in inputs {
                match input {
                    syn::FnArg::Receiver(_) => {
                        self.bind(
                            "self".to_owned(),
                            Bound {
                                keys: Some(KeyEval::Runtime),
                                type_name: self.self_types.last().cloned().flatten(),
                                ..Bound::default()
                            },
                        );
                    }
                    syn::FnArg::Typed(typed) => {
                        let (type_name, elem_type) = type_names(&typed.ty);
                        let inner = elem_type.as_ref().map(|elem| {
                            std::sync::Arc::new(Bound {
                                keys: Some(KeyEval::Runtime),
                                type_name: Some(elem.clone()),
                                ..Bound::default()
                            })
                        });
                        self.bind_pattern(
                            &typed.pat,
                            Bound {
                                keys: Some(KeyEval::Runtime),
                                type_name,
                                elem_type,
                                inner,
                                ..Bound::default()
                            },
                        );
                    }
                }
            }
        }
    }

    /// The files one source declares into the crate,
    /// resolved the way the compiler resolves them: a
    /// plain submodule under its module directory, a
    /// `#[path]` or `include!` target against the
    /// directory of the file carrying the declaration.
    /// A dynamic include or a `cfg_attr` path is an
    /// error: generated or conditionally redirected
    /// code must not compile unscanned.
    fn declared_files_ast(file: &str, parsed: &syn::File) -> Result<Vec<String>, String> {
        fn join(dir: &str, path: &str) -> String {
            let mut parts: Vec<&str> = Vec::new();
            for part in dir.split('/').chain(path.split('/')) {
                match part {
                    "" | "." => {}
                    ".." => {
                        parts.pop();
                    }
                    part => parts.push(part),
                }
            }
            parts.join("/")
        }
        fn path_attribute(attrs: &[syn::Attribute]) -> Result<Option<String>, String> {
            let mut found = None;
            for attr in attrs {
                if attr.path().is_ident("path") {
                    if let syn::Meta::NameValue(meta) = &attr.meta {
                        if let syn::Expr::Lit(lit) = &meta.value {
                            if let syn::Lit::Str(value) = &lit.lit {
                                found = Some(value.value());
                                continue;
                            }
                        }
                    }
                    return Err("a #[path] attribute without a literal path".into());
                }
                if attr.path().is_ident("cfg_attr") {
                    if let syn::Meta::List(list) = &attr.meta {
                        let tokens = list.tokens.to_string();
                        if tokens
                            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                            .any(|word| word == "path")
                        {
                            return Err("a cfg_attr path redirects a module unscanned".into());
                        }
                    }
                }
            }
            Ok(found)
        }
        fn walk_items(
            file_dir: &str,
            module_dir: &str,
            items: &[syn::Item],
            found: &mut Vec<String>,
        ) -> Result<(), String> {
            for item in items {
                match item {
                    syn::Item::Mod(module) => {
                        let declared = path_attribute(&module.attrs)?;
                        match &module.content {
                            Some((_, inner)) => {
                                let child_dir = match declared {
                                    Some(path) => join(file_dir, &path),
                                    None => join(module_dir, &ident_name(&module.ident)),
                                };
                                walk_items(file_dir, &child_dir, inner, found)?;
                            }
                            None => {
                                let path = match declared {
                                    Some(path) => join(file_dir, &path),
                                    None => join(
                                        module_dir,
                                        &format!("{}.rs", ident_name(&module.ident)),
                                    ),
                                };
                                found.push(path);
                            }
                        }
                    }
                    syn::Item::Macro(item) => {
                        check_include(&item.mac, file_dir, found)?;
                    }
                    syn::Item::Fn(item) => {
                        walk_block(file_dir, &item.block, found)?;
                    }
                    syn::Item::Impl(item) => {
                        for impl_item in &item.items {
                            if let syn::ImplItem::Fn(method) = impl_item {
                                walk_block(file_dir, &method.block, found)?;
                            }
                        }
                    }
                    syn::Item::Trait(item) => {
                        for trait_item in &item.items {
                            if let syn::TraitItem::Fn(method) = trait_item {
                                if let Some(block) = &method.default {
                                    walk_block(file_dir, block, found)?;
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(())
        }
        fn walk_block(
            file_dir: &str,
            block: &syn::Block,
            found: &mut Vec<String>,
        ) -> Result<(), String> {
            struct IncludeScan<'a> {
                file_dir: &'a str,
                found: &'a mut Vec<String>,
                error: Option<String>,
            }
            impl<'ast> syn::visit::Visit<'ast> for IncludeScan<'_> {
                fn visit_expr_macro(&mut self, mac: &'ast syn::ExprMacro) {
                    if let Err(error) = check_include(&mac.mac, self.file_dir, self.found) {
                        self.error = Some(error);
                    }
                }
                fn visit_stmt_macro(&mut self, mac: &'ast syn::StmtMacro) {
                    if let Err(error) = check_include(&mac.mac, self.file_dir, self.found) {
                        self.error = Some(error);
                    }
                }
                fn visit_item_macro(&mut self, item: &'ast syn::ItemMacro) {
                    if !item.mac.path.is_ident("macro_rules") {
                        if let Err(error) = check_include(&item.mac, self.file_dir, self.found) {
                            self.error = Some(error);
                        }
                    }
                }
                fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
                    // A module declared inside a body
                    // still declares its file.
                    if item.content.is_none() {
                        match path_attribute(&item.attrs) {
                            Ok(Some(path)) => {
                                self.found.push(join(self.file_dir, &path));
                            }
                            Ok(None) => {
                                self.found.push(join(self.file_dir, &format!("{}.rs", item.ident)));
                            }
                            Err(error) => self.error = Some(error),
                        }
                    }
                }
            }
            let mut scan = IncludeScan { file_dir, found, error: None };
            syn::visit::visit_block(&mut scan, block);
            match scan.error {
                Some(error) => Err(error),
                None => Ok(()),
            }
        }
        fn check_include(
            mac: &syn::Macro,
            file_dir: &str,
            found: &mut Vec<String>,
        ) -> Result<(), String> {
            let name = mac
                .path
                .segments
                .last()
                .map(|segment| ident_name(&segment.ident))
                .unwrap_or_default();
            if name != "include" {
                return Ok(());
            }
            let trees: Vec<proc_macro2::TokenTree> = mac.tokens.clone().into_iter().collect();
            match trees.as_slice() {
                [tree] => match token_string_literal(tree) {
                    Some(path) => {
                        found.push(join(file_dir, &path));
                        Ok(())
                    }
                    None => Err("a dynamic include! target compiles unscanned".into()),
                },
                _ => Err("a dynamic include! target compiles unscanned".into()),
            }
        }
        let parent = file.rsplit_once('/').map_or("", |(dir, _)| dir);
        let stem = file.rsplit('/').next().unwrap_or(file).strip_suffix(".rs").unwrap_or(file);
        let module_dir = if matches!(stem, "lib" | "main" | "mod") {
            parent.to_owned()
        } else {
            join(parent, stem)
        };
        let mut found = Vec::new();
        walk_items(parent, &module_dir, &parsed.items, &mut found)?;
        // An include! can also stand in a const or
        // static initializer, outside the item walk
        // above; scan the whole file for it and dedup.
        struct WholeFile<'a> {
            file_dir: &'a str,
            found: &'a mut Vec<String>,
            error: Option<String>,
        }
        impl<'ast> syn::visit::Visit<'ast> for WholeFile<'_> {
            fn visit_expr_macro(&mut self, mac: &'ast syn::ExprMacro) {
                if let Err(error) = check_include(&mac.mac, self.file_dir, self.found) {
                    self.error = Some(error);
                }
            }
            fn visit_stmt_macro(&mut self, mac: &'ast syn::StmtMacro) {
                if let Err(error) = check_include(&mac.mac, self.file_dir, self.found) {
                    self.error = Some(error);
                }
            }
            fn visit_item_macro(&mut self, item: &'ast syn::ItemMacro) {
                if !item.mac.path.is_ident("macro_rules") {
                    if let Err(error) = check_include(&item.mac, self.file_dir, self.found) {
                        self.error = Some(error);
                    }
                }
            }
        }
        let mut whole = WholeFile { file_dir: parent, found: &mut found, error: None };
        syn::visit::visit_file(&mut whole, parsed);
        if let Some(error) = whole.error {
            return Err(error);
        }
        found.sort();
        found.dedup();
        Ok(found)
    }

    /// The manifest surface the guard stands on: target
    /// discovery off, exactly the one binary target, no
    /// build script declared. An explicit extra target
    /// or a build key fails here until the guard scans
    /// what it compiles, in whatever TOML spelling.
    fn check_manifest(manifest: &str) -> Result<(), String> {
        // Parsed as TOML, never text-matched: a spaced
        // `[[ bin ]]`, a quoted `"build"` key, a dotted
        // `package.build` and a quoted `["package"]`
        // table are the same manifest to Cargo, so they
        // are the same manifest here.
        let parsed: toml::Value =
            manifest.parse().map_err(|error| format!("the manifest does not parse: {error}"))?;
        let table = parsed.as_table().ok_or_else(|| "the manifest is not a table".to_owned())?;
        // The dependency and workspace surface is
        // pinned with the target surface. A workspace
        // table here would detach this crate and
        // compile member crates the guard never
        // scans; a patch or replace table swaps a
        // dependency's source for unscanned code,
        // which a proc-macro dependency turns into
        // generated lookup code in this crate; a
        // build-dependencies table only serves a
        // build script, which stands rejected above
        // and absent on disk, so it has no standing
        // use here. Path dependencies are the seven
        // workspace crates this manifest already
        // names: they compile unscanned, but the
        // dependency direction forbids them naming
        // this crate's lookup (a cycle), and none is
        // a proc-macro crate. A new path or git
        // dependency fails here until it joins the
        // list on purpose with that checked.
        if table.contains_key("workspace") {
            return Err("a workspace table detaches the crate unscanned".into());
        }
        for table_name in ["patch", "replace"] {
            if table.contains_key(table_name) {
                return Err(format!("a [{table_name}] table swaps in unscanned source"));
            }
        }
        // Every other top-level table stands named:
        // a profile, a metadata table or any table
        // this pin does not read fails here until it
        // joins the list on purpose, so no manifest
        // surface compiles or redirects unscanned
        // by standing outside the checks below.
        for key in table.keys() {
            if !matches!(
                key.as_str(),
                "package"
                    | "bin"
                    | "lints"
                    | "features"
                    | "dependencies"
                    | "dev-dependencies"
                    | "target"
            ) {
                return Err(format!("an unpinned [{key}] table stands in the manifest"));
            }
        }
        // The feature set stands exact: a feature
        // enabling a path dependency's own feature,
        // or a dependency this pin has not read,
        // changes what compiles unscanned.
        if let Some(features) = table.get("features").and_then(toml::Value::as_table) {
            const FEATURES: [(&str, &[&str]); 4] = [
                ("default", &[]),
                ("archive", &["dep:store"]),
                ("headless-shots", &["gpui/test-support", "dep:gpui_wgpu"]),
                ("whatsapp", &["backend/whatsapp", "archive"]),
            ];
            if features.len() != FEATURES.len() {
                return Err("the feature set drifted from the pinned set".into());
            }
            for (name, values) in FEATURES {
                let standing: Vec<&str> = features
                    .get(name)
                    .and_then(toml::Value::as_array)
                    .map(|values| values.iter().filter_map(toml::Value::as_str).collect())
                    .unwrap_or_default();
                if standing != values {
                    return Err(format!("the {name} feature drifted from its pinned value"));
                }
            }
        }
        fn check_dependency_table(
            table: &toml::map::Map<String, toml::Value>,
            section: &str,
        ) -> Result<(), String> {
            // The path is pinned per name, not the
            // name alone: core at another path is a
            // different crate wearing a pinned name,
            // and it compiles unscanned with the
            // direction and proc-macro checks this
            // guard stands on never run against it.
            // A workspace dependency defers its
            // definition to the root manifest, which
            // check_root_manifest pins; it still
            // stands rejected here, so the one
            // definition this guard reads is the
            // one in this manifest. A renamed
            // package stands only where the rename
            // is the standing one, and a registry
            // or unknown spec key can swap the
            // source the name resolves to.
            const PATH_DEPENDENCIES: [(&str, &str); 7] = [
                ("core", "../core"),
                ("camera", "../camera"),
                ("video", "../video"),
                ("passkey", "../passkey"),
                ("spell", "../spell"),
                ("backend", "../backend"),
                ("store", "../store"),
            ];
            const RENAMED: [(&str, &str); 3] = [
                ("gpui", "gpui-ce"),
                ("gpui_platform", "gpui_ce_platform"),
                ("gpui_wgpu", "gpui_ce_wgpu"),
            ];
            for (name, spec) in table {
                let Some(spec) = spec.as_table() else {
                    continue;
                };
                for key in spec.keys() {
                    if !matches!(
                        key.as_str(),
                        "version"
                            | "path"
                            | "package"
                            | "features"
                            | "default-features"
                            | "optional"
                    ) {
                        return Err(format!(
                            "a dependency {name} in [{section}] carries the unpinned spec key {key}"
                        ));
                    }
                }
                if let Some(package) = spec.get("package").and_then(toml::Value::as_str) {
                    let standing =
                        RENAMED.iter().any(|(renamed, real)| *renamed == name && *real == package);
                    if !standing && package != name {
                        return Err(format!(
                            "a dependency {name} in [{section}] renames the package {package} unscanned"
                        ));
                    }
                }
                if let Some(path) = spec.get("path") {
                    let path = path.as_str().unwrap_or("");
                    match PATH_DEPENDENCIES.iter().find(|(pinned, _)| *pinned == name) {
                        Some((_, pinned)) if path == *pinned => {}
                        Some((_, pinned)) => {
                            return Err(format!(
                                "a path dependency {name} in [{section}] stands at {path}, not the pinned {pinned}"
                            ));
                        }
                        None => {
                            return Err(format!(
                                "a path dependency {name} in [{section}] stands outside the pinned set"
                            ));
                        }
                    }
                }
            }
            Ok(())
        }
        for section in ["dependencies", "dev-dependencies"] {
            if let Some(deps) = table.get(section).and_then(toml::Value::as_table) {
                check_dependency_table(deps, section)?;
            }
        }
        if table.contains_key("build-dependencies") {
            return Err("a build-dependencies table stands without a build script".into());
        }
        if let Some(targets) = table.get("target").and_then(toml::Value::as_table) {
            for (target, value) in targets {
                let Some(value) = value.as_table() else {
                    continue;
                };
                if value.contains_key("build-dependencies") {
                    return Err(format!(
                        "a build-dependencies table for {target} stands without a build script"
                    ));
                }
                for section in ["dependencies", "dev-dependencies"] {
                    if let Some(deps) = value.get(section).and_then(toml::Value::as_table) {
                        check_dependency_table(deps, section)?;
                    }
                }
            }
        }
        for target in ["lib", "example", "test", "bench"] {
            if table.contains_key(target) {
                return Err(format!("an unscanned [{target}] target stands"));
            }
        }
        let package = table
            .get("package")
            .and_then(toml::Value::as_table)
            .ok_or_else(|| "the manifest names no [package]".to_owned())?;
        for key in package.keys() {
            if !matches!(
                key.as_str(),
                "name"
                    | "version"
                    | "publish"
                    | "description"
                    | "edition"
                    | "rust-version"
                    | "license"
                    | "authors"
                    | "repository"
                    | "autobins"
                    | "autoexamples"
                    | "autotests"
                    | "autobenches"
                    | "build"
                    | "links"
            ) {
                return Err(format!("an unpinned package key {key} stands in the manifest"));
            }
        }
        match package.get("build") {
            None => {}
            Some(toml::Value::Boolean(false)) => {}
            Some(_) => return Err("a build script stands declared".into()),
        }
        if package.contains_key("links") {
            return Err("a links build script stands declared".into());
        }
        for discovery in ["autobins", "autoexamples", "autotests", "autobenches"] {
            match package.get(discovery) {
                Some(toml::Value::Boolean(false)) => {}
                _ => return Err("target discovery is not fully off".into()),
            }
        }
        let bins = table
            .get("bin")
            .and_then(toml::Value::as_array)
            .ok_or_else(|| "the binary target set drifted: no [[bin]]".to_owned())?;
        if bins.len() != 1 {
            return Err(format!("the binary target set drifted: {} bins", bins.len()));
        }
        let bin =
            bins[0].as_table().ok_or_else(|| "the binary target is not a table".to_owned())?;
        for key in bin.keys() {
            if !matches!(key.as_str(), "name" | "path") {
                return Err(format!("an unpinned binary target key {key} stands"));
            }
        }
        let bin_path = bin.get("path").and_then(toml::Value::as_str).unwrap_or("");
        if bin_path != "src/main.rs" {
            return Err(format!("the binary target set drifted: 1 bin, path {bin_path}"));
        }
        Ok(())
    }

    /// The workspace root manifest the crate
    /// manifest defers to: no patch or replace
    /// table swapping a dependency source, and
    /// the workspace dependencies pinned to the
    /// registry versions they name today, with
    /// no path or git definition a workspace
    /// dependency in the crate could inherit.
    fn check_root_manifest(manifest: &str) -> Result<(), String> {
        let parsed: toml::Value = manifest
            .parse()
            .map_err(|error| format!("the root manifest does not parse: {error}"))?;
        let table =
            parsed.as_table().ok_or_else(|| "the root manifest is not a table".to_owned())?;
        for table_name in ["patch", "replace"] {
            if table.contains_key(table_name) {
                return Err(format!("a root [{table_name}] table swaps in unscanned source"));
            }
        }
        // Every root table stands named, as in the
        // crate manifest: a table this pin does not
        // read fails here until it joins on purpose.
        for key in table.keys() {
            if !matches!(key.as_str(), "workspace" | "profile") {
                return Err(format!("an unpinned root [{key}] table stands"));
            }
        }
        // The one profile stands release codegen
        // only: a build-override, or any profile key
        // beyond the standing codegen set, changes
        // how dependencies and build scripts compile
        // unscanned.
        if let Some(profile) = table.get("profile").and_then(toml::Value::as_table) {
            for (name, value) in profile {
                if name != "release" {
                    return Err(format!("an unpinned root profile {name} stands"));
                }
                if let Some(value) = value.as_table() {
                    for key in value.keys() {
                        if !matches!(
                            key.as_str(),
                            "opt-level" | "lto" | "codegen-units" | "strip" | "package"
                        ) {
                            return Err(format!("an unpinned root profile key {key} stands"));
                        }
                    }
                    if let Some(packages) = value.get("package").and_then(toml::Value::as_table) {
                        for (package, value) in packages {
                            if let Some(value) = value.as_table() {
                                for key in value.keys() {
                                    if !matches!(key.as_str(), "opt-level" | "strip") {
                                        return Err(format!(
                                            "an unpinned root profile key {key} for {package} stands"
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let workspace = table
            .get("workspace")
            .and_then(toml::Value::as_table)
            .ok_or_else(|| "the root manifest names no [workspace]".to_owned())?;
        for key in workspace.keys() {
            if !matches!(
                key.as_str(),
                "resolver" | "members" | "default-members" | "package" | "dependencies" | "lints"
            ) {
                return Err(format!("an unpinned root workspace key {key} stands"));
            }
        }
        // The member set stands exact when named: a
        // new member, or a default member change,
        // changes what a plain cargo build compiles
        // beside this crate unscanned.
        const MEMBERS: [&str; 12] = [
            "crates/core",
            "crates/backend",
            "crates/camera",
            "crates/video",
            "crates/passkey",
            "crates/spell",
            "crates/macos-url",
            "crates/store",
            "crates/ui-kit",
            "crates/app",
            "crates/features/stickers",
            "crates/gpui",
        ];
        for (key, standing) in [("members", &MEMBERS[..]), ("default-members", &MEMBERS[..11])] {
            if let Some(values) = workspace.get(key) {
                let values: Vec<&str> = values
                    .as_array()
                    .map(|values| values.iter().filter_map(toml::Value::as_str).collect())
                    .unwrap_or_default();
                if values != standing {
                    return Err(format!("the root workspace {key} drifted from the pinned set"));
                }
            }
        }
        if let Some(package) = workspace.get("package").and_then(toml::Value::as_table) {
            for key in package.keys() {
                if !matches!(
                    key.as_str(),
                    "edition" | "version" | "rust-version" | "license" | "authors" | "repository"
                ) {
                    return Err(format!("an unpinned root workspace package key {key} stands"));
                }
            }
        }
        if let Some(lints) = workspace.get("lints").and_then(toml::Value::as_table) {
            for key in lints.keys() {
                if !matches!(key.as_str(), "rust" | "clippy") {
                    return Err(format!("an unpinned root workspace lints key {key} stands"));
                }
            }
        }
        if let Some(deps) = workspace.get("dependencies").and_then(toml::Value::as_table) {
            // The standing registry definitions, with
            // their feature sets exact: a feature
            // change on a proc-macro dependency
            // changes the code it generates unscanned.
            const DEPENDENCIES: [(&str, &[&str]); 3] =
                [("serde", &["derive"]), ("toml", &[]), ("serde_json", &[])];
            for (name, spec) in deps {
                let Some((_, features)) = DEPENDENCIES.iter().find(|(pinned, _)| *pinned == name)
                else {
                    return Err(format!(
                        "a root workspace dependency {name} stands outside the pinned set"
                    ));
                };
                if let Some(spec) = spec.as_table() {
                    for key in spec.keys() {
                        if !matches!(key.as_str(), "version" | "features" | "default-features") {
                            return Err(format!(
                                "a root workspace dependency {name} carries the unpinned spec key {key}"
                            ));
                        }
                    }
                    let standing: Vec<&str> = spec
                        .get("features")
                        .and_then(toml::Value::as_array)
                        .map(|values| values.iter().filter_map(toml::Value::as_str).collect())
                        .unwrap_or_default();
                    if standing != *features {
                        return Err(format!(
                            "a root workspace dependency {name} feature set drifted"
                        ));
                    }
                } else if !features.is_empty() {
                    return Err(format!("a root workspace dependency {name} feature set drifted"));
                }
            }
        }
        Ok(())
    }

    /// Every statically named key a lookup in `sources`
    /// names, with the file and the owner whose table
    /// that lookup searches, the runtime format
    /// templates, and the files the sources declare.
    fn ast_lookup_keys(sources: &[(&str, &str)]) -> Result<LookupKeys, String> {
        let guard = Guard::build(sources)?;
        let mut keys = Vec::new();
        let mut templates = Vec::new();
        let mut declared = Vec::new();
        let mut errors = Vec::new();
        // Files walk in parallel: each walker owns its
        // environment and the guard's caches are locked,
        // and results merge in source order, so the
        // enumeration is the same one the serial walk
        // produced, in a fraction of the wall time. The
        // synthetic guard sources stay serial.
        let walk_file = |file: &String, source: &String| {
            let parsed = syn::parse_file(source).expect("guard sources parse in build");
            let mut declared = Vec::new();
            let mut errors = Vec::new();
            match declared_files_ast(file, &parsed) {
                Ok(files) => declared.extend(files),
                Err(error) => errors.push(format!("{file}: {error}")),
            }
            let mut walker = Walker::new(&guard, file, module_of_file(file));
            for item in &parsed.items {
                syn::visit::visit_item(&mut walker, item);
            }
            errors.extend(walker.errors);
            (walker.keys, walker.templates, declared, errors)
        };
        let results: Vec<_> = if sources.len() > 10 {
            // Largest files first over a shared index:
            // static chunks left one thread walking
            // connect.rs while the rest idled. Results
            // merge in source order regardless.
            let threads = std::thread::available_parallelism()
                .map(|count| count.get())
                .unwrap_or(1)
                .min(16)
                .min(guard.files.len());
            let mut order: Vec<usize> = (0..guard.files.len()).collect();
            order.sort_by_key(|index| std::cmp::Reverse(guard.files[*index].1.len()));
            let next = std::sync::atomic::AtomicUsize::new(0);
            let slots: Vec<std::sync::Mutex<Option<_>>> =
                guard.files.iter().map(|_| std::sync::Mutex::new(None)).collect();
            std::thread::scope(|scope| {
                for _ in 0..threads {
                    // Classifying a deep builder chain
                    // recurses per level; the walk stands
                    // on a stack sized for it, not the
                    // test thread's.
                    std::thread::Builder::new()
                        .stack_size(64 << 20)
                        .spawn_scoped(scope, || loop {
                            let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            let Some(index) = order.get(at) else {
                                break;
                            };
                            let (file, parsed) = &guard.files[*index];
                            *slots[*index].lock().unwrap() = Some(walk_file(file, parsed));
                        })
                        .expect("guard walk thread spawns");
                }
            });
            slots.into_iter().map(|slot| slot.into_inner().unwrap().expect("walked")).collect()
        } else {
            std::thread::scope(|scope| {
                std::thread::Builder::new()
                    .stack_size(64 << 20)
                    .spawn_scoped(scope, || {
                        guard.files.iter().map(|(file, parsed)| walk_file(file, parsed)).collect()
                    })
                    .expect("guard walk thread spawns")
                    .join()
                    .expect("guard walk thread joins")
            })
        };
        for (file_keys, file_templates, file_declared, file_errors) in results {
            keys.extend(file_keys);
            templates.extend(file_templates);
            declared.extend(file_declared);
            errors.extend(file_errors);
        }
        if errors.is_empty() {
            Ok((keys, templates, declared))
        } else {
            Err(errors.join("\n"))
        }
    }

    /// Every GPUI source file, for the two lookup guards.
    /// The literal guard pins this list against the files
    /// the scanned sources declare.
    const SOURCES: &[(&str, &str)] = &[
        ("a11y.rs", include_str!("a11y.rs")),
        ("app_lock.rs", include_str!("app_lock.rs")),
        ("asset_cache.rs", include_str!("asset_cache.rs")),
        ("avatar.rs", include_str!("avatar.rs")),
        ("backend.rs", include_str!("backend.rs")),
        ("business.rs", include_str!("business.rs")),
        ("calls.rs", include_str!("calls.rs")),
        ("channels.rs", include_str!("channels.rs")),
        ("chat_list.rs", include_str!("chat_list.rs")),
        ("communities.rs", include_str!("communities.rs")),
        ("composer.rs", include_str!("composer.rs")),
        ("composer_view.rs", include_str!("composer_view.rs")),
        ("connect.rs", include_str!("connect.rs")),
        ("conversation.rs", include_str!("conversation.rs")),
        ("desktop.rs", include_str!("desktop.rs")),
        ("diagnostics.rs", include_str!("diagnostics.rs")),
        ("emoji_font.rs", include_str!("emoji_font.rs")),
        ("frame_probe.rs", include_str!("frame_probe.rs")),
        ("harness.rs", include_str!("harness.rs")),
        ("i18n.rs", include_str!("i18n.rs")),
        ("icons.rs", include_str!("icons.rs")),
        ("icons_data.rs", include_str!("icons_data.rs")),
        ("info_dock.rs", include_str!("info_dock.rs")),
        ("latex.rs", include_str!("latex.rs")),
        ("lib.rs", include_str!("lib.rs")),
        ("live.rs", include_str!("live.rs")),
        ("main.rs", include_str!("main.rs")),
        ("media.rs", include_str!("media.rs")),
        ("model.rs", include_str!("model.rs")),
        ("msginfo.rs", include_str!("msginfo.rs")),
        ("msgmenu.rs", include_str!("msgmenu.rs")),
        ("new_chat.rs", include_str!("new_chat.rs")),
        ("photo_editor.rs", include_str!("photo_editor.rs")),
        ("platform.rs", include_str!("platform.rs")),
        ("primitives.rs", include_str!("primitives.rs")),
        ("rich_text.rs", include_str!("rich_text.rs")),
        ("rowmenu.rs", include_str!("rowmenu.rs")),
        ("search.rs", include_str!("search.rs")),
        ("settings_deep.rs", include_str!("settings_deep.rs")),
        ("shell.rs", include_str!("shell.rs")),
        ("shots.rs", include_str!("shots.rs")),
        ("status.rs", include_str!("status.rs")),
        ("storage.rs", include_str!("storage.rs")),
        ("surfaces.rs", include_str!("surfaces.rs")),
        ("theme.rs", include_str!("theme.rs")),
        ("update.rs", include_str!("update.rs")),
        ("video_stage.rs", include_str!("video_stage.rs")),
        ("virtual.rs", include_str!("virtual.rs")),
        ("voice.rs", include_str!("voice.rs")),
    ];

    #[test]
    fn dotted_key_literals_resolve_in_some_table() {
        // The dynamic half of the raw-key class: a key
        // named away from its lookup (a match arm, a chip
        // table, a struct field) reaches the lookup
        // through a variable, so the literal guard above
        // cannot see which table it must resolve in. What
        // it must never do is name a key no table carries,
        // or moving a key between tables repaints the raw
        // key with every test green. So every key-shaped
        // string literal in the crate, unescaped, resolves
        // in some table. The exceptions are filenames,
        // domains and the deliberate fallback probes,
        // allowlisted by exact count per file: one more
        // site naming one of them in that file, or the
        // same literal in another file, fails here until
        // the count is updated on purpose, so a removed
        // filename site cannot offset a new one elsewhere.
        // A non-catalog literal feeding a lookup through a
        // same-file const fails the literal guard against
        // that lookup's table regardless of this allowance.
        // This file is scanned only up to the literal
        // guard, whose own pattern and allowance literals
        // would otherwise inventory themselves.
        const NON_CATALOG: &[(&str, &str, usize)] = &[
            ("backend.rs", "archive.db", 7),
            ("backend.rs", "db.key", 8),
            ("backend.rs", "look.png", 1),
            ("backend.rs", "s.whatsapp.net", 1),
            ("backend.rs", "session.db", 12),
            ("business.rs", "example.com", 2),
            ("calls.rs", "call.whatsapp.com", 1),
            ("calls.rs", "no.such.key", 2),
            ("calls.rs", "wa.me", 1),
            ("channels.rs", "s.whatsapp.net", 1),
            ("communities.rs", "no.such.key", 2),
            ("conversation.rs", "blog.example.com", 1),
            ("conversation.rs", "example.com", 3),
            ("conversation.rs", "report.pdf", 2),
            ("desktop.rs", "instance.lock", 2),
            ("desktop.rs", "org.freedesktop.appearance", 1),
            ("diagnostics.rs", "dump.json", 1),
            ("diagnostics.rs", "timeline.json", 1),
            ("diagnostics.rs", "unrelated.txt", 2),
            ("i18n.rs", "no.such.key", 5),
            ("live.rs", "archive.db", 1),
            ("live.rs", "emma.wilson", 2),
            ("live.rs", "jpg.tmp", 1),
            ("live.rs", "json.tmp", 5),
            ("live.rs", "loop.gif", 1),
            ("live.rs", "missing.json", 1),
            ("live.rs", "s.whatsapp.net", 1),
            ("live.rs", "settings.json", 6),
            ("live.rs", "wallpaper.jpg", 2),
            ("main.rs", "archive.db", 1),
            ("main.rs", "settings.json", 2),
            ("media.rs", "a.pdf", 1),
            ("media.rs", "example.com", 1),
            ("media.rs", "loop.mp4", 1),
            ("media.rs", "loop.webm", 1),
            ("media.rs", "report.pdf", 2),
            ("media.rs", "still.png", 1),
            ("model.rs", "report.pdf", 1),
            ("new_chat.rs", "rifan.dev", 2),
            ("photo_editor.rs", "dot.png", 1),
            ("photo_editor.rs", "holiday.png", 1),
            ("photo_editor.rs", "s.webp", 1),
            ("platform.rs", "a.gif", 1),
            ("platform.rs", "a.opus", 1),
            ("platform.rs", "a.pdf", 1),
            ("platform.rs", "a.webp", 1),
            ("platform.rs", "empty.png", 1),
            ("platform.rs", "gone.jpg", 1),
            ("platform.rs", "json.tmp", 1),
            ("platform.rs", "notes.pdf", 1),
            ("platform.rs", "photo.png", 1),
            ("rich_text.rs", "example.aero", 1),
            ("rich_text.rs", "example.asia", 1),
            ("rich_text.rs", "example.cat", 1),
            ("rich_text.rs", "example.com", 3),
            ("rich_text.rs", "example.coop", 1),
            ("rich_text.rs", "example.link", 1),
            ("rich_text.rs", "example.museum", 1),
            ("rich_text.rs", "example.notatld", 1),
            ("rich_text.rs", "example.qq", 1),
            ("rich_text.rs", "example.xxx", 1),
            ("rich_text.rs", "example.zz", 1),
            ("rich_text.rs", "report.pdf", 1),
            ("shell.rs", "a.png", 51),
            ("shell.rs", "b.gif", 2),
            ("shell.rs", "b.png", 18),
            ("shell.rs", "big.bin", 1),
            ("shell.rs", "boom.pdf", 1),
            ("shell.rs", "boom.png", 5),
            ("shell.rs", "c.png", 2),
            ("shell.rs", "clip.mp4", 1),
            ("shell.rs", "deep.webm", 1),
            ("shell.rs", "empty.png", 4),
            ("shell.rs", "gone.png", 2),
            ("shell.rs", "holiday.png", 2),
            ("shell.rs", "later.png", 3),
            ("shell.rs", "loop.gif", 2),
            ("shell.rs", "missing.gif", 1),
            ("shell.rs", "name.txt", 1),
            ("shell.rs", "ok.png", 2),
            ("shell.rs", "photo.png", 6),
            ("shell.rs", "still.png", 1),
            ("shell.rs", "two.gif", 1),
            ("shots.rs", "icon.svg", 1),
            ("shots.rs", "weekend.jpg", 1),
            ("status.rs", "a.jpg", 2),
            ("status.rs", "updates.nope", 2),
            ("storage.rs", "archive.db", 5),
            ("storage.rs", "loose.bin", 1),
            ("storage.rs", "session.db", 3),
            ("storage.rs", "settings.json", 3),
        ];
        let catalog: Vec<&str> =
            all_tables().iter().flat_map(|(_, en, _)| en.iter().map(|(key, _)| *key)).collect();
        let mut allowance: Vec<(&str, &str, usize)> = NON_CATALOG.to_vec();
        let mut checked = 0;
        for (file, source) in SOURCES {
            let source = blank_comments(source);
            let source = if *file == "i18n.rs" {
                let end = source
                    .find("fn literal_lookups_resolve_in_the_table_they_name")
                    .expect("the literal guard stands in this file");
                &source[..end]
            } else {
                &source
            };
            for literal in string_literals(source).into_iter().filter(|literal| key_shaped(literal))
            {
                checked += 1;
                if catalog.contains(&literal.as_str()) {
                    continue;
                }
                match allowance.iter_mut().find(|(name_file, name, left)| {
                    name_file == file && *name == literal && *left > 0
                }) {
                    Some((_, _, left)) => *left -= 1,
                    None => panic!(
                        "{file} names {literal}, which no GPUI table carries; \
                         a dynamic lookup through it would paint the raw key"
                    ),
                }
            }
        }
        assert!(
            allowance.iter().all(|(_, _, left)| *left == 0),
            "a non-catalog allowance went unused; update the exact counts"
        );
        // Pinned so the inventory cannot silently match
        // nothing after a rename; update it with the
        // literal that changes the count.
        // 6805 at the batch 30 integration: the batch
        // 29 count of 5768 plus the albumlink,
        // advanced, i18n and proof lane sites, minus
        // the 39 deleted generic surfaces lookups.
        // 6821 at batch 31: the camera picker shot
        // names its error through the catalog, the
        // channels lane directory unavailable key and
        // its lookups add nine, the business lane shell
        // reasons add two, and the search lane
        // common.unblock sites add four. 6823 at batch
        // 32: the connect lane bug center disabled
        // reason lookup and its catalog mapping row.
        // 6862 at batch 33: the bug bundle lane's nine
        // catalog fields, their mapping rows, and the
        // copy-markdown toast lookup, the chat list typing
        // key at its paint, description and test sites, the
        // labels lane validation keys, their literal
        // resolutions and tests, and the row tag description
        // key, and the conversation lane forwarded line
        // lookups add two.
        // The media lane document fallback sites add two.
        // The shell lane common.back sites add two.
        // 6900 at batch 34: the row mention key, its two
        // catalog rows and the label lookup site, the
        // labels lane dropdown, bubble strip and
        // business labels lookups and their three new
        // catalog rows, the media lane viewer lookups,
        // and the shell lane toast close common.close
        // sites. 7041 at batch 35: the bug bundle lane
        // issue store temp extension site, the chat list
        // lane archive plural and unblock confirm keys
        // with their catalog rows and lookup sites, the
        // labels lane lists intro and create lookups and
        // business locale wiring over keys the catalog
        // already carried, the conversation lane contact
        // card action rows and unsupported system row
        // keys, and the media lane document card and
        // status save settlement sites. 7371 at batch 36:
        // the labels lane business catalog rows and their
        // lookup sites, the order card business.order
        // sites, and the shell lane lock gate lookup
        // sites and their test literals over keys the
        // catalog already carried. 7386 at batch 37: the
        // chat list lane picker community.new site, and
        // the labels lane two new validation keys with
        // their catalog rows, lookup and test sites, and
        // the catalog edit unavailable lookup site. 7350
        // at batch 38: the same 48 retired emoji.name
        // literal sites leave the scan, and the shell
        // lane privacy count, cross-post and learn more
        // lookup and test sites land. 7371 at batch 39:
        // the bug bundle lane area, cause and likely key
        // literal sites land over keys the catalog
        // already carried, the
        // labels lane template sites land over the
        // retired open days pair, the conversation lane
        // quick-reply suggestions key lands at its lookup
        // site and its two catalog rows, and the media
        // lane channel info creation label sites land,
        // and the shell lane retired master and section
        // label sites leave over the on and off sites.
        // 7352 at batch 40: the conversation lane draft
        // persistence write names its temporary document
        // file once more in live.rs, the media lane
        // community admin member lines and link pill
        // literal sites land over the row sites they
        // replace, and the shell lane chats slice
        // retires the wallpaper, font size, backup and
        // history key literal sites over the anatomy
        // test and the custom theme wallpaper row. 7365
        // at batch 41: the labels lane editor validation
        // test names its three refusal keys once more,
        // and the conversation lane blocked strip note
        // and unblock literal sites land over keys the
        // catalog already carried, and the media lane
        // gallery selection delete confirmation and
        // media unavailable toast literal sites land,
        // and the shell lane Help sub-pages name the
        // about fact and project key literal sites over
        // the retired terms and unofficial note sites.
        // 7368 at batch 42: the bug bundle lane
        // diagnostics module names its dump and timeline
        // files and the unrelated file its bundle test
        // refuses, four filename sites over no new key,
        // the conversation lane drop overlay hint literal
        // site lands over the key the catalog already
        // carried, and the shell lane root panel slice
        // retires the Account, Storage, Custom theme and
        // App lock root entry key literals over the
        // Profile entry and the Account and Storage door
        // label sites landing. 7319 at batch 43: the
        // labels lane automatic messages unavailable
        // literal site lands at the shell availability
        // construction over the key the catalog already
        // carried, the conversation lane safety card
        // line and pill key literal sites land over
        // keys the catalog already carried, and the
        // shell lane shortcuts dialog retires the same
        // 53 duplicate and page key literal sites the
        // checked pin records, no catalog row added.
        // 7323 at batch 44: the chat list lane self
        // chat title literal site and the labels lane
        // retry literal site land over keys the catalog
        // already carried, and the shell lane theme
        // chooser dialog title and action key literal
        // sites land over the retired theme page title
        // key literal, no catalog row added. 7324 at
        // batch 45: the media lane community exit
        // confirmation title, body and Exit key literal
        // sites land over the two exit row label
        // literals, no catalog row added.
        assert_eq!(checked, 7324, "key-shaped literal sites scanned");
    }

    #[test]
    fn workspace_crate_key_literals_resolve_in_the_central_catalog() {
        // A key named in a workspace crate this crate
        // depends on reaches a lookup here through a
        // runtime variable: core::error_text names
        // the eleven humanized-error keys and the
        // shell resolves the one it returns through
        // the central catalog. The dotted inventory
        // above scans only this crate, so a key
        // renamed in core, or moved out of the
        // central catalog, painted raw with every
        // guard green. Every key-shaped literal in
        // the seven path dependencies now stands
        // enumerated against the central catalog,
        // the table the shell lookup searches, with
        // the forms that build a key without naming
        // it as one literal folded into the same
        // enumeration: a concat, stringify or fully
        // literal format macro, a byte or char
        // array, and string literals inside macro
        // tokens. Filenames, domains and test data
        // stand allowlisted by exact count per file,
        // so one more site naming one fails. An
        // exported macro in a path dependency could
        // generate a key no literal names, so none
        // stands: the manifest pin already reads
        // that none is a proc-macro crate.
        let mut allowance: Vec<(&str, &str, &str, usize)> = vec![
            ("core", "crash.rs", "seen.tmp", 1usize),
            ("core", "credentials.rs", "credentials_tests.rs", 1usize),
            ("core", "debug.rs", "c.us", 1usize),
            ("core", "debug.rs", "g.us", 1usize),
            ("core", "debug.rs", "hosted.lid", 1usize),
            ("core", "debug.rs", "s.whatsapp.net", 1usize),
            ("core", "error_report.rs", "c.us", 1usize),
            ("core", "error_report.rs", "g.us", 1usize),
            ("core", "error_report.rs", "hosted.lid", 1usize),
            ("core", "error_report.rs", "s.whatsapp.net", 1usize),
            ("core", "filter.rs", "filter_tests.rs", 1usize),
            ("core", "filter_tests.rs", "report.pdf", 1usize),
            ("core", "model.rs", "model_identity.rs", 1usize),
            ("core", "model_tests.rs", "gone.pdf", 1usize),
            ("core", "rich.rs", "rich_tests.rs", 1usize),
            ("core", "theme.rs", "theme_tests.rs", 1usize),
            ("core", "update.rs", "api.github.com", 1usize),
            ("core", "update.rs", "github.com", 1usize),
            ("core", "update.rs", "githubusercontent.com", 1usize),
            ("core", "update.rs", "update_tests.rs", 1usize),
            ("camera", "v4l2.rs", "tests.rs", 1usize),
            ("camera", "windows.rs", "windows_tests.rs", 1usize),
            ("passkey", "lib.rs", "web.whatsapp.com", 1usize),
            ("backend", "fake/directory.rs", "emma.wilson", 1usize),
            ("backend", "fake/directory.rs", "ethan.brooks", 1usize),
            ("backend", "fake/directory.rs", "liam.walker", 2usize),
            ("backend", "fake/directory.rs", "locked.handle", 1usize),
            ("backend", "fake/directory.rs", "sarah.miller", 2usize),
            ("backend", "fake/mod.rs", "tests.rs", 1usize),
            ("backend", "fake/mod.rs", "tests_business.rs", 1usize),
            ("backend", "fake/profile.rs", "fake.user", 1usize),
            ("backend", "lib.rs", "session.db", 1usize),
            ("backend", "whatsapp/calls/mod.rs", "tests.rs", 1usize),
            ("backend", "whatsapp/profile.rs", "mmg.whatsapp.net", 1usize),
            ("backend", "whatsapp/session/tests.rs", "archive.db", 1usize),
            ("backend", "whatsapp/session/tests.rs", "session.db", 1usize),
            ("backend", "whatsapp/util/mod.rs", "tests.rs", 1usize),
            ("backend", "whatsapp/util/tests.rs", "report.pdf", 1usize),
            ("store", "checkpoint_tests.rs", "archive.db", 1usize),
            ("store", "dbkey.rs", "db.key", 1usize),
            ("store", "encrypt_tests.rs", "archive.db", 1usize),
            ("store", "lib.rs", "chats_tests.rs", 1usize),
            ("store", "lib.rs", "checkpoint_tests.rs", 1usize),
            ("store", "lib.rs", "edge_tests.rs", 1usize),
            ("store", "lib.rs", "encrypt_tests.rs", 1usize),
            ("store", "lib.rs", "export_tests.rs", 1usize),
            ("store", "lib.rs", "lib_tests.rs", 1usize),
            ("store", "lib.rs", "lock_tests.rs", 1usize),
            ("store", "lib.rs", "migration_tests.rs", 1usize),
            ("store", "lib.rs", "pure_tests.rs", 1usize),
            ("store", "lib.rs", "step3_tests.rs", 1usize),
            ("store", "lib.rs", "views_count_tests.rs", 1usize),
            ("store", "lib_tests.rs", "archive.db", 2usize),
            ("store", "lib_tests.rs", "report.pdf", 4usize),
            ("store", "lock_tests.rs", "archive.db", 1usize),
            ("core", "crash.rs", "crash_tests.rs", 1usize),
            ("core", "credentials.rs", "secrets.json", 1usize),
            ("core", "credentials.rs", "credentials_keyring.rs", 1usize),
            ("core", "credentials_tests.rs", "secrets.json", 3usize),
            ("core", "credentials_tests.rs", "community.example", 2usize),
            ("core", "debug.rs", "timeline.json", 1usize),
            ("core", "debug.rs", "log.txt", 1usize),
            ("core", "debug.rs", "debug_tests.rs", 1usize),
            ("core", "debug_tests.rs", "rifan.example", 1usize),
            ("core", "model.rs", "model_tests.rs", 1usize),
            ("core", "model.rs", "notes.pdf", 2usize),
            ("backend", "lib.rs", "lib_tests.rs", 1usize),
            ("backend", "lib_tests.rs", "notes.txt", 1usize),
            ("backend", "lib_tests.rs", "a.mp4", 1usize),
            ("backend", "lib_tests.rs", "b.mp4", 1usize),
            ("backend", "lib_tests.rs", "c.mp4", 2usize),
            ("backend", "whatsapp/profile.rs", "profile_tests.rs", 1usize),
            ("backend", "whatsapp/session/mod.rs", "tests.rs", 1usize),
            ("backend", "whatsapp/translate/tests/live_pairing_fix_tests.rs", "report.pdf", 1usize),
            ("store", "dbkey.rs", "archive.db", 6usize),
            ("store", "dbkey.rs", "session.db", 2usize),
            ("store", "dbkey.rs", "db.key.bak", 1usize),
            ("core", "debug_tests.rs", "timeline.json", 2usize),
            ("core", "debug_tests.rs", "app.log", 1usize),
            ("core", "net.rs", "example.com", 1usize),
            ("passkey", "engine.rs", "web.whatsapp.com", 5usize),
            ("passkey", "engine.rs", "webauthn.get", 1usize),
            ("passkey", "tests.rs", "web.whatsapp.com", 4usize),
            ("backend", "lib_tests.rs", "session.db", 1usize),
            ("backend", "lib_tests.rs", "notes.txt", 1usize),
            ("backend", "lib_tests.rs", "a.mp4", 1usize),
            ("backend", "lib_tests.rs", "b.mp4", 1usize),
            ("backend", "lib_tests.rs", "c.mp4", 1usize),
            ("backend", "whatsapp/profile_tests.rs", "mmg.whatsapp.net", 2usize),
            ("backend", "whatsapp/session/tests.rs", "archive.db", 1usize),
            ("backend", "whatsapp/util/tests.rs", "report.pdf", 1usize),
            ("store", "lib_tests.rs", "report.pdf", 2usize),
            ("store", "pure_tests.rs", "report.pdf", 1usize),
        ];
        let mut checked = 0usize;
        let mut central = 0usize;
        let mut failures: Vec<String> = Vec::new();
        for crate_name in ["core", "camera", "video", "passkey", "spell", "backend", "store"] {
            let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../"))
                .join(crate_name)
                .join("src");
            let mut files = vec![root.clone()];
            let mut sources = Vec::new();
            while let Some(path) = files.pop() {
                let mut entries: Vec<_> = std::fs::read_dir(&path)
                    .unwrap_or_else(|error| panic!("read {path:?}: {error}"))
                    .map(|entry| entry.expect("directory entry").path())
                    .collect();
                entries.sort();
                for entry in entries {
                    if entry.is_dir() {
                        files.push(entry);
                    } else if entry.extension().is_some_and(|ext| ext == "rs") {
                        sources.push(entry);
                    }
                }
            }
            sources.sort();
            for source in sources {
                let relative = source
                    .strip_prefix(&root)
                    .expect("source under its crate")
                    .to_string_lossy()
                    .replace('\\', "/");
                let text = std::fs::read_to_string(&source)
                    .unwrap_or_else(|error| panic!("read {source:?}: {error}"));
                let parsed = syn::parse_file(&text)
                    .unwrap_or_else(|error| panic!("parse {source:?}: {error}"));
                // The enumeration folds the forms that
                // build a key without naming it as one
                // literal: a concat, stringify or fully
                // literal format macro, a byte or char
                // array, and every string literal inside
                // any macro's tokens, which the AST
                // visitor never reaches as a node. A
                // concat with a non-literal part, an
                // include of a file outside the pinned
                // spell dictionaries, an environment
                // read beyond the package version, an
                // exported macro and a module path
                // escaping the scanned tree all fail
                // closed instead of passing unscanned.
                struct WorkspaceScan {
                    literals: Vec<String>,
                    failures: Vec<String>,
                    crate_name: String,
                    relative: String,
                }
                impl WorkspaceScan {
                    fn fold_concat(tokens: &proc_macro2::TokenStream) -> Option<String> {
                        let parts = syn::parse::Parser::parse2(
                            syn::punctuated::Punctuated::<syn::Lit, syn::Token![,]>::parse_terminated,
                            tokens.clone(),
                        )
                        .ok()?;
                        let mut folded = String::new();
                        for part in parts {
                            match part {
                                syn::Lit::Str(lit) => folded.push_str(&lit.value()),
                                syn::Lit::ByteStr(lit) => {
                                    folded.push_str(&String::from_utf8_lossy(&lit.value()));
                                }
                                syn::Lit::Char(lit) => folded.push(lit.value()),
                                syn::Lit::Byte(lit) => folded.push(char::from(lit.value())),
                                syn::Lit::Int(lit) => folded.push_str(lit.base10_digits()),
                                syn::Lit::Bool(lit) => {
                                    folded.push_str(if lit.value { "true" } else { "false" });
                                }
                                _ => return None,
                            }
                        }
                        Some(folded)
                    }

                    fn fold_format(tokens: &proc_macro2::TokenStream) -> Option<String> {
                        let args = syn::parse::Parser::parse2(
                            syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated,
                            tokens.clone(),
                        )
                        .ok()?;
                        let mut args = args.into_iter();
                        let template = match args.next()? {
                            syn::Expr::Lit(lit) => match lit.lit {
                                syn::Lit::Str(lit) => lit.value(),
                                _ => return None,
                            },
                            _ => return None,
                        };
                        fn literal_value(expr: &syn::Expr) -> Option<String> {
                            match expr {
                                syn::Expr::Lit(lit) => match &lit.lit {
                                    syn::Lit::Str(lit) => Some(lit.value()),
                                    syn::Lit::Char(lit) => Some(lit.value().to_string()),
                                    syn::Lit::Int(lit) => Some(lit.base10_digits().to_owned()),
                                    syn::Lit::Bool(lit) => {
                                        Some(if lit.value { "true" } else { "false" }.to_owned())
                                    }
                                    _ => None,
                                },
                                syn::Expr::Macro(mac) => {
                                    let name = mac
                                        .mac
                                        .path
                                        .segments
                                        .last()
                                        .map(|segment| ident_name(&segment.ident))
                                        .unwrap_or_default();
                                    match name.as_str() {
                                        "concat" => WorkspaceScan::fold_concat(&mac.mac.tokens),
                                        "stringify" => Some(
                                            mac.mac
                                                .tokens
                                                .to_string()
                                                .chars()
                                                .filter(|c| !c.is_whitespace())
                                                .collect(),
                                        ),
                                        _ => None,
                                    }
                                }
                                _ => None,
                            }
                        }
                        let mut positional: Vec<String> = Vec::new();
                        let mut named: Vec<(String, String)> = Vec::new();
                        for arg in args {
                            match arg {
                                syn::Expr::Assign(assign) => {
                                    let name = match &*assign.left {
                                        syn::Expr::Path(path) => path_segments_expr(path).pop()?,
                                        _ => return None,
                                    };
                                    named.push((name, literal_value(&assign.right)?));
                                }
                                other => positional.push(literal_value(&other)?),
                            }
                        }
                        let mut folded = String::new();
                        let mut rest = template.as_str();
                        let mut next = 0usize;
                        while let Some(open) = rest.find('{') {
                            folded.push_str(&rest[..open]);
                            let after = &rest[open + 1..];
                            if let Some(stripped) = after.strip_prefix('{') {
                                folded.push('{');
                                rest = stripped;
                                continue;
                            }
                            let close = after.find('}')?;
                            let hole = &after[..close];
                            let (selector, spec) = match hole.split_once(':') {
                                Some((selector, spec)) => (selector, spec),
                                None => (hole, ""),
                            };
                            let value = if selector.is_empty() {
                                let value = positional.get(next)?;
                                next += 1;
                                value
                            } else if let Ok(index) = selector.parse::<usize>() {
                                positional.get(index)?
                            } else {
                                &named.iter().find(|(name, _)| name == selector)?.1
                            };
                            folded.push_str(&apply_format_spec(value, spec)?);
                            rest = &after[close + 1..];
                        }
                        folded.push_str(rest);
                        Some(folded)
                    }

                    fn scan_tokens(&mut self, tokens: &proc_macro2::TokenStream) {
                        let trees: Vec<proc_macro2::TokenTree> =
                            tokens.clone().into_iter().collect();
                        let mut at = 0;
                        while at < trees.len() {
                            match &trees[at] {
                                proc_macro2::TokenTree::Group(group) => {
                                    self.scan_tokens(&group.stream());
                                }
                                proc_macro2::TokenTree::Ident(ident) => {
                                    let name = ident_name(ident);
                                    let bang = matches!(
                                        trees.get(at + 1),
                                        Some(proc_macro2::TokenTree::Punct(punct))
                                            if punct.as_char() == '!'
                                    );
                                    if bang {
                                        if let Some(proc_macro2::TokenTree::Group(group)) =
                                            trees.get(at + 2)
                                        {
                                            match name.as_str() {
                                                "concat" => {
                                                    if let Some(folded) =
                                                        Self::fold_concat(&group.stream())
                                                    {
                                                        self.literals.push(folded);
                                                    }
                                                }
                                                "stringify" => {
                                                    self.literals.push(
                                                        group
                                                            .stream()
                                                            .to_string()
                                                            .chars()
                                                            .filter(|c| !c.is_whitespace())
                                                            .collect(),
                                                    );
                                                }
                                                "format" | "format_args" => {
                                                    if let Some(folded) =
                                                        Self::fold_format(&group.stream())
                                                    {
                                                        self.literals.push(folded);
                                                    }
                                                }
                                                _ => {}
                                            }
                                        }
                                    }
                                }
                                proc_macro2::TokenTree::Literal(literal) => {
                                    if let Some(value) = token_string_literal(&trees[at]) {
                                        self.literals.push(value);
                                    } else if let Ok(lit) =
                                        syn::parse_str::<syn::LitByteStr>(&literal.to_string())
                                    {
                                        self.literals.push(
                                            String::from_utf8_lossy(&lit.value()).into_owned(),
                                        );
                                    }
                                }
                                proc_macro2::TokenTree::Punct(_) => {}
                            }
                            at += 1;
                        }
                    }
                }
                impl<'ast> syn::visit::Visit<'ast> for WorkspaceScan {
                    fn visit_lit_str(&mut self, lit: &'ast syn::LitStr) {
                        self.literals.push(lit.value());
                    }
                    fn visit_lit_byte_str(&mut self, lit: &'ast syn::LitByteStr) {
                        self.literals.push(String::from_utf8_lossy(&lit.value()).into_owned());
                    }
                    fn visit_expr_array(&mut self, array: &'ast syn::ExprArray) {
                        let bytes: Option<Vec<u8>> = array
                            .elems
                            .iter()
                            .map(|elem| match elem {
                                syn::Expr::Lit(lit) => match &lit.lit {
                                    syn::Lit::Int(lit) => lit.base10_digits().parse::<u8>().ok(),
                                    syn::Lit::Byte(lit) => Some(lit.value()),
                                    _ => None,
                                },
                                _ => None,
                            })
                            .collect();
                        if let Some(bytes) = bytes.filter(|bytes| !bytes.is_empty()) {
                            if let Ok(value) = String::from_utf8(bytes) {
                                self.literals.push(value);
                            }
                        }
                        let chars: Option<String> = array
                            .elems
                            .iter()
                            .map(|elem| match elem {
                                syn::Expr::Lit(lit) => match &lit.lit {
                                    syn::Lit::Char(lit) => Some(lit.value()),
                                    _ => None,
                                },
                                _ => None,
                            })
                            .collect();
                        if let Some(chars) = chars.filter(|chars| !chars.is_empty()) {
                            self.literals.push(chars);
                        }
                        syn::visit::visit_expr_array(self, array);
                    }
                    fn visit_attribute(&mut self, attr: &'ast syn::Attribute) {
                        let name = attr
                            .path()
                            .segments
                            .last()
                            .map(|segment| ident_name(&segment.ident))
                            .unwrap_or_default();
                        match name.as_str() {
                            "macro_export" => self.failures.push(format!(
                                "{}/{} exports a macro that could generate a key unscanned",
                                self.crate_name, self.relative
                            )),
                            "path" => {
                                if let syn::Meta::NameValue(value) = &attr.meta {
                                    if let syn::Expr::Lit(lit) = &value.value {
                                        if let syn::Lit::Str(lit) = &lit.lit {
                                            let target = lit.value();
                                            if target.starts_with('/')
                                                || target.split('/').any(|part| part == "..")
                                            {
                                                self.failures.push(format!(
                                                    "{}/{} declares a module at {target}, outside the scanned tree",
                                                    self.crate_name, self.relative
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                            "cfg_attr" => {
                                fn names_path(tokens: &proc_macro2::TokenStream) -> bool {
                                    tokens.clone().into_iter().any(|tree| match tree {
                                        proc_macro2::TokenTree::Ident(ident) => {
                                            ident_name(&ident) == "path"
                                        }
                                        proc_macro2::TokenTree::Group(group) => {
                                            names_path(&group.stream())
                                        }
                                        _ => false,
                                    })
                                }
                                if let Ok(list) = attr.meta.require_list() {
                                    if names_path(&list.tokens) {
                                        self.failures.push(format!(
                                            "{}/{} redirects a module path under cfg_attr unscanned",
                                            self.crate_name, self.relative
                                        ));
                                    }
                                }
                            }
                            _ => {}
                        }
                        syn::visit::visit_attribute(self, attr);
                    }
                    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
                        let name = mac
                            .path
                            .segments
                            .last()
                            .map(|segment| ident_name(&segment.ident))
                            .unwrap_or_default();
                        match name.as_str() {
                            "concat" => match Self::fold_concat(&mac.tokens) {
                                Some(folded) => self.literals.push(folded),
                                None => self.failures.push(format!(
                                    "{}/{} builds a string with a concat part the guard cannot fold",
                                    self.crate_name, self.relative
                                )),
                            },
                            "stringify" => self.literals.push(
                                mac.tokens
                                    .to_string()
                                    .chars()
                                    .filter(|c| !c.is_whitespace())
                                    .collect(),
                            ),
                            "format" | "format_args" => {
                                if let Some(folded) = Self::fold_format(&mac.tokens) {
                                    self.literals.push(folded);
                                }
                            }
                            "include_str" | "include_bytes" | "include" => {
                                let target = syn::parse2::<syn::LitStr>(mac.tokens.clone())
                                    .map(|lit| lit.value())
                                    .unwrap_or_default();
                                // The standing includes,
                                // exact: the spell
                                // dictionaries and the
                                // media test fixtures,
                                // none of which names a
                                // key. A new include
                                // fails until it joins.
                                let pinned = matches!(
                                    (
                                        self.crate_name.as_str(),
                                        self.relative.as_str(),
                                        name.as_str(),
                                        target.as_str(),
                                    ),
                                    (
                                        "spell",
                                        "lib.rs",
                                        "include_str",
                                        "../assets/dicts/en_US.aff"
                                            | "../assets/dicts/en_US.dic"
                                            | "../assets/dicts/id_ID.aff"
                                            | "../assets/dicts/id_ID.dic",
                                    ) | (
                                        "video",
                                        "lib.rs",
                                        "include_bytes",
                                        "testdata/tiny.mp4"
                                            | "testdata/tiny_av.mp4"
                                            | "testdata/tiny_mp3.mp4"
                                            | "testdata/call-au-fixture.h264",
                                    ) | (
                                        "backend",
                                        "fake/calls.rs",
                                        "include_bytes",
                                        "../../testdata/call-video-fixture.h264",
                                    ) | (
                                        "backend",
                                        "fake/messages.rs",
                                        "include_bytes",
                                        "../testdata/tiny.mp4",
                                    )
                                );
                                if !pinned {
                                    self.failures.push(format!(
                                        "{}/{} includes {target} unscanned",
                                        self.crate_name, self.relative
                                    ));
                                }
                            }
                            "env" | "option_env" => {
                                let target = syn::parse2::<syn::LitStr>(mac.tokens.clone())
                                    .map(|lit| lit.value())
                                    .unwrap_or_default();
                                if target != "CARGO_PKG_VERSION" {
                                    self.failures.push(format!(
                                        "{}/{} reads the {target} environment value unscanned",
                                        self.crate_name, self.relative
                                    ));
                                }
                            }
                            _ => {}
                        }
                        self.scan_tokens(&mac.tokens);
                        syn::visit::visit_macro(self, mac);
                    }
                }
                let mut scan = WorkspaceScan {
                    literals: Vec::new(),
                    failures: Vec::new(),
                    crate_name: crate_name.to_owned(),
                    relative: relative.clone(),
                };
                syn::visit::visit_file(&mut scan, &parsed);
                failures.extend(scan.failures);
                for literal in scan.literals {
                    if !key_shaped(&literal) {
                        continue;
                    }
                    checked += 1;
                    if let Some((_, _, _, left)) = allowance.iter_mut().find(
                        |(probe_crate, probe_file, probe_literal, left)| {
                            *probe_crate == crate_name
                                && *probe_file == relative
                                && *probe_literal == literal
                                && *left > 0
                        },
                    ) {
                        *left -= 1;
                        continue;
                    }
                    central += 1;
                    if try_t(&literal, Locale::En).is_none()
                        || try_t(&literal, Locale::Id).is_none()
                    {
                        failures.push(format!(
                            "{crate_name}/{relative} names {literal}, which the central catalog does not carry"
                        ));
                    }
                }
            }
        }
        let unused: Vec<_> = allowance
            .iter()
            .filter(|(_, _, _, left)| *left > 0)
            .map(|(crate_name, file, literal, left)| {
                format!("{crate_name}/{file} {literal} x{left}")
            })
            .collect();
        assert!(failures.is_empty(), "workspace crate keys or unscanned key forms: {failures:?}");
        assert!(
            unused.is_empty(),
            "a workspace crate allowance went unused; update the exact counts: {unused:?}"
        );
        assert_eq!(checked, 136, "key-shaped literals in the path dependencies");
        assert_eq!(central, 16, "central keys named in the path dependencies");
    }

    #[test]
    fn table_values_match_the_pinned_snapshot() {
        // The locale-file lock above covers the 1482 copied
        // keys; the 574 GPUI-only keys have no file to lock
        // against, so every value in all five tables also
        // folds into one pinned FNV-1a hash. Any one-sided
        // edit, swap, emptying or placeholder drop anywhere
        // changes it. Update the pin only in the same commit
        // as a deliberate wording change, after checking the
        // diff value by value.
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut fold = |bytes: &[u8]| {
            for byte in bytes {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
            hash ^= 0xff;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        };
        for (name, en, id) in all_tables() {
            fold(name.as_bytes());
            for ((key, en_value), (_, id_value)) in en.iter().zip(id.iter()) {
                fold(key.as_bytes());
                fold(en_value.as_bytes());
                fold(id_value.as_bytes());
            }
        }
        assert_eq!(hash, 0xb0f4_4188_c48d_9041, "a table value changed; see the test note");
    }
}

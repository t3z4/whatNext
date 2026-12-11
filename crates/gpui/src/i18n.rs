//! Core interface strings for the GPUI shell, English and
//! Indonesian, behind one facade: [`t`].
//!
//! The strings are copied verbatim from the shipping locale
//! catalogs (`crates/app/locales/<domain>.toml` for English,
//! `crates/app/locales/id/<domain>.toml` for Indonesian, 1482
//! keys each and complete against each other), keeping the
//! exact dotted keys the egui shell already looks up, so a
//! surface migrates by key and never re-translates. Between
//! this central catalog (1441 keys) and the module tables in
//! `calls`, `channels`, `communities` and `status` (236
//! keys, no key in two tables), every one of the 1482 egui
//! keys resolves in both locales, including keys for
//! surfaces GPUI has not painted yet (the photo editor, for
//! one), plus 195 keys only GPUI carries. Extend this table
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
//! the admin badge, and the encryption and chat-lock
//! prose): their English wording is the paint itself and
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
//! states already painted, now in one place.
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

    /// The system locale, from the POSIX locale
    /// variables in the egui shell's order; `None` when
    /// none names a shipped locale.
    pub fn system() -> Option<Locale> {
        ["LC_ALL", "LC_MESSAGES", "LC_CTYPE", "LANG"]
            .iter()
            .filter_map(|var| std::env::var(var).ok())
            .find_map(|value| Locale::from_code(&value))
    }

    /// This locale's table, sorted by key.
    pub fn table(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Locale::En => EN,
            Locale::Id => ID,
        }
    }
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
    ("advanced_page.unavailable_note", "Render scale, frame rate cap, animations and media quality have no lever in this GPUI build yet, so no choice is offered for them. Language, debug logging and cache size above apply as named."),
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
    ("attach.contact_search", "Search contacts"),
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
    ("attach.location_map_hint", "Tap the map to drop the pin, drag to move it."),
    ("attach.location_name", "Place name"),
    ("attach.location_name_hint", "Home, office, campus…"),
    ("attach.location_needs_numbers", "Latitude and longitude must be decimal numbers within range."),
    ("attach.location_search", "Search"),
    ("attach.location_search_clear", "Clear search"),
    ("attach.location_search_empty", "No places found."),
    ("attach.location_search_failed", "Place search failed. Check your connection and try again."),
    ("attach.location_search_hint", "Search places"),
    ("attach.location_searching", "Searching…"),
    ("attach.location_send", "Send location"),
    ("attach.location_tiles_failed", "Map tiles could not load. Check your connection; the pin still works."),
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
    ("business.add", "Add"),
    ("business.add_hours", "Add opening hours"),
    ("business.add_website", "Add another website"),
    ("business.address", "Address"),
    ("business.always_open", "Always open"),
    ("business.appointment_only", "Appointment only"),
    ("business.appointments_only", "Appointments only"),
    ("business.business_name", "Business name"),
    ("business.catalog_empty", "This business shows no catalog items."),
    ("business.catalog_failed", "The catalog could not be loaded."),
    ("business.catalog_page_failed", "More catalog items could not be loaded."),
    ("business.catalog_title", "Catalog"),
    ("business.categories", "Categories"),
    ("business.categories_empty", "No more categories to add."),
    ("business.closed", "Closed"),
    ("business.closed_now", "Closed"),
    ("business.collections_failed", "Collections could not be loaded."),
    ("business.contact_title", "Contact information"),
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
    ("business.hours", "Opening hours"),
    ("business.links_title", "Links"),
    ("business.load_more", "Load more"),
    ("business.open_24h", "Open 24 hours"),
    ("business.open_24h_short", "Open 24 hours"),
    ("business.open_now", "Open now"),
    ("business.order", "Order"),
    ("business.order_details", "Order details"),
    ("business.order_items", "{count} items"),
    ("business.order_no_token", "This order's message carried no token, so its details cannot be loaded."),
    ("business.order_one_item", "1 item"),
    ("business.order_status_accepted", "Accepted"),
    ("business.order_status_declined", "Declined"),
    ("business.order_status_inquiry", "Inquiry"),
    ("business.order_subtotal", "Subtotal"),
    ("business.order_total", "Total"),
    ("business.out_of_stock", "Out of stock"),
    ("business.own_email_invalid", "Enter one email address, for example shop@example.com."),
    ("business.own_failed", "Your business profile could not be loaded."),
    ("business.own_hours_invalid", "Opening hours need times as HH:MM, for example 09:00 and 17:00."),
    ("business.own_name_empty", "The business name cannot be empty."),
    ("business.own_not_business", "This account has no business profile."),
    ("business.own_saving", "Saving your business profile…"),
    ("business.own_title", "Business information"),
    ("business.own_website_invalid", "Enter a website address, for example example.com."),
    ("business.product_sold_by", "Sold by {name}"),
    ("business.profile_copied", "Business profile copied."),
    ("business.profile_failed", "Business information could not be loaded."),
    ("business.retry", "Retry"),
    ("business.selected_hours", "Open for selected hours"),
    ("business.share_profile", "Share"),
    ("business.this_is_business", "This is a business account."),
    ("business.tools", "Business tools"),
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
    ("composer.commenting_on", "Commenting on {name}"),
    ("composer.edit_photo", "Edit photo"),
    ("composer.send", "Send"),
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
    ("emoji.objects", "Objects"),
    ("emoji.recent", "Recent"),
    ("emoji.search_hint", "Search emoji"),
    ("emoji.skin_tone", "Skin tone"),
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
    ("forward.limit_five", "You can forward to up to 5 chats at a time."),
    ("forward.recent_chats", "Recent chats"),
    ("forward.search", "Search"),
    ("forward.title", "Forward message to"),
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
    ("message.not_sent", "Not sent"),
    ("message.opened", "Opened"),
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
    ("picker.title", "Emoji and stickers"),
    ("pickers.favorites", "Favorites"),
    ("pickers.no_packs_yet", "No sticker packs on this device."),
    ("pickers.recents", "Recents"),
    ("pickers.search_hint", "Search stickers"),
    ("poll.allow_multiple", "Allow multiple answers"),
    ("poll.channel_loading", "Loading this channel's updates. Try the vote again in a moment."),
    ("poll.create_title", "Create poll"),
    ("poll.error_needs_question_and_options", "A poll needs a question and at least two options."),
    ("poll.option", "Option"),
    ("poll.question", "Question"),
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
    ("privacy.status_contacts", "My contacts"),
    ("privacy.status_privacy_caption", "Audience who can see my status"),
    ("privacy.status_privacy_footnote", "Privacy changes won't affect statuses you've already shared."),
    ("privacy.status_row", "Status"),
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
    ("shell.frame_failed", "Something went wrong drawing the window. The rest of whatNext is unaffected."),
    ("shell.frame_failed_body", "whatNext is still running and your chats are safe. Try drawing the window again, or restart whatNext if this keeps happening."),
    ("shell.frame_failed_title", "The window could not be drawn"),
    ("shell.frame_retry", "Try again"),
    ("shell.link_chat_locked", "That chat sits in the locked folder; unlock the folder first."),
    ("shell.link_chat_missing", "That link points at a chat this account does not have."),
    ("shell.link_demo", "Links open in the live client; the demo cannot follow them."),
    ("shell.link_not_openable", "That link is not a whatNext link this build can open."),
    ("shell.tray_open", "Open whatNext"),
    ("shell.tray_quit", "Quit"),
    ("shortcuts.archive", "Archive chat"),
    ("shortcuts.attach_options", "Open attachment options"),
    ("shortcuts.block", "Block chat"),
    ("shortcuts.call_camera", "Toggle camera"),
    ("shortcuts.call_end", "End call"),
    ("shortcuts.call_hand", "Raise hand"),
    ("shortcuts.call_mute", "Toggle mute"),
    ("shortcuts.calls", "Calls"),
    ("shortcuts.chat_info", "Open chat info"),
    ("shortcuts.close_chat", "Close chat"),
    ("shortcuts.edit_last", "Edit last message"),
    ("shortcuts.emoji_panel", "Emoji panel"),
    ("shortcuts.mark_unread", "Mark as unread"),
    ("shortcuts.mute", "Mute"),
    ("shortcuts.new_chat", "New chat"),
    ("shortcuts.new_group", "New group"),
    ("shortcuts.next_chat", "Next chat"),
    ("shortcuts.ok", "OK"),
    ("shortcuts.open_settings", "Settings"),
    ("shortcuts.pin", "Pin chat"),
    ("shortcuts.prev_chat", "Previous chat"),
    ("shortcuts.profile_about", "Profile and About"),
    ("shortcuts.search", "Search"),
    ("shortcuts.search_chat", "Search chat"),
    ("shortcuts.search_in_chat", "Search in chat"),
    ("shortcuts.send_ptt", "Send PTT"),
    ("shortcuts.sticker_panel", "Sticker panel"),
    ("shortcuts.title", "Keyboard shortcuts"),
    ("shortcuts.voice_speed_down", "Decrease voice speed"),
    ("shortcuts.voice_speed_up", "Increase voice speed"),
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
    ("viewer.previous", "Previous"),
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
    ("advanced_page.unavailable_note", "Skala render, batas frame rate, animasi, dan kualitas media belum punya tuas di build GPUI ini, jadi tidak ada pilihan yang ditawarkan untuknya. Bahasa, log debug, dan ukuran cache di atas berlaku sesuai namanya."),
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
    ("attach.contact_search", "Cari kontak"),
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
    ("attach.location_map_hint", "Ketuk peta untuk menjatuhkan pin, seret untuk memindahkannya."),
    ("attach.location_name", "Nama tempat"),
    ("attach.location_name_hint", "Rumah, kantor, kampus…"),
    ("attach.location_needs_numbers", "Lintang dan bujur harus berupa angka desimal dalam rentang yang valid."),
    ("attach.location_search", "Cari"),
    ("attach.location_search_clear", "Hapus pencarian"),
    ("attach.location_search_empty", "Tempat tidak ditemukan."),
    ("attach.location_search_failed", "Pencarian tempat gagal. Periksa koneksi lalu coba lagi."),
    ("attach.location_search_hint", "Cari tempat"),
    ("attach.location_searching", "Mencari…"),
    ("attach.location_send", "Kirim lokasi"),
    ("attach.location_tiles_failed", "Ubin peta tidak dapat dimuat. Periksa koneksi Anda; pin tetap berfungsi."),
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
    ("business.add", "Tambah"),
    ("business.add_hours", "Tambah jam buka"),
    ("business.add_website", "Tambah situs web lain"),
    ("business.address", "Alamat"),
    ("business.always_open", "Selalu buka"),
    ("business.appointment_only", "Hanya dengan janji temu"),
    ("business.appointments_only", "Hanya dengan janji temu"),
    ("business.business_name", "Nama bisnis"),
    ("business.catalog_empty", "Bisnis ini tidak menampilkan item katalog."),
    ("business.catalog_failed", "Katalog tidak dapat dimuat."),
    ("business.catalog_page_failed", "Item katalog lainnya tidak dapat dimuat."),
    ("business.catalog_title", "Katalog"),
    ("business.categories", "Kategori"),
    ("business.categories_empty", "Tidak ada lagi kategori untuk ditambahkan."),
    ("business.closed", "Tutup"),
    ("business.closed_now", "Tutup"),
    ("business.collections_failed", "Koleksi tidak dapat dimuat."),
    ("business.contact_title", "Informasi kontak"),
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
    ("business.hours", "Jam buka"),
    ("business.links_title", "Tautan"),
    ("business.load_more", "Muat lebih banyak"),
    ("business.open_24h", "Buka 24 jam"),
    ("business.open_24h_short", "Buka 24 jam"),
    ("business.open_now", "Buka sekarang"),
    ("business.order", "Pesanan"),
    ("business.order_details", "Detail pesanan"),
    ("business.order_items", "{count} item"),
    ("business.order_no_token", "Pesan pesanan ini tidak membawa token, jadi detailnya tidak dapat dimuat."),
    ("business.order_one_item", "1 item"),
    ("business.order_status_accepted", "Diterima"),
    ("business.order_status_declined", "Ditolak"),
    ("business.order_status_inquiry", "Pertanyaan"),
    ("business.order_subtotal", "Subtotal"),
    ("business.order_total", "Total"),
    ("business.out_of_stock", "Stok habis"),
    ("business.own_email_invalid", "Masukkan satu alamat email, misalnya toko@contoh.com."),
    ("business.own_failed", "Profil bisnis Anda tidak dapat dimuat."),
    ("business.own_hours_invalid", "Jam buka memerlukan waktu dalam format HH:MM, misalnya 09:00 dan 17:00."),
    ("business.own_name_empty", "Nama bisnis tidak boleh kosong."),
    ("business.own_not_business", "Akun ini tidak memiliki profil bisnis."),
    ("business.own_saving", "Menyimpan profil bisnis Anda…"),
    ("business.own_title", "Informasi bisnis"),
    ("business.own_website_invalid", "Masukkan alamat situs web, misalnya contoh.com."),
    ("business.product_sold_by", "Dijual oleh {name}"),
    ("business.profile_copied", "Profil bisnis disalin."),
    ("business.profile_failed", "Informasi bisnis tidak dapat dimuat."),
    ("business.retry", "Coba lagi"),
    ("business.selected_hours", "Buka pada jam tertentu"),
    ("business.share_profile", "Bagikan"),
    ("business.this_is_business", "Ini adalah akun bisnis."),
    ("business.tools", "Alat bisnis"),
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
    ("composer.commenting_on", "Mengomentari {name}"),
    ("composer.edit_photo", "Edit foto"),
    ("composer.send", "Kirim"),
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
    ("emoji.objects", "Benda"),
    ("emoji.recent", "Terbaru"),
    ("emoji.search_hint", "Cari emoji"),
    ("emoji.skin_tone", "Warna kulit"),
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
    ("forward.limit_five", "Anda hanya bisa meneruskan ke maksimal 5 chat sekaligus."),
    ("forward.recent_chats", "Chat terbaru"),
    ("forward.search", "Cari"),
    ("forward.title", "Teruskan pesan ke"),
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
    ("message.not_sent", "Tidak terkirim"),
    ("message.opened", "Dibuka"),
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
    ("picker.title", "Emoji dan stiker"),
    ("pickers.favorites", "Favorit"),
    ("pickers.no_packs_yet", "Tidak ada paket stiker di perangkat ini."),
    ("pickers.recents", "Terbaru"),
    ("pickers.search_hint", "Cari stiker"),
    ("poll.allow_multiple", "Izinkan banyak jawaban"),
    ("poll.channel_loading", "Memuat pembaruan saluran ini. Coba pilih lagi sebentar lagi."),
    ("poll.create_title", "Buat jajak pendapat"),
    ("poll.error_needs_question_and_options", "Jajak pendapat memerlukan pertanyaan dan setidaknya dua opsi."),
    ("poll.option", "Opsi"),
    ("poll.question", "Pertanyaan"),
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
    ("privacy.status_contacts", "Kontak saya"),
    ("privacy.status_privacy_caption", "Audiens yang bisa melihat status saya"),
    ("privacy.status_privacy_footnote", "Perubahan pengaturan privasi tidak akan memengaruhi status yang telah Anda bagikan sebelumnya."),
    ("privacy.status_row", "Status"),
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
    ("shell.frame_failed", "Terjadi kesalahan saat menggambar jendela. Bagian lain whatNext tidak terpengaruh."),
    ("shell.frame_failed_body", "whatNext masih berjalan dan chat Anda aman. Coba gambar ulang jendelanya, atau mulai ulang whatNext bila ini terus terjadi."),
    ("shell.frame_failed_title", "Jendela tidak dapat digambar"),
    ("shell.frame_retry", "Coba lagi"),
    ("shell.link_chat_locked", "Chat tersebut berada di folder terkunci; buka kunci folder terlebih dahulu."),
    ("shell.link_chat_missing", "Tautan tersebut mengarah ke chat yang tidak dimiliki akun ini."),
    ("shell.link_demo", "Tautan terbuka di klien live; demo tidak dapat mengikutinya."),
    ("shell.link_not_openable", "Tautan tersebut bukan tautan whatNext yang dapat dibuka oleh build ini."),
    ("shell.tray_open", "Buka whatNext"),
    ("shell.tray_quit", "Keluar"),
    ("shortcuts.archive", "Arsipkan chat"),
    ("shortcuts.attach_options", "Buka opsi lampiran"),
    ("shortcuts.block", "Blokir chat"),
    ("shortcuts.call_camera", "Alihkan kamera"),
    ("shortcuts.call_end", "Akhiri panggilan"),
    ("shortcuts.call_hand", "Angkat tangan"),
    ("shortcuts.call_mute", "Bisukan/bunyikan"),
    ("shortcuts.calls", "Panggilan"),
    ("shortcuts.chat_info", "Buka info chat"),
    ("shortcuts.close_chat", "Tutup chat"),
    ("shortcuts.edit_last", "Edit pesan terakhir"),
    ("shortcuts.emoji_panel", "Panel emoji"),
    ("shortcuts.mark_unread", "Tandai sebagai belum dibaca"),
    ("shortcuts.mute", "Bisukan"),
    ("shortcuts.new_chat", "Chat baru"),
    ("shortcuts.new_group", "Grup baru"),
    ("shortcuts.next_chat", "Chat berikutnya"),
    ("shortcuts.ok", "OKE"),
    ("shortcuts.open_settings", "Pengaturan"),
    ("shortcuts.pin", "Sematkan chat"),
    ("shortcuts.prev_chat", "Chat sebelumnya"),
    ("shortcuts.profile_about", "Profil dan Info"),
    ("shortcuts.search", "Cari"),
    ("shortcuts.search_chat", "Cari chat"),
    ("shortcuts.search_in_chat", "Cari di chat"),
    ("shortcuts.send_ptt", "Kirim PTT"),
    ("shortcuts.sticker_panel", "Panel stiker"),
    ("shortcuts.title", "Pintasan keyboard"),
    ("shortcuts.voice_speed_down", "Turunkan kecepatan suara"),
    ("shortcuts.voice_speed_up", "Naikkan kecepatan suara"),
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
    ("viewer.previous", "Sebelumnya"),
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
            assert_eq!(table.len(), 1441, "central catalog key count");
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
        // (195), with no key in two tables: a duplicate would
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
        assert_eq!(seen.len(), 1677, "1482 egui keys plus 195 GPUI-only");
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
        // fold into the same check, and a static form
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
        // a cfg_attr path fails. The manifest surface
        // is pinned too (target discovery off, the one
        // binary target, no build script declared or
        // present), so no unscanned file compiles
        // through a target or a build script either.
        check_manifest(include_str!("../Cargo.toml"))
            .unwrap_or_else(|error| panic!("manifest surface drifted: {error}"));
        assert!(
            !std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/build.rs")).exists(),
            "a build.rs compiles unscanned by the lookup guards"
        );
        for config in [
            "/.cargo/config.toml",
            "/.cargo/config",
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
        // Deliberate fallback probes name keys no table
        // carries, to pin that a lookup returns the key
        // itself. Each allowance is an exact count: one
        // more site naming the probe key, anywhere, is
        // asserted like any other lookup and fails.
        let mut allowance = [
            ("i18n.rs", "central", "no.such.key", 3usize),
            ("calls.rs", "calls", "no.such.key", 1),
            ("communities.rs", "communities", "no.such.key", 1),
            ("status.rs", "status", "updates.nope", 1),
        ];
        let mut checked = 0;
        for (file, owner, key) in &keys {
            if let Some((_, _, _, left)) =
                allowance.iter_mut().find(|(probe_file, probe_owner, probe_key, left)| {
                    probe_file == file && probe_owner == owner && probe_key == key && *left > 0
                })
            {
                *left -= 1;
                continue;
            }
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
        assert!(
            allowance.iter().all(|(_, _, _, left)| *left == 0),
            "a fallback probe allowance went unused; update the exact counts"
        );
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
        assert_eq!(checked, 2312, "statically named lookup keys scanned");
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
        assert_eq!(keys.len(), 41, "every bypass form captured: {keys:?}");
        assert_eq!(
            keys.iter().filter(|(_, owner, key)| owner == "central" && key == "call.admit").count(),
            35,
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
        assert!(ast_lookup_keys(byte_key).is_err(), "byte string key rejected");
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
    }

    // ------------------------------------------------------------
    // AST lookup guard. The text scan this replaced kept
    // missing ordinary Rust forms (plain module paths,
    // alias chains, re-exports, macro wrappers, indirect
    // static keys), one critic round per form. This guard
    // parses every scanned source with syn, resolves the
    // callee of every call through imports, aliases,
    // re-exports, function-pointer and closure bindings,
    // crate-defined wrappers (a parameter flowing into a
    // lookup, free function, method or macro_rules) and
    // folds every statically named key argument (literal,
    // let/const/static binding in any file, branch, array
    // or tuple or struct field, concat, fully literal
    // format, a crate function returning a static key).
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

    type Owner = String;
    type ModulePath = Vec<String>;
    // (file, value, declared type, element type)
    type ConstDef = (String, syn::Expr, Option<String>, Option<String>);
    // (arity, param index, owner, impl type, file)
    type MethodFlow = (usize, usize, Owner, Option<String>, String);
    type LookupKeys = (Vec<(String, Owner, String)>, Vec<(String, String)>, Vec<String>);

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
                    a.extend(b);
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
        elems: Option<Vec<Bound>>,
        fields: Option<Vec<(String, Bound)>>,
        closure: Option<(Vec<Option<String>>, syn::Expr)>,
        // The nominal type this binding carries, and
        // its element type for a collection, so a
        // method call resolves to the impl it names
        // instead of every same-named method in the
        // crate.
        type_name: Option<String>,
        elem_type: Option<String>,
    }

    #[derive(Clone)]
    struct FnDef {
        file: String,
        module: ModulePath,
        name: String,
        arity: usize,
        params: Vec<Option<String>>,
        body: Option<syn::Block>,
        is_method: bool,
        self_type: Option<String>,
        return_type: Option<String>,
        return_elem: Option<String>,
    }

    #[derive(Clone)]
    struct MacroDef {
        file: String,
        metavars: Vec<String>,
        // (owner, metavar feeding the key) per lookup in
        // the body, plus literal keys named in the body.
        wrappers: Vec<(Owner, String)>,
        literal_keys: Vec<(Owner, String)>,
        comma_separated: bool,
        declares_module: bool,
    }

    struct Guard {
        files: Vec<(String, syn::File)>,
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
        fns: HashMap<(ModulePath, String), Vec<FnDef>>,
        methods: HashMap<String, Vec<FnDef>>,
        macros: HashMap<String, MacroDef>,
        // (module, name, arity) to (param index, owner).
        fn_wrappers: HashMap<(ModulePath, String, usize), Vec<(usize, Owner)>>,
        // Method name to (arity, param index, owner,
        // impl type, file).
        method_wrappers: HashMap<String, Vec<MethodFlow>>,
    }

    fn ident_name(ident: &syn::Ident) -> String {
        // Raw identifiers name the same module or item:
        // r#virtual is the virtual module and file.
        ident.to_string().strip_prefix("r#").map(str::to_owned).unwrap_or_else(|| ident.to_string())
    }

    fn path_segments(path: &syn::Path) -> Vec<String> {
        path.segments.iter().map(|segment| ident_name(&segment.ident)).collect()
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
                fns: HashMap::new(),
                methods: HashMap::new(),
                macros: HashMap::new(),
                fn_wrappers: HashMap::new(),
                method_wrappers: HashMap::new(),
            };
            for (file, source) in sources {
                let parsed = syn::parse_file(source)
                    .map_err(|error| format!("{file} does not parse: {error}"))?;
                let module = module_of_file(file);
                if module.len() == 2 {
                    guard.top_modules.insert(module[1].clone());
                }
                guard.files.push(((*file).to_owned(), parsed));
            }
            // Collect declarations. Uses resolve in a
            // second pass, once every re-export stands.
            let mut pending_uses: Vec<(String, ModulePath, syn::ItemUse)> = Vec::new();
            for index in 0..guard.files.len() {
                let (file, parsed) = &guard.files[index];
                let file = file.clone();
                let module = module_of_file(&file);
                let items = parsed.items.clone();
                guard.collect_items(&file, &module, &items, &mut pending_uses);
            }
            for (file, module, item) in pending_uses {
                guard.record_use(&file, &module, &item);
            }
            guard.compute_wrappers();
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
                        let type_name = match &*item.self_ty {
                            syn::Type::Path(path) => {
                                path.path.segments.last().map(|s| s.ident.to_string())
                            }
                            _ => None,
                        };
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
                                            (type_name.clone(), constant.ident.to_string()),
                                            (
                                                file.to_owned(),
                                                constant.expr.clone(),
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
                        self.trait_names.insert(item.ident.to_string());
                        for trait_item in &item.items {
                            if let syn::TraitItem::Fn(method) = trait_item {
                                self.record_fn(
                                    file,
                                    module,
                                    &method.sig,
                                    method.default.as_ref(),
                                    true,
                                    Some(item.ident.to_string()),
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
                            (module.clone(), item.ident.to_string()),
                            (file.to_owned(), (*item.expr).clone(), declared, elem),
                        );
                    }
                    syn::Item::Static(item) => {
                        let (declared, elem) = type_names(&item.ty);
                        self.consts.insert(
                            (module.clone(), item.ident.to_string()),
                            (file.to_owned(), (*item.expr).clone(), declared, elem),
                        );
                    }
                    syn::Item::Struct(item) => {
                        if let syn::Fields::Named(fields) = &item.fields {
                            for field in &fields.named {
                                if let Some(ident) = &field.ident {
                                    self.struct_fields.insert(
                                        (item.ident.to_string(), ident.to_string()),
                                        type_names(&field.ty),
                                    );
                                }
                            }
                        }
                    }
                    syn::Item::Macro(item) => {
                        if let Some(ident) = &item.ident {
                            if item.mac.path.is_ident("macro_rules") {
                                let definition = parse_macro_def(file, &item.mac.tokens);
                                self.macros.insert(ident.to_string(), definition);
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
            // Nested items (a fn or use inside a body)
            // register under the enclosing module; the
            // approximation only widens resolution, which
            // fails closed.
            fn walk(
                guard: &mut Guard,
                file: &str,
                module: &ModulePath,
                block: &syn::Block,
                pending: &mut Vec<(String, ModulePath, syn::ItemUse)>,
            ) {
                let mut items = Vec::new();
                for stmt in &block.stmts {
                    if let syn::Stmt::Item(item) = stmt {
                        items.push(item.clone());
                    }
                }
                if !items.is_empty() {
                    guard.collect_items(file, module, &items, pending);
                }
            }
            walk(self, file, module, block, pending_uses);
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
            let params: Vec<Option<String>> = sig
                .inputs
                .iter()
                .map(|input| match input {
                    syn::FnArg::Receiver(_) => Some("self".to_owned()),
                    syn::FnArg::Typed(typed) => match &*typed.pat {
                        syn::Pat::Ident(pat) => Some(pat.ident.to_string()),
                        _ => None,
                    },
                })
                .collect();
            let (return_type, return_elem) = match &sig.output {
                syn::ReturnType::Type(_, ty) => type_names(ty),
                syn::ReturnType::Default => (None, None),
            };
            let definition = FnDef {
                file: file.to_owned(),
                module: module.clone(),
                name: sig.ident.to_string(),
                arity: sig.inputs.len(),
                params,
                body: body.cloned(),
                is_method,
                self_type,
                return_type,
                return_elem,
            };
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
                next.push(path.ident.to_string());
                flatten_use_tree(&path.tree, &next, out);
            }
            syn::UseTree::Name(name) => {
                if name.ident == "self" {
                    out.push((prefix.to_vec(), prefix.last().cloned()));
                } else {
                    let mut target = prefix.to_vec();
                    target.push(name.ident.to_string());
                    out.push((target, Some(name.ident.to_string())));
                }
            }
            syn::UseTree::Rename(rename) => {
                if rename.ident == "self" {
                    out.push((prefix.to_vec(), Some(rename.rename.to_string())));
                } else {
                    let mut target = prefix.to_vec();
                    target.push(rename.ident.to_string());
                    out.push((target, Some(rename.rename.to_string())));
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
                segments.push(ident.to_string());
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
        let mut comma_separated = true;
        let mut wrappers = Vec::new();
        let mut literal_keys = Vec::new();
        let mut at = 0;
        while at < trees.len() {
            let Some(proc_macro2::TokenTree::Group(pattern)) = trees.get(at) else {
                at += 1;
                continue;
            };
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
                                metavars.push(name.to_string());
                                cursor += 2;
                                continue;
                            }
                        }
                        proc_macro2::TokenTree::Punct(p) if p.as_char() == ';' => {
                            comma_separated = false;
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
                                        out.push(name.to_string());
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
            wrappers,
            literal_keys,
            comma_separated,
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
            for _ in 0..16 {
                let mut changed = false;
                let free: Vec<FnDef> =
                    self.fns.values().flat_map(|defs| defs.iter().cloned()).collect();
                for definition in free {
                    if is_terminal_fn(&definition.module, &definition.name) {
                        continue;
                    }
                    let Some(body) = &definition.body else {
                        continue;
                    };
                    let flows = self.param_flows(&definition, body);
                    if flows.is_empty() {
                        continue;
                    }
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
                            changed = true;
                        }
                    }
                }
                let methods: Vec<FnDef> =
                    self.methods.values().flat_map(|defs| defs.iter().cloned()).collect();
                for definition in methods {
                    let Some(body) = &definition.body else {
                        continue;
                    };
                    let flows = self.param_flows(&definition, body);
                    if flows.is_empty() {
                        continue;
                    }
                    let entry = self.method_wrappers.entry(definition.name.clone()).or_default();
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
                            changed = true;
                        }
                    }
                }
                if !changed {
                    break;
                }
            }
        }

        /// Which parameters of `definition` flow into a
        /// lookup in its body, with the lookup's owner.
        fn param_flows(&self, definition: &FnDef, body: &syn::Block) -> Vec<(usize, Owner)> {
            let mut walker = Walker::new(self, &definition.file, definition.module.clone());
            for (index, param) in definition.params.iter().enumerate() {
                if let Some(param) = param {
                    walker.param_names.insert(param.clone(), index);
                }
            }
            walker.flow_mode = true;
            walker.walk_block(body);
            walker.flows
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
        keys: Vec<(String, Owner, String)>,
        templates: Vec<(String, String)>,
        errors: Vec<String>,
        depth: usize,
        return_stack: HashSet<String>,
        self_types: Vec<Option<String>>,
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
                keys: Vec::new(),
                templates: Vec::new(),
                errors: Vec::new(),
                depth: 0,
                return_stack: HashSet::new(),
                self_types: Vec::new(),
            }
        }

        fn lookup_env(&self, name: &str) -> Option<&Bound> {
            let floor = self.barriers.last().copied().unwrap_or(0);
            self.env[floor..].iter().rev().find_map(|frame| frame.get(name))
        }

        fn bind(&mut self, name: String, bound: Bound) {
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
                for ((wrapper_module, wrapper_name, _), flows) in &self.guard.fn_wrappers {
                    if wrapper_module == module && wrapper_name == &name[0] {
                        for (param, owner) in flows {
                            found.push(Callee { owner: owner.clone(), key_args: vec![*param] });
                        }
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
                    let segments = path_segments(&path.path);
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
                        call.method.to_string().as_str(),
                        "into" | "to_owned" | "to_string" | "as_str" | "clone"
                    ) =>
                {
                    self.param_references(&call.receiver)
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
                                    if let Some(index) = params.get(&ident.to_string()) {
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
                let segments = path_segments(&path.path);
                if segments == ["self"] {
                    return self.self_types.last().cloned().flatten();
                }
            }
            self.classify(expr).type_name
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

        fn process_call(&mut self, func: &syn::Expr, args: &[syn::Expr]) {
            // UFCS: Go::go(&go, "call.admit", l) names
            // the method wrapper without a receiver dot.
            if let syn::Expr::Path(path) = func {
                let segments = path_segments(&path.path);
                if segments.len() >= 2 {
                    let owner = &segments[segments.len() - 2];
                    let method = &segments[segments.len() - 1];
                    if owner.chars().next().is_some_and(char::is_uppercase)
                        && self.guard.method_wrappers.contains_key(method)
                    {
                        let flows =
                            self.guard.method_wrappers.get(method).cloned().unwrap_or_default();
                        for (arity, param, flow_owner, self_type, _) in flows {
                            if arity == args.len()
                                && param >= 1
                                && (self_type.as_deref() == Some(owner.as_str())
                                    || self_type
                                        .as_ref()
                                        .is_some_and(|name| self.guard.trait_names.contains(name)))
                            {
                                if let Some(arg) = args.get(param) {
                                    let arg = arg.clone();
                                    self.record_key_arg(&flow_owner, &arg);
                                }
                            }
                        }
                        return;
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
                    // An unplaced callee with a lookup's
                    // name and a static key fails closed;
                    // any other unknown call is runtime
                    // territory the dotted inventory covers
                    // where its literal is named.
                    if let Some(name) = callee_name(func) {
                        if matches!(
                            name.as_str(),
                            "t" | "tf" | "try_t" | "plural" | "s" | "sf" | "label" | "tr"
                        ) {
                            if let Some(first) = args.first() {
                                if matches!(self.eval_key(first), Ok(KeyEval::Keys(_))) {
                                    self.errors.push(format!(
                                        "{}: unrecognised lookup form {name}(..) \
                                         naming a static key",
                                        self.file
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }

        fn callees_for_expr(&mut self, func: &syn::Expr, arg_count: usize) -> Option<Vec<Callee>> {
            match func {
                syn::Expr::Path(path) => {
                    let segments = path_segments(&path.path);
                    if segments.len() == 1 {
                        if let Some(bound) = self.lookup_env(&segments[0]).cloned() {
                            if bound.callee.is_some() {
                                return bound.callee;
                            }
                        }
                    }
                    self.callees_for_path(&segments, arg_count)
                }
                syn::Expr::Paren(inner) => self.callees_for_expr(&inner.expr, arg_count),
                syn::Expr::Group(inner) => self.callees_for_expr(&inner.expr, arg_count),
                syn::Expr::Cast(inner) => self.callees_for_expr(&inner.expr, arg_count),
                syn::Expr::Reference(inner) => self.callees_for_expr(&inner.expr, arg_count),
                syn::Expr::Block(block) => block.block.stmts.last().and_then(|stmt| match stmt {
                    syn::Stmt::Expr(expr, None) => {
                        let expr = expr.clone();
                        self.callees_for_expr(&expr, arg_count)
                    }
                    _ => None,
                }),
                syn::Expr::Index(index) => {
                    let bound = self.classify(&index.expr);
                    let elems = bound.elems?;
                    match literal_index(&index.index) {
                        Some(at) => elems.get(at).and_then(|elem| elem.callee.clone()),
                        None => Some(
                            elems.iter().filter_map(|elem| elem.callee.clone()).flatten().collect(),
                        ),
                    }
                }
                syn::Expr::Field(field) => {
                    let bound = self.classify(&field.base);
                    match &field.member {
                        syn::Member::Named(name) => bound
                            .fields
                            .and_then(|fields| {
                                fields
                                    .into_iter()
                                    .find(|(field_name, _)| field_name == &name.to_string())
                            })
                            .and_then(|(_, bound)| bound.callee),
                        syn::Member::Unnamed(index) => bound
                            .elems
                            .and_then(|elems| elems.into_iter().nth(index.index as usize))
                            .and_then(|bound| bound.callee),
                    }
                }
                syn::Expr::Closure(closure) => {
                    let bound = self.classify(func);
                    let _ = closure;
                    bound.callee
                }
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
                        None
                    } else {
                        Some(found)
                    }
                }
                syn::Expr::Call(call) => {
                    // A function returning a lookup or a
                    // wrapper: get()("call.admit", l).
                    let mut found = Vec::new();
                    if let syn::Expr::Path(path) = &*call.func {
                        let segments = path_segments(&path.path);
                        if let Some(definitions) = self.fn_definitions(&segments, call.args.len()) {
                            for definition in definitions {
                                if let Some(body) = &definition.body {
                                    let mut returns = Vec::new();
                                    collect_returns(body, &mut returns);
                                    for returned in returns {
                                        if let Some(callees) =
                                            self.callees_for_expr(&returned, arg_count)
                                        {
                                            found.extend(callees);
                                        }
                                    }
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
                    // A method returning a lookup.
                    let method = call.method.to_string();
                    let receiver = (*call.receiver).clone();
                    let definitions = self.select_method_defs(&method, call.args.len(), &receiver);
                    let mut found = Vec::new();
                    for definition in definitions {
                        if let Some(body) = &definition.body {
                            let mut returns = Vec::new();
                            collect_returns(body, &mut returns);
                            for returned in returns {
                                if let Some(callees) = self.callees_for_expr(&returned, arg_count) {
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
                _ => None,
            }
        }

        fn process_method(&mut self, call: &syn::ExprMethodCall) {
            let method = call.method.to_string();
            let Some(flows) = self.guard.method_wrappers.get(&method).cloned() else {
                return;
            };
            let args: Vec<syn::Expr> = call.args.iter().cloned().collect();
            let receiver_type = self.receiver_type(&call.receiver);
            let same_file = flows.iter().any(|(_, _, _, _, file)| *file == self.file);
            for (arity, param, owner, self_type, file) in flows {
                if arity != args.len() + 1 || param < 1 {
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
                    if let Some(arg) = args.get(param - 1) {
                        let arg = arg.clone();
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
                .map(|segment| segment.ident.to_string())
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
                if !definition.wrappers.is_empty() {
                    if !definition.comma_separated && definition.metavars.len() > 1 {
                        self.errors.push(format!(
                            "{}: lookup macro {name}! has a pattern the guard cannot map",
                            self.file
                        ));
                        return;
                    }
                    let args = split_token_commas(&mac.tokens);
                    for (owner, metavar) in &definition.wrappers {
                        let Some(position) =
                            definition.metavars.iter().position(|name| name == metavar)
                        else {
                            continue;
                        };
                        if let Some(arg) = args.get(position) {
                            match syn::parse2::<syn::Expr>(arg.clone()) {
                                Ok(expr) => self.record_key_arg(owner, &expr),
                                Err(_) => self.errors.push(format!(
                                    "{}: lookup macro {name}! argument does not parse",
                                    self.file
                                )),
                            }
                        }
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
                                out.push((ident.to_string(), group.stream()));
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
                    let args = split_token_commas(&inner);
                    for (owner, metavar) in &definition.wrappers {
                        if let Some(position) =
                            definition.metavars.iter().position(|name| name == metavar)
                        {
                            if let Some(arg) = args.get(position) {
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

    fn callee_name(func: &syn::Expr) -> Option<String> {
        match func {
            syn::Expr::Path(path) => {
                path.path.segments.last().map(|segment| segment.ident.to_string())
            }
            syn::Expr::Paren(inner) => callee_name(&inner.expr),
            syn::Expr::Group(inner) => callee_name(&inner.expr),
            syn::Expr::Cast(inner) => callee_name(&inner.expr),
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
        fn eval_key(&mut self, expr: &syn::Expr) -> Result<KeyEval, String> {
            self.depth += 1;
            if self.depth > 64 {
                self.depth -= 1;
                return Err("key expression folds too deep".into());
            }
            let result = self.eval_key_inner(expr);
            self.depth -= 1;
            result
        }

        fn eval_key_inner(&mut self, expr: &syn::Expr) -> Result<KeyEval, String> {
            match expr {
                syn::Expr::Lit(lit) => match &lit.lit {
                    syn::Lit::Str(value) => Ok(KeyEval::Keys(vec![value.value()])),
                    _ => Err("a non-string literal names a lookup key".into()),
                },
                syn::Expr::Paren(inner) => self.eval_key(&inner.expr),
                syn::Expr::Group(inner) => self.eval_key(&inner.expr),
                syn::Expr::Reference(inner) => self.eval_key(&inner.expr),
                syn::Expr::Cast(inner) => self.eval_key(&inner.expr),
                syn::Expr::Unary(inner) => self.eval_key(&inner.expr),
                syn::Expr::Await(inner) => self.eval_key(&inner.base),
                syn::Expr::Try(inner) => self.eval_key(&inner.expr),
                syn::Expr::Block(block) => self.eval_block(&block.block),
                syn::Expr::Unsafe(block) => self.eval_block(&block.block),
                syn::Expr::If(branch) => {
                    let mut result = self.eval_block(&branch.then_branch)?;
                    if let Some((_, otherwise)) = &branch.else_branch {
                        result = result.merge(self.eval_key(otherwise)?);
                    }
                    Ok(result)
                }
                syn::Expr::Match(branch) => {
                    let mut result = KeyEval::Runtime;
                    for arm in &branch.arms {
                        result = result.merge(self.eval_key(&arm.body)?);
                    }
                    Ok(result)
                }
                syn::Expr::Path(path) => self.eval_path(&path_segments(&path.path)),
                syn::Expr::Index(index) => {
                    let bound = self.classify(&index.expr);
                    match bound.elems {
                        Some(elems) => match literal_index(&index.index) {
                            Some(at) => match elems.get(at) {
                                Some(elem) => Ok(elem.keys.clone().unwrap_or(KeyEval::Runtime)),
                                None => Err("a key array index stands out of range".into()),
                            },
                            None => {
                                let mut result = KeyEval::Runtime;
                                for elem in elems {
                                    if let Some(keys) = elem.keys {
                                        result = result.merge(keys);
                                    }
                                }
                                Ok(result)
                            }
                        },
                        None => self.runtime_or_error(expr),
                    }
                }
                syn::Expr::Field(field) => {
                    let bound = self.classify(&field.base);
                    let found = match &field.member {
                        syn::Member::Named(name) => bound.fields.and_then(|fields| {
                            fields
                                .into_iter()
                                .find(|(field_name, _)| field_name == &name.to_string())
                                .map(|(_, bound)| bound)
                        }),
                        syn::Member::Unnamed(index) => bound
                            .elems
                            .and_then(|elems| elems.into_iter().nth(index.index as usize)),
                    };
                    match found {
                        Some(bound) => Ok(bound.keys.unwrap_or(KeyEval::Runtime)),
                        None => self.runtime_or_error(expr),
                    }
                }
                syn::Expr::MethodCall(call) => {
                    let method = call.method.to_string();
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
                            | "unwrap"
                            | "filter"
                    ) && call.args.len() <= 1
                    {
                        return self.eval_key(&call.receiver);
                    }
                    // Option/Result combinators keep the
                    // receiver's static keys and add the
                    // fallback's, so title_key().unwrap_or(k)
                    // folds both sides.
                    if matches!(method.as_str(), "unwrap_or" | "or" | "expect")
                        && call.args.len() == 1
                    {
                        let receiver = self.eval_key(&call.receiver)?;
                        if method == "expect" {
                            return Ok(receiver);
                        }
                        return Ok(receiver.merge(self.eval_key(&call.args[0])?));
                    }
                    if matches!(method.as_str(), "unwrap_or_else" | "or_else" | "map" | "and_then")
                        && call.args.len() == 1
                    {
                        let receiver = self.eval_key(&call.receiver)?;
                        if let syn::Expr::Closure(closure) = &call.args[0] {
                            self.env.push(HashMap::new());
                            for input in &closure.inputs {
                                if let syn::Pat::Ident(ident) = input {
                                    self.bind(
                                        ident.ident.to_string(),
                                        Bound { keys: Some(receiver.clone()), ..Bound::default() },
                                    );
                                }
                            }
                            let folded = self.eval_key(&closure.body);
                            self.env.pop();
                            let folded = folded?;
                            return Ok(if matches!(method.as_str(), "map" | "and_then") {
                                folded
                            } else {
                                receiver.merge(folded)
                            });
                        }
                        return self.runtime_or_error(expr);
                    }
                    if method == "collect" && call.args.is_empty() {
                        let bound = self.classify(&call.receiver);
                        if let Some(elems) = bound.elems {
                            let mut folded = String::new();
                            let mut all_static = true;
                            for elem in elems {
                                match elem.keys {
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
                    }
                    // A crate method returning a static key.
                    let receiver = (*call.receiver).clone();
                    let definitions = self.select_method_defs(&method, call.args.len(), &receiver);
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
                            return Ok(match result {
                                KeyEval::Keys(keys) if !keys.iter().any(|key| key_shaped(key)) => {
                                    KeyEval::Runtime
                                }
                                other => other,
                            });
                        }
                    }
                    self.runtime_or_error(expr)
                }
                syn::Expr::Call(call) => {
                    // Some/Ok wrap the key a label_key-style
                    // method returns; the inner value folds.
                    if call.args.len() == 1 {
                        if let syn::Expr::Path(path) = &*call.func {
                            let segments = path_segments(&path.path);
                            if matches!(segments.last().map(String::as_str), Some("Some" | "Ok")) {
                                return self.eval_key(&call.args[0]);
                            }
                        }
                    }
                    // String constructors fold their
                    // argument: String::from("call.") +
                    // "admit" names the whole key.
                    if call.args.len() == 1 {
                        if let syn::Expr::Path(path) = &*call.func {
                            let segments = path_segments(&path.path);
                            match segments.last().map(String::as_str) {
                                Some("from" | "into") => {
                                    return self.eval_key(&call.args[0]);
                                }
                                Some("from_iter") => {
                                    let bound = self.classify(&call.args[0]);
                                    if let Some(elems) = bound.elems {
                                        let mut folded = String::new();
                                        for elem in elems {
                                            match elem.keys {
                                                Some(KeyEval::Keys(keys)) if keys.len() == 1 => {
                                                    folded.push_str(&keys[0]);
                                                }
                                                _ => {
                                                    return self.runtime_or_error(expr);
                                                }
                                            }
                                        }
                                        return Ok(KeyEval::Keys(vec![folded]));
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    // A closure returning a static key.
                    let bound = self.classify(&call.func);
                    if let Some((params, body)) = bound.closure.clone() {
                        self.env.push(HashMap::new());
                        for (index, param) in params.iter().enumerate() {
                            if let Some(param) = param {
                                let value = match call.args.get(index) {
                                    Some(arg) => {
                                        let arg = arg.clone();
                                        Bound { keys: self.eval_key(&arg).ok(), ..Bound::default() }
                                    }
                                    None => Bound::default(),
                                };
                                self.bind(param.clone(), value);
                            }
                        }
                        let result = self.eval_key(&body);
                        self.env.pop();
                        return result;
                    }
                    if let syn::Expr::Path(path) = &*call.func {
                        let segments = path_segments(&path.path);
                        if let Some(definitions) = self.fn_definitions(&segments, call.args.len()) {
                            let mut result = KeyEval::Runtime;
                            for definition in definitions {
                                result = result.merge(self.eval_fn_returns(&definition)?);
                            }
                            return Ok(match result {
                                KeyEval::Keys(keys) if !keys.iter().any(|key| key_shaped(key)) => {
                                    KeyEval::Runtime
                                }
                                other => other,
                            });
                        }
                    }
                    self.runtime_or_error(expr)
                }
                syn::Expr::Macro(mac) => self.eval_macro_key(&mac.mac),
                syn::Expr::Binary(binary) if matches!(binary.op, syn::BinOp::Add(_)) => {
                    let left = self.eval_key(&binary.left)?;
                    let right = self.eval_key(&binary.right)?;
                    match (left, right) {
                        (KeyEval::Keys(a), KeyEval::Keys(b)) if a.len() == 1 && b.len() == 1 => {
                            Ok(KeyEval::Keys(vec![format!("{}{}", a[0], b[0])]))
                        }
                        (KeyEval::Runtime, _) | (_, KeyEval::Runtime) => Ok(KeyEval::Runtime),
                        _ => Err("a concatenated key does not fold".into()),
                    }
                }
                _ => self.runtime_or_error(expr),
            }
        }

        fn runtime_or_error(&mut self, expr: &syn::Expr) -> Result<KeyEval, String> {
            // A static literal inside a form the guard
            // cannot fold fails loud; a form with no
            // literal is a genuinely runtime key.
            let mut literals = Vec::new();
            collect_string_literals(expr, &mut literals);
            if literals.iter().any(|literal| key_shaped(literal)) {
                Err(format!("unrecognised static key form naming {}", literals.join(", ")))
            } else {
                Ok(KeyEval::Runtime)
            }
        }

        fn eval_block(&mut self, block: &syn::Block) -> Result<KeyEval, String> {
            self.env.push(HashMap::new());
            let mut result = Ok(KeyEval::Runtime);
            for stmt in &block.stmts {
                match stmt {
                    syn::Stmt::Local(local) => {
                        if let Some(init) = &local.init {
                            let bound = self.classify(&init.expr);
                            self.bind_pattern(&local.pat, bound);
                        }
                    }
                    syn::Stmt::Expr(expr, None) => {
                        result = self.eval_key(expr);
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
                    return Ok(bound.keys.unwrap_or(KeyEval::Runtime));
                }
                if self.param_names.contains_key(&segments[0]) {
                    return Ok(KeyEval::Runtime);
                }
            }
            // Associated consts: Type::KEY, Self::KEY.
            if segments.len() >= 2 {
                let (type_name, name) =
                    (segments[segments.len() - 2].clone(), segments[segments.len() - 1].clone());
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
                    self.guard.assoc_consts.get(&(type_name, name)).cloned()
                {
                    return self.eval_const_expr(&file, &expr);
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

        fn eval_const_expr(&mut self, file: &str, expr: &syn::Expr) -> Result<KeyEval, String> {
            let saved_file = std::mem::replace(&mut self.file, file.to_owned());
            let saved_module = std::mem::replace(&mut self.module, module_of_file(file));
            let saved_env = std::mem::replace(&mut self.env, vec![HashMap::new()]);
            let saved_barriers = std::mem::take(&mut self.barriers);
            let result = self.eval_key(expr);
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

        /// The static keys a crate function can return:
        /// its tail expression and every return, folded
        /// in its own module with runtime parameters.
        fn eval_fn_returns(&mut self, definition: &FnDef) -> Result<KeyEval, String> {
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
            let Some(body) = &definition.body else {
                self.return_stack.remove(&identity);
                return Ok(KeyEval::Runtime);
            };
            let mut returns = Vec::new();
            collect_returns(body, &mut returns);
            let saved_file = std::mem::replace(&mut self.file, definition.file.clone());
            let saved_module = std::mem::replace(&mut self.module, definition.module.clone());
            let saved_env = std::mem::replace(&mut self.env, vec![HashMap::new()]);
            let saved_barriers = std::mem::take(&mut self.barriers);
            for param in definition.params.iter().flatten() {
                self.bind(
                    param.clone(),
                    Bound { keys: Some(KeyEval::Runtime), ..Bound::default() },
                );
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
            self.return_stack.remove(&identity);
            result
        }

        fn eval_macro_key(&mut self, mac: &syn::Macro) -> Result<KeyEval, String> {
            let name = mac
                .path
                .segments
                .last()
                .map(|segment| segment.ident.to_string())
                .unwrap_or_default();
            let chunks = split_token_commas(&mac.tokens);
            match name.as_str() {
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
                "format" => {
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
                                let segments = path_segments(&path.path);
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

        fn classify(&mut self, expr: &syn::Expr) -> Bound {
            match expr {
                syn::Expr::Paren(inner) => self.classify(&inner.expr),
                syn::Expr::Group(inner) => self.classify(&inner.expr),
                syn::Expr::Reference(inner) => self.classify(&inner.expr),
                syn::Expr::Cast(inner) => {
                    let mut bound = self.classify(&inner.expr);
                    let (type_name, elem_type) = type_names(&inner.ty);
                    bound.type_name = type_name.or(bound.type_name);
                    bound.elem_type = elem_type.or(bound.elem_type);
                    bound
                }
                syn::Expr::Await(inner) => self.classify(&inner.base),
                syn::Expr::Try(inner) => {
                    let bound = self.classify(&inner.expr);
                    Bound {
                        type_name: bound.elem_type.clone().or(bound.type_name),
                        ..Bound::default()
                    }
                }
                syn::Expr::Array(array) => {
                    let elems: Vec<Bound> =
                        array.elems.iter().map(|elem| self.classify(elem)).collect();
                    let elem_type = elems.first().and_then(|elem| elem.type_name.clone());
                    Bound { elems: Some(elems), elem_type, ..Bound::default() }
                }
                syn::Expr::Tuple(tuple) => Bound {
                    elems: Some(tuple.elems.iter().map(|elem| self.classify(elem)).collect()),
                    ..Bound::default()
                },
                syn::Expr::Repeat(repeat) => {
                    let elem = self.classify(&repeat.expr);
                    let elem_type = elem.type_name.clone();
                    let count = literal_index(&repeat.len).unwrap_or(1);
                    Bound { elems: Some(vec![elem; count]), elem_type, ..Bound::default() }
                }
                syn::Expr::Struct(structure) => Bound {
                    type_name: path_segments(&structure.path).last().cloned(),
                    fields: Some(
                        structure
                            .fields
                            .iter()
                            .map(|field| {
                                let name = match &field.member {
                                    syn::Member::Named(name) => name.to_string(),
                                    syn::Member::Unnamed(index) => index.index.to_string(),
                                };
                                (name, self.classify(&field.expr))
                            })
                            .collect(),
                    ),
                    ..Bound::default()
                },
                syn::Expr::Closure(closure) => {
                    let params: Vec<Option<String>> = closure
                        .inputs
                        .iter()
                        .map(|pat| match pat {
                            syn::Pat::Ident(pat) => Some(pat.ident.to_string()),
                            syn::Pat::Type(typed) => match &*typed.pat {
                                syn::Pat::Ident(pat) => Some(pat.ident.to_string()),
                                _ => None,
                            },
                            _ => None,
                        })
                        .collect();
                    // Wrapper flows of the closure body.
                    let mut probe = Walker::new(self.guard, &self.file, self.module.clone());
                    probe.flow_mode = true;
                    for (index, param) in params.iter().enumerate() {
                        if let Some(param) = param {
                            probe.param_names.insert(param.clone(), index);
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
                    Bound {
                        callee,
                        closure: Some((params, (*closure.body).clone())),
                        ..Bound::default()
                    }
                }
                syn::Expr::Path(path) => {
                    let segments = path_segments(&path.path);
                    if segments == ["self"] {
                        return Bound {
                            type_name: self.self_types.last().cloned().flatten(),
                            ..Bound::default()
                        };
                    }
                    if segments.len() == 1 {
                        if let Some(bound) = self.lookup_env(&segments[0]).cloned() {
                            return bound;
                        }
                    }
                    // An associated const classifies
                    // through its value and declared type.
                    if segments.len() >= 2 {
                        let type_name = if segments[segments.len() - 2] == "Self" {
                            self.self_types.last().cloned().flatten()
                        } else {
                            Some(segments[segments.len() - 2].clone())
                        };
                        if let Some(type_name) = type_name {
                            if let Some((file, value, declared, elem)) = self
                                .guard
                                .assoc_consts
                                .get(&(type_name, segments[segments.len() - 1].clone()))
                                .cloned()
                            {
                                let mut bound = self.classify_const(&file, &value);
                                bound.type_name = declared.or(bound.type_name);
                                bound.elem_type = elem.or(bound.elem_type);
                                return bound;
                            }
                        }
                    }
                    // A const holding an array, tuple or
                    // struct classifies through its value.
                    let absolute = self.resolve_segments(&segments);
                    if absolute.len() >= 2 {
                        let (module, name) = absolute.split_at(absolute.len() - 1);
                        if let Some((file, value, declared, elem)) =
                            self.guard.consts.get(&(module.to_vec(), name[0].clone())).cloned()
                        {
                            let mut bound = self.classify_const(&file, &value);
                            bound.type_name = declared.or(bound.type_name);
                            bound.elem_type = elem.or(bound.elem_type);
                            return bound;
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
                        keys: self.eval_key(expr).ok(),
                        callee: self.callees_for_binding_path(&segments),
                        type_name,
                        ..Bound::default()
                    }
                }
                syn::Expr::Index(index) => {
                    let bound = self.classify(&index.expr);
                    match bound.elems {
                        Some(elems) => match literal_index(&index.index) {
                            Some(at) => elems.get(at).cloned().unwrap_or_default(),
                            None => Bound {
                                keys: Some(KeyEval::Keys(
                                    elems
                                        .iter()
                                        .filter_map(|elem| match &elem.keys {
                                            Some(KeyEval::Keys(keys)) => Some(keys.clone()),
                                            _ => None,
                                        })
                                        .flatten()
                                        .collect(),
                                )),
                                callee: Some(
                                    elems
                                        .iter()
                                        .filter_map(|elem| elem.callee.clone())
                                        .flatten()
                                        .collect(),
                                ),
                                type_name: elems.first().and_then(|elem| elem.type_name.clone()),
                                ..Bound::default()
                            },
                        },
                        None => Bound {
                            keys: self.eval_key(expr).ok(),
                            type_name: bound.elem_type,
                            ..Bound::default()
                        },
                    }
                }
                syn::Expr::Field(field) => {
                    let bound = self.classify(&field.base);
                    let found = match &field.member {
                        syn::Member::Named(name) => bound.fields.as_ref().and_then(|fields| {
                            fields
                                .iter()
                                .find(|(field_name, _)| field_name == &name.to_string())
                                .map(|(_, bound)| bound.clone())
                        }),
                        syn::Member::Unnamed(index) => bound
                            .elems
                            .as_ref()
                            .and_then(|elems| elems.get(index.index as usize).cloned()),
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
                                    .get(&(owner.clone(), name.to_string()))
                                    .cloned()
                                    .unwrap_or((None, None)),
                                _ => (None, None),
                            };
                            Bound {
                                keys: self.eval_key(expr).ok(),
                                type_name,
                                elem_type,
                                ..Bound::default()
                            }
                        }
                    }
                }
                syn::Expr::Macro(mac)
                    if mac.mac.path.segments.last().is_some_and(|s| s.ident == "vec") =>
                {
                    let elems: Vec<Bound> = split_token_commas(&mac.mac.tokens)
                        .iter()
                        .filter_map(|chunk| syn::parse2::<syn::Expr>(chunk.clone()).ok())
                        .map(|expr| self.classify(&expr))
                        .collect();
                    let elem_type = elems.first().and_then(|elem| elem.type_name.clone());
                    Bound {
                        type_name: Some("Vec".into()),
                        elems: Some(elems),
                        elem_type,
                        ..Bound::default()
                    }
                }
                syn::Expr::Call(call) => {
                    if let syn::Expr::Path(path) = &*call.func {
                        let segments = path_segments(&path.path);
                        match segments.last().map(String::as_str) {
                            Some("Some" | "Ok") if call.args.len() == 1 => {
                                let inner = self.classify(&call.args[0]);
                                return Bound {
                                    type_name: Some(segments[segments.len() - 1].clone()),
                                    elem_type: inner.type_name,
                                    ..Bound::default()
                                };
                            }
                            _ => {}
                        }
                        // A constructor or variant call
                        // carries its owner type.
                        if segments.len() >= 2 {
                            let owner = &segments[segments.len() - 2];
                            let last = &segments[segments.len() - 1];
                            if owner.chars().next().is_some_and(char::is_uppercase)
                                && (last.chars().next().is_some_and(char::is_uppercase)
                                    || matches!(
                                        last.as_str(),
                                        "new" | "default" | "from" | "build"
                                    ))
                            {
                                return Bound {
                                    type_name: Some(owner.clone()),
                                    ..Bound::default()
                                };
                            }
                        }
                        if let Some(definitions) = self.fn_definitions(&segments, call.args.len()) {
                            return Self::agreed_return(&definitions);
                        }
                    }
                    Bound::default()
                }
                syn::Expr::MethodCall(call) => {
                    let method = call.method.to_string();
                    let receiver = self.classify(&call.receiver);
                    match method.as_str() {
                        "clone" | "to_owned" | "as_ref" | "as_mut" | "as_deref"
                        | "as_deref_mut" | "deref" | "deref_mut" | "borrow" => {
                            return Bound {
                                type_name: receiver.type_name,
                                elem_type: receiver.elem_type,
                                ..Bound::default()
                            };
                        }
                        "iter" | "iter_mut" | "into_iter" | "keys" | "values" => {
                            return Bound {
                                elems: receiver.elems,
                                elem_type: receiver.elem_type.or(receiver.type_name),
                                ..Bound::default()
                            };
                        }
                        "cloned" | "copied" => {
                            return Bound {
                                elems: receiver.elems,
                                elem_type: receiver.elem_type,
                                ..Bound::default()
                            };
                        }
                        "next" | "first" | "last" | "get" | "pop" | "unwrap" | "expect"
                        | "remove" => {
                            return Bound { type_name: receiver.elem_type, ..Bound::default() };
                        }
                        "filter" | "map" | "filter_map" | "flat_map" | "enumerate" | "rev"
                        | "take" | "skip" | "chain" | "zip" => {
                            return Bound { elem_type: receiver.elem_type, ..Bound::default() };
                        }
                        _ => {}
                    }
                    let receiver_expr = (*call.receiver).clone();
                    let definitions =
                        self.select_method_defs(&method, call.args.len(), &receiver_expr);
                    if definitions.is_empty() {
                        Bound::default()
                    } else {
                        Self::agreed_return(&definitions)
                    }
                }
                syn::Expr::If(branch) => {
                    let then_bound = branch
                        .then_branch
                        .stmts
                        .last()
                        .and_then(|stmt| match stmt {
                            syn::Stmt::Expr(expr, None) => Some(self.classify(expr)),
                            _ => None,
                        })
                        .unwrap_or_default();
                    match &branch.else_branch {
                        Some((_, otherwise)) => {
                            let else_bound = self.classify(otherwise);
                            if then_bound.type_name == else_bound.type_name {
                                Bound {
                                    type_name: then_bound.type_name,
                                    elem_type: then_bound.elem_type,
                                    ..Bound::default()
                                }
                            } else {
                                Bound::default()
                            }
                        }
                        None => Bound::default(),
                    }
                }
                syn::Expr::Match(branch) => {
                    let mut agreed: Option<Option<String>> = None;
                    for arm in &branch.arms {
                        let bound = self.classify(&arm.body);
                        match &agreed {
                            None => agreed = Some(bound.type_name),
                            Some(current) if *current == bound.type_name => {}
                            Some(_) => return Bound::default(),
                        }
                    }
                    Bound { type_name: agreed.flatten(), ..Bound::default() }
                }
                syn::Expr::Block(block) => block
                    .block
                    .stmts
                    .last()
                    .and_then(|stmt| match stmt {
                        syn::Stmt::Expr(expr, None) => Some(self.classify(expr)),
                        _ => None,
                    })
                    .unwrap_or_default(),
                syn::Expr::Lit(lit) => match &lit.lit {
                    syn::Lit::Char(value) => Bound {
                        keys: Some(KeyEval::Keys(vec![value.value().to_string()])),
                        ..Bound::default()
                    },
                    _ => Bound { keys: self.eval_key(expr).ok(), ..Bound::default() },
                },
                _ => Bound { keys: self.eval_key(expr).ok(), ..Bound::default() },
            }
        }

        fn classify_const(&mut self, file: &str, value: &syn::Expr) -> Bound {
            if self.depth >= 64 {
                return Bound::default();
            }
            self.depth += 1;
            let saved_file = std::mem::replace(&mut self.file, file.to_owned());
            let saved_module = std::mem::replace(&mut self.module, module_of_file(file));
            let bound = self.classify(value);
            self.file = saved_file;
            self.module = saved_module;
            self.depth -= 1;
            bound
        }

        fn bind_pattern(&mut self, pat: &syn::Pat, bound: Bound) {
            match pat {
                syn::Pat::Ident(pat) => {
                    self.bind(pat.ident.to_string(), bound);
                }
                syn::Pat::Tuple(tuple) => {
                    if let Some(elems) = bound.elems {
                        for (pat, elem) in tuple.elems.iter().zip(elems) {
                            self.bind_pattern(pat, elem);
                        }
                    }
                }
                syn::Pat::Struct(structure) => {
                    if let Some(fields) = bound.fields {
                        for field in &structure.fields {
                            let name = match &field.member {
                                syn::Member::Named(name) => name.to_string(),
                                syn::Member::Unnamed(index) => index.index.to_string(),
                            };
                            if let Some((_, value)) =
                                fields.iter().find(|(field_name, _)| field_name == &name)
                            {
                                self.bind_pattern(&field.pat, value.clone());
                            }
                        }
                    }
                }
                syn::Pat::Type(typed) => {
                    let mut bound = bound;
                    if bound.type_name.is_none() {
                        let (type_name, elem_type) = type_names(&typed.ty);
                        bound.type_name = type_name;
                        bound.elem_type = elem_type;
                    }
                    self.bind_pattern(&typed.pat, bound);
                }
                syn::Pat::Reference(reference) => self.bind_pattern(&reference.pat, bound),
                syn::Pat::Or(or) => {
                    for case in &or.cases {
                        self.bind_pattern(case, bound.clone());
                    }
                }
                _ => {}
            }
        }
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
            let hole = after[..close].split(':').next().unwrap_or("");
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
                match expr.and_then(|expr| walker.eval_key(&expr).ok()) {
                    Some(KeyEval::Keys(keys)) if keys.len() == 1 => Some(keys[0].clone()),
                    _ => None,
                }
            };
            match value {
                Some(value) => folded.push_str(&value),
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
        fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
            self.module.push(ident_name(&item.ident));
            if let Some((_, items)) = &item.content {
                for item in items {
                    syn::visit::visit_item(self, item);
                }
            }
            self.module.pop();
        }

        fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
            let type_name = match &*item.self_ty {
                syn::Type::Path(path) => path.path.segments.last().map(|s| ident_name(&s.ident)),
                _ => None,
            };
            self.self_types.push(type_name);
            syn::visit::visit_item_impl(self, item);
            self.self_types.pop();
        }

        fn visit_item_trait(&mut self, item: &'ast syn::ItemTrait) {
            self.self_types.push(Some(item.ident.to_string()));
            syn::visit::visit_item_trait(self, item);
            self.self_types.pop();
        }

        fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
            self.barriers.push(self.env.len());
            self.env.push(HashMap::new());
            self.bind_inputs(&item.sig.inputs);
            syn::visit::visit_block(self, &item.block);
            self.env.pop();
            self.barriers.pop();
        }

        fn visit_impl_item_fn(&mut self, item: &'ast syn::ImplItemFn) {
            self.barriers.push(self.env.len());
            self.env.push(HashMap::new());
            self.bind_inputs(&item.sig.inputs);
            syn::visit::visit_block(self, &item.block);
            self.env.pop();
            self.barriers.pop();
        }

        fn visit_trait_item_fn(&mut self, item: &'ast syn::TraitItemFn) {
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
                syn::visit::visit_expr(self, &init.expr);
                if let Some((_, diverge)) = &init.diverge {
                    syn::visit::visit_expr(self, diverge);
                }
                if self.flow_mode {
                    if let syn::Pat::Ident(pat) = &local.pat {
                        if let Some(param) = self.param_references(&init.expr).first() {
                            self.alias_params.insert(pat.ident.to_string(), *param);
                        }
                    }
                }
                if !self.flow_mode {
                    let bound = self.classify(&init.expr);
                    self.bind_pattern(&local.pat, bound);
                }
            }
        }

        fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
            syn::visit::visit_expr(self, &item.expr);
            let bound = self.classify(&item.expr);
            self.bind(item.ident.to_string(), bound);
        }

        fn visit_item_static(&mut self, item: &'ast syn::ItemStatic) {
            syn::visit::visit_expr(self, &item.expr);
            let bound = self.classify(&item.expr);
            self.bind(item.ident.to_string(), bound);
        }

        fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
            let args: Vec<syn::Expr> = call.args.iter().cloned().collect();
            self.process_call(&call.func, &args);
            syn::visit::visit_expr(self, &call.func);
            for arg in &call.args {
                syn::visit::visit_expr(self, arg);
            }
        }

        fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
            self.process_method(call);
            syn::visit::visit_expr(self, &call.receiver);
            // An iterator closure parameter carries the
            // receiver's element type, so `rows.iter()
            // .map(|row| row.label_key())` resolves to
            // the row type's impl.
            let method = call.method.to_string();
            let element_closure = matches!(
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
            );
            for arg in &call.args {
                if element_closure {
                    if let syn::Expr::Closure(closure) = arg {
                        let receiver = self.classify(&call.receiver);
                        self.env.push(HashMap::new());
                        for (index, pat) in closure.inputs.iter().enumerate() {
                            let bound = if index == 0 {
                                Bound {
                                    keys: Some(KeyEval::Runtime),
                                    type_name: receiver.elem_type.clone(),
                                    ..Bound::default()
                                }
                            } else {
                                Bound { keys: Some(KeyEval::Runtime), ..Bound::default() }
                            };
                            self.bind_pattern(pat, bound);
                        }
                        syn::visit::visit_expr(self, &closure.body);
                        self.env.pop();
                        continue;
                    }
                }
                syn::visit::visit_expr(self, arg);
            }
        }

        fn visit_expr_macro(&mut self, mac: &'ast syn::ExprMacro) {
            self.process_macro(&mac.mac);
        }

        fn visit_stmt_macro(&mut self, mac: &'ast syn::StmtMacro) {
            self.process_macro(&mac.mac);
        }

        fn visit_item_macro(&mut self, item: &'ast syn::ItemMacro) {
            if item.mac.path.is_ident("macro_rules") {
                if let Some(ident) = &item.ident {
                    if !self.flow_mode {
                        if let Some(definition) = self.guard.macros.get(&ident.to_string()) {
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
            if let syn::Expr::Path(path) = &*assign.left {
                let segments = path_segments(&path.path);
                if segments.len() == 1 {
                    if self.flow_mode {
                        if let Some(param) = self.param_references(&assign.right).first() {
                            self.alias_params.insert(segments[0].clone(), *param);
                        }
                    }
                    if self.flow_mode {
                        return;
                    }
                    let bound = self.classify(&assign.right);
                    // Update the frame that holds the
                    // binding, else the current frame.
                    let floor = self.barriers.last().copied().unwrap_or(0);
                    let mut placed = false;
                    for frame in self.env[floor..].iter_mut().rev() {
                        if frame.contains_key(&segments[0]) {
                            frame.insert(segments[0].clone(), bound.clone());
                            placed = true;
                            break;
                        }
                    }
                    if !placed {
                        self.bind(segments[0].clone(), bound);
                    }
                }
            }
        }

        fn visit_expr_for_loop(&mut self, loop_expr: &'ast syn::ExprForLoop) {
            syn::visit::visit_expr(self, &loop_expr.expr);
            let bound = self.classify(&loop_expr.expr);
            let element = match bound.elems {
                Some(elems) => {
                    let mut keys = Vec::new();
                    for elem in &elems {
                        if let Some(KeyEval::Keys(elem_keys)) = &elem.keys {
                            keys.extend(elem_keys.clone());
                        }
                    }
                    Bound {
                        keys: if keys.is_empty() {
                            Some(KeyEval::Runtime)
                        } else {
                            Some(KeyEval::Keys(keys))
                        },
                        type_name: elems.first().and_then(|elem| elem.type_name.clone()),
                        ..Bound::default()
                    }
                }
                None => Bound {
                    keys: Some(KeyEval::Runtime),
                    type_name: bound.elem_type,
                    ..Bound::default()
                },
            };
            self.env.push(HashMap::new());
            self.bind_pattern(&loop_expr.pat, element);
            syn::visit::visit_block(self, &loop_expr.body);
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
            let bound = self.classify(&let_expr.expr);
            let element = Bound {
                type_name: bound.elem_type.clone().or(bound.type_name),
                ..Bound::default()
            };
            self.bind_pattern(&let_expr.pat, element);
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
                if let syn::FnArg::Typed(typed) = input {
                    let (type_name, elem_type) = type_names(&typed.ty);
                    self.bind_pattern(
                        &typed.pat,
                        Bound {
                            keys: Some(KeyEval::Runtime),
                            type_name,
                            elem_type,
                            ..Bound::default()
                        },
                    );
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
                .map(|segment| segment.ident.to_string())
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
    /// what it compiles.
    fn check_manifest(manifest: &str) -> Result<(), String> {
        let mut section = String::new();
        let mut bins = 0;
        let mut bin_path = String::new();
        let mut discovery_off: HashSet<&str> = HashSet::new();
        for line in manifest.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                section = line.trim_matches(|c| c == '[' || c == ']').to_owned();
                match section.as_str() {
                    "bin" => bins += 1,
                    "lib" | "example" | "test" | "bench" => {
                        return Err(format!("an unscanned [{section}] target stands"));
                    }
                    _ => {}
                }
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim().trim_matches('"');
            if section == "package" {
                if key == "build" {
                    return Err("a build script stands declared".into());
                }
                if matches!(key, "autobins" | "autoexamples" | "autotests" | "autobenches")
                    && value == "false"
                {
                    discovery_off.insert(match key {
                        "autobins" => "autobins",
                        "autoexamples" => "autoexamples",
                        "autotests" => "autotests",
                        _ => "autobenches",
                    });
                }
            }
            if section == "bin" && key == "path" {
                bin_path = value.to_owned();
            }
        }
        if discovery_off.len() != 4 {
            return Err("target discovery is not fully off".into());
        }
        if bins != 1 || bin_path != "src/main.rs" {
            return Err(format!("the binary target set drifted: {bins} bins, path {bin_path}"));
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
        for (file, parsed) in &guard.files {
            match declared_files_ast(file, parsed) {
                Ok(files) => declared.extend(files),
                Err(error) => errors.push(format!("{file}: {error}")),
            }
            let mut walker = Walker::new(&guard, file, module_of_file(file));
            for item in &parsed.items {
                syn::visit::visit_item(&mut walker, item);
            }
            keys.extend(walker.keys);
            templates.extend(walker.templates);
            errors.extend(walker.errors);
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
        ("emoji_font.rs", include_str!("emoji_font.rs")),
        ("frame_probe.rs", include_str!("frame_probe.rs")),
        ("harness.rs", include_str!("harness.rs")),
        ("i18n.rs", include_str!("i18n.rs")),
        ("icons.rs", include_str!("icons.rs")),
        ("icons_data.rs", include_str!("icons_data.rs")),
        ("info_dock.rs", include_str!("info_dock.rs")),
        ("lib.rs", include_str!("lib.rs")),
        ("live.rs", include_str!("live.rs")),
        ("main.rs", include_str!("main.rs")),
        ("media.rs", include_str!("media.rs")),
        ("model.rs", include_str!("model.rs")),
        ("msgmenu.rs", include_str!("msgmenu.rs")),
        ("new_chat.rs", include_str!("new_chat.rs")),
        ("platform.rs", include_str!("platform.rs")),
        ("primitives.rs", include_str!("primitives.rs")),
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
            ("desktop.rs", "instance.lock", 2),
            ("i18n.rs", "no.such.key", 5),
            ("live.rs", "archive.db", 1),
            ("live.rs", "emma.wilson", 2),
            ("live.rs", "jpg.tmp", 1),
            ("live.rs", "json.tmp", 4),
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
            ("new_chat.rs", "rifan.dev", 2),
            ("platform.rs", "a.gif", 1),
            ("platform.rs", "a.opus", 1),
            ("platform.rs", "a.pdf", 1),
            ("platform.rs", "a.webp", 1),
            ("platform.rs", "empty.png", 1),
            ("platform.rs", "gone.jpg", 1),
            ("platform.rs", "notes.pdf", 1),
            ("platform.rs", "photo.png", 1),
            ("shell.rs", "clip.mp4", 1),
            ("shell.rs", "deep.webm", 1),
            ("shell.rs", "loop.gif", 2),
            ("shell.rs", "missing.gif", 1),
            ("shell.rs", "name.txt", 1),
            ("shell.rs", "still.png", 1),
            ("shell.rs", "two.gif", 1),
            ("shots.rs", "icon.svg", 1),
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
        assert_eq!(checked, 5504, "key-shaped literal sites scanned");
    }

    #[test]
    fn table_values_match_the_pinned_snapshot() {
        // The locale-file lock above covers the 1482 copied
        // keys; the 195 GPUI-only keys have no file to lock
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
        assert_eq!(hash, 0x5962_7155_233c_0e32, "a table value changed; see the test note");
    }
}

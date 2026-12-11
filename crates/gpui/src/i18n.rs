//! Core interface strings for the GPUI shell, English and
//! Indonesian, behind one facade: [`t`].
//!
//! The strings are copied verbatim from the shipping locale
//! catalogs (`crates/app/locales/<domain>.toml` for English,
//! `crates/app/locales/id/<domain>.toml` for Indonesian, 1482
//! keys each and complete against each other), keeping the
//! exact dotted keys the egui shell already looks up, so a
//! surface migrates by key and never re-translates. This is
//! the core subset the GPUI surfaces draw first (navigation,
//! chat list, search, presence, conversation, message menu,
//! composer and attach, status, channels, communities, calls,
//! settings and privacy, profile, labels, common actions, and
//! date names); the full catalog stays in the locale files.
//! Extend this table by copying a key and both of its values
//! from those files, never by inventing wording here: the
//! parity tests below keep the two tables key-identical, and
//! a value that drifts from the catalog is a bug, not a
//! variant. The one exception is a native settings page the
//! egui shell folded elsewhere (Account, Storage, wallpaper,
//! font size, backup, history): its English wording is the
//! deep-settings paint itself and its Indonesian is authored
//! here in the catalogs' style, because no egui string exists
//! to copy.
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
/// tables, so the English fallback only covers a key this
/// core subset has not copied yet.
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
    ("about_page.auto_check", "Automatic checks"),
    ("about_page.auto_check_caption", "Check for a new version once a day on launch"),
    ("about_page.autostart", "Start at login"),
    ("about_page.autostart_caption", "Launch whatNext automatically when you log in to this computer"),
    ("about_page.check_updates", "Check for updates"),
    ("about_page.report_bug", "Report a bug"),
    ("about_page.status_available_generic", "A new version is available."),
    ("about_page.tray", "Keep whatNext in the system tray"),
    ("about_page.tray_caption", "Closing the window hides whatNext to the tray instead of quitting, while a tray host is running"),
    ("about_page.tray_caption_deep", "Show the tray icon with Open and Quit while whatNext runs. Closing the window still quits in this build"),
    ("account.add_account", "Add account"),
    ("account.log_out", "Log out"),
    ("account.log_out_body", "Do you want to log out?"),
    ("account.log_out_title", "Log out?"),
    ("account.quit", "Quit"),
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
    ("advanced_page.unavailable_note", "Render scale, frame rate cap, animations and media quality have no lever in this GPUI build yet, so no choice is offered for them. Language, debug logging and cache size above apply as named."),
    ("app_lock.caption", "Ask for the local lock code when whatNext starts. The code gates this window on this device only; it does not encrypt your chats."),
    ("app_lock.change_title", "Change lock code"),
    ("app_lock.clear", "Clear"),
    ("app_lock.confirm_password", "Enter the password again to confirm"),
    ("app_lock.confirm_pin", "Enter the PIN again to confirm"),
    ("app_lock.continue", "Continue"),
    ("app_lock.create_password", "Choose a password"),
    ("app_lock.create_pin", "Choose a PIN of at least 4 digits"),
    ("app_lock.create_title", "Create a lock code"),
    ("app_lock.current_password", "Enter your current password"),
    ("app_lock.current_pin", "Enter your current PIN"),
    ("app_lock.delete_digit", "Delete digit"),
    ("app_lock.digit", "Digit {digit}"),
    ("app_lock.disable", "Turn off"),
    ("app_lock.disable_title", "Turn off app lock"),
    ("app_lock.enter_password_prompt", "Enter your password"),
    ("app_lock.enter_pin_prompt", "Enter your PIN"),
    ("app_lock.forgot", "Forgot it? Log out from your phone's linked devices to remove it."),
    ("app_lock.lock_now", "Lock whatNext"),
    ("app_lock.lock_now_sub", "Show the lock screen now"),
    ("app_lock.mismatch", "Those codes do not match. Choose the code again."),
    ("app_lock.panel_sub", "Require a code to open whatNext"),
    ("app_lock.password", "Password"),
    ("app_lock.pin_too_short", "Use at least 4 digits."),
    ("app_lock.privacy_pointer_deep", "App lock is a whatNext setting, separate from your WhatsApp settings. It lives under Advanced on the settings panel."),
    ("app_lock.save_failed", "The code could not be saved on this device. Nothing changed."),
    ("app_lock.title", "App lock"),
    ("app_lock.use_password", "Use password instead"),
    ("app_lock.use_pin", "Use PIN instead"),
    ("appearance.custom_colors_note", "Custom colors live in Custom theme under the whatNext section of the settings panel, separate from the native theme."),
    ("appearance.doodle", "Chat doodle background"),
    ("appearance.doodle_caption", "A faint doodle pattern behind the messages in every chat."),
    ("appearance.theme", "Theme"),
    ("appearance.theme_dark", "Dark"),
    ("appearance.theme_light", "Light"),
    ("attach.audio", "Audio"),
    ("attach.camera", "Camera"),
    ("attach.caption_hint", "Add a caption…"),
    ("attach.contact", "Contact"),
    ("attach.document", "Document"),
    ("attach.location", "Location"),
    ("attach.menu", "Attach: photos, documents, location, poll"),
    ("attach.photo_video", "Photo & video"),
    ("attach.poll", "Create poll"),
    ("call.accept", "Accept"),
    ("call.add_people", "Add people"),
    ("call.decline", "Decline"),
    ("call.end", "End call"),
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
    ("channels.search_hint", "Search"),
    ("channels.unfollow", "Unfollow"),
    ("chat.you_suffix", "(You)"),
    ("chats.add_contact", "Add contact"),
    ("chats.archive_chat", "Archive chat"),
    ("chats.archived_explainer", "These chats stay archived when new messages are received. To change this experience, go to Settings > Chats on your phone."),
    ("chats.delete_selected", "Delete selected"),
    ("chats.draft", "Draft:"),
    ("chats.filter_all", "All"),
    ("chats.filter_archived", "Archived"),
    ("chats.filter_channels", "Channels"),
    ("chats.filter_favorites", "Favorites"),
    ("chats.filter_groups", "Groups"),
    ("chats.filter_personal", "Personal"),
    ("chats.filter_unread", "Unread"),
    ("chats.mark_read", "Mark as read"),
    ("chats.message_username", "Message {username}"),
    ("chats.message_yourself", "Message yourself"),
    ("chats.mute_chat", "Mute"),
    ("chats.new_chat", "New chat"),
    ("chats.new_contact_row", "New contact"),
    ("chats.new_group", "New group"),
    ("chats.no_chats_in_filter", "No chats in {filter}"),
    ("chats.no_contacts", "No contacts found"),
    ("chats.no_match", "No chats match this filter."),
    ("chats.no_match_caption", "Try a different search or filter."),
    ("chats.none_yet", "No chats yet. Start a new one."),
    ("chats.not_on_whatsapp", "{phone} is not on WhatsApp."),
    ("chats.phone_number", "Phone number"),
    ("chats.search_hint", "Search or start new chat"),
    ("chats.search_name_number_username", "Search name, number, or @username"),
    ("chats.select_chats", "Select chats"),
    ("chats.theme", "Theme"),
    ("chats.typing", "typing..."),
    ("chats.typing_named", "{name} is typing..."),
    ("chats.unarchive_chat", "Unarchive chat"),
    ("chats.unmute_chat", "Unmute"),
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
    ("communities.empty_body", "Communities bring members together in topic-based groups and make it easy to receive admin announcements. Any community you join will appear here."),
    ("communities.empty_title", "Stay connected with communities"),
    ("communities.title", "Communities"),
    ("community.announcements", "Announcements"),
    ("community.create", "Create community"),
    ("community.members_count", "{count} members"),
    ("community.new", "New community"),
    ("composer.send", "Send"),
    ("composer.voice_message", "Record voice message"),
    ("conversation.blocked_note", "You blocked this contact"),
    ("conversation.contact_info", "Contact info"),
    ("conversation.mute_notifications", "Mute notifications"),
    ("conversation.safety_block", "Block"),
    ("conversation.selected_count", "{count} selected"),
    ("conversation.type_message", "Type a message"),
    ("conversation.typing", "typing…"),
    ("conversation.unread_messages", "{count} unread messages"),
    ("conversation.unread_one", "1 unread message"),
    ("conversation.video_call", "Video call"),
    ("conversation.voice_call", "Voice call"),
    ("custom_theme.accent", "Accent"),
    ("custom_theme.accent_blue", "Blue"),
    ("custom_theme.accent_green", "Green"),
    ("custom_theme.accent_orange", "Orange"),
    ("custom_theme.accent_pink", "Pink"),
    ("custom_theme.accent_purple", "Purple"),
    ("custom_theme.doodle", "WhatsApp doodle"),
    ("custom_theme.enable", "Use custom theme"),
    ("custom_theme.enable_sub", "Off keeps the exact WhatsApp native colors and corners"),
    ("custom_theme.gradient", "Gradient accent"),
    ("custom_theme.gradient_caption", "Blend two colors across accent surfaces"),
    ("custom_theme.gradient_from", "From"),
    ("custom_theme.gradient_to", "To"),
    ("custom_theme.hex_hint", "Type a hex color, for example #7C3AED."),
    ("custom_theme.hex_invalid", "That is not a hex color. Use six digits, for example #7C3AED."),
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
    ("custom_theme.title", "Custom theme"),
    ("emoji.tab", "Emoji"),
    ("forward.title", "Forward message to"),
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
    ("labels.new", "New label"),
    ("labels.title", "Labels"),
    ("lists.filter_by_list", "Filter by list"),
    ("lists.new_entry", "New list"),
    ("locked.wrong_code", "That code does not match."),
    ("menu.copy_text", "Copy text"),
    ("menu.delete_for_everyone", "Delete for everyone"),
    ("menu.delete_for_me", "Delete for me"),
    ("menu.delete_title", "Delete message?"),
    ("menu.delivered_to", "Delivered to"),
    ("menu.forward", "Forward…"),
    ("menu.message_info", "Message info"),
    ("menu.pin_message", "Pin message"),
    ("menu.played_by", "Played by"),
    ("menu.react", "React"),
    ("menu.read_by", "Read by"),
    ("menu.reply", "Reply"),
    ("menu.report", "Report"),
    ("menu.save_to_device", "Download"),
    ("menu.star", "Star"),
    ("menu.status_delivered", "Delivered"),
    ("menu.status_failed", "Failed to send"),
    ("menu.status_played", "Played"),
    ("menu.status_read", "Read"),
    ("menu.status_sending", "Sending…"),
    ("menu.status_sent", "Sent"),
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
    ("message.video", "Video"),
    ("nav.account", "Account"),
    ("nav.archived", "Archived"),
    ("nav.badge_new", "new content"),
    ("nav.badge_unread", "{count} unread messages"),
    ("nav.badge_unread_one", "1 unread message"),
    ("nav.calls", "Calls"),
    ("nav.channels", "Channels"),
    ("nav.chats", "Chats"),
    ("nav.communities", "Communities"),
    ("nav.groups", "Groups"),
    ("nav.labels", "Labels"),
    ("nav.locked", "Locked chats"),
    ("nav.meta_ai", "Meta AI"),
    ("nav.settings", "Settings"),
    ("nav.starred", "Starred"),
    ("nav.updates", "Updates"),
    ("notice.new_message", "New message"),
    ("notice.new_messages", "{count} new messages"),
    ("notice.new_messages_one", "1 new message"),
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
    ("presence.last_seen_date", "last seen {date} at {time}"),
    ("presence.last_seen_today", "last seen today at {time}"),
    ("presence.last_seen_yesterday", "last seen yesterday at {time}"),
    ("presence.online", "online"),
    ("privacy.about_row", "About"),
    ("privacy.block_contact", "Block a contact"),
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
    ("profile.add_participant", "Add participant"),
    ("profile.block_named", "Block {name}"),
    ("profile.clear_chat", "Clear chat"),
    ("profile.contact_info", "Contact info"),
    ("profile.disappearing", "Disappearing messages"),
    ("profile.duration_24h", "24 hours"),
    ("profile.duration_7d", "7 days"),
    ("profile.duration_90d", "90 days"),
    ("profile.encryption", "Encryption"),
    ("profile.everyone", "Everyone"),
    ("profile.exit_group", "Exit group"),
    ("profile.group_info", "Group info"),
    ("profile.media", "Media, links and docs"),
    ("profile.member_count", "Group · {count} members"),
    ("profile.members", "Members"),
    ("profile.members_count", "{count} members"),
    ("profile.message", "Message"),
    ("profile.mute_notifications", "Mute notifications"),
    ("profile.my_about_add", "Add About"),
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
    ("profile.my_name", "Name"),
    ("profile.my_name_empty", "Your name cannot be empty."),
    ("profile.my_name_hint", "This is the name other people see for you."),
    ("profile.my_name_placeholder", "Your name"),
    ("profile.my_phone", "Phone"),
    ("profile.my_phone_unavailable", "Phone number unavailable"),
    ("profile.my_saving", "Saving to your account…"),
    ("profile.my_username", "Reserved username"),
    ("profile.my_username_unavailable", "Username editing is not available in whatNext yet."),
    ("profile.off", "Off"),
    ("profile.on", "On"),
    ("profile.search", "Search"),
    ("profile.starred_messages", "Starred messages"),
    ("profile.unblock", "Unblock"),
    ("profile.you", "You"),
    ("search.clear", "Clear search"),
    ("search.in_chat_hint", "Search in chat"),
    ("search.next_match", "Next match"),
    ("search.no_results", "No results"),
    ("search.previous_match", "Previous match"),
    ("settings.about", "About"),
    ("settings.account_security", "Security"),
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
    ("settings.panel_chats_sub_wallpaper", "Theme, wallpaper, chat settings"),
    ("settings.panel_help", "Help and feedback"),
    ("settings.panel_help_sub", "Help Center, contact us, Privacy Policy"),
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
    ("settings.two_step", "Two-step verification"),
    ("settings.two_step_caption", "Add an extra layer of security"),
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
    ("shortcuts.chat_info", "Open chat info"),
    ("shortcuts.close_chat", "Close chat"),
    ("shortcuts.edit_last", "Edit last message"),
    ("shortcuts.emoji_panel", "Emoji panel"),
    ("shortcuts.mark_unread", "Mark as unread"),
    ("shortcuts.mute", "Mute"),
    ("shortcuts.new_chat", "New chat"),
    ("shortcuts.new_group", "New group"),
    ("shortcuts.next_chat", "Next chat"),
    ("shortcuts.pin", "Pin chat"),
    ("shortcuts.prev_chat", "Previous chat"),
    ("shortcuts.profile_about", "Profile and About"),
    ("shortcuts.search_chat", "Search chat"),
    ("shortcuts.send_ptt", "Send PTT"),
    ("shortcuts.sticker_panel", "Sticker panel"),
    ("shortcuts.voice_speed_down", "Decrease voice speed"),
    ("shortcuts.voice_speed_up", "Increase voice speed"),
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
    ("updates.search_hint", "Search…"),
    ("updates.show", "Show"),
    ("updates.status_privacy", "Status privacy"),
    ("updates.title", "Status"),
    ("updates.unmute", "Unmute status updates"),
    ("updates.viewed", "Viewed updates"),
    ("updates.viewed_by", "Viewed by"),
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
];

/// Indonesian, copied verbatim from
/// `crates/app/locales/id/<domain>.toml`, key-identical to
/// [`EN`]. Sorted by key.
pub const ID: &[(&str, &str)] = &[
    ("about_page.auto_check", "Pemeriksaan otomatis"),
    ("about_page.auto_check_caption", "Periksa versi baru sekali sehari saat dibuka"),
    ("about_page.autostart", "Mulai saat login"),
    ("about_page.autostart_caption", "Jalankan whatNext otomatis saat Anda masuk ke komputer ini"),
    ("about_page.check_updates", "Periksa pembaruan"),
    ("about_page.report_bug", "Laporkan bug"),
    ("about_page.status_available_generic", "Versi baru tersedia."),
    ("about_page.tray", "Pertahankan whatNext di system tray"),
    ("about_page.tray_caption", "Menutup jendela menyembunyikan whatNext ke tray alih-alih keluar, selama host tray berjalan"),
    ("about_page.tray_caption_deep", "Tampilkan ikon tray dengan Buka dan Keluar selama whatNext berjalan. Menutup jendela tetap keluar pada build ini"),
    ("account.add_account", "Tambah akun"),
    ("account.log_out", "Keluar dari akun"),
    ("account.log_out_body", "Anda ingin keluar?"),
    ("account.log_out_title", "Keluar dari akun?"),
    ("account.quit", "Keluar"),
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
    ("advanced_page.unavailable_note", "Skala render, batas frame rate, animasi, dan kualitas media belum punya tuas di build GPUI ini, jadi tidak ada pilihan yang ditawarkan untuknya. Bahasa, log debug, dan ukuran cache di atas berlaku sesuai namanya."),
    ("app_lock.caption", "Minta kode kunci lokal saat whatNext dibuka. Kode ini hanya mengunci jendela ini di perangkat ini; kode ini tidak mengenkripsi chat Anda."),
    ("app_lock.change_title", "Ubah kode kunci"),
    ("app_lock.clear", "Hapus"),
    ("app_lock.confirm_password", "Masukkan kata sandi sekali lagi untuk konfirmasi"),
    ("app_lock.confirm_pin", "Masukkan PIN sekali lagi untuk konfirmasi"),
    ("app_lock.continue", "Lanjut"),
    ("app_lock.create_password", "Pilih kata sandi"),
    ("app_lock.create_pin", "Pilih PIN minimal 4 digit"),
    ("app_lock.create_title", "Buat kode kunci"),
    ("app_lock.current_password", "Masukkan kata sandi Anda saat ini"),
    ("app_lock.current_pin", "Masukkan PIN Anda saat ini"),
    ("app_lock.delete_digit", "Hapus angka"),
    ("app_lock.digit", "Angka {digit}"),
    ("app_lock.disable", "Matikan"),
    ("app_lock.disable_title", "Matikan kunci aplikasi"),
    ("app_lock.enter_password_prompt", "Masukkan kata sandi Anda"),
    ("app_lock.enter_pin_prompt", "Masukkan PIN Anda"),
    ("app_lock.forgot", "Lupa? Keluar dari perangkat tertaut di telepon Anda untuk menghapusnya."),
    ("app_lock.lock_now", "Kunci whatNext"),
    ("app_lock.lock_now_sub", "Tampilkan layar kunci sekarang"),
    ("app_lock.mismatch", "Kode tersebut tidak cocok. Pilih kode lagi."),
    ("app_lock.panel_sub", "Minta kode untuk membuka whatNext"),
    ("app_lock.password", "Kata sandi"),
    ("app_lock.pin_too_short", "Gunakan minimal 4 digit."),
    ("app_lock.privacy_pointer_deep", "Kunci aplikasi adalah pengaturan whatNext, terpisah dari pengaturan WhatsApp Anda. Letaknya di Lanjutan pada panel pengaturan."),
    ("app_lock.save_failed", "Kode tidak dapat disimpan di perangkat ini. Tidak ada yang berubah."),
    ("app_lock.title", "Kunci aplikasi"),
    ("app_lock.use_password", "Gunakan kata sandi"),
    ("app_lock.use_pin", "Gunakan PIN"),
    ("appearance.custom_colors_note", "Warna kustom ada di Tema Kustom pada bagian whatNext di panel pengaturan, terpisah dari tema native."),
    ("appearance.doodle", "Latar belakang doodle chat"),
    ("appearance.doodle_caption", "Pola doodle samar di belakang pesan di setiap chat."),
    ("appearance.theme", "Tema"),
    ("appearance.theme_dark", "Gelap"),
    ("appearance.theme_light", "Terang"),
    ("attach.audio", "Audio"),
    ("attach.camera", "Kamera"),
    ("attach.caption_hint", "Tambahkan keterangan…"),
    ("attach.contact", "Kontak"),
    ("attach.document", "Dokumen"),
    ("attach.location", "Lokasi"),
    ("attach.menu", "Lampirkan: foto, dokumen, lokasi, jajak pendapat"),
    ("attach.photo_video", "Foto & video"),
    ("attach.poll", "Buat jajak pendapat"),
    ("call.accept", "Terima"),
    ("call.add_people", "Tambah orang"),
    ("call.decline", "Tolak"),
    ("call.end", "Akhiri panggilan"),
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
    ("channels.search_hint", "Cari"),
    ("channels.unfollow", "Berhenti mengikuti"),
    ("chat.you_suffix", "(Anda)"),
    ("chats.add_contact", "Tambah kontak"),
    ("chats.archive_chat", "Arsipkan chat"),
    ("chats.archived_explainer", "Chat ini tetap diarsipkan ketika pesan baru diterima. Untuk mengubah pengalaman ini, buka Pengaturan > Chat di telepon Anda."),
    ("chats.delete_selected", "Hapus yang dipilih"),
    ("chats.draft", "Draf:"),
    ("chats.filter_all", "Semua"),
    ("chats.filter_archived", "Diarsipkan"),
    ("chats.filter_channels", "Saluran"),
    ("chats.filter_favorites", "Favorit"),
    ("chats.filter_groups", "Grup"),
    ("chats.filter_personal", "Pribadi"),
    ("chats.filter_unread", "Belum dibaca"),
    ("chats.mark_read", "Tandai sudah dibaca"),
    ("chats.message_username", "Kirim pesan ke {username}"),
    ("chats.message_yourself", "Kirim pesan ke diri sendiri"),
    ("chats.mute_chat", "Senyapkan"),
    ("chats.new_chat", "Obrolan baru"),
    ("chats.new_contact_row", "Kontak baru"),
    ("chats.new_group", "Grup baru"),
    ("chats.no_chats_in_filter", "Tidak ada obrolan di {filter}"),
    ("chats.no_contacts", "Tidak ada kontak ditemukan"),
    ("chats.no_match", "Tidak ada chat yang cocok dengan filter ini."),
    ("chats.no_match_caption", "Coba pencarian atau filter lain."),
    ("chats.none_yet", "Belum ada chat. Mulai yang baru."),
    ("chats.not_on_whatsapp", "{phone} tidak menggunakan WhatsApp."),
    ("chats.phone_number", "Nomor telepon"),
    ("chats.search_hint", "Cari atau mulai obrolan baru"),
    ("chats.search_name_number_username", "Cari nama, nomor, atau @namapengguna"),
    ("chats.select_chats", "Pilih chat"),
    ("chats.theme", "Tema"),
    ("chats.typing", "sedang mengetik..."),
    ("chats.typing_named", "{name} sedang mengetik..."),
    ("chats.unarchive_chat", "Buka arsip chat"),
    ("chats.unmute_chat", "Bunyikan"),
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
    ("communities.empty_body", "Komunitas menyatukan peserta dalam grup berdasarkan topik dan memudahkan penerimaan pengumuman admin. Komunitas yang Anda ikuti akan muncul di sini."),
    ("communities.empty_title", "Tetap terhubung dengan komunitas"),
    ("communities.title", "Komunitas"),
    ("community.announcements", "Pengumuman"),
    ("community.create", "Buat komunitas"),
    ("community.members_count", "{count} anggota"),
    ("community.new", "Komunitas baru"),
    ("composer.send", "Kirim"),
    ("composer.voice_message", "Rekam pesan suara"),
    ("conversation.blocked_note", "Anda memblokir kontak ini"),
    ("conversation.contact_info", "Info kontak"),
    ("conversation.mute_notifications", "Bisukan notifikasi"),
    ("conversation.safety_block", "Blokir"),
    ("conversation.selected_count", "{count} dipilih"),
    ("conversation.type_message", "Ketik pesan"),
    ("conversation.typing", "sedang mengetik…"),
    ("conversation.unread_messages", "{count} pesan belum dibaca"),
    ("conversation.unread_one", "1 pesan belum dibaca"),
    ("conversation.video_call", "Panggilan video"),
    ("conversation.voice_call", "Panggilan suara"),
    ("custom_theme.accent", "Aksen"),
    ("custom_theme.accent_blue", "Biru"),
    ("custom_theme.accent_green", "Hijau"),
    ("custom_theme.accent_orange", "Oranye"),
    ("custom_theme.accent_pink", "Merah muda"),
    ("custom_theme.accent_purple", "Ungu"),
    ("custom_theme.doodle", "Sketsa WhatsApp"),
    ("custom_theme.enable", "Pakai tema kustom"),
    ("custom_theme.enable_sub", "Mati berarti warna dan sudut native WhatsApp persis"),
    ("custom_theme.gradient", "Aksen gradien"),
    ("custom_theme.gradient_caption", "Padukan dua warna di permukaan aksen"),
    ("custom_theme.gradient_from", "Dari"),
    ("custom_theme.gradient_to", "Ke"),
    ("custom_theme.hex_hint", "Ketik warna hex, misalnya #7C3AED."),
    ("custom_theme.hex_invalid", "Itu bukan warna hex. Gunakan enam digit, misalnya #7C3AED."),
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
    ("custom_theme.title", "Tema Kustom"),
    ("emoji.tab", "Emoji"),
    ("forward.title", "Teruskan pesan ke"),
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
    ("labels.new", "Label baru"),
    ("labels.title", "Label"),
    ("lists.filter_by_list", "Filter menurut daftar"),
    ("lists.new_entry", "Daftar baru"),
    ("locked.wrong_code", "Kode tersebut tidak cocok."),
    ("menu.copy_text", "Salin teks"),
    ("menu.delete_for_everyone", "Hapus untuk semua orang"),
    ("menu.delete_for_me", "Hapus untuk saya"),
    ("menu.delete_title", "Hapus pesan?"),
    ("menu.delivered_to", "Terkirim ke"),
    ("menu.forward", "Teruskan…"),
    ("menu.message_info", "Info pesan"),
    ("menu.pin_message", "Sematkan pesan"),
    ("menu.played_by", "Diputar oleh"),
    ("menu.react", "Beri reaksi"),
    ("menu.read_by", "Dibaca oleh"),
    ("menu.reply", "Balas"),
    ("menu.report", "Laporkan"),
    ("menu.save_to_device", "Unduh"),
    ("menu.star", "Bintangi"),
    ("menu.status_delivered", "Tersampaikan"),
    ("menu.status_failed", "Gagal terkirim"),
    ("menu.status_played", "Diputar"),
    ("menu.status_read", "Dibaca"),
    ("menu.status_sending", "Mengirim…"),
    ("menu.status_sent", "Terkirim"),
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
    ("message.video", "Video"),
    ("nav.account", "Akun"),
    ("nav.archived", "Diarsipkan"),
    ("nav.badge_new", "konten baru"),
    ("nav.badge_unread", "{count} pesan belum dibaca"),
    ("nav.badge_unread_one", "1 pesan belum dibaca"),
    ("nav.calls", "Panggilan"),
    ("nav.channels", "Saluran"),
    ("nav.chats", "Chat"),
    ("nav.communities", "Komunitas"),
    ("nav.groups", "Grup"),
    ("nav.labels", "Label"),
    ("nav.locked", "Chat terkunci"),
    ("nav.meta_ai", "Meta AI"),
    ("nav.settings", "Pengaturan"),
    ("nav.starred", "Pesan berbintang"),
    ("nav.updates", "Pembaruan"),
    ("notice.new_message", "Pesan baru"),
    ("notice.new_messages", "{count} pesan baru"),
    ("notice.new_messages_one", "1 pesan baru"),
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
    ("presence.last_seen_date", "terakhir dilihat {date} pukul {time}"),
    ("presence.last_seen_today", "terakhir dilihat hari ini pukul {time}"),
    ("presence.last_seen_yesterday", "terakhir dilihat kemarin pukul {time}"),
    ("presence.online", "online"),
    ("privacy.about_row", "Info"),
    ("privacy.block_contact", "Blokir kontak"),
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
    ("profile.add_participant", "Tambah peserta"),
    ("profile.block_named", "Blokir {name}"),
    ("profile.clear_chat", "Bersihkan chat"),
    ("profile.contact_info", "Info kontak"),
    ("profile.disappearing", "Pesan sementara"),
    ("profile.duration_24h", "24 jam"),
    ("profile.duration_7d", "7 hari"),
    ("profile.duration_90d", "90 hari"),
    ("profile.encryption", "Enkripsi"),
    ("profile.everyone", "Semua orang"),
    ("profile.exit_group", "Keluar dari grup"),
    ("profile.group_info", "Info grup"),
    ("profile.media", "Media, tautan, dan dokumen"),
    ("profile.member_count", "Grup · {count} peserta"),
    ("profile.members", "Peserta"),
    ("profile.members_count", "{count} peserta"),
    ("profile.message", "Pesan"),
    ("profile.mute_notifications", "Bisukan notifikasi"),
    ("profile.my_about_add", "Tambahkan info"),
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
    ("profile.my_name", "Nama"),
    ("profile.my_name_empty", "Nama Anda tidak boleh kosong."),
    ("profile.my_name_hint", "Ini adalah nama Anda yang dilihat orang lain."),
    ("profile.my_name_placeholder", "Nama Anda"),
    ("profile.my_phone", "Telepon"),
    ("profile.my_phone_unavailable", "Nomor telepon tidak tersedia"),
    ("profile.my_saving", "Menyimpan ke akun Anda…"),
    ("profile.my_username", "Nama pengguna yang dicadangkan"),
    ("profile.my_username_unavailable", "Pengeditan nama pengguna belum tersedia di whatNext."),
    ("profile.off", "Mati"),
    ("profile.on", "Aktif"),
    ("profile.search", "Cari"),
    ("profile.starred_messages", "Pesan berbintang"),
    ("profile.unblock", "Buka blokir"),
    ("profile.you", "Anda"),
    ("search.clear", "Hapus pencarian"),
    ("search.in_chat_hint", "Cari di chat"),
    ("search.next_match", "Hasil berikutnya"),
    ("search.no_results", "Tidak ada hasil"),
    ("search.previous_match", "Hasil sebelumnya"),
    ("settings.about", "Tentang"),
    ("settings.account_security", "Keamanan"),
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
    ("settings.panel_chats_sub_wallpaper", "Tema, wallpaper, pengaturan chat"),
    ("settings.panel_help", "Bantuan dan masukan"),
    ("settings.panel_help_sub", "Pusat Bantuan, hubungi kami, Kebijakan Privasi"),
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
    ("settings.two_step", "Verifikasi dua langkah"),
    ("settings.two_step_caption", "Tambahkan lapisan keamanan ekstra"),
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
    ("shortcuts.chat_info", "Buka info chat"),
    ("shortcuts.close_chat", "Tutup chat"),
    ("shortcuts.edit_last", "Edit pesan terakhir"),
    ("shortcuts.emoji_panel", "Panel emoji"),
    ("shortcuts.mark_unread", "Tandai sebagai belum dibaca"),
    ("shortcuts.mute", "Bisukan"),
    ("shortcuts.new_chat", "Chat baru"),
    ("shortcuts.new_group", "Grup baru"),
    ("shortcuts.next_chat", "Chat berikutnya"),
    ("shortcuts.pin", "Sematkan chat"),
    ("shortcuts.prev_chat", "Chat sebelumnya"),
    ("shortcuts.profile_about", "Profil dan Info"),
    ("shortcuts.search_chat", "Cari chat"),
    ("shortcuts.send_ptt", "Kirim PTT"),
    ("shortcuts.sticker_panel", "Panel stiker"),
    ("shortcuts.voice_speed_down", "Turunkan kecepatan suara"),
    ("shortcuts.voice_speed_up", "Naikkan kecepatan suara"),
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
    ("updates.search_hint", "Cari…"),
    ("updates.show", "Tampilkan"),
    ("updates.status_privacy", "Privasi status"),
    ("updates.title", "Status"),
    ("updates.unmute", "Bunyikan pembaruan status"),
    ("updates.viewed", "Pembaruan yang telah dilihat"),
    ("updates.viewed_by", "Dilihat oleh"),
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
            assert!(table.len() > 150, "core subset shrank: {}", table.len());
            for pair in table.windows(2) {
                assert!(pair[0].0 < pair[1].0, "unsorted or duplicate key {}", pair[1].0);
            }
        }
        let en_keys: Vec<&str> = EN.iter().map(|(key, _)| *key).collect();
        let id_keys: Vec<&str> = ID.iter().map(|(key, _)| *key).collect();
        assert_eq!(en_keys, id_keys, "en/id key parity");
    }

    #[test]
    fn every_value_is_real_copy_with_matching_placeholders() {
        for ((key, en), (_, id)) in EN.iter().copied().zip(ID.iter().copied()) {
            for value in [en, id] {
                assert!(!value.is_empty(), "{key} is empty");
                assert_ne!(value, key, "{key} resolves to itself");
            }
            assert_eq!(
                placeholders(en),
                placeholders(id),
                "placeholder mismatch for {key}: en {en:?} vs id {id:?}"
            );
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
}

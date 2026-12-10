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
//! variant.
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
    ("about_page.autostart", "Start at login"),
    ("about_page.autostart_caption", "Launch whatNext automatically when you log in to this computer"),
    ("about_page.tray", "Keep whatNext in the system tray"),
    ("about_page.tray_caption", "Closing the window hides whatNext to the tray instead of quitting, while a tray host is running"),
    ("account.add_account", "Add account"),
    ("account.log_out", "Log out"),
    ("account.log_out_body", "Do you want to log out?"),
    ("account.log_out_title", "Log out?"),
    ("account.quit", "Quit"),
    ("appearance.theme", "Theme"),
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
    ("chats.search_hint", "Search or start new chat"),
    ("chats.search_name_number_username", "Search name, number, or @username"),
    ("chats.select_chats", "Select chats"),
    ("chats.theme", "Theme"),
    ("chats.typing", "typing..."),
    ("chats.typing_named", "{name} is typing..."),
    ("chats.unarchive_chat", "Unarchive chat"),
    ("chats.unmute_chat", "Unmute"),
    ("chats.view_all_chats", "View all chats"),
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
    ("emoji.tab", "Emoji"),
    ("forward.title", "Forward message to"),
    ("help_page.contact_us", "Contact us"),
    ("help_page.help_center", "Help Center"),
    ("help_page.privacy_policy", "Privacy Policy"),
    ("labels.chat_count_many", "{count} chats"),
    ("labels.chat_count_one", "1 chat"),
    ("labels.new", "New label"),
    ("labels.title", "Labels"),
    ("lists.filter_by_list", "Filter by list"),
    ("lists.new_entry", "New list"),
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
    ("notifications.calls_row", "Calls"),
    ("notifications.groups_row", "Groups"),
    ("notifications.messages_row", "Messages"),
    ("notifications.off", "Off"),
    ("notifications.on", "On"),
    ("notifications.preview", "Show preview"),
    ("notifications.show", "Show notifications"),
    ("notifications.sound", "Notification sound"),
    ("notifications.status_body", "New status update"),
    ("notifications.status_row", "Status"),
    ("notifications.status_title", "Status"),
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
    ("privacy.calls_row", "Calls"),
    ("privacy.default_timer", "Default message timer"),
    ("privacy.disappearing_group", "Disappearing messages"),
    ("privacy.groups_row", "Groups"),
    ("privacy.last_seen", "Last seen and online"),
    ("privacy.learn_more", "Learn more"),
    ("privacy.profile_photo", "Profile photo"),
    ("privacy.read_receipts", "Read receipts"),
    ("privacy.status_row", "Status"),
    ("privacy.who_can_see", "Who can see my personal information"),
    ("profile.about", "About"),
    ("profile.add_participant", "Add participant"),
    ("profile.block_named", "Block {name}"),
    ("profile.clear_chat", "Clear chat"),
    ("profile.contact_info", "Contact info"),
    ("profile.disappearing", "Disappearing messages"),
    ("profile.encryption", "Encryption"),
    ("profile.exit_group", "Exit group"),
    ("profile.group_info", "Group info"),
    ("profile.media", "Media, links and docs"),
    ("profile.member_count", "Group · {count} members"),
    ("profile.members", "Members"),
    ("profile.members_count", "{count} members"),
    ("profile.message", "Message"),
    ("profile.mute_notifications", "Mute notifications"),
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
    ("settings.chats", "Chats"),
    ("settings.notifications", "Notifications"),
    ("settings.panel_advanced", "Advanced"),
    ("settings.panel_help", "Help and feedback"),
    ("settings.panel_privacy", "Privacy"),
    ("settings.panel_profile", "Profile"),
    ("settings.panel_search", "Search"),
    ("settings.panel_shortcuts", "Keyboard shortcuts"),
    ("settings.privacy", "Privacy"),
    ("shell.link_chat_locked", "That chat sits in the locked folder; unlock the folder first."),
    ("shell.link_chat_missing", "That link points at a chat this account does not have."),
    ("shell.link_demo", "Links open in the live client; the demo cannot follow them."),
    ("shell.link_not_openable", "That link is not a whatNext link this build can open."),
    ("shell.tray_open", "Open whatNext"),
    ("shell.tray_quit", "Quit"),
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
    ("updates.mute", "Mute status updates"),
    ("updates.my_status", "My status"),
    ("updates.no_viewers", "No views yet"),
    ("updates.recent", "Recent updates"),
    ("updates.reply_hint", "Reply to this status"),
    ("updates.search_hint", "Search…"),
    ("updates.status_privacy", "Status privacy"),
    ("updates.title", "Status"),
    ("updates.unmute", "Unmute status updates"),
    ("updates.viewed", "Viewed updates"),
    ("updates.viewed_by", "Viewed by"),
];

/// Indonesian, copied verbatim from
/// `crates/app/locales/id/<domain>.toml`, key-identical to
/// [`EN`]. Sorted by key.
pub const ID: &[(&str, &str)] = &[
    ("about_page.autostart", "Mulai saat login"),
    ("about_page.autostart_caption", "Jalankan whatNext otomatis saat Anda masuk ke komputer ini"),
    ("about_page.tray", "Pertahankan whatNext di system tray"),
    ("about_page.tray_caption", "Menutup jendela menyembunyikan whatNext ke tray alih-alih keluar, selama host tray berjalan"),
    ("account.add_account", "Tambah akun"),
    ("account.log_out", "Keluar dari akun"),
    ("account.log_out_body", "Anda ingin keluar?"),
    ("account.log_out_title", "Keluar dari akun?"),
    ("account.quit", "Keluar"),
    ("appearance.theme", "Tema"),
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
    ("chats.search_hint", "Cari atau mulai obrolan baru"),
    ("chats.search_name_number_username", "Cari nama, nomor, atau @namapengguna"),
    ("chats.select_chats", "Pilih chat"),
    ("chats.theme", "Tema"),
    ("chats.typing", "sedang mengetik..."),
    ("chats.typing_named", "{name} sedang mengetik..."),
    ("chats.unarchive_chat", "Buka arsip chat"),
    ("chats.unmute_chat", "Bunyikan"),
    ("chats.view_all_chats", "Lihat semua obrolan"),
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
    ("emoji.tab", "Emoji"),
    ("forward.title", "Teruskan pesan ke"),
    ("help_page.contact_us", "Hubungi kami"),
    ("help_page.help_center", "Pusat Bantuan"),
    ("help_page.privacy_policy", "Kebijakan Privasi"),
    ("labels.chat_count_many", "{count} chat"),
    ("labels.chat_count_one", "1 chat"),
    ("labels.new", "Label baru"),
    ("labels.title", "Label"),
    ("lists.filter_by_list", "Filter menurut daftar"),
    ("lists.new_entry", "Daftar baru"),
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
    ("notifications.calls_row", "Panggilan"),
    ("notifications.groups_row", "Grup"),
    ("notifications.messages_row", "Pesan"),
    ("notifications.off", "Nonaktif"),
    ("notifications.on", "Aktif"),
    ("notifications.preview", "Tampilkan pratinjau"),
    ("notifications.show", "Tampilkan notifikasi"),
    ("notifications.sound", "Suara notifikasi"),
    ("notifications.status_body", "Pembaruan status baru"),
    ("notifications.status_row", "Status"),
    ("notifications.status_title", "Status"),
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
    ("privacy.calls_row", "Panggilan"),
    ("privacy.default_timer", "Timer pesan default"),
    ("privacy.disappearing_group", "Pesan sementara"),
    ("privacy.groups_row", "Grup"),
    ("privacy.last_seen", "Terakhir dilihat dan online"),
    ("privacy.learn_more", "Pelajari selengkapnya"),
    ("privacy.profile_photo", "Foto profil"),
    ("privacy.read_receipts", "Laporan dibaca"),
    ("privacy.status_row", "Status"),
    ("privacy.who_can_see", "Siapa yang dapat melihat info pribadi saya"),
    ("profile.about", "Tentang"),
    ("profile.add_participant", "Tambah peserta"),
    ("profile.block_named", "Blokir {name}"),
    ("profile.clear_chat", "Bersihkan chat"),
    ("profile.contact_info", "Info kontak"),
    ("profile.disappearing", "Pesan sementara"),
    ("profile.encryption", "Enkripsi"),
    ("profile.exit_group", "Keluar dari grup"),
    ("profile.group_info", "Info grup"),
    ("profile.media", "Media, tautan, dan dokumen"),
    ("profile.member_count", "Grup · {count} peserta"),
    ("profile.members", "Peserta"),
    ("profile.members_count", "{count} peserta"),
    ("profile.message", "Pesan"),
    ("profile.mute_notifications", "Bisukan notifikasi"),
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
    ("settings.chats", "Chat"),
    ("settings.notifications", "Notifikasi"),
    ("settings.panel_advanced", "Lanjutan"),
    ("settings.panel_help", "Bantuan dan masukan"),
    ("settings.panel_privacy", "Privasi"),
    ("settings.panel_profile", "Profil"),
    ("settings.panel_search", "Cari"),
    ("settings.panel_shortcuts", "Pintasan keyboard"),
    ("settings.privacy", "Privasi"),
    ("shell.link_chat_locked", "Chat tersebut berada di folder terkunci; buka kunci folder terlebih dahulu."),
    ("shell.link_chat_missing", "Tautan tersebut mengarah ke chat yang tidak dimiliki akun ini."),
    ("shell.link_demo", "Tautan terbuka di klien live; demo tidak dapat mengikutinya."),
    ("shell.link_not_openable", "Tautan tersebut bukan tautan whatNext yang dapat dibuka oleh build ini."),
    ("shell.tray_open", "Buka whatNext"),
    ("shell.tray_quit", "Keluar"),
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
    ("updates.mute", "Bisukan pembaruan status"),
    ("updates.my_status", "Status saya"),
    ("updates.no_viewers", "Belum ada yang melihat"),
    ("updates.recent", "Pembaruan terkini"),
    ("updates.reply_hint", "Balas status ini"),
    ("updates.search_hint", "Cari…"),
    ("updates.status_privacy", "Privasi status"),
    ("updates.title", "Status"),
    ("updates.unmute", "Bunyikan pembaruan status"),
    ("updates.viewed", "Pembaruan yang telah dilihat"),
    ("updates.viewed_by", "Dilihat oleh"),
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

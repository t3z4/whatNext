//! Interface language: user-facing strings live in the locale
//! files (`locales/<domain>.toml`, one per module domain),
//! never hardcoded in draw code.
//!
//! English (`en`) is the source locale. Indonesian (`id`)
//! ships alongside it in `locales/id/<domain>.toml`, complete:
//! every English key has an Indonesian entry with WhatsApp's
//! own Indonesian wording where native has the string, and
//! the tests below plus scripts/check-locales.py fail on any
//! missing key. See docs/I18N.md.
//!
//! Which locale is active: the system locale by default (the
//! way the reference client follows the device language),
//! resolved once at startup by [`activate`]; a `language` key
//! stored in the settings document (the form older builds
//! wrote) overrides it, see [`set_language_override`]. Before
//! activation, lookups resolve to English so unit tests and
//! early startup are hermetic.
//!
//! Placeholders use `{name}` form and are filled by [`tf`].

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// Locale locks hold a plain `Option<Locale>`: a poisoned lock
/// (a panic while another thread held it) still holds a valid
/// value, so recovery beats a second panic in every lookup.
fn read_lock(lock: &RwLock<Option<Locale>>) -> RwLockReadGuard<'_, Option<Locale>> {
    lock.read().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn write_lock(lock: &RwLock<Option<Locale>>) -> RwLockWriteGuard<'_, Option<Locale>> {
    lock.write().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The per-domain English locale files, merged at startup.
/// One file per module domain (MODULES.md rule 5); a key lives
/// in exactly one file, enforced by the module fences and by
/// the merge test below.
const EN_FILES: &[(&str, &str)] = &[
    ("common", include_str!("../locales/common.toml")),
    ("shell", include_str!("../locales/shell.toml")),
    ("chatlist", include_str!("../locales/chatlist.toml")),
    ("conversation", include_str!("../locales/conversation.toml")),
    ("calls", include_str!("../locales/calls.toml")),
    ("panels", include_str!("../locales/panels.toml")),
    ("settings", include_str!("../locales/settings.toml")),
];

/// The Indonesian files, one per domain, complete against
/// English. Same domain split and key ownership.
const ID_FILES: &[(&str, &str)] = &[
    ("common", include_str!("../locales/id/common.toml")),
    ("shell", include_str!("../locales/id/shell.toml")),
    ("chatlist", include_str!("../locales/id/chatlist.toml")),
    ("conversation", include_str!("../locales/id/conversation.toml")),
    ("calls", include_str!("../locales/id/calls.toml")),
    ("panels", include_str!("../locales/id/panels.toml")),
    ("settings", include_str!("../locales/id/settings.toml")),
];

/// A shipped interface locale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Locale {
    En,
    Id,
}

impl Locale {
    /// Parses a locale code (`id`, `id-ID`, `id_ID.UTF-8`,
    /// `en-US`) down to its language and maps it to a shipped
    /// locale; `None` for a language with no shipped catalog.
    /// The legacy Indonesian code `in` resolves too.
    pub(crate) fn from_code(code: &str) -> Option<Locale> {
        let language = code.trim().split(['_', '-', '.', '@']).next()?.to_ascii_lowercase();
        match language.as_str() {
            "en" => Some(Locale::En),
            "id" | "in" => Some(Locale::Id),
            _ => None,
        }
    }

    /// The settings-document code for this locale.
    pub(crate) fn code(self) -> &'static str {
        match self {
            Locale::En => "en",
            Locale::Id => "id",
        }
    }

    /// The locale the system environment names, from the
    /// standard locale variables (`countries.rs` reads the
    /// same set for its country preselection). A variable
    /// naming a language with no shipped catalog is skipped,
    /// so `LC_ALL=fr_FR` beside `LANG=id_ID` still finds
    /// Indonesian.
    fn system() -> Option<Locale> {
        for var in ["LC_ALL", "LC_MESSAGES", "LC_CTYPE", "LANG"] {
            if let Ok(value) = std::env::var(var) {
                if let Some(locale) = Locale::from_code(&value) {
                    return Some(locale);
                }
            }
        }
        None
    }
}

/// The stored manual choice (the settings document's
/// `language` key), recorded by the settings loader.
static LANGUAGE_OVERRIDE: RwLock<Option<Locale>> = RwLock::new(None);

/// The resolved active locale; `None` until [`activate`].
static ACTIVE: RwLock<Option<Locale>> = RwLock::new(None);

/// Records the manual language choice from the settings
/// document (`None` clears it). The choice wins over the
/// system locale at [`activate`] and is what
/// `settings_json` writes back, so a stored choice survives
/// saves instead of being scrubbed.
pub(crate) fn set_language_override(locale: Option<Locale>) {
    *write_lock(&LANGUAGE_OVERRIDE) = locale;
    // No late re-resolve: production loads the stored choice
    // before `activate`, and the active locale is fixed for
    // the session (see `activate`). Re-resolving here let a
    // settings reload flip every string mid-session, and in
    // tests it leaked one test's stored "id" document into
    // every parallel test asserting English copy.
}

/// The stored manual choice, if any.
pub(crate) fn language_override() -> Option<Locale> {
    *read_lock(&LANGUAGE_OVERRIDE)
}

/// Records a settings document's `language` value as the
/// manual choice, when it names a shipped locale; any other
/// value (absent, null, an unknown code) leaves the choice
/// untouched, like a retired key.
pub(crate) fn note_settings_language(value: &serde_json::Value) {
    if let Some(locale) = value.as_str().and_then(Locale::from_code) {
        set_language_override(Some(locale));
    }
}

/// Resolves the active locale once, at startup: the stored
/// manual choice first, then the system locale, then English.
/// Later calls keep the first resolution (a system language
/// change applies on the next launch, like the reference
/// client).
pub(crate) fn activate() {
    let mut active = write_lock(&ACTIVE);
    if active.is_none() {
        *active = Some(resolve(language_override(), Locale::system()));
    }
}

fn resolve(override_locale: Option<Locale>, system: Option<Locale>) -> Locale {
    override_locale.or(system).unwrap_or(Locale::En)
}

/// Applies a manual language choice from Settings, live:
/// records the override (persisted in the settings document)
/// and re-resolves the active locale so every string flips
/// in the same session, no restart. `None` follows the
/// system locale again.
pub(crate) fn apply_language_choice(choice: Option<Locale>) {
    set_language_override(choice);
    *write_lock(&ACTIVE) = Some(resolve(choice, Locale::system()));
}

/// The locale lookups resolve in: English until activation.
fn active_locale() -> Locale {
    read_lock(&ACTIVE).unwrap_or(Locale::En)
}

fn parse(source: &str) -> HashMap<String, String> {
    // A malformed bundled locale is a build-time bug; the tests
    // parse the files, and this fallback keeps the app alive with
    // an empty map (which falls back to keys) regardless.
    let Ok(value) = source.parse::<toml::Table>() else {
        return HashMap::new();
    };
    value.into_iter().filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_owned()))).collect()
}

/// The merged catalog with its keys and values leaked to
/// `'static`: the catalogs live for the whole process either
/// way, and static strings let [`ts`] hand back a borrow
/// instead of allocating a fresh `String` for every label
/// the paint pass asks for, every frame.
fn merge(files: &[(&str, &str)]) -> HashMap<&'static str, &'static str> {
    let mut merged = HashMap::new();
    for (_, source) in files {
        for (key, value) in parse(source) {
            merged.insert(&*Box::leak(key.into_boxed_str()), &*Box::leak(value.into_boxed_str()));
        }
    }
    merged
}

fn en_map() -> &'static HashMap<&'static str, &'static str> {
    static MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| merge(EN_FILES))
}

fn id_map() -> &'static HashMap<&'static str, &'static str> {
    static MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| merge(ID_FILES))
}

/// Looks up a UI string in one locale, falling back to
/// English and finally to the key itself (visible in
/// development, never a panic).
pub(crate) fn t_in(locale: Locale, key: &str) -> String {
    lookup(locale, key).map_or_else(|| key.to_owned(), str::to_owned)
}

fn lookup(locale: Locale, key: &str) -> Option<&'static str> {
    if locale == Locale::Id {
        if let Some(value) = id_map().get(key) {
            return Some(value);
        }
    }
    en_map().get(key).copied()
}

/// Looks up a UI string in the active locale.
#[must_use]
pub(crate) fn t(key: &str) -> String {
    t_in(active_locale(), key)
}

/// [`t`] for literal keys, borrowed: the paint pass asks
/// for the same labels every frame, and a borrowed static
/// string costs the hash lookup alone, with no allocation
/// to free at the end of the frame. Prefer this wherever
/// the consumer takes `&str` (labels, tooltips, rich text).
#[must_use]
pub(crate) fn ts(key: &'static str) -> &'static str {
    lookup(active_locale(), key).unwrap_or(key)
}

/// [`t`] with one named placeholder filled (`{name}` in the
/// string).
#[must_use]
pub(crate) fn tf(key: &str, name: &str, value: &str) -> String {
    t(key).replace(&format!("{{{name}}}"), value)
}

/// [`t`] with two named placeholders filled in one pass over
/// the template, so a value that itself contains the other
/// placeholder's text (a sender literally named `{title}`)
/// is inserted verbatim instead of being substituted again.
#[must_use]
pub(crate) fn tf2(key: &str, first: (&str, &str), second: (&str, &str)) -> String {
    let template = t(key);
    let mut out = String::with_capacity(template.len());
    let mut rest = template.as_str();
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else { break };
        let name = &rest[open + 1..open + close];
        let value = if name == first.0 {
            Some(first.1)
        } else if name == second.0 {
            Some(second.1)
        } else {
            None
        };
        match value {
            Some(value) => {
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

/// The active locale's name for a month (1 = January). The
/// names live in the locale files (`time.month_<n>`) so a date
/// never renders another language's months; an out-of-range
/// month yields an empty string rather than a raw key.
#[must_use]
pub(crate) fn month_name(month: u32) -> String {
    if (1..=12).contains(&month) {
        t(&format!("time.month_{month}"))
    } else {
        String::new()
    }
}

/// The active locale's name for a weekday (0 = Sunday, the
/// order the call-history rows index by). Names live in the
/// locale files (`time.weekday_<n>`); an out-of-range weekday
/// yields an empty string rather than a raw key.
#[must_use]
pub(crate) fn weekday_name(weekday: u32) -> String {
    if weekday <= 6 {
        t(&format!("time.weekday_{weekday}"))
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_locale_file_parses_and_is_substantial() {
        assert!(en_map().len() > 60, "en is the complete source locale: {}", en_map().len());
    }

    #[test]
    fn locale_files_merge_without_duplicate_keys() {
        // A key defined in two domain files would silently
        // shadow in the merge; the per-file sum must equal the
        // merged length exactly.
        let summed: usize = EN_FILES.iter().map(|(_, source)| parse(source).len()).sum();
        assert_eq!(summed, en_map().len(), "duplicate keys across locale domain files");
    }

    #[test]
    fn nav_title_keys_resolve_to_real_strings() {
        // The rail labels and panel headers look these keys up; a
        // missing entry would render the raw key as the title
        // (this is how "nav.calls.entries" once shipped).
        const NAV_TITLE_KEYS: &[&str] = &[
            "nav.chats",
            "nav.calls",
            "nav.channels",
            "nav.groups",
            "nav.communities",
            "nav.starred",
            "nav.archived",
            "nav.settings",
            "nav.updates",
        ];
        for key in NAV_TITLE_KEYS {
            let value = en_map().get(*key).unwrap_or_else(|| panic!("{key} missing from en"));
            assert_ne!(*value, *key, "{key} resolves to itself");
            assert!(!value.is_empty(), "{key} is empty");
        }
    }

    #[test]
    fn known_keys_resolve_and_unknown_keys_surface_as_themselves() {
        let shared = *en_map().keys().next().unwrap();
        assert_eq!(t(shared), en_map()[shared], "a known key resolves to its string");
        assert_eq!(t("no.such.key"), "no.such.key", "unknown keys surface as themselves");
    }

    #[test]
    fn locale_codes_parse_to_shipped_locales() {
        assert_eq!(Locale::from_code("id"), Some(Locale::Id));
        assert_eq!(Locale::from_code("id_ID.UTF-8"), Some(Locale::Id));
        assert_eq!(Locale::from_code("id-ID"), Some(Locale::Id));
        assert_eq!(Locale::from_code("in"), Some(Locale::Id));
        assert_eq!(Locale::from_code("en-US"), Some(Locale::En));
        assert_eq!(Locale::from_code("fr_FR.UTF-8"), None);
        assert_eq!(Locale::from_code("C"), None);
        assert_eq!(Locale::from_code(""), None);
        // The stored choice wins, then the system, then English.
        assert_eq!(resolve(Some(Locale::En), Some(Locale::Id)), Locale::En);
        assert_eq!(resolve(None, Some(Locale::Id)), Locale::Id);
        assert_eq!(resolve(None, None), Locale::En);
    }

    #[test]
    fn indonesian_files_merge_without_duplicate_keys() {
        let summed: usize = ID_FILES.iter().map(|(_, source)| parse(source).len()).sum();
        assert_eq!(summed, id_map().len(), "duplicate keys across Indonesian domain files");
    }

    #[test]
    fn indonesian_keys_exist_in_english_with_matching_placeholders() {
        // A translation may only translate keys English has,
        // and it must keep the source's placeholders exactly:
        // a dropped {count} would render the placeholder raw.
        fn placeholders(value: &str) -> Vec<String> {
            let mut found = Vec::new();
            let mut rest = value;
            while let Some(open) = rest.find('{') {
                let Some(close) = rest[open..].find('}') else { break };
                found.push(rest[open..=open + close].to_owned());
                rest = &rest[open + close + 1..];
            }
            found.sort();
            found
        }
        for (key, value) in id_map() {
            let en = en_map().get(key).unwrap_or_else(|| panic!("id key {key} has no en source"));
            assert_eq!(
                placeholders(value),
                placeholders(en),
                "placeholder mismatch for {key}: id {value:?} vs en {en:?}"
            );
        }
    }

    fn domain_map(files: &[(&str, &str)], domain: &str) -> HashMap<String, String> {
        let source = files.iter().find(|(name, _)| *name == domain).map(|(_, source)| *source);
        parse(source.unwrap_or_else(|| panic!("no {domain} domain file")))
    }

    /// Indonesian is complete: every domain file carries
    /// every English key, so no surface falls back to English
    /// on an Indonesian system. A new English string without
    /// its Indonesian translation fails here (and in
    /// scripts/check-locales.py) instead of shipping mixed.
    #[test]
    fn indonesian_catalog_is_complete() {
        for (domain, _) in EN_FILES {
            let en = domain_map(EN_FILES, domain);
            let id = domain_map(ID_FILES, domain);
            let missing: Vec<&String> = en.keys().filter(|k| !id.contains_key(*k)).collect();
            assert!(missing.is_empty(), "id/{domain}.toml misses {missing:?}");
        }
        assert_eq!(en_map().len(), id_map().len(), "en/id key counts differ");
    }

    /// The About page and the Help page's shared app-info block
    /// draw every user-visible string from the locale map: each
    /// `about_page.*` key exists in both catalogs, resolves in
    /// Indonesian to the Indonesian string (not the English one),
    /// and is actually referenced by one of the two pages, so a
    /// hardcoded literal bypassing the map fails here.
    #[test]
    fn about_page_strings_come_from_the_locale_map() {
        const ABOUT_KEYS: &[&str] = &[
            "about_page.updates",
            "about_page.status",
            "about_page.status_not_checked",
            "about_page.status_checking",
            "about_page.status_up_to_date",
            "about_page.status_available",
            "about_page.status_available_generic",
            "about_page.status_downloading",
            "about_page.status_ready",
            "about_page.status_ready_installer",
            "about_page.version_check",
            "about_page.check_updates",
            "about_page.auto_check",
            "about_page.release_page",
            "about_page.system_package",
            "about_page.system_package_body",
            "about_page.update",
            "about_page.update_now",
            "about_page.finish",
            "about_page.restart_now",
            "about_page.install_now",
            "about_page.app",
            "about_page.live_mode",
            "about_page.live_mode_test",
            "about_page.demo_mode",
            "about_page.version",
            "about_page.license",
            "about_page.repository",
            "about_page.people",
            "about_page.created_by",
            "about_page.report_bug",
            "about_page.built_with",
            "about_page.built_egui",
            "about_page.built_whatsapp_rust",
            "about_page.built_rusqlite",
            "about_page.built_tokio",
            "about_page.built_keyring",
            "about_page.built_image",
            "about_page.built_ureq",
            "about_page.legal",
            "about_page.unofficial",
            "about_page.unofficial_body",
        ];
        // "Status" is spelled the same in Indonesian; every other
        // string must actually change with the locale.
        const SAME_IN_ID: &[&str] = &["about_page.status"];
        let about = include_str!("settings/about.rs");
        let help = include_str!("settings/help.rs");
        for key in ABOUT_KEYS {
            let en = en_map().get(*key).unwrap_or_else(|| panic!("{key} missing from en"));
            let id = id_map().get(*key).unwrap_or_else(|| panic!("{key} missing from id"));
            assert!(!en.is_empty() && !id.is_empty(), "{key} is empty");
            assert_eq!(t_in(Locale::En, key), *en, "{key} does not resolve in English");
            assert_eq!(t_in(Locale::Id, key), *id, "{key} does not resolve in Indonesian");
            if !SAME_IN_ID.contains(key) {
                assert_ne!(id, en, "{key} is not translated into Indonesian");
            }
            let needle = format!("\"{key}\"");
            assert!(
                about.contains(&needle) || help.contains(&needle),
                "{key} is not referenced by the About or Help page"
            );
        }
    }

    /// The settings gaps the About fix left behind: the
    /// Notifications page's first rows, the update failure
    /// sentences, and the autostart notices. Every string
    /// below must exist in both catalogs, resolve via `t_in`
    /// in both locales, and be referenced by an actual
    /// `t`/`tf` lookup in its page, so a hardcoded literal
    /// (or a catalog key the page never looks up, like the
    /// notification rows were) fails here.
    #[test]
    fn settings_gap_strings_come_from_the_locale_map() {
        // Keys that did not exist at all before this fix.
        const NEW_KEYS: &str = "notifications.groups_caption \
            notifications.preview_caption notifications.autostart_change_failed \
            notifications.autostart_save_failed \
            notifications.autostart_save_failed_unrestored \
            about_page.failure_bad_release_data about_page.failure_untrusted_asset \
            about_page.failure_checksum_mismatch about_page.failure_checksum_unreadable \
            about_page.failure_no_asset about_page.failure_size_mismatch \
            about_page.failure_file_operation about_page.failure_net_timeout \
            about_page.failure_net_status about_page.failure_net_unreachable \
            about_page.failure_no_checksum_file about_page.failure_unsigned_release \
            about_page.failure_check_stopped about_page.failure_download_stopped \
            about_page.failure_signature_unreadable \
            about_page.failure_signature_too_large about_page.failure_checksum_too_large \
            about_page.failure_size_unknown about_page.failure_download_save \
            about_page.failure_download_interrupted \
            about_page.failure_system_package_update \
            about_page.failure_signature_mismatch \
            about_page.failure_checksum_missing_entry \
            about_page.failure_updates_folder about_page.failure_swap_failed \
            about_page.failure_restart_failed \
            about_page.failure_installer_launch_failed";
        // Keys that already existed but the Notifications page
        // never looked up (it passed the English text instead).
        const WIRED_KEYS: &[&str] = &[
            "notifications.messages_row",
            "notifications.groups_row",
            "notifications.sound",
            "notifications.preview",
        ];
        let notifications = include_str!("settings/notifications.rs");
        let update = include_str!("update.rs");
        // Whitespace is stripped before the reference check, so
        // a lookup rustfmt wraps across lines still counts.
        let pages: Vec<String> = [notifications, update]
            .iter()
            .map(|page| page.chars().filter(|c| !c.is_whitespace()).collect())
            .collect();
        for key in NEW_KEYS.split_whitespace().chain(WIRED_KEYS.iter().copied()) {
            let en = en_map().get(key).unwrap_or_else(|| panic!("{key} missing from en"));
            let id = id_map().get(key).unwrap_or_else(|| panic!("{key} missing from id"));
            assert!(!en.is_empty() && !id.is_empty(), "{key} is empty");
            assert_eq!(t_in(Locale::En, key), *en, "{key} does not resolve in English");
            assert_eq!(t_in(Locale::Id, key), *id, "{key} does not resolve in Indonesian");
            assert_ne!(id, en, "{key} is not translated into Indonesian");
            let plain = format!("i18n::t(\"{key}\")");
            let filled = format!("i18n::tf(\"{key}\"");
            assert!(
                pages.iter().any(|page| page.contains(&plain) || page.contains(&filled)),
                "{key} is not referenced by a t/tf lookup in its page"
            );
        }
    }

    /// The settings shell's fallback panel title: when a live
    /// session has no account name, the panel header falls back
    /// to a generic live account label. That label must exist
    /// in both catalogs, resolve via `t_in` in both locales,
    /// and be referenced by an actual `t` lookup in the shell,
    /// so the hardcoded English literal fails here.
    #[test]
    fn shell_title_string_comes_from_the_locale_map() {
        const KEY: &str = "settings.live_account";
        let en = en_map().get(KEY).unwrap_or_else(|| panic!("{KEY} missing from en"));
        let id = id_map().get(KEY).unwrap_or_else(|| panic!("{KEY} missing from id"));
        assert!(!en.is_empty() && !id.is_empty(), "{KEY} is empty");
        assert_eq!(t_in(Locale::En, KEY), *en, "{KEY} does not resolve in English");
        assert_eq!(t_in(Locale::Id, KEY), *id, "{KEY} does not resolve in Indonesian");
        assert_ne!(id, en, "{KEY} is not translated into Indonesian");
        let shell = include_str!("settings/shell.rs");
        let shell: String = shell.chars().filter(|c| !c.is_whitespace()).collect();
        let plain = format!("i18n::t(\"{KEY}\")");
        assert!(
            shell.contains(&plain),
            "{KEY} is not referenced by a t lookup in the settings shell"
        );
    }

    /// The connect flow's account popup header: when a live
    /// session has no account name, the header falls back to
    /// the same generic live account label as the settings
    /// shell. That label must be referenced by an actual `t`
    /// lookup in connect.rs, so the hardcoded English literal
    /// fails here.
    #[test]
    fn connect_title_string_comes_from_the_locale_map() {
        const KEY: &str = "settings.live_account";
        let en = en_map().get(KEY).unwrap_or_else(|| panic!("{KEY} missing from en"));
        let id = id_map().get(KEY).unwrap_or_else(|| panic!("{KEY} missing from id"));
        assert!(!en.is_empty() && !id.is_empty(), "{KEY} is empty");
        assert_eq!(t_in(Locale::En, KEY), *en, "{KEY} does not resolve in English");
        assert_eq!(t_in(Locale::Id, KEY), *id, "{KEY} does not resolve in Indonesian");
        assert_ne!(id, en, "{KEY} is not translated into Indonesian");
        let connect = include_str!("connect.rs");
        let stripped: String = connect.chars().filter(|c| !c.is_whitespace()).collect();
        let plain = format!("i18n::t(\"{KEY}\")");
        assert!(
            stripped.contains(&plain),
            "{KEY} is not referenced by a t lookup in the connect flow"
        );
        assert!(
            !connect.contains("\"Live account\""),
            "connect flow still hardcodes the Live account literal"
        );
    }

    #[test]
    fn poll_builder_strings_resolve_in_both_locales() {
        // The poll builder's strings: its title, the field
        // placeholders, the buttons, the toggle and the notices
        // on its send and vote paths. Every one must exist in English and carry an
        // Indonesian entry, so the form never renders half in
        // English on an Indonesian system.
        const POLL_BUILDER_KEYS: &[&str] = &[
            "poll.create_title",
            "poll.question",
            "poll.send",
            "poll.option",
            "poll.allow_multiple",
            "poll.error_needs_question_and_options",
            "poll.channel_loading",
            "common.close",
        ];
        for key in POLL_BUILDER_KEYS {
            let en = en_map().get(*key).unwrap_or_else(|| panic!("{key} missing from en"));
            assert!(!en.is_empty(), "{key} is empty in en");
            let id = id_map().get(*key).unwrap_or_else(|| panic!("{key} missing from id"));
            assert_eq!(t_in(Locale::Id, key), *id, "{key} does not resolve through the id map");
            assert_ne!(*id, *en, "{key} is untranslated in id");
        }
        // And the builder itself must not keep any of its old
        // hardcoded English literals.
        let source = include_str!("rich_ui/poll.rs");
        for literal in [
            "\"Cancel\"",
            "\"Send poll\"",
            "\"Question\"",
            "\"Option\"",
            "\"+ Add option\"",
            "\"Mark as the correct answer\"",
            "\"Quiz\"",
            "\"Allow multiple answers\"",
            "\"One correct answer. People see it once they vote.\"",
            "\"A poll needs a question and at least two options.\"",
            "\"Mark the correct answer before sending a quiz.\"",
            "\"Loading this channel's updates. Try the vote again in a moment.\"",
        ] {
            assert!(!source.contains(literal), "poll builder still hardcodes {literal}");
        }
    }

    #[test]
    fn indonesian_lookup_resolves_indonesian_not_english() {
        // The catalog is complete, so an Indonesian lookup
        // resolves the Indonesian string on primary and
        // secondary surfaces alike, never the English one
        // (cognates like "Speaker" aside).
        assert_eq!(t_in(Locale::Id, "nav.chats"), id_map()["nav.chats"]);
        assert_ne!(t_in(Locale::Id, "nav.chats"), en_map()["nav.chats"]);
        assert_eq!(t_in(Locale::Id, "call.decline"), id_map()["call.decline"]);
        assert_ne!(t_in(Locale::Id, "call.decline"), en_map()["call.decline"]);
    }

    #[test]
    fn tf2_fills_both_placeholders_in_one_pass() {
        // Values carrying the other placeholder's text stay
        // verbatim; an unknown placeholder is left standing.
        assert_eq!(
            tf2("notice.group_sender", ("sender", "{title}"), ("title", "{sender}")),
            "{title} in {sender}"
        );
        assert_eq!(
            tf2("notice.new_messages_in_chats", ("messages", "4"), ("chats", "2")),
            "4 new messages in 2 chats"
        );
    }

    #[test]
    fn localized_notice_wording_matches_native_terms() {
        // The chat term is "chat", polls are "jajak pendapat",
        // and the not-attached line reads "Tidak dilampirkan".
        for key in [
            "call.open_chat_first",
            "error.chat_address_refused",
            "attach.different_chat_files",
            "shell.link_chat_missing",
            "shell.link_chat_locked",
        ] {
            let value = t_in(Locale::Id, key);
            assert!(value.contains("chat") || value.contains("Chat"), "{key}: {value}");
            assert!(!value.to_lowercase().contains("obrolan"), "{key}: {value}");
        }
        for key in ["notice.creating_poll", "poll.create_title", "poll.send", "attach.poll"] {
            let value = t_in(Locale::Id, key);
            assert!(value.contains("jajak pendapat"), "{key}: {value}");
            assert!(!value.contains("polling"), "{key}: {value}");
        }
        assert!(
            t_in(Locale::Id, "attach.not_attached").starts_with("Tidak dilampirkan"),
            "not-attached wording"
        );
        // View-once and media labels resolve in both locales.
        assert_eq!(t_in(Locale::Id, "message.opened"), "Dibuka");
        assert_eq!(t_in(Locale::Id, "message.photo"), "Foto");
        assert_eq!(t_in(Locale::Id, "message.document"), "Dokumen");
        assert_eq!(t_in(Locale::En, "message.video"), "Video");
        assert_eq!(tf("video.audio_codec_type", "type", "0x69"), "MPEG-4 audio (type 0x69)");
        // Failure lines added with the hardcoded-string sweep
        // resolve to real copy, not raw keys, in Indonesian.
        for key in [
            "voice.encode_failed",
            "video.audio_codec_unsupported",
            "video.audio_read_failed",
            "video.file_read_failed",
        ] {
            let value = t_in(Locale::Id, key);
            assert_ne!(value, key, "{key} resolves to itself");
            assert_ne!(value, en_map()[key], "{key} still English in Indonesian");
        }
    }

    #[test]
    fn locale_codes_accept_system_spellings() {
        // The spellings operating systems and settings documents
        // actually produce: case, region, encoding, and modifier
        // suffixes all reduce to the language.
        assert_eq!(Locale::from_code("ID"), Some(Locale::Id));
        assert_eq!(Locale::from_code("Id_Id.Utf-8"), Some(Locale::Id));
        assert_eq!(Locale::from_code("id_ID@euro"), Some(Locale::Id));
        assert_eq!(Locale::from_code("in_ID"), Some(Locale::Id));
        assert_eq!(Locale::from_code("EN-us"), Some(Locale::En));
        assert_eq!(Locale::from_code("  en_GB.UTF-8  "), Some(Locale::En));
        // The C/POSIX locales and unknown languages name no
        // shipped catalog, so resolution falls through.
        assert_eq!(Locale::from_code("C.UTF-8"), None);
        assert_eq!(Locale::from_code("POSIX"), None);
        assert_eq!(Locale::from_code("ms_MY"), None);
        assert_eq!(Locale::from_code("-ID"), None);
        // The stored code round-trips through the parser.
        for locale in [Locale::En, Locale::Id] {
            assert_eq!(Locale::from_code(locale.code()), Some(locale));
        }
    }

    #[test]
    fn locale_parse_keeps_only_string_entries() {
        // A malformed bundled file degrades to an empty map
        // (lookups fall back to keys) instead of panicking at
        // startup, and non-string values never reach a lookup.
        assert!(parse("this is = = not toml").is_empty());
        let parsed = parse("a = \"one\"\nb = 2\nc = true\n[section]\nd = \"nested\"\n");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed["a"], "one");
        // Later files win on a duplicate key in the merge; the
        // shipped catalogs are separately fenced against
        // duplicates, so this only pins the merge order.
        let merged = merge(&[("one", "k = \"first\"\n"), ("two", "k = \"second\"\n")]);
        assert_eq!(merged["k"], "second");
    }

    #[test]
    fn month_and_weekday_names_cover_their_ranges() {
        // Every in-range month and weekday resolves to a real
        // name in both catalogs, never the raw key, and
        // out-of-range values render empty instead of a key.
        for month in 1..=12 {
            let key = format!("time.month_{month}");
            for locale in [Locale::En, Locale::Id] {
                let value = t_in(locale, &key);
                assert_ne!(value, key, "{key} unresolved");
                assert!(!value.is_empty(), "{key} empty");
            }
        }
        for weekday in 0..=6 {
            let key = format!("time.weekday_{weekday}");
            for locale in [Locale::En, Locale::Id] {
                let value = t_in(locale, &key);
                assert_ne!(value, key, "{key} unresolved");
                assert!(!value.is_empty(), "{key} empty");
            }
        }
        assert_eq!(month_name(0), "");
        assert_eq!(month_name(13), "");
        assert_eq!(weekday_name(7), "");
        assert_eq!(weekday_name(u32::MAX), "");
    }
}

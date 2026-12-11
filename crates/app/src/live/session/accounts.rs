//! Account slots: several linked sessions on one device.
//!
//! The backend already stores each account under
//! `accounts/<account_id>/`; this module is the app side of
//! that: allocating a fresh slot for an added account (so
//! its pairing always starts from an empty store and shows
//! a fresh QR code, never the linked state of the account
//! already on the device), parking the running session
//! without unlinking it, switching between stored slots,
//! and the in-app demo session entered from the connect
//! screen. One session runs at a time; the others stay
//! stored on disk, untouched, and the account switcher
//! lists them all.

use crate::state::AccountSlot;

/// The first slot's id, kept from the single-account era so
/// an existing install's session and archive stay where
/// they are.
pub(crate) const DEFAULT_ACCOUNT: &str = "default";

/// Where one slot's chat archive lives. The first slot
/// keeps the historical top-level `archive.db`; every added
/// slot keeps its own archive beside its session store, so
/// accounts never read each other's history.
pub(crate) fn archive_path_for(data_dir: &std::path::Path, account_id: &str) -> std::path::PathBuf {
    if account_id == DEFAULT_ACCOUNT {
        data_dir.join("archive.db")
    } else {
        data_dir.join("accounts").join(account_id).join("archive.db")
    }
}

/// One slot's archive path with its parent directory
/// created, ready to open.
pub(crate) fn prepare_archive_path(
    data_dir: &std::path::Path,
    account_id: &str,
) -> std::path::PathBuf {
    let path = archive_path_for(data_dir, account_id);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    path
}

/// Whether this platform's default file system treats two
/// slot ids that differ only in letter case as the same
/// folder. Windows and macOS do, so there `Account-2` and
/// `account-2` are one stored session, never two; on Linux
/// they are two folders and stay two slots.
const CASE_INSENSITIVE_SLOT_FS: bool = cfg!(any(windows, target_os = "macos"));

/// Whether two slot ids name the same stored session on
/// this platform (see [`CASE_INSENSITIVE_SLOT_FS`]).
pub(crate) fn same_slot_id(a: &str, b: &str) -> bool {
    same_slot_id_on(a, b, CASE_INSENSITIVE_SLOT_FS)
}

fn same_slot_id_on(a: &str, b: &str, case_insensitive: bool) -> bool {
    if case_insensitive {
        a.to_lowercase() == b.to_lowercase()
    } else {
        a == b
    }
}

/// The spelling a registry id is stored under. The first
/// slot's id is historical and exact (`default` decides
/// the top-level archive path), so on a case-insensitive
/// file system a `Default` line names that same slot and
/// is canonicalized to it instead of opening the stored
/// session beside a fresh, empty archive. On Linux the
/// two spellings are two folders and both stand.
fn canonical_slot_id(id: &str, case_insensitive: bool) -> &str {
    if case_insensitive && same_slot_id_on(id, DEFAULT_ACCOUNT, true) {
        DEFAULT_ACCOUNT
    } else {
        id
    }
}

/// One entry per stored session, first occurrence wins, so
/// a registry that picked up duplicate lines lists each
/// slot once and rewriting it heals the file.
fn dedupe_slots(slots: Vec<AccountSlot>, case_insensitive: bool) -> Vec<AccountSlot> {
    let mut kept: Vec<AccountSlot> = Vec::with_capacity(slots.len());
    for slot in slots {
        if !kept.iter().any(|seen| same_slot_id_on(&seen.id, &slot.id, case_insensitive)) {
            kept.push(slot);
        }
    }
    kept
}

/// Whether a slot id can name its folder under `accounts/`
/// on every platform the data directory may move to. The
/// ids the app mints (`default`, `account-<n>`) always
/// pass; a registry line that does not is not a slot this
/// build can open. Windows reserves the device names,
/// strips a trailing dot (aliasing the slot without it),
/// reads a colon as an alternate data stream, and forbids
/// the remaining characters outright; a bare dot segment
/// joins straight back to the data directory, aliasing
/// the first slot's archive and session store.
fn is_portable_slot_id(id: &str) -> bool {
    if id.is_empty()
        || id == "."
        || id == ".."
        || id.ends_with('.')
        || id.len() > 255
        || id.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || id.chars().any(char::is_control)
    {
        return false;
    }
    let stem = id.split('.').next().unwrap_or(id).to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return false;
    }
    let reserved_numbered = ["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|rest| {
            rest.len() == 1 && matches!(rest, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
        })
    });
    !reserved_numbered
}

/// The next free slot id given the ids already taken. Ids
/// are never reused while their directory exists, so an
/// added account can never inherit a previous slot's
/// session store by accident. On a case-insensitive file
/// system a taken `Account-2` also blocks `account-2`:
/// minting it would pair the new account inside the
/// stored session's folder.
pub(crate) fn next_account_id(taken: &[String]) -> String {
    next_account_id_on(taken, CASE_INSENSITIVE_SLOT_FS)
}

fn next_account_id_on(taken: &[String], case_insensitive: bool) -> String {
    let mut n = 2;
    loop {
        let candidate = format!("account-{n}");
        if !taken.iter().any(|id| same_slot_id_on(id, &candidate, case_insensitive)) {
            return candidate;
        }
        n += 1;
    }
}

/// The registry file: one `id<TAB>label` line per slot,
/// labels only (never credentials). It exists so the
/// switcher can name stored accounts without opening their
/// encrypted stores.
pub(crate) fn registry_path(data_dir: &std::path::Path) -> std::path::PathBuf {
    data_dir.join("accounts-registry.txt")
}

/// Whether `id` names a slot of the GPUI binary's
/// namespace (`gpui`, `gpui-<n>`) inside the shared data
/// directory. Those slots are that binary's alone: this
/// shell never lists, opens or rewrites them, so the two
/// binaries can never run one session store at once.
/// Case folds because Windows and macOS fold folder
/// names, where `GPUI-2` is the same folder as `gpui-2`.
pub(crate) fn is_gpui_slot_id(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    lower == "gpui"
        || lower
            .strip_prefix("gpui-")
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// The GPUI binary's registry lines, verbatim: a registry
/// rewrite by this shell carries them through untouched
/// even though its own roster never lists them.
pub(crate) fn preserved_gpui_registry_lines(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        if line.split_once('\t').is_some_and(|(id, _)| is_gpui_slot_id(id.trim())) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

pub(crate) fn parse_registry(text: &str) -> Vec<AccountSlot> {
    let slots = text
        .lines()
        .filter_map(|line| {
            let (id, label) = line.split_once('\t')?;
            let id = id.trim();
            if !is_portable_slot_id(id) || is_gpui_slot_id(id) {
                return None;
            }
            let id = canonical_slot_id(id, CASE_INSENSITIVE_SLOT_FS);
            Some(AccountSlot { id: id.to_owned(), label: label.trim().to_owned() })
        })
        .collect();
    dedupe_slots(slots, CASE_INSENSITIVE_SLOT_FS)
}

pub(crate) fn format_registry(slots: &[AccountSlot]) -> String {
    dedupe_slots(slots.to_vec(), CASE_INSENSITIVE_SLOT_FS)
        .iter()
        .map(|slot| format!("{}\t{}\n", slot.id, slot.label.replace(['\t', '\n', '\r'], " ")))
        .collect()
}

/// Every slot stored under `data_dir`: the registry's
/// labels merged with the slot directories actually on
/// disk (a slot whose session store exists is listed even
/// if its label was never recorded). The first slot is
/// listed when it has a session store or an archive.
pub(crate) fn discover_accounts(data_dir: &std::path::Path) -> Vec<AccountSlot> {
    let mut slots: Vec<AccountSlot> = std::fs::read_to_string(registry_path(data_dir))
        .map(|text| parse_registry(&text))
        .unwrap_or_default();
    let mut on_disk: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(data_dir.join("accounts")) {
        for entry in entries.flatten() {
            if entry.path().join("session.db").is_file() {
                if let Some(name) = entry.file_name().to_str() {
                    // The GPUI binary's slots share this
                    // directory; they are never this
                    // shell's to list or open.
                    if !is_gpui_slot_id(name) {
                        on_disk.push(name.to_owned());
                    }
                }
            }
        }
    }
    if data_dir.join("archive.db").is_file() && !on_disk.iter().any(|id| id == DEFAULT_ACCOUNT) {
        on_disk.push(DEFAULT_ACCOUNT.to_owned());
    }
    on_disk.sort();
    // The first slot reads first, the rest in id order.
    on_disk.sort_by_key(|id| id != DEFAULT_ACCOUNT);
    for id in on_disk {
        // A registry spelling that differs from the folder
        // only in case names the same stored session on a
        // case-insensitive file system: keep its label, but
        // adopt the folder's spelling so the switcher, the
        // archive path, and the next registry write all
        // agree on one id.
        if let Some(slot) = slots.iter_mut().find(|slot| same_slot_id(&slot.id, &id)) {
            slot.id = id;
        } else {
            slots.push(AccountSlot { label: String::new(), id });
        }
    }
    slots.retain(|slot| {
        slot.id == DEFAULT_ACCOUNT
            || data_dir.join("accounts").join(&slot.id).join("session.db").is_file()
    });
    slots.sort_by(|a, b| {
        (a.id != DEFAULT_ACCOUNT).cmp(&(b.id != DEFAULT_ACCOUNT)).then(a.id.cmp(&b.id))
    });
    dedupe_slots(slots, CASE_INSENSITIVE_SLOT_FS)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn added_accounts_always_get_a_fresh_slot() {
        // The regression behind the linked-state QR screen:
        // adding an account while one is linked must never
        // reuse that account's slot.
        assert_eq!(next_account_id(&["default".to_owned()]), "account-2");
        assert_eq!(next_account_id(&["default".to_owned(), "account-2".to_owned()]), "account-3");
        assert_eq!(next_account_id(&[]), "account-2");
    }

    #[test]
    fn each_slot_keeps_its_own_archive() {
        let dir = std::path::Path::new("/data");
        assert_eq!(archive_path_for(dir, "default"), dir.join("archive.db"));
        assert_eq!(archive_path_for(dir, "account-2"), dir.join("accounts/account-2/archive.db"));
        assert_ne!(archive_path_for(dir, "account-2"), archive_path_for(dir, "account-3"));
    }

    #[test]
    fn registry_round_trips_and_rejects_paths() {
        let slots = vec![
            AccountSlot { id: "default".to_owned(), label: "Alex".to_owned() },
            AccountSlot { id: "account-2".to_owned(), label: "Sam".to_owned() },
        ];
        assert_eq!(parse_registry(&format_registry(&slots)), slots);
        assert!(parse_registry("../evil\tX\n").is_empty());
        assert!(parse_registry("..\tX\n").is_empty(), "a dot segment aliases the data dir");
        assert!(parse_registry(".\tX\n").is_empty());
        assert!(parse_registry("a\\b\tX\n").is_empty());
        assert!(parse_registry("no-tab-line\n").is_empty());
    }

    #[test]
    fn registry_keeps_one_entry_per_slot_id() {
        // A registry that picked up duplicate lines (an
        // interrupted rewrite, a hand edit, a merge of two
        // data directories) must not list the same stored
        // session twice in the switcher, and rewriting it
        // must heal the file instead of persisting the
        // duplicates forever.
        let slots = parse_registry("account-2\tSam\naccount-2\tSam again\ndefault\tAlex\n");
        let ids: Vec<&str> = slots.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["account-2", "default"]);
        assert_eq!(slots[0].label, "Sam", "the first label wins");
        let duplicated = vec![
            AccountSlot { id: "account-2".to_owned(), label: "Sam".to_owned() },
            AccountSlot { id: "account-2".to_owned(), label: "Sam again".to_owned() },
        ];
        assert_eq!(format_registry(&duplicated), "account-2\tSam\n");
    }

    #[test]
    fn registry_rejects_ids_that_are_not_portable_folder_names() {
        // A slot id becomes one folder name under accounts/
        // on every platform the data directory may move to.
        // Windows reserves device names, strips a trailing
        // dot (aliasing the slot without it), reads a colon
        // as an alternate data stream, and forbids the rest
        // of these characters outright, so none of them can
        // name a session store there.
        for id in [
            "CON",
            "con.txt",
            "PRN",
            "AUX",
            "NUL",
            "COM1",
            "lpt9",
            "account-2.",
            "account-2:old",
            "a<b",
            "a>b",
            "a\"b",
            "a|b",
            "a?b",
            "a*b",
        ] {
            assert!(parse_registry(&format!("{id}\tX\n")).is_empty(), "{id} is not portable");
        }
        // The ids the app itself mints stay valid.
        assert_eq!(parse_registry("default\tAlex\naccount-2\tSam\n").len(), 2);
        // A folder name past the common 255-byte limit
        // cannot be created on the target either.
        let long = "a".repeat(256);
        assert!(parse_registry(&format!("{long}\tX\n")).is_empty());
    }

    #[test]
    fn case_variants_are_one_slot_only_where_the_file_system_says_so() {
        // Windows and macOS fold case in folder names, so
        // there the two spellings are one stored session:
        // listing both would duplicate it in the switcher,
        // and minting `account-2` beside a taken
        // `Account-2` would pair a new account inside the
        // stored session's folder. On Linux they are two
        // folders and both stay.
        let slots = vec![
            AccountSlot { id: "Account-2".to_owned(), label: "Sam".to_owned() },
            AccountSlot { id: "account-2".to_owned(), label: "Sam again".to_owned() },
        ];
        assert_eq!(dedupe_slots(slots.clone(), true).len(), 1);
        assert_eq!(dedupe_slots(slots, false).len(), 2);
        assert_eq!(next_account_id_on(&["Account-2".to_owned()], true), "account-3");
        assert_eq!(next_account_id_on(&["Account-2".to_owned()], false), "account-2");
        assert!(same_slot_id_on("Default", "default", true));
        assert!(!same_slot_id_on("Default", "default", false));
        assert_eq!(canonical_slot_id("Default", true), "default");
        assert_eq!(canonical_slot_id("Default", false), "Default");
        assert_eq!(canonical_slot_id("account-2", true), "account-2");
    }

    #[test]
    fn discovery_never_lists_a_stored_session_twice() {
        let dir =
            std::env::temp_dir().join(format!("whatnext-accounts-dup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let slot = dir.join("accounts").join("account-2");
        std::fs::create_dir_all(&slot).unwrap();
        std::fs::write(slot.join("session.db"), b"x").unwrap();
        std::fs::write(dir.join("accounts-registry.txt"), "account-2\tSam\naccount-2\tSam again\n")
            .unwrap();
        let slots = discover_accounts(&dir);
        let ids: Vec<&str> = slots.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["account-2"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn gpui_slots_are_never_this_shells_roster() {
        // The GPUI binary keeps its own namespace in the
        // shared data directory. Its slots must not list
        // here (opening one could run two binaries on one
        // session store), and a registry rewrite must
        // carry its lines through untouched.
        assert!(is_gpui_slot_id("gpui"));
        assert!(is_gpui_slot_id("gpui-2"));
        assert!(is_gpui_slot_id("GPUI-2"));
        assert!(!is_gpui_slot_id("default"));
        assert!(!is_gpui_slot_id("account-2"));
        assert!(!is_gpui_slot_id("gpui-"));
        assert!(!is_gpui_slot_id("gpui-x"));
        let text = "default\tAlex\ngpui\tMain\ngpui-2\tWork\naccount-2\tSam\n";
        let ids: Vec<String> = parse_registry(text).into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["default", "account-2"]);
        assert_eq!(preserved_gpui_registry_lines(text), "gpui\tMain\ngpui-2\tWork\n");
        let dir =
            std::env::temp_dir().join(format!("whatnext-accounts-gpui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for id in ["default", "gpui", "gpui-2"] {
            let slot = dir.join("accounts").join(id);
            std::fs::create_dir_all(&slot).unwrap();
            std::fs::write(slot.join("session.db"), b"x").unwrap();
        }
        std::fs::write(dir.join("accounts-registry.txt"), text).unwrap();
        let slots = discover_accounts(&dir);
        let ids: Vec<&str> = slots.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["default"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn discovery_lists_every_stored_session() {
        let dir = std::env::temp_dir().join(format!("whatnext-accounts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for id in ["default", "account-2", "account-3"] {
            let slot = dir.join("accounts").join(id);
            std::fs::create_dir_all(&slot).unwrap();
            std::fs::write(slot.join("session.db"), b"x").unwrap();
        }
        std::fs::write(dir.join("accounts-registry.txt"), "account-2\tSam\n").unwrap();
        let slots = discover_accounts(&dir);
        let ids: Vec<&str> = slots.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["default", "account-2", "account-3"]);
        assert_eq!(slots[1].label, "Sam");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

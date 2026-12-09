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

/// The next free slot id given the ids already taken. Ids
/// are never reused while their directory exists, so an
/// added account can never inherit a previous slot's
/// session store by accident.
pub(crate) fn next_account_id(taken: &[String]) -> String {
    let mut n = 2;
    loop {
        let candidate = format!("account-{n}");
        if !taken.iter().any(|id| id == &candidate) {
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

pub(crate) fn parse_registry(text: &str) -> Vec<AccountSlot> {
    text.lines()
        .filter_map(|line| {
            let (id, label) = line.split_once('\t')?;
            let id = id.trim();
            // A slot id becomes one path segment under
            // accounts/, so it must be exactly that: no
            // separators, and no dot segment either. A bare
            // ".." carries no separator yet joins straight
            // back to the data directory, aliasing the first
            // slot's archive and session store.
            if id.is_empty()
                || id == "."
                || id == ".."
                || id.contains(['/', '\\'])
                || id.chars().any(char::is_control)
            {
                return None;
            }
            Some(AccountSlot { id: id.to_owned(), label: label.trim().to_owned() })
        })
        .collect()
}

pub(crate) fn format_registry(slots: &[AccountSlot]) -> String {
    slots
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
                    on_disk.push(name.to_owned());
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
        if !slots.iter().any(|slot| slot.id == id) {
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
    slots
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
            "CON", "con.txt", "PRN", "AUX", "NUL", "COM1", "lpt9", "account-2.", "account-2:old",
            "a<b", "a>b", "a\"b", "a|b", "a?b", "a*b",
        ] {
            assert!(parse_registry(&format!("{id}\tX\n")).is_empty(), "{id} is not portable");
        }
        // The ids the app itself mints stay valid.
        assert_eq!(parse_registry("default\tAlex\naccount-2\tSam\n").len(), 2);
    }

    #[test]
    fn discovery_never_lists_a_stored_session_twice() {
        let dir =
            std::env::temp_dir().join(format!("whatnext-accounts-dup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let slot = dir.join("accounts").join("account-2");
        std::fs::create_dir_all(&slot).unwrap();
        std::fs::write(slot.join("session.db"), b"x").unwrap();
        std::fs::write(
            dir.join("accounts-registry.txt"),
            "account-2\tSam\naccount-2\tSam again\n",
        )
        .unwrap();
        let slots = discover_accounts(&dir);
        let ids: Vec<&str> = slots.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["account-2"]);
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

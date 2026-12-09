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

use super::*;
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
fn registry_path(data_dir: &std::path::Path) -> std::path::PathBuf {
    data_dir.join("accounts-registry.txt")
}

pub(crate) fn parse_registry(text: &str) -> Vec<AccountSlot> {
    text.lines()
        .filter_map(|line| {
            let (id, label) = line.split_once('\t')?;
            let id = id.trim();
            if id.is_empty() || id.contains(['/', '\\']) {
                return None;
            }
            Some(AccountSlot { id: id.to_owned(), label: label.trim().to_owned() })
        })
        .collect()
}

pub(crate) fn format_registry(slots: &[AccountSlot]) -> String {
    slots
        .iter()
        .map(|slot| format!("{}\t{}\n", slot.id, slot.label.replace(['\t', '\n'], " ")))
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

impl crate::state::App {
    /// Refreshes the switcher's slot list from disk and
    /// records the running account's label when it is known.
    pub(crate) fn refresh_known_accounts(&mut self) {
        if !self.session.live_mode {
            return;
        }
        let data_dir = backend::data_dir();
        let mut slots = discover_accounts(&data_dir);
        if self.session.live_mode
            && !slots.iter().any(|slot| slot.id == self.session.account_id)
        {
            slots.push(AccountSlot { id: self.session.account_id.clone(), label: String::new() });
        }
        if let Some(session) = &self.session.live {
            if session.status.is_linked() && !session.account.is_empty() {
                if let Some(slot) = slots.iter_mut().find(|s| s.id == self.session.account_id) {
                    slot.label = session.account.clone();
                }
            }
        }
        self.session.known_accounts = slots;
        let _ = std::fs::create_dir_all(&data_dir);
        let _ = std::fs::write(
            registry_path(&data_dir),
            format_registry(&self.session.known_accounts),
        );
    }

    /// Parks the running live session without unlinking it:
    /// the backend shuts down (never the disconnect that
    /// ends the link), the mirrors clear like a logout's,
    /// and the slot's session store and archive stay on disk
    /// exactly as they were, ready to resume.
    pub(crate) fn park_live_session(&mut self) {
        if self.session.live.is_some() {
            self.send_backend(BackendCommand::Shutdown);
            self.end_live_session_inner(false, false);
        }
        self.session.live_mode = false;
        self.session.logged_out = false;
    }

    /// Add account: always a fresh pairing in a fresh slot.
    /// The account already linked on this device is parked
    /// untouched and named as the way back; the connect
    /// screen then pairs the new slot from an empty store,
    /// so it shows a new QR code (or phone-code flow),
    /// never the existing account's linked state.
    pub(crate) fn add_account(&mut self, ctx: &egui::Context) {
        let fake = self.session.live_fake;
        if self.session.live_mode && self.session.live.is_some() {
            self.refresh_known_accounts();
            let previous = self.session.account_id.clone();
            let taken: Vec<String> =
                self.session.known_accounts.iter().map(|slot| slot.id.clone()).collect();
            let fresh = next_account_id(&taken);
            self.park_live_session();
            self.session.return_account = Some(previous);
            self.session.account_id = fresh;
        }
        self.session.demo_active = false;
        self.session.demo_resume_account = None;
        self.session.pair_mode = crate::state::PairMode::Qr;
        self.session.pair_code_shown = false;
        self.shell.screen = crate::state::Screen::Connect;
        self.start_live(ctx, fake, false);
    }

    /// Backs out of an added account's pairing and resumes
    /// the account that was parked for it.
    pub(crate) fn cancel_add_account(&mut self, ctx: &egui::Context) {
        let Some(previous) = self.session.return_account.take() else {
            return;
        };
        let fake = self.session.live_fake;
        self.park_live_session();
        self.session.account_id = previous;
        self.shell.screen = crate::state::Screen::Connect;
        self.start_live(ctx, fake, false);
        if self.session.stored_session && self.session.live.is_some() {
            self.session.restore_gate = Some(std::time::Instant::now());
        }
    }

    /// Switches the running session to another stored slot:
    /// the current account parks untouched, the chosen one
    /// resumes from its own store and archive.
    pub(crate) fn switch_account(&mut self, ctx: &egui::Context, account_id: &str) {
        if account_id == self.session.account_id && self.session.live.is_some() {
            self.shell.screen = crate::state::Screen::Chats;
            return;
        }
        let fake = self.session.live_fake;
        self.park_live_session();
        self.session.return_account = None;
        self.session.demo_active = false;
        self.session.demo_resume_account = None;
        self.session.account_id = account_id.to_owned();
        self.shell.screen = crate::state::Screen::Connect;
        self.start_live(ctx, fake, false);
        if self.session.stored_session && self.session.live.is_some() {
            self.session.restore_gate = Some(std::time::Instant::now());
        }
    }

    /// Enters the in-app demo session from the connect
    /// screen: no pairing, the seeded demo dataset, clearly
    /// marked by the shell banner. A pairing flow in
    /// progress parks first and resumes on exit, so looking
    /// at the demo never costs the user their place.
    pub(crate) fn enter_demo_session(&mut self) {
        if self.session.live.is_some() {
            self.session.demo_resume_account = Some(self.session.account_id.clone());
            self.park_live_session();
        }
        let (chats, conversation) = crate::state::demo_seed_chats();
        self.chatlist.chats = chats;
        self.conversation.conversation = conversation;
        self.chatlist.selected_chat = 1;
        self.session.live_mode = false;
        self.session.demo_active = true;
        self.shell.screen = crate::state::Screen::Chats;
        self.shell.conversation_open = false;
        self.sync_conversation();
    }

    /// Leaves the demo session back to the connection
    /// screen, restarting the pairing flow it interrupted
    /// (a fresh QR code for that slot) when there was one.
    pub(crate) fn exit_demo_session(&mut self, ctx: &egui::Context) {
        self.session.demo_active = false;
        self.chatlist.chats = Vec::new();
        self.conversation.conversation = Vec::new();
        self.shell.screen = crate::state::Screen::Connect;
        if let Some(account_id) = self.session.demo_resume_account.take() {
            self.session.account_id = account_id;
            let fake = self.session.live_fake;
            self.start_live(ctx, fake, false);
        }
    }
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
        assert_eq!(
            next_account_id(&["default".to_owned(), "account-2".to_owned()]),
            "account-3"
        );
        assert_eq!(next_account_id(&[]), "account-2");
    }

    #[test]
    fn each_slot_keeps_its_own_archive() {
        let dir = std::path::Path::new("/data");
        assert_eq!(archive_path_for(dir, "default"), dir.join("archive.db"));
        assert_eq!(
            archive_path_for(dir, "account-2"),
            dir.join("accounts/account-2/archive.db")
        );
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
        assert!(parse_registry("no-tab-line\n").is_empty());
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

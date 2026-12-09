//! [`SlotStore`] over the OS keyring, split out of
//! `credentials.rs` so that file stays under its legacy
//! size ceiling. The keyring calls themselves run on a
//! dedicated large-stack thread; see `on_keyring_stack`.

use super::{CredentialError, SlotStore};

/// Stack size for the thread that runs OS keyring calls.
/// On Linux the keyring crate reaches the Secret Service
/// through a vendored libdbus, whose first session-bus setup
/// is deep native work; it must not run on a caller's stack
/// (the UI thread, or a 2 MiB libtest thread carrying a whole
/// app harness, where the parallel app suite aborted with a
/// glibc stack-smashing report inside the first keyring
/// read). Credential reads and writes are rare, so each one
/// runs on a dedicated thread with a main-thread-class stack.
const KEYRING_STACK_BYTES: usize = 8 * 1024 * 1024;

/// Runs one keyring operation on the dedicated large-stack
/// thread. `None` when the thread cannot start or the
/// operation panics; callers report that as a backend that
/// could not answer.
fn on_keyring_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    std::thread::Builder::new()
        .name("whatNext-keyring".into())
        .stack_size(KEYRING_STACK_BYTES)
        .spawn(work)
        .ok()?
        .join()
        .ok()
}

/// [`SlotStore`] over the OS keyring, under one service name.
pub(crate) struct KeyringSlotStore {
    pub(crate) service: &'static str,
}

impl SlotStore for KeyringSlotStore {
    fn read_slot(&self, slot: &str) -> Result<Option<Vec<String>>, CredentialError> {
        let service = self.service;
        let slot = slot.to_owned();
        let saved = on_keyring_stack(move || {
            let entry = keyring::Entry::new(service, &slot)?;
            entry.get_password()
        })
        .ok_or_else(|| CredentialError::Io("the system keyring could not be read".into()))?;
        match saved {
            Ok(raw) => serde_json::from_str(&raw)
                .map(Some)
                .map_err(|e| CredentialError::Corrupt(e.to_string())),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(CredentialError::Io(e.to_string())),
        }
    }

    fn write_slot(&self, slot: &str, keys: &[String]) -> Result<(), CredentialError> {
        let raw =
            serde_json::to_string(keys).map_err(|e| CredentialError::Corrupt(e.to_string()))?;
        let service = self.service;
        let slot = slot.to_owned();
        on_keyring_stack(move || {
            let entry = keyring::Entry::new(service, &slot)?;
            entry.set_password(&raw)
        })
        .ok_or_else(|| CredentialError::Io("the system keyring could not be written".into()))?
        .map_err(|e| CredentialError::Io(e.to_string()))
    }

    fn delete_slot(&self, slot: &str) -> Result<(), CredentialError> {
        let service = self.service;
        let slot = slot.to_owned();
        // The vendored keyring 3.x exposes deletion as
        // `Entry::delete_credential`.
        let deleted = on_keyring_stack(move || {
            let entry = keyring::Entry::new(service, &slot)?;
            entry.delete_credential()
        })
        .ok_or_else(|| CredentialError::Io("the system keyring could not be reached".into()))?;
        match deleted {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(CredentialError::Io(e.to_string())),
        }
    }
}

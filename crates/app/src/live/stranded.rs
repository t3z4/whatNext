//! Store key decisions and stranded data recovery: classifying a key load outcome and moving stranded databases aside. Split out of `live/mod.rs` under the module fences successor-swap pattern (see MODULES.md).

use super::*;

/// What a live start may do about its database key.
pub(crate) enum KeyDecision {
    /// Start under this key.
    Run([u8; 32]),
    /// Do not start; show the user this reason instead.
    Abort(String),
}

/// Decides a live start's database key from the key load.
///
/// A real start fails closed on a load error:
/// a substitute key would open or create the session store under
/// the wrong key, stranding the linked account behind a publicly
/// known key and hiding the real failure (a locked keyring, an
/// unreadable key file). Demo mode is the one exception: the fake
/// backend never opens a database, so the placeholder key it runs
/// under never encrypts anything, and the archive still reports
/// its own unavailability through the usual note.
pub(crate) fn key_decision(
    key_result: &Result<[u8; 32], store::StoreError>,
    fake: bool,
) -> KeyDecision {
    match key_result {
        Ok(key) => KeyDecision::Run(*key),
        Err(_) if fake => KeyDecision::Run([0; 32]),
        Err(e) => KeyDecision::Abort(format!(
            "whatNext could not unlock your saved chats, so it did not connect. \
             The unlock key stored on this device could not be read ({e}). \
             Nothing was changed. Make the key available again (the key file \
             in the app data folder, or unlock your keyring) and try connecting again."
        )),
    }
}

/// The files a start-fresh move sets aside, of those present in
/// `data_dir`: the chat archive and its SQLCipher sidecars, the
/// key file, and every account's session store with its
/// sidecars. These are exactly the files whose presence makes
/// the key loader fail closed (see `store::dbkey`), so setting
/// them aside is what lets a fresh key be minted afterwards.
/// Anything else in the data dir (settings, crash reports,
/// downloads) is not stranded and stays where it is.
pub(crate) fn stranded_files(data_dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    fn push_with_sidecars(files: &mut Vec<std::path::PathBuf>, base: std::path::PathBuf) {
        for suffix in ["", "-wal", "-shm"] {
            files.push(std::path::PathBuf::from(format!("{}{suffix}", base.display())));
        }
    }
    let mut files = Vec::new();
    push_with_sidecars(&mut files, data_dir.join("archive.db"));
    files.push(data_dir.join("db.key"));
    if let Ok(entries) = std::fs::read_dir(data_dir.join("accounts")) {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|f| f.is_dir()) {
                push_with_sidecars(&mut files, entry.path().join("session.db"));
            }
        }
    }
    files.retain(|p| p.exists());
    files
}

/// Moves the stranded data in `data_dir` into a fresh
/// `stranded-<unix seconds>` backup folder inside it, keeping
/// the relative layout, and returns the backup folder. Files
/// are moved, never deleted: the data stays on the device,
/// unreadable without its missing key, until the user removes
/// the folder by hand.
///
/// # Errors
/// The first I/O failure (creating the folder, moving a file);
/// files already moved stay moved, and the caller reports the
/// failure instead of starting over a half-moved data dir.
pub(crate) fn move_stranded_data_aside(
    data_dir: &std::path::Path,
) -> std::io::Result<std::path::PathBuf> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut backup = data_dir.join(format!("stranded-{stamp}"));
    let mut n = 1;
    while backup.exists() {
        n += 1;
        backup = data_dir.join(format!("stranded-{stamp}-{n}"));
    }
    std::fs::create_dir_all(&backup)?;
    for file in stranded_files(data_dir) {
        // Collected from under the data dir by construction;
        // a path that does not strip is skipped rather than
        // panicking a recovery flow mid-move.
        let Ok(rel) = file.strip_prefix(data_dir) else {
            continue;
        };
        let dest = backup.join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::rename(&file, &dest)?;
    }
    Ok(backup)
}

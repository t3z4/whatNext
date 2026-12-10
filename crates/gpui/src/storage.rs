//! Local storage accounting for the Storage and data
//! settings page: what this account slot and the shared
//! media folders actually hold on disk, measured from the
//! filesystem, never estimated.
//!
//! The buckets follow the files the app itself writes.
//! Chats is the slot's encrypted archive (`archive.db`
//! with its write-ahead sidecars). Downloads and cached
//! videos are the two folders the backend saves media
//! into under the data directory root (`downloads` and
//! `video-cache`, the stem contract in the backend's
//! downloads module); both are shared with the egui shell
//! and other account slots, which the page discloses.
//! Other is everything else inside this slot's own
//! directory (the session store, the settings document).
//! Nothing outside those places is counted, so the total
//! is this account's footprint, not the whole data
//! directory: the egui shell's feature state (stickers,
//! pasted temps, exports) is not this shell's to claim
//! or to clear.
//!
//! Clearing is deliberately narrow. Cached videos are a
//! bounded working set the backend already evicts, so
//! clearing them only costs a re-download on next play.
//! Downloads are files the user saved on purpose, so
//! they clear under their own confirm. The archive and
//! the session store are never touched here; chats leave
//! through the chat history rows, with the wire
//! confirmations those carry. Only regular files
//! directly inside a media folder are removed: symlinks
//! are neither followed nor deleted, and subdirectories
//! are left alone.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The two roots the accounting reads: the data
/// directory (shared media folders) and this account
/// slot's own directory inside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageRoots {
    /// Platform data directory root.
    pub data_dir: PathBuf,
    /// This slot's directory, `accounts/<id>` under the
    /// root.
    pub slot_dir: PathBuf,
}

/// One chat's saved and cached media, grouped by the
/// user part the download stem carries. The caller
/// resolves the part to a chat name where it can; an
/// unmatched part (a chat since deleted, another slot's
/// download) still counts and still clears by part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMediaUsage {
    /// Filename-safe user part of the chat address, the
    /// stem prefix every download of the chat carries.
    pub user_part: String,
    /// Bytes across downloads and cached videos.
    pub bytes: u64,
    /// Files across both folders.
    pub files: usize,
}

/// Measured storage, one frame of the settings page.
/// Every figure is a filesystem sum taken at measure
/// time; a folder that does not exist yet measures
/// zero, which is the truth before the first download.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StorageReport {
    /// Archive database and its sidecars in the slot.
    pub chats_bytes: u64,
    /// Saved media in the shared downloads folder.
    pub downloads_bytes: u64,
    /// Playback files in the shared video cache.
    pub video_cache_bytes: u64,
    /// Everything else in the slot directory.
    pub other_bytes: u64,
    /// Per-chat media, largest first.
    pub per_chat: Vec<ChatMediaUsage>,
}

impl StorageReport {
    /// Total measured bytes.
    #[must_use]
    pub const fn total(&self) -> u64 {
        self.chats_bytes + self.downloads_bytes + self.video_cache_bytes + self.other_bytes
    }
}

/// Which shared media folder a clear empties.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageClear {
    /// The video cache: re-downloadable on next play.
    VideoCache,
    /// Saved downloads: the user's own files.
    Downloads,
}

/// What one clear actually removed. A file that would
/// not delete counts as failed and stays in the next
/// measure; nothing here claims bytes it did not free.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClearOutcome {
    /// Files removed.
    pub files: usize,
    /// Bytes those files held.
    pub bytes: u64,
    /// Files that refused removal.
    pub failed: usize,
}

impl StorageRoots {
    fn downloads_dir(&self) -> PathBuf {
        self.data_dir.join("downloads")
    }

    fn video_cache_dir(&self) -> PathBuf {
        self.data_dir.join("video-cache")
    }

    /// Measures every bucket from disk. Unreadable
    /// entries are skipped rather than failing the page:
    /// a partial sum of real files beats no page, and
    /// the clear paths report their own failures.
    #[must_use]
    pub fn measure(&self) -> StorageReport {
        let mut per_chat: BTreeMap<String, ChatMediaUsage> = BTreeMap::new();
        let downloads_bytes = measure_media_dir(&self.downloads_dir(), &mut per_chat);
        let video_cache_bytes = measure_media_dir(&self.video_cache_dir(), &mut per_chat);
        let mut per_chat: Vec<ChatMediaUsage> = per_chat.into_values().collect();
        per_chat.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.user_part.cmp(&b.user_part)));
        let (chats_bytes, other_bytes) = measure_slot(&self.slot_dir);
        StorageReport { chats_bytes, downloads_bytes, video_cache_bytes, other_bytes, per_chat }
    }

    /// Empties one shared media folder of its regular
    /// files. The folder itself stays, so the next
    /// download lands where the backend expects.
    #[must_use]
    pub fn clear(&self, target: StorageClear) -> ClearOutcome {
        let dir = match target {
            StorageClear::VideoCache => self.video_cache_dir(),
            StorageClear::Downloads => self.downloads_dir(),
        };
        clear_media_dir(&dir)
    }

    /// Removes one chat's downloads and cached videos by
    /// stem user part, the same boundary rule the
    /// backend's chat sweep uses: `{user}-{message id}`
    /// with no further dash in the id segment, so a
    /// longer chat whose user part extends this one is
    /// never swept. Returns files removed.
    #[must_use]
    pub fn clear_chat_media(&self, user_part: &str) -> usize {
        clear_chat_in(&self.downloads_dir(), user_part)
            + clear_chat_in(&self.video_cache_dir(), user_part)
    }
}

/// The archive files inside the slot: the database and
/// the sidecars SQLite keeps beside it.
fn is_archive_file(name: &str) -> bool {
    matches!(name, "archive.db" | "archive.db-wal" | "archive.db-shm" | "archive.db-journal")
}

/// Removes the ended session's archive from its slot
/// before a relink respawn opens a fresh one: logging
/// out ends the link and the local archive with it, so
/// the next account never searches the unlinked
/// account's history, the egui teardown. Only this
/// slot's archive files go; the session store (the
/// backend's own sign-in data, already deleted by the
/// backend on logout) and the settings document stand.
/// Best effort: a file already gone is success. The
/// caller gates on a real session, the way egui does:
/// a fake session never owned an archive and must not
/// delete one.
pub fn remove_archive_files(slot_dir: &Path) {
    for name in ["archive.db", "archive.db-wal", "archive.db-shm", "archive.db-journal"] {
        let _ = std::fs::remove_file(slot_dir.join(name));
    }
}

/// Splits the slot directory into archive bytes and
/// everything else, walking subdirectories without
/// following symlinks.
fn measure_slot(slot_dir: &Path) -> (u64, u64) {
    fn walk(dir: &Path, top: bool, chats: &mut u64, other: &mut u64) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                walk(&entry.path(), false, chats, other);
            } else if kind.is_file() {
                let len = entry.metadata().map_or(0, |meta| meta.len());
                if top && is_archive_file(&entry.file_name().to_string_lossy()) {
                    *chats += len;
                } else {
                    *other += len;
                }
            }
        }
    }
    let (mut chats, mut other) = (0, 0);
    walk(slot_dir, true, &mut chats, &mut other);
    (chats, other)
}

/// The chat user part a media file name carries, under
/// the stem contract: `{user}-{message id}.{ext}` where
/// the id segment holds no dash, so the last dash of
/// the stem is the boundary. A name off the contract
/// (no dash, empty side) belongs to no chat row; it
/// still counts in its folder total.
fn stem_user_part(name: &str) -> Option<&str> {
    let stem = name.split('.').next().unwrap_or(name);
    let (user, id) = stem.rsplit_once('-')?;
    if user.is_empty() || id.is_empty() {
        return None;
    }
    Some(user)
}

/// Sums one media folder's regular files and folds each
/// into its chat row.
fn measure_media_dir(dir: &Path, per_chat: &mut BTreeMap<String, ChatMediaUsage>) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0;
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let len = entry.metadata().map_or(0, |meta| meta.len());
        total += len;
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(user) = stem_user_part(&name) {
            let row = per_chat.entry(user.to_owned()).or_insert_with(|| ChatMediaUsage {
                user_part: user.to_owned(),
                bytes: 0,
                files: 0,
            });
            row.bytes += len;
            row.files += 1;
        }
    }
    total
}

/// Removes every regular file directly inside `dir`.
fn clear_media_dir(dir: &Path) -> ClearOutcome {
    let mut outcome = ClearOutcome::default();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return outcome;
    };
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let len = entry.metadata().map_or(0, |meta| meta.len());
        if std::fs::remove_file(entry.path()).is_ok() {
            outcome.files += 1;
            outcome.bytes += len;
        } else {
            outcome.failed += 1;
        }
    }
    outcome
}

/// The chat-scoped sweep inside one media folder.
fn clear_chat_in(dir: &Path, user_part: &str) -> usize {
    let prefix = format!("{user_part}-");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(rest) = name.strip_prefix(&prefix) else {
            continue;
        };
        let id_segment = rest.split('.').next().unwrap_or(rest);
        if id_segment.is_empty() || id_segment.contains('-') {
            continue;
        }
        if entry.file_type().is_ok_and(|kind| kind.is_file())
            && std::fs::remove_file(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots(tag: &str) -> (PathBuf, StorageRoots) {
        let root = std::env::temp_dir()
            .join(format!("whatNext-gpui-storage-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let slot = root.join("accounts").join("gpui");
        std::fs::create_dir_all(&slot).unwrap();
        std::fs::create_dir_all(root.join("downloads")).unwrap();
        std::fs::create_dir_all(root.join("video-cache")).unwrap();
        let roots = StorageRoots { data_dir: root.clone(), slot_dir: slot };
        (root, roots)
    }

    #[test]
    fn removing_the_archive_takes_only_the_archive_files() {
        let (root, roots) = roots("relink");
        for name in ["archive.db", "archive.db-wal", "archive.db-shm", "archive.db-journal"] {
            std::fs::write(roots.slot_dir.join(name), b"x").unwrap();
        }
        std::fs::write(roots.slot_dir.join("session.db"), b"x").unwrap();
        std::fs::write(roots.slot_dir.join("settings.json"), b"x").unwrap();
        remove_archive_files(&roots.slot_dir);
        for name in ["archive.db", "archive.db-wal", "archive.db-shm", "archive.db-journal"] {
            assert!(!roots.slot_dir.join(name).exists(), "{name} removed");
        }
        assert!(roots.slot_dir.join("session.db").exists());
        assert!(roots.slot_dir.join("settings.json").exists());
        // Already gone is success, not an error path.
        remove_archive_files(&roots.slot_dir);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn measure_splits_archive_slot_and_media_folders() {
        let (root, roots) = roots("measure");
        std::fs::write(roots.slot_dir.join("archive.db"), vec![0u8; 100]).unwrap();
        std::fs::write(roots.slot_dir.join("archive.db-wal"), vec![0u8; 10]).unwrap();
        std::fs::write(roots.slot_dir.join("session.db"), vec![0u8; 40]).unwrap();
        std::fs::write(roots.slot_dir.join("settings.json"), vec![0u8; 5]).unwrap();
        std::fs::write(root.join("downloads/62812-AAA.jpg"), vec![0u8; 30]).unwrap();
        std::fs::write(root.join("downloads/62812-BBB.mp4"), vec![0u8; 20]).unwrap();
        std::fs::write(root.join("downloads/12025550123-998877-GRP1.jpg"), vec![0u8; 7]).unwrap();
        std::fs::write(root.join("video-cache/62812-CCC.mp4"), vec![0u8; 50]).unwrap();
        std::fs::write(root.join("video-cache/loose.bin"), vec![0u8; 3]).unwrap();
        let report = roots.measure();
        assert_eq!(report.chats_bytes, 110);
        assert_eq!(report.other_bytes, 45);
        assert_eq!(report.downloads_bytes, 57);
        assert_eq!(report.video_cache_bytes, 53);
        assert_eq!(report.total(), 265);
        assert_eq!(
            report.per_chat,
            vec![
                ChatMediaUsage { user_part: "62812".to_owned(), bytes: 100, files: 3 },
                ChatMediaUsage { user_part: "12025550123-998877".to_owned(), bytes: 7, files: 1 },
            ],
            "largest chat first, group user parts keep their dash"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_folders_measure_zero() {
        let root = std::env::temp_dir()
            .join(format!("whatNext-gpui-storage-test-empty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let roots = StorageRoots { data_dir: root.clone(), slot_dir: root.join("accounts/gpui") };
        assert_eq!(roots.measure(), StorageReport::default());
        assert_eq!(roots.clear(StorageClear::Downloads), ClearOutcome::default());
        assert_eq!(roots.clear_chat_media("62812"), 0);
    }

    #[test]
    fn clear_empties_only_its_folder_and_chat_sweep_keeps_boundary() {
        let (root, roots) = roots("clear");
        std::fs::write(root.join("downloads/62812-AAA.jpg"), vec![0u8; 30]).unwrap();
        std::fs::write(root.join("downloads/628123-BBB.jpg"), vec![0u8; 20]).unwrap();
        std::fs::write(root.join("downloads/62812-998877-GRP1.jpg"), vec![0u8; 7]).unwrap();
        std::fs::write(root.join("video-cache/62812-CCC.mp4"), vec![0u8; 50]).unwrap();
        std::fs::create_dir_all(root.join("video-cache/nested")).unwrap();
        std::fs::write(root.join("video-cache/nested/keep.bin"), vec![0u8; 9]).unwrap();

        assert_eq!(roots.clear_chat_media("62812"), 2, "download and cache file of the chat");
        assert!(!root.join("downloads/62812-AAA.jpg").exists());
        assert!(root.join("downloads/628123-BBB.jpg").exists(), "longer chat untouched");
        assert!(
            root.join("downloads/62812-998877-GRP1.jpg").exists(),
            "group files are not swept by the shorter user part"
        );

        let outcome = roots.clear(StorageClear::VideoCache);
        assert_eq!(outcome, ClearOutcome { files: 0, bytes: 0, failed: 0 });
        assert!(root.join("video-cache/nested/keep.bin").exists(), "subdirectories stay");

        let outcome = roots.clear(StorageClear::Downloads);
        assert_eq!(outcome, ClearOutcome { files: 2, bytes: 27, failed: 0 });
        assert_eq!(roots.measure().downloads_bytes, 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn stem_user_part_follows_the_boundary_rule() {
        assert_eq!(stem_user_part("62812-AAA.jpg"), Some("62812"));
        assert_eq!(stem_user_part("1202-998877-GRP1.jpg"), Some("1202-998877"));
        assert_eq!(stem_user_part("loose.bin"), None);
        assert_eq!(stem_user_part("-AAA.jpg"), None);
        assert_eq!(stem_user_part("62812-.jpg"), None);
    }
}

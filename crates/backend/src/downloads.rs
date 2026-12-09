//! Download cache maintenance: the on-disk names of downloaded
//! media and the eviction of the video cache. Split out of the
//! crate root so the contract modules stay type-only.

/// The file stem every download of a message's media is saved
/// under in the downloads folder: `<chat user part>-<message
/// id>`, with the id kept filename-safe. This is the one place
/// the naming rule lives: the download path in the WhatsApp
/// backend builds the saved file's name from it, and the
/// removal helpers below match files by it, so a rename here
/// renames both sides of the contract.
pub fn downloaded_media_stem(chat_jid: &str, message_id: &str) -> String {
    let user = safe_user_part(chat_jid);
    // The id segment never contains a dash: that is what
    // makes the chat sweep below exact. A dash anywhere
    // after the `{user}-` prefix can then only be part of a
    // longer chat's user part, never of this chat's message
    // id, so the two sides of the boundary stay separable
    // for every id the download path can produce.
    let safe: String = message_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    format!("{user}-{safe}")
}

/// The chat segment of a download stem: the JID's user part
/// kept filename-safe. Every download sink builds its target
/// as `dir.join("{stem}.{ext}")` with no further validation,
/// so the user part gets the same treatment the message id
/// always had: anything that is not an ASCII alphanumeric,
/// an underscore or a dash folds to an underscore. Path
/// separators and dots can therefore never reach the stem,
/// and a crafted JID cannot steer a download outside its
/// directory or collide through separator tricks. Dashes
/// stay: group user parts legitimately contain them, and
/// the id segment never does, so the chat/id boundary the
/// sweeps rely on is unchanged.
fn safe_user_part(chat_jid: &str) -> String {
    let user = chat_jid.split('@').next().unwrap_or(chat_jid);
    user.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect()
}

/// Removes the downloaded media file of one message, if the
/// user ever saved it.
///
/// A saved download is the decrypted media in plaintext, in a
/// file of its own: deleting, clearing or expiring the message
/// in the archive must take the file with it, or the deletion
/// is only cosmetic. The file is identified
/// by the naming rule in [`downloaded_media_stem`]; the
/// extension is whatever the media carried, so any file whose
/// name is the stem plus an extension goes. Best-effort:
/// returns whether a file was removed, never errors.
pub fn remove_download_for_message(
    data_dir: &std::path::Path,
    chat_jid: &str,
    message_id: &str,
) -> bool {
    // Files saved before the dash rule changed carry the
    // legacy stem (dashes in the id kept); both stems are
    // exact for this one message, so both are swept. The
    // downloads folder and the video cache share the stem
    // contract: a deleted message takes both its saved
    // download and its cached playback file. Both folders
    // are always swept: combining the sweeps with `||`
    // would skip the cache whenever a download existed.
    let mut removed = 0;
    for stem in
        [downloaded_media_stem(chat_jid, message_id), legacy_media_stem(chat_jid, message_id)]
    {
        let prefix = format!("{stem}.");
        removed += remove_downloads_matching(&data_dir.join("downloads"), &prefix, true)
            + remove_downloads_matching(&data_dir.join("video-cache"), &prefix, true);
    }
    removed > 0
}

/// The pre-upgrade file stem for a message's media: the
/// same rule as [`downloaded_media_stem`] before dashes in
/// the message id were folded to underscores. Kept only so
/// per-message removal can still find files saved under
/// the old rule; new downloads never use it.
fn legacy_media_stem(chat_jid: &str, message_id: &str) -> String {
    let user = safe_user_part(chat_jid);
    let safe: String = message_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    format!("{user}-{safe}")
}

/// Removes every downloaded media file belonging to a chat,
/// for when the whole chat is deleted. The
/// chat prefix is the JID's user part plus the separator dash,
/// so a different chat whose user part merely starts with the
/// same digits is not matched. The match also stops at the
/// full stem boundary: a file belongs to this chat only when
/// the part after the prefix, up to the extension dot, is one
/// message id with no further dash in it. A dash-containing
/// user part (an old-format group JID) belonging to a longer
/// chat name therefore cannot be swept by a shorter chat whose
/// user part is its prefix: that chat's files carry the rest
/// of its user part, dash included, after this chat's prefix.
/// Best-effort: returns how many files were removed.
pub fn remove_downloads_for_chat(data_dir: &std::path::Path, chat_jid: &str) -> usize {
    // Match by the same sanitized user part the download
    // naming rule writes: a JID whose user part carries
    // characters the stem folds to underscores would
    // otherwise never match its own files, and deleting the
    // chat would leave its downloaded media behind.
    let user = safe_user_part(chat_jid);
    remove_chat_downloads_in(&data_dir.join("downloads"), &user)
        + remove_chat_downloads_in(&data_dir.join("video-cache"), &user)
}

/// The chat-scoped sweep behind [`remove_downloads_for_chat`]:
/// files named `{user}-{message id}.{extension}` whose
/// message-id segment contains no dash.
fn remove_chat_downloads_in(dir: &std::path::Path, user: &str) -> usize {
    let prefix = format!("{user}-");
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
        if entry.file_type().is_ok_and(|t| t.is_file())
            && std::fs::remove_file(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

/// The video cache's total size cap: watched videos are
/// plaintext on disk, so the cache is a bounded working set,
/// not an archive. Oldest files (by modification time) are
/// evicted first; the file named `keep` (the one just landed)
/// is never evicted.
pub const VIDEO_CACHE_CAP_BYTES: u64 = 512 * 1024 * 1024;

/// Evicts the oldest files of the video cache directory
/// until its total size is at or under `cap_bytes`. Returns
/// how many files were removed. Best-effort: unreadable
/// entries are skipped, never an error.
pub fn evict_video_cache(dir: &std::path::Path, cap_bytes: u64, keep: &std::path::Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut files: Vec<(std::path::PathBuf, u64, std::time::SystemTime)> = Vec::new();
    let mut total: u64 = 0;
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let mtime = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        total += meta.len();
        files.push((entry.path(), meta.len(), mtime));
    }
    if total <= cap_bytes {
        return 0;
    }
    files.sort_by_key(|(_, _, mtime)| *mtime);
    let mut removed = 0;
    for (path, len, _) in files {
        if total <= cap_bytes {
            break;
        }
        if path == keep {
            continue;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= len;
            removed += 1;
        }
    }
    removed
}

/// Removes files in `dir` whose names start with `prefix`.
/// With `one`, stops after the first removal (a message has at
/// most one saved file; its extension is the only unknown).
fn remove_downloads_matching(dir: &std::path::Path, prefix: &str, one: bool) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(prefix)
            && entry.file_type().is_ok_and(|t| t.is_file())
            && std::fs::remove_file(entry.path()).is_ok()
        {
            removed += 1;
            if one {
                break;
            }
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("whatNext-downloads-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A dash-containing group user part that extends another
    /// chat's user part: deleting the shorter chat must not
    /// sweep the group's files, and deleting the group takes
    /// exactly its own.
    #[test]
    fn download_removal_for_a_chat_respects_dash_containing_user_parts() {
        let root = temp_root("dl-dash-group");
        let dir = root.join("downloads");
        std::fs::create_dir_all(&dir).unwrap();
        // Chat 12025550123's own file, and a group whose user
        // part is 12025550123-998877 with a file of its own.
        std::fs::write(dir.join("12025550123-OWN1.jpg"), b"media").unwrap();
        std::fs::write(dir.join("12025550123-998877-GRP1.jpg"), b"media").unwrap();
        let removed = remove_downloads_for_chat(&root, "12025550123@s.whatsapp.net");
        assert_eq!(removed, 1, "only the chat's own file goes");
        assert!(!dir.join("12025550123-OWN1.jpg").exists());
        assert!(
            dir.join("12025550123-998877-GRP1.jpg").exists(),
            "the dash-group's file survives the shorter chat's sweep"
        );
        let removed = remove_downloads_for_chat(&root, "12025550123-998877@g.us");
        assert_eq!(removed, 1, "the group's own sweep takes its file");
        assert!(!dir.join("12025550123-998877-GRP1.jpg").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A message id containing dashes still lands in its
    /// chat's sweep: the naming rule folds the id's dashes
    /// to underscores, so the file the download path writes
    /// for such an id carries no dash in its id segment and
    /// the sweep can tell it apart from a longer chat's
    /// files.
    #[test]
    fn download_removal_for_a_chat_takes_a_dash_containing_message_id() {
        let root = temp_root("dl-dash-id");
        let dir = root.join("downloads");
        std::fs::create_dir_all(&dir).unwrap();
        let stem = downloaded_media_stem("status@broadcast", "fake-status-mike-1");
        assert_eq!(stem, "status-fake_status_mike_1");
        std::fs::write(dir.join(format!("{stem}.jpg")), b"media").unwrap();
        std::fs::write(dir.join("status-fake-OTHER1.jpg"), b"media").unwrap();
        let removed = remove_downloads_for_chat(&root, "status@broadcast");
        assert_eq!(removed, 1, "the dash-id message's file goes");
        assert!(!dir.join(format!("{stem}.jpg")).exists());
        assert!(
            dir.join("status-fake-OTHER1.jpg").exists(),
            "a longer chat's file is not swept by the shorter prefix"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Audit B Minor 7: the stem is joined straight onto a
    /// directory at every download sink, so a chat JID whose
    /// user part carried path separators or parent references
    /// must not be able to put a separator into the stem: the
    /// joined path has to stay a single file directly inside
    /// the target directory.
    #[test]
    fn downloaded_media_stem_keeps_a_separator_bearing_jid_inside_the_dir() {
        for jid in
            ["../../tmp/x@s.whatsapp.net", "..\\..\\win@s.whatsapp.net", "/abs/path@s.whatsapp.net"]
        {
            let stem = downloaded_media_stem(jid, "m1");
            assert!(
                !stem.contains('/') && !stem.contains('\\'),
                "stem {stem:?} from {jid:?} carries a path separator"
            );
            let dir = std::path::Path::new("/data/downloads");
            let joined = dir.join(format!("{stem}.jpg"));
            assert_eq!(
                joined.parent(),
                Some(dir),
                "joined path {joined:?} escapes the downloads directory"
            );
            assert_eq!(joined.components().count(), 4, "joined path {joined:?} nests deeper");
        }
        // A bare parent reference as the whole user part folds
        // away too, and the stem never starts with a dot.
        let stem = downloaded_media_stem("..@s.whatsapp.net", "m1");
        assert!(!stem.starts_with('.'), "stem {stem:?} starts with a dot");
        // Ordinary JIDs keep their established stems: digits,
        // the broadcast name, and dash-containing group parts.
        assert_eq!(
            downloaded_media_stem("6281234567890@s.whatsapp.net", "ABC"),
            "6281234567890-ABC"
        );
        assert_eq!(downloaded_media_stem("status@broadcast", "M1"), "status-M1");
        assert_eq!(
            downloaded_media_stem("12025550123-998877@g.us", "GRP1"),
            "12025550123-998877-GRP1"
        );
    }

    /// Deleting a chat sweeps downloads saved under the
    /// sanitized stem even when the JID user part carries
    /// characters the stem folds away.
    #[test]
    fn download_removal_for_a_chat_matches_the_sanitized_stem() {
        let root = temp_root("dl-sanitized-sweep");
        let dir = root.join("downloads");
        std::fs::create_dir_all(&dir).unwrap();
        let stem = downloaded_media_stem("a.b/c@s.whatsapp.net", "M1");
        std::fs::write(dir.join(format!("{stem}.jpg")), b"media").unwrap();
        std::fs::write(dir.join("other-M2.jpg"), b"media").unwrap();
        assert_eq!(remove_downloads_for_chat(&root, "a.b/c@s.whatsapp.net"), 1);
        assert!(!dir.join(format!("{stem}.jpg")).exists(), "the chat download is swept");
        assert!(dir.join("other-M2.jpg").exists(), "other chats are untouched");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A file saved before the dash rule changed carries
    /// the legacy stem; deleting its message still removes
    /// it, because the per-message removal knows both stems
    /// exactly.
    #[test]
    fn download_removal_for_a_message_takes_its_legacy_named_file() {
        let root = temp_root("dl-legacy-stem");
        let dir = root.join("downloads");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("status-fake-status-mike-1.jpg"), b"media").unwrap();
        assert!(remove_download_for_message(&root, "status@broadcast", "fake-status-mike-1"));
        assert!(
            !dir.join("status-fake-status-mike-1.jpg").exists(),
            "the legacy-named file is gone"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

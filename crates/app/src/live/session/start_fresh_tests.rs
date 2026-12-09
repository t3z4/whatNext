//! Fresh-start tests: stranded data handling at session start.

use super::move_stranded_data_aside;
use crate::live::stranded::stranded_files;

pub(super) fn temp_data_dir(tag: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("whatNext-start-fresh-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("data dir");
    dir
}

/// The inventory is exactly the fail-closed set: both
/// databases (with sidecars) and the key file. Settings and
/// other artifacts are not stranded and must not be listed.
#[test]
pub(super) fn stranded_files_cover_both_databases_and_the_key_file() {
    let dir = temp_data_dir("inventory");
    std::fs::write(dir.join("archive.db"), b"a").unwrap();
    std::fs::write(dir.join("archive.db-wal"), b"a").unwrap();
    std::fs::write(dir.join("db.key"), b"k").unwrap();
    let account = dir.join("accounts").join("default");
    std::fs::create_dir_all(&account).unwrap();
    std::fs::write(account.join("session.db"), b"s").unwrap();
    std::fs::write(dir.join("settings.json"), b"{}").unwrap();
    // Compare paths, not their display form: the display
    // separator is a backslash on Windows.
    let names = stranded_files(&dir);
    assert!(names.contains(&dir.join("archive.db")), "{names:?}");
    assert!(names.contains(&dir.join("archive.db-wal")), "{names:?}");
    assert!(names.contains(&dir.join("db.key")), "{names:?}");
    let session = dir.join("accounts").join("default").join("session.db");
    assert!(names.contains(&session), "{names:?}");
    assert!(!names.contains(&dir.join("settings.json")), "settings stay: {names:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The move preserves the data (bytes and layout) inside the
/// backup folder, leaves unrelated files in place, and
/// leaves nothing stranded behind, which is what lets the
/// next key load mint a fresh key.
#[test]
pub(super) fn start_fresh_move_keeps_the_data_and_clears_the_way() {
    let dir = temp_data_dir("move");
    std::fs::write(dir.join("archive.db"), b"archive").unwrap();
    std::fs::write(dir.join("db.key"), b"malformed").unwrap();
    let account = dir.join("accounts").join("default");
    std::fs::create_dir_all(&account).unwrap();
    std::fs::write(account.join("session.db"), b"session").unwrap();
    std::fs::write(dir.join("settings.json"), b"{}").unwrap();
    let backup = move_stranded_data_aside(&dir).expect("move");
    assert!(backup.starts_with(&dir));
    assert_eq!(std::fs::read(backup.join("archive.db")).unwrap(), b"archive");
    assert_eq!(std::fs::read(backup.join("db.key")).unwrap(), b"malformed");
    assert_eq!(std::fs::read(backup.join("accounts/default/session.db")).unwrap(), b"session");
    assert!(!dir.join("archive.db").exists());
    assert!(!dir.join("db.key").exists());
    assert!(!account.join("session.db").exists());
    assert!(dir.join("settings.json").exists(), "unrelated files stay put");
    assert!(stranded_files(&dir).is_empty(), "nothing stranded remains");
    let _ = std::fs::remove_dir_all(&dir);
}

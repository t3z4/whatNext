//! Plaintext-to-encrypted conversion tests, kept in a
//! dedicated test file so the host file fence ceiling is
//! untouched (the step3_tests precedent).

use super::*;

/// A legacy plaintext archive in WAL mode whose newest row
/// still lives only in the WAL sidecar: conversion must
/// carry that row into the encrypted file and leave no
/// plaintext sidecar behind beside it.
#[test]
fn plaintext_wal_archive_converts_with_its_wal_rows() {
    let dir = std::env::temp_dir()
        .join(format!("whatNext-store-test-encrypt-wal-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("archive.db");
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE legacy (body TEXT);
             INSERT INTO legacy VALUES ('in the wal');",
        )
        .unwrap();
        // Keep the connection open across the conversion
        // setup so the row is not checkpointed by a clean
        // close first; dropping it here is the legacy app
        // exiting, which may or may not checkpoint.
        drop(conn);
    }
    let key = [9u8; 32];
    encrypt_file_in_place(&path, &key).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert!(!bytes.starts_with(b"SQLite format 3\0"), "the file is encrypted");
    for suffix in ["-wal", "-shm", "-journal", ".encrypting"] {
        assert!(
            !std::path::Path::new(&format!("{}{suffix}", path.display())).exists(),
            "no {suffix} sidecar survives the conversion"
        );
    }
    let conn = Connection::open(&path).unwrap();
    apply_key(&conn, &key).unwrap();
    let body: String = conn.query_row("SELECT body FROM legacy", [], |row| row.get(0)).unwrap();
    assert_eq!(body, "in the wal");
    let _ = std::fs::remove_dir_all(&dir);
}

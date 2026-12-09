//! Archive lock-contention tests: connections wait out a
//! held write lock for the bounded busy timeout the open
//! path sets, instead of failing at once.

use super::*;

fn temp_db_path(tag: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("whatNext-store-test-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("archive.db")
}

#[test]
fn busy_timeout_is_the_chosen_bound() {
    let path = temp_db_path("busy-bound");
    let _ = std::fs::remove_file(&path);
    let store = Store::open(&path, &[7u8; 32]).unwrap();
    let busy_timeout: i64 =
        store.conn.query_row("PRAGMA busy_timeout", [], |row| row.get(0)).unwrap();
    assert_eq!(busy_timeout, 5000, "the lock wait is the chosen five seconds");
    drop(store);
    let _ = std::fs::remove_file(&path);
}

/// A second connection to the same archive waits for the
/// first connection's write transaction to commit and then
/// writes, rather than failing with SQLITE_BUSY.
#[test]
fn a_second_connection_waits_out_a_held_write_lock() {
    let path = temp_db_path("busy-timeout");
    let _ = std::fs::remove_file(&path);
    let holder = Store::open(&path, &[7u8; 32]).unwrap();
    let writer = Store::open(&path, &[7u8; 32]).unwrap();
    holder.conn.execute_batch("BEGIN IMMEDIATE").unwrap();
    let write = std::thread::spawn(move || {
        writer.record_call(&backend::CallRecord {
            id: 0,
            call_id: "call-waited".to_owned(),
            chat_jid: "12025550111@s.whatsapp.net".to_owned(),
            video: false,
            outgoing: true,
            missed: false,
            duration_secs: 1,
            started_at: 1,
        })
    });
    std::thread::sleep(std::time::Duration::from_millis(300));
    holder.conn.execute_batch("COMMIT").unwrap();
    write.join().unwrap().expect("the waiting write lands after the lock clears");
    assert_eq!(holder.call_history().unwrap().len(), 1);
    drop(holder);
    let _ = std::fs::remove_file(&path);
}

//! Archive export tests, kept in a dedicated test file so
//! the host file fence ceiling is untouched (the
//! step3_tests precedent).

use super::*;

/// The export is the whole archive: a message whose chat
/// row is missing (history sync can land messages before
/// their chat row, and a chat delete can race a late
/// upsert) still exports, under its chat JID, instead of
/// silently vanishing from the one portable copy.
#[test]
fn export_includes_messages_without_a_chat_row() {
    let store = Store::open_in_memory().unwrap();
    let msg = LiveMessage::text("m1", "999@s.whatsapp.net", None, "orphaned body", 100, false);
    store.upsert_message(&msg, 0).unwrap();
    let json = store.export_json().unwrap();
    assert!(json.contains("orphaned body"), "the orphan message exports: {json}");
    assert!(json.contains("999@s.whatsapp.net"), "under its chat JID: {json}");
}

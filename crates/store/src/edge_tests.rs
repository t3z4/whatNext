//! Edge-case regression tests for the store, kept in a
//! dedicated file so the main test file stays under its
//! fence ceiling.

use super::{Store, FLAG_KEPT};
use backend::LiveMessage;

fn text(id: &str, chat: &str, body: &str, ts: i64) -> LiveMessage {
    LiveMessage::text(id, chat, Some("Ana".to_owned()), body, ts, false)
}

/// Search bounds: an empty or whitespace query and a zero
/// limit return nothing instead of matching the archive, and
/// short needles below the trigram threshold still match as
/// substrings.
#[test]
fn search_bounds_and_short_needles() {
    let store = Store::open_in_memory().unwrap();
    let chat = "111@s.whatsapp.net";
    store.upsert_message(&text("a1", chat, "ox cart", 100), 0).unwrap();
    store.upsert_message(&text("a2", chat, "boxwood", 200), 0).unwrap();
    assert!(store.search_messages("", 10).unwrap().is_empty());
    assert!(store.search_messages("   ", 10).unwrap().is_empty());
    assert!(store.search_messages("ox", 0).unwrap().is_empty());
    // Two characters: the substring scan path, newest first.
    let hits = store.search_messages("ox", 10).unwrap();
    let ids: Vec<&str> = hits.iter().map(|h| h.message_id.as_str()).collect();
    assert_eq!(ids, ["a2", "a1"]);
    // Surrounding whitespace in the query is not part of the
    // needle.
    assert_eq!(store.search_messages("  ox  ", 10).unwrap().len(), 2);
    // A needle longer than any body matches nothing.
    assert!(store.search_messages("ox cart and then some", 10).unwrap().is_empty());
}

/// The expiry boundary is inclusive: a row expiring exactly
/// at `now` is removed, one expiring a second later is not,
/// and a kept row survives both.
#[test]
fn expiry_boundary_is_inclusive() {
    let store = Store::open_in_memory().unwrap();
    let chat = "111@s.whatsapp.net";
    for (id, expires_at, flags) in
        [("at", 1_000, 0), ("after", 1_001, 0), ("kept", 999, FLAG_KEPT), ("never", 0, 0)]
    {
        let mut msg = text(id, chat, "timed", 100);
        msg.expires_at = expires_at;
        store.upsert_message(&msg, flags).unwrap();
    }
    let removed = store.delete_expired_messages(1_000).unwrap();
    assert_eq!(removed, [(chat.to_owned(), "at".to_owned())]);
    let ids: Vec<String> =
        store.messages(chat).unwrap().iter().map(|(m, _)| m.id.clone()).collect();
    assert_eq!(ids, ["after", "kept", "never"]);
}

/// Deleting the same key twice in one batch removes the row
/// once and reports one removal; keys for other chats do not
/// touch this chat's rows.
#[test]
fn delete_messages_counts_each_row_once() {
    let store = Store::open_in_memory().unwrap();
    let chat = "111@s.whatsapp.net";
    store.upsert_message(&text("a1", chat, "one", 100), 0).unwrap();
    store.upsert_message(&text("a2", chat, "two", 200), 0).unwrap();
    let keys = vec![
        (chat.to_owned(), "a1".to_owned()),
        (chat.to_owned(), "a1".to_owned()),
        ("222@s.whatsapp.net".to_owned(), "a2".to_owned()),
        (chat.to_owned(), "missing".to_owned()),
    ];
    assert_eq!(store.delete_messages(&keys).unwrap(), 1);
    assert!(!store.has_message(chat, "a1").unwrap());
    assert!(store.has_message(chat, "a2").unwrap(), "the other chat's key removed nothing");
    assert_eq!(store.delete_messages(&[]).unwrap(), 0, "an empty batch is a no-op");
}

/// Reads against a chat with no rows return empty results,
/// not errors, and a page limit larger than the chat returns
/// the whole chat.
#[test]
fn empty_chat_reads_are_empty_not_errors() {
    let store = Store::open_in_memory().unwrap();
    let chat = "111@s.whatsapp.net";
    assert!(store.messages(chat).unwrap().is_empty());
    assert!(store.newest_message(chat).unwrap().is_none());
    assert!(!store.has_message(chat, "a1").unwrap());
    assert!(store.messages_before(chat, i64::MAX, "", usize::MAX).unwrap().is_empty());
    store.upsert_message(&text("a1", chat, "one", 100), 0).unwrap();
    let page = store.messages_before(chat, i64::MAX, "", usize::MAX).unwrap();
    assert_eq!(page.len(), 1);
    assert_eq!(store.newest_message(chat).unwrap().unwrap().0.id, "a1");
}

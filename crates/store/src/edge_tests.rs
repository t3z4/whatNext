//! Edge-case regression tests for the store, kept in a
//! dedicated file so the main test file stays under its
//! fence ceiling.

use super::{Store, FLAG_DELETED, FLAG_KEPT};
use backend::fake::scripted_messages;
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

/// Jump to date: the day window is half-open, newest first,
/// deleted rows never stand, and a zero limit or an empty
/// window answers nothing instead of the whole archive.
#[test]
fn messages_between_reads_one_day_window() {
    let store = Store::open_in_memory().unwrap();
    let chat = "111@s.whatsapp.net";
    store.upsert_message(&text("before", chat, "before", 99), 0).unwrap();
    store.upsert_message(&text("first", chat, "first", 100), 0).unwrap();
    store.upsert_message(&text("gone", chat, "gone", 150), FLAG_DELETED).unwrap();
    store.upsert_message(&text("last", chat, "last", 199), 0).unwrap();
    store.upsert_message(&text("after", chat, "after", 200), 0).unwrap();
    let hits = store.messages_between(100, 200, 10).unwrap();
    let ids: Vec<&str> = hits.iter().map(|h| h.message_id.as_str()).collect();
    assert_eq!(ids, ["last", "first"]);
    assert_eq!(store.messages_between(100, 200, 1).unwrap().len(), 1);
    assert!(store.messages_between(100, 200, 0).unwrap().is_empty());
    assert!(store.messages_between(200, 200, 10).unwrap().is_empty());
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

/// A poll message as the backend delivers a creation: zero
/// counts, no ballots, and the creation secret plus creator
/// the translation layer extracted from the payload.
fn poll_creation(chat_jid: &str, id: &str) -> LiveMessage {
    let mut msg = LiveMessage::text(
        id,
        chat_jid,
        Some("Sarah Miller".to_owned()),
        "Lunch?",
        1_700_000_000,
        false,
    );
    msg.kind = backend::LiveMessageKind::Poll {
        question: "Lunch?".to_owned(),
        options: vec![("Deli".to_owned(), 0), ("Sushi".to_owned(), 0), ("Delivery".to_owned(), 0)],
        multiple: false,
        my_votes: Vec::new(),
        correct: None,
    };
    msg.poll_secret = Some(vec![7u8; 32]);
    msg.poll_creator = Some("10000000001@s.whatsapp.net".to_owned());
    msg
}

/// A tally re-delivered exactly as stored is a no-op: the
/// payload is not rewritten and no write commit is issued,
/// while a changed tally still lands.
#[test]
fn an_identical_poll_tally_is_not_rewritten() {
    let store = Store::open_in_memory().unwrap();
    let chat = "10000000001@s.whatsapp.net";
    store.upsert_message(&poll_creation(chat, "poll-1"), 0).unwrap();
    let ballots = [("10000000007@s.whatsapp.net".to_owned(), vec![0])];
    store.set_poll_tally(chat, "poll-1", &[1, 0, 0], &[0], &ballots).unwrap();
    let commits = store.write_commit_count();
    store.set_poll_tally(chat, "poll-1", &[1, 0, 0], &[0], &ballots).unwrap();
    assert_eq!(store.write_commit_count(), commits, "the identical tally issues no write commit");
    store.set_poll_tally(chat, "poll-1", &[2, 0, 0], &[0], &ballots).unwrap();
    assert_eq!(store.write_commit_count(), commits + 1, "a changed tally writes");
}

/// The payload writers tell a plain row (present, no payload
/// yet) from a missing one from the payload read itself: the
/// plain row gains a payload, the missing row stays absent.
#[test]
fn payload_writers_start_a_payload_for_a_plain_row_only() {
    let store = Store::open_in_memory().unwrap();
    let msg = scripted_messages()[0].clone();
    store.upsert_message(&msg, 0).unwrap();
    store.test_support_execute("UPDATE messages SET data = NULL").unwrap();
    assert!(
        store.set_message_delivery(&msg.chat_jid, &msg.id, backend::DeliveryState::Sent).unwrap(),
        "a plain row accepts a delivery payload"
    );
    assert!(
        !store.set_message_delivery(&msg.chat_jid, "nope", backend::DeliveryState::Sent).unwrap(),
        "a missing row reports false"
    );
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows[0].0.delivery, Some(backend::DeliveryState::Sent));
}

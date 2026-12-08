//! Channel view count archive tests, kept in a dedicated
//! test file so the host file fence ceiling is untouched
//! (the step3_tests precedent).

use super::{MessageData, Store};
use backend::fake::scripted_chats;
use backend::LiveMessage;

/// A channel post view count archives with the message,
/// so the admin eye counter survives a restart and
/// paging: a reported zero stays Some(0), an unreported
/// post stays None, a rewrite stating no count keeps the
/// archived one, and a rewrite stating one wins. Rows
/// written before the field existed read back as None.
#[test]
fn channel_views_count_round_trips() {
    let store = Store::open_in_memory().unwrap();
    let chat = &scripted_chats()[0];
    store.upsert_chat(chat).unwrap();
    let mut counted = LiveMessage::text("v1", chat.jid.clone(), None, "post", 100, false);
    counted.views_count = Some(1_240);
    store.upsert_message(&counted, 0).unwrap();
    let mut zero = LiveMessage::text("v2", chat.jid.clone(), None, "fresh post", 200, false);
    zero.views_count = Some(0);
    store.upsert_message(&zero, 0).unwrap();
    let plain = LiveMessage::text("v3", chat.jid.clone(), None, "unreported", 300, false);
    store.upsert_message(&plain, 0).unwrap();
    // A rewrite that states no count (a live update or a
    // receipt-driven re-upsert) must not erase the
    // archived counter.
    let rewrite = LiveMessage::text("v1", chat.jid.clone(), None, "post", 100, false);
    store.upsert_message(&rewrite, 0).unwrap();
    let msgs: Vec<LiveMessage> =
        store.messages(&chat.jid).unwrap().into_iter().map(|(m, _)| m).collect();
    let by_id = |id: &str| msgs.iter().find(|m| m.id == id).expect("message stored");
    assert_eq!(by_id("v1").views_count, Some(1_240));
    assert_eq!(by_id("v2").views_count, Some(0));
    assert_eq!(by_id("v3").views_count, None);
    // Paging reads through the same row decoder, so the
    // counter survives scrolling past the retained window.
    let page = store.messages_before(&chat.jid, 300, "v3", 10).unwrap();
    let paged: Vec<LiveMessage> = page.into_iter().map(|(m, _)| m).collect();
    assert_eq!(paged.iter().find(|m| m.id == "v1").unwrap().views_count, Some(1_240));
    assert_eq!(paged.iter().find(|m| m.id == "v2").unwrap().views_count, Some(0));
    // A rewrite that states a count wins over the archive.
    counted.views_count = Some(2_000);
    store.upsert_message(&counted, 0).unwrap();
    let msgs: Vec<LiveMessage> =
        store.messages(&chat.jid).unwrap().into_iter().map(|(m, _)| m).collect();
    assert_eq!(msgs.iter().find(|m| m.id == "v1").unwrap().views_count, Some(2_000));
    // A payload written before the field existed has no
    // views_count key and reads back as None.
    let old: MessageData = serde_json::from_str("{}").unwrap();
    assert_eq!(old.views_count, None);
}

//! Regression tests for the contact identity fix in the
//! chat store, kept in a dedicated test file so the host
//! file's fence ceiling is untouched (see
//! scripts/module-fences.conf).

use super::Store;
use backend::LiveChat;

fn titled_chat(jid: &str, title: &str) -> LiveChat {
    LiveChat {
        jid: jid.to_owned(),
        title: title.to_owned(),
        kind: backend::LiveChatKind::Group,
        preview: String::new(),
        preview_sender: None,
        timestamp: 1_700_000_000,
        unread: 0,
        unread_reported: false,
        archived: false,
        locked: false,
        pinned: false,
        ephemeral_secs: 0,
        muted: false,
        mute_until: 0,
        parent_jid: None,
        is_parent: false,
        from_history: false,
    }
}

/// The bogus formatted label (`+0`, minted by formatting a
/// system address as a phone number) is the same unresolved
/// placeholder as the raw and masked forms: a chat stuck
/// with it heals to its real name, the bogus form is refused
/// as a rename input, a bogus upsert never stamps over a
/// resolved name, and a resolved name always lands over
/// the bogus form.
#[test]
fn renames_heal_bogus_phone_labels_too() {
    let store = Store::open_in_memory().unwrap();
    let sys = "0@s.whatsapp.net";
    store.upsert_chat(&titled_chat(sys, "+0")).unwrap();
    assert!(store.rename_chat(sys, "WhatsApp").unwrap(), "a bogus title heals");
    assert!(!store.rename_chat(sys, "+0").unwrap(), "a bogus label is refused as a rename input");
    store.upsert_chat(&titled_chat(sys, "+0")).unwrap();
    let chats = store.chats().unwrap();
    let row = chats.iter().find(|c| c.jid == sys).unwrap();
    assert_eq!(row.title, "WhatsApp", "a bogus upsert never stamps over a name");

    let fresh = Store::open_in_memory().unwrap();
    fresh.upsert_chat(&titled_chat(sys, "+0")).unwrap();
    fresh.upsert_chat(&titled_chat(sys, "WhatsApp")).unwrap();
    let chats = fresh.chats().unwrap();
    let row = chats.iter().find(|c| c.jid == sys).unwrap();
    assert_eq!(row.title, "WhatsApp", "a name always lands over a bogus label");
}

fn labeled_store() -> (Store, String) {
    let store = Store::open_in_memory().unwrap();
    let jid = "123@s.whatsapp.net".to_owned();
    store.upsert_chat(&titled_chat(&jid, "Ada")).unwrap();
    for id in ["m1", "m2"] {
        let msg = backend::LiveMessage::text(id, jid.clone(), None, "hello", 100, false);
        store.upsert_message(&msg, 0).unwrap();
        store.set_message_label("7", &jid, id, true).unwrap();
    }
    store.set_chat_label("7", &jid, true).unwrap();
    (store, jid)
}

/// Label associations name a chat and a message; when the
/// named row is deleted the association must go with it in
/// the same step, or the archive keeps pointing at rows it
/// no longer holds (and a later row reusing the id would
/// inherit a label nobody gave it).
#[test]
fn label_associations_follow_message_and_chat_deletion() {
    let (store, jid) = labeled_store();
    assert!(store.delete_message(&jid, "m1").unwrap());
    assert_eq!(
        store.message_labels().unwrap(),
        vec![("7".to_owned(), jid.clone(), "m2".to_owned())],
        "deleting one message prunes only its association"
    );
    assert!(store.delete_chat(&jid).unwrap());
    assert!(store.chat_labels().unwrap().is_empty(), "chat association goes with the chat");
    assert!(store.message_labels().unwrap().is_empty(), "message associations go with the chat");
}

#[test]
fn label_associations_follow_bulk_and_expiry_deletion() {
    let (store, jid) = labeled_store();
    let mut timed = backend::LiveMessage::text("m3", jid.clone(), None, "timed", 100, false);
    timed.expires_at = 50;
    store.upsert_message(&timed, 0).unwrap();
    store.set_message_label("7", &jid, "m3", true).unwrap();
    let removed = store.delete_expired_messages(100).unwrap();
    assert_eq!(removed, vec![(jid.clone(), "m3".to_owned())]);
    assert!(
        store.message_labels().unwrap().iter().all(|(_, _, id)| id != "m3"),
        "expiry prunes the expired row's association"
    );
    assert_eq!(store.delete_messages(&[(jid.clone(), "m1".to_owned())]).unwrap(), 1);
    assert_eq!(
        store.message_labels().unwrap(),
        vec![("7".to_owned(), jid.clone(), "m2".to_owned())],
        "bulk deletion prunes each removed row's association"
    );
    let cleared = store.delete_chat_messages(&jid, false, None).unwrap();
    assert_eq!(cleared, vec!["m2".to_owned()]);
    assert!(store.message_labels().unwrap().is_empty(), "clearing prunes associations");
    assert_eq!(store.chat_labels().unwrap().len(), 1, "the chat row itself survives a clear");
}

/// A rekeyed message keeps its label under the assigned id,
/// in both shapes: the pending row renamed, and the pending
/// row dropped because the confirmed row already landed.
#[test]
fn label_associations_follow_message_rekey() {
    let (store, jid) = labeled_store();
    assert!(store.rekey_message(&jid, "m1", "assigned-1").unwrap());
    assert!(
        store.message_labels().unwrap().contains(&(
            "7".to_owned(),
            jid.clone(),
            "assigned-1".to_owned()
        )),
        "the association moves to the assigned id"
    );
    let confirmed =
        backend::LiveMessage::text("assigned-2", jid.clone(), None, "hello", 100, false);
    store.upsert_message(&confirmed, 0).unwrap();
    assert!(store.rekey_message(&jid, "m2", "assigned-2").unwrap());
    let labels = store.message_labels().unwrap();
    assert!(labels.contains(&("7".to_owned(), jid.clone(), "assigned-2".to_owned())));
    assert!(labels.iter().all(|(_, _, id)| id != "m2"), "no association keeps the minted id");
}

/// An association may already name the assigned id before
/// the confirmed message row lands (associations do not
/// require a message row). Rekeying the pending row into
/// that id merges the associations instead of violating
/// their primary key and failing the rename.
#[test]
fn rekey_merges_an_association_already_on_the_assigned_id() {
    let (store, jid) = labeled_store();
    store.set_message_label("7", &jid, "assigned-1", true).unwrap();
    assert!(store.rekey_message(&jid, "m1", "assigned-1").unwrap());
    let labels = store.message_labels().unwrap();
    assert_eq!(
        labels.iter().filter(|(_, _, id)| id == "assigned-1").count(),
        1,
        "the duplicate association merges into one"
    );
    assert!(labels.iter().all(|(_, _, id)| id != "m1"));
}

/// Chats sharing a timestamp (every chat that has not
/// exchanged a message yet sits at zero) read back in a
/// stable order: the timestamp alone leaves ties to the
/// query plan, so the chat list could reshuffle between
/// launches with no data change.
#[test]
fn chats_with_equal_timestamps_read_in_jid_order() {
    let store = Store::open_in_memory().unwrap();
    for jid in ["333@s.whatsapp.net", "111@s.whatsapp.net", "222@s.whatsapp.net"] {
        let mut chat = titled_chat(jid, "Same");
        chat.timestamp = 0;
        store.upsert_chat(&chat).unwrap();
    }
    let mut newer = titled_chat("000@s.whatsapp.net", "Newer");
    newer.timestamp = 10;
    store.upsert_chat(&newer).unwrap();
    let order: Vec<String> = store.chats().unwrap().into_iter().map(|c| c.jid).collect();
    assert_eq!(
        order,
        vec![
            "000@s.whatsapp.net".to_owned(),
            "111@s.whatsapp.net".to_owned(),
            "222@s.whatsapp.net".to_owned(),
            "333@s.whatsapp.net".to_owned(),
        ]
    );
}

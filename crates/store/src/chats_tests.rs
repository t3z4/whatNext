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
    assert!(
        !store.rename_chat(sys, "+0").unwrap(),
        "a bogus label is refused as a rename input"
    );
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

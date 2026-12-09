//! Whole-archive integration tests through the public store
//! API: every surface the archive owns, written together,
//! read back after a reopen, and removed together when a
//! chat is deleted.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use backend::{CallRecord, LiveChat, LiveChatKind, LiveLabel, LiveMessage, LiveQuickReply};
use store::{Store, FLAG_STARRED};

static COUNTER: AtomicU32 = AtomicU32::new(0);
const KEY: [u8; 32] = [7u8; 32];
const ANA: &str = "111@s.whatsapp.net";
const GROUP: &str = "222@g.us";

fn temp_db(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir()
        .join(format!("whatNext-archive-integration-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("archive.db")
}

fn chat(jid: &str, title: &str, kind: LiveChatKind, timestamp: i64) -> LiveChat {
    LiveChat {
        jid: jid.to_owned(),
        title: title.to_owned(),
        kind,
        preview: String::new(),
        preview_sender: None,
        timestamp,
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

fn seed(store: &Store) {
    store
        .upsert_chats(&[
            chat(ANA, "Ana", LiveChatKind::Dm, 300),
            chat(GROUP, "Weekend Plans", LiveChatKind::Group, 200),
        ])
        .unwrap();
    store
        .upsert_messages(&[
            (
                LiveMessage::text(
                    "A1",
                    ANA,
                    Some("Ana".to_owned()),
                    "the ferry leaves at dawn",
                    100,
                    false,
                ),
                FLAG_STARRED,
            ),
            (LiveMessage::text("A2", ANA, None, "tickets are booked", 300, true), 0),
            (
                LiveMessage::text(
                    "G1",
                    GROUP,
                    Some("Bima".to_owned()),
                    "ferry or train, vote now",
                    200,
                    false,
                ),
                0,
            ),
        ])
        .unwrap();
    store.set_chat_favorite(ANA, true).unwrap();
    store
        .set_label(&LiveLabel {
            id: "7".to_owned(),
            name: "Travel".to_owned(),
            color: 3,
            predefined_id: None,
            list_type: Some(5),
        })
        .unwrap();
    store.set_chat_label("7", ANA, true).unwrap();
    store.set_message_label("7", ANA, "A1", true).unwrap();
    store
        .set_quick_reply(&LiveQuickReply {
            id: "q1".to_owned(),
            shortcut: "ferry".to_owned(),
            message: "The ferry leaves at dawn.".to_owned(),
            keywords: vec!["boat".to_owned()],
            count: 1,
        })
        .unwrap();
    store.set_blocked_chats(&[42]).unwrap();
    store.set_sticker_favorites(&["hash-one".to_owned(), "hash-two".to_owned()]).unwrap();
    store
        .record_call(&CallRecord {
            id: 0,
            call_id: "CALL1".to_owned(),
            chat_jid: ANA.to_owned(),
            video: false,
            outgoing: true,
            missed: false,
            duration_secs: 65,
            started_at: 250,
        })
        .unwrap();
}

#[test]
fn the_whole_archive_survives_a_reopen() {
    let path = temp_db("reopen");
    {
        let store = Store::open(&path, &KEY).unwrap();
        seed(&store);
    }
    let store = Store::open(&path, &KEY).unwrap();

    let chats = store.chats().unwrap();
    assert_eq!(chats.len(), 2);
    assert_eq!(chats[0].jid, ANA, "most recent chat first");
    assert_eq!(store.messages(ANA).unwrap().len(), 2);
    assert_eq!(store.chat_favorites().unwrap(), [ANA.to_owned()]);
    assert_eq!(store.labels().unwrap()[0].name, "Travel");
    assert_eq!(store.chat_labels().unwrap(), [("7".to_owned(), ANA.to_owned())]);
    assert_eq!(
        store.message_labels().unwrap(),
        [("7".to_owned(), ANA.to_owned(), "A1".to_owned())]
    );
    assert_eq!(store.quick_replies().unwrap()[0].shortcut, "ferry");
    assert_eq!(store.blocked_chats().unwrap(), Some(vec![42]));
    assert_eq!(store.sticker_favorites().unwrap(), ["hash-one".to_owned(), "hash-two".to_owned()]);
    let calls = store.call_history().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].duration_secs, 65);

    // Search spans chats, newest first, and honors its limit.
    let hits = store.search_messages("FERRY", 10).unwrap();
    let hit_ids: Vec<&str> = hits.iter().map(|h| h.message_id.as_str()).collect();
    assert_eq!(hit_ids, ["G1", "A1"]);
    assert_eq!(store.search_messages("ferry", 1).unwrap().len(), 1);
    assert!(store.search_messages("ferry", 0).unwrap().is_empty());
    assert!(store.search_messages("   ", 10).unwrap().is_empty());

    let starred = store.starred_messages().unwrap();
    assert_eq!(starred.len(), 1);
    assert_eq!(starred[0].0.id, "A1");
    assert_eq!(starred[0].1, FLAG_STARRED);
}

#[test]
fn deleting_a_chat_removes_it_from_every_surface() {
    let path = temp_db("delete");
    let store = Store::open(&path, &KEY).unwrap();
    seed(&store);

    assert!(store.delete_chat(ANA).unwrap());
    assert!(!store.delete_chat(ANA).unwrap(), "second delete is a no-op");

    let chats = store.chats().unwrap();
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].jid, GROUP, "the other chat is untouched");
    assert!(store.messages(ANA).unwrap().is_empty());
    assert!(store.chat_favorites().unwrap().is_empty());
    assert!(store.chat_labels().unwrap().is_empty());
    assert!(store.message_labels().unwrap().is_empty());
    assert!(store.starred_messages().unwrap().is_empty());
    // The label definition and the group message survive;
    // only the deleted chat's associations are gone.
    assert_eq!(store.labels().unwrap().len(), 1);
    let hits = store.search_messages("ferry", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].chat_jid, GROUP);

    // The deletion is durable, not an in-memory view.
    drop(store);
    let store = Store::open(&path, &KEY).unwrap();
    assert_eq!(store.chats().unwrap().len(), 1);
    assert!(store.search_messages("dawn", 10).unwrap().is_empty());
}

#[test]
fn the_json_export_carries_chats_messages_and_flags() {
    let path = temp_db("export");
    let store = Store::open(&path, &KEY).unwrap();

    let empty: serde_json::Value = serde_json::from_str(&store.export_json().unwrap()).unwrap();
    assert_eq!(empty["chats"], serde_json::json!([]));

    seed(&store);
    let export: serde_json::Value = serde_json::from_str(&store.export_json().unwrap()).unwrap();
    let chats = export["chats"].as_array().unwrap();
    assert_eq!(chats.len(), 2);
    let ana = chats.iter().find(|c| c["jid"] == ANA).unwrap();
    assert_eq!(ana["title"], "Ana");
    let messages = ana["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 2);
    let starred = messages.iter().find(|m| m["id"] == "A1").unwrap();
    assert_eq!(starred["body"], "the ferry leaves at dawn");
    assert_eq!(starred["flags"], FLAG_STARRED);
    assert_eq!(starred["from_me"], false);
    let mine = messages.iter().find(|m| m["id"] == "A2").unwrap();
    assert_eq!(mine["from_me"], true);
}

#[test]
fn a_wrong_key_cannot_open_the_archive_and_the_right_one_still_can() {
    let path = temp_db("key");
    {
        let store = Store::open(&path, &KEY).unwrap();
        seed(&store);
    }
    assert!(Store::open(&path, &[9u8; 32]).is_err());
    let store = Store::open(&path, &KEY).unwrap();
    assert_eq!(store.chats().unwrap().len(), 2, "a failed open harms nothing");
}

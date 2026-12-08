//! Archive store tests, second half, split out of `lib.rs`.

use super::*;
use backend::fake::{scripted_chats, scripted_messages};
use super::tests::{call_record, temp_db_path};

/// A rewrite over a row whose stored payload no longer
/// decodes is refused, whatever kind the rewrite carries:
/// the row is not replayed as plain text, not overwritten,
/// The view-once caption scrub skips a row it cannot read
/// instead of aborting: one corrupt payload must not block
/// the archive open that runs the scrub, and the bulk read
/// already skips such a row, so nothing readable can leak
/// from it. The readable view-once rows around it are still
fn poster_reference() -> backend::PosterRef {
    backend::PosterRef {
        direct_path: "/v/t62.7118-24/poster.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![11u8; 32],
        file_enc_sha256: vec![12u8; 32],
    }
}

/// Clearing a photo reference (the view-once spend) removes
/// exactly the reference: the row, its body and its kind all
/// survive, and clearing a row that has none (or does not
/// exist) is a quiet no-op.
#[test]
fn clear_photo_ref_drops_only_the_reference() {
    let store = Store::open_in_memory().unwrap();
    let mut msg = scripted_messages()[0].clone();
    msg.photo_ref = Some(photo_reference());
    store.upsert_message(&msg, 0).unwrap();
    store.clear_photo_ref(&msg.chat_jid, &msg.id).unwrap();
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.photo_ref, None);
    assert_eq!(rows[0].0.body, msg.body);
    assert_eq!(rows[0].0.kind, msg.kind);
    store.clear_photo_ref(&msg.chat_jid, &msg.id).unwrap();
    store.clear_photo_ref(&msg.chat_jid, "no-such-id").unwrap();
}

/// The view-once opened state persists with the message's
/// flags: set through the same targeted
/// flags update the app uses, it comes back on reload, so a
/// restart never presents an opened view-once message as
/// unopened again. The bit is independent of the others.
#[test]
fn view_once_opened_flag_survives_a_round_trip() {
    let store = Store::open_in_memory().unwrap();
    let msg = scripted_messages()[0].clone();
    store.upsert_message(&msg, 0).unwrap();
    assert!(store
        .set_message_flags(&msg.chat_jid, &msg.id, FLAG_STARRED | FLAG_VIEW_ONCE_OPENED)
        .unwrap());
    let rows = store.messages(&msg.chat_jid).unwrap();
    let flags = rows[0].1;
    assert_ne!(flags & FLAG_VIEW_ONCE_OPENED, 0, "the opened bit is stored");
    assert_ne!(flags & FLAG_STARRED, 0, "the other bits are untouched");
    // Clearing just the opened bit leaves the rest alone.
    assert!(store.set_message_flags(&msg.chat_jid, &msg.id, FLAG_STARRED).unwrap());
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows[0].1 & FLAG_VIEW_ONCE_OPENED, 0);
    assert_eq!(rows[0].1, FLAG_STARRED);
}

/// The played state of a voice note persists with the
/// message's flags, the same round trip as the view-once
/// opened bit: it comes back on reload, so a restart never
/// presents a played note as unplayed again.
#[test]
fn played_flag_survives_a_round_trip() {
    let store = Store::open_in_memory().unwrap();
    let msg = scripted_messages()[0].clone();
    store.upsert_message(&msg, 0).unwrap();
    assert!(store
        .set_message_flags(&msg.chat_jid, &msg.id, FLAG_STARRED | FLAG_PLAYED)
        .unwrap());
    let rows = store.messages(&msg.chat_jid).unwrap();
    let flags = rows[0].1;
    assert_ne!(flags & FLAG_PLAYED, 0, "the played bit is stored");
    assert_ne!(flags & FLAG_STARRED, 0, "the other bits are untouched");
    assert!(store.set_message_flags(&msg.chat_jid, &msg.id, FLAG_STARRED).unwrap());
    let rows = store.messages(&msg.chat_jid).unwrap();
    assert_eq!(rows[0].1 & FLAG_PLAYED, 0);
    assert_eq!(rows[0].1, FLAG_STARRED);
}

#[test]
fn delete_chat_removes_the_chat_and_its_messages_only() {
    let store = Store::open_in_memory().unwrap();
    for chat in scripted_chats() {
        store.upsert_chat(&chat).unwrap();
    }
    for msg in scripted_messages() {
        store.upsert_message(&msg, 0).unwrap();
    }
    // A message in a second chat, to prove the deletion is
    // scoped to the one chat (the scripted messages all live
    // in the DM chat).
    let gone = scripted_chats()
        .iter()
        .find(|c| c.jid == scripted_messages()[0].chat_jid)
        .expect("the scripted DM chat exists")
        .clone();
    let kept =
        scripted_chats().iter().find(|c| c.jid != gone.jid).expect("a second chat").clone();
    let mut kept_msg = scripted_messages()[0].clone();
    kept_msg.chat_jid = kept.jid.clone();
    store.upsert_message(&kept_msg, 0).unwrap();
    assert!(store.delete_chat(&gone.jid).unwrap(), "an existing chat reports true");
    assert!(store.chats().unwrap().iter().all(|c| c.jid != gone.jid), "the chat row is gone");
    assert!(store.messages(&gone.jid).unwrap().is_empty(), "its messages go with it");
    // The other chats and their messages are untouched
    // (eight scripted chats since the two friend-DM
    // profiles joined the roster, minus the deleted one).
    assert_eq!(store.chats().unwrap().len(), 7);
    assert_eq!(store.messages(&kept.jid).unwrap().len(), 1);
    // Deleting a chat that is not there reports false.
    assert!(!store.delete_chat(&gone.jid).unwrap());
    assert!(!store.delete_chat("nobody@s.whatsapp.net").unwrap());
}

#[test]
fn delete_chat_messages_keeps_the_chat_starred_and_newer_rows() {
    let store = Store::open_in_memory().unwrap();
    let chat = scripted_chats()[0].clone();
    store.upsert_chat(&chat).unwrap();
    // Three rows: an old plain one, an old starred one, and
    // one newer than the clear bound. Flags ride the upsert.
    let msg = |id: &str, ts: i64| {
        LiveMessage::text(id, &chat.jid, Some("Sender".to_owned()), id, ts, false)
    };
    store.upsert_message(&msg("old-plain", 100), 0).unwrap();
    store.upsert_message(&msg("old-starred", 200), FLAG_STARRED).unwrap();
    store.upsert_message(&msg("new-plain", 300), 0).unwrap();

    // Keep-starred clear bounded at 250: only the old plain
    // row is the clear's to remove, and the clear names it,
    // so the caller can remove its files.
    let deleted = store.delete_chat_messages(&chat.jid, true, Some(250)).unwrap();
    assert_eq!(deleted, ["old-plain"]);
    let remaining: Vec<String> =
        store.messages(&chat.jid).unwrap().into_iter().map(|(m, _)| m.id).collect();
    assert_eq!(remaining, ["old-starred", "new-plain"]);
    assert_eq!(store.chats().unwrap().len(), 1, "the chat row itself stays");

    // The same clear without the keep-starred choice takes
    // the starred row too; the newer row is still out of
    // the bound's reach.
    let deleted = store.delete_chat_messages(&chat.jid, false, Some(250)).unwrap();
    assert_eq!(deleted, ["old-starred"]);
    let remaining: Vec<String> =
        store.messages(&chat.jid).unwrap().into_iter().map(|(m, _)| m.id).collect();
    assert_eq!(remaining, ["new-plain"]);

    // Unbounded, the rest goes; a repeat clear is a no-op.
    assert_eq!(store.delete_chat_messages(&chat.jid, false, None).unwrap(), ["new-plain"]);
    assert!(store.messages(&chat.jid).unwrap().is_empty());
    assert!(store.delete_chat_messages(&chat.jid, false, None).unwrap().is_empty());
    assert_eq!(store.chats().unwrap().len(), 1, "the chat row still stays");
}

/// Whether `needle` appears in the bytes of the database
/// file at `path` or of its WAL sidecar. Used on plaintext
/// test databases, where a surviving body is directly
/// visible in the file.
fn db_files_contain(path: &Path, needle: &str) -> bool {
    let needle = needle.as_bytes();
    let hit = |p: &Path| {
        std::fs::read(p).unwrap_or_default().windows(needle.len()).any(|w| w == needle)
    };
    hit(path) || hit(Path::new(&format!("{}-wal", path.display())))
}

#[test]
fn secure_delete_is_enabled_on_store_connections() {
    // The pragma is per-connection; init must switch it on
    // for the store's one connection, or every delete below
    // silently degrades to logical-only.
    let store = Store::open_in_memory().unwrap();
    let on: i64 = store.conn.query_row("PRAGMA secure_delete", [], |row| row.get(0)).unwrap();
    assert_eq!(on, 1, "store connections must run with secure_delete on");
}

#[test]
fn deleted_message_bodies_do_not_survive_in_the_file() {
    // A plaintext file database (opened through the real
    // init path, just without a key) so a surviving body
    // would be directly visible in the raw bytes: this
    // proves the physical-deletion property, not merely
    // that a pragma was issued.
    let path = temp_db_path("physical-delete");
    let marker = "DELETION-MARKER-body-6f1a9c4e-never-meant-to-survive";
    let marker2 = "DELETION-MARKER-chat-8b2d05f1-never-meant-to-survive";
    let control = "CONTROL-body-41c77d2e-meant-to-survive";
    let chat_a = scripted_chats()[0].clone();
    let chat_b = scripted_chats()[1].clone();
    let store = Store::init(Connection::open(&path).unwrap()).unwrap();
    store.upsert_chat(&chat_a).unwrap();
    store.upsert_chat(&chat_b).unwrap();
    store
        .upsert_message(&LiveMessage::text("m-del", &chat_a.jid, None, marker, 100, false), 0)
        .unwrap();
    store
        .upsert_message(
            &LiveMessage::text("m-del-chat", &chat_b.jid, None, marker2, 100, false),
            0,
        )
        .unwrap();
    store
        .upsert_message(&LiveMessage::text("m-keep", &chat_a.jid, None, control, 101, false), 0)
        .unwrap();
    // Sanity: the scan can see the bodies while they live.
    assert!(db_files_contain(&path, marker), "setup: marker body must be in the file");
    assert!(db_files_contain(&path, control), "setup: control body must be in the file");

    // Single delete (the delete-for-me path): secure_delete
    // zeroes the page and the WAL truncation drops the
    // pre-delete frames, so the body is gone from the raw
    // bytes without any VACUUM.
    assert!(store.delete_message(&chat_a.jid, "m-del").unwrap());
    assert!(!db_files_contain(&path, marker), "deleted body must not survive in the file");
    assert!(db_files_contain(&path, control), "the kept message's body must still be there");

    // Whole-chat delete: the reclaim's VACUUM drops the
    // freed pages entirely.
    assert!(store.delete_chat(&chat_b.jid).unwrap());
    assert!(!db_files_contain(&path, marker2), "deleted chat's body must not survive");
    assert!(db_files_contain(&path, control), "the other chat must be untouched");
    drop(store);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn one_time_purge_clears_prefixed_remnants_and_runs_once() {
    let path = temp_db_path("purge-once");
    let old_marker = "OLD-REMNANT-body-02fe91aa-from-before-the-fix";
    let new_marker = "NEW-REMNANT-body-7d04b3c9-after-the-fix";
    let chat = scripted_chats()[0].clone();
    // Build a pre-fix archive: schema migrated, but the
    // connection deletes the way old builds did (default
    // secure_delete off, no reclaim, no purge flag).
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA secure_delete = OFF;").unwrap();
        let store = Store {
            conn,
            write_commits: std::sync::atomic::AtomicU64::new(0),
            revision: std::sync::atomic::AtomicU64::new(0),
        };
        store.migrate().unwrap();
        store.upsert_chat(&chat).unwrap();
        store
            .upsert_message(
                &LiveMessage::text("old-1", &chat.jid, None, old_marker, 100, false),
                0,
            )
            .unwrap();
        drop(store);
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA secure_delete = OFF;").unwrap();
        conn.execute("DELETE FROM messages WHERE id = 'old-1'", []).unwrap();
        drop(conn);
    }
    assert!(
        db_files_contain(&path, old_marker),
        "setup: the logically deleted body must linger in free pages"
    );

    // First open under the fixed build: the purge runs and
    // the remnant is physically gone.
    {
        let store = Store::init(Connection::open(&path).unwrap()).unwrap();
        assert!(store.messages(&chat.jid).unwrap().is_empty());
    }
    assert!(!db_files_contain(&path, old_marker), "the purge must clear pre-fix remnants");
    let conn = Connection::open(&path).unwrap();
    let flag: Option<String> = conn
        .query_row(
            "SELECT value FROM store_meta WHERE key = ?1",
            params![FREELIST_PURGED_KEY],
            |row| row.get(0),
        )
        .ok();
    assert_eq!(flag.as_deref(), Some("1"), "the purge records itself in store_meta");
    // Leave a fresh remnant the pre-fix way.
    conn.execute_batch("PRAGMA secure_delete = OFF;").unwrap();
    conn.execute(
        "INSERT INTO messages (chat_jid, id, sender, body, timestamp, from_me)
         VALUES (?1, 'new-1', NULL, ?2, 200, 0)",
        params![chat.jid, new_marker],
    )
    .unwrap();
    conn.execute("DELETE FROM messages WHERE id = 'new-1'", []).unwrap();
    drop(conn);
    assert!(db_files_contain(&path, new_marker), "setup: the new remnant must linger");

    // Second open: the purge must NOT run again (it is a
    // one-time migration, not a per-startup VACUUM), so the
    // remnant left behind above survives this open.
    {
        let _store = Store::init(Connection::open(&path).unwrap()).unwrap();
    }
    assert!(
        db_files_contain(&path, new_marker),
        "the one-time purge must not repeat on the second open"
    );
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn view_once_captions_are_not_archived() {
    // A view-once message's caption is
    // part of its sealed payload. The archive keeps the row
    // (kind + view-once flag, so the placeholder renders
    // after a restart) but never the caption, in neither the
    // body column nor the kind payload.
    let store = Store::open_in_memory().unwrap();
    let chat = scripted_chats()[0].clone();
    store.upsert_chat(&chat).unwrap();
    let mut vo = LiveMessage::text("vo-1", &chat.jid, None, "secret caption", 100, false);
    vo.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Photo,
        caption: "secret caption".to_owned(),
        seconds: 0,
        size_bytes: 10,
    };
    vo.view_once = true;
    store.upsert_message(&vo, 0).unwrap();
    let mut photo = LiveMessage::text("ph-1", &chat.jid, None, "kept caption", 101, false);
    photo.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Photo,
        caption: "kept caption".to_owned(),
        seconds: 0,
        size_bytes: 10,
    };
    store.upsert_message(&photo, 0).unwrap();

    let msgs = store.messages(&chat.jid).unwrap();
    let vo_back = &msgs.iter().find(|(m, _)| m.id == "vo-1").unwrap().0;
    assert_eq!(vo_back.body, "", "the archived body must not be the caption");
    assert!(vo_back.view_once, "the view-once flag survives the round trip");
    match &vo_back.kind {
        backend::LiveMessageKind::Media { caption, .. } => {
            assert_eq!(caption, "", "the archived kind must not carry the caption");
        }
        other => panic!("expected the media kind to survive, got {other:?}"),
    }
    let photo_back = &msgs.iter().find(|(m, _)| m.id == "ph-1").unwrap().0;
    assert_eq!(photo_back.body, "kept caption", "a normal photo's caption round-trips");
    match &photo_back.kind {
        backend::LiveMessageKind::Media { caption, .. } => {
            assert_eq!(caption, "kept caption");
        }
        other => panic!("expected the media kind to survive, got {other:?}"),
    }
}

#[test]
fn one_time_scrub_removes_archived_view_once_captions() {
    // Archives written before this rule hold view-once
    // captions in the body column, the kind payload, and
    // the chat preview. The rows are identifiable (the
    // view-once flag is in the stored data), so the first
    // open under the fixed build scrubs exactly those rows
    // and recomputes the affected previews, exactly once.
    let path = temp_db_path("vo-scrub");
    let chat = scripted_chats()[0].clone();
    let caption = "VO-LEGACY-caption-9f31c";
    let late_caption = "VO-LATE-caption-51b8e";
    let media_data = |caption: &str, view_once: bool| {
        serde_json::to_string(&MessageData {
            kind: Some(backend::LiveMessageKind::Media {
                media: backend::MediaKind::Photo,
                caption: caption.to_owned(),
                seconds: 0,
                size_bytes: 10,
            }),
            view_once,
            ..Default::default()
        })
        .unwrap()
    };
    let insert_legacy = |conn: &Connection, id: &str, body: &str, data: &str, ts: i64| {
        conn.execute(
            "INSERT INTO messages (chat_jid, id, sender, body, timestamp, from_me, data, flags, expires_at)
             VALUES (?1, ?2, NULL, ?3, ?4, 0, ?5, 0, 0)",
            params![chat.jid, id, body, ts, data],
        )
        .unwrap();
    };
    // Build the pre-fix archive by hand: schema migrated,
    // rows written the way the old builds wrote them.
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA journal_mode = WAL;").unwrap();
        let store = Store {
            conn,
            write_commits: std::sync::atomic::AtomicU64::new(0),
            revision: std::sync::atomic::AtomicU64::new(0),
        };
        store.migrate().unwrap();
        let mut legacy_chat = chat.clone();
        legacy_chat.preview = caption.to_owned();
        store.upsert_chat(&legacy_chat).unwrap();
        insert_legacy(
            &store.conn,
            "photo-old",
            "a normal caption",
            &media_data("a normal caption", false),
            200,
        );
        insert_legacy(&store.conn, "vo-old", caption, &media_data(caption, true), 300);
        drop(store);
    }

    // First open under the fixed build: the scrub runs.
    {
        let store = Store::init(Connection::open(&path).unwrap()).unwrap();
        let msgs = store.messages(&chat.jid).unwrap();
        let vo_back = &msgs.iter().find(|(m, _)| m.id == "vo-old").unwrap().0;
        assert_eq!(vo_back.body, "", "the legacy caption leaves the body column");
        assert!(vo_back.view_once);
        match &vo_back.kind {
            backend::LiveMessageKind::Media { caption: stored, .. } => {
                assert_eq!(stored, "", "the legacy caption leaves the kind payload");
            }
            other => panic!("expected the media kind to survive, got {other:?}"),
        }
        let photo_back = &msgs.iter().find(|(m, _)| m.id == "photo-old").unwrap().0;
        assert_eq!(photo_back.body, "a normal caption", "normal rows are untouched");
        let chats = store.chats().unwrap();
        let row = chats.iter().find(|c| c.jid == chat.jid).unwrap();
        assert_eq!(
            row.preview,
            core::model::VIEW_ONCE_PREVIEW,
            "the preview that was the caption becomes the placeholder"
        );
    }
    let conn = Connection::open(&path).unwrap();
    let flag: Option<String> = conn
        .query_row(
            "SELECT value FROM store_meta WHERE key = ?1",
            params![VIEW_ONCE_CAPTIONS_SCRUBBED_KEY],
            |row| row.get(0),
        )
        .ok();
    assert_eq!(flag.as_deref(), Some("1"), "the scrub records itself in store_meta");
    // A legacy-style row written after the scrub (by hand,
    // standing in for any later writer) must survive the
    // next open: the scrub is one-time, not per-startup.
    insert_legacy(&conn, "vo-late", late_caption, &media_data(late_caption, true), 400);
    drop(conn);
    {
        let store = Store::init(Connection::open(&path).unwrap()).unwrap();
        let msgs = store.messages(&chat.jid).unwrap();
        let late = &msgs.iter().find(|(m, _)| m.id == "vo-late").unwrap().0;
        assert_eq!(late.body, late_caption, "the one-time scrub must not repeat");
    }
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn delete_messages_removes_the_batch_and_reports_the_count() {
    let store = Store::open_in_memory().unwrap();
    let chat_a = scripted_chats()[0].clone();
    let chat_b = scripted_chats()[1].clone();
    for (chat, id) in [(&chat_a, "a1"), (&chat_a, "a2"), (&chat_b, "b1")] {
        store
            .upsert_message(&LiveMessage::text(id, &chat.jid, None, id, 100, false), 0)
            .unwrap();
    }
    // The expiry pass's shape: one batch spanning chats,
    // including a key that does not exist.
    let deleted = store
        .delete_messages(&[
            (chat_a.jid.clone(), "a1".to_owned()),
            (chat_b.jid.clone(), "b1".to_owned()),
            (chat_a.jid.clone(), "missing".to_owned()),
        ])
        .unwrap();
    assert_eq!(deleted, 2);
    let remaining: Vec<String> =
        store.messages(&chat_a.jid).unwrap().into_iter().map(|(m, _)| m.id).collect();
    assert_eq!(remaining, ["a2"]);
    assert!(store.messages(&chat_b.jid).unwrap().is_empty());
    // An empty batch is a no-op, not an error.
    assert_eq!(store.delete_messages(&[]).unwrap(), 0);
}

#[test]
fn file_backed_store_survives_reopen() {
    let dir =
        std::env::temp_dir().join(format!("whatNext-store-test-{}", std::process::id()));
    let path = dir.join("archive.db");
    {
        let store = Store::open(&path, &[1u8; 32]).unwrap();
        store.upsert_chat(&scripted_chats()[0]).unwrap();
    }
    let store = Store::open(&path, &[1u8; 32]).unwrap();
    assert_eq!(store.chats().unwrap().len(), 1);
    std::fs::remove_dir_all(&dir).ok();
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
        options: vec![
            ("Deli".to_owned(), 0),
            ("Sushi".to_owned(), 0),
            ("Delivery".to_owned(), 0),
        ],
        multiple: false,
        my_votes: Vec::new(),
        correct: None,
    };
    msg.poll_secret = Some(vec![7u8; 32]);
    msg.poll_creator = Some("10000000001@s.whatsapp.net".to_owned());
    msg
}

/// The creation secret, the creator and the ballots
/// ride with the archived poll, so a later session can vote on
/// it and tally its votes.
#[test]
fn poll_secret_creator_and_ballots_round_trip() {
    let store = Store::open_in_memory().unwrap();
    let chat = "10000000001@s.whatsapp.net";
    store.upsert_message(&poll_creation(chat, "poll-1"), 0).unwrap();
    store
        .set_poll_tally(
            chat,
            "poll-1",
            &[1, 0, 0],
            &[],
            &[("10000000007@s.whatsapp.net".to_owned(), vec![0])],
        )
        .unwrap();
    let rows = store.messages(chat).unwrap();
    assert_eq!(rows.len(), 1);
    let (msg, _) = &rows[0];
    assert_eq!(msg.poll_secret.as_deref(), Some([7u8; 32].as_slice()));
    assert_eq!(msg.poll_creator.as_deref(), Some("10000000001@s.whatsapp.net"));
    assert_eq!(msg.poll_ballots, vec![("10000000007@s.whatsapp.net".to_owned(), vec![0])]);
    let backend::LiveMessageKind::Poll { options, .. } = &msg.kind else {
        panic!("the row reads back as a poll");
    };
    assert_eq!(
        options.iter().map(|(_, v)| *v).collect::<Vec<_>>(),
        vec![1, 0, 0],
        "the tally write lands on the counts"
    );
}

fn event_creation(chat_jid: &str, id: &str) -> LiveMessage {
    let mut msg = LiveMessage::text(
        id,
        chat_jid,
        Some("Sarah Miller".to_owned()),
        "Rooftop dinner",
        1_700_000_000,
        false,
    );
    msg.kind = backend::LiveMessageKind::Event {
        name: "Rooftop dinner".to_owned(),
        description: String::new(),
        start_time: 1_700_086_400,
        end_time: 1_700_097_200,
        location: "Skyline Rooftop".to_owned(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: true,
        canceled: false,
        my_rsvp: None,
        going: 0,
        maybe: 0,
        not_going: 0,
    };
    msg.event_secret = Some(vec![9u8; 32]);
    msg.event_creator = Some("10000000001@s.whatsapp.net".to_owned());
    msg
}

/// The creation secret, the creator and the ballots
/// ride with the archived event, so a later session can
/// answer it and tally its responses; field edits and
/// cancellations land without touching the tallies.
#[test]
fn event_secret_creator_ballots_and_fields_round_trip() {
    let store = Store::open_in_memory().unwrap();
    let chat = "10000000001@s.whatsapp.net";
    store.upsert_message(&event_creation(chat, "event-1"), 0).unwrap();
    store
        .set_event_tally(
            chat,
            "event-1",
            2,
            1,
            0,
            Some(backend::EventRsvp::Going),
            &[
                ("10000000001@s.whatsapp.net".to_owned(), backend::EventRsvp::Going),
                ("10000000007@s.whatsapp.net".to_owned(), backend::EventRsvp::Maybe),
            ],
        )
        .unwrap();
    store
        .set_event_fields(
            chat,
            "event-1",
            "Rooftop dinner (moved)",
            "Bring a jacket",
            1_700_100_000,
            0,
            "Harbor Terrace",
            "",
            false,
            true,
            true,
            "Event canceled",
        )
        .unwrap();
    let rows = store.messages(chat).unwrap();
    assert_eq!(rows.len(), 1);
    let (msg, _) = &rows[0];
    assert_eq!(msg.event_secret.as_deref(), Some([9u8; 32].as_slice()));
    assert_eq!(msg.event_creator.as_deref(), Some("10000000001@s.whatsapp.net"));
    assert_eq!(msg.event_ballots.len(), 2);
    let backend::LiveMessageKind::Event {
        name,
        start_time,
        location,
        canceled,
        my_rsvp,
        going,
        maybe,
        ..
    } = &msg.kind
    else {
        panic!("the row reads back as an event");
    };
    assert_eq!(name, "Rooftop dinner (moved)");
    assert_eq!(*start_time, 1_700_100_000);
    assert_eq!(location, "Harbor Terrace");
    assert!(canceled, "the cancellation lands");
    assert_eq!(*my_rsvp, Some(backend::EventRsvp::Going), "edits keep my answer");
    assert_eq!((*going, *maybe), (2, 1), "edits keep the tallies");
}

/// Tallies written by vote aggregation are durable
/// across a restart (a file-backed reopen), together with the
/// secret that makes the poll votable in the new session.
#[test]
fn poll_tally_survives_a_reopen() {
    let path = temp_db_path("polls");
    let _ = std::fs::remove_file(&path);
    let key = [3u8; 32];
    let chat = "10000000001@s.whatsapp.net";
    {
        let store = Store::open(&path, &key).unwrap();
        store.upsert_message(&poll_creation(chat, "poll-1"), 0).unwrap();
        store
            .set_poll_tally(
                chat,
                "poll-1",
                &[2, 1, 0],
                &[1],
                &[
                    ("10000000007@s.whatsapp.net".to_owned(), vec![0]),
                    ("10000000008@s.whatsapp.net".to_owned(), vec![0]),
                ],
            )
            .unwrap();
    }
    let store = Store::open(&path, &key).unwrap();
    let rows = store.messages(chat).unwrap();
    let (msg, _) = &rows[0];
    let backend::LiveMessageKind::Poll { options, my_votes, .. } = &msg.kind else {
        panic!("the row reads back as a poll");
    };
    assert_eq!(options.iter().map(|(_, v)| *v).collect::<Vec<_>>(), vec![2, 1, 0]);
    assert_eq!(my_votes, &vec![1]);
    assert_eq!(msg.poll_ballots.len(), 2);
    assert_eq!(msg.poll_secret.as_deref(), Some([7u8; 32].as_slice()));
    let _ = std::fs::remove_file(&path);
}

/// A creation re-delivered after votes were tallied
/// (history sync, a receipt-driven re-upsert) carries zero
/// counts and no ballots; the write merge must keep the
/// tallied state instead of resetting the poll.
#[test]
fn poll_creation_reupsert_keeps_the_tallied_state() {
    let store = Store::open_in_memory().unwrap();
    let chat = "10000000001@s.whatsapp.net";
    store.upsert_message(&poll_creation(chat, "poll-1"), 0).unwrap();
    store
        .set_poll_tally(
            chat,
            "poll-1",
            &[1, 0, 0],
            &[0],
            &[("10000000007@s.whatsapp.net".to_owned(), vec![0])],
        )
        .unwrap();
    // The same creation again, exactly as re-delivered.
    store.upsert_message(&poll_creation(chat, "poll-1"), 0).unwrap();
    let rows = store.messages(chat).unwrap();
    let (msg, _) = &rows[0];
    let backend::LiveMessageKind::Poll { options, my_votes, .. } = &msg.kind else {
        panic!("the row reads back as a poll");
    };
    assert_eq!(
        options.iter().map(|(_, v)| *v).collect::<Vec<_>>(),
        vec![1, 0, 0],
        "the re-delivered creation does not reset the counts"
    );
    assert_eq!(my_votes, &vec![0], "nor my votes");
    assert_eq!(msg.poll_ballots.len(), 1, "nor the ballots");
    assert_eq!(msg.poll_secret.as_deref(), Some([7u8; 32].as_slice()));
}

/// A tally write for a missing or non-poll row is a quiet
/// no-op, and a count list that does not match the poll's
/// options is refused rather than half-applied.
#[test]
fn set_poll_tally_ignores_missing_rows_and_bad_shapes() {
    let store = Store::open_in_memory().unwrap();
    let chat = "10000000001@s.whatsapp.net";
    store.set_poll_tally(chat, "missing", &[1], &[], &[]).unwrap();
    let text = LiveMessage::text("t-1", chat, None, "hello", 1_700_000_000, false);
    store.upsert_message(&text, 0).unwrap();
    store.set_poll_tally(chat, "t-1", &[1], &[], &[]).unwrap();
    store.upsert_message(&poll_creation(chat, "poll-1"), 0).unwrap();
    store.set_poll_tally(chat, "poll-1", &[1, 2], &[], &[]).unwrap();
    let rows = store.messages(chat).unwrap();
    let (msg, _) = rows.iter().find(|(m, _)| m.id == "poll-1").unwrap();
    let backend::LiveMessageKind::Poll { options, .. } = &msg.kind else {
        panic!("the row reads back as a poll");
    };
    assert!(options.iter().all(|(_, v)| *v == 0), "a mismatched count list changes nothing");
}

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

/// Identity monotonicity at the archive layer: a raw
/// identifier title may never overwrite a resolved name, a
/// resolved name always overwrites a raw identifier, and the
/// same rule holds for stored message sender labels.
#[test]
fn raw_identifiers_never_overwrite_resolved_names() {
    let store = Store::open_in_memory().unwrap();
    let group = "120363430176830545@g.us";
    store.upsert_chat(&titled_chat(group, "Weekend Hikers")).unwrap();
    store.upsert_chat(&titled_chat(group, "120363430176830545")).unwrap();
    let chats = store.chats().unwrap();
    assert_eq!(
        chats[0].title, "Weekend Hikers",
        "a live raw title cannot downgrade the subject"
    );

    let dm = "128815045062660@lid";
    store.upsert_chat(&titled_chat(dm, "128815045062660")).unwrap();
    store.upsert_chat(&titled_chat(dm, "Bima Prasetyo")).unwrap();
    let chats = store.chats().unwrap();
    let dm_row = chats.iter().find(|c| c.jid == dm).unwrap();
    assert_eq!(dm_row.title, "Bima Prasetyo", "a resolved name replaces the raw title");

    let mut msg = LiveMessage::text(
        "m1",
        group,
        Some("Bima Prasetyo".to_owned()),
        "halo",
        1_700_000_100,
        false,
    );
    msg.sender_jid = Some("57243458396358@lid".to_owned());
    store.upsert_message(&msg, 0).unwrap();
    let mut raw = msg.clone();
    raw.sender = Some("57243458396358".to_owned());
    store.upsert_message(&raw, 0).unwrap();
    let rows = store.messages(group).unwrap();
    assert_eq!(
        rows[0].0.sender.as_deref(),
        Some("Bima Prasetyo"),
        "a raw sender label cannot downgrade a resolved one"
    );
}

/// The rename paths heal exactly the raw rows: chat titles,
/// message sender labels (matched through the archived sender
/// JID), and previews, while resolved values and raw rename
/// inputs are refused.
#[test]
fn renames_heal_only_raw_labels() {
    let store = Store::open_in_memory().unwrap();
    let group = "120363430176830545@g.us";
    store.upsert_chat(&titled_chat(group, "120363430176830545")).unwrap();
    assert!(store.rename_chat(group, "Weekend Hikers").unwrap());
    assert!(!store.rename_chat(group, "Other Name").unwrap(), "a resolved title is final");
    assert!(
        !store.rename_chat(group, "120363430176830545").unwrap(),
        "a raw rename is refused"
    );

    // A chat healed to its formatted phone number is not
    // resolved yet: the contact's name still upgrades it
    // through the heal path.
    let dm = "6281234567890@s.whatsapp.net";
    store.upsert_chat(&titled_chat(dm, "+6281234567890")).unwrap();
    assert!(store.rename_chat(dm, "Saved Sarah").unwrap());
    // An authoritative rename replaces even a resolved
    // title (a contact renamed on the phone, a group subject
    // change); empty and raw inputs stay refused.
    assert!(store.rename_chat_authoritative(dm, "Sarah Wijaya").unwrap());
    assert!(!store.rename_chat_authoritative(dm, "").unwrap());
    assert!(!store.rename_chat_authoritative(dm, "6281234567890").unwrap());
    let chats = store.chats().unwrap();
    let dm_row = chats.iter().find(|c| c.jid == dm).unwrap();
    assert_eq!(dm_row.title, "Sarah Wijaya");

    let mut msg = LiveMessage::text(
        "m1",
        group,
        Some("57243458396358".to_owned()),
        "halo",
        1_700_000_100,
        false,
    );
    msg.sender_jid = Some("57243458396358@lid".to_owned());
    store.upsert_message(&msg, 0).unwrap();
    let mut named = msg.clone();
    named.id = "m2".to_owned();
    named.sender = Some("99999999999999".to_owned());
    named.sender_jid = Some("99999999999999@lid".to_owned());
    store.upsert_message(&named, 0).unwrap();

    let changed = store.rename_sender("57243458396358@lid", "Bima Prasetyo").unwrap();
    assert_eq!(changed, 1);
    let rows = store.messages(group).unwrap();
    let healed = rows.iter().find(|(m, _)| m.id == "m1").unwrap();
    assert_eq!(healed.0.sender.as_deref(), Some("Bima Prasetyo"));
    let other = rows.iter().find(|(m, _)| m.id != "m1").unwrap();
    assert_eq!(
        other.0.sender.as_deref(),
        Some("99999999999999"),
        "another sender's raw label is untouched by this rename"
    );
    assert_eq!(store.rename_sender("57243458396358@lid", "57243458396358").unwrap(), 0);
}

/// The masked identifier form is the same unresolved
/// placeholder as the raw form: a chat titled with
/// a mask heals to a name, a mask is refused as a rename
/// input, a masked upsert never stamps over a resolved name
/// (and a name always lands over a mask), and stored sender
/// labels and previews in masked form rewrite on a naming.
#[test]
fn renames_heal_masked_labels_too() {
    let store = Store::open_in_memory().unwrap();
    let dm = "6281234567890@s.whatsapp.net";
    store.upsert_chat(&titled_chat(dm, "+628 ••• 7890")).unwrap();
    assert!(store.rename_chat(dm, "Saved Sarah").unwrap(), "a masked title heals");
    assert!(
        !store.rename_chat(dm, "+628 ••• 7890").unwrap(),
        "a mask is refused as a rename input"
    );

    let lid_dm = "123456789012345@lid";
    store.upsert_chat(&titled_chat(lid_dm, "Saved Sarah")).unwrap();
    store.upsert_chat(&titled_chat(lid_dm, "123 ••• 2345")).unwrap();
    let chats = store.chats().unwrap();
    let row = chats.iter().find(|c| c.jid == lid_dm).unwrap();
    assert_eq!(row.title, "Saved Sarah", "a masked upsert never stamps over a name");
    let other = "987654321098765@lid";
    store.upsert_chat(&titled_chat(other, "987 ••• 8765")).unwrap();
    store.upsert_chat(&titled_chat(other, "Real Name")).unwrap();
    let chats = store.chats().unwrap();
    let row = chats.iter().find(|c| c.jid == other).unwrap();
    assert_eq!(row.title, "Real Name", "a name always lands over a mask");

    let group = "120363430176830545@g.us";
    let mut msg = LiveMessage::text(
        "m1",
        group,
        Some("572 ••• 6358".to_owned()),
        "halo",
        1_700_000_100,
        false,
    );
    msg.sender_jid = Some("57243458396358@lid".to_owned());
    store.upsert_message(&msg, 0).unwrap();
    let changed = store.rename_sender("57243458396358@lid", "Bima Prasetyo").unwrap();
    assert_eq!(changed, 1, "a masked sender label rewrites like a raw one");
    let rows = store.messages(group).unwrap();
    assert_eq!(rows[0].0.sender.as_deref(), Some("Bima Prasetyo"));
}

/// The server-masked phone form (country code and last two
/// digits visible, every middle digit one mask glyph) is
/// the same unresolved placeholder as the local mask: a
/// chat titled with it heals to a name, it is refused as a
/// rename input, a server-masked upsert never stamps over
/// a resolved name, and a stored sender label in that form
/// rewrites on a naming.
#[test]
fn renames_heal_server_masked_labels_too() {
    let store = Store::open_in_memory().unwrap();
    let dm = "6281234567849@s.whatsapp.net";
    let server_masked =
        "+62\u{2219}\u{2219}\u{2219}\u{2219}\u{2219}\u{2219}\u{2219}\u{2219}\u{2219}49";
    store.upsert_chat(&titled_chat(dm, server_masked)).unwrap();
    assert!(store.rename_chat(dm, "Maulana").unwrap(), "a server-masked title heals");
    assert!(
        !store.rename_chat(dm, server_masked).unwrap(),
        "a server mask is refused as a rename input"
    );
    store.upsert_chat(&titled_chat(dm, server_masked)).unwrap();
    let chats = store.chats().unwrap();
    let row = chats.iter().find(|c| c.jid == dm).unwrap();
    assert_eq!(row.title, "Maulana", "a server-masked upsert never stamps over a name");

    let group = "120363430176830546@g.us";
    let mut msg = LiveMessage::text(
        "m1",
        group,
        Some(server_masked.to_owned()),
        "halo",
        1_700_000_100,
        false,
    );
    msg.sender_jid = Some(dm.to_owned());
    store.upsert_message(&msg, 0).unwrap();
    // A label already healed to the formatted number (the
    // mapping-learned broadcast writes exactly that) is the
    // same placeholder one step further along: a real name
    // must still replace it.
    let mut msg2 = LiveMessage::text(
        "m2",
        group,
        Some("+6281234567849".to_owned()),
        "halo lagi",
        1_700_000_200,
        false,
    );
    msg2.sender_jid = Some(dm.to_owned());
    store.upsert_message(&msg2, 0).unwrap();
    let changed = store.rename_sender(dm, "Maulana").unwrap();
    assert_eq!(changed, 2, "masked and formatted sender labels both rewrite");
    let rows = store.messages(group).unwrap();
    assert!(
        rows.iter().all(|(m, _)| m.sender.as_deref() == Some("Maulana")),
        "every label for the sender healed: {rows:?}"
    );
}

/// The rename fixture, built identically for the batch and
/// sequential runs: two raw-labelled rows for the target
/// sender (one per chat), one already-resolved row for the
/// same sender, one raw row for another sender, and a chat
/// preview labelled with the target's raw user part.
fn rename_fixture() -> Store {
    let store = Store::open_in_memory().unwrap();
    let group = "120363430176830545@g.us";
    let other_group = "120363000000000001@g.us";
    let mut chat = titled_chat(group, "Weekend Hikers");
    chat.preview_sender = Some("57243458396358".to_owned());
    store.upsert_chat(&chat).unwrap();
    store.upsert_chat(&titled_chat(other_group, "Night Owls")).unwrap();
    let send = |store: &Store, id: &str, chat_jid: &str, sender: &str, sender_jid: &str| {
        let mut msg = LiveMessage::text(
            id,
            chat_jid,
            Some(sender.to_owned()),
            "halo",
            1_700_000_100,
            false,
        );
        msg.sender_jid = Some(sender_jid.to_owned());
        store.upsert_message(&msg, 0).unwrap();
    };
    send(&store, "m1", group, "57243458396358", "57243458396358@lid");
    send(&store, "m2", other_group, "57243458396358", "57243458396358@lid");
    send(&store, "m3", group, "Already Resolved", "57243458396358@lid");
    send(&store, "m4", group, "99999999999999", "99999999999999@lid");
    store
}

/// Every (chat, message, sender label) triple in the
/// fixture's chats, in a stable order, for cross-store
/// comparison.
fn fixture_labels(store: &Store) -> Vec<(String, String, Option<String>)> {
    let mut labels = Vec::new();
    for chat in ["120363430176830545@g.us", "120363000000000001@g.us"] {
        for (msg, _) in store.messages(chat).unwrap() {
            labels.push((msg.chat_jid.clone(), msg.id.clone(), msg.sender.clone()));
        }
    }
    labels.sort();
    labels
}

/// A rename heals only the target sender's raw rows, across
/// all chats: the same sender's resolved rows and every
/// other sender's rows are untouched.
#[test]
fn rename_sender_touches_only_the_target_senders_rows() {
    let store = rename_fixture();
    let changed = store.rename_sender("57243458396358@lid", "Bima Prasetyo").unwrap();
    assert_eq!(changed, 2, "one raw row per chat heals");
    let labels = fixture_labels(&store);
    let label = |id: &str| labels.iter().find(|(_, m, _)| m == id).unwrap().2.as_deref();
    assert_eq!(label("m1"), Some("Bima Prasetyo"));
    assert_eq!(label("m2"), Some("Bima Prasetyo"));
    assert_eq!(label("m3"), Some("Already Resolved"), "a resolved label is never overwritten");
    assert_eq!(label("m4"), Some("99999999999999"), "another sender's row is untouched");
    let chats = store.chats().unwrap();
    let group = chats.iter().find(|c| c.jid == "120363430176830545@g.us").unwrap();
    assert_eq!(group.preview_sender.as_deref(), Some("Bima Prasetyo"));
}

/// Two people whose numbers share one masked form: a
/// rename for one of them must not rewrite the other's
/// chat preview just because the preview text matches.
/// The batch rename lands exactly what the same renames
/// applied one by one land, refused pairs included, and
/// reports the same total.
#[test]
fn batch_rename_equals_sequential_single_renames() {
    let renames: Vec<(String, String)> = vec![
        ("57243458396358@lid".to_owned(), "Bima Prasetyo".to_owned()),
        ("99999999999999@lid".to_owned(), "Citra Lestari".to_owned()),
        // Refused pairs: a raw identifier as the new name,
        // and an empty name.
        ("11111111111111@lid".to_owned(), "11111111111111".to_owned()),
        ("22222222222222@lid".to_owned(), String::new()),
    ];
    let batch = rename_fixture();
    let batch_total = batch.rename_senders(&renames).unwrap();
    let sequential = rename_fixture();
    let mut sequential_total = 0usize;
    for (sender_jid, name) in &renames {
        sequential_total += sequential.rename_sender(sender_jid, name).unwrap();
    }
    assert_eq!(batch_total, 3);
    assert_eq!(batch_total, sequential_total);
    assert_eq!(fixture_labels(&batch), fixture_labels(&sequential));
    let preview = |store: &Store| {
        store
            .chats()
            .unwrap()
            .iter()
            .find(|c| c.jid == "120363430176830545@g.us")
            .unwrap()
            .preview_sender
            .clone()
    };
    assert_eq!(preview(&batch), preview(&sequential));
    assert_eq!(preview(&batch).as_deref(), Some("Bima Prasetyo"));
    // An empty batch is a no-op, not an error.
    assert_eq!(batch.rename_senders(&[]).unwrap(), 0);
}

/// An archive written at schema v14 (the messages table as
/// v14 left it: no sender_jid column) migrates to the
/// current version, and its existing rows rename through
/// the new column with no backfill step: the generated
/// value derives from the payload already on disk.
#[test]
fn migration_from_v14_indexes_existing_sender_rows() {
    let conn = Connection::open_in_memory().unwrap();
    let payload = serde_json::to_string(&MessageData {
        sender_jid: Some("57243458396358@lid".to_owned()),
        ..Default::default()
    })
    .unwrap();
    conn.execute_batch(
        "CREATE TABLE chats (
            jid TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            kind TEXT NOT NULL,
            preview TEXT NOT NULL DEFAULT '',
            preview_sender TEXT,
            timestamp INTEGER NOT NULL DEFAULT 0,
            unread INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE messages (
            chat_jid TEXT NOT NULL,
            id TEXT NOT NULL,
            sender TEXT,
            body TEXT NOT NULL,
            timestamp INTEGER NOT NULL,
            from_me INTEGER NOT NULL DEFAULT 0,
            data TEXT,
            flags INTEGER NOT NULL DEFAULT 0,
            expires_at INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (chat_jid, id)
        );
        INSERT INTO chats (jid, title, kind, preview_sender)
            VALUES ('120363430176830545@g.us', 'Weekend Hikers', 'group', '57243458396358');
        PRAGMA user_version = 14;",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO messages (chat_jid, id, sender, body, timestamp, data)
         VALUES ('120363430176830545@g.us', 'm1', '57243458396358', 'halo', 1700000100, ?1)",
        params![payload],
    )
    .unwrap();
    let store = Store {
        conn,
        write_commits: std::sync::atomic::AtomicU64::new(0),
        revision: std::sync::atomic::AtomicU64::new(0),
    };
    store.migrate().unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    let changed = store.rename_sender("57243458396358@lid", "Bima Prasetyo").unwrap();
    assert_eq!(changed, 1, "the pre-migration row renames through the generated column");
    let rows = store.messages("120363430176830545@g.us").unwrap();
    assert_eq!(rows[0].0.sender.as_deref(), Some("Bima Prasetyo"));
    // The step converges when run against a file whose
    // version says 14 but whose column already exists (a
    // hand-repaired archive): it must not die on
    // "duplicate column name".
    store.conn.execute_batch("PRAGMA user_version = 14;").unwrap();
    store.migrate().unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
}

#[test]
fn migration_to_v17_indexes_timed_rows_when_the_column_exists() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE messages (
            chat_jid TEXT NOT NULL,
            id TEXT NOT NULL,
            sender TEXT,
            body TEXT NOT NULL,
            timestamp INTEGER NOT NULL,
            from_me INTEGER NOT NULL DEFAULT 0,
            data TEXT,
            flags INTEGER NOT NULL DEFAULT 0,
            expires_at INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (chat_jid, id)
        );
        PRAGMA user_version = 16;",
    )
    .unwrap();
    let store = Store {
        conn,
        write_commits: std::sync::atomic::AtomicU64::new(0),
        revision: std::sync::atomic::AtomicU64::new(0),
    };
    store.migrate().unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    let indexed: bool = store
        .conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master
             WHERE type = 'index' AND name = 'idx_messages_expires_at')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(indexed, "the expiry index is created on a normal archive");
}

#[test]
fn migration_to_v17_skips_the_index_when_the_column_is_missing() {
    // A partial or hand-repaired archive can claim v16
    // while its messages table predates the expires_at
    // column. The step must still converge: it skips the
    // index instead of failing the open.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE messages (
            chat_jid TEXT NOT NULL,
            id TEXT NOT NULL,
            sender TEXT,
            body TEXT NOT NULL,
            timestamp INTEGER NOT NULL,
            from_me INTEGER NOT NULL DEFAULT 0,
            data TEXT,
            flags INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (chat_jid, id)
        );
        PRAGMA user_version = 16;",
    )
    .unwrap();
    let store = Store {
        conn,
        write_commits: std::sync::atomic::AtomicU64::new(0),
        revision: std::sync::atomic::AtomicU64::new(0),
    };
    store.migrate().unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    let indexed: bool = store
        .conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master
             WHERE type = 'index' AND name = 'idx_messages_expires_at')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!indexed, "no index is created without the column");
}

/// The batched writers land the same rows as their
/// single-row counterparts, guards included, and the
/// delivery batch reports how many rows actually advanced.
#[test]
fn batched_writers_match_single_writer_semantics() {
    let store = Store::open_in_memory().unwrap();
    let a = titled_chat("6281111111111@s.whatsapp.net", "Alice");
    let b = titled_chat("6282222222222@s.whatsapp.net", "628 ••• 2222");
    store.upsert_chats(&[a.clone(), b]).unwrap();
    // A masked re-upsert inside a batch keeps the name.
    let mut a_masked = a.clone();
    a_masked.title = "+628 ••• 1111".to_owned();
    store.upsert_chats(&[a_masked]).unwrap();
    let chats = store.chats().unwrap();
    assert_eq!(chats.len(), 2);
    let row = chats.iter().find(|c| c.jid == a.jid).unwrap();
    assert_eq!(row.title, "Alice");

    let chat = &scripted_chats()[0];
    store.upsert_chat(chat).unwrap();
    for (id, ts) in [("d1", 100), ("d2", 200), ("d3", 300)] {
        let msg = LiveMessage::text(id, chat.jid.clone(), None, "x", ts, true);
        store.upsert_message(&msg, 0).unwrap();
    }
    let advanced = store
        .set_message_deliveries(&[
            (chat.jid.clone(), "d1".to_owned(), backend::DeliveryState::Read),
            (chat.jid.clone(), "d2".to_owned(), backend::DeliveryState::Delivered),
            (chat.jid.clone(), "missing".to_owned(), backend::DeliveryState::Read),
        ])
        .unwrap();
    assert_eq!(advanced, 2, "only existing rows advance");
    // A lesser state in a later batch never downgrades.
    let advanced = store
        .set_message_deliveries(&[(
            chat.jid.clone(),
            "d1".to_owned(),
            backend::DeliveryState::Sent,
        )])
        .unwrap();
    assert_eq!(advanced, 0);
    let loaded = store.messages(&chat.jid).unwrap();
    let d1 = loaded.iter().find(|(m, _)| m.id == "d1").unwrap();
    assert_eq!(d1.0.delivery, Some(backend::DeliveryState::Read));
    let d2 = loaded.iter().find(|(m, _)| m.id == "d2").unwrap();
    assert_eq!(d2.0.delivery, Some(backend::DeliveryState::Delivered));
}

fn search_text(id: &str, chat: &str, body: &str, ts: i64) -> LiveMessage {
    LiveMessage::text(id, chat, Some("Ana".to_owned()), body, ts, false)
}

/// An undecryptable placeholder round-trips as its own
/// kind with an empty body, and search never matches it:
/// it is a placeholder, not content, so even the words of
/// the sentence it renders find nothing.
#[test]
fn an_undecryptable_placeholder_round_trips_and_stays_out_of_search() {
    let store = Store::open_in_memory().unwrap();
    let chat = "111@s.whatsapp.net";
    let mut lost = search_text("lost-1", chat, "", 100);
    lost.kind = backend::LiveMessageKind::Unavailable;
    store.upsert_message(&lost, 0).unwrap();
    store.upsert_message(&search_text("ctrl", chat, "decrypted control", 200), 0).unwrap();
    let loaded = store.messages(chat).unwrap();
    let row = loaded.iter().find(|(m, _)| m.id == "lost-1").unwrap();
    assert_eq!(row.0.kind, backend::LiveMessageKind::Unavailable);
    assert!(row.0.body.is_empty(), "the placeholder stores no body");
    assert!(
        store
            .search_messages("decrypted", 10)
            .unwrap()
            .iter()
            .all(|h| h.message_id != "lost-1"),
        "search must not match the placeholder"
    );
    assert_eq!(
        store.search_messages("decrypted", 10).unwrap().len(),
        1,
        "the control still matches"
    );
}

/// Global search finds text across chats, newest first,
/// case-insensitively, and reports the chat each hit lives
/// in (design standard section 25).
#[test]
fn search_messages_matches_text_across_chats_newest_first() {
    let store = Store::open_in_memory().unwrap();
    store
        .upsert_message(&search_text("a1", "111@s.whatsapp.net", "the Report is ready", 100), 0)
        .unwrap();
    store
        .upsert_message(&search_text("b1", "222@s.whatsapp.net", "no match here", 300), 0)
        .unwrap();
    store
        .upsert_message(
            &search_text("b2", "222@s.whatsapp.net", "another report draft", 200),
            0,
        )
        .unwrap();
    let hits = store.search_messages("report", 10).unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].message_id, "b2", "newest first");
    assert_eq!(hits[0].chat_jid, "222@s.whatsapp.net");
    assert_eq!(hits[1].message_id, "a1");
    assert_eq!(hits[1].sender, "Ana");
    // The limit is a hard cap.
    assert_eq!(store.search_messages("report", 1).unwrap().len(), 1);
    // An empty query searches nothing.
    assert!(store.search_messages("  ", 10).unwrap().is_empty());
}

/// A row
/// whose payload no longer decodes is skipped by search,
/// like every other reader skips it, instead of being
/// matched as plain text by its body column.
#[test]
fn search_messages_skips_a_corrupt_payload_row() {
    let store = Store::open_in_memory().unwrap();
    let chat = "111@s.whatsapp.net";
    let mut poll = search_text("poll1", chat, "zebra question", 100);
    poll.kind = backend::LiveMessageKind::Poll {
        question: "zebra question".to_owned(),
        options: vec![("Yes".to_owned(), 0), ("No".to_owned(), 0)],
        multiple: false,
        my_votes: Vec::new(),
        correct: None,
    };
    store.upsert_message(&poll, 0).unwrap();
    store.upsert_message(&search_text("ctrl1", chat, "zebra control", 200), 0).unwrap();
    store
        .conn
        .execute("UPDATE messages SET data = '{broken' WHERE id = ?1", params!["poll1"])
        .unwrap();
    let hits = store.search_messages("zebra", 10).unwrap();
    assert_eq!(hits.len(), 1, "only the text control is found: {hits:?}");
    assert_eq!(hits[0].message_id, "ctrl1");
}

/// Only visible text matches: a media caption counts (a
/// document is found by its file name, never its
/// caption), a captionless media row's kind label does
/// not, and deleted or view-once rows never surface.
#[test]
fn search_messages_matches_only_visible_text() {
    let store = Store::open_in_memory().unwrap();
    let mut photo = search_text("p1", "111@s.whatsapp.net", "Photo", 100);
    photo.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Photo,
        caption: String::new(),
        seconds: 0,
        size_bytes: 10,
    };
    store.upsert_message(&photo, 0).unwrap();
    let mut doc = search_text("d1", "111@s.whatsapp.net", "photo-notes.pdf", 200);
    doc.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Document,
        caption: "photo-notes.pdf".to_owned(),
        seconds: 0,
        size_bytes: 10,
    };
    doc.document_name = Some("photo-notes.pdf".to_owned());
    store.upsert_message(&doc, 0).unwrap();
    let gone = search_text("g1", "111@s.whatsapp.net", "photo of the keys", 300);
    store.upsert_message(&gone, FLAG_DELETED).unwrap();
    let mut sealed = search_text("v1", "111@s.whatsapp.net", "photo secret", 400);
    sealed.view_once = true;
    store.upsert_message(&sealed, 0).unwrap();
    let hits = store.search_messages("photo", 10).unwrap();
    assert_eq!(hits.len(), 1, "only the named document matches: {hits:?}");
    assert_eq!(hits[0].message_id, "d1");
}

/// Documents follow the one matcher: an
/// uncaptioned document is findable by its file name
/// (its archived body is the name), and a captioned
/// document is findable by its name, never by its
/// caption.
#[test]
fn search_documents_follow_the_one_matcher() {
    let store = Store::open_in_memory().unwrap();
    let mut doc = search_text("d1", "111@s.whatsapp.net", "report.pdf", 100);
    doc.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Document,
        caption: String::new(),
        seconds: 0,
        size_bytes: 10,
    };
    doc.document_name = Some("report.pdf".to_owned());
    store.upsert_message(&doc, 0).unwrap();
    let hits = store.search_messages("report", 10).unwrap();
    assert_eq!(hits.len(), 1, "an uncaptioned document is found by its file name: {hits:?}");
    assert_eq!(hits[0].message_id, "d1");
    let mut cap = search_text("d2", "111@s.whatsapp.net", "quarterly numbers", 200);
    cap.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Document,
        caption: "quarterly numbers".to_owned(),
        seconds: 0,
        size_bytes: 10,
    };
    cap.document_name = Some("report.pdf".to_owned());
    store.upsert_message(&cap, 0).unwrap();
    let by_name = store.search_messages("report", 10).unwrap();
    assert!(
        by_name.iter().any(|h| h.message_id == "d2"),
        "a captioned document is found by its file name: {by_name:?}"
    );
    let by_caption = store.search_messages("quarterly", 10).unwrap();
    assert!(
        by_caption.iter().all(|h| h.message_id != "d2"),
        "a document is never found by its caption: {by_caption:?}"
    );
}

/// Audio files follow the one matcher too.
/// Core's matcher gives an audio file no
/// searchable text, so its synthetic format label
/// caption ("MP3 audio file", the exact caption the
/// backend archives for an MP3 file) must never match,
/// while a photo caption remains searchable as control.
#[test]
fn search_audio_files_follow_the_one_matcher() {
    let store = Store::open_in_memory().unwrap();
    let mut audio = search_text("a1", "111@s.whatsapp.net", "MP3 audio file", 100);
    audio.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Audio,
        caption: "MP3 audio file".to_owned(),
        seconds: 83,
        size_bytes: 10,
    };
    store.upsert_message(&audio, 0).unwrap();
    let mut photo = search_text("p1", "111@s.whatsapp.net", "mp3 player photo", 200);
    photo.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Photo,
        caption: "mp3 player photo".to_owned(),
        seconds: 0,
        size_bytes: 10,
    };
    store.upsert_message(&photo, 0).unwrap();
    let by_mp3 = store.search_messages("mp3", 10).unwrap();
    assert!(
        by_mp3.iter().all(|h| h.message_id != "a1"),
        "an audio file is not found by its format label: {by_mp3:?}"
    );
    assert!(
        by_mp3.iter().any(|h| h.message_id == "p1"),
        "control: a photo is still found by its caption: {by_mp3:?}"
    );
    let by_audio = store.search_messages("audio", 10).unwrap();
    assert!(
        by_audio.iter().all(|h| h.message_id != "a1"),
        "an audio file is not found by its format label: {by_audio:?}"
    );
}

/// A
/// captioned document with no file name is not found by
/// its caption. Documents match by name, never by
/// caption, and a nameless document has no name to match.
#[test]
fn search_a_nameless_captioned_document_is_not_found_by_its_caption() {
    let store = Store::open_in_memory().unwrap();
    let mut doc = search_text("d1", "111@s.whatsapp.net", "quarterly numbers", 100);
    doc.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Document,
        caption: "quarterly numbers".to_owned(),
        seconds: 0,
        size_bytes: 10,
    };
    doc.document_name = None;
    store.upsert_message(&doc, 0).unwrap();
    assert!(
        store.search_messages("quarterly", 10).unwrap().is_empty(),
        "a document is found by its name, never its caption"
    );
}

/// Rows the match rules out can never push a
/// real hit out of the scan: the search pages until the
/// limit is met or the archive runs out.
#[test]
fn search_finds_a_hit_beyond_the_filtered_rows() {
    let store = Store::open_in_memory().unwrap();
    for i in 0..81i64 {
        let mut photo = search_text(&format!("p{i}"), "111@s.whatsapp.net", "Photo", 1000 + i);
        photo.kind = backend::LiveMessageKind::Media {
            media: backend::MediaKind::Photo,
            caption: String::new(),
            seconds: 0,
            size_bytes: 10,
        };
        store.upsert_message(&photo, 0).unwrap();
    }
    let text = search_text("t1", "111@s.whatsapp.net", "a photo of the keys", 10);
    store.upsert_message(&text, 0).unwrap();
    let hits = store.search_messages("photo", 10).unwrap();
    assert_eq!(hits.len(), 1, "the one real hit survives the filtered rows: {hits:?}");
    assert_eq!(hits[0].message_id, "t1");
}

/// An unsupported message is findable by its label: the
/// label is the only text the message has, and it is what
/// its bubble shows under the not-supported line.
#[test]
fn search_messages_finds_unsupported_rows_by_their_label() {
    let store = Store::open_in_memory().unwrap();
    let mut unsupported = search_text("u1", "111@s.whatsapp.net", "Template message", 100);
    unsupported.kind = backend::LiveMessageKind::Unsupported("Template message".to_owned());
    store.upsert_message(&unsupported, 0).unwrap();
    let hits = store.search_messages("template", 10).unwrap();
    assert_eq!(hits.len(), 1, "the unsupported row matches its label: {hits:?}");
    assert_eq!(hits[0].message_id, "u1");
    // The kind round-trips through the archive unchanged.
    let loaded = store.messages("111@s.whatsapp.net").unwrap();
    assert!(matches!(
        &loaded[0].0.kind,
        backend::LiveMessageKind::Unsupported(label) if label == "Template message"
    ));
}

/// LIKE metacharacters in the query are literal text, not
/// pattern syntax.
#[test]
fn search_messages_escapes_like_metacharacters() {
    let store = Store::open_in_memory().unwrap();
    store
        .upsert_message(&search_text("a1", "111@s.whatsapp.net", "100% done_ deal", 100), 0)
        .unwrap();
    store
        .upsert_message(&search_text("a2", "111@s.whatsapp.net", "1000 doneX deal", 200), 0)
        .unwrap();
    let hits = store.search_messages("100% done_", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].message_id, "a1");
}

/// The paged read returns the newest rows strictly before
/// the boundary, in ascending order, bounded by the limit:
/// the boundary row itself never repeats, and a row that
/// shares the boundary's timestamp but sorts before it by
/// id is not skipped.
#[test]
fn messages_before_pages_older_rows_without_repeating_the_boundary() {
    let store = Store::open_in_memory().unwrap();
    let chat = "111@s.whatsapp.net";
    // Two rows share ts 200: the (timestamp, id) order is
    // a1(100), b1(200), b2(200), c1(300).
    for (id, ts) in [("a1", 100), ("b1", 200), ("b2", 200), ("c1", 300)] {
        store.upsert_message(&search_text(id, chat, "x", ts), 0).unwrap();
    }
    // The full page before c1, ascending, boundary excluded.
    let page = store.messages_before(chat, 300, "c1", 10).unwrap();
    let ids: Vec<&str> = page.iter().map(|(m, _)| m.id.as_str()).collect();
    assert_eq!(ids, ["a1", "b1", "b2"]);
    // A limit takes the newest slice of what is older.
    let page = store.messages_before(chat, 300, "c1", 2).unwrap();
    let ids: Vec<&str> = page.iter().map(|(m, _)| m.id.as_str()).collect();
    assert_eq!(ids, ["b1", "b2"]);
    // Same timestamp as the boundary: only the id decides.
    let page = store.messages_before(chat, 200, "b2", 10).unwrap();
    let ids: Vec<&str> = page.iter().map(|(m, _)| m.id.as_str()).collect();
    assert_eq!(ids, ["a1", "b1"]);
    // Nothing is older than the oldest row, and another
    // chat's rows never leak into the page.
    assert!(store.messages_before(chat, 100, "a1", 10).unwrap().is_empty());
    assert!(store.messages_before("222@s.whatsapp.net", 300, "c1", 10).unwrap().is_empty());
    assert!(store.messages_before(chat, 300, "c1", 0).unwrap().is_empty());
}

/// `messages_before`
/// applies its page LIMIT in SQL and only then skips
/// corrupt rows, so a page whose window contains one
/// corrupt row returns limit-1 valid rows even when more
/// valid rows exist below. Its sole caller latches
/// `paged_to_start` on a short page, so one corrupt row
/// in a full page makes the app treat the archive as
/// exhausted and older valid history is never paged in.
#[test]
fn messages_before_walks_past_a_corrupt_row_to_fill_the_page() {
    let store = Store::open_in_memory().unwrap();
    let chat = "111@s.whatsapp.net";
    // 201 valid text rows in one chat, timestamps 1..=201, ids m1..m201.
    for i in 1..=201 {
        store.upsert_message(&search_text(&format!("m{i}"), chat, "x", i), 0).unwrap();
    }
    // Corrupt the payload of the 5th-newest row in place.
    store.conn.execute("UPDATE messages SET data = '{broken' WHERE id = 'm197'", []).unwrap();
    // The empty-mirror boundary the caller uses: (i64::MAX, "").
    let page = store.messages_before(chat, i64::MAX, "", 200).unwrap();
    assert_eq!(page.len(), 200, "the page fills past the corrupt row");
    assert_eq!(page[0].0.id, "m1", "the oldest valid row is reached");
}

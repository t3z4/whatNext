// Chat-state routing tests: unread markers and history pages.

const OTHER_JID: &str = "6281987654321@s.whatsapp.net";

/// An arrival-style chat upsert for an arbitrary JID, the
/// `arrival_upsert` shape with a different identity.
pub(super) fn arrival_upsert_jid(jid: &str) -> BackendEvent {
    BackendEvent::ChatUpsert(LiveChat {
        jid: jid.to_owned(),
        title: "Other".to_owned(),
        kind: LiveChatKind::Dm,
        preview: "hello".to_owned(),
        preview_sender: None,
        timestamp: BASE_TS,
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
    })
}

pub(super) fn chat_unread(app: &App) -> u32 {
    app.chatlist.chats.iter().find(|c| c.id == jid_id(CHAT_JID)).expect("chat exists").unread
}

pub(super) fn mirror_starred(app: &App, chat_id: u64, msg_id: u64) -> bool {
    app.session
        .live
        .as_ref()
        .unwrap()
        .messages
        .get(&chat_id)
        .and_then(|msgs| msgs.iter().find(|(_, m)| m.id == msg_id))
        .expect("message exists")
        .1
        .starred
}

pub(super) fn archived_flags(app: &App, protocol_id: &str) -> i64 {
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    store
        .messages(CHAT_JID)
        .unwrap()
        .into_iter()
        .find(|(m, _)| m.id == protocol_id)
        .expect("the message reached the archive")
        .1
}

pub(super) fn mirror_bodies(app: &App, chat_id: u64) -> Vec<String> {
    app.session
        .live
        .as_ref()
        .unwrap()
        .messages
        .get(&chat_id)
        .map(|msgs| msgs.iter().map(|(_, m)| m.body.clone()).collect())
        .unwrap_or_default()
}

pub(super) fn archived_bodies(app: &App) -> Vec<String> {
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    store.messages(CHAT_JID).unwrap().into_iter().map(|(m, _)| m.body).collect()
}

/// A star change the server reports (another device, or a
/// full sync) adopts unconditionally in both directions:
/// the session mirror flips and the archive flags follow,
/// and the adoption sends no command back (the change is
/// already on the server).
#[test]
pub(super) fn server_star_changed_overrides_local_state() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "s1");
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "s1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "star me",
        BASE_TS,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(!mirror_starred(&app, chat_id, mid));
    assert_eq!(archived_flags(&app, "s1"), 0);

    tx.send(BackendEvent::StarChanged {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "s1".to_owned(),
        starred: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(mirror_starred(&app, chat_id, mid), "a server star lands in the mirror");
    assert_eq!(archived_flags(&app, "s1"), store::FLAG_STARRED, "and in the archive flags");
    assert!(cmd_rx.try_recv().is_err(), "adopting a server star sends nothing back");

    tx.send(BackendEvent::StarChanged {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "s1".to_owned(),
        starred: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(!mirror_starred(&app, chat_id, mid), "a server unstar lands in the mirror");
    assert_eq!(archived_flags(&app, "s1"), 0, "and the archive flags clear");
}

/// The counterpart rule for star: an arrival upsert reports
/// `starred: false` without knowing better, so it must not
/// unstar a message the session flag map knows is starred
/// (the upsert resolves its flags from that map).
#[test]
pub(super) fn arrival_upsert_keeps_the_known_star() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "s1");
    let upsert = || {
        BackendEvent::MessageUpsert(LiveMessage::text(
            "s1",
            CHAT_JID,
            Some("Sender".to_owned()),
            "star me",
            BASE_TS,
            false,
        ))
    };
    tx.send(upsert()).unwrap();
    tx.send(BackendEvent::StarChanged {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "s1".to_owned(),
        starred: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(mirror_starred(&app, chat_id, mid));

    tx.send(upsert()).unwrap();
    drain_all(&mut app, &ctx);
    assert!(mirror_starred(&app, chat_id, mid), "an arrival upsert must not unstar");
    assert_eq!(archived_flags(&app, "s1"), store::FLAG_STARRED);
}

/// A chat read on another device adopts as read here: the
/// badge clears in the mirror and the archive, the pending
/// receipt queue is dropped rather than flushed, and no
/// MarkAsRead command ever goes out for it (the other
/// device already sent the receipts).
#[test]
pub(super) fn server_chat_read_changed_clears_unread_without_sending_receipts() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    for (pid, ts) in [("r1", BASE_TS), ("r2", BASE_TS + 60)] {
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            pid,
            CHAT_JID,
            Some("Sender".to_owned()),
            "unread",
            ts,
            false,
        )))
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 2, "two arrivals raise the badge");
    assert_eq!(
        app.session.unread_live.get(&chat_id).map(Vec::len),
        Some(2),
        "both receipts are pending locally"
    );

    tx.send(BackendEvent::ChatReadChanged {
        chat_jid: CHAT_JID.to_owned(),
        read: true,
        unread_count: 0,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 0, "the remote read clears the badge");
    assert_eq!(store_row(&app).unread, 0, "and the archive row follows");
    assert!(
        !app.session.unread_live.contains_key(&chat_id),
        "the pending receipts are dropped, not kept for a later flush"
    );
    assert!(cmd_rx.try_recv().is_err(), "adopting a remote read sends nothing back");

    // Even a genuine local read action afterwards finds
    // nothing to mark: the receipts are gone for good.
    app.chatlist.selected_chat = chat_id;
    app.note_read_engagement();
    assert!(cmd_rx.try_recv().is_err(), "no receipts go out after the remote read");
}

/// A chat marked unread on another device adopts the
/// reported count (floored at one: the chat IS unread, so a
/// zero badge would hide the asserted state), in the mirror
/// and the archive.
#[test]
pub(super) fn server_chat_read_changed_marks_unread_with_the_reported_count() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);

    tx.send(BackendEvent::ChatReadChanged {
        chat_jid: CHAT_JID.to_owned(),
        read: false,
        unread_count: 3,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 3, "the reported count lands in the mirror");
    assert_eq!(store_row(&app).unread, 3, "and in the archive");

    tx.send(BackendEvent::ChatReadChanged {
        chat_jid: CHAT_JID.to_owned(),
        read: false,
        unread_count: 0,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 1, "a count of zero still shows the chat as unread");
    assert_eq!(store_row(&app).unread, 1);
}

/// A chat read on another device also reports as a self
/// receipt naming the messages it covered (the live
/// counterpart of the app-state path above, and the only
/// signal an ordinary read on the phone or WhatsApp Web
/// sends): the badge clears in the mirror and the
/// archive, the pending receipt queue drains, and no
/// command ever goes out for it.
#[test]
pub(super) fn self_read_receipt_clears_unread_without_sending_receipts() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    for (pid, ts) in [("r1", BASE_TS), ("r2", BASE_TS + 60)] {
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            pid,
            CHAT_JID,
            Some("Sender".to_owned()),
            "unread",
            ts,
            false,
        )))
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 2, "two arrivals raise the badge");
    assert_eq!(
        app.session.unread_live.get(&chat_id).map(Vec::len),
        Some(2),
        "both receipts are pending locally"
    );

    tx.send(BackendEvent::Receipt {
        chat_jid: CHAT_JID.to_owned(),
        message_ids: vec!["r1".to_owned(), "r2".to_owned()],
        kind: ReceiptKind::ReadSelf,
        at: BASE_TS + 120,
        actor: Some(backend::fake::FAKE_OWN_JID.to_owned()),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 0, "the self receipt clears the badge");
    assert_eq!(store_row(&app).unread, 0, "and the archive row follows");
    assert!(
        !app.session.unread_live.contains_key(&chat_id),
        "the pending receipts are dropped, not kept for a later flush"
    );
    assert!(cmd_rx.try_recv().is_err(), "adopting a remote read sends nothing back");

    // A genuine local read action afterwards finds
    // nothing left to mark.
    app.chatlist.selected_chat = chat_id;
    app.note_read_engagement();
    assert!(cmd_rx.try_recv().is_err(), "no receipts go out after the remote read");
}

/// A redelivered self receipt (offline receipts are
/// replayed on reconnect) must not subtract the same
/// messages twice: after the first delivery clears the
/// badge, a new unread arrives, and replaying the old
/// receipt leaves the new unread's badge and queue slot
/// untouched.
#[test]
pub(super) fn self_read_receipt_replay_does_not_steal_a_newer_badge() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let receipt = || BackendEvent::Receipt {
        chat_jid: CHAT_JID.to_owned(),
        message_ids: vec!["r1".to_owned(), "r2".to_owned()],
        kind: ReceiptKind::ReadSelf,
        at: BASE_TS + 120,
        actor: Some(backend::fake::FAKE_OWN_JID.to_owned()),
    };
    for (pid, ts) in [("r1", BASE_TS), ("r2", BASE_TS + 60)] {
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            pid,
            CHAT_JID,
            Some("Sender".to_owned()),
            "unread",
            ts,
            false,
        )))
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 2, "two arrivals raise the badge");
    tx.send(receipt()).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 0, "the first delivery clears the badge");

    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "r3",
        CHAT_JID,
        Some("Sender".to_owned()),
        "unread",
        BASE_TS + 180,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 1, "a new arrival raises the badge again");

    tx.send(receipt()).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 1, "the replay subtracts nothing twice");
    assert_eq!(store_row(&app).unread, 1, "and the archive row keeps the true count");
    assert_eq!(
        app.session.unread_live.get(&chat_id).map(Vec::as_slice),
        Some(&["r3".to_owned()][..]),
        "the newer message stays queued for its own read"
    );
}

/// A self receipt covers the read up to its newest named
/// message: a message that arrived after that read is a
/// new unread and keeps its badge and its queue slot.
#[test]
pub(super) fn self_read_receipt_keeps_unread_that_arrived_after_the_read() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    for (pid, ts) in [("r1", BASE_TS), ("r2", BASE_TS + 60)] {
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            pid,
            CHAT_JID,
            Some("Sender".to_owned()),
            "unread",
            ts,
            false,
        )))
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 2, "two arrivals raise the badge");

    tx.send(BackendEvent::Receipt {
        chat_jid: CHAT_JID.to_owned(),
        message_ids: vec!["r1".to_owned()],
        kind: ReceiptKind::ReadSelf,
        at: BASE_TS + 90,
        actor: Some(backend::fake::FAKE_OWN_JID.to_owned()),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 1, "only the covered message clears");
    assert_eq!(store_row(&app).unread, 1, "and the archive row follows");
    assert_eq!(
        app.session.unread_live.get(&chat_id).map(Vec::as_slice),
        Some(&["r2".to_owned()][..]),
        "the later arrival stays queued for its own read"
    );
}

/// WhatsApp reads are a prefix: a self receipt naming
/// only the newest unread message still adopts the
/// earlier ones it was read together with.
#[test]
pub(super) fn self_read_receipt_adopts_the_prefix_up_to_the_newest_named() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    for (pid, ts) in [("r1", BASE_TS), ("r2", BASE_TS + 60), ("r3", BASE_TS + 120)] {
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            pid,
            CHAT_JID,
            Some("Sender".to_owned()),
            "unread",
            ts,
            false,
        )))
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 3, "three arrivals raise the badge");

    tx.send(BackendEvent::Receipt {
        chat_jid: CHAT_JID.to_owned(),
        message_ids: vec!["r3".to_owned()],
        kind: ReceiptKind::ReadSelf,
        at: BASE_TS + 180,
        actor: Some(backend::fake::FAKE_OWN_JID.to_owned()),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 0, "the whole prefix clears");
    assert_eq!(store_row(&app).unread, 0, "and the archive row follows");
    assert!(
        !app.session.unread_live.contains_key(&chat_id),
        "the whole queue was read on the other device"
    );
}

/// The badge can stand with an empty receipt queue (it
/// was seeded before this session and restored from the
/// archive): a self receipt naming those mirrored
/// messages still clears it, because the adoption counts
/// named messages, not just queued ones.
#[test]
pub(super) fn self_read_receipt_clears_a_seeded_badge_with_an_empty_queue() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    for (pid, ts) in [("r1", BASE_TS), ("r2", BASE_TS + 60)] {
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            pid,
            CHAT_JID,
            Some("Sender".to_owned()),
            "unread",
            ts,
            false,
        )))
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 2, "two arrivals raise the badge");
    // Stage the post-restart shape directly: the badge
    // stands, this session's queue is gone.
    app.session.unread_live.remove(&chat_id);

    tx.send(BackendEvent::Receipt {
        chat_jid: CHAT_JID.to_owned(),
        message_ids: vec!["r1".to_owned(), "r2".to_owned()],
        kind: ReceiptKind::ReadSelf,
        at: BASE_TS + 120,
        actor: Some(backend::fake::FAKE_OWN_JID.to_owned()),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 0, "the seeded badge clears by name");
    assert_eq!(store_row(&app).unread, 0, "and the archive row follows");
}

/// A chat never opened this session holds its unread
/// messages only in the archive: the adoption resolves
/// the named messages there and still clears the badge.
#[test]
pub(super) fn self_read_receipt_resolves_against_the_archive_when_unmirrored() {
    // A JID of this test's own: the harness archive file
    // is shared across the suite's runs in one process.
    const SEED_JID: &str = "556@s.whatsapp.net";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(dm_upsert(SEED_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(SEED_JID);
    for (pid, ts) in [("s1", BASE_TS), ("s2", BASE_TS + 60)] {
        let msg = LiveMessage::text(pid, SEED_JID, Some("Sender".to_owned()), "seeded", ts, false);
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store.upsert_message(&msg, 0).unwrap();
    }
    // The badge stands at two in the mirror and the
    // archive, with no mirrored rows and no queue.
    if let Some(chat) = app.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
        chat.unread = 2;
    }
    app.persist_chat_row(chat_id);
    if let Some(session) = app.session.live.as_mut() {
        session.messages.remove(&chat_id);
    }

    tx.send(BackendEvent::Receipt {
        chat_jid: SEED_JID.to_owned(),
        message_ids: vec!["s1".to_owned(), "s2".to_owned()],
        kind: ReceiptKind::ReadSelf,
        at: BASE_TS + 120,
        actor: Some(backend::fake::FAKE_OWN_JID.to_owned()),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(chat.unread, 0, "the archive-resolved read clears the badge");
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let row = store
        .chats()
        .unwrap()
        .into_iter()
        .find(|c| c.jid == SEED_JID)
        .expect("the chat reached the archive");
    assert_eq!(row.unread, 0, "and the archive row follows");
}

/// A partner's read receipt reports on my outgoing
/// messages; it is not a read of the chat by me and must
/// never move the unread badge, even when it names
/// incoming messages.
#[test]
pub(super) fn partner_read_receipt_does_not_clear_unread() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    for (pid, ts) in [("r1", BASE_TS), ("r2", BASE_TS + 60)] {
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            pid,
            CHAT_JID,
            Some("Sender".to_owned()),
            "unread",
            ts,
            false,
        )))
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 2, "two arrivals raise the badge");

    tx.send(BackendEvent::Receipt {
        chat_jid: CHAT_JID.to_owned(),
        message_ids: vec!["r1".to_owned(), "r2".to_owned()],
        kind: ReceiptKind::Read,
        at: BASE_TS + 120,
        actor: Some(CHAT_JID.to_owned()),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 2, "a partner receipt leaves the badge alone");
    assert_eq!(
        app.session.unread_live.get(&chat_id).map(Vec::len),
        Some(2),
        "and the queue stays pending"
    );
}

/// An upsert that reports a real count (the fake's initial
/// chat list is the informed form) is adopted as reported,
/// in the mirror and the archive, even over a known count:
/// adoption is not a max rule. Only a reported 0 is treated
/// as "not carried" (see the next test).
#[test]
pub(super) fn informed_upsert_adopts_the_reported_unread_count() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(counted_upsert(4)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 4, "the reported count lands in the mirror");
    assert_eq!(store_row(&app).unread, 4, "and in the archive");

    tx.send(counted_upsert(2)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 2, "a later informed count replaces the known one");
    assert_eq!(store_row(&app).unread, 2);
}

/// The real backend pairs every incoming message with an
/// arrival chat upsert that reports unread 0 (the wire
/// carries no count there). Those upserts must not reset
/// the badge: a burst accumulates the full count on top of
/// the count the chat already had, in the mirror and in the
/// archive row, and a ChatReadChanged afterwards still
/// overrides the accumulated count outright, in both
/// directions.
#[test]
pub(super) fn arrival_upserts_do_not_reset_the_unread_count() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    // Initial load: an informed upsert reports 2 unread.
    tx.send(counted_upsert(2)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 2);
    assert_eq!(store_row(&app).unread, 2);

    // Three arrivals, each preceded by its arrival upsert,
    // exactly the real backend's pairing.
    for (pid, ts) in [("b1", BASE_TS), ("b2", BASE_TS + 60), ("b3", BASE_TS + 120)] {
        tx.send(arrival_upsert()).unwrap();
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            pid,
            CHAT_JID,
            Some("Sender".to_owned()),
            "burst",
            ts,
            false,
        )))
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 5, "the burst accumulates on top of the known count");
    assert_eq!(store_row(&app).unread, 5, "the archive row carries the same count");

    // The authoritative read path still wins outright.
    tx.send(BackendEvent::ChatReadChanged {
        chat_jid: CHAT_JID.to_owned(),
        read: true,
        unread_count: 0,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 0, "a remote read clears the accumulated badge");
    assert_eq!(store_row(&app).unread, 0);

    tx.send(BackendEvent::ChatReadChanged {
        chat_jid: CHAT_JID.to_owned(),
        read: false,
        unread_count: 3,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 3, "a remote mark-unread sets its count");
    assert_eq!(store_row(&app).unread, 3);
}

/// The first-link double count: a history
/// payload seeds the badge from its own unread count and
/// then delivers the very messages that count describes.
/// The badge must end at the seed, not the seed plus the
/// messages, in the mirror and the archive; the messages
/// still queue for receipts, and a later live arrival still
/// increments on top of the seed.
#[test]
pub(super) fn history_seed_and_its_messages_count_unread_once() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let chat_id = jid_id(CHAT_JID);
    let history_upsert = |unread: u32| {
        BackendEvent::ChatUpsert(LiveChat {
            jid: CHAT_JID.to_owned(),
            title: "Sender".to_owned(),
            kind: LiveChatKind::Dm,
            preview: "hello".to_owned(),
            preview_sender: None,
            timestamp: BASE_TS,
            unread,
            unread_reported: true,
            archived: false,
            locked: false,
            pinned: false,
            ephemeral_secs: 0,
            muted: false,
            mute_until: 0,
            parent_jid: None,
            is_parent: false,
            from_history: true,
        })
    };
    let history_msg = |pid: &str, ts: i64| {
        let mut msg =
            LiveMessage::text(pid, CHAT_JID, Some("Sender".to_owned()), "old unread", ts, false);
        msg.from_history = true;
        BackendEvent::MessageUpsert(msg)
    };
    tx.send(history_upsert(2)).unwrap();
    tx.send(history_msg("h1", BASE_TS)).unwrap();
    tx.send(history_msg("h2", BASE_TS + 60)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 2, "the seed is the count, not the seed plus its messages");
    assert_eq!(store_row(&app).unread, 2, "the archive row carries the seed, not double");
    assert_eq!(
        app.session.unread_live.get(&chat_id).map(Vec::len),
        Some(2),
        "the history messages still queue for receipts"
    );

    // A live arrival after the payload increments normally.
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "live1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "fresh",
        BASE_TS + 120,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 3, "a live arrival increments on top of the seed");
    assert_eq!(store_row(&app).unread, 3);
}

/// The unread merge is two-way for
/// history upserts only. A chat read on the phone while
/// this client was closed arrives at the next link as a
/// history upsert carrying an authoritative 0, and that 0
/// must clear a mirrored nonzero count; an arrival
/// upsert's uninformed 0 must still never clear one; and
/// a history nonzero is adopted outright, not maxed.
#[test]
pub(super) fn history_unread_zero_clears_a_mirrored_count() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    // The mirror holds a nonzero count, as seeded from
    // the archive at startup.
    tx.send(counted_upsert(4)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 4);
    assert_eq!(store_row(&app).unread, 4);

    // The authoritative history 0 clears it, in the
    // mirror and the archive.
    tx.send(history_upsert(0)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 0, "a history 0 clears the mirrored count");
    assert_eq!(store_row(&app).unread, 0, "and the archive row follows");

    // A known count again, then an arrival upsert's
    // uninformed 0: the protection still holds.
    tx.send(counted_upsert(3)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 3);
    tx.send(arrival_upsert()).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 3, "an arrival 0 does not clear a known count");
    assert_eq!(store_row(&app).unread, 3);

    // A history nonzero is adopted outright: 1 replaces
    // the known 3, so adoption is not a max rule.
    tx.send(history_upsert(1)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 1, "a history count replaces the known one");
    assert_eq!(store_row(&app).unread, 1);
}

/// A history 0
/// clears a mirrored count only when the payload actually
/// carried a count and the upsert is not older than the
/// chat's known activity stamp. A conversation that
/// omitted its count (an on-demand page) reports 0
/// without knowing it and must not clear; an older
/// snapshot must not clear either, because the archive
/// keeps its newer row and the count would return at
/// the next restart.
#[test]
pub(super) fn history_unread_zero_needs_a_carried_fresh_count() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(counted_upsert(4)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 4);
    assert_eq!(store_row(&app).unread, 4);

    // The payload omitted the count: its 0 is
    // uninformed, so the protection holds.
    tx.send(history_upsert_varied(0, BASE_TS, false)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 4, "an omitted history count does not clear");
    assert_eq!(store_row(&app).unread, 4);

    // A carried 0 on an older snapshot: the mirror must
    // not clear alone, or the archive's newer row would
    // resurrect the count at the next restart.
    tx.send(history_upsert_varied(0, BASE_TS - 100, true)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 4, "a stale history 0 does not clear the mirror");
    assert_eq!(store_row(&app).unread, 4, "and the archive row agrees");

    // The stale upsert must not drag the chat's activity
    // stamp down with it: a second carried 0 stamped
    // between the stale snapshot and the known stamp is
    // still stale against the archive, so it must not
    // clear either. (With a regressing stamp this leg
    // cleared the mirror alone and the count returned
    // at restart.)
    tx.send(history_upsert_varied(0, BASE_TS - 50, true)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 4, "a between-stamps history 0 does not clear the mirror");
    assert_eq!(store_row(&app).unread, 4, "and the archive row still agrees");

    // Filing an older history message must not drag
    // the stamp down either: the same between-stamps
    // carried 0 after it still does not clear.
    let chat_id = jid_id(CHAT_JID);
    let mut old_msg = LiveMessage::text(
        "old1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "old unread",
        BASE_TS - 80,
        false,
    );
    old_msg.from_history = true;
    tx.send(BackendEvent::MessageUpsert(old_msg)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.session.unread_live.get(&chat_id).map(Vec::len),
        Some(1),
        "the older message filed (and queued for receipts)"
    );
    assert_eq!(chat_unread(&app), 4, "the seed-covered message does not move the count");
    tx.send(history_upsert_varied(0, BASE_TS - 50, true)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 4, "the stamp did not regress with the old message");
    assert_eq!(store_row(&app).unread, 4);

    // A carried 0 at the known stamp still clears, in
    // both layers: the guards do not wedge the chat.
    tx.send(history_upsert(0)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 0);
    assert_eq!(store_row(&app).unread, 0);
}

/// the nonzero leg of the freshness
/// rule: a stale history upsert carrying a nonzero
/// count must not replace the known count in the
/// mirror. The archive's gate rejects the stale row,
/// so a mirror that took the count would split the
/// layers, and the next live arrival, whose archive
/// write is stamped with the chat's current activity
/// stamp, would cement the stale count into the
/// archive.
#[test]
pub(super) fn stale_history_count_does_not_replace_a_known_one() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(counted_upsert(4)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 4);
    assert_eq!(store_row(&app).unread, 4);

    // A stale snapshot's carried 3 is not adopted.
    tx.send(history_upsert_varied(3, BASE_TS - 100, true)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 4, "a stale carried count does not replace the known one");
    assert_eq!(store_row(&app).unread, 4);

    // A live arrival increments the known count, and
    // its archive write carries the true count, not
    // the stale one.
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "live1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "fresh",
        BASE_TS + 60,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 5, "the arrival increments the known count");
    assert_eq!(store_row(&app).unread, 5, "and the archive never saw the stale count");

    // A fresh carried count still replaces outright.
    tx.send(history_upsert_varied(2, BASE_TS + 120, true)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 2, "a fresh carried count replaces the known one");
    assert_eq!(store_row(&app).unread, 2);
}

/// The preview names the chat's newest activity, in the
/// mirror and the archive alike: a genuinely new but
/// older message filing late (a replayed history chunk,
/// an on-demand page) must not move it, and neither may
/// a stale chat upsert. The archive's write adopts a
/// preview only from a row at least as new as the stored
/// one, but the write-through that follows a message is
/// stamped with the chat's current activity stamp, so a
/// mirror that took the old preview would cement it
/// into the archive past that gate.
#[test]
pub(super) fn stale_activity_does_not_move_the_chat_preview() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let preview_of = |app: &App| {
        app.chatlist
            .chats
            .iter()
            .find(|c| c.id == jid_id(CHAT_JID))
            .expect("chat exists")
            .preview
            .clone()
    };
    let upsert_with_preview = |preview: &str, timestamp: i64| {
        BackendEvent::ChatUpsert(LiveChat {
            jid: CHAT_JID.to_owned(),
            title: "Sender".to_owned(),
            kind: LiveChatKind::Dm,
            preview: preview.to_owned(),
            preview_sender: None,
            timestamp,
            unread: 0,
            unread_reported: true,
            archived: false,
            locked: false,
            pinned: false,
            ephemeral_secs: 0,
            muted: false,
            mute_until: 0,
            parent_jid: None,
            is_parent: false,
            from_history: true,
        })
    };

    // The newest message sets the preview in both layers.
    tx.send(counted_upsert(0)).unwrap();
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "m1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "the latest",
        BASE_TS,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(preview_of(&app), "the latest");
    assert_eq!(store_row(&app).preview, "the latest");

    // An older message filing late moves neither layer,
    // even though it is genuinely new to this client.
    let mut old_msg = LiveMessage::text(
        "old1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "an old one",
        BASE_TS - 80,
        false,
    );
    old_msg.from_history = true;
    tx.send(BackendEvent::MessageUpsert(old_msg)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(preview_of(&app), "the latest", "a stale message keeps the mirror preview");
    assert_eq!(store_row(&app).preview, "the latest", "and the archive preview");

    // A stale chat upsert's preview is not adopted either.
    tx.send(upsert_with_preview("a stale preview", BASE_TS - 100)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(preview_of(&app), "the latest", "a stale upsert keeps the mirror preview");
    assert_eq!(store_row(&app).preview, "the latest", "and the archive preview");

    // Fresher activity still moves the preview, by
    // message and by chat upsert alike: the guards do
    // not wedge the row.
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "m2",
        CHAT_JID,
        Some("Sender".to_owned()),
        "a newer one",
        BASE_TS + 60,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(preview_of(&app), "a newer one");
    assert_eq!(store_row(&app).preview, "a newer one");
    tx.send(upsert_with_preview("from a fresh upsert", BASE_TS + 120)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(preview_of(&app), "from a fresh upsert");
    assert_eq!(store_row(&app).preview, "from a fresh upsert");
}

/// The batched form of the same rule: a history burst
/// applies several upserts of one chat in a single batch,
/// and the batch flush collapses the queued rows to the
/// last one per chat. When that last row is a stale
/// upsert, its own preview must not reach the archive:
/// the flush resolves the preview from the mirror (as it
/// already does the title) and stamps the row with the
/// chat's current activity stamp, so the archive ends
/// with the preview the mirror shows, in both orders.
#[test]
pub(super) fn batched_stale_upsert_does_not_split_the_preview() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let preview_of = |app: &App| {
        app.chatlist
            .chats
            .iter()
            .find(|c| c.id == jid_id(CHAT_JID))
            .expect("chat exists")
            .preview
            .clone()
    };
    let upsert_with_preview = |preview: &str, timestamp: i64| {
        BackendEvent::ChatUpsert(LiveChat {
            jid: CHAT_JID.to_owned(),
            title: "Sender".to_owned(),
            kind: LiveChatKind::Dm,
            preview: preview.to_owned(),
            preview_sender: None,
            timestamp,
            unread: 0,
            unread_reported: true,
            archived: false,
            locked: false,
            pinned: false,
            ephemeral_secs: 0,
            muted: false,
            mute_until: 0,
            parent_jid: None,
            is_parent: false,
            from_history: true,
        })
    };

    tx.send(upsert_with_preview("P1000", BASE_TS)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(preview_of(&app), "P1000");
    assert_eq!(store_row(&app).preview, "P1000");

    // One batch: a fresh upsert, then a stale one whose
    // stamp still clears the archive's older row. The
    // collapse keeps the stale row; the archive must
    // still end with the fresh preview.
    tx.send(upsert_with_preview("P1100", BASE_TS + 100)).unwrap();
    tx.send(upsert_with_preview("P1050", BASE_TS + 50)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(preview_of(&app), "P1100");
    assert_eq!(
        store_row(&app).preview,
        "P1100",
        "the stale queued row does not cement its preview"
    );

    // One batch: a fresh upsert, then a stale one the
    // archive's stamp gate would reject outright. The
    // fresh preview must still reach the archive.
    tx.send(upsert_with_preview("P1200", BASE_TS + 200)).unwrap();
    tx.send(upsert_with_preview("P900", BASE_TS - 100)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(preview_of(&app), "P1200");
    assert_eq!(
        store_row(&app).preview,
        "P1200",
        "the fresh preview is not lost with its collapsed row"
    );
}

/// The direct-write form of the same rule: the stored
/// row's stamp can lag the session's whenever the
/// mirror preview moved ahead of the stored row, so a
/// stale chat upsert can pass the archive's stamp gate
/// on its own stamp. The protection therefore lives in
/// the merged row itself, before the direct store
/// write: the archive must keep the sent message's
/// preview, not the stale upsert's. (The send below
/// persists its own chat row, so the stored row here
/// carries the sent preview at the session stamp; the
/// merged-row protection is what guarantees the same
/// outcome for any stored row that does lag.)
#[test]
pub(super) fn stale_upsert_cannot_regress_the_archive_preview_behind_a_send() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let preview_of = |app: &App| {
        app.chatlist
            .chats
            .iter()
            .find(|c| c.id == jid_id(CHAT_JID))
            .expect("chat exists")
            .preview
            .clone()
    };
    let upsert = |preview: &str, timestamp: i64| LiveChat {
        jid: CHAT_JID.to_owned(),
        title: "Sender".to_owned(),
        kind: LiveChatKind::Dm,
        preview: preview.to_owned(),
        preview_sender: None,
        timestamp,
        unread: 0,
        unread_reported: true,
        archived: false,
        locked: false,
        pinned: false,
        ephemeral_secs: 0,
        muted: false,
        mute_until: 0,
        parent_jid: None,
        is_parent: false,
        from_history: true,
    };

    tx.send(BackendEvent::ChatUpsert(upsert("P0", BASE_TS))).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(preview_of(&app), "P0");
    assert_eq!(store_row(&app).preview, "P0");

    // The user sends a message: the mirror preview and
    // the activity stamp move, and the send persists
    // its chat row, so the archive carries both.
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "out1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "the sent text",
        BASE_TS + 200,
        true,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(preview_of(&app), "the sent text");
    assert_eq!(
        store_row(&app).preview,
        "the sent text",
        "an outgoing message persists the chat row"
    );

    // A stale upsert, stamped behind the session stamp,
    // applied outside a batch so its merged row is
    // written directly: neither layer may take its
    // preview.
    app.apply_chat_upsert(&upsert("P1", BASE_TS + 100));
    assert_eq!(preview_of(&app), "the sent text", "the mirror keeps the sent preview");
    assert_eq!(
        store_row(&app).preview,
        "the sent text",
        "and the direct write cannot regress the archive"
    );

    // A fresh upsert still lands in both layers.
    tx.send(BackendEvent::ChatUpsert(upsert("P3", BASE_TS + 300))).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(preview_of(&app), "P3");
    assert_eq!(store_row(&app).preview, "P3");
}


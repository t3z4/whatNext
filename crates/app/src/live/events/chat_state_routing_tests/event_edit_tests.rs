// Chat-state routing tests: event edits and poll votes.

/// An event edit of
/// the newest message moves the chat preview, in the
/// mirror and the archive, the way a text edit does (item
/// 23). Rename leg first, then the cancel leg.
#[test]
pub(super) fn an_event_edit_of_the_newest_message_moves_the_preview() {
    const GROUP_JID: &str = "120363001234567922@g.us";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    let mut msg = LiveMessage::text(
        "evt-c20-1",
        GROUP_JID,
        Some("Alice".to_owned()),
        "Sunday hike",
        BASE_TS + 100,
        false,
    );
    msg.sender_jid = Some("6281111111999@s.whatsapp.net".to_owned());
    msg.kind = backend::LiveMessageKind::Event {
        name: "Sunday hike".to_owned(),
        description: String::new(),
        start_time: 1_700_086_400,
        end_time: 0,
        location: "Trailhead".to_owned(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: false,
        canceled: false,
        my_rsvp: None,
        going: 0,
        maybe: 0,
        not_going: 0,
    };
    tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    drain_all(&mut app, &ctx);
    let mirror_preview =
        |app: &App| app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    let archive_preview = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store
            .chats()
            .unwrap()
            .into_iter()
            .find(|c| c.jid == GROUP_JID)
            .expect("the chat reached the archive")
            .preview
    };
    let archived_body = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store
            .messages(GROUP_JID)
            .unwrap()
            .into_iter()
            .find(|(m, _)| m.id == "evt-c20-1")
            .expect("the event reached the archive")
            .0
            .body
    };
    let mirror_event = |app: &App| {
        let mid = message_id(GROUP_JID, "evt-c20-1");
        let entry = app.session.live.as_ref().unwrap().messages.get(&chat_id).unwrap();
        match &entry.iter().find(|(_, m)| m.id == mid).unwrap().1.kind {
            core::model::MessageKind::Event { name, canceled, .. } => (name.clone(), *canceled),
            _ => panic!("not an event"),
        }
    };
    assert_eq!(mirror_preview(&app), "Sunday hike", "control: mirror preview before the edit");
    assert_eq!(archive_preview(&app), "Sunday hike", "control: archive preview before the edit");
    assert_eq!(archived_body(&app), "Sunday hike", "control: archived body before the edit");
    // Rename leg.
    tx.send(BackendEvent::EventEdited {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "evt-c20-1".to_owned(),
        name: "Monday hike".to_owned(),
        description: String::new(),
        start_time: 1_700_086_400,
        end_time: 0,
        location: "Trailhead".to_owned(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: false,
        canceled: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        mirror_event(&app),
        ("Monday hike".to_owned(), false),
        "control: the rename lands on the event itself"
    );
    assert_eq!(mirror_preview(&app), "Monday hike", "mirror preview after the rename");
    assert_eq!(archive_preview(&app), "Monday hike", "archive preview after the rename");
    assert_eq!(archived_body(&app), "Monday hike", "archived body after the rename");
    // Cancel leg: same edit shape, canceled set, name as renamed.
    tx.send(BackendEvent::EventEdited {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "evt-c20-1".to_owned(),
        name: "Monday hike".to_owned(),
        description: String::new(),
        start_time: 1_700_086_400,
        end_time: 0,
        location: "Trailhead".to_owned(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: false,
        canceled: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        mirror_event(&app),
        ("Monday hike".to_owned(), true),
        "control: the cancel lands on the event itself"
    );
    assert_eq!(mirror_preview(&app), "Event canceled", "mirror preview after the cancel");
    assert_eq!(archive_preview(&app), "Event canceled", "archive preview after the cancel");
    assert_eq!(archived_body(&app), "Event canceled", "archived body after the cancel");
}

/// A peer event
/// edit of a chat's newest message, in a chat the mirror
/// holds no row for, delivered through the real event
/// queue (so the batch is active when it applies and the
/// archive write is deferred to the flush), moves the
/// chat preview in the mirror and the archive, the way
/// an unmirrored text edit does. Rename leg
/// first, then the cancel leg.
#[test]
pub(super) fn an_event_edit_beyond_the_mirror_inside_a_batch_moves_the_preview() {
    const A21_JID: &str = "6281200002281@s.whatsapp.net";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(dm_upsert(A21_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(A21_JID);
    assert!(app.chatlist.chats.iter().any(|c| c.id == chat_id), "control: the chat is seeded");
    // Archive only: the event row lives in the store and
    // the store chat row's preview names it; the session
    // mirror holds no message row for this chat (item
    // 50's staging, on this chat's own JID so the shared
    // archive's CHAT_JID rows cannot collide).
    {
        let session = app.session.live.as_ref().unwrap();
        let store = session.store.as_ref().unwrap();
        let mut msg = LiveMessage::text(
            "a21-arch-evt",
            A21_JID,
            Some("Sender".to_owned()),
            "Sunday hike",
            BASE_TS + 100,
            false,
        );
        msg.kind = backend::LiveMessageKind::Event {
            name: "Sunday hike".to_owned(),
            description: String::new(),
            start_time: 1_700_086_400,
            end_time: 0,
            location: "Trailhead".to_owned(),
            join_link: String::new(),
            scheduled_call: false,
            extra_guests: false,
            canceled: false,
            my_rsvp: None,
            going: 0,
            maybe: 0,
            not_going: 0,
        };
        store.upsert_message(&msg, 0).unwrap();
        let mut row = store
            .chats()
            .unwrap()
            .into_iter()
            .find(|c| c.jid == A21_JID)
            .expect("the chat reached the archive");
        row.preview = "Sunday hike".to_string();
        store.upsert_chat(&row).unwrap();
    }
    app.chatlist.chats.iter_mut().find(|c| c.id == chat_id).unwrap().preview =
        "Sunday hike".to_string();
    let mirror_preview =
        |app: &App| app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    let archive_preview = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store
            .chats()
            .unwrap()
            .into_iter()
            .find(|c| c.jid == A21_JID)
            .expect("the chat reached the archive")
            .preview
    };
    let archived_body = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store
            .messages(A21_JID)
            .unwrap()
            .into_iter()
            .find(|(m, _)| m.id == "a21-arch-evt")
            .expect("the event reached the archive")
            .0
            .body
    };
    assert!(
        app.session
            .live
            .as_ref()
            .unwrap()
            .messages
            .get(&chat_id)
            .is_none_or(|msgs| msgs.is_empty()),
        "control: the mirror holds no row for this chat"
    );
    assert_eq!(archived_body(&app), "Sunday hike", "control: archived body before the edit");
    assert_eq!(mirror_preview(&app), "Sunday hike", "control: mirror preview before the edit");
    assert_eq!(archive_preview(&app), "Sunday hike", "control: archive preview before the edit");
    // Rename leg, delivered through tx + drain_all: the
    // edit applies inside poll_backend's drain with the
    // event batch active, and the batch flush (including
    // the deferred archive write) runs to completion.
    tx.send(BackendEvent::EventEdited {
        chat_jid: A21_JID.to_owned(),
        message_id: "a21-arch-evt".to_owned(),
        name: "Monday hike".to_owned(),
        description: String::new(),
        start_time: 1_700_086_400,
        end_time: 0,
        location: "Trailhead".to_owned(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: false,
        canceled: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        archived_body(&app),
        "Monday hike",
        "control: the deferred archive write landed at flush"
    );
    assert_eq!(mirror_preview(&app), "Monday hike", "mirror preview after the rename");
    assert_eq!(archive_preview(&app), "Monday hike", "archive preview after the rename");
    // Cancel leg: same delivery, canceled set.
    tx.send(BackendEvent::EventEdited {
        chat_jid: A21_JID.to_owned(),
        message_id: "a21-arch-evt".to_owned(),
        name: "Monday hike".to_owned(),
        description: String::new(),
        start_time: 1_700_086_400,
        end_time: 0,
        location: "Trailhead".to_owned(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: false,
        canceled: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        archived_body(&app),
        "Event canceled",
        "control: the deferred cancel write landed at flush"
    );
    assert_eq!(mirror_preview(&app), "Event canceled", "mirror preview after the cancel");
    assert_eq!(archive_preview(&app), "Event canceled", "archive preview after the cancel");
}

/// The fix refreshes an
/// edited event's chat preview from the archive in
/// finish_event_batch's DeferredWrites step only if the
/// session mirror holds no row at all for the chat at
/// flush time. An older MessageUpsert for the same chat
/// in the same batch puts a row in the mirror before the
/// flush, so the owed refresh is cancelled and both the
/// mirror preview and the archived chat-row preview keep
/// the older message's text, even though the archive's
/// newest message is the edited event.
#[test]
pub(super) fn an_event_edit_followed_in_the_same_batch_by_an_older_upsert_keeps_the_edited_preview()
{
    const A22_JID: &str = "6281200002282@s.whatsapp.net";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(dm_upsert(A22_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(A22_JID);
    assert!(app.chatlist.chats.iter().any(|c| c.id == chat_id), "control: the chat is seeded");
    // Archive only: the event row lives in the store and
    // the store chat row's preview names it; the session
    // mirror holds no message row for this chat (item
    // 50's staging, on this chat's own JID so the shared
    // archive's CHAT_JID rows cannot collide).
    {
        let session = app.session.live.as_ref().unwrap();
        let store = session.store.as_ref().unwrap();
        let mut msg = LiveMessage::text(
            "a22-arch-evt",
            A22_JID,
            Some("Sender".to_owned()),
            "Sunday hike",
            BASE_TS + 100,
            false,
        );
        msg.kind = backend::LiveMessageKind::Event {
            name: "Sunday hike".to_owned(),
            description: String::new(),
            start_time: 1_700_086_400,
            end_time: 0,
            location: "Trailhead".to_owned(),
            join_link: String::new(),
            scheduled_call: false,
            extra_guests: false,
            canceled: false,
            my_rsvp: None,
            going: 0,
            maybe: 0,
            not_going: 0,
        };
        store.upsert_message(&msg, 0).unwrap();
        let mut row = store
            .chats()
            .unwrap()
            .into_iter()
            .find(|c| c.jid == A22_JID)
            .expect("the chat reached the archive");
        row.preview = "Sunday hike".to_string();
        store.upsert_chat(&row).unwrap();
    }
    app.chatlist.chats.iter_mut().find(|c| c.id == chat_id).unwrap().preview =
        "Sunday hike".to_string();
    let mirror_preview =
        |app: &App| app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    let archive_preview = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store
            .chats()
            .unwrap()
            .into_iter()
            .find(|c| c.jid == A22_JID)
            .expect("the chat reached the archive")
            .preview
    };
    let archived_body = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store
            .messages(A22_JID)
            .unwrap()
            .into_iter()
            .find(|(m, _)| m.id == "a22-arch-evt")
            .expect("the event reached the archive")
            .0
            .body
    };
    assert!(
        app.session
            .live
            .as_ref()
            .unwrap()
            .messages
            .get(&chat_id)
            .is_none_or(|msgs| msgs.is_empty()),
        "control: the mirror holds no row for this chat"
    );
    assert_eq!(archived_body(&app), "Sunday hike", "control: archived body before the edit");
    assert_eq!(mirror_preview(&app), "Sunday hike", "control: mirror preview before the edit");
    assert_eq!(archive_preview(&app), "Sunday hike", "control: archive preview before the edit");
    // Both events are queued before one drain: the rename
    // applies first inside the batch, then the older
    // upsert lands a row for this chat in the mirror
    // before the batch flush evaluates the owed refresh.
    tx.send(BackendEvent::EventEdited {
        chat_jid: A22_JID.to_owned(),
        message_id: "a22-arch-evt".to_owned(),
        name: "Monday hike".to_owned(),
        description: String::new(),
        start_time: 1_700_086_400,
        end_time: 0,
        location: "Trailhead".to_owned(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: false,
        canceled: false,
    })
    .unwrap();
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "a22-older-note",
        A22_JID,
        Some("Sender".to_owned()),
        "older note",
        BASE_TS + 50,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        archived_body(&app),
        "Monday hike",
        "control: the deferred archive write landed at flush"
    );
    assert_eq!(mirror_preview(&app), "Monday hike", "mirror preview after the rename");
    assert_eq!(archive_preview(&app), "Monday hike", "archive preview after the rename");
}

/// The flush gate is
/// defeated when the edited message itself enters the
/// mirror between apply and flush, because a same-batch
/// pre-edit upsert of that message makes it mirrored at
/// flush time even though it never received the edit
/// merge at apply time.
#[test]
pub(super) fn an_event_edit_followed_in_the_same_batch_by_an_upsert_of_the_edited_message_keeps_the_edited_preview(
) {
    const A22_JID: &str = "6281200002282@s.whatsapp.net";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(dm_upsert(A22_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(A22_JID);
    assert!(app.chatlist.chats.iter().any(|c| c.id == chat_id), "control: the chat is seeded");
    {
        let session = app.session.live.as_ref().unwrap();
        let store = session.store.as_ref().unwrap();
        let mut msg = LiveMessage::text(
            "a22-arch-evt",
            A22_JID,
            Some("Sender".to_owned()),
            "Sunday hike",
            BASE_TS + 100,
            false,
        );
        msg.kind = backend::LiveMessageKind::Event {
            name: "Sunday hike".to_owned(),
            description: String::new(),
            start_time: 1_700_086_400,
            end_time: 0,
            location: "Trailhead".to_owned(),
            join_link: String::new(),
            scheduled_call: false,
            extra_guests: false,
            canceled: false,
            my_rsvp: None,
            going: 0,
            maybe: 0,
            not_going: 0,
        };
        store.upsert_message(&msg, 0).unwrap();
        let mut row = store
            .chats()
            .unwrap()
            .into_iter()
            .find(|c| c.jid == A22_JID)
            .expect("the chat reached the archive");
        row.preview = "Sunday hike".to_string();
        store.upsert_chat(&row).unwrap();
    }
    app.chatlist.chats.iter_mut().find(|c| c.id == chat_id).unwrap().preview =
        "Sunday hike".to_string();
    let mirror_preview =
        |app: &App| app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    let archive_preview = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store
            .chats()
            .unwrap()
            .into_iter()
            .find(|c| c.jid == A22_JID)
            .expect("the chat reached the archive")
            .preview
    };
    let archived_body = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store
            .messages(A22_JID)
            .unwrap()
            .into_iter()
            .find(|(m, _)| m.id == "a22-arch-evt")
            .expect("the event reached the archive")
            .0
            .body
    };
    assert!(
        app.session
            .live
            .as_ref()
            .unwrap()
            .messages
            .get(&chat_id)
            .is_none_or(|msgs| msgs.is_empty()),
        "control: the mirror holds no row for this chat"
    );
    assert_eq!(archived_body(&app), "Sunday hike", "control: archived body before the edit");
    assert_eq!(mirror_preview(&app), "Sunday hike", "control: mirror preview before the edit");
    assert_eq!(archive_preview(&app), "Sunday hike", "control: archive preview before the edit");
    tx.send(BackendEvent::EventEdited {
        chat_jid: A22_JID.to_owned(),
        message_id: "a22-arch-evt".to_owned(),
        name: "Monday hike".to_owned(),
        description: String::new(),
        start_time: 1_700_086_400,
        end_time: 0,
        location: "Trailhead".to_owned(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: false,
        canceled: false,
    })
    .unwrap();
    let mut pre_edit = LiveMessage::text(
        "a22-arch-evt",
        A22_JID,
        Some("Sender".to_owned()),
        "Sunday hike",
        BASE_TS + 100,
        false,
    );
    pre_edit.kind = backend::LiveMessageKind::Event {
        name: "Sunday hike".to_owned(),
        description: String::new(),
        start_time: 1_700_086_400,
        end_time: 0,
        location: "Trailhead".to_owned(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: false,
        canceled: false,
        my_rsvp: None,
        going: 0,
        maybe: 0,
        not_going: 0,
    };
    tx.send(BackendEvent::MessageUpsert(pre_edit)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        archived_body(&app),
        "Monday hike",
        "control: the deferred archive write landed at flush"
    );
    assert_eq!(mirror_preview(&app), "Monday hike", "mirror preview after the rename");
    assert_eq!(archive_preview(&app), "Monday hike", "archive preview after the rename");
}

/// A text edit of an archive-only
/// newest message, followed in the same batch by an
/// older upsert, must keep the edited text as the chat
/// preview in the mirror and the archive.
#[test]
pub(super) fn a_text_edit_of_an_unmirrored_newest_message_restores_the_preview_after_an_older_upsert(
) {
    const C23_JID: &str = "6281200002301@s.whatsapp.net";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(dm_upsert(C23_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(C23_JID);
    assert!(app.chatlist.chats.iter().any(|c| c.id == chat_id), "control: the chat is seeded");
    {
        let session = app.session.live.as_ref().unwrap();
        let store = session.store.as_ref().unwrap();
        let msg = LiveMessage::text(
            "c23-arch-msg",
            C23_JID,
            Some("Sender".to_owned()),
            "pre edit",
            BASE_TS + 100,
            false,
        );
        store.upsert_message(&msg, 0).unwrap();
        let mut row = store
            .chats()
            .unwrap()
            .into_iter()
            .find(|c| c.jid == C23_JID)
            .expect("the chat reached the archive");
        row.preview = "pre edit".to_string();
        store.upsert_chat(&row).unwrap();
    }
    app.chatlist.chats.iter_mut().find(|c| c.id == chat_id).unwrap().preview =
        "pre edit".to_string();
    let mirror_preview =
        |app: &App| app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    let archive_preview = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store
            .chats()
            .unwrap()
            .into_iter()
            .find(|c| c.jid == C23_JID)
            .expect("the chat reached the archive")
            .preview
    };
    let archived_body = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store
            .messages(C23_JID)
            .unwrap()
            .into_iter()
            .find(|(m, _)| m.id == "c23-arch-msg")
            .expect("the message reached the archive")
            .0
            .body
    };
    assert!(
        app.session
            .live
            .as_ref()
            .unwrap()
            .messages
            .get(&chat_id)
            .is_none_or(|msgs| msgs.is_empty()),
        "control: the mirror holds no row for this chat"
    );
    assert_eq!(archived_body(&app), "pre edit", "control: archived body before the edit");
    assert_eq!(mirror_preview(&app), "pre edit", "control: mirror preview before the edit");
    assert_eq!(archive_preview(&app), "pre edit", "control: archive preview before the edit");
    tx.send(BackendEvent::MessageEdited {
        chat_jid: C23_JID.to_owned(),
        message_id: "c23-arch-msg".to_owned(),
        new_body: "post edit".to_owned(),
    })
    .unwrap();
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "c23-older-note",
        C23_JID,
        Some("Sender".to_owned()),
        "older note",
        BASE_TS + 50,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(archived_body(&app), "post edit", "control: the archive body takes the edit");
    assert_eq!(mirror_preview(&app), "post edit", "mirror preview after the edit and older upsert");
    assert_eq!(
        archive_preview(&app),
        "post edit",
        "archive preview after the edit and older upsert"
    );
}

/// A lone older upsert must not steal
/// the preview from an archive-only newer message.
#[test]
pub(super) fn a_lone_older_upsert_keeps_the_archive_only_newer_preview() {
    const C23B_JID: &str = "6281200002302@s.whatsapp.net";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(dm_upsert(C23B_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(C23B_JID);
    assert!(app.chatlist.chats.iter().any(|c| c.id == chat_id), "control: the chat is seeded");
    {
        let session = app.session.live.as_ref().unwrap();
        let store = session.store.as_ref().unwrap();
        let msg = LiveMessage::text(
            "c23-arch-msg",
            C23B_JID,
            Some("Sender".to_owned()),
            "pre edit",
            BASE_TS + 100,
            false,
        );
        store.upsert_message(&msg, 0).unwrap();
        let mut row = store
            .chats()
            .unwrap()
            .into_iter()
            .find(|c| c.jid == C23B_JID)
            .expect("the chat reached the archive");
        row.preview = "pre edit".to_string();
        store.upsert_chat(&row).unwrap();
    }
    app.chatlist.chats.iter_mut().find(|c| c.id == chat_id).unwrap().preview =
        "pre edit".to_string();
    let mirror_preview =
        |app: &App| app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    let archive_preview = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store
            .chats()
            .unwrap()
            .into_iter()
            .find(|c| c.jid == C23B_JID)
            .expect("the chat reached the archive")
            .preview
    };
    assert!(
        app.session
            .live
            .as_ref()
            .unwrap()
            .messages
            .get(&chat_id)
            .is_none_or(|msgs| msgs.is_empty()),
        "control: the mirror holds no row for this chat"
    );
    assert_eq!(mirror_preview(&app), "pre edit", "control: mirror preview before the upsert");
    assert_eq!(archive_preview(&app), "pre edit", "control: archive preview before the upsert");
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "c23-older-note",
        C23B_JID,
        Some("Sender".to_owned()),
        "older note",
        BASE_TS + 50,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(mirror_preview(&app), "pre edit", "mirror preview after the lone older upsert");
    assert_eq!(archive_preview(&app), "pre edit", "archive preview after the lone older upsert");
}

/// Two event edits in flight.
/// Edit 1 renames my event Alpha -> Bravo and edit 2
/// renames it Bravo -> Charlie before edit 1 confirms.
/// The EventEdited that confirms edit 1 must leave edit
/// 2's rollback snapshot (the Bravo kind) parked, so the
/// EventEditFailed that answers edit 2 rolls the event
/// back to Bravo in the conversation, the mirror and the
/// archive instead of leaving Charlie standing.
#[test]
pub(super) fn a_second_event_edit_whose_predecessor_confirmed_keeps_its_rollback() {
    const A21_GROUP_JID: &str = "120363001234567921@g.us";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, A21_GROUP_JID);
    let mut msg = LiveMessage::text(
        "a21-evt-1",
        A21_GROUP_JID,
        Some("Alice".to_owned()),
        "Alpha hike",
        BASE_TS + 100,
        true,
    );
    msg.sender_jid = Some("6281111111999@s.whatsapp.net".to_owned());
    msg.kind = backend::LiveMessageKind::Event {
        name: "Alpha hike".to_owned(),
        description: String::new(),
        start_time: 1_700_086_400,
        end_time: 0,
        location: "Trailhead".to_owned(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: false,
        canceled: false,
        my_rsvp: None,
        going: 0,
        maybe: 0,
        not_going: 0,
    };
    tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = chat_id;
    app.sync_conversation();
    let mid = message_id(A21_GROUP_JID, "a21-evt-1");
    assert_eq!(
        app.conversation.conversation.len(),
        1,
        "control: the event is open in the conversation"
    );
    let event_name = |kind: &core::model::MessageKind| -> String {
        match kind {
            core::model::MessageKind::Event { name, .. } => name.clone(),
            _ => panic!("not an event"),
        }
    };
    let view_event = |app: &App| {
        let m = app.conversation.conversation.iter().find(|m| m.id == mid).unwrap();
        (event_name(&m.kind), m.body.clone())
    };
    let mirror_event = |app: &App| {
        let entry = app.session.live.as_ref().unwrap().messages.get(&chat_id).unwrap();
        let m = &entry.iter().find(|(_, m)| m.id == mid).unwrap().1;
        (event_name(&m.kind), m.body.clone())
    };
    let archived_body = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store
            .messages(A21_GROUP_JID)
            .unwrap()
            .into_iter()
            .find(|(m, _)| m.id == "a21-evt-1")
            .expect("the event reached the archive")
            .0
            .body
    };
    assert_eq!(
        view_event(&app),
        ("Alpha hike".to_owned(), "Alpha hike".to_owned()),
        "control: the conversation holds the event before the edits"
    );
    assert_eq!(archived_body(&app), "Alpha hike", "control: archived body before the edits");
    // Edit 1 and edit 2, both through the edit form's
    // product path (open_event_edit + submit_event_edit,
    // the callers of apply_event_fields), with no backend
    // answer in between.
    app.open_event_edit(mid);
    app.conversation.event_edit_draft.as_mut().unwrap().2.name = "Bravo hike".to_owned();
    app.submit_event_edit();
    app.open_event_edit(mid);
    app.conversation.event_edit_draft.as_mut().unwrap().2.name = "Charlie hike".to_owned();
    app.submit_event_edit();
    assert_eq!(
        view_event(&app),
        ("Charlie hike".to_owned(), "Charlie hike".to_owned()),
        "control: both optimistic edits applied in the view"
    );
    assert_eq!(
        mirror_event(&app),
        ("Charlie hike".to_owned(), "Charlie hike".to_owned()),
        "control: both optimistic edits applied in the mirror"
    );
    assert_eq!(archived_body(&app), "Charlie hike", "control: both edits reached the archive");
    assert_eq!(
        app.conversation
            .pending_event_edits
            .get(&mid)
            .and_then(|queue| queue.front())
            .map(&event_name),
        Some("Alpha hike".to_owned()),
        "control: the parked snapshot is the first edit's Alpha kind, in the shared slot"
    );
    // Edit 1 confirms, carrying edit 1's fields.
    tx.send(BackendEvent::EventEdited {
        chat_jid: A21_GROUP_JID.to_owned(),
        message_id: "a21-evt-1".to_owned(),
        name: "Bravo hike".to_owned(),
        description: String::new(),
        start_time: 1_700_086_400,
        end_time: 0,
        location: "Trailhead".to_owned(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: false,
        canceled: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.conversation
            .pending_event_edits
            .get(&mid)
            .and_then(|queue| queue.front())
            .map(event_name),
        Some("Bravo hike".to_owned()),
        "the second edit's rollback snapshot survives the first edit's confirmation"
    );
    // Edit 2 is refused: its failure must roll back to
    // the confirmed Bravo state, not leave Charlie.
    tx.send(BackendEvent::EventEditFailed {
        chat_jid: A21_GROUP_JID.to_owned(),
        message_id: "a21-evt-1".to_owned(),
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        view_event(&app),
        ("Bravo hike".to_owned(), "Bravo hike".to_owned()),
        "the failed second edit rolls the view back to the confirmed name"
    );
    assert_eq!(
        mirror_event(&app),
        ("Bravo hike".to_owned(), "Bravo hike".to_owned()),
        "the failed second edit rolls the mirror back to the confirmed name"
    );
    assert_eq!(
        archived_body(&app),
        "Bravo hike",
        "the failed second edit rolls the archive back to the confirmed name"
    );
}

/// The event-edit rollback queue is
/// session-scoped state, so an edit dispatched in a
/// session that ends before its outcome arrives must
/// not ride into the next session. On this tree
/// pending_event_edits survives end_live_session, which
/// clears the group-info queue and the member-label
/// Moving an event to another date moves its end with
/// it: the original end instant is retained only while
/// the draft still names the original date, so a
/// date-only edit can never apply an end that lands
/// before the new start.
#[test]
pub(super) fn an_event_edit_that_moves_the_date_moves_the_end_with_it() {
    const A23_GROUP_JID: &str = "120363001234567923@g.us";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, A23_GROUP_JID);
    let start = crate::live::unix_from_local_wall(
        core::rich::parse_event_datetime("2026-11-15", "10:00").unwrap(),
    );
    let mut msg = LiveMessage::text(
        "a23-evt-1",
        A23_GROUP_JID,
        Some("Alice".to_owned()),
        "Alpha hike",
        BASE_TS + 100,
        true,
    );
    msg.sender_jid = Some("6281111111999@s.whatsapp.net".to_owned());
    msg.kind = backend::LiveMessageKind::Event {
        name: "Alpha hike".to_owned(),
        description: String::new(),
        start_time: start,
        end_time: start + 3_600,
        location: "Trailhead".to_owned(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: false,
        canceled: false,
        my_rsvp: None,
        going: 0,
        maybe: 0,
        not_going: 0,
    };
    tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = chat_id;
    app.sync_conversation();
    let mid = message_id(A23_GROUP_JID, "a23-evt-1");
    app.open_event_edit(mid);
    {
        let draft = &app.conversation.event_edit_draft.as_ref().unwrap().2;
        assert_eq!(draft.date, "2026-11-15", "control: the form opens on the event's date");
        assert_eq!(draft.end_time, "11:00", "control: the same-day end is pre-filled");
    }
    app.conversation.event_edit_draft.as_mut().unwrap().2.date = "2026-11-16".to_owned();
    app.submit_event_edit();
    assert!(app.conversation.event_edit_draft.is_none(), "the edit applies, it is not rejected");
    let m = app.conversation.conversation.iter().find(|m| m.id == mid).unwrap();
    match &m.kind {
        core::model::MessageKind::Event { start_time, end_time, .. } => {
            let want_start = crate::live::unix_from_local_wall(
                core::rich::parse_event_datetime("2026-11-16", "10:00").unwrap(),
            );
            assert_eq!(*start_time, want_start, "the start moved to the new date");
            assert_eq!(
                *end_time,
                want_start + 3_600,
                "the end moved with it, one hour after the new start"
            );
        }
        _ => panic!("not an event"),
    }
}

/// pending flag but not this queue, and
/// message ids are deterministic hashes of the chat JID
/// and the protocol id, so session 2's re-seeded event
/// keys the same mid: its Bravo -> Charlie edit queues
/// behind the stale Alpha snapshot, and the
/// EventEditFailed that answers it pops the front and
/// writes Alpha into the view, the mirror and the
/// archive, reverting the confirmed Bravo event.
#[test]
pub(super) fn an_event_edit_snapshot_from_an_ended_session_cannot_roll_back_the_next_session() {
    const GROUP_JID: &str = "120363001234567922@g.us";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    // The event seed, exactly as the test
    // builds it; session 2 re-seeds the same event under
    // the same protocol id at its confirmed name.
    let seed_event = |tx: &std::sync::mpsc::Sender<BackendEvent>, name: &str| {
        let mut msg = LiveMessage::text(
            "a22-evt-1",
            GROUP_JID,
            Some("Alice".to_owned()),
            name,
            BASE_TS + 100,
            true,
        );
        msg.sender_jid = Some("6281111111999@s.whatsapp.net".to_owned());
        msg.kind = backend::LiveMessageKind::Event {
            name: name.to_owned(),
            description: String::new(),
            start_time: 1_700_086_400,
            end_time: 0,
            location: "Trailhead".to_owned(),
            join_link: String::new(),
            scheduled_call: false,
            extra_guests: false,
            canceled: false,
            my_rsvp: None,
            going: 0,
            maybe: 0,
            not_going: 0,
        };
        tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    };
    seed_event(&tx, "Alpha hike");
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = chat_id;
    app.sync_conversation();
    let mid = message_id(GROUP_JID, "a22-evt-1");
    let event_name = |kind: &core::model::MessageKind| -> String {
        match kind {
            core::model::MessageKind::Event { name, .. } => name.clone(),
            _ => panic!("not an event"),
        }
    };
    let view_event = |app: &App| {
        let m = app.conversation.conversation.iter().find(|m| m.id == mid).unwrap();
        (event_name(&m.kind), m.body.clone())
    };
    let mirror_event = |app: &App| {
        let entry = app.session.live.as_ref().unwrap().messages.get(&chat_id).unwrap();
        let m = &entry.iter().find(|(_, m)| m.id == mid).unwrap().1;
        (event_name(&m.kind), m.body.clone())
    };
    let archived_body = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store
            .messages(GROUP_JID)
            .unwrap()
            .into_iter()
            .find(|(m, _)| m.id == "a22-evt-1")
            .expect("the event reached the archive")
            .0
            .body
    };
    assert_eq!(
        view_event(&app),
        ("Alpha hike".to_owned(), "Alpha hike".to_owned()),
        "control: the conversation holds the event before the edit"
    );
    assert_eq!(archived_body(&app), "Alpha hike", "control: archived body before the edit");
    // Session 1: the Alpha -> Bravo edit leaves through
    // the edit form's product path; no outcome ever
    // arrives for it.
    app.open_event_edit(mid);
    app.conversation.event_edit_draft.as_mut().unwrap().2.name = "Bravo hike".to_owned();
    app.submit_event_edit();
    let left = std::iter::from_fn(|| cmd_rx.try_recv().ok()).find_map(|command| match command {
        BackendCommand::EditEvent { name, .. } => Some(name),
        _ => None,
    });
    assert_eq!(left, Some("Bravo hike".to_owned()), "control: the session 1 edit left");
    assert_eq!(
        app.conversation.pending_event_edits.get(&mid).map(|queue| queue.len()),
        Some(1),
        "control: exactly one rollback snapshot is queued for the event"
    );
    assert_eq!(
        app.conversation
            .pending_event_edits
            .get(&mid)
            .and_then(|queue| queue.front())
            .map(&event_name),
        Some("Alpha hike".to_owned()),
        "control: the queued snapshot is the Alpha kind"
    );
    // The session ends with the edit unsettled: its
    // event channel drops with the session, so no outcome
    // for the Alpha -> Bravo edit can ever be applied.
    app.end_live_session();
    assert!(app.session.live.is_none(), "control: the session is gone");
    // Session 2 in the same app run: a fresh harness
    // session on the same app (the rollback queue lives
    // on the app, not the session), the group and the
    // event re-seeded under their deterministic ids, the
    // event at its confirmed "Bravo hike" state.
    let (mut app2, tx2, _ctx2, cmd_rx2, _data_dir_guard) = live_app();
    app.session.live = app2.session.live.take();
    let chat_id2 = seed_group_chat_c18(&mut app, &tx2, &ctx, GROUP_JID);
    assert_eq!(chat_id2, chat_id, "control: the re-seeded group keeps its chat id");
    seed_event(&tx2, "Bravo hike");
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = chat_id;
    app.sync_conversation();
    assert_eq!(
        view_event(&app),
        ("Bravo hike".to_owned(), "Bravo hike".to_owned()),
        "control: the re-seeded event stands at its confirmed name"
    );
    assert_eq!(archived_body(&app), "Bravo hike", "control: archived body after the re-seed");
    // Session 2 edits the confirmed event Bravo ->
    // Charlie, again through the product path.
    app.open_event_edit(mid);
    app.conversation.event_edit_draft.as_mut().unwrap().2.name = "Charlie hike".to_owned();
    app.submit_event_edit();
    let left = std::iter::from_fn(|| cmd_rx2.try_recv().ok()).find_map(|command| match command {
        BackendCommand::EditEvent { name, .. } => Some(name),
        _ => None,
    });
    assert_eq!(left, Some("Charlie hike".to_owned()), "control: the session 2 edit left");
    assert_eq!(
        view_event(&app),
        ("Charlie hike".to_owned(), "Charlie hike".to_owned()),
        "control: the session 2 edit applied in the view"
    );
    // The session 2 edit is refused: its failure must
    // roll back to the confirmed Bravo state.
    tx2.send(BackendEvent::EventEditFailed {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "a22-evt-1".to_owned(),
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    // Discriminating asserts: nothing from the ended
    // session survives into this one, so the failure
    // spends the session 2 edit's own Bravo snapshot.
    assert_eq!(
        view_event(&app),
        ("Bravo hike".to_owned(), "Bravo hike".to_owned()),
        "the failed session 2 edit rolls the view back to the confirmed name"
    );
    assert_eq!(
        mirror_event(&app),
        ("Bravo hike".to_owned(), "Bravo hike".to_owned()),
        "the failed session 2 edit rolls the mirror back to the confirmed name"
    );
    assert_eq!(
        archived_body(&app),
        "Bravo hike",
        "the failed session 2 edit rolls the archive back to the confirmed name"
    );
    assert!(
        !app.conversation.pending_event_edits.contains_key(&mid),
        "the failure settles the session 2 edit's own snapshot, leaving nothing queued"
    );
}

/// The
/// event-edit rollback queue is run-scoped state, so an
/// edit dispatched in a run that crashes before its
/// outcome arrives must not ride into the restarted run.
/// On this tree pending_event_edits survives the Crashed
/// arm, and message ids are deterministic hashes of the
/// chat JID and the protocol id, so the restarted run's
/// event keys the same mid: its Bravo -> Charlie edit
/// queues behind the stale Alpha snapshot, and the
/// EventEditFailed that answers it pops the front and
/// writes Alpha into the view, the mirror and the
/// archive, reverting the confirmed Bravo event.
#[test]
pub(super) fn an_event_edit_snapshot_from_a_crashed_run_cannot_roll_back_the_restarted_run() {
    const GROUP_JID: &str = "120363001234567922@g.us";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    // The event seed, exactly as the test
    // builds it.
    let seed_event = |tx: &std::sync::mpsc::Sender<BackendEvent>, name: &str| {
        let mut msg = LiveMessage::text(
            "a22-evt-1",
            GROUP_JID,
            Some("Alice".to_owned()),
            name,
            BASE_TS + 100,
            true,
        );
        msg.sender_jid = Some("6281111111999@s.whatsapp.net".to_owned());
        msg.kind = backend::LiveMessageKind::Event {
            name: name.to_owned(),
            description: String::new(),
            start_time: 1_700_086_400,
            end_time: 0,
            location: "Trailhead".to_owned(),
            join_link: String::new(),
            scheduled_call: false,
            extra_guests: false,
            canceled: false,
            my_rsvp: None,
            going: 0,
            maybe: 0,
            not_going: 0,
        };
        tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    };
    seed_event(&tx, "Alpha hike");
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = chat_id;
    app.sync_conversation();
    let mid = message_id(GROUP_JID, "a22-evt-1");
    let event_name = |kind: &core::model::MessageKind| -> String {
        match kind {
            core::model::MessageKind::Event { name, .. } => name.clone(),
            _ => panic!("not an event"),
        }
    };
    let view_event = |app: &App| {
        let m = app.conversation.conversation.iter().find(|m| m.id == mid).unwrap();
        (event_name(&m.kind), m.body.clone())
    };
    let mirror_event = |app: &App| {
        let entry = app.session.live.as_ref().unwrap().messages.get(&chat_id).unwrap();
        let m = &entry.iter().find(|(_, m)| m.id == mid).unwrap().1;
        (event_name(&m.kind), m.body.clone())
    };
    let archived_body = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store
            .messages(GROUP_JID)
            .unwrap()
            .into_iter()
            .find(|(m, _)| m.id == "a22-evt-1")
            .expect("the event reached the archive")
            .0
            .body
    };
    assert_eq!(
        view_event(&app),
        ("Alpha hike".to_owned(), "Alpha hike".to_owned()),
        "control: the conversation holds the event before the edit"
    );
    assert_eq!(archived_body(&app), "Alpha hike", "control: archived body before the edit");
    // Run 1: the Alpha -> Bravo edit leaves through
    // the edit form's product path; no outcome ever
    // arrives for it.
    app.open_event_edit(mid);
    app.conversation.event_edit_draft.as_mut().unwrap().2.name = "Bravo hike".to_owned();
    app.submit_event_edit();
    let left = std::iter::from_fn(|| cmd_rx.try_recv().ok()).find_map(|command| match command {
        BackendCommand::EditEvent { name, .. } => Some(name),
        _ => None,
    });
    assert_eq!(left, Some("Bravo hike".to_owned()), "control: the run 1 edit left");
    assert_eq!(
        app.conversation.pending_event_edits.get(&mid).map(|queue| queue.len()),
        Some(1),
        "control: exactly one rollback snapshot is queued for the event"
    );
    assert_eq!(
        app.conversation
            .pending_event_edits
            .get(&mid)
            .and_then(|queue| queue.front())
            .map(&event_name),
        Some("Alpha hike".to_owned()),
        "control: the queued snapshot is the Alpha kind"
    );
    // The backend crashes and restarts on the same
    // session object: the dead run's outcome for the
    // Alpha -> Bravo edit can never be applied.
    tx.send(BackendEvent::Crashed { summary: "worker died".to_owned(), restarted: true }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.session.live.is_some(), "control: the session survives the crash restart");
    // Discriminating assert: the snapshot queue is gone
    // at the crash boundary, not spent by the restarted
    // run.
    assert!(
        app.conversation.pending_event_edits.is_empty(),
        "the crashed run's event-edit snapshot is gone at the crash boundary"
    );
    // The restarted run on the same session object: the
    // event stands at its Bravo state from the run 1
    // edit, and the restarted run edits it Bravo ->
    // Charlie, again through the product path.
    assert_eq!(
        view_event(&app),
        ("Bravo hike".to_owned(), "Bravo hike".to_owned()),
        "control: the event stands at the Bravo name in the restarted run"
    );
    app.open_event_edit(mid);
    app.conversation.event_edit_draft.as_mut().unwrap().2.name = "Charlie hike".to_owned();
    app.submit_event_edit();
    let left = std::iter::from_fn(|| cmd_rx.try_recv().ok()).find_map(|command| match command {
        BackendCommand::EditEvent { name, .. } => Some(name),
        _ => None,
    });
    assert_eq!(left, Some("Charlie hike".to_owned()), "control: the restarted run edit left");
    assert_eq!(
        view_event(&app),
        ("Charlie hike".to_owned(), "Charlie hike".to_owned()),
        "control: the restarted run edit applied in the view"
    );
    // The restarted run's edit is refused: its failure
    // must roll back to the Bravo state.
    tx.send(BackendEvent::EventEditFailed {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "a22-evt-1".to_owned(),
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    // Discriminating asserts: nothing from the crashed
    // run survives into this one, so the failure spends
    // the restarted run edit's own Bravo snapshot.
    assert_eq!(
        view_event(&app),
        ("Bravo hike".to_owned(), "Bravo hike".to_owned()),
        "the failed restarted run edit rolls the view back to the Bravo name"
    );
    assert_eq!(
        mirror_event(&app),
        ("Bravo hike".to_owned(), "Bravo hike".to_owned()),
        "the failed restarted run edit rolls the mirror back to the Bravo name"
    );
    assert_eq!(
        archived_body(&app),
        "Bravo hike",
        "the failed restarted run edit rolls the archive back to the Bravo name"
    );
    assert!(
        !app.conversation.pending_event_edits.contains_key(&mid),
        "the failure settles the restarted run edit's own snapshot, leaving nothing queued"
    );
}

/// The
/// poll vote rollback snapshot in `pending_poll_votes`
/// is session-scoped state, because it is consumed only
/// by the ended session's PollVoteFailed outcome, so a
/// snapshot filed in a session that ends must not ride
/// into the next session. On this tree the snapshot
/// survives end_live_session: session 2 re-seeds the
/// poll at the optimistic session 1 selection, its own
/// vote change keeps the stale snapshot via `or_insert`,
/// and its PollVoteFailed then rolls the ballot back to
/// the ended session's selection in the mirror and the
/// archive instead of session 2's own pre-vote state.
#[test]
pub(super) fn a_poll_vote_snapshot_from_an_ended_session_cannot_roll_back_the_next_session() {
    const GROUP_JID: &str = "120363001234567923@g.us";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    // The poll seed: three options, the counts carrying
    // exactly my seeded ballot; session 2 re-seeds the
    // same poll under the same protocol id at its new
    // confirmed selection.
    let seed_poll = |tx: &std::sync::mpsc::Sender<BackendEvent>, my_votes: &[usize]| {
        let mut msg = LiveMessage::text(
            "a23-poll-1",
            GROUP_JID,
            Some("Alice".to_owned()),
            "Lunch?",
            BASE_TS + 100,
            false,
        );
        msg.sender_jid = Some("6281111111999@s.whatsapp.net".to_owned());
        msg.kind = backend::LiveMessageKind::Poll {
            question: "Lunch?".to_owned(),
            options: ["Deli", "Sushi", "Delivery"]
                .iter()
                .enumerate()
                .map(|(i, name)| (name.to_string(), if my_votes.contains(&i) { 1 } else { 0 }))
                .collect(),
            multiple: false,
            my_votes: my_votes.to_vec(),
            correct: None,
        };
        tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    };
    let view_votes = |app: &App, mid: u64| match &app
        .conversation
        .conversation
        .iter()
        .find(|m| m.id == mid)
        .unwrap()
        .kind
    {
        core::model::MessageKind::Poll { ref my_votes, .. } => my_votes.clone(),
        _ => panic!("not a poll"),
    };
    let mirror_votes = |app: &App, mid: u64| {
        let entry = app.session.live.as_ref().unwrap().messages.get(&chat_id).unwrap();
        match &entry.iter().find(|(_, m)| m.id == mid).unwrap().1.kind {
            core::model::MessageKind::Poll { ref my_votes, .. } => my_votes.clone(),
            _ => panic!("not a poll"),
        }
    };
    let archived_poll = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        let rows = store.messages(GROUP_JID).unwrap();
        let (msg, _) =
            rows.iter().find(|(m, _)| m.id == "a23-poll-1").expect("the poll reached the archive");
        match &msg.kind {
            backend::LiveMessageKind::Poll { options, my_votes, .. } => {
                (options.iter().map(|(_, c)| *c).collect::<Vec<u32>>(), my_votes.clone())
            }
            _ => panic!("not a poll"),
        }
    };
    seed_poll(&tx, &[1]);
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = chat_id;
    app.sync_conversation();
    let mid = message_id(GROUP_JID, "a23-poll-1");
    assert_eq!(view_votes(&app, mid), vec![1], "control: the poll seeds at my vote 1");
    assert_eq!(
        archived_poll(&app),
        (vec![0, 1, 0], vec![1]),
        "control: the archived tally seeds at my vote 1"
    );
    // Session 1: my confirmed selection [1] changes to
    // [2] through the vote path; no outcome ever arrives
    // for it.
    app.vote_poll(mid, 2);
    let left = std::iter::from_fn(|| cmd_rx.try_recv().ok()).find_map(|command| match command {
        BackendCommand::VotePoll { options, .. } => Some(options),
        _ => None,
    });
    assert_eq!(left, Some(vec![2]), "control: the session 1 vote left");
    assert_eq!(
        app.conversation.pending_poll_votes.get(&mid),
        Some(&vec![1]),
        "control: the session 1 vote parks its previous selection"
    );
    assert_eq!(view_votes(&app, mid), vec![2], "control: the session 1 vote applies");
    assert_eq!(
        archived_poll(&app),
        (vec![0, 0, 1], vec![2]),
        "control: the session 1 vote persists at once"
    );
    // The session ends with the vote unsettled: its event
    // channel drops with the session, so no outcome for it
    // can ever consume the snapshot.
    app.end_live_session();
    assert!(app.session.live.is_none(), "control: the session is gone");
    assert!(
        app.conversation.pending_poll_votes.is_empty(),
        "the ended session's poll vote snapshot is gone at the boundary"
    );
    // Session 2 in the same app run: a fresh harness
    // session on the same app (the snapshot lives on the
    // app, not the session), the group and the poll
    // re-seeded under their deterministic ids, the poll
    // at the selection session 1 persisted, [2].
    let (mut app2, tx2, _ctx2, cmd_rx2, _data_dir_guard) = live_app();
    app.session.live = app2.session.live.take();
    let chat_id2 = seed_group_chat_c18(&mut app, &tx2, &ctx, GROUP_JID);
    assert_eq!(chat_id2, chat_id, "control: the re-seeded group keeps its chat id");
    seed_poll(&tx2, &[2]);
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = chat_id;
    app.sync_conversation();
    assert_eq!(view_votes(&app, mid), vec![2], "control: the poll re-seeds at my vote 2");
    assert_eq!(
        archived_poll(&app),
        (vec![0, 0, 1], vec![2]),
        "control: the archived tally re-seeds at my vote 2"
    );
    // Session 2 changes my vote to [0] through the same
    // path.
    app.vote_poll(mid, 0);
    let left = std::iter::from_fn(|| cmd_rx2.try_recv().ok()).find_map(|command| match command {
        BackendCommand::VotePoll { options, .. } => Some(options),
        _ => None,
    });
    assert_eq!(left, Some(vec![0]), "control: the session 2 vote left");
    assert_eq!(view_votes(&app, mid), vec![0], "control: the session 2 vote applies");
    // The session 2 vote is refused: its failure must
    // roll back to session 2's own pre-vote selection.
    tx2.send(BackendEvent::PollVoteFailed {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "a23-poll-1".to_owned(),
        message: "Voting failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    // Discriminating asserts: the failure rolls back to
    // session 2's true pre-vote selection [2], in the
    // view, the mirror and the archive, not to the stale
    // session 1 snapshot [1].
    assert_eq!(
        view_votes(&app, mid),
        vec![2],
        "the failed session 2 vote rolls the view back to 2, not the stale session 1 selection"
    );
    assert_eq!(
        mirror_votes(&app, mid),
        vec![2],
        "the failed session 2 vote rolls the mirror back to 2, not the stale session 1 selection"
    );
    assert_eq!(
        archived_poll(&app),
        (vec![0, 0, 1], vec![2]),
        "the failed session 2 vote rolls the archived tally back to 2, not the stale session 1 selection"
    );
}

/// The
/// event RSVP rollback snapshot in
/// `pending_event_rsvps` is session-scoped state,
/// because it is consumed only by the ended session's
/// EventRespondFailed outcome, so a snapshot filed in a
/// session that ends must not ride into the next
/// session. On this tree the snapshot survives
/// end_live_session: session 2 re-seeds the event at
/// the optimistic session 1 answer, its own answer
/// change keeps the stale snapshot via
/// `or_insert_with`, and its EventRespondFailed then
/// spends the stale None snapshot through the
/// retraction leg, clearing a confirmed Going answer
/// in the mirror and the archive instead of restoring
/// it.
#[test]
pub(super) fn an_event_rsvp_snapshot_from_an_ended_session_cannot_roll_back_the_next_session() {
    const GROUP_JID: &str = "120363001234567924@g.us";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    // The event seed: session 1 seeds it with my answer
    // None and an empty tally; session 2 re-seeds the
    // same event under the same protocol id at its
    // confirmed Going answer.
    let seed_event = |tx: &std::sync::mpsc::Sender<BackendEvent>,
                      my_rsvp: Option<backend::EventRsvp>| {
        let mut msg = LiveMessage::text(
            "a23-evt-1",
            GROUP_JID,
            Some("Alice".to_owned()),
            "Sunday hike",
            BASE_TS + 100,
            false,
        );
        msg.sender_jid = Some("6281111111999@s.whatsapp.net".to_owned());
        msg.kind = backend::LiveMessageKind::Event {
            name: "Sunday hike".to_owned(),
            description: String::new(),
            start_time: 1_700_086_400,
            end_time: 0,
            location: "Trailhead".to_owned(),
            join_link: String::new(),
            scheduled_call: false,
            extra_guests: false,
            canceled: false,
            my_rsvp,
            going: if my_rsvp == Some(backend::EventRsvp::Going) { 1 } else { 0 },
            maybe: 0,
            not_going: 0,
        };
        tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    };
    let view_event = |app: &App, mid: u64| match &app
        .conversation
        .conversation
        .iter()
        .find(|m| m.id == mid)
        .unwrap()
        .kind
    {
        core::model::MessageKind::Event { my_rsvp, going, maybe, .. } => (*my_rsvp, *going, *maybe),
        _ => panic!("not an event"),
    };
    let mirror_event = |app: &App, mid: u64| {
        let entry = app.session.live.as_ref().unwrap().messages.get(&chat_id).unwrap();
        match &entry.iter().find(|(_, m)| m.id == mid).unwrap().1.kind {
            core::model::MessageKind::Event { my_rsvp, going, maybe, .. } => {
                (*my_rsvp, *going, *maybe)
            }
            _ => panic!("not an event"),
        }
    };
    let archived_event = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        let rows = store.messages(GROUP_JID).unwrap();
        let (msg, _) =
            rows.iter().find(|(m, _)| m.id == "a23-evt-1").expect("the event reached the archive");
        match &msg.kind {
            backend::LiveMessageKind::Event { my_rsvp, going, maybe, .. } => {
                (*my_rsvp, *going, *maybe)
            }
            _ => panic!("not an event"),
        }
    };
    seed_event(&tx, None);
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = chat_id;
    app.sync_conversation();
    let mid = message_id(GROUP_JID, "a23-evt-1");
    assert_eq!(view_event(&app, mid), (None, 0, 0), "control: the event seeds unanswered");
    assert_eq!(archived_event(&app), (None, 0, 0), "control: the archived tally seeds unanswered");
    // Session 1: I answer Going through the event path;
    // no outcome ever arrives for it.
    app.respond_event(mid, core::model::EventRsvp::Going, None);
    let left = std::iter::from_fn(|| cmd_rx.try_recv().ok()).find_map(|command| match command {
        BackendCommand::RespondEvent { response, .. } => Some(response),
        _ => None,
    });
    assert_eq!(left, Some(backend::EventRsvp::Going), "control: the session 1 answer left");
    assert_eq!(
        app.conversation.pending_event_rsvps.get(&mid),
        Some(&None),
        "control: the session 1 answer parks its previous answer, none"
    );
    assert_eq!(
        view_event(&app, mid),
        (Some(core::model::EventRsvp::Going), 1, 0),
        "control: the session 1 answer applies"
    );
    assert_eq!(
        archived_event(&app),
        (Some(backend::EventRsvp::Going), 1, 0),
        "control: the session 1 answer persists at once"
    );
    // The session ends with the answer unsettled: its
    // event channel drops with the session, so no outcome
    // for it can ever consume the snapshot.
    app.end_live_session();
    assert!(app.session.live.is_none(), "control: the session is gone");
    assert!(
        app.conversation.pending_event_rsvps.is_empty(),
        "the ended session's event RSVP snapshot is gone at the boundary"
    );
    // Session 2 in the same app run: a fresh harness
    // session on the same app (the snapshot lives on the
    // app, not the session), the group and the event
    // re-seeded under their deterministic ids, the event
    // at the Going answer session 1 persisted.
    let (mut app2, tx2, _ctx2, cmd_rx2, _data_dir_guard) = live_app();
    app.session.live = app2.session.live.take();
    let chat_id2 = seed_group_chat_c18(&mut app, &tx2, &ctx, GROUP_JID);
    assert_eq!(chat_id2, chat_id, "control: the re-seeded group keeps its chat id");
    seed_event(&tx2, Some(backend::EventRsvp::Going));
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = chat_id;
    app.sync_conversation();
    assert_eq!(
        view_event(&app, mid),
        (Some(core::model::EventRsvp::Going), 1, 0),
        "control: the event re-seeds at my confirmed Going"
    );
    assert_eq!(
        archived_event(&app),
        (Some(backend::EventRsvp::Going), 1, 0),
        "control: the archived tally re-seeds at my confirmed Going"
    );
    // Session 2 changes my answer to Maybe through the
    // same path.
    app.respond_event(mid, core::model::EventRsvp::Maybe, None);
    let left = std::iter::from_fn(|| cmd_rx2.try_recv().ok()).find_map(|command| match command {
        BackendCommand::RespondEvent { response, .. } => Some(response),
        _ => None,
    });
    assert_eq!(left, Some(backend::EventRsvp::Maybe), "control: the session 2 answer left");
    assert_eq!(
        view_event(&app, mid),
        (Some(core::model::EventRsvp::Maybe), 0, 1),
        "control: the session 2 answer applies"
    );
    // The session 2 answer is refused: its failure must
    // restore session 2's own pre-answer state, the
    // confirmed Going.
    tx2.send(BackendEvent::EventRespondFailed {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "a23-evt-1".to_owned(),
        message: "Answering failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    // Discriminating asserts: the failure restores the
    // confirmed Going, in the view, the mirror and the
    // archive, instead of spending the ended session's
    // None snapshot through the retraction leg.
    assert_eq!(
        view_event(&app, mid),
        (Some(core::model::EventRsvp::Going), 1, 0),
        "the failed session 2 answer restores Going in the view, not the stale retraction"
    );
    assert_eq!(
        mirror_event(&app, mid),
        (Some(core::model::EventRsvp::Going), 1, 0),
        "the failed session 2 answer restores Going in the mirror, not the stale retraction"
    );
    assert_eq!(
        archived_event(&app),
        (Some(backend::EventRsvp::Going), 1, 0),
        "the failed session 2 answer restores Going in the archived tally, not the stale retraction"
    );
}

/// Two event edits in
/// flight both fail. Edit 1 renames my event Alpha ->
/// Bravo and edit 2 renames it Bravo -> Charlie before
/// either is answered, and the EventEditFailed arm pops
/// the oldest parked snapshot and unconditionally
/// re-applies it, so the first failure restores Alpha
/// and the second failure then applies edit 2's Bravo
/// snapshot, a purely local optimistic state the server
/// never held. Both edits failed, so the only correct
/// final state is the original Alpha in the view, the
/// mirror, the archive and the chat preview.
#[test]
pub(super) fn two_failed_event_edits_restore_the_original_event_fields() {
    const A21_GROUP_JID: &str = "120363001234567921@g.us";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, A21_GROUP_JID);
    let mut msg = LiveMessage::text(
        "a21-evt-1",
        A21_GROUP_JID,
        Some("Alice".to_owned()),
        "Alpha hike",
        BASE_TS + 100,
        true,
    );
    msg.sender_jid = Some("6281111111999@s.whatsapp.net".to_owned());
    msg.kind = backend::LiveMessageKind::Event {
        name: "Alpha hike".to_owned(),
        description: String::new(),
        start_time: 1_700_086_400,
        end_time: 0,
        location: "Trailhead".to_owned(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: false,
        canceled: false,
        my_rsvp: None,
        going: 0,
        maybe: 0,
        not_going: 0,
    };
    tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = chat_id;
    app.sync_conversation();
    let mid = message_id(A21_GROUP_JID, "a21-evt-1");
    assert_eq!(
        app.conversation.conversation.len(),
        1,
        "control: the event is open in the conversation"
    );
    let event_name = |kind: &core::model::MessageKind| -> String {
        match kind {
            core::model::MessageKind::Event { name, .. } => name.clone(),
            _ => panic!("not an event"),
        }
    };
    let view_event = |app: &App| {
        let m = app.conversation.conversation.iter().find(|m| m.id == mid).unwrap();
        (event_name(&m.kind), m.body.clone())
    };
    let mirror_event = |app: &App| {
        let entry = app.session.live.as_ref().unwrap().messages.get(&chat_id).unwrap();
        let m = &entry.iter().find(|(_, m)| m.id == mid).unwrap().1;
        (event_name(&m.kind), m.body.clone())
    };
    let archived_body = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store
            .messages(A21_GROUP_JID)
            .unwrap()
            .into_iter()
            .find(|(m, _)| m.id == "a21-evt-1")
            .expect("the event reached the archive")
            .0
            .body
    };
    let mirror_preview =
        |app: &App| app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(
        view_event(&app),
        ("Alpha hike".to_owned(), "Alpha hike".to_owned()),
        "control: the conversation holds the event before the edits"
    );
    assert_eq!(archived_body(&app), "Alpha hike", "control: archived body before the edits");
    // Edit 1 and edit 2, both through the edit form's
    // product path (open_event_edit + submit_event_edit,
    // the callers of apply_event_fields), with no backend
    // answer in between.
    app.open_event_edit(mid);
    app.conversation.event_edit_draft.as_mut().unwrap().2.name = "Bravo hike".to_owned();
    app.submit_event_edit();
    app.open_event_edit(mid);
    app.conversation.event_edit_draft.as_mut().unwrap().2.name = "Charlie hike".to_owned();
    app.submit_event_edit();
    assert_eq!(
        view_event(&app),
        ("Charlie hike".to_owned(), "Charlie hike".to_owned()),
        "control: both optimistic edits applied in the view"
    );
    assert_eq!(
        mirror_event(&app),
        ("Charlie hike".to_owned(), "Charlie hike".to_owned()),
        "control: both optimistic edits applied in the mirror"
    );
    assert_eq!(archived_body(&app), "Charlie hike", "control: both edits reached the archive");
    assert_eq!(
        app.conversation
            .pending_event_edits
            .get(&mid)
            .and_then(|queue| queue.front())
            .map(&event_name),
        Some("Alpha hike".to_owned()),
        "control: the parked snapshot is the first edit's Alpha kind, in the shared slot"
    );
    // Edit 1 is refused: its failure pops the Alpha
    // snapshot and re-applies it.
    tx.send(BackendEvent::EventEditFailed {
        chat_jid: A21_GROUP_JID.to_owned(),
        message_id: "a21-evt-1".to_owned(),
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    // Edit 2 is refused too: its failure pops the Bravo
    // snapshot, but Bravo was never held by the server,
    // so it must not become the final state anywhere.
    tx.send(BackendEvent::EventEditFailed {
        chat_jid: A21_GROUP_JID.to_owned(),
        message_id: "a21-evt-1".to_owned(),
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        view_event(&app),
        ("Alpha hike".to_owned(), "Alpha hike".to_owned()),
        "two failed edits restore the original name in the view"
    );
    assert_eq!(
        mirror_event(&app),
        ("Alpha hike".to_owned(), "Alpha hike".to_owned()),
        "two failed edits restore the original name in the mirror"
    );
    assert_eq!(
        archived_body(&app),
        "Alpha hike",
        "two failed edits restore the original name in the archive"
    );
    assert_eq!(
        mirror_preview(&app),
        "Alpha hike",
        "two failed edits restore the original name in the chat preview"
    );
}


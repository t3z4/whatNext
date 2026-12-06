// Chat-state routing tests: flush and preview landings.

/// A chat deleted in the same batch as a queued upsert
/// stays deleted: the delete applies at once (its archive
/// write included), so the batch flush must not write the
/// queued row back into the archive behind it. A chat
/// re-created by an upsert after the delete in the same
/// batch is a different story and must land normally.
#[test]
pub(super) fn batched_delete_is_not_undone_by_a_queued_upsert() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let chat_id = jid_id(CHAT_JID);
    let archived = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store.chats().unwrap().iter().any(|c| c.jid == CHAT_JID)
    };
    tx.send(counted_upsert(4)).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.chatlist.chats.iter().any(|c| c.id == chat_id));
    assert!(archived(&app));

    // One batch: an upsert (queued for the flush), then
    // the delete. The flush runs after both.
    tx.send(counted_upsert(4)).unwrap();
    tx.send(BackendEvent::ChatDeleted {
        chat_jid: CHAT_JID.to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.chatlist.chats.iter().all(|c| c.id != chat_id), "the chat leaves the list");
    assert!(!archived(&app), "and the queued upsert does not resurrect its archive row");

    // Delete first, then an upsert, in one batch: the
    // chat is re-created and lands in both layers.
    tx.send(BackendEvent::ChatDeleted {
        chat_jid: CHAT_JID.to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    tx.send(counted_upsert(2)).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.chatlist.chats.iter().any(|c| c.id == chat_id), "the re-created chat is listed");
    assert!(archived(&app), "and archived");
    assert_eq!(chat_unread(&app), 2);
    assert_eq!(store_row(&app).unread, 2);
}

/// The message-side sibling of the queued-upsert
/// guard: a message filed in the same batch as the
/// chat's deletion sits in the flush's message queue,
/// and the flush inserts by JID with no chat-row
/// check, so without a purge at the deletion the row
/// would be archived after its chat was deleted.
#[test]
pub(super) fn batched_delete_is_not_undone_by_a_queued_message() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let stored = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store.messages(CHAT_JID).unwrap().len()
    };
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "d1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "doomed",
        BASE_TS,
        false,
    )))
    .unwrap();
    tx.send(BackendEvent::ChatDeleted {
        chat_jid: CHAT_JID.to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(stored(&app), 0, "the queued message is not archived after the delete");
}

/// The same-batch rule for the other two removals: a
/// message queued in the batch a clear or a
/// delete-for-me lands in does not come back at the
/// flush.
#[test]
pub(super) fn batched_removals_are_not_undone_by_queued_messages() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let stored = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store.messages(CHAT_JID).unwrap().len()
    };
    let filed = |pid: &str| {
        BackendEvent::MessageUpsert(LiveMessage::text(
            pid,
            CHAT_JID,
            Some("Sender".to_owned()),
            "doomed",
            BASE_TS,
            false,
        ))
    };
    tx.send(filed("c1")).unwrap();
    tx.send(BackendEvent::ChatCleared {
        chat_jid: CHAT_JID.to_owned(),
        delete_starred: true,
        last_message_timestamp: None,
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(stored(&app), 0, "the clear takes the queued message too");
    assert!(
        app.chatlist.chats.iter().any(|c| c.id == jid_id(CHAT_JID)),
        "the chat itself stays after a clear"
    );

    tx.send(filed("x1")).unwrap();
    tx.send(BackendEvent::MessageDeletedForMe {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "x1".to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(stored(&app), 0, "the delete-for-me takes the queued message too");
}

/// A chat action taken while the batch flush is
/// deferred writes the mirror and the archive at
/// once; the resumed flush resolves the flag fields
/// from the mirror, so it cannot revert the action
/// from its queued snapshot.
#[test]
pub(super) fn a_flag_change_during_a_deferred_flush_survives_it() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    // A queued upsert whose snapshot predates the
    // action, with the flush deferred at the step
    // that would write it.
    app.session.event_batch.chat_upserts.push(LiveChat {
        jid: CHAT_JID.to_owned(),
        title: "Sender".to_owned(),
        kind: LiveChatKind::Dm,
        preview: "hello".to_owned(),
        preview_sender: None,
        timestamp: BASE_TS + 10,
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
    });
    app.session.event_batch.flush_step = FlushStep::ChatUpserts;
    app.session.event_batch.flush_pending = true;
    // The user archives the chat.
    app.apply_chat_action(chat_id, true, false, false);
    assert!(store_row(&app).archived, "the action wrote the archive directly");
    app.finish_event_batch();
    assert!(store_row(&app).archived, "the resumed flush keeps the archive flag");
}

/// A read-state change made while a chat upsert sits
/// queued behind a deferred flush survives the resumed
/// flush: the flush resolves the unread count from the
/// mirror like every other chat field, instead of
/// writing the queued snapshot's frozen count over the
/// direct archive write the action already made.
#[test]
pub(super) fn a_mark_unread_during_a_deferred_flush_survives_it() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.session.event_batch.chat_upserts.push(LiveChat {
        jid: CHAT_JID.to_owned(),
        title: "Sender".to_owned(),
        kind: LiveChatKind::Dm,
        preview: "hello".to_owned(),
        preview_sender: None,
        timestamp: BASE_TS + 10,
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
    });
    app.session.event_batch.flush_step = FlushStep::ChatUpserts;
    app.session.event_batch.flush_pending = true;
    // The user marks the chat unread.
    app.apply_chat_read_changed(chat_id, false, 1);
    assert_eq!(store_row(&app).unread, 1, "the action wrote the archive directly");
    app.finish_event_batch();
    assert_eq!(store_row(&app).unread, 1, "the resumed flush keeps the unread mark");
}

/// An expired message whose archive row is still
/// queued behind a deferred flush leaves the queue
/// with the expiry pass, so the resumed flush cannot
/// archive it after all.
#[test]
pub(super) fn an_expired_message_is_not_archived_by_a_deferred_flush() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let mut msg =
        LiveMessage::text("x1", CHAT_JID, Some("Sender".to_owned()), "secret", BASE_TS, false);
    msg.expires_at = 1;
    app.session.event_batch.active = true;
    app.apply_message_upsert(&msg);
    app.session.event_batch.active = false;
    assert_eq!(app.session.event_batch.store_writes.len(), 1, "the row waits in the queue");
    app.expire_disappearing_messages(BASE_TS as u64);
    assert!(app.session.event_batch.store_writes.is_empty(), "the expiry pass purged the queue");
    app.session.event_batch.flush_step = FlushStep::StoreWrites;
    app.session.event_batch.flush_pending = true;
    app.finish_event_batch();
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    assert!(
        store.messages(CHAT_JID).unwrap().iter().all(|(m, _)| m.body != "secret"),
        "the resumed flush archived nothing"
    );
}

/// The same expiry purge covers a queued row the
/// flush's own trim drained: the trim drops the row's
/// ephemeral registration with its mirror row, so the
/// pass cannot see it in any index or scan, and without
/// the purge the resumed flush archives a message whose
/// timer already fired.
#[test]
pub(super) fn an_expired_message_trimmed_by_the_flush_is_not_archived_by_it() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let mut msg =
        LiveMessage::text("x1", CHAT_JID, Some("Sender".to_owned()), "secret", BASE_TS, false);
    msg.expires_at = 1;
    app.session.event_batch.active = true;
    app.apply_message_upsert(&msg);
    assert_eq!(app.session.event_batch.store_writes.len(), 1, "the row waits in the queue");
    // Grow the mirror past retention and trim exactly
    // as the flush's SortMessages step does.
    let mut trimmed_flags = std::mem::take(&mut app.session.event_batch.trimmed_flags);
    {
        let session = app.session.live.as_mut().unwrap();
        let entry = session.messages.entry(chat_id).or_default();
        for i in 0..250 {
            entry.push((
                BASE_TS + 10 + i64::from(i),
                Message::theirs(message_id(CHAT_JID, &format!("f{i}")), "Sender", "filler", ".."),
            ));
        }
        session.trim_chat_window(chat_id, Some(&mut trimmed_flags));
    }
    app.session.event_batch.trimmed_flags = trimmed_flags;
    {
        let session = app.session.live.as_ref().unwrap();
        assert!(
            session.messages[&chat_id].iter().all(|(_, m)| m.body != "secret"),
            "the trim drained the expired row from the mirror"
        );
    }
    assert_eq!(app.session.event_batch.store_writes.len(), 1, "its archive write is still queued");
    app.session.event_batch.active = false;
    app.expire_disappearing_messages(BASE_TS as u64);
    assert!(app.session.event_batch.store_writes.is_empty(), "the expiry pass purged the queue");
    app.session.event_batch.flush_step = FlushStep::StoreWrites;
    app.session.event_batch.flush_pending = true;
    app.finish_event_batch();
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    assert!(
        store.messages(CHAT_JID).unwrap().iter().all(|(m, _)| m.body != "secret"),
        "the resumed flush archived nothing"
    );
}

/// The clear purge follows the mirror's current star
/// state, not the queued row's frozen copy: a star
/// that lands or lifts inside the same batch decides
/// whether the clear spares the message, in the
/// archive as in the mirror.
#[test]
pub(super) fn a_star_flip_in_the_clear_batch_decides_the_archive() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let bodies = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store.messages(CHAT_JID).unwrap().iter().map(|(m, _)| m.body.clone()).collect::<Vec<_>>()
    };
    let clear = || BackendEvent::ChatCleared {
        chat_jid: CHAT_JID.to_owned(),
        delete_starred: false,
        last_message_timestamp: None,
        from_snapshot_replay: false,
    };
    // Filed unstarred, starred in the same batch, then
    // a keep-starred clear: the mirror spares it, and
    // the archive must hold it too.
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "k1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "keepme",
        BASE_TS,
        false,
    )))
    .unwrap();
    tx.send(BackendEvent::StarChanged {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "k1".to_owned(),
        starred: true,
    })
    .unwrap();
    tx.send(clear()).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(bodies(&app), ["keepme"], "the spared star is archived");

    // Filed starred, unstarred in the same batch, then
    // the same clear: the mirror drops it, and the
    // archive must not take it back at the flush.
    let mut msg =
        LiveMessage::text("d1", CHAT_JID, Some("Sender".to_owned()), "dropme", BASE_TS, false);
    msg.starred = true;
    tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    tx.send(BackendEvent::StarChanged {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "d1".to_owned(),
        starred: false,
    })
    .unwrap();
    tx.send(clear()).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(bodies(&app), ["keepme"], "the unstarred message stays cleared");
}

/// An own message moves the mirror preview, and the
/// archive row must move with it: the message row is
/// archived either way, but without a chat-row write
/// for the send a restart would reload the preview
/// the chat had before it.
#[test]
pub(super) fn an_own_message_moves_the_archive_preview() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    assert_eq!(store_row(&app).preview, "hello");
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "s1",
        CHAT_JID,
        None,
        "my new sent message",
        BASE_TS + 100,
        true,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(store_row(&app).preview, "my new sent message");
    assert_eq!(store_row(&app).timestamp, BASE_TS + 100);
}

/// A channel row resolves its picture through the
/// same pipeline as a chat row: bytes staged for the
/// channel's JID decode into the texture the panel
/// paints; a chat with no JID staged resolves to no
/// picture and the row keeps its default avatar.
#[test]
pub(super) fn a_channel_row_resolves_a_staged_picture() {
    let (mut app, _tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        2,
        2,
        image::Rgba([200, 30, 30, 255]),
    ))
    .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
    .unwrap();
    {
        let session = app.session.live.as_mut().unwrap();
        session.jids.insert(7, "123@newsletter".to_owned());
        session.put_avatar_bytes("123@newsletter".to_owned(), png);
    }
    assert!(app.channel_row_photo(&ctx, 7).is_some(), "the staged picture resolves");
    assert!(app.channel_row_photo(&ctx, 8).is_none(), "no JID, no picture");
}

/// The same write outside a batch (the local echo
/// path applies the upsert directly): no drain is
/// involved, so the persist has to happen in the
/// apply itself, not at a flush.
#[test]
pub(super) fn an_own_message_outside_a_batch_persists_the_chat_row() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    assert_eq!(store_row(&app).preview, "hello");
    let msg = LiveMessage::text("s9", CHAT_JID, None, "sent outside a batch", BASE_TS + 50, true);
    app.apply_message_upsert(&msg);
    assert_eq!(store_row(&app).preview, "sent outside a batch");
}

/// The incoming sibling of the own-message case: a
/// re-upsert of a known incoming message (an edit of
/// the newest one) moves the mirror preview, and the
/// archive row must move with it, or a restart reloads
/// the pre-edit preview for an idle chat. The message
/// files in an earlier burst, so the edit is the second
/// burst's only event.
#[test]
pub(super) fn an_incoming_reupsert_moves_the_archive_preview() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "m1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "first version",
        BASE_TS + 100,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(store_row(&app).preview, "first version");
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "m1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "edited version",
        BASE_TS + 100,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(store_row(&app).preview, "edited version");
}

/// The same write outside a batch: the re-upsert
/// applies directly, so the persist has to happen in
/// the apply itself, not at a flush.
#[test]
pub(super) fn an_incoming_reupsert_outside_a_batch_persists_the_chat_row() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let first = LiveMessage::text(
        "m9",
        CHAT_JID,
        Some("Sender".to_owned()),
        "first version",
        BASE_TS + 50,
        false,
    );
    app.apply_message_upsert(&first);
    assert_eq!(store_row(&app).preview, "first version");
    let edit = LiveMessage::text(
        "m9",
        CHAT_JID,
        Some("Sender".to_owned()),
        "edited version",
        BASE_TS + 50,
        false,
    );
    app.apply_message_upsert(&edit);
    assert_eq!(store_row(&app).preview, "edited version");
}

/// A delete-for-me of the newest message inside one
/// batch whose arrivals came newest-first still falls
/// the preview back to the survivor: inside a batch the
/// mirror vec is in arrival order, so the removal must
/// judge "newest" by stamp, not by position, in mirror
/// and archive alike.
#[test]
pub(super) fn a_batched_delete_of_the_newest_falls_the_preview_back() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "n1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "newest text",
        BASE_TS + 100,
        false,
    )))
    .unwrap();
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "o1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "older text",
        BASE_TS + 10,
        false,
    )))
    .unwrap();
    tx.send(BackendEvent::MessageDeletedForMe {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "n1".to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let mirror =
        app.chatlist.chats.iter().find(|c| c.id == jid_id(CHAT_JID)).unwrap().preview.clone();
    assert_eq!(mirror, "older text", "mirror preview after the batched delete");
    assert_eq!(store_row(&app).preview, "older text", "archive preview after the delete");
}

/// Deleting the newest message restores the survivor's
/// snippet anatomy with its text: the row must not keep
/// the deleted message's Read ticks or media label next
/// to the survivor's words.
#[test]
pub(super) fn a_delete_of_the_newest_restores_the_survivors_preview_anatomy() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "o1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "older text",
        BASE_TS + 10,
        false,
    )))
    .unwrap();
    let mut photo =
        LiveMessage::text("p1", CHAT_JID, None, "my photo caption", BASE_TS + 100, true);
    photo.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Photo,
        caption: "my photo caption".to_owned(),
        seconds: 0,
        size_bytes: 42_000,
    };
    photo.delivery = Some(backend::DeliveryState::Read);
    tx.send(BackendEvent::MessageUpsert(photo)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    {
        let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
        assert_eq!(chat.preview, "my photo caption");
        assert!(chat.preview_mine, "control: the photo is mine");
        assert_eq!(chat.preview_delivery, Some(core::model::Delivery::Read));
        assert_eq!(chat.preview_media, Some(core::model::PreviewMedia::Photo));
    }
    tx.send(BackendEvent::MessageDeletedForMe {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "p1".to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(chat.preview, "older text");
    assert!(!chat.preview_mine, "the survivor is not mine: no ticks may paint");
    assert_eq!(chat.preview_delivery, None);
    assert_eq!(chat.preview_media, None);
}

/// A revoke of the newest message moves the chat row's
/// preview to the placeholder the revoked message itself
/// carries, in the mirror and the archive: the revoked
/// text must not stay on the chat list.
#[test]
pub(super) fn a_revoke_of_the_newest_message_moves_the_preview_to_the_placeholder() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "r1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "secret text",
        BASE_TS + 100,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(store_row(&app).preview, "secret text");
    tx.send(BackendEvent::MessageRevoked {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "r1".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let mirror =
        app.chatlist.chats.iter().find(|c| c.id == jid_id(CHAT_JID)).unwrap().preview.clone();
    assert_eq!(mirror, "This message was deleted", "mirror preview after the revoke");
    assert_eq!(
        store_row(&app).preview,
        "This message was deleted",
        "archive preview after the revoke"
    );
}

/// After a restart the seed rebuilds a revoked row with
/// the deleted flag set and its ORIGINAL body (the flag
/// is the tombstone; the archive body column is never
/// rewritten). A later refresh that falls the preview
/// back to that survivor must still render the
/// placeholder, in the mirror and the archive, or the
/// revoked text resurfaces in the chat list.
#[test]
pub(super) fn a_refresh_after_a_restart_keeps_the_revoked_placeholder() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "r1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "secret text",
        BASE_TS + 100,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::MessageRevoked {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "r1".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    // Simulate exactly what a restart seeds for this
    // row: deleted=true, body back to the archived
    // original.
    {
        let session = app.session.live.as_mut().unwrap();
        let msgs = session.messages.get_mut(&chat_id).unwrap();
        let mid = crate::live::message_id(CHAT_JID, "r1");
        let m = &mut msgs.iter_mut().find(|(_, m)| m.id == mid).unwrap().1;
        assert!(m.deleted);
        m.body = "secret text".to_owned();
    }
    // A newer message arrives and becomes the preview.
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "n1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "newer text",
        BASE_TS + 200,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview,
        "newer text",
        "control: the newer message is the preview"
    );
    // Delete the newer one: the preview falls back to
    // the revoked survivor.
    tx.send(BackendEvent::MessageDeletedForMe {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "n1".to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let preview = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(
        preview, "This message was deleted",
        "mirror preview after the fallback must stay the placeholder"
    );
    assert_eq!(
        store_row(&app).preview,
        "This message was deleted",
        "archive preview after the fallback must stay the placeholder"
    );
}

/// The archive recompute reads its
/// survivor through the store: a revoked survivor's
/// archived body is its original text under the
/// deleted flag, so the recompute must render the
/// placeholder from the flag, never the body.
#[test]
pub(super) fn a_delete_for_me_beyond_the_mirror_keeps_the_revoked_placeholder() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    {
        let session = app.session.live.as_ref().unwrap();
        let st = session.store.as_ref().unwrap();
        let survivor = LiveMessage::text(
            "revoked-id",
            CHAT_JID,
            Some("Sender".to_owned()),
            "secret text",
            BASE_TS + 10,
            false,
        );
        st.upsert_message(&survivor, store::FLAG_DELETED).unwrap();
        let newest = LiveMessage::text(
            "newest-id",
            CHAT_JID,
            Some("Sender".to_owned()),
            "deleted newest",
            BASE_TS + 100,
            false,
        );
        st.upsert_message(&newest, 0).unwrap();
        let mut row = store_row(&app);
        row.preview = "deleted newest".to_string();
        st.upsert_chat(&row).unwrap();
    }
    app.chatlist.chats.iter_mut().find(|c| c.id == chat_id).unwrap().preview =
        "deleted newest".to_string();
    let msg_id = crate::live::message_id(CHAT_JID, "newest-id");
    app.apply_message_deleted_for_me(chat_id, CHAT_JID, msg_id, "newest-id");
    let preview = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(
        preview, "This message was deleted",
        "the archive fallback must keep the revoked placeholder"
    );
    assert_eq!(
        store_row(&app).preview,
        "This message was deleted",
        "the archive preview must keep the revoked placeholder"
    );
}

/// An edit of a message beyond the mirror still moves
/// the chat row's preview: the archive write lands, and
/// a chat the mirror holds no row for takes its preview
/// from the archive's newest row instead of keeping the
/// pre-edit text through a restart.
#[test]
pub(super) fn an_edit_beyond_the_mirror_moves_the_preview() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    {
        let session = app.session.live.as_ref().unwrap();
        let store = session.store.as_ref().unwrap();
        let only = LiveMessage::text(
            "arch-only",
            CHAT_JID,
            Some("Sender".to_owned()),
            "pre edit",
            BASE_TS + 100,
            false,
        );
        store.upsert_message(&only, 0).unwrap();
        let mut row = store_row(&app);
        row.preview = "pre edit".to_string();
        store.upsert_chat(&row).unwrap();
    }
    app.chatlist.chats.iter_mut().find(|c| c.id == chat_id).unwrap().preview =
        "pre edit".to_string();
    tx.send(BackendEvent::MessageEdited {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "arch-only".to_owned(),
        new_body: "post edit".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let archived_body = {
        let session = app.session.live.as_ref().unwrap();
        let store = session.store.as_ref().unwrap();
        store.messages(CHAT_JID).unwrap()[0].0.body.clone()
    };
    assert_eq!(archived_body, "post edit", "the archive message row takes the edit");
    let preview = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(preview, "post edit", "the mirror preview follows an unmirrored edit");
    assert_eq!(store_row(&app).preview, "post edit", "the archive preview follows too");
}

/// A group removal refresh restores the survivor's
/// sender prefix with its text: the row must not paint
/// the removed sender's name over the survivor's words.
#[test]
pub(super) fn a_group_delete_restores_the_survivors_preview_sender() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.apply_message_upsert(&LiveMessage::text(
        "g1",
        CHAT_JID,
        Some("Bob".to_owned()),
        "bob text",
        BASE_TS + 100,
        false,
    ));
    app.apply_message_upsert(&LiveMessage::text(
        "g2",
        CHAT_JID,
        Some("Alice".to_owned()),
        "alice text",
        BASE_TS + 200,
        false,
    ));
    {
        let chat = app.chatlist.chats.iter_mut().find(|c| c.id == chat_id).unwrap();
        chat.kind = core::model::ChatKind::Group;
        chat.preview_sender = Some("Alice".to_owned());
    }
    app.apply_message_deleted_for_me(chat_id, CHAT_JID, message_id(CHAT_JID, "g2"), "g2");
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(chat.preview, "bob text", "the preview falls back to the survivor");
    assert_eq!(
        chat.preview_sender.as_deref(),
        Some("Bob"),
        "the sender prefix names the survivor, not the deleted message"
    );
    assert_eq!(
        crate::chat_list::chat_preview_line(chat),
        "Bob: bob text",
        "the painted line pairs the survivor's name with the survivor's text"
    );
}

/// An edit of the newest message moves the chat row's
/// preview with it, in the mirror and the archive: the
/// preview is the newest message's body, so leaving the
/// pre-edit text in the row shows a body the conversation
/// no longer has, and a restart reloads it.
#[test]
pub(super) fn an_edit_of_the_newest_message_moves_the_preview() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "edit-prev",
        CHAT_JID,
        Some("Sender".to_owned()),
        "first version",
        BASE_TS + 100,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(store_row(&app).preview, "first version");
    tx.send(BackendEvent::MessageEdited {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "edit-prev".to_owned(),
        new_body: "edited version".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let mirror =
        app.chatlist.chats.iter().find(|c| c.id == jid_id(CHAT_JID)).unwrap().preview.clone();
    assert_eq!(mirror, "edited version", "mirror preview after the edit");
    assert_eq!(store_row(&app).preview, "edited version", "archive preview after the edit");
}

#[test]
pub(super) fn an_edit_of_a_tied_message_the_preview_does_not_name_keeps_the_preview() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    for (id, body) in [("tie-a", "A body"), ("tie-b", "B body")] {
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            id,
            CHAT_JID,
            Some("Sender".to_owned()),
            body,
            BASE_TS + 100,
            false,
        )))
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let preview = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(preview, "B body", "the later tied message is the preview");
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "tie-a",
        CHAT_JID,
        Some("Sender".to_owned()),
        "A edited",
        BASE_TS + 100,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    let preview = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(
        preview, "B body",
        "an edit of the tied message the preview does not name must not steal it"
    );
    assert_eq!(store_row(&app).preview, "B body", "the archive preview agrees");
}

#[test]
pub(super) fn an_echo_tied_with_the_newest_keeps_the_preview_after_its_confirmation() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "b-id",
        CHAT_JID,
        Some("Sender".to_owned()),
        "older text",
        BASE_TS + 100,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    // An own echo filed under its protocol ID at the
    // same second, the way the send paths file it;
    // the send itself names the chat preview, as every
    // send path does (push_message files the row only).
    let echo_id = crate::live::message_id(CHAT_JID, "proto-e");
    let mut echo = Message::mine(echo_id, "my reply".to_owned(), "…");
    echo.delivery = Some(Delivery::Sending);
    app.session.live.as_mut().unwrap().push_message(chat_id, BASE_TS + 100, echo, None);
    app.chatlist.chats.iter_mut().find(|c| c.id == chat_id).unwrap().preview =
        "my reply".to_string();
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "proto-e",
        CHAT_JID,
        None,
        "my reply",
        BASE_TS + 100,
        true,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "b-id",
        CHAT_JID,
        Some("Sender".to_owned()),
        "edited older text",
        BASE_TS + 100,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    let preview = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(
        preview, "my reply",
        "the tied non-source edit must not steal the preview from the confirmed echo"
    );
}

/// A non-history upsert carrying a stale
/// UNREPORTED nonzero count must not adopt it: an
/// unreported count is one the source does not know,
/// exactly like an arrival upsert's 0. The fake backend's
/// chat-state echoes carry stale scripted counts in this
/// shape and would regress the badge, split the mirror
/// from the archive, and cement the loss on the next
/// arrival's persist.
#[test]
pub(super) fn unreported_nonzero_upsert_keeps_the_known_unread_count() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(history_upsert(2)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 2, "the history seed lands in the mirror");
    assert_eq!(store_row(&app).unread, 2, "and in the archive");

    for (pid, ts) in [("u59-a", BASE_TS + 60), ("u59-b", BASE_TS + 120)] {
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
    assert_eq!(chat_unread(&app), 4, "two arrivals raise the badge");
    assert_eq!(store_row(&app).unread, 4, "and the archive agrees");

    // The fake's chat-state echo, verbatim shape: a stale
    // scripted count, unreported, not from history, at the
    // scripted (older) stamp.
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: CHAT_JID.to_owned(),
        title: "Sender".to_owned(),
        kind: LiveChatKind::Dm,
        preview: "hello".to_owned(),
        preview_sender: None,
        timestamp: BASE_TS,
        unread: 2,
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
    }))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 4, "the unreported echo must not regress the badge");
    assert_eq!(store_row(&app).unread, 4, "and the archive must not split from it");

    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "u59-c",
        CHAT_JID,
        Some("Sender".to_owned()),
        "burst",
        BASE_TS + 180,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 5, "the next arrival counts on the true badge");
    assert_eq!(store_row(&app).unread, 5, "and the archive never saw the stale count");
}

/// The echo at an
/// EQUAL stamp: same-second arrivals do not advance
/// the known stamp past the echo's snapshot stamp,
/// so the stale unreported carry must still restore.
#[test]
pub(super) fn equal_stamp_unreported_upsert_keeps_the_known_unread_count() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(history_upsert(2)).unwrap();
    drain_all(&mut app, &ctx);
    for pid in ["u59x-a", "u59x-b"] {
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            pid,
            CHAT_JID,
            Some("Sender".to_owned()),
            "burst",
            BASE_TS,
            false,
        )))
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 4, "two same-second arrivals raise the badge");
    assert_eq!(store_row(&app).unread, 4, "and the archive agrees");
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: CHAT_JID.to_owned(),
        title: "Sender".to_owned(),
        kind: LiveChatKind::Dm,
        preview: "hello".to_owned(),
        preview_sender: None,
        timestamp: BASE_TS,
        unread: 2,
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
    }))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 4, "the equal-stamp unreported echo must not regress the badge");
    assert_eq!(store_row(&app).unread, 4, "and the archive must not split from it");
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "u59x-c",
        CHAT_JID,
        Some("Sender".to_owned()),
        "burst",
        BASE_TS + 180,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 5, "the next arrival counts on the true badge");
    assert_eq!(store_row(&app).unread, 5, "and the archive never saw the stale count");
}

/// A re-upsert of a revoked
/// newest message keeps the deleted placeholder in
/// the preview, in mirror and archive.
#[test]
pub(super) fn a_reupsert_of_a_revoked_newest_message_keeps_the_deleted_placeholder() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let upsert = || {
        BackendEvent::MessageUpsert(LiveMessage::text(
            "r1",
            CHAT_JID,
            Some("Sender".to_owned()),
            "secret text",
            BASE_TS + 100,
            false,
        ))
    };
    tx.send(upsert()).unwrap();
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::MessageRevoked {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "r1".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let mirror =
        app.chatlist.chats.iter().find(|c| c.id == jid_id(CHAT_JID)).unwrap().preview.clone();
    assert_eq!(mirror, "This message was deleted", "control: the revoke placeholder");
    tx.send(upsert()).unwrap();
    drain_all(&mut app, &ctx);
    let mirror =
        app.chatlist.chats.iter().find(|c| c.id == jid_id(CHAT_JID)).unwrap().preview.clone();
    assert_eq!(mirror, "This message was deleted", "the re-upsert must not resurrect the body");
    assert_eq!(store_row(&app).preview, "This message was deleted", "nor in the archive");
}

/// A favorite toggle made during
/// a deferred flush must not be reverted by the
/// flush's queued FavoritesSync write.
#[test]
pub(super) fn a_favorite_toggle_during_a_deferred_flush_survives_it() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.session.event_batch.favorite_writes.push((CHAT_JID.to_owned(), false));
    app.session.event_batch.flush_step = FlushStep::Favorites;
    app.session.event_batch.flush_pending = true;
    app.apply_favorite(chat_id, true);
    assert!(
        archived_favorites(&app).contains(&CHAT_JID.to_owned()),
        "the toggle's direct write landed"
    );
    app.finish_event_batch();
    assert!(
        archived_favorites(&app).contains(&CHAT_JID.to_owned()),
        "the resumed flush must not revert the toggle in the archive"
    );
    assert!(chat_favorite(&app), "and the mirror agrees");
}

/// The shape on the one
/// path did not fix: a LOCAL favorite toggle on
/// a chat whose archive row is still only queued in a
/// deferred flush. Unlike the test the chat is
/// NOT seeded, so the toggle's direct UPDATE lands on
/// zero archive rows and nothing queues a re-write; the
/// resumed flush then archives the chat with the
/// column default (not favorite) and the toggle is
/// lost. The queued row is the same LiveChat literal
/// a_flag_change_during_a_deferred_flush_survives_it
/// queues, applied through apply_chat_upsert so it also
/// lands in the roster and session.jids.
#[test]
pub(super) fn a_favorite_toggle_on_a_not_yet_archived_chat_survives_the_deferred_flush() {
    let (mut app, _tx, _ctx, _cmd_rx, _data_dir_guard) = live_app();
    let chat_id = jid_id(CHAT_JID);
    app.session.event_batch.active = true;
    app.apply_chat_upsert(&LiveChat {
        jid: CHAT_JID.to_owned(),
        title: "Sender".to_owned(),
        kind: LiveChatKind::Dm,
        preview: "hello".to_owned(),
        preview_sender: None,
        timestamp: BASE_TS + 10,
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
    });
    assert!(archived_favorites(&app).is_empty(), "control: no favorite is archived yet");
    {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        assert!(
            store.chats().unwrap().iter().all(|c| c.jid != CHAT_JID),
            "control: the store has no row for the chat yet"
        );
    }
    app.session.event_batch.flush_step = FlushStep::ChatUpserts;
    app.session.event_batch.flush_pending = true;
    app.apply_favorite(chat_id, true);
    assert!(chat_favorite(&app), "the mirror took the toggle");
    app.finish_event_batch();
    assert!(
        archived_favorites(&app).contains(&CHAT_JID.to_owned()),
        "the resumed flush must archive the toggle, not lose it"
    );
    assert!(chat_favorite(&app), "and the mirror agrees");
}

/// When a confirming upsert
/// retires the echo that sourced the preview at a
/// LOWER stamp, the memo follows the confirmed row.
#[test]
pub(super) fn a_retired_echo_that_sourced_the_preview_keeps_the_confirmed_rows_edits_fresh() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let confirmed_id = crate::live::message_id(CHAT_JID, "proto-P");
    {
        let session = app.session.live.as_mut().unwrap();
        let echo = Message {
            delivery: Some(Delivery::Sending),
            ..Message::mine(9_000_021, "v1".to_owned(), "\u{2026}")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS + 220, echo));
    }
    app.chatlist.chats.iter_mut().find(|c| c.id == chat_id).unwrap().preview = "v1".to_owned();
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "older-1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "older",
        BASE_TS + 50,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.chatlist.preview_sources.get(&chat_id),
        Some(&(BASE_TS + 220, 9_000_021, None)),
        "the memo names the echo before its retirement"
    );
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "proto-P",
        CHAT_JID,
        None,
        "v1",
        BASE_TS + 100,
        true,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.chatlist.preview_sources.get(&chat_id),
        Some(&(BASE_TS + 100, confirmed_id, None)),
        "the memo follows the confirmed row after the retirement"
    );
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "proto-P",
        CHAT_JID,
        None,
        "v2",
        BASE_TS + 100,
        true,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    let preview = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(preview, "v2", "the confirmed row's edit moves the preview");
    assert_eq!(store_row(&app).preview, "v2", "and the archive agrees");
}

/// A confirmed send gains its clock time at the
/// bind, and the chat row advances to the sent
/// message: before the fix the echo kept the
/// placeholder time forever (only a receipt filled
/// it) and the row stayed on the previous message
/// until some later upsert moved it.
#[test]
pub(super) fn a_confirmed_send_gains_its_time_and_advances_the_chat_row() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "b-id",
        CHAT_JID,
        Some("Sender".to_owned()),
        "older text",
        BASE_TS + 100,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    let echo_id = crate::live::message_id(CHAT_JID, "proto-e");
    let mut echo = Message::mine(echo_id, "my reply".to_owned(), "\u{2026}");
    echo.delivery = Some(Delivery::Sending);
    app.push_local_message(chat_id, BASE_TS + 300, echo);
    tx.send(BackendEvent::MessageSent {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "proto-e".to_owned(),
        echo_id: None,
        link_preview: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    let row = session
        .messages
        .get(&chat_id)
        .and_then(|rows| rows.iter().find(|(_, m)| m.id == echo_id))
        .expect("the bound echo is still in the mirror");
    assert_eq!(
        row.1.time,
        crate::live::fmt_time(BASE_TS + 300),
        "the confirmed echo shows the time it was sent"
    );
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(chat.preview, "my reply", "the row preview advances to the sent message");
    assert_eq!(
        chat.time,
        crate::live::fmt_time(BASE_TS + 300),
        "the row time advances to the sent message"
    );
    assert_eq!(chat.preview_delivery, Some(Delivery::Sent));
    assert!(chat.preview_mine);
}

/// A MessageSent fallback bind
/// that renames the memo's source echo retargets the
/// memo to the new id.
#[test]
pub(super) fn a_message_sent_bind_of_the_memo_source_keeps_the_rows_edits_fresh() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let confirmed_id = crate::live::message_id(CHAT_JID, "proto-P");
    {
        let session = app.session.live.as_mut().unwrap();
        let echo = Message {
            delivery: Some(Delivery::Sending),
            ..Message::mine(9_000_021, "v1".to_owned(), "\u{2026}")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS + 220, echo));
    }
    app.chatlist.chats.iter_mut().find(|c| c.id == chat_id).unwrap().preview = "v1".to_owned();
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "older-1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "older",
        BASE_TS + 50,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.chatlist.preview_sources.get(&chat_id),
        Some(&(BASE_TS + 220, 9_000_021, None)),
        "the memo names the echo before the bind"
    );
    tx.send(BackendEvent::MessageSent {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "proto-P".to_owned(),
        echo_id: None,
        link_preview: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.chatlist.preview_sources.get(&chat_id),
        Some(&(BASE_TS + 220, confirmed_id, None)),
        "the memo follows the renamed row"
    );
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "proto-P",
        CHAT_JID,
        None,
        "v2",
        BASE_TS + 220,
        true,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    let preview = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(preview, "v2", "the renamed row's edit moves the preview");
    assert_eq!(store_row(&app).preview, "v2", "and the archive agrees");
}

/// A kept message drained by
/// a local echo push during a deferred flush keeps
/// its queued write through the expiry purge.
#[test]
pub(super) fn a_kept_message_drained_by_an_echo_push_keeps_its_queued_write() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let mut msg =
        LiveMessage::text("x1", CHAT_JID, Some("Sender".to_owned()), "secret", BASE_TS, false);
    msg.expires_at = BASE_TS + 100;
    app.session.event_batch.active = true;
    app.apply_message_upsert(&msg);
    assert_eq!(app.session.event_batch.store_writes.len(), 1, "the row waits in the queue");
    let mid = crate::live::message_id(CHAT_JID, "x1");
    app.apply_keep_changed(chat_id, mid, "x1", true);
    {
        let session = app.session.live.as_mut().unwrap();
        let entry = session.messages.entry(chat_id).or_default();
        for i in 0..249 {
            entry.push((
                BASE_TS + 10 + i64::from(i),
                Message::theirs(
                    crate::live::message_id(CHAT_JID, &format!("f{i}")),
                    "Sender",
                    "filler",
                    "..",
                ),
            ));
        }
    }
    app.session.event_batch.flush_pending = true;
    app.session.event_batch.flush_step = FlushStep::SortMessages;
    let mut echo = Message::mine(
        crate::live::message_id(CHAT_JID, "echo-1"),
        "echo".to_owned(),
        String::new(),
    );
    echo.delivery = Some(core::model::Delivery::Sending);
    app.push_local_message(chat_id, BASE_TS + 300, echo);
    {
        let session = app.session.live.as_ref().unwrap();
        assert!(
            session.messages[&chat_id].iter().all(|(_, m)| m.body != "secret"),
            "the echo push drained the kept row from the mirror"
        );
    }
    assert_eq!(app.session.event_batch.store_writes.len(), 1, "its archive write is still queued");
    app.expire_disappearing_messages(BASE_TS as u64 + 200);
    assert_eq!(
        app.session.event_batch.store_writes.len(),
        1,
        "the expiry pass must spare the kept row's queued write"
    );
    app.session.event_batch.flush_step = FlushStep::StoreWrites;
    app.finish_event_batch();
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let rows = store.messages(CHAT_JID).unwrap();
    let kept = rows.iter().find(|(m, _)| m.body == "secret");
    assert!(kept.is_some(), "the kept row is archived");
    assert!(kept.unwrap().1 & store::FLAG_KEPT != 0, "and it is archived as kept");
}

/// A keep landing AFTER the echo push drained
/// the queued row must still protect its queued write in
/// the expiry pass: the drain snapshot predates the
/// keep, so the purge takes the bit from the live word.
#[test]
pub(super) fn a_keep_after_the_drain_keeps_the_queued_write() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let mut msg =
        LiveMessage::text("x1", CHAT_JID, Some("Sender".to_owned()), "secret", BASE_TS, false);
    msg.expires_at = BASE_TS + 100;
    app.session.event_batch.active = true;
    app.apply_message_upsert(&msg);
    assert_eq!(app.session.event_batch.store_writes.len(), 1, "the row waits in the queue");
    let mid = crate::live::message_id(CHAT_JID, "x1");
    {
        let session = app.session.live.as_mut().unwrap();
        let entry = session.messages.entry(chat_id).or_default();
        for i in 0..249 {
            entry.push((
                BASE_TS + 10 + i64::from(i),
                Message::theirs(
                    crate::live::message_id(CHAT_JID, &format!("f{i}")),
                    "Sender",
                    "filler",
                    "..",
                ),
            ));
        }
    }
    app.session.event_batch.flush_pending = true;
    app.session.event_batch.flush_step = FlushStep::SortMessages;
    let mut echo = Message::mine(
        crate::live::message_id(CHAT_JID, "echo-1"),
        "echo".to_owned(),
        String::new(),
    );
    echo.delivery = Some(core::model::Delivery::Sending);
    app.push_local_message(chat_id, BASE_TS + 300, echo);
    app.apply_keep_changed(chat_id, mid, "x1", true);
    {
        let session = app.session.live.as_ref().unwrap();
        assert_eq!(
            session.flags.get(&mid).copied().unwrap_or(0) & store::FLAG_KEPT,
            store::FLAG_KEPT,
            "control: the session word carries the keep"
        );
    }
    app.expire_disappearing_messages(BASE_TS as u64 + 200);
    assert_eq!(
        app.session.event_batch.store_writes.len(),
        1,
        "the expiry pass must spare the kept row's queued write"
    );
}

/// The same late keep must land on the
/// archived row at the deferred flush.
#[test]
pub(super) fn a_keep_after_the_drain_keeps_the_archived_flag() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let mut msg =
        LiveMessage::text("x1", CHAT_JID, Some("Sender".to_owned()), "secret", BASE_TS, false);
    msg.expires_at = BASE_TS + 100;
    app.session.event_batch.active = true;
    app.apply_message_upsert(&msg);
    let mid = crate::live::message_id(CHAT_JID, "x1");
    {
        let session = app.session.live.as_mut().unwrap();
        let entry = session.messages.entry(chat_id).or_default();
        for i in 0..249 {
            entry.push((
                BASE_TS + 10 + i64::from(i),
                Message::theirs(
                    crate::live::message_id(CHAT_JID, &format!("f{i}")),
                    "Sender",
                    "filler",
                    "..",
                ),
            ));
        }
    }
    app.session.event_batch.flush_pending = true;
    app.session.event_batch.flush_step = FlushStep::SortMessages;
    let mut echo = Message::mine(
        crate::live::message_id(CHAT_JID, "echo-1"),
        "echo".to_owned(),
        String::new(),
    );
    echo.delivery = Some(core::model::Delivery::Sending);
    app.push_local_message(chat_id, BASE_TS + 300, echo);
    app.apply_keep_changed(chat_id, mid, "x1", true);
    app.session.event_batch.flush_step = FlushStep::StoreWrites;
    app.finish_event_batch();
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let rows = store.messages(CHAT_JID).unwrap();
    let kept = rows.iter().find(|(m, _)| m.body == "secret");
    assert!(kept.is_some(), "the row is archived");
    assert!(kept.unwrap().1 & store::FLAG_KEPT != 0, "and it is archived as kept");
}

/// A star landing AFTER the trim drained a
/// queued row reaches the archive at the flush: the
/// change writes through to the drain snapshot the
/// flush resolves from.
#[test]
pub(super) fn a_star_after_the_drain_reaches_the_archive() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let msg = LiveMessage::text(
        "post-drain-star",
        CHAT_JID,
        Some("Sender".to_owned()),
        "post drain star",
        BASE_TS,
        false,
    );
    app.session.event_batch.active = true;
    app.apply_message_upsert(&msg);
    let mid = crate::live::message_id(CHAT_JID, "post-drain-star");
    {
        let session = app.session.live.as_mut().unwrap();
        let entry = session.messages.entry(chat_id).or_default();
        for i in 0..249 {
            entry.push((
                BASE_TS + 10 + i64::from(i),
                Message::theirs(
                    crate::live::message_id(CHAT_JID, &format!("f{i}")),
                    "Sender",
                    "filler",
                    "..",
                ),
            ));
        }
    }
    app.session.event_batch.flush_pending = true;
    app.session.event_batch.flush_step = FlushStep::SortMessages;
    let mut echo = Message::mine(
        crate::live::message_id(CHAT_JID, "echo-1"),
        "echo".to_owned(),
        String::new(),
    );
    echo.delivery = Some(core::model::Delivery::Sending);
    app.push_local_message(chat_id, BASE_TS + 300, echo);
    assert!(
        !app.session.live.as_ref().unwrap().messages[&chat_id].iter().any(|(_, m)| m.id == mid),
        "control: the trim drained the row"
    );
    app.apply_star_changed(chat_id, mid, "post-drain-star", true);
    app.session.event_batch.flush_step = FlushStep::StoreWrites;
    app.finish_event_batch();
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let rows = store.messages(CHAT_JID).unwrap();
    let row = rows.iter().find(|(m, _)| m.body == "post drain star");
    assert!(row.is_some(), "the drained row is archived");
    assert!(row.unwrap().1 & store::FLAG_STARRED != 0, "and it is archived as starred");
}

/// A star CLEARED after the drain is not
/// resurrected from the frozen snapshot at the flush.
#[test]
pub(super) fn an_unstar_after_the_drain_does_not_resurrect_the_star() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let msg = LiveMessage::text(
        "post-drain-unstar",
        CHAT_JID,
        Some("Sender".to_owned()),
        "post drain unstar",
        BASE_TS,
        false,
    );
    app.session.event_batch.active = true;
    app.apply_message_upsert(&msg);
    let mid = crate::live::message_id(CHAT_JID, "post-drain-unstar");
    app.apply_star_changed(chat_id, mid, "post-drain-unstar", true);
    {
        let session = app.session.live.as_mut().unwrap();
        let entry = session.messages.entry(chat_id).or_default();
        for i in 0..249 {
            entry.push((
                BASE_TS + 10 + i64::from(i),
                Message::theirs(
                    crate::live::message_id(CHAT_JID, &format!("f{i}")),
                    "Sender",
                    "filler",
                    "..",
                ),
            ));
        }
    }
    app.session.event_batch.flush_pending = true;
    app.session.event_batch.flush_step = FlushStep::SortMessages;
    let mut echo = Message::mine(
        crate::live::message_id(CHAT_JID, "echo-1"),
        "echo".to_owned(),
        String::new(),
    );
    echo.delivery = Some(core::model::Delivery::Sending);
    app.push_local_message(chat_id, BASE_TS + 300, echo);
    assert!(
        !app.session.live.as_ref().unwrap().messages[&chat_id].iter().any(|(_, m)| m.id == mid),
        "control: the trim drained the row"
    );
    app.apply_star_changed(chat_id, mid, "post-drain-unstar", false);
    app.session.event_batch.flush_step = FlushStep::StoreWrites;
    app.finish_event_batch();
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let rows = store.messages(CHAT_JID).unwrap();
    let row = rows.iter().find(|(m, _)| m.body == "post drain unstar");
    assert!(row.is_some(), "the drained row is archived");
    assert!(row.unwrap().1 & store::FLAG_STARRED == 0, "and the cleared star stays cleared");
}

/// An unkeep landing after the drain is
/// honored at the flush instead of archiving the keep
/// bit from the frozen snapshot.
#[test]
pub(super) fn an_unkeep_after_the_drain_does_not_archive_the_keep_bit() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let mut msg = LiveMessage::text(
        "post-drain-unkeep",
        CHAT_JID,
        Some("Sender".to_owned()),
        "post drain unkeep",
        BASE_TS,
        false,
    );
    msg.expires_at = BASE_TS + 100;
    app.session.event_batch.active = true;
    app.apply_message_upsert(&msg);
    let mid = crate::live::message_id(CHAT_JID, "post-drain-unkeep");
    app.apply_keep_changed(chat_id, mid, "post-drain-unkeep", true);
    {
        let session = app.session.live.as_mut().unwrap();
        let entry = session.messages.entry(chat_id).or_default();
        for i in 0..249 {
            entry.push((
                BASE_TS + 10 + i64::from(i),
                Message::theirs(
                    crate::live::message_id(CHAT_JID, &format!("f{i}")),
                    "Sender",
                    "filler",
                    "..",
                ),
            ));
        }
    }
    app.session.event_batch.flush_pending = true;
    app.session.event_batch.flush_step = FlushStep::SortMessages;
    let mut echo = Message::mine(
        crate::live::message_id(CHAT_JID, "echo-1"),
        "echo".to_owned(),
        String::new(),
    );
    echo.delivery = Some(core::model::Delivery::Sending);
    app.push_local_message(chat_id, BASE_TS + 300, echo);
    assert!(
        !app.session.live.as_ref().unwrap().messages[&chat_id].iter().any(|(_, m)| m.id == mid),
        "control: the trim drained the row"
    );
    app.apply_keep_changed(chat_id, mid, "post-drain-unkeep", false);
    app.session.event_batch.flush_step = FlushStep::StoreWrites;
    app.finish_event_batch();
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let rows = store.messages(CHAT_JID).unwrap();
    let row = rows.iter().find(|(m, _)| m.body == "post drain unkeep");
    assert!(row.is_some(), "the drained row is archived");
    assert!(row.unwrap().1 & store::FLAG_KEPT == 0, "and the unkeep is honored");
}

/// A re-upsert of a message revoked in a
/// previous session keeps the deleted placeholder: the
/// placement folds the archive's FLAG_DELETED into the
/// resolved word, so the mirror and the preview never
/// quote the revoked body again.
#[test]
pub(super) fn a_reupsert_of_a_previously_revoked_message_keeps_the_placeholder() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let msg = LiveMessage::text(
        "revoked-before-restart",
        CHAT_JID,
        Some("Sender".to_owned()),
        "revoked secret",
        BASE_TS + 100,
        false,
    );
    {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store.upsert_message(&msg, store::FLAG_DELETED).unwrap();
        assert_eq!(
            store.message_flags(CHAT_JID, "revoked-before-restart").unwrap() & store::FLAG_DELETED,
            store::FLAG_DELETED,
            "control: the archive carries the tombstone"
        );
    }
    tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    drain_all(&mut app, &ctx);
    let mid = crate::live::message_id(CHAT_JID, "revoked-before-restart");
    let mirror = &app.session.live.as_ref().unwrap().messages[&chat_id];
    let row = mirror.iter().find(|(_, m)| m.id == mid).expect("the row is mirrored");
    assert!(row.1.deleted, "the re-upserted row stays deleted in the mirror");
    let preview = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.id == chat_id)
        .map(|c| c.preview.clone())
        .unwrap_or_default();
    assert_ne!(preview, "revoked secret", "the preview never quotes the revoked body");
}

/// A retention trim during a deferred flush
/// that drains the preview memo's source retargets the
/// memo, so the surviving newest message's later edits
/// keep moving the preview in the mirror and the
/// archive.
#[test]
pub(super) fn a_trim_during_a_deferred_flush_keeps_survivor_edits_fresh() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.session.event_batch.active = true;
    // The drained message stamps BELOW the surviving newest
    // filler (BASE_TS + 258): the trim drops it from the mirror
    // only, never from the archive, so a stamp above the
    // survivor's would keep it the chat's newest message and
    // the flush's preview recheck would rightly restore its
    // preview over the survivor's edit (the archive-only newer
    // row owns the preview; see
    // a_lone_older_upsert_keeps_the_archive_only_newer_preview).
    app.apply_message_upsert(&LiveMessage::text(
        "trim-memo-newest",
        CHAT_JID,
        Some("Sender".to_owned()),
        "newest body",
        BASE_TS + 100,
        false,
    ));
    {
        let session = app.session.live.as_mut().unwrap();
        let entry = session.messages.entry(chat_id).or_default();
        for i in 0..249 {
            entry.push((
                BASE_TS + 10 + i64::from(i),
                Message::theirs(
                    crate::live::message_id(CHAT_JID, &format!("f{i}")),
                    "Sender",
                    "filler",
                    "..",
                ),
            ));
        }
    }
    app.session.event_batch.flush_pending = true;
    app.session.event_batch.flush_step = FlushStep::SortMessages;
    let mut echo = Message::mine(
        crate::live::message_id(CHAT_JID, "echo-1"),
        "echo".to_owned(),
        String::new(),
    );
    echo.delivery = Some(core::model::Delivery::Sending);
    // The echo stamps below the surviving newest filler
    // (BASE_TS + 258): stamped above it, the echo itself
    // would be the legitimate preview source and the
    // survivor's edit could not move the preview.
    app.push_local_message(chat_id, BASE_TS + 200, echo);
    let newest_mid = crate::live::message_id(CHAT_JID, "trim-memo-newest");
    assert!(
        !app.session.live.as_ref().unwrap().messages[&chat_id]
            .iter()
            .any(|(_, m)| m.id == newest_mid),
        "control: the trim drained the memo's source"
    );
    // The memo itself must already name the surviving newest
    // filler here: the f248 upsert below would repair a stale
    // memo on its own through the normal upsert preview path,
    // so only this check catches a trim that never retargeted.
    assert_eq!(
        app.chatlist.preview_sources.get(&chat_id).map(|(ts, id, _)| (*ts, *id)),
        Some((BASE_TS + 258, crate::live::message_id(CHAT_JID, "f248"))),
        "the trim retargeted the preview memo to the surviving newest filler"
    );
    app.finish_event_batch();
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "f248",
        CHAT_JID,
        Some("Sender".to_owned()),
        "survivor edited",
        BASE_TS + 258,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    let preview = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.id == chat_id)
        .map(|c| c.preview.clone())
        .unwrap_or_default();
    assert_eq!(preview, "survivor edited", "the surviving newest edit moves the preview");
}


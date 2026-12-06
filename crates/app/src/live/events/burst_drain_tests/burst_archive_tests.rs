// Burst-drain tests: archive, delete, edit, pin, revoke and star landings under a full event burst.

/// The audit's freeze scenario, shrunk: a 600-message history
/// burst must spread over several frames (never all in the
/// first), lose nothing, and keep arrival order. Completeness
/// lives in the archive: the batch flush writes every row
/// through before the retention trim runs, so the mirror and
/// the rendered conversation hold the retained window (the
/// newest rows, ) while the archive holds all.
#[test]
pub(super) fn burst_drains_over_multiple_frames_in_order() {
    const TOTAL: i64 = 600;
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    for i in 0..TOTAL {
        tx.send(incoming(&format!("m{i}"), BASE_TS + i)).unwrap();
    }

    app.poll_backend(&ctx);
    let after_first = stored_messages(&app).len();
    assert!(
        after_first <= MAX_EVENTS_PER_FRAME,
        "one frame must stay within its budget, applied {after_first}"
    );
    assert!(after_first < TOTAL as usize, "the burst must not land in a single frame");
    assert!(ctx.has_requested_repaint(), "the remainder schedules its next frame");

    drain_all(&mut app, &ctx);
    let archived =
        app.session.live.as_ref().unwrap().store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    assert_eq!(archived.len(), TOTAL as usize, "no event was dropped");
    assert_eq!(archived.first().unwrap().0.body, "message m0");
    assert_eq!(archived.last().unwrap().0.body, format!("message m{}", TOTAL - 1));
    let stored = stored_messages(&app);
    assert_eq!(stored.len(), MIRROR_RETENTION_BACKGROUND, "the mirror holds its window");
    assert!(stored.windows(2).all(|w| w[0].0 < w[1].0), "messages end up sorted by timestamp");
    assert_eq!(
        stored.first().unwrap().1.body,
        format!("message m{}", TOTAL as usize - MIRROR_RETENTION_BACKGROUND),
        "the window starts at the oldest retained message"
    );
    assert_eq!(stored.last().unwrap().1.body, format!("message m{}", TOTAL - 1));
    let chat = app.chatlist.chats.iter().find(|c| c.id == jid_id(CHAT_JID)).unwrap();
    assert_eq!(chat.unread, u32::try_from(TOTAL).unwrap(), "every upsert counted once");
    assert_eq!(
        app.conversation.conversation.len(),
        MIRROR_RETENTION_BACKGROUND,
        "the open conversation is rebuilt from the window"
    );
}

/// The flag word the archive holds for one message of
/// this module's chat, read straight from the store.
fn archived_flags(app: &App, protocol_id: &str) -> i64 {
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    store
        .messages(CHAT_JID)
        .unwrap()
        .into_iter()
        .find(|(m, _)| m.id == protocol_id)
        .expect("the message reached the archive")
        .1
}

/// A message filed in a batch burst and drained
/// by the same flush's retention trim must keep its star
/// and pin in the archive. The trim removes the drained
/// rows' flag-map entries before the flush's write step
/// resolves flags, so the write must resolve from the
/// trim's snapshot, not the emptied map. The batch is
/// applied directly so the construction is exact: one
/// batch, one flush, the trim inside it.
#[test]
pub(super) fn burst_trimmed_in_the_same_flush_keeps_star_and_pin_flags() {
    const TOTAL: i64 = 300;
    let (mut app, _tx, ctx, _cmd_rx) = live_app();
    app.session.event_batch.active = true;
    for i in 0..TOTAL {
        let mut msg = LiveMessage::text(
            format!("m{i}"),
            CHAT_JID,
            Some("Sender".to_owned()),
            format!("message m{i}"),
            BASE_TS + i,
            false,
        );
        // The drained prefix of the flush (the oldest rows,
        // m0..m49 with a 250 window over 300 filed): one
        // starred, one pinned, one both, one at the drain
        // boundary. m50 is the first retained row and m299
        // sits deep inside the window: both are controls the
        // flag map always covered.
        if i == 0 || i == 2 || i == 49 || i == 50 || i == 299 {
            msg.starred = true;
        }
        if i == 1 || i == 2 {
            msg.pinned = true;
        }
        app.apply_event(&ctx, BackendEvent::MessageUpsert(msg));
    }
    // A star that lands inside the same batch, for a
    // message filed unstarred into the drained prefix: the
    // flag write-through finds no archive row yet, so the
    // flush's write is the only landing, and it must carry
    // the star the map held at drain time.
    app.apply_event(
        &ctx,
        BackendEvent::StarChanged {
            chat_jid: CHAT_JID.to_owned(),
            message_id: "m3".to_owned(),
            starred: true,
        },
    );
    for _ in 0..64 {
        if !app.session.event_batch.active && !app.session.event_batch.flush_pending {
            break;
        }
        app.finish_event_batch();
    }
    let archived =
        app.session.live.as_ref().unwrap().store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    assert_eq!(archived.len(), TOTAL as usize, "the archive holds the whole burst");
    assert_eq!(
        stored_messages(&app).len(),
        MIRROR_RETENTION_BACKGROUND,
        "the flush's trim really drained the prefix in the same flush"
    );
    assert_eq!(archived_flags(&app, "m0"), store::FLAG_STARRED, "starred at filing, drained");
    assert_eq!(archived_flags(&app, "m1"), store::FLAG_PINNED_MESSAGE, "pinned at filing, drained");
    assert_eq!(
        archived_flags(&app, "m2"),
        store::FLAG_STARRED | store::FLAG_PINNED_MESSAGE,
        "starred and pinned at filing, drained"
    );
    assert_eq!(
        archived_flags(&app, "m3"),
        store::FLAG_STARRED,
        "starred inside the batch, drained"
    );
    assert_eq!(archived_flags(&app, "m49"), store::FLAG_STARRED, "starred at the drain boundary");
    assert_eq!(
        archived_flags(&app, "m50"),
        store::FLAG_STARRED,
        "the first retained row keeps its star"
    );
    assert_eq!(
        archived_flags(&app, "m299"),
        store::FLAG_STARRED,
        "the in-window control keeps its star"
    );
    assert_eq!(archived_flags(&app, "m4"), 0, "an unflagged drained row stays unflagged");
}

/// The same message queued twice in one
/// batch (an overlapping history page, a receipt-driven
/// re-upsert) must keep its flags even when the flush's
/// trim drained it. The trim snapshot is consumed by the
/// first copy's flag resolution; the winning second copy
/// must share that resolution, not fall through to the
/// emptied flag map and store 0 over it. Same
/// construction as the H-1 test, with the drained prefix's
/// flagged message filed a second time late in the batch.
#[test]
pub(super) fn burst_trimmed_message_queued_twice_keeps_its_flags() {
    const TOTAL: i64 = 300;
    let (mut app, _tx, ctx, _cmd_rx) = live_app();
    app.session.event_batch.active = true;
    let flagged = |id: &str, ts: i64| {
        let mut msg = LiveMessage::text(
            id.to_owned(),
            CHAT_JID,
            Some("Sender".to_owned()),
            format!("message {id}"),
            ts,
            false,
        );
        msg.starred = true;
        msg.pinned = true;
        msg
    };
    for i in 0..TOTAL {
        if i == 0 {
            app.apply_event(&ctx, BackendEvent::MessageUpsert(flagged("m0", BASE_TS)));
        } else {
            app.apply_event(
                &ctx,
                BackendEvent::MessageUpsert(LiveMessage::text(
                    format!("m{i}"),
                    CHAT_JID,
                    Some("Sender".to_owned()),
                    format!("message m{i}"),
                    BASE_TS + i,
                    false,
                )),
            );
        }
    }
    // The duplicate filing of the drained message, as an
    // overlapping page or a re-upsert in the same burst
    // delivers it: a second queued copy of m0.
    app.apply_event(&ctx, BackendEvent::MessageUpsert(flagged("m0", BASE_TS)));
    for _ in 0..64 {
        if !app.session.event_batch.active && !app.session.event_batch.flush_pending {
            break;
        }
        app.finish_event_batch();
    }
    let archived =
        app.session.live.as_ref().unwrap().store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    assert_eq!(archived.len(), TOTAL as usize, "the archive holds the whole burst");
    assert_eq!(
        stored_messages(&app).len(),
        MIRROR_RETENTION_BACKGROUND,
        "the flush's trim really drained the prefix in the same flush"
    );
    assert_eq!(
        archived_flags(&app, "m0"),
        store::FLAG_STARRED | store::FLAG_PINNED_MESSAGE,
        "the duplicated drained message keeps its star and pin"
    );
}

/// A server flag report for a
/// message the session no longer mirrors (its flag-map
/// entry went with the retention trim; the archive row is
/// the only record of its word) must change the one bit in
/// the stored word, not rewrite the word from the session's
/// empty view. The post-trim state is constructed directly:
/// the archive carries STARRED | PINNED and the flag map
/// holds no entry, exactly what the trim leaves behind.
#[test]
pub(super) fn server_flag_report_on_an_unmirrored_message_keeps_its_other_bits() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let mid = message_id(CHAT_JID, "s1");
    let mut msg = LiveMessage::text(
        "s1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "star and pin me",
        BASE_TS,
        false,
    );
    msg.starred = true;
    msg.pinned = true;
    tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        archived_flags(&app, "s1"),
        store::FLAG_STARRED | store::FLAG_PINNED_MESSAGE,
        "the archive holds both bits before the report"
    );
    app.session.live.as_mut().unwrap().flags.remove(&mid);

    tx.send(BackendEvent::StarChanged {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "s1".to_owned(),
        starred: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        archived_flags(&app, "s1"),
        store::FLAG_PINNED_MESSAGE,
        "the unstar clears its own bit and keeps the pin"
    );

    tx.send(BackendEvent::StarChanged {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "s1".to_owned(),
        starred: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        archived_flags(&app, "s1"),
        store::FLAG_STARRED | store::FLAG_PINNED_MESSAGE,
        "the star sets its own bit and keeps the pin"
    );
}

/// A delete-for-everyone on a starred message
/// in a chat that is not open must rebuild the Starred
/// panel's memoized view. The revoke moves no input the
/// old key folded (the starred set, the roster generation,
/// titles, the open conversation); it only adds
/// FLAG_DELETED to the row's flag word, so the word itself
/// rides the key now.
#[test]
pub(super) fn starred_panel_rebuilds_when_a_background_star_is_revoked() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    // The chat is never the open one in this test: its
    // panel rows come from the archive, the surface the
    // memo caches.
    app.chatlist.selected_chat = 0;
    let mid = message_id(CHAT_JID, "s1");
    let mut msg = LiveMessage::text(
        "s1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "a secret worth revoking",
        BASE_TS,
        false,
    );
    msg.starred = true;
    tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    drain_all(&mut app, &ctx);
    let entry = {
        let memo = app.starred_view();
        memo.entries
            .iter()
            .find(|(_, _, m)| m.id == mid)
            .map(|(_, _, m)| (m.body.clone(), m.deleted))
    };
    assert_eq!(
        entry,
        Some(("a secret worth revoking".to_owned(), false)),
        "the panel first shows the starred body, not yet deleted"
    );

    tx.send(BackendEvent::MessageRevoked {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "s1".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let entry = {
        let memo = app.starred_view();
        memo.entries
            .iter()
            .find(|(_, _, m)| m.id == mid)
            .map(|(_, _, m)| (m.body.clone(), m.deleted))
    };
    assert_eq!(
        entry.map(|(_, deleted)| deleted),
        Some(true),
        "after the revoke the panel renders the row deleted, not its body"
    );
}

/// Files one starred message into a background chat, then
/// puts it in the seed-window state: the archive
/// holds the row with its star, but the mirror no longer
/// retains it and the session flag map holds no entry for
/// it, exactly what the staged seed leaves for a starred
/// message older than the newest 250 of its chat and what
/// the trim leaves behind as the mirror slides. Returns
/// the message's app id.
pub(super) fn seed_unmirrored_star(
    app: &mut App,
    tx: &std::sync::mpsc::Sender<BackendEvent>,
    ctx: &egui::Context,
) -> u64 {
    let mid = message_id(CHAT_JID, "s1");
    let mut msg = LiveMessage::text(
        "s1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "an old star outside the window",
        BASE_TS,
        false,
    );
    msg.starred = true;
    tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    drain_all(app, ctx);
    assert_eq!(
        archived_flags(app, "s1"),
        store::FLAG_STARRED,
        "the archive holds the star before the surgery"
    );
    let chat_id = jid_id(CHAT_JID);
    let session = app.session.live.as_mut().unwrap();
    session.flags.remove(&mid);
    if let Some(msgs) = session.messages.get_mut(&chat_id) {
        msgs.retain(|(_, m)| m.id != mid);
    }
    assert!(
        !session.flags.contains_key(&mid)
            && session
                .messages
                .get(&chat_id)
                .is_none_or(|msgs| msgs.iter().all(|(_, m)| m.id != mid)),
        "the message now stands entry-less and unmirrored"
    );
    mid
}

/// An unstar from another
/// device for a starred message outside the seed window.
/// The flag write-through clears the star in the archive,
/// but the session flag map ends byte-identical (the entry
/// is created at zero, cleared, and removed again), so
/// before the fix no input the Starred panel's memo folds
/// moved and the panel kept showing the star for the rest
/// of the session.
#[test]
pub(super) fn starred_panel_rebuilds_when_an_unmirrored_star_is_unstarred() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    app.chatlist.selected_chat = 0;
    let mid = seed_unmirrored_star(&mut app, &tx, &ctx);
    let key_before = app.starred_key();
    {
        let memo = app.starred_view();
        assert!(
            memo.entries.iter().any(|(_, _, m)| m.id == mid),
            "the panel first shows the archived star"
        );
    }

    tx.send(BackendEvent::StarChanged {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "s1".to_owned(),
        starred: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(archived_flags(&app, "s1"), 0, "the unstar landed in the archive");
    assert_ne!(app.starred_key(), key_before, "the memo key moved on the unstar");
    let memo = app.starred_view();
    assert!(
        memo.entries.iter().all(|(_, _, m)| m.id != mid),
        "the rebuilt panel no longer shows the unstarred message"
    );
}

/// Unstarring from the Starred panel reaches a star the
/// loaded conversation never saw: the panel lists stars
/// the archive holds, so the row's message is not in
/// memory, and before the fix the unstar returned
/// silently and the row stayed put. The seed strips the
/// protocol identity too (the mirror inserted it when
/// the star first arrived), so the toggle must recover
/// it from the archive: the StarMessage it sends has to
/// carry the archived chat JID, the protocol ID, and
/// `star: false`, or the unstar would clear only the
/// local flag while WhatsApp kept the star.
#[test]
pub(super) fn starred_panel_unstar_removes_an_unmirrored_star() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    app.chatlist.selected_chat = 0;
    let mid = seed_unmirrored_star(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    // The seed's drain auto-selected the chat and synced
    // its conversation from the mirror, so the working
    // copies still hold the row: reset them too, the same
    // stranded-state surgery the archive-pass test uses,
    // so the row resolves only from the archive.
    app.chatlist.selected_chat = 0;
    app.conversation.conversation.clear();
    if let Some(chat) = app.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
        chat.messages.retain(|m| m.id != mid);
    }
    app.session.protocol_ids.remove(&mid);
    app.session.live.as_mut().unwrap().jids.remove(&chat_id);
    assert!(
        !app.session.protocol_ids.contains_key(&mid)
            && !app.session.live.as_ref().unwrap().jids.contains_key(&chat_id),
        "the star now stands with no protocol identity to send with"
    );
    {
        let memo = app.starred_view();
        assert!(
            memo.entries.iter().any(|(_, _, m)| m.id == mid),
            "the panel first shows the archived star"
        );
    }
    app.media_hub_toggle_star(chat_id, mid);
    let sent: Vec<BackendCommand> = std::iter::from_fn(|| cmd_rx.try_recv().ok()).collect();
    let star = sent.iter().find_map(|c| match c {
        BackendCommand::StarMessage { chat_jid, message_id, star, .. } => {
            Some((chat_jid.clone(), message_id.clone(), *star))
        }
        _ => None,
    });
    assert_eq!(
        star,
        Some((CHAT_JID.to_owned(), "s1".to_owned(), false)),
        "the unstar reaches WhatsApp with the archived identity: {sent:?}"
    );
    assert_eq!(archived_flags(&app, "s1"), 0, "the unstar cleared the stored star");
    let memo = app.starred_view();
    assert!(
        memo.entries.iter().all(|(_, _, m)| m.id != mid),
        "the rebuilt panel no longer shows the unstarred message"
    );
}

/// A delete-for-me on another
/// device for a starred message outside the seed window.
/// The adoption deletes the archive row, and the forgotten
/// message's only flag-map contact is a no-op remove, so
/// before the fix the memo kept displaying a message the
/// user removed from their account on every device, body
/// included, for the rest of the session.
#[test]
pub(super) fn starred_panel_rebuilds_when_an_unmirrored_star_is_deleted_for_me() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    app.chatlist.selected_chat = 0;
    let mid = seed_unmirrored_star(&mut app, &tx, &ctx);
    let key_before = app.starred_key();
    {
        let memo = app.starred_view();
        assert!(
            memo.entries.iter().any(|(_, _, m)| m.id == mid),
            "the panel first shows the archived star"
        );
    }

    tx.send(BackendEvent::MessageDeletedForMe {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "s1".to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let archived =
        app.session.live.as_ref().unwrap().store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    assert!(archived.is_empty(), "the delete removed the archive row");
    assert_ne!(app.starred_key(), key_before, "the memo key moved on the delete");
    let memo = app.starred_view();
    assert!(
        memo.entries.iter().all(|(_, _, m)| m.id != mid),
        "the rebuilt panel no longer shows the deleted message"
    );
}

/// A starred disappearing message outside the
/// seed window, past its timer. Neither expiry mechanism
/// can reach it (the index path verifies against the
/// mirror and drops the pair; the reconciliation scan reads
/// the mirror only), so before the fix the archive row, and
/// with it the panel row and the search hit, lived forever.
/// The archive-side pass on the reconciliation cadence
/// deletes the row by its own stamp.
#[test]
pub(super) fn stranded_expired_star_is_deleted_by_the_archive_pass() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    app.chatlist.selected_chat = 0;
    let mid = message_id(CHAT_JID, "s1");
    let mut msg = LiveMessage::text(
        "s1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "stranded timed secret",
        BASE_TS,
        false,
    );
    msg.starred = true;
    msg.expires_at = BASE_TS + 100;
    tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    drain_all(&mut app, &ctx);
    // The seed-window surgery, as in seed_unmirrored_star:
    // the archive holds the row, the mirror and the flag
    // map hold nothing for it. The drain auto-selected the
    // chat and synced its conversation from the mirror, so
    // the selection and the working copy are reset too:
    // the stranded state the seed leaves is a chat nobody
    // opened, whose row no working copy holds either.
    let chat_id = jid_id(CHAT_JID);
    {
        let session = app.session.live.as_mut().unwrap();
        session.flags.remove(&mid);
        if let Some(msgs) = session.messages.get_mut(&chat_id) {
            msgs.retain(|(_, m)| m.id != mid);
        }
    }
    app.chatlist.selected_chat = 0;
    app.conversation.conversation.clear();
    assert_eq!(archived_flags(&app, "s1"), store::FLAG_STARRED);
    {
        let memo = app.starred_view();
        assert!(
            memo.entries.iter().any(|(_, _, m)| m.id == mid),
            "the panel first shows the archived star"
        );
    }
    let key_before = app.starred_key();

    app.expire_disappearing_messages(u64::try_from(BASE_TS + 200).unwrap());

    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    assert!(
        store.messages(CHAT_JID).unwrap().is_empty(),
        "the archive pass deleted the stranded expired row"
    );
    assert!(
        store.search_messages("stranded timed secret", 10).unwrap().is_empty(),
        "search no longer finds the expired body"
    );
    assert_ne!(app.starred_key(), key_before, "the memo key moved on the pass");
    let memo = app.starred_view();
    assert!(
        memo.entries.iter().all(|(_, _, m)| m.id != mid),
        "the rebuilt panel no longer shows the expired message"
    );
}

/// Global search completeness: the store page is
/// newest-first across every chat, and the app drops the
/// hits of locked chats (and of chats the roster does not
/// hold). A locked chat owning the newest matches must
/// not starve the page: the search widens its fetch until
/// the cap of valid hits is filled or the store runs out.
#[test]
fn global_search_pages_past_locked_hits() {
    let (mut app, _tx, _ctx, _cmd_rx) = live_app();
    const LOCKED_JID: &str = "6281111111111@s.whatsapp.net";
    const OPEN_JID: &str = "6282222222222@s.whatsapp.net";
    let locked_id = jid_id(LOCKED_JID);
    let open_id = jid_id(OPEN_JID);
    let mut locked_chat = core::model::demo_announcement_chat();
    locked_chat.id = locked_id;
    locked_chat.locked = true;
    locked_chat.title = "Locked".to_owned();
    let mut open_chat = core::model::demo_announcement_chat();
    open_chat.id = open_id;
    open_chat.title = "Open".to_owned();
    app.chatlist.chats = vec![locked_chat, open_chat];
    {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        let mut batch: Vec<(LiveMessage, i64)> = Vec::new();
        for i in 0..150i64 {
            batch.push((
                LiveMessage::text(
                    format!("lock{i}"),
                    LOCKED_JID,
                    Some("Sender".to_owned()),
                    "zebra in the locked chat",
                    BASE_TS + 10_000 + i,
                    false,
                ),
                0,
            ));
        }
        for i in 0..3i64 {
            batch.push((
                LiveMessage::text(
                    format!("open{i}"),
                    OPEN_JID,
                    Some("Sender".to_owned()),
                    "zebra in the open chat",
                    BASE_TS + i,
                    false,
                ),
                0,
            ));
        }
        store.upsert_messages(&batch).unwrap();
    }
    app.chatlist.search = "zebra".to_owned();
    app.refresh_global_search();
    assert_eq!(
        app.panels.global_search.hits.len(),
        3,
        "the open chat's hits survive a locked chat owning the newest matches"
    );
    assert!(
        app.panels.global_search.hits.iter().all(|h| h.chat_id == open_id),
        "no locked hit is shown"
    );
    assert!(!app.panels.global_search.capped, "the store was exhausted, not capped");
}

/// A kept disappearing message the backend
/// redelivers while the session flag map holds no entry
/// for it (beyond the seed window, or trimmed) keeps its
/// archive row through the expiry pass: the placement
/// folds the archive's stored keep bit into the flag
/// word, so the mirror copy reads kept and never enters
/// the expiry work set whose key deletion has no keep
/// guard of its own.
#[test]
pub(super) fn a_reupserted_kept_message_is_not_expired_out_of_the_archive() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let mut kept = LiveMessage::text("k1", CHAT_JID, None, "kept secret", BASE_TS, false);
    kept.expires_at = BASE_TS + 100;
    {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store.upsert_message(&kept, store::FLAG_KEPT).unwrap();
    }
    tx.send(BackendEvent::MessageUpsert(kept)).unwrap();
    drain_all(&mut app, &ctx);
    app.expire_disappearing_messages(u64::try_from(BASE_TS + 200).unwrap());
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let rows = store.messages(CHAT_JID).unwrap();
    assert!(rows.iter().any(|(m, _)| m.id == "k1"), "the kept row survives the expiry pass");
}

/// A receipt advances the mirror row and
/// the archive, and the chat row's preview ticks must
/// follow: the row paints preview_delivery alone and
/// no paired upsert ever resyncs it.
#[test]
fn a_receipt_advances_the_chat_rows_preview_ticks() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    let mut mine = LiveMessage::text("proto-tick", CHAT_JID, None, "hello", BASE_TS, true);
    mine.delivery = Some(backend::DeliveryState::Sent);
    tx.send(BackendEvent::MessageUpsert(mine)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(chat.preview_delivery, Some(core::model::Delivery::Sent), "control");
    tx.send(BackendEvent::Receipt {
        chat_jid: CHAT_JID.to_owned(),
        message_ids: vec!["proto-tick".to_owned()],
        kind: backend::ReceiptKind::Read,
        at: BASE_TS + 30,
        actor: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(
        chat.preview_delivery,
        Some(core::model::Delivery::Read),
        "the row's ticks follow the receipt"
    );
}

/// The receipt leg
/// dies when the preview was recomputed from the
/// archive (which removes the preview-source memo) and
/// the mirror is later refilled by paging (which does
/// not restore the memo): the receipt advances the
/// mirror row but the chat row's ticks stay at Sent.
/// Fixtures as in
/// a_receipt_advances_the_chat_rows_preview_ticks, with
/// the archive seeded directly in the shape.
#[test]
fn a_receipt_after_an_archive_refresh_and_a_paging_refill_advances_the_preview_ticks() {
    // A JID of this test's own: the harness archive file
    // is shared across the suite's runs in one process,
    // and a sibling receipt test archives a same-named
    // row for the shared chat already read.
    const TICK_JID: &str = "555@s.whatsapp.net";
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(TICK_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(TICK_JID);
    // Seed the archive directly: an older incoming row
    // and the newest own row, neither of them mirrored.
    let older =
        LiveMessage::text("proto-old", TICK_JID, Some("Sender".to_owned()), "old", BASE_TS, false);
    let mut newest = LiveMessage::text("proto-tick", TICK_JID, None, "hello", BASE_TS + 60, true);
    newest.delivery = Some(backend::DeliveryState::Sent);
    {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store.upsert_message(&older, 0).unwrap();
        store.upsert_message(&newest, 0).unwrap();
    }
    // The scenario is a chat whose rows live beyond
    // the mirror: stage that state directly (the
    // harness fixture may hold rows of its own for the
    // chat, which would take the mirror branch instead).
    if let Some(session) = app.session.live.as_mut() {
        session.messages.remove(&chat_id);
    }
    // Delete-for-me on the unmirrored older row: the
    // preview is recomputed from the archive, and the
    // refresh removes the preview-source memo.
    tx.send(BackendEvent::MessageDeletedForMe {
        chat_jid: TICK_JID.to_owned(),
        message_id: "proto-old".to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    {
        let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
        assert_eq!(chat.preview, "hello", "control: the refresh rebuilt the preview");
        assert!(chat.preview_mine, "control: the preview is the own row");
        assert_eq!(
            chat.preview_delivery,
            Some(core::model::Delivery::Sent),
            "control: the row carries the archived row's ticks"
        );
    }
    assert!(
        !app.chatlist.preview_sources.contains_key(&chat_id),
        "control: the archive refresh removed the memo"
    );
    // Page the archive back into the mirror; the refill
    // restores the row but not the memo.
    assert_eq!(app.load_older_from_store(chat_id), 1, "the refill pages one row");
    {
        let session = app.session.live.as_ref().unwrap();
        let rows = session.messages.get(&chat_id).expect("the mirror holds rows again");
        assert!(
            rows.iter().any(|(_, m)| m.id == message_id(TICK_JID, "proto-tick")),
            "the refill landed the proto-tick row"
        );
    }
    assert!(
        !app.chatlist.preview_sources.contains_key(&chat_id),
        "the refill does not restore the memo"
    );
    tx.send(BackendEvent::Receipt {
        chat_jid: TICK_JID.to_owned(),
        message_ids: vec!["proto-tick".to_owned()],
        kind: backend::ReceiptKind::Read,
        at: BASE_TS + 90,
        actor: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    {
        let session = app.session.live.as_ref().unwrap();
        let row = session.messages[&chat_id]
            .iter()
            .find(|(_, m)| m.id == message_id(TICK_JID, "proto-tick"))
            .expect("the mirror row exists");
        assert_eq!(
            row.1.delivery,
            Some(Delivery::Read),
            "control: the receipt applied to the mirror row"
        );
    }
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(
        chat.preview_delivery,
        Some(core::model::Delivery::Read),
        "the row's ticks follow the receipt"
    );
}

/// The mirror removal refresh writes the
/// preview in the one-line form every other writer
/// keeps: a multi-line survivor is flattened, in the
/// row and in its archived copy.
#[test]
fn a_removal_refresh_flattens_a_multiline_survivors_preview() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "survivor",
        CHAT_JID,
        None,
        "line one\nline two",
        BASE_TS,
        false,
    )))
    .unwrap();
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "newest",
        CHAT_JID,
        None,
        "newest",
        BASE_TS + 60,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    assert_eq!(app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview, "newest");
    tx.send(BackendEvent::MessageDeletedForMe {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "newest".to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(chat.preview, "line one line two", "the row's preview is flattened");
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let archived = store.chats().unwrap();
    let row = archived.iter().find(|c| c.jid == CHAT_JID).expect("the chat is archived");
    assert_eq!(row.preview, "line one line two", "the archived preview is flattened");
}

/// A server pin report for the unmirrored
/// kept message creates a PARTIAL session flag entry
/// (the pin bit only, no keep bit), and the
/// entry-absence gate then skipped the keep fold on
/// the message's re-upsert. The fold now keys on the
/// resolved word lacking the keep bit, so the row
/// still survives the expiry pass.
#[test]
pub(super) fn a_flag_report_for_an_unmirrored_kept_message_keeps_it_through_reupsert_and_expiry() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let mut kept = LiveMessage::text("k1", CHAT_JID, None, "kept secret", BASE_TS, false);
    kept.expires_at = BASE_TS + 100;
    {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store.upsert_message(&kept, store::FLAG_KEPT).unwrap();
    }
    tx.send(BackendEvent::MessagePinChanged {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "k1".to_owned(),
        pinned: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let mid = message_id(CHAT_JID, "k1");
    assert_eq!(
        app.session.live.as_ref().unwrap().flags.get(&mid).copied(),
        Some(store::FLAG_PINNED_MESSAGE),
        "the pin report left a partial entry without the keep bit"
    );
    assert_eq!(archived_flags(&app, "k1"), store::FLAG_KEPT | store::FLAG_PINNED_MESSAGE);
    tx.send(BackendEvent::MessageUpsert(kept)).unwrap();
    drain_all(&mut app, &ctx);
    app.expire_disappearing_messages(u64::try_from(BASE_TS + 200).unwrap());
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let rows = store.messages(CHAT_JID).unwrap();
    assert!(rows.iter().any(|(m, _)| m.id == "k1"), "the kept row survives the expiry pass");
}

/// Seeds a saved download and a cached playback file for
/// one message in the real data dir, under the stem the
/// removal helpers match. Leftover from an earlier run goes first.
pub(super) fn seed_media_files(chat_jid: &str, message_id: &str) -> (PathBuf, PathBuf) {
    let data_dir = backend::data_dir();
    backend::remove_download_for_message(&data_dir, chat_jid, message_id);
    let stem = backend::downloaded_media_stem(chat_jid, message_id);
    let download = data_dir.join("downloads").join(format!("{stem}.bin"));
    let cache = data_dir.join("video-cache").join(format!("{stem}.mp4"));
    std::fs::create_dir_all(download.parent().expect("the downloads dir")).unwrap();
    std::fs::create_dir_all(cache.parent().expect("the cache dir")).unwrap();
    std::fs::write(&download, b"media").unwrap();
    std::fs::write(&cache, b"media").unwrap();
    (download, cache)
}

/// The archive expiry pass deletes the
/// row of an expired message outside the mirror window;
/// the row's saved download and cached playback file go
/// with it (privacy audit A3), as they do on the mirror
/// path. Before the fix the pass returned only a count,
/// so neither call site could name the rows whose files
/// had to go, and the plaintext files stayed for the
/// life of the install. A kept row past its timer and
/// an unexpired row keep their rows and their files.
#[test]
pub(super) fn archive_pass_removes_the_expired_rows_media_files() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    app.chatlist.selected_chat = 0;
    for (pid, expires) in [("dl1", BASE_TS + 100), ("dl2", BASE_TS + 100), ("dl3", 4_000_000_000)] {
        let mut msg = LiveMessage::text(
            pid,
            CHAT_JID,
            Some("Sender".to_owned()),
            format!("timed {pid}"),
            BASE_TS,
            false,
        );
        msg.expires_at = expires;
        tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    }
    drain_all(&mut app, &ctx);
    // The keep lands on dl2's archive row, the way a
    // keep-in-chat toggle lands it.
    {
        let session = app.session.live.as_ref().unwrap();
        let store = session.store.as_ref().unwrap();
        assert!(store.update_message_flag(CHAT_JID, "dl2", store::FLAG_KEPT, true).unwrap());
    }
    // The seed-window surgery, as in
    // seed_unmirrored_star: the archive holds the rows,
    // the mirror and the flag map hold nothing for them.
    let chat_id = jid_id(CHAT_JID);
    let mids: Vec<u64> =
        ["dl1", "dl2", "dl3"].iter().map(|pid| message_id(CHAT_JID, pid)).collect();
    {
        let session = app.session.live.as_mut().unwrap();
        for mid in &mids {
            session.flags.remove(mid);
        }
        if let Some(msgs) = session.messages.get_mut(&chat_id) {
            msgs.retain(|(_, m)| !mids.contains(&m.id));
        }
    }
    app.chatlist.selected_chat = 0;
    app.conversation.conversation.clear();
    let (dl1_download, dl1_cache) = seed_media_files(CHAT_JID, "dl1");
    let (dl2_download, dl2_cache) = seed_media_files(CHAT_JID, "dl2");
    let (dl3_download, dl3_cache) = seed_media_files(CHAT_JID, "dl3");

    app.expire_disappearing_messages(u64::try_from(BASE_TS + 200).unwrap());

    assert!(!dl1_download.exists(), "the expired row's saved download is removed");
    assert!(!dl1_cache.exists(), "the expired row's cached playback file is removed");
    assert!(dl2_download.exists() && dl2_cache.exists(), "the kept row's files survive");
    assert!(dl3_download.exists() && dl3_cache.exists(), "the unexpired row's files survive");
    let archived =
        app.session.live.as_ref().unwrap().store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    let ids: Vec<&str> = archived.iter().map(|(m, _)| m.id.as_str()).collect();
    assert_eq!(ids, ["dl2", "dl3"], "only the expired unkept row left the archive");
    // Leave no seeded files behind for other tests.
    backend::remove_download_for_message(&backend::data_dir(), CHAT_JID, "dl2");
    backend::remove_download_for_message(&backend::data_dir(), CHAT_JID, "dl3");
}

/// A settled revoke takes the message's
/// saved download and cached playback file with it
/// (privacy audit A3), as every other deletion verb does.
/// Before the fix apply_revoke tombstoned the mirror entry
/// and persisted FLAG_DELETED but touched no file, and a
/// revoked message in a chat without a timer never becomes
/// expiry-due, so no later pass could reach the files.
/// An author's revoke of a mirrored message first.
#[test]
pub(super) fn settled_revoke_removes_the_messages_media_files() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    app.chatlist.selected_chat = 0;
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "rv1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "a video worth revoking",
        BASE_TS,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    let (download, cache) = seed_media_files(CHAT_JID, "rv1");

    tx.send(BackendEvent::MessageRevoked {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "rv1".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);

    assert_eq!(
        archived_flags(&app, "rv1"),
        store::FLAG_DELETED,
        "the tombstone landed in the archive"
    );
    assert!(!download.exists(), "the revoked message's saved download is removed");
    assert!(!cache.exists(), "the revoked message's cached playback file is removed");
}

/// The same
/// settle for a message the mirror no longer retains. The
/// removal resolves the chat JID and protocol ID through
/// the session's own maps, so the row's files go even
/// though no mirror entry names the message.
#[test]
pub(super) fn settled_revoke_removes_an_unmirrored_messages_media_files() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    app.chatlist.selected_chat = 0;
    let mid = message_id(CHAT_JID, "rv2");
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "rv2",
        CHAT_JID,
        Some("Sender".to_owned()),
        "an old video worth revoking",
        BASE_TS,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    // The seed-window surgery, as in seed_unmirrored_star:
    // the archive holds the row, the mirror and the flag
    // map hold nothing for it. The protocol ID entry
    // stays: filing put it there, and only the expiry and
    // delete-for-me paths ever drop it.
    let chat_id = jid_id(CHAT_JID);
    {
        let session = app.session.live.as_mut().unwrap();
        session.flags.remove(&mid);
        if let Some(msgs) = session.messages.get_mut(&chat_id) {
            msgs.retain(|(_, m)| m.id != mid);
        }
    }
    app.chatlist.selected_chat = 0;
    app.conversation.conversation.clear();
    let (download, cache) = seed_media_files(CHAT_JID, "rv2");

    tx.send(BackendEvent::MessageRevoked {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "rv2".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);

    assert_eq!(
        archived_flags(&app, "rv2"),
        store::FLAG_DELETED,
        "the tombstone landed in the archive"
    );
    assert!(!download.exists(), "the revoked message's saved download is removed");
    assert!(!cache.exists(), "the revoked message's cached playback file is removed");
}

/// The same
/// removal runs when the backend confirms my revoke. A
/// revoke the server rejects restores the message and
/// keeps its files, because the removal lives at the
/// settled-event site the failure path never reaches.
#[test]
pub(super) fn own_revoke_settle_removes_files_and_failed_revoke_keeps_them() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    for pid in ["rv3", "rv4"] {
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            pid,
            CHAT_JID,
            None,
            "my own video",
            BASE_TS,
            true,
        )))
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.chatlist.selected_chat = chat_id;
    app.sync_conversation();
    assert_eq!(app.conversation.conversation.len(), 2, "the chat is open with both messages");
    let mid3 = message_id(CHAT_JID, "rv3");
    let mid4 = message_id(CHAT_JID, "rv4");
    let (rv3_download, rv3_cache) = seed_media_files(CHAT_JID, "rv3");
    let (rv4_download, rv4_cache) = seed_media_files(CHAT_JID, "rv4");

    app.delete_for_everyone(mid3);
    assert!(
        app.conversation.conversation.iter().find(|m| m.id == mid3).unwrap().deleted,
        "the optimistic apply marks the message deleted"
    );
    tx.send(BackendEvent::MessageRevoked {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "rv3".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(!app.conversation.pending_revokes.contains_key(&mid3), "the wait is settled");
    assert!(!rv3_download.exists(), "the settled revoke's saved download is removed");
    assert!(!rv3_cache.exists(), "the settled revoke's cached playback file is removed");

    app.delete_for_everyone(mid4);
    tx.send(BackendEvent::RevokeMessageFailed {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "rv4".to_owned(),
        message: "Deleting the message failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        !app.conversation.conversation.iter().find(|m| m.id == mid4).unwrap().deleted,
        "the failed revoke restores the message"
    );
    assert!(rv4_download.exists(), "the failed revoke keeps the saved download");
    assert!(rv4_cache.exists(), "the failed revoke keeps the cached playback file");
    // Leave no seeded files behind for other tests.
    backend::remove_download_for_message(&backend::data_dir(), CHAT_JID, "rv4");
}

/// Builds the post-restart state the tests need:
/// an archive holding 300 rows for this module's chat, the
/// oldest of them ("old1") carrying a saved download and a
/// cached playback file, installed into a FRESH app through
/// the real staged seed. The seed window keeps the newest
/// 250 rows, so old1 ends up in the archive alone: no
/// mirror row, no flag entry, and no protocol ID entry,
/// exactly as after a restart before the user pages the
/// chat back. Returns the app, its event channel, and the
/// two seeded file paths.
fn restarted_app_with_stranded_message() -> (
    App,
    std::sync::mpsc::Sender<BackendEvent>,
    egui::Context,
    std::sync::mpsc::Receiver<BackendCommand>,
    std::path::PathBuf,
    std::path::PathBuf,
) {
    let store = store::Store::open_in_memory().unwrap();
    store
        .upsert_chat(&backend::LiveChat {
            jid: CHAT_JID.to_owned(),
            title: "Sender".to_owned(),
            kind: backend::LiveChatKind::Dm,
            preview: String::new(),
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
        .unwrap();
    store
        .upsert_message(
            &LiveMessage::text(
                "old1",
                CHAT_JID,
                Some("Sender".to_owned()),
                "an old video worth revoking",
                BASE_TS,
                false,
            ),
            0,
        )
        .unwrap();
    for i in 1..300i64 {
        store
            .upsert_message(
                &LiveMessage::text(
                    format!("f{i}"),
                    CHAT_JID,
                    Some("Sender".to_owned()),
                    format!("filler {i}"),
                    BASE_TS + i * 60,
                    false,
                ),
                0,
            )
            .unwrap();
    }
    let (download, cache) = seed_media_files(CHAT_JID, "old1");
    let load = crate::live::session::load_archive_snapshot(store);
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let (load_tx, load_rx) = std::sync::mpsc::channel();
    app.session.archive_load = Some(crate::live::PendingArchiveLoad {
        rx: load_rx,
        gen: app.session.archive_load_gen,
        started: std::time::Instant::now(),
    });
    load_tx.send(load).unwrap();
    app.poll_archive_load();
    let mut slices = 0;
    while app.session.live.as_ref().is_some_and(|s| s.pending_archive.is_some()) {
        app.poll_archive_load();
        slices += 1;
        assert!(slices < 1_000, "the staged apply did not terminate");
    }
    assert!(app.session.archive_load.is_none(), "the formal load closed at the finish");
    let chat_id = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "old1");
    let session = app.session.live.as_ref().unwrap();
    assert_eq!(session.messages[&chat_id].len(), 250, "the seed kept only its window");
    assert!(
        session.messages[&chat_id].iter().all(|(_, m)| m.id != mid),
        "the stranded message is not mirrored"
    );
    assert!(
        !app.session.protocol_ids.contains_key(&mid),
        "the seed never created the stranded message's protocol ID entry"
    );
    (app, tx, ctx, cmd_rx, download, cache)
}

/// The post-restart construction the
/// tests could not see. Their unmirrored case was
/// the trim state (filing had created the protocol ID
/// entry, and only the mirror row went away); the seed
/// boundary is a never-create, so a settled revoke for a
/// message beyond the seed window resolved its protocol
/// ID through a map with no entry for it: the flag
/// write-through skipped the archive row and the file
/// removal removed nothing. The event's own ID now lands
/// first, as the sibling settled verbs record it.
#[test]
pub(super) fn settled_revoke_after_restart_removes_files_and_persists_the_tombstone() {
    let (mut app, tx, ctx, _cmd_rx, download, cache) = restarted_app_with_stranded_message();
    assert_eq!(archived_flags(&app, "old1"), 0, "the archive row starts unflagged");

    tx.send(BackendEvent::MessageRevoked {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "old1".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);

    assert_eq!(
        archived_flags(&app, "old1"),
        store::FLAG_DELETED,
        "the tombstone reached the archive row the seed skipped"
    );
    assert!(!download.exists(), "the stranded message's saved download is removed");
    assert!(!cache.exists(), "the stranded message's cached playback file is removed");
}

/// Apply_server_pin_changed had the
/// same never-create shape. It resolved the message
/// through the mirror rows and their bindings and returned
/// early when no row matched, so a pin reported for a
/// message beyond the seed window never reached the
/// archive row either; the message paged in later rendered
/// unpinned while pinned everywhere else. The canonical ID
/// and the binding are now recorded as the other settled
/// verbs record them, and the write-through lands.
#[test]
pub(super) fn server_pin_after_restart_persists_to_the_archive() {
    let (mut app, tx, ctx, _cmd_rx, _download, _cache) = restarted_app_with_stranded_message();

    tx.send(BackendEvent::MessagePinChanged {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "old1".to_owned(),
        pinned: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);

    assert_eq!(
        archived_flags(&app, "old1"),
        store::FLAG_PINNED_MESSAGE,
        "the reported pin reached the archive row the seed skipped"
    );
    // Leave no seeded files behind for other tests.
    backend::remove_download_for_message(&backend::data_dir(), CHAT_JID, "old1");
}

/// the entry-less counterpart of
/// arrival_upsert_keeps_the_known_star: the same uninformed
/// arrival upsert (it reports starred: false without
/// knowing better) aimed at a starred message whose
/// flag-map entry the trim has drained. The merge resolves
/// its word from the map and finds nothing, so before the
/// fix the write carried zero and erased the archive's
/// star wholesale; the store now floors the rewrite's word
/// at the stored word.
#[test]
pub(super) fn arrival_upsert_keeps_an_entry_less_star() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    app.chatlist.selected_chat = 0;
    seed_unmirrored_star(&mut app, &tx, &ctx);
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "s1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "an old star outside the window",
        BASE_TS,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        archived_flags(&app, "s1"),
        store::FLAG_STARRED,
        "the entry-less star survives the uninformed re-file"
    );
}

/// An edit that lands in the same burst as its message's
/// upsert reaches the archive with the message: the copy
/// queued for the flush takes the new body, so the flush
/// cannot cement the pre-edit snapshot over the mirror's
/// edited state.
#[test]
pub(super) fn an_edit_in_the_same_batch_reaches_the_archive() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    tx.send(incoming("edit-1", BASE_TS)).unwrap();
    tx.send(BackendEvent::MessageEdited {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "edit-1".to_owned(),
        new_body: "edited in the same burst".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let stored = stored_messages(&app);
    let mirror = stored.iter().find(|(_, m)| m.id == message_id(CHAT_JID, "edit-1")).unwrap();
    assert_eq!(mirror.1.body, "edited in the same burst", "control: the mirror took the edit");
    let archived =
        app.session.live.as_ref().unwrap().store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    let row = archived.iter().find(|(m, _)| m.id == "edit-1").unwrap();
    assert_eq!(row.0.body, "edited in the same burst", "the archive took the edit too");
    assert!(row.0.edited, "and the archived row carries the edited mark");
}

/// An edit that lands in a later batch than its message's
/// upsert reaches the archive too: the edit updates the
/// archived row in place, so a restart reloads the edited
/// body instead of the pre-edit one.
#[test]
pub(super) fn an_edit_in_a_later_batch_reaches_the_archive() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    tx.send(incoming("edit-2", BASE_TS)).unwrap();
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::MessageEdited {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "edit-2".to_owned(),
        new_body: "edited later".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let archived =
        app.session.live.as_ref().unwrap().store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    let row = archived.iter().find(|(m, _)| m.id == "edit-2").unwrap();
    assert_eq!(row.0.body, "edited later", "the archive took the later edit");
    assert!(row.0.edited, "and the archived row carries the edited mark");
}

/// A receipt and an edit that arrive in the same burst as
/// their message must still find it: batching defers sorts
/// and writes, never the application order.
#[test]
pub(super) fn receipt_and_edit_in_the_same_burst_still_apply() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "mine-1",
        CHAT_JID,
        None,
        "sent from here",
        BASE_TS,
        true,
    )))
    .unwrap();
    tx.send(BackendEvent::Receipt {
        chat_jid: CHAT_JID.to_owned(),
        message_ids: vec!["mine-1".to_owned()],
        kind: ReceiptKind::Read,
        at: BASE_TS + 60,
        actor: None,
    })
    .unwrap();
    tx.send(incoming("theirs-1", BASE_TS + 120)).unwrap();
    tx.send(BackendEvent::MessageEdited {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "theirs-1".to_owned(),
        new_body: "edited in the same burst".to_owned(),
    })
    .unwrap();

    drain_all(&mut app, &ctx);
    let stored = stored_messages(&app);
    assert_eq!(stored.len(), 2);
    let mine = stored.iter().find(|(_, m)| m.body == "sent from here").unwrap();
    assert_eq!(mine.1.delivery, Some(Delivery::Read), "the receipt advanced the message");
    let theirs = stored.iter().find(|(_, m)| m.id == message_id(CHAT_JID, "theirs-1")).unwrap();
    assert_eq!(theirs.1.body, "edited in the same burst");
    assert!(theirs.1.edited);
    let archived =
        app.session.live.as_ref().unwrap().store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    assert_eq!(archived.len(), 2, "both burst messages reached the archive");
}

/// A Read receipt survives a re-upsert of the
/// same message (a reaction, an edit, a history re-delivery)
/// in the mirror and in the archive.
#[test]
pub(super) fn receipt_then_reupsert_keeps_read_ticks() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let upsert = || {
        BackendEvent::MessageUpsert(LiveMessage::text(
            "mine-1",
            CHAT_JID,
            None,
            "sent from here",
            BASE_TS,
            true,
        ))
    };
    tx.send(upsert()).unwrap();
    tx.send(BackendEvent::Receipt {
        chat_jid: CHAT_JID.to_owned(),
        message_ids: vec!["mine-1".to_owned()],
        kind: ReceiptKind::Read,
        at: BASE_TS + 60,
        actor: None,
    })
    .unwrap();
    tx.send(upsert()).unwrap();
    drain_all(&mut app, &ctx);
    let stored = stored_messages(&app);
    let mine = stored.iter().find(|(_, m)| m.body == "sent from here").unwrap();
    assert_eq!(mine.1.delivery, Some(Delivery::Read), "re-upsert must not downgrade Read");
    let archived =
        app.session.live.as_ref().unwrap().store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    let archived_mine = archived.iter().find(|(m, _)| m.id == "mine-1").unwrap();
    assert_eq!(
        archived_mine.0.delivery,
        Some(backend::DeliveryState::Read),
        "the receipt persisted to the archive"
    );
}

/// One group member's Read receipt advances a
/// group message to Delivered at most, never to Read.
#[test]
pub(super) fn group_receipt_from_one_member_caps_at_delivered() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    const GROUP: &str = "120363000000000001@g.us";
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: GROUP.to_owned(),
        title: "Group".to_owned(),
        kind: LiveChatKind::Group,
        preview: String::new(),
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
    }))
    .unwrap();
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "g-1",
        GROUP,
        None,
        "group hello",
        BASE_TS,
        true,
    )))
    .unwrap();
    tx.send(BackendEvent::Receipt {
        chat_jid: GROUP.to_owned(),
        message_ids: vec!["g-1".to_owned()],
        kind: ReceiptKind::Read,
        at: BASE_TS + 60,
        actor: Some("6281111111111@s.whatsapp.net".to_owned()),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let entry = app.session.live.as_ref().unwrap().messages.get(&jid_id(GROUP)).unwrap();
    let mine = entry.iter().find(|(_, m)| m.body == "group hello").unwrap();
    assert_eq!(mine.1.delivery, Some(Delivery::Delivered));
}


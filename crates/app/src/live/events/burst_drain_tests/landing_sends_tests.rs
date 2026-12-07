// Burst-drain tests: sends, send failures, and call and avatar landings under a full event burst.

/// A call record synced from the phone's history
/// lands in the archive and in the Calls panel data, filed
/// under its chat, without any live call taking place.
#[test]
pub(super) fn synced_call_history_lands_in_the_archive_and_panel() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::CallHistoryRecord {
        record: backend::CallRecord {
            id: 0,
            call_id: "synced-1".to_owned(),
            chat_jid: CHAT_JID.to_owned(),
            video: true,
            outgoing: false,
            missed: true,
            duration_secs: 0,
            started_at: BASE_TS - 86_400,
        },
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let history = archived_calls(&app);
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].call_id, "synced-1");
    assert!(history[0].missed && history[0].video);
    assert_eq!(app.calls.live_entries.len(), 1);
    assert_eq!(app.calls.live_entries[0].chat_id, jid_id(CHAT_JID));
    assert!(app.calls.live_entries[0].missed);
}

/// The phone's favorites list is adopted as the
/// complete set: listed chats become favorites in the mirror
/// and the archive, and a later sync that omits a chat
/// un-favorites it.
#[test]
pub(super) fn favorites_sync_adopts_the_complete_phone_set() {
    const OTHER: &str = "6289999999999@s.whatsapp.net";
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    tx.send(dm_upsert(OTHER)).unwrap();
    tx.send(BackendEvent::FavoritesSync { chat_jids: vec![CHAT_JID.to_owned()] }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(chat_of(&app, jid_id(CHAT_JID)).favorite);
    assert!(!chat_of(&app, jid_id(OTHER)).favorite);
    let stored =
        app.session.live.as_ref().unwrap().store.as_ref().unwrap().chat_favorites().unwrap();
    assert_eq!(stored, vec![CHAT_JID.to_owned()]);
    tx.send(BackendEvent::FavoritesSync { chat_jids: vec![OTHER.to_owned()] }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(!chat_of(&app, jid_id(CHAT_JID)).favorite, "omission un-favorites");
    assert!(chat_of(&app, jid_id(OTHER)).favorite);
}

/// Avatar events drive the cache lifecycle: bytes
/// are staged and archived, a change event drops both, and a
/// missing answer records the negative in both places.
#[test]
pub(super) fn avatar_events_cache_invalidate_and_negative() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::AvatarBytes {
        jid: CHAT_JID.to_owned(),
        picture_id: Some("pic-1".to_owned()),
        bytes: png_bytes(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    {
        let session = app.session.live.as_ref().unwrap();
        assert!(session.avatar_bytes.contains_key(CHAT_JID), "bytes staged for painting");
        let store = session.store.as_ref().unwrap();
        let (_, bytes, _) = store.avatar(CHAT_JID).unwrap().unwrap();
        assert!(bytes.is_some(), "bytes archived for the next launch");
    }
    tx.send(BackendEvent::AvatarChanged { jid: CHAT_JID.to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    {
        let session = app.session.live.as_ref().unwrap();
        assert!(!session.avatar_bytes.contains_key(CHAT_JID), "a change drops the photo");
        let store = session.store.as_ref().unwrap();
        assert!(store.avatar(CHAT_JID).unwrap().is_none(), "and its archive row");
    }
    tx.send(BackendEvent::AvatarMissing { jid: CHAT_JID.to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(session.avatar_missing.contains_key(CHAT_JID), "the negative is remembered");
    let store = session.store.as_ref().unwrap();
    let (_, bytes, _) = store.avatar(CHAT_JID).unwrap().unwrap();
    assert!(bytes.is_none(), "the negative is archived without bytes");
}

/// An unanswered picture lookup (transport failure, or a
/// LID whose mapping is still unknown) must not latch the
/// in-flight mark for the whole session: the outcome event
/// clears it, records no persisted miss, and the answered
/// outcomes clear it too, so the negative's 24-hour re-ask
/// can fire. Before the fix the mark was only ever removed
/// by a picture change, so one failure froze the avatar
/// until restart.
#[test]
pub(super) fn avatar_outcomes_clear_the_in_flight_mark() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    {
        let session = app.session.live.as_mut().unwrap();
        session.avatar_requested.insert(CHAT_JID.to_owned());
    }
    tx.send(BackendEvent::AvatarUnavailable { jid: CHAT_JID.to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    {
        let session = app.session.live.as_ref().unwrap();
        assert!(!session.avatar_requested.contains(CHAT_JID), "unavailable clears the mark");
        let store = session.store.as_ref().unwrap();
        assert!(store.avatar(CHAT_JID).unwrap().is_none(), "no miss is persisted");
    }
    {
        let session = app.session.live.as_mut().unwrap();
        session.avatar_requested.insert(CHAT_JID.to_owned());
    }
    tx.send(BackendEvent::AvatarMissing { jid: CHAT_JID.to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(!session.avatar_requested.contains(CHAT_JID), "an answer clears the mark");
    assert!(session.avatar_missing.contains_key(CHAT_JID), "the miss is remembered");
}

/// Avatar bytes that do not decode must record a
/// negative, like the unavailable and staged-bytes paths:
/// otherwise the in-flight mark clears with no negative
/// anywhere and every later paint re-sends FetchAvatar,
/// an unbounded re-request loop for the whole session.
/// The negative is the rate-limited form (backdated like
/// AvatarUnavailable), so a picture change, which drops
/// the negative through drop_avatar, still lets the next
/// paint fetch again, and a later decodable answer still
/// lands and clears the negative.
#[test]
pub(super) fn undecodable_avatar_bytes_record_a_negative_and_do_not_refetch() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    {
        let session = app.session.live.as_mut().unwrap();
        session.avatar_requested.insert(CHAT_JID.to_owned());
    }
    tx.send(BackendEvent::AvatarBytes {
        jid: CHAT_JID.to_owned(),
        picture_id: None,
        bytes: b"not an image".to_vec(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    {
        let session = app.session.live.as_ref().unwrap();
        assert!(!session.avatar_requested.contains(CHAT_JID), "the answer clears the mark");
        assert!(
            session.avatar_missing.contains_key(CHAT_JID),
            "the undecodable answer records a negative"
        );
        assert!(
            app.media
                .avatar_decode_failed
                .contains(&(CHAT_JID.to_owned(), crate::media::byte_fingerprint(b"not an image"))),
            "the decode failure is recorded against the bytes that failed"
        );
        assert!(!session.avatar_bytes.contains_key(CHAT_JID), "bad bytes are never staged");
    }
    // Repeated paints dispatch no further fetch.
    app.ensure_avatar(&ctx, CHAT_JID);
    app.ensure_avatar(&ctx, CHAT_JID);
    let fetches = cmd_rx
        .try_iter()
        .filter(|cmd| matches!(cmd, BackendCommand::FetchAvatar { .. }))
        .count();
    assert_eq!(fetches, 0, "no FetchAvatar is re-sent while the negative stands");
    // A picture change drops the negative: the next paint
    // fetches exactly once, and the in-flight mark then
    // suppresses further paints.
    tx.send(BackendEvent::AvatarChanged { jid: CHAT_JID.to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    app.ensure_avatar(&ctx, CHAT_JID);
    app.ensure_avatar(&ctx, CHAT_JID);
    let fetches = cmd_rx
        .try_iter()
        .filter(|cmd| matches!(cmd, BackendCommand::FetchAvatar { .. }))
        .count();
    assert_eq!(fetches, 1, "a picture change lets exactly one refetch through");
    // A later decodable answer lands and clears the negative.
    tx.send(BackendEvent::AvatarBytes {
        jid: CHAT_JID.to_owned(),
        picture_id: Some("pic-2".to_owned()),
        bytes: png_bytes(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(!session.avatar_missing.contains_key(CHAT_JID), "a good answer clears the negative");
    assert!(session.avatar_bytes.contains_key(CHAT_JID), "the good bytes are staged");
}

/// A generic backend error must not mark an in-flight
/// send failed: the error arm carries every remaining
/// failure, and an unrelated one (a rename, a lookup) says
/// nothing about the send. Even a worded error that names
/// sending is not a send outcome anymore: chat send
/// failures arrive typed as MessageSendFailed, and only
/// that event marks an echo.
#[test]
pub(super) fn unrelated_backend_errors_leave_pending_sends_alone() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    {
        let session = app.session.live.as_mut().unwrap();
        let echo = Message {
            delivery: Some(Delivery::Sending),
            ..Message::mine(9_000_001, "on its way".to_owned(), "…")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS, echo));
    }
    let delivery_of =
        |app: &App| app.session.live.as_ref().unwrap().messages[&chat_id][0].1.delivery;
    tx.send(BackendEvent::Error { message: "Renaming the group failed: boom".to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        delivery_of(&app),
        Some(Delivery::Sending),
        "an unrelated error is not a send outcome"
    );
    tx.send(BackendEvent::Error { message: "Sending failed: boom".to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        delivery_of(&app),
        Some(Delivery::Sending),
        "a worded error is not a send outcome either; the typed event is"
    );
}

/// A MessageSendFailed binds per chat. Two chats
/// hold pending echoes, the other chat's echo OLDER than
/// the named chat's; the failure for one chat fails only
/// its own echo (the old global-oldest binding would have
/// failed the other chat's), and the notice is the
/// localized sentence for the failure kind.
#[test]
pub(super) fn send_failure_binds_to_its_own_chat_only() {
    const OTHER_JID: &str = "6289999999999@s.whatsapp.net";
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    tx.send(dm_upsert(OTHER_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let other_id = jid_id(OTHER_JID);
    {
        let session = app.session.live.as_mut().unwrap();
        // The other chat's echo is the globally oldest:
        // exactly the row the old binding would have failed.
        let older = Message {
            delivery: Some(Delivery::Sending),
            ..Message::mine(9_000_002, "other chat first".to_owned(), "…")
        };
        session.messages.entry(other_id).or_default().push((BASE_TS, older));
        let newer = Message {
            delivery: Some(Delivery::Sending),
            ..Message::mine(9_000_003, "this chat second".to_owned(), "…")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS + 60, newer));
    }
    tx.send(BackendEvent::MessageSendFailed {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "3EB0FA11URE0000000001".to_owned(),
        failure: backend::SendFailure {
            kind: backend::SendFailureKind::Timeout,
            stage: backend::SendFailureStage::Write,
        },
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert_eq!(
        session.messages[&chat_id][0].1.delivery,
        Some(Delivery::Failed),
        "the named chat's echo fails"
    );
    assert_eq!(
        session.messages[&other_id][0].1.delivery,
        Some(Delivery::Sending),
        "the other chat's older echo is untouched"
    );
    assert_eq!(
        app.notice_str(),
        Some(crate::i18n::t("notice.send_failed_timeout").as_str()),
        "the notice is the localized timeout sentence for the failure kind"
    );
}

/// A failed comment echo's body must not come back as a
/// plain composer draft: the comment target is not
/// restored with it, so the draft's Send would publish
/// the text as an ordinary message instead of a comment
/// on its post (CodeRabbit #127). The failed echo stays
/// in the conversation and its Resend is the comment
/// retry. A failed plain text keeps the existing draft
/// restoration.
#[test]
pub(super) fn failed_comment_body_does_not_return_as_a_plain_draft() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    // The harness app loads the machine's persisted settings,
    // which an earlier run may have left holding a draft for
    // this chat (the plain leg below persists one itself):
    // start from a known-empty draft so the assertions judge
    // only this test's failures.
    app.conversation.composer.draft.clear();
    app.conversation.composer.chat_drafts.remove(&chat_id);
    let failure = |message_id: &str| BackendEvent::MessageSendFailed {
        chat_jid: CHAT_JID.to_owned(),
        message_id: message_id.to_owned(),
        failure: backend::SendFailure {
            kind: backend::SendFailureKind::Offline,
            stage: backend::SendFailureStage::Write,
        },
    };
    let draft_holds = |app: &App, body: &str| {
        app.conversation.composer.draft == body
            || app.conversation.composer.chat_drafts.get(&chat_id).is_some_and(|d| d == body)
    };
    {
        let session = app.session.live.as_mut().unwrap();
        let mut echo = Message {
            delivery: Some(Delivery::Sending),
            ..Message::mine(9_000_011, "a comment that failed".to_owned(), "…")
        };
        echo.comment_parent = Some(42);
        session.messages.entry(chat_id).or_default().push((BASE_TS, echo));
    }
    tx.send(failure("3EB0FA11URE0000000011")).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.session.live.as_ref().unwrap().messages[&chat_id][0].1.delivery,
        Some(Delivery::Failed),
        "the comment echo itself still fails in place"
    );
    assert!(
        !draft_holds(&app, "a comment that failed"),
        "the failed comment's body must not become a plain draft"
    );

    // The plain-text control: the same failure restores
    // the body to the draft as before.
    {
        let session = app.session.live.as_mut().unwrap();
        let echo = Message {
            delivery: Some(Delivery::Sending),
            ..Message::mine(9_000_012, "a text that failed".to_owned(), "…")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS + 60, echo));
    }
    tx.send(failure("3EB0FA11URE0000000012")).unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        draft_holds(&app, "a text that failed"),
        "a failed plain text still restores its draft"
    );
    // The restoration persisted the draft to the machine's
    // settings file: scrub it back out so a later test's
    // fresh app does not load this test's draft.
    app.conversation.composer.draft.clear();
    app.conversation.composer.chat_drafts.remove(&chat_id);
    let _ = app.persist_settings();
}

/// Resend re-dispatches a failed text echo's send
/// under the echo's OWN protocol ID (the ID its failure
/// bound, so a retry after a post-write timeout is a
/// duplicate the recipient dedupes, not a second copy) and
/// flips the same echo back to Sending; a message that is
/// not failed, and a failed media echo (no retained bytes),
/// dispatch nothing.
#[test]
pub(super) fn resend_redispatches_a_failed_text_echo_only() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.chatlist.selected_chat = chat_id;
    {
        let session = app.session.live.as_mut().unwrap();
        let failed = Message {
            delivery: Some(Delivery::Failed),
            ..Message::mine(9_000_006, "send me again".to_owned(), "…")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS, failed));
        let mut media = Message::mine(9_000_007, String::new(), "…");
        media.kind = MessageKind::Image { caption: String::new(), view_once: false };
        media.delivery = Some(Delivery::Failed);
        session.messages.entry(chat_id).or_default().push((BASE_TS + 60, media));
    }
    // The failure that marked the echo bound its protocol
    // ID, the binding a same-ID resend reuses.
    app.session.protocol_ids.insert(9_000_006, "3EB0RESEND000000000001".to_owned());
    assert!(app.resend_failed_message(9_000_006), "a failed text echo resends");
    match cmd_rx.try_recv() {
        Ok(BackendCommand::SendText { chat_jid, send_id, body, .. }) => {
            assert_eq!(chat_jid, CHAT_JID);
            assert_eq!(body, "send me again");
            assert_eq!(
                send_id.as_deref(),
                Some("3EB0RESEND000000000001"),
                "the retry carries the original send's protocol ID"
            );
        }
        other => panic!("expected a same-ID SendText, got {other:?}"),
    }
    let session = app.session.live.as_ref().unwrap();
    assert_eq!(
        session.messages[&chat_id][0].1.delivery,
        Some(Delivery::Sending),
        "the same echo is pending again"
    );
    assert!(!app.resend_failed_message(9_000_006), "a pending echo does not resend twice");
    assert!(!app.resend_failed_message(9_000_007), "a media echo retains no bytes to resend");
    assert!(cmd_rx.try_recv().is_err(), "the refused resends sent nothing");
}

/// A resend whose dispatch fails (the backend worker is
/// gone) reports failure, not success: the echo stays
/// Failed, nothing leaves, and the dispatch error notice
/// `send_backend_outcome` installed stands, so the banner
/// that offered Retry keeps its error (and its Retry)
/// instead of vanishing on a click that sent nothing.
#[test]
pub(super) fn resend_reports_failure_when_the_dispatch_fails() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.chatlist.selected_chat = chat_id;
    {
        let session = app.session.live.as_mut().unwrap();
        let failed = Message {
            delivery: Some(Delivery::Failed),
            ..Message::mine(9_000_008, "retry me".to_owned(), "…")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS, failed));
    }
    app.session.protocol_ids.insert(9_000_008, "3EB0RESEND000000000002".to_owned());
    // The backend dies before the retry's dispatch: the
    // send fails at the channel and flows through
    // `send_backend_outcome`'s real error path.
    crate::live::session::fail_backend_send_after(0);
    assert!(
        !app.resend_failed_message(9_000_008),
        "a resend that never left reports failure"
    );
    assert!(cmd_rx.try_recv().is_err(), "the failed dispatch sent nothing");
    let session = app.session.live.as_ref().unwrap();
    assert_eq!(
        session.messages[&chat_id][0].1.delivery,
        Some(Delivery::Failed),
        "the echo stays Failed, so it can be resent again"
    );
    let notice = app.shell.notice.as_ref().expect("the dispatch error notice stands");
    assert_eq!(
        notice.text,
        crate::i18n::t("notice.dispatch_failed"),
        "the error the banner shows is the dispatch failure"
    );
}

/// A Failed echo is unconfirmed, not dead.
/// When the backend's own upsert for the same protocol ID
/// lands later (the send had in fact reached the server),
/// the upsert takes the Failed echo's slot: one row, under
/// the protocol ID, in the confirmed state.
#[test]
pub(super) fn failed_echo_reconciles_with_a_later_upsert() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    {
        let session = app.session.live.as_mut().unwrap();
        let failed = Message {
            delivery: Some(Delivery::Failed),
            ..Message::mine(9_000_020, "landed anyway".to_owned(), "\u{2026}")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS, failed));
    }
    // The binding the failure event recorded: this synthetic
    // echo is the send that carried proto-landed-1.
    app.session.protocol_ids.insert(9_000_020, "proto-landed-1".to_owned());
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "proto-landed-1",
        CHAT_JID,
        None,
        "landed anyway",
        BASE_TS,
        true,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    let rows = &app.session.live.as_ref().unwrap().messages[&chat_id];
    assert_eq!(rows.len(), 1, "the upsert reconciles the echo, never duplicates it");
    assert_eq!(rows[0].1.id, message_id(CHAT_JID, "proto-landed-1"));
    assert_eq!(
        rows[0].1.delivery,
        Some(Delivery::Sent),
        "the confirmed state replaces the unconfirmed failure"
    );
}

/// A delivery receipt carrying the protocol
/// ID of a Failed echo filed under that ID (the compose-time
/// text path) advances the echo itself to the receipt's
/// state: the failure was a post-write timeout and the
/// message had landed.
#[test]
pub(super) fn failed_echo_reconciles_with_a_later_receipt() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "proto-landed-2");
    {
        let session = app.session.live.as_mut().unwrap();
        let failed = Message {
            delivery: Some(Delivery::Failed),
            ..Message::mine(mid, "landed anyway".to_owned(), "\u{2026}")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS, failed));
    }
    tx.send(BackendEvent::Receipt {
        chat_jid: CHAT_JID.to_owned(),
        message_ids: vec!["proto-landed-2".to_owned()],
        kind: ReceiptKind::Delivered,
        at: BASE_TS + 30,
        actor: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let rows = &app.session.live.as_ref().unwrap().messages[&chat_id];
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1.delivery, Some(Delivery::Delivered));
}

/// When the confirmed row was already filed
/// under the protocol ID (an upsert that arrived while the
/// echo could not be matched), a later receipt collapses
/// the leftover Failed echo into it: one row remains, in
/// the receipt's state, and the position index still
/// resolves it.
#[test]
pub(super) fn receipt_collapses_a_failed_echo_duplicate() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "proto-landed-3");
    {
        let session = app.session.live.as_mut().unwrap();
        let confirmed = Message {
            delivery: Some(Delivery::Sent),
            ..Message::mine(mid, "twice on paper".to_owned(), "10:00")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS, confirmed));
        let failed = Message {
            delivery: Some(Delivery::Failed),
            ..Message::mine(9_000_021, "twice on paper".to_owned(), "\u{2026}")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS, failed));
    }
    app.session.protocol_ids.insert(9_000_021, "proto-landed-3".to_owned());
    tx.send(BackendEvent::Receipt {
        chat_jid: CHAT_JID.to_owned(),
        message_ids: vec!["proto-landed-3".to_owned()],
        kind: ReceiptKind::Delivered,
        at: BASE_TS + 30,
        actor: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_mut().unwrap();
    let rows = &session.messages[&chat_id];
    assert_eq!(rows.len(), 1, "the failed duplicate collapses into the confirmed row");
    assert_eq!(rows[0].1.id, mid);
    assert_eq!(rows[0].1.delivery, Some(Delivery::Delivered));
    let session = app.session.live.as_mut().unwrap();
    assert_eq!(
        session.message_position(chat_id, mid),
        Some(0),
        "the index resolves the surviving row after the collapse"
    );
}

/// A failed text send restores its body into the
/// chat's composer draft when that draft is empty, and
/// never overwrites text typed since. The failed chat here
/// is not the open one, so the restore lands in the parked
/// draft map, the same persistence a typed draft uses.
#[test]
pub(super) fn send_failure_restores_the_text_into_an_empty_draft_only() {
    const OTHER_JID: &str = "6289999999999@s.whatsapp.net";
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    tx.send(dm_upsert(OTHER_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let other_id = jid_id(OTHER_JID);
    let fail = |tx: &std::sync::mpsc::Sender<BackendEvent>, message_id: &str| {
        tx.send(BackendEvent::MessageSendFailed {
            chat_jid: OTHER_JID.to_owned(),
            message_id: message_id.to_owned(),
            failure: backend::SendFailure {
                kind: backend::SendFailureKind::Offline,
                stage: backend::SendFailureStage::Other,
            },
        })
        .unwrap();
    };
    {
        let session = app.session.live.as_mut().unwrap();
        let echo = Message {
            delivery: Some(Delivery::Sending),
            ..Message::mine(9_000_004, "restore me".to_owned(), "…")
        };
        session.messages.entry(other_id).or_default().push((BASE_TS, echo));
    }
    fail(&tx, "3EB0FA11URE0000000002");
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.conversation.composer.chat_drafts.get(&other_id).map(String::as_str),
        Some("restore me"),
        "the failed text returns to its chat's draft"
    );
    // A second failure for the same chat, with a draft the
    // user has since typed, leaves that draft alone.
    {
        let session = app.session.live.as_mut().unwrap();
        let echo = Message {
            delivery: Some(Delivery::Sending),
            ..Message::mine(9_000_005, "do not restore over".to_owned(), "…")
        };
        session.messages.entry(other_id).or_default().push((BASE_TS + 60, echo));
    }
    app.conversation.composer.chat_drafts.insert(other_id, "typed since".to_owned());
    fail(&tx, "3EB0FA11URE0000000003");
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.conversation.composer.chat_drafts.get(&other_id).map(String::as_str),
        Some("typed since"),
        "a non-empty draft is never clobbered"
    );
}

/// A picture negative recorded for a LID identity while its
/// LID-to-phone mapping was unknown may be a LID-form miss
/// rather than a true absence: when the mapping is learned
/// (the healer broadcasts the phone-formatted name for the
/// LID), the negative is dropped so the next paint retries
/// the fetch, which now resolves under the phone form.
#[test]
pub(super) fn learned_lid_mapping_drops_the_avatar_negative() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let lid = "123456789012345@lid";
    tx.send(BackendEvent::AvatarMissing { jid: lid.to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.session.live.as_ref().unwrap().avatar_missing.contains_key(lid),
        "the negative is remembered"
    );
    tx.send(BackendEvent::SenderNamed {
        sender_jid: lid.to_owned(),
        name: "+628123456789".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(!session.avatar_missing.contains_key(lid), "the mapping drops the negative");
    let store = session.store.as_ref().unwrap();
    assert!(store.avatar(lid).unwrap().is_none(), "and its archive row");
}

/// The defect behind the owner's largest group
/// showing its raw JID: a live upsert titled with the raw
/// identifier must not re-stamp a healed group title, in the
/// mirror or the archive, while a resolved rename still
/// lands.
#[test]
pub(super) fn healed_group_title_survives_a_raw_live_upsert() {
    const GROUP: &str = "120363412811529147@g.us";
    let group_upsert = |title: &str| {
        BackendEvent::ChatUpsert(LiveChat {
            jid: GROUP.to_owned(),
            title: title.to_owned(),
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
        })
    };
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(group_upsert("Grup Kebesaran")).unwrap();
    drain_all(&mut app, &ctx);
    tx.send(group_upsert("120363412811529147")).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_of(&app, jid_id(GROUP)).title, "Grup Kebesaran");
    let stored = app.session.live.as_ref().unwrap().store.as_ref().unwrap().chats().unwrap();
    assert_eq!(stored.iter().find(|c| c.jid == GROUP).unwrap().title, "Grup Kebesaran");
    tx.send(group_upsert("Grup Kebesaran Baru")).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_of(&app, jid_id(GROUP)).title, "Grup Kebesaran Baru");
}

/// A session that starts on an empty archive
/// leaves the selection at the sentinel (0); the first
/// chat to land must become the open conversation, or the
/// shell's fallback header sits over a stream that never
/// loads (every sync keys on the raw selection id) until
/// the user clicks the row. Later chats never move the
/// adopted selection.
#[test]
pub(super) fn first_chat_landing_adopts_the_selection() {
    let upsert = |jid: &str, title: &str| {
        BackendEvent::ChatUpsert(LiveChat {
            jid: jid.to_owned(),
            title: title.to_owned(),
            kind: LiveChatKind::Dm,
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
    };
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    app.chatlist.selected_chat = 0;
    app.chatlist.chats.clear();
    app.conversation.conversation.clear();
    tx.send(upsert(CHAT_JID, "First Chat")).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.chatlist.selected_chat, jid_id(CHAT_JID), "the first chat is adopted");
    // A message for the adopted chat reaches the open
    // conversation with no click anywhere.
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "m-adopt-1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "hello".to_owned(),
        BASE_TS + 1,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.conversation.conversation.len(), 1, "the adopted chat's stream loads");
    // A second chat landing later never steals it.
    const OTHER: &str = "6289999999999@s.whatsapp.net";
    tx.send(upsert(OTHER, "Second Chat")).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.chatlist.selected_chat, jid_id(CHAT_JID), "the selection stays adopted");
}

/// v1.6.12: the identity discipline on titles. A direct
/// chat's arrival upsert titles from the sender's push name;
/// once the session directory knows the saved name, arrivals
/// must not downgrade the title back to the push name. A
/// heal rename never replaces a resolved title, an
/// authoritative rename does (mirror and archive), a title
/// healed to the formatted phone number still upgrades to a
/// name, and a channel's healed name never enters the person
/// directory.
#[test]
pub(super) fn dm_titles_follow_the_identity_discipline() {
    let dm_upsert_title = |title: &str| {
        BackendEvent::ChatUpsert(LiveChat {
            jid: CHAT_JID.to_owned(),
            title: title.to_owned(),
            kind: LiveChatKind::Dm,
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
    };
    let stored_title = |app: &App| {
        app.session
            .live
            .as_ref()
            .unwrap()
            .store
            .as_ref()
            .unwrap()
            .chats()
            .unwrap()
            .iter()
            .find(|c| c.jid == CHAT_JID)
            .unwrap()
            .title
            .clone()
    };
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    // The chat arrives titled by the push name; the saved
    // name is learned (a history payload or contact update
    // broadcasts it), and the next push-name arrival must
    // not downgrade the title.
    tx.send(dm_upsert_title("Push Sarah")).unwrap();
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::SenderNamed {
        sender_jid: CHAT_JID.to_owned(),
        name: "Saved Sarah".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    tx.send(dm_upsert_title("Push Sarah")).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_of(&app, jid_id(CHAT_JID)).title, "Saved Sarah");
    assert_eq!(stored_title(&app), "Saved Sarah");
    // A heal rename cannot replace a resolved title; an
    // authoritative one can, in the mirror and the archive.
    tx.send(BackendEvent::ChatRenamed {
        chat_jid: CHAT_JID.to_owned(),
        title: "Heal Name".to_owned(),
        authoritative: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_of(&app, jid_id(CHAT_JID)).title, "Saved Sarah");
    tx.send(BackendEvent::ChatRenamed {
        chat_jid: CHAT_JID.to_owned(),
        title: "Sarah Wijaya".to_owned(),
        authoritative: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_of(&app, jid_id(CHAT_JID)).title, "Sarah Wijaya");
    assert_eq!(stored_title(&app), "Sarah Wijaya");
    // A channel's healed name stays out of the person
    // directory.
    tx.send(BackendEvent::ChatRenamed {
        chat_jid: "120363999888777@newsletter".to_owned(),
        title: "Some Channel".to_owned(),
        authoritative: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(!session.names.contains_key("120363999888777@newsletter"));
}

/// v1.6.12: a direct chat healed to its formatted phone
/// number upgrades when the name arrives through the heal
/// path (the number is a healable state, not a resolution).
#[test]
pub(super) fn phone_healed_dm_title_upgrades_to_the_name() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: CHAT_JID.to_owned(),
        title: "+6281234567890".to_owned(),
        kind: LiveChatKind::Dm,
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
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::ChatRenamed {
        chat_jid: CHAT_JID.to_owned(),
        title: "Saved Sarah".to_owned(),
        authoritative: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_of(&app, jid_id(CHAT_JID)).title, "Saved Sarah");
}

/// A direct chat whose title already advanced to
/// the formatted phone (the LID-to-phone heal landed, no
/// name was known then) is still reported for resolution
/// on connect, like a raw-titled chat: the formatted phone
/// is a healable state, and without the report a name the
/// identity book learns later can never replace the number
/// on a later launch, so a saved contact would show as a
/// bare number in every chat row indefinitely. A resolved
/// title is never reported.
#[test]
pub(super) fn phone_titled_dm_is_reported_for_resolution_on_connect() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    let dm = |jid: &str, title: &str| {
        BackendEvent::ChatUpsert(LiveChat {
            jid: jid.to_owned(),
            title: title.to_owned(),
            kind: LiveChatKind::Dm,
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
    };
    tx.send(dm(CHAT_JID, "+6281234567890")).unwrap();
    tx.send(dm("6285554443333@s.whatsapp.net", "6285554443333")).unwrap();
    tx.send(dm("6289998887777@s.whatsapp.net", "Named Nadia")).unwrap();
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::Connected { account: "Test account".to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    let reported: Vec<String> = cmd_rx
        .try_iter()
        .filter_map(|cmd| match cmd {
            BackendCommand::ResolveTitles { jids } => Some(jids),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(
        reported.iter().any(|jid| jid.as_str() == CHAT_JID),
        "the phone-titled chat is reported for resolution: {reported:?}"
    );
    assert!(
        reported.iter().any(|jid| jid.as_str() == "6285554443333@s.whatsapp.net"),
        "the raw-titled chat is still reported: {reported:?}"
    );
    assert!(
        !reported.iter().any(|jid| jid.as_str() == "6289998887777@s.whatsapp.net"),
        "a resolved title is never reported: {reported:?}"
    );
    // The heal the report exists to trigger: when the
    // backend answers with the learned name, the mirror
    // title upgrades from the number.
    tx.send(BackendEvent::ChatRenamed {
        chat_jid: CHAT_JID.to_owned(),
        title: "Saved Sarah".to_owned(),
        authoritative: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_of(&app, jid_id(CHAT_JID)).title, "Saved Sarah");
}

/// An undecryptable message the wire says to show
/// becomes a placeholder in the conversation, exactly once:
/// a copy the archive already holds is never duplicated.
#[test]
pub(super) fn undecryptable_placeholder_is_inserted_once() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    let unavailable = BackendEvent::MessageUnavailable {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "lost-1".to_owned(),
        sender_jid: Some(CHAT_JID.to_owned()),
        from_me: false,
        timestamp: BASE_TS,
    };
    tx.send(unavailable.clone()).unwrap();
    tx.send(unavailable).unwrap();
    drain_all(&mut app, &ctx);
    let messages = stored_messages(&app);
    assert_eq!(messages.len(), 1, "one placeholder, not two");
    // The placeholder is a dedicated kind with no body:
    // the sentence every surface shows is derived from
    // the kind, never stored as message content.
    assert_eq!(messages[0].1.kind, core::model::MessageKind::Unavailable);
    assert!(messages[0].1.body.is_empty(), "a placeholder carries no body");
    assert_eq!(messages[0].1.preview_text(), core::model::UNDECRYPTABLE_PLACEHOLDER);
}

/// A message that first arrives undecryptable and later
/// receives a decryptable edit heals out of the
/// placeholder kind: the edit supplies the real content,
/// so the row becomes a text message carrying the edited
/// body in the mirror, the chat preview, and the archive.
#[test]
pub(super) fn an_edit_of_an_undecryptable_message_reveals_the_text() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    tx.send(BackendEvent::MessageUnavailable {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "lost-1".to_owned(),
        sender_jid: Some(CHAT_JID.to_owned()),
        from_me: false,
        timestamp: BASE_TS,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        stored_messages(&app)[0].1.kind,
        core::model::MessageKind::Unavailable,
        "control: the row starts as a placeholder"
    );
    tx.send(BackendEvent::MessageEdited {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "lost-1".to_owned(),
        new_body: "the healed text".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let messages = stored_messages(&app);
    assert_eq!(messages.len(), 1, "the edit creates no second row");
    assert_eq!(
        messages[0].1.kind,
        core::model::MessageKind::Text,
        "the edit promotes the placeholder to a text message"
    );
    assert_eq!(messages[0].1.body, "the healed text");
    assert!(messages[0].1.edited, "the healed row carries the edited marker");
    assert_eq!(chat_of(&app, jid_id(CHAT_JID)).preview, "the healed text");
}

/// An undecryptable group message arrives with no
/// paired ChatUpsert, so the upsert preview leg itself must
/// move the group sender prefix: the placeholder must not
/// paint under the previous sender's name.
#[test]
pub(super) fn an_undecryptable_group_message_does_not_inherit_the_previous_senders_preview_prefix()
{
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    const GROUP_JID: &str = "120363000000000000@g.us";
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: GROUP_JID.to_owned(),
        title: "Test group".to_owned(),
        kind: LiveChatKind::Group,
        preview: "alice text".to_owned(),
        preview_sender: Some("Alice".to_owned()),
        timestamp: BASE_TS + 100,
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
    tx.send(BackendEvent::MessageUnavailable {
        chat_jid: GROUP_JID.to_owned(),
        message_id: "lost-1".to_owned(),
        sender_jid: Some("6285554443333@s.whatsapp.net".to_owned()),
        from_me: false,
        timestamp: BASE_TS + 200,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let chat = chat_of(&app, jid_id(GROUP_JID));
    assert!(chat.preview.contains("could not be decrypted"), "{}", chat.preview);
    assert_eq!(chat.preview_sender, None);
    assert!(!crate::chat_list::chat_preview_line(&chat).starts_with("Alice:"));
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let row = store
        .chats()
        .unwrap()
        .into_iter()
        .find(|c| c.jid == GROUP_JID)
        .expect("the group chat reached the archive");
    assert_eq!(row.preview_sender, None);
}

/// An outgoing call that connects and ends is
/// recorded in the live history (and in the archive behind
/// it) with the duration the backend reported.
#[test]
pub(super) fn connected_outgoing_call_is_recorded_with_its_duration() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    for event in [
        call_changed("call-1", backend::CallPhase::Ringing, 0, None),
        call_changed("call-1", backend::CallPhase::Active, 0, None),
        call_changed("call-1", backend::CallPhase::Active, 65, None),
        call_changed("call-1", backend::CallPhase::Ended, 65, Some("Call ended")),
    ] {
        tx.send(event).unwrap();
    }
    drain_all(&mut app, &ctx);
    assert_eq!(app.calls.live_entries.len(), 1);
    let entry = &app.calls.live_entries[0];
    assert_eq!(entry.direction, CallDirection::Outgoing);
    assert!(!entry.missed, "a connected call is not missed");
    assert_eq!(entry.duration_secs, 65);
    assert_eq!(entry.chat_id, jid_id(CHAT_JID));
    let history = archived_calls(&app);
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].call_id, "call-1");
    assert!(history[0].outgoing && !history[0].missed);
    assert_eq!(history[0].duration_secs, 65);
}

/// An outgoing call the peer never answers is
/// recorded as an outgoing entry with no duration, not as a
/// missed call (missed is an incoming outcome).
#[test]
pub(super) fn unanswered_outgoing_call_is_recorded_not_missed() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(call_changed("call-2", backend::CallPhase::Ringing, 0, None)).unwrap();
    tx.send(call_changed("call-2", backend::CallPhase::Ended, 0, Some("No answer"))).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.calls.live_entries.len(), 1);
    let entry = &app.calls.live_entries[0];
    assert_eq!(entry.direction, CallDirection::Outgoing);
    assert!(!entry.missed);
    assert_eq!(entry.duration_secs, 0);
}

/// An incoming call that rings out unanswered is
/// recorded as missed, in the live list and the archive.
#[test]
pub(super) fn unanswered_incoming_call_is_recorded_as_missed() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::IncomingCall {
        call_id: "call-3".to_owned(),
        chat_jid: CHAT_JID.to_owned(),
        video: false,
        group_jid: None,
    })
    .unwrap();
    tx.send(call_changed("call-3", backend::CallPhase::Ended, 0, Some("Missed call"))).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.calls.live_entries.len(), 1);
    let entry = &app.calls.live_entries[0];
    assert_eq!(entry.direction, CallDirection::Incoming);
    assert!(entry.missed, "an unanswered incoming call is missed");
    assert_eq!(entry.duration_secs, 0);
    let history = archived_calls(&app);
    assert_eq!(history.len(), 1);
    assert!(history[0].missed);
}

/// A call the user declines is recorded as a
/// normal incoming entry, not a missed one: declining is an
/// answer. The decline goes through the same action the
/// overlay's button uses, and a missed-call report for the
/// same call afterwards adds no second entry.
#[test]
pub(super) fn declined_incoming_call_is_recorded_but_not_missed() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::IncomingCall {
        call_id: "call-4".to_owned(),
        chat_jid: CHAT_JID.to_owned(),
        video: false,
        group_jid: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.reject_active_call();
    assert!(
        matches!(cmd_rx.try_recv(), Ok(BackendCommand::RejectCall)),
        "the decline sends the reject command"
    );
    tx.send(call_changed("call-4", backend::CallPhase::Ended, 0, Some("Declined"))).unwrap();
    tx.send(BackendEvent::CallMissed {
        call_id: "call-4".to_owned(),
        chat_jid: CHAT_JID.to_owned(),
        at: BASE_TS,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.calls.live_entries.len(), 1, "one call, one entry");
    let entry = &app.calls.live_entries[0];
    assert_eq!(entry.direction, CallDirection::Incoming);
    assert!(!entry.missed, "a declined call is not a missed call");
    assert_eq!(archived_calls(&app).len(), 1);
}

/// A missed call the app never showed ringing (the
/// CallMissed path: another call was in progress, or the call
/// rang while this device was offline) is still recorded,
/// stamped when it rang rather than when it was reported,
/// and a repeat report of it changes nothing.
#[test]
pub(super) fn missed_call_event_records_an_entry_stamped_when_it_rang() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let rang_at = BASE_TS - 7_200;
    for _ in 0..2 {
        tx.send(BackendEvent::CallMissed {
            call_id: "call-5".to_owned(),
            chat_jid: CHAT_JID.to_owned(),
            at: rang_at,
        })
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    assert_eq!(app.calls.live_entries.len(), 1);
    let entry = &app.calls.live_entries[0];
    assert_eq!(entry.direction, CallDirection::Incoming);
    assert!(entry.missed);
    assert_eq!(entry.timestamp, rang_at);
    assert_eq!(entry.chat_id, jid_id(CHAT_JID));
    assert_eq!(archived_calls(&app).len(), 1);
}

/// Perfection round: a call that never rang here surfaces
/// by name, not only as a Calls list entry: the CallMissed
/// event also leaves a notice naming the caller through the
/// roster.
#[test]
pub(super) fn missed_call_event_names_the_caller_in_a_notice() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(incoming("m-1", BASE_TS)).unwrap();
    drain_all(&mut app, &ctx);
    let title = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.id == jid_id(CHAT_JID))
        .map(|c| c.title.clone())
        .expect("the upsert created the chat");
    assert!(!title.is_empty());
    app.shell.notice = None;
    tx.send(BackendEvent::CallMissed {
        call_id: "call-missed-1".to_owned(),
        chat_jid: CHAT_JID.to_owned(),
        at: BASE_TS,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.notice_str(),
        Some(format!("Missed call from {title}").as_str()),
        "the notice names the caller"
    );
    assert_eq!(
        app.shell.notice.as_ref().map(|n| n.kind),
        Some(crate::state::NoticeKind::Info),
        "a missed call is a fact, not a failure"
    );
}

/// Perfection round: a media download rides the in-flight
/// set from its command to the backend's answer: MediaSaved
/// clears the message's entry (its chip stops spinning) and
/// leaves the saved-path notice.
#[test]
pub(super) fn media_saved_clears_the_download_in_flight() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let mid = message_id(CHAT_JID, "doc-1");
    app.media.downloads.insert(mid);
    tx.send(BackendEvent::MediaSaved {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "doc-1".to_owned(),
        path: "/tmp/doc.pdf".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(!app.media.downloads.contains(&mid), "the chip stops spinning");
    assert_eq!(app.notice_str(), Some("Saved to /tmp/doc.pdf"));
}

/// The call ringing here is answered on the
/// phone. The elsewhere event ends the overlay with that
/// reason, and the history entry is an incoming call that
/// is not missed: the call was answered, just not here.
#[test]
pub(super) fn incoming_call_answered_elsewhere_ends_the_overlay_and_is_not_missed() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::IncomingCall {
        call_id: "call-7".to_owned(),
        chat_jid: CHAT_JID.to_owned(),
        video: false,
        group_jid: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let active = app.calls.active.as_ref().expect("the call is on screen");
    assert_eq!(active.phase, crate::call_ui::CallUiPhase::Incoming);
    tx.send(BackendEvent::CallEndedElsewhere {
        call_id: "call-7".to_owned(),
        chat_jid: CHAT_JID.to_owned(),
        answered: true,
        at: BASE_TS,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let active = app.calls.active.as_ref().expect("the ended card is still shown");
    assert_eq!(active.phase, crate::call_ui::CallUiPhase::Ended);
    assert_eq!(active.reason.as_deref(), Some("Answered on another device"));
    assert_eq!(app.calls.live_entries.len(), 1);
    let entry = &app.calls.live_entries[0];
    assert_eq!(entry.direction, CallDirection::Incoming);
    assert!(!entry.missed, "a call answered on another device is not missed");
    assert_eq!(entry.duration_secs, 0);
    let history = archived_calls(&app);
    assert_eq!(history.len(), 1);
    assert!(!history[0].missed && !history[0].outgoing);
}

/// The call ringing here is declined on the
/// phone. Same shape as the answered case: the overlay
/// ends with the elsewhere reason and the entry is a
/// normal incoming call, not a missed one.
#[test]
pub(super) fn incoming_call_declined_elsewhere_is_recorded_not_missed() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::IncomingCall {
        call_id: "call-8".to_owned(),
        chat_jid: CHAT_JID.to_owned(),
        video: false,
        group_jid: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::CallEndedElsewhere {
        call_id: "call-8".to_owned(),
        chat_jid: CHAT_JID.to_owned(),
        answered: false,
        at: BASE_TS,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let active = app.calls.active.as_ref().expect("the ended card is still shown");
    assert_eq!(active.phase, crate::call_ui::CallUiPhase::Ended);
    assert_eq!(active.reason.as_deref(), Some("Declined on another device"));
    assert_eq!(app.calls.live_entries.len(), 1);
    let entry = &app.calls.live_entries[0];
    assert_eq!(entry.direction, CallDirection::Incoming);
    assert!(!entry.missed, "a call declined on another device is not missed");
    assert_eq!(archived_calls(&app).len(), 1);
}

/// A call that ended elsewhere without ever
/// ringing here (another call held the line, or it rang
/// while this device was away) is still recorded, as an
/// incoming call that is not missed, stamped with the
/// event's own time; a repeat report changes nothing.
#[test]
pub(super) fn unshown_call_ended_elsewhere_is_recorded_not_missed() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let ended_at = BASE_TS - 3_600;
    for _ in 0..2 {
        tx.send(BackendEvent::CallEndedElsewhere {
            call_id: "call-9".to_owned(),
            chat_jid: CHAT_JID.to_owned(),
            answered: true,
            at: ended_at,
        })
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    assert!(app.calls.active.is_none(), "no overlay for a call that never rang here");
    assert_eq!(app.calls.live_entries.len(), 1);
    let entry = &app.calls.live_entries[0];
    assert_eq!(entry.direction, CallDirection::Incoming);
    assert!(!entry.missed);
    assert_eq!(entry.timestamp, ended_at);
    assert_eq!(archived_calls(&app).len(), 1);
}

/// An elsewhere report for a second call while
/// one is ringing here records the second call and leaves
/// the ringing one untouched: it still ends through its
/// own end event afterwards, as a missed call.
#[test]
pub(super) fn elsewhere_report_for_another_call_leaves_the_ringing_one_alone() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::IncomingCall {
        call_id: "call-10".to_owned(),
        chat_jid: CHAT_JID.to_owned(),
        video: false,
        group_jid: None,
    })
    .unwrap();
    tx.send(BackendEvent::CallEndedElsewhere {
        call_id: "call-11".to_owned(),
        chat_jid: CHAT_JID.to_owned(),
        answered: true,
        at: BASE_TS,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let active = app.calls.active.as_ref().expect("the first call is still on screen");
    assert_eq!(active.call_id, "call-10");
    assert_eq!(active.phase, crate::call_ui::CallUiPhase::Incoming);
    assert_eq!(app.calls.live_entries.len(), 1);
    assert!(!app.calls.live_entries[0].missed);
    // The ringing call ends on its own path, unaffected.
    tx.send(call_changed("call-10", backend::CallPhase::Ended, 0, Some("Missed call"))).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.calls.live_entries.len(), 2);
    let missed = app.calls.live_entries.iter().filter(|e| e.missed).collect::<Vec<_>>();
    assert_eq!(missed.len(), 1, "only the call that rang out here is missed");
    assert_eq!(archived_calls(&app).len(), 2);
}

/// The recorded history is durable across app
/// sessions: a new session loading the same archive (the
/// load start_live performs) renders the same entries, and
/// the loaded call IDs keep a replayed report of an already
/// archived call from entering twice.
#[test]
pub(super) fn call_history_is_reloaded_from_the_archive_by_a_new_session() {
    let dir =
        std::env::temp_dir().join(format!("whatNext-app-calls-restart-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("archive.db");
    let _ = std::fs::remove_file(&path);
    let key = [3u8; 32];
    {
        let (mut app, tx, ctx, _cmd_rx) = live_app();
        app.session.live.as_mut().unwrap().store = Some(store::Store::open(&path, &key).unwrap());
        for event in [
            call_changed("call-6", backend::CallPhase::Ringing, 0, None),
            call_changed("call-6", backend::CallPhase::Active, 42, None),
            call_changed("call-6", backend::CallPhase::Ended, 42, Some("Call ended")),
        ] {
            tx.send(event).unwrap();
        }
        drain_all(&mut app, &ctx);
        assert_eq!(app.calls.live_entries.len(), 1);
    }
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    app.session.live.as_mut().unwrap().store = Some(store::Store::open(&path, &key).unwrap());
    app.calls.live_entries = Vec::new();
    super::calls::load_call_history(&mut app);
    assert_eq!(app.calls.live_entries.len(), 1);
    let entry = &app.calls.live_entries[0];
    assert_eq!(entry.direction, CallDirection::Outgoing);
    assert_eq!(entry.duration_secs, 42);
    // A missed-call replay of the archived call adds nothing.
    tx.send(BackendEvent::CallMissed {
        call_id: "call-6".to_owned(),
        chat_jid: CHAT_JID.to_owned(),
        at: BASE_TS,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.calls.live_entries.len(), 1);
    let _ = std::fs::remove_file(&path);
}

/// A call recorded while no archive was available lives
/// only in memory, under a synthetic entry ID, with its
/// call ID already in the recorded set. A later call
/// history load must merge the archive snapshot with that
/// entry instead of replacing the list: the entry was
/// never archived, so the replace loses it for the whole
/// session, and the recorded set blocks any re-entry.
#[test]
pub(super) fn unarchived_live_call_survives_a_call_history_load() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    app.session.live.as_mut().unwrap().store = None;
    tx.send(BackendEvent::CallMissed {
        call_id: "unarchived-1".to_owned(),
        chat_jid: CHAT_JID.to_owned(),
        at: BASE_TS,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.calls.live_entries.len(), 1);
    let unarchived_id = jid_id("unarchived-1");
    assert_eq!(app.calls.live_entries[0].id, unarchived_id);
    assert!(app.calls.recorded_ids.contains("unarchived-1"));
    // The archive arrives (empty of the unarchived call);
    // a synced history record for another call triggers
    // the reload from it.
    app.session.live.as_mut().unwrap().store =
        Some(store::Store::open_in_memory().unwrap());
    tx.send(BackendEvent::CallHistoryRecord {
        record: backend::CallRecord {
            id: 0,
            call_id: "archived-2".to_owned(),
            chat_jid: CHAT_JID.to_owned(),
            video: false,
            outgoing: false,
            missed: false,
            duration_secs: 30,
            started_at: BASE_TS - 3_600,
        },
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.calls.live_entries.len(),
        2,
        "the archived record and the unarchived live entry both survive the load"
    );
    assert!(
        app.calls.live_entries.iter().any(|e| e.id == unarchived_id),
        "the unarchived in-memory entry survives the load"
    );
    assert!(
        app.calls.live_entries.iter().any(|e| e.duration_secs == 30),
        "the archived record lands in the list"
    );
    assert!(app.calls.recorded_ids.contains("unarchived-1"));
    assert!(app.calls.recorded_ids.contains("archived-2"));
    // A replay of the unarchived call still adds nothing:
    // its recorded ID survived the load with the entry.
    tx.send(BackendEvent::CallMissed {
        call_id: "unarchived-1".to_owned(),
        chat_jid: CHAT_JID.to_owned(),
        at: BASE_TS,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.calls.live_entries.len(), 2, "one call, one entry");
}


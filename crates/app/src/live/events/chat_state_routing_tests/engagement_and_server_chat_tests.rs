// Chat-state routing tests: engagement and server-reported chat state.

/// A completed link resets pair_code_shown,
/// so a later session's code mode can reach the number
/// form again.
#[test]
pub(super) fn pair_code_shown_resets_when_the_link_completes() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.session.pair_code_shown = true;
    tx.send(BackendEvent::PairCode { code: "12345678".to_owned() }).unwrap();
    tx.send(BackendEvent::Connected { account: "Ada".to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(!app.session.pair_code_shown, "the shown latch resets when the link completes");
}

/// A pair-code request the
/// backend refuses returns the panel to the number form:
/// the failure settles the status, and pair_code_shown
/// resets with it, on the Error leg.
#[test]
pub(super) fn a_failed_pair_code_request_returns_the_panel_to_the_number_form() {
    // Error leg: the backend refused the dispatched request.
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.session.pair_mode = crate::state::PairMode::Code;
    app.session.pair_code_shown = true;
    {
        let session = app.session.live.as_mut().unwrap();
        session.status = crate::live::LinkStatus::WaitingQr;
        session.pair_code = None;
        session.pair_code_at = None;
    }
    tx.send(BackendEvent::Error { message: "Pairing code request failed: rejected".to_owned() })
        .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        matches!(app.session.live.as_ref().unwrap().status, crate::live::LinkStatus::Failed(_)),
        "control: the refusal lands as the failed status"
    );
    assert!(
        !app.session.pair_code_shown,
        "a refused pair-code request returns the panel to the number form"
    );
}

/// At the 320x480 minimum window the connect
/// column's pairing-mode switch stays reachable: the
/// column scrolls, and after scrolling it paints inside
/// the window.
#[test]
pub(super) fn connect_column_fits_the_minimum_window() {
    let (mut app, _tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    {
        let session = app.session.live.as_mut().unwrap();
        session.status = crate::live::LinkStatus::WaitingQr;
        session.qr = Some(backend::qr_matrix("2@qc1665,deadbeef").unwrap());
    }
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 480.0));
    let mut frame = 0u32;
    let mut switch_rect = None;
    for _ in 0..12 {
        frame += 1;
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(frame) * 0.05),
            events: vec![
                egui::Event::PointerMoved(egui::pos2(160.0, 240.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, -3.0),
                    modifiers: egui::Modifiers::NONE,
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                },
            ],
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("connect-153-root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_connect(&mut root);
        });
        out.textures_delta.clear();
        switch_rect = out.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(t) if t.galley.job.text.contains("Log in with phone number") => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        });
        if switch_rect.is_some_and(|r| r.top() >= 0.0 && r.bottom() <= 480.0) {
            break;
        }
    }
    let switch = switch_rect.expect("the mode switch paints");
    assert!(
        switch.top() >= 0.0 && switch.bottom() <= 480.0,
        "the mode switch {switch:?} escapes the 320x480 window"
    );
}

/// A starred message drained by
/// a local echo push during a deferred flush keeps
/// its star at the flush.
#[test]
pub(super) fn a_starred_message_drained_by_an_echo_push_keeps_its_star_at_the_flush() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let msg =
        LiveMessage::text("x1", CHAT_JID, Some("Sender".to_owned()), "secret", BASE_TS, false);
    app.session.event_batch.active = true;
    app.apply_message_upsert(&msg);
    let mid = crate::live::message_id(CHAT_JID, "x1");
    app.apply_star_changed(chat_id, mid, "x1", true);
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
    app.session.event_batch.flush_step = FlushStep::StoreWrites;
    app.finish_event_batch();
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let rows = store.messages(CHAT_JID).unwrap();
    let row = rows.iter().find(|(m, _)| m.body == "secret");
    assert!(row.is_some(), "the drained row is archived");
    assert!(row.unwrap().1 & store::FLAG_STARRED != 0, "and it keeps its star");
}

/// A fresh history upsert adopts a wire count
/// verbatim, u32::MAX included; one live arrival must not
/// overflow the badge increment (a debug panic, a silent
/// wrap to 0 in release).
#[test]
pub(super) fn an_arrival_at_a_max_unread_count_saturates_the_badge() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(history_upsert_varied(u32::MAX, BASE_TS, true)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), u32::MAX, "the wire count is adopted verbatim");

    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "u60-a",
        CHAT_JID,
        Some("Sender".to_owned()),
        "ping",
        BASE_TS + 60,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), u32::MAX, "the badge saturates instead of wrapping");
}

/// The duplicate collapse removes the Failed
/// echo the preview memo names when the echo's send-time
/// stamp is strictly greater than the confirmed row's
/// server stamp, leaving a dead memo entry; the confirmed
/// row's later edits must still move the preview.
#[test]
pub(super) fn a_duplicate_collapse_of_the_memo_source_keeps_the_confirmed_rows_edits_fresh() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let confirmed_id = message_id(CHAT_JID, "proto-P");
    {
        let session = app.session.live.as_mut().unwrap();
        let confirmed = Message {
            delivery: Some(Delivery::Sent),
            ..Message::mine(confirmed_id, "v1".to_owned(), "10:00")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS + 100, confirmed));
        let echo = Message {
            delivery: Some(Delivery::Failed),
            ..Message::mine(9_000_021, "v1".to_owned(), "\u{2026}")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS + 220, echo));
    }
    app.session.protocol_ids.insert(9_000_021, "proto-P".to_owned());
    app.chatlist.chats.iter_mut().find(|c| c.id == chat_id).unwrap().preview = "v1".to_owned();

    // An older peer upsert drives the placement judgment:
    // the cold compute names the echo, the unique newest.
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
        "the memo names the echo before the collapse"
    );

    // The collapsing edit: the confirmed row's own upsert.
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
    let rows = &app.session.live.as_ref().unwrap().messages[&chat_id];
    assert_eq!(
        rows.iter().filter(|(_, m)| m.id == confirmed_id).count(),
        1,
        "the echo collapsed into the confirmed row"
    );
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(chat.preview, "v2", "the confirmed row's edit moves the preview");
    assert_eq!(store_row(&app).preview, "v2", "and the archive preview follows");
    assert_eq!(
        app.chatlist.preview_sources.get(&chat_id),
        Some(&(BASE_TS + 100, confirmed_id, None)),
        "the memo names the surviving row after the collapse"
    );

    // A second identical re-upsert must also move it.
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "proto-P",
        CHAT_JID,
        None,
        "v3",
        BASE_TS + 100,
        true,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(chat.preview, "v3", "a later re-upsert still moves the preview");
}

/// With the echo
/// stamped at the confirmed row's own stamp (a tie), item
/// 52's tie leg adopts the confirmed row and the preview
/// moves correctly even on the unmodified tree.
#[test]
pub(super) fn a_duplicate_collapse_at_a_tied_stamp_keeps_the_confirmed_rows_edits_fresh() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let confirmed_id = message_id(CHAT_JID, "proto-P");
    {
        let session = app.session.live.as_mut().unwrap();
        let confirmed = Message {
            delivery: Some(Delivery::Sent),
            ..Message::mine(confirmed_id, "v1".to_owned(), "10:00")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS + 100, confirmed));
        let echo = Message {
            delivery: Some(Delivery::Failed),
            ..Message::mine(9_000_021, "v1".to_owned(), "\u{2026}")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS + 100, echo));
    }
    app.session.protocol_ids.insert(9_000_021, "proto-P".to_owned());
    app.chatlist.chats.iter_mut().find(|c| c.id == chat_id).unwrap().preview = "v1".to_owned();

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
    let rows = &app.session.live.as_ref().unwrap().messages[&chat_id];
    assert_eq!(rows.iter().filter(|(_, m)| m.id == confirmed_id).count(), 1);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(chat.preview, "v2", "the tied collapse keeps the preview fresh");
    assert_eq!(
        app.chatlist.preview_sources.get(&chat_id),
        Some(&(BASE_TS + 100, confirmed_id, None)),
        "the memo names the surviving row after the tied collapse"
    );
}

/// The same dead
/// memo via collapse_failed_echo on the receipt path,
/// which runs no freshness judgment at all; the confirmed
/// row's next upsert must still move the preview.
#[test]
pub(super) fn a_receipt_collapse_of_the_memo_source_keeps_the_confirmed_rows_edits_fresh() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let confirmed_id = message_id(CHAT_JID, "proto-P");
    {
        let session = app.session.live.as_mut().unwrap();
        let confirmed = Message {
            delivery: Some(Delivery::Sent),
            ..Message::mine(confirmed_id, "v1".to_owned(), "10:00")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS + 100, confirmed));
        let echo = Message {
            delivery: Some(Delivery::Failed),
            ..Message::mine(9_000_021, "v1".to_owned(), "\u{2026}")
        };
        session.messages.entry(chat_id).or_default().push((BASE_TS + 220, echo));
    }
    app.session.protocol_ids.insert(9_000_021, "proto-P".to_owned());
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
        "the memo names the echo before the collapse"
    );

    tx.send(BackendEvent::Receipt {
        chat_jid: CHAT_JID.to_owned(),
        message_ids: vec!["proto-P".to_owned()],
        kind: ReceiptKind::Delivered,
        at: BASE_TS + 240,
        actor: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let rows = &app.session.live.as_ref().unwrap().messages[&chat_id];
    assert_eq!(
        rows.iter().filter(|(_, m)| m.id == confirmed_id).count(),
        1,
        "the receipt collapsed the echo into the confirmed row"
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
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(chat.preview, "v2", "the confirmed row's edit moves the preview");
    assert_eq!(store_row(&app).preview, "v2", "and the archive preview follows");
    assert_eq!(
        app.chatlist.preview_sources.get(&chat_id),
        Some(&(BASE_TS + 100, confirmed_id, None)),
        "the memo names the surviving row after the collapse"
    );
}

/// A revoked media message's preview is the placeholder
/// alone: the tombstone contributes no media label, in
/// the mirror refresh and the archive refresh alike, or
/// the row paints "Photo This message was deleted".
#[test]
pub(super) fn a_revoked_media_message_drops_its_preview_media_label() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let mut live = LiveMessage::text(
        "p1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "sunset",
        BASE_TS + 100,
        false,
    );
    live.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Photo,
        caption: "sunset".to_owned(),
        seconds: 0,
        size_bytes: 42_000,
    };
    tx.send(BackendEvent::MessageUpsert(live)).unwrap();
    drain_all(&mut app, &ctx);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(
        chat.preview_media,
        Some(core::model::PreviewMedia::Photo),
        "control: the photo names its media kind in the preview"
    );
    tx.send(BackendEvent::MessageRevoked {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "p1".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(chat.preview, "This message was deleted");
    assert_eq!(chat.preview_media, None, "a tombstone contributes no media label (mirror refresh)");
    assert_eq!(
        crate::chat_list::chat_preview_display(chat),
        "This message was deleted",
        "the painted line is the placeholder alone"
    );
    // Archive leg: with the mirror empty, the archive
    // recompute must reach the same anatomy.
    app.session.live.as_mut().unwrap().messages.remove(&chat_id);
    app.refresh_preview_from_archive(chat_id);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(
        chat.preview_media, None,
        "a tombstone contributes no media label (archive refresh)"
    );
}

#[test]
pub(super) fn a_paged_chat_keeps_the_preview_rules_past_the_retention_window() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    // A paged chat's mirror retains its whole history:
    // the retention trim exempts it for the session, so
    // the preview rules must hold on a vec far past the
    // 250-row window (and the freshness judgment must
    // not need to scan it per upsert).
    app.session.live.as_mut().unwrap().paged_chats.insert(chat_id);
    for i in 0..260_i64 {
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            format!("p{i}"),
            CHAT_JID,
            Some("Sender".to_owned()),
            format!("page body {i}"),
            BASE_TS + i,
            false,
        )))
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    let held = app.session.live.as_ref().unwrap().messages.get(&chat_id).unwrap().len();
    assert_eq!(held, 260, "the paged mirror retains the whole history");
    for (id, body) in [("tie-a", "A body"), ("tie-b", "B body")] {
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            id,
            CHAT_JID,
            Some("Sender".to_owned()),
            body,
            BASE_TS + 300,
            false,
        )))
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    let preview = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(preview, "B body", "the later tied message is the preview");
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "tie-a",
        CHAT_JID,
        Some("Sender".to_owned()),
        "A edited",
        BASE_TS + 300,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    let preview = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(preview, "B body", "the tied non-source edit does not steal it");
    let b_id = crate::live::message_id(CHAT_JID, "tie-b");
    app.apply_message_deleted_for_me(chat_id, CHAT_JID, b_id, "tie-b");
    let preview = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(preview, "A edited", "deleting the source falls back to the survivor");
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "tie-a",
        CHAT_JID,
        Some("Sender".to_owned()),
        "A edited twice",
        BASE_TS + 300,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    let preview = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(preview, "A edited twice", "the survivor's edit moves the preview");
    assert_eq!(store_row(&app).preview, "A edited twice", "the archive preview agrees");
}

#[test]
pub(super) fn a_delete_for_me_beyond_the_mirror_falls_the_preview_back_to_the_archive() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    {
        let session = app.session.live.as_ref().unwrap();
        let store = session.store.as_ref().unwrap();
        let survivor = LiveMessage::text(
            "survivor-id",
            CHAT_JID,
            Some("Sender".to_owned()),
            "survivor text",
            BASE_TS + 10,
            false,
        );
        let newest = LiveMessage::text(
            "newest-id",
            CHAT_JID,
            Some("Sender".to_owned()),
            "deleted newest",
            BASE_TS + 100,
            false,
        );
        store.upsert_message(&survivor, 0).unwrap();
        store.upsert_message(&newest, 0).unwrap();
        let mut row = store_row(&app);
        row.preview = "deleted newest".to_string();
        store.upsert_chat(&row).unwrap();
    }
    app.chatlist.chats.iter_mut().find(|c| c.id == chat_id).unwrap().preview =
        "deleted newest".to_string();
    let msg_id = crate::live::message_id(CHAT_JID, "newest-id");
    app.apply_message_deleted_for_me(chat_id, CHAT_JID, msg_id, "newest-id");
    let preview = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(
        preview, "survivor text",
        "the mirror preview falls back to the archive's newest survivor"
    );
    assert_eq!(store_row(&app).preview, "survivor text", "the archive preview follows");
}

#[test]
pub(super) fn a_clear_beyond_the_mirror_empties_the_preview() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    {
        let session = app.session.live.as_ref().unwrap();
        let store = session.store.as_ref().unwrap();
        let only = LiveMessage::text(
            "cleared-id",
            CHAT_JID,
            Some("Sender".to_owned()),
            "cleared text",
            BASE_TS + 10,
            false,
        );
        store.upsert_message(&only, 0).unwrap();
        let mut row = store_row(&app);
        row.preview = "cleared text".to_string();
        store.upsert_chat(&row).unwrap();
    }
    app.chatlist.chats.iter_mut().find(|c| c.id == chat_id).unwrap().preview =
        "cleared text".to_string();
    app.apply_chat_cleared(chat_id, CHAT_JID, true, None);
    let preview = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(preview, "", "the mirror preview empties with the archive");
    assert_eq!(store_row(&app).preview, "", "the archive preview empties too");
}
/// An edit re-upsert of the surviving newest message
/// still moves the preview after a newer message was
/// deleted: the session's activity stamp is monotonic
/// and keeps naming the deleted message, so freshness
/// is judged against the newest message the mirror
/// still holds, not against the stamp.
#[test]
pub(super) fn an_edit_of_the_surviving_newest_moves_the_preview_after_a_delete() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.apply_message_upsert(&LiveMessage::text(
        "e1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "first version",
        BASE_TS + 100,
        false,
    ));
    app.apply_message_upsert(&LiveMessage::text(
        "e2",
        CHAT_JID,
        Some("Sender".to_owned()),
        "temporary newest",
        BASE_TS + 200,
        false,
    ));
    app.apply_message_deleted_for_me(chat_id, CHAT_JID, message_id(CHAT_JID, "e2"), "e2");
    let mirror = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(mirror, "first version", "the delete falls the preview back");
    app.apply_message_upsert(&LiveMessage::text(
        "e1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "edited version",
        BASE_TS + 100,
        false,
    ));
    let mirror = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview.clone();
    assert_eq!(mirror, "edited version", "mirror preview after the edit");
    assert_eq!(store_row(&app).preview, "edited version", "archive preview after the edit");
}

/// The seed rule is scoped to seeded chats: a history
/// message in a chat the payload never seeded (it was
/// created by live traffic) still increments, because no
/// count ever covered it.
#[test]
pub(super) fn history_message_in_an_unseeded_chat_still_increments() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let mut msg =
        LiveMessage::text("h1", CHAT_JID, Some("Sender".to_owned()), "backfilled", BASE_TS, false);
    msg.from_history = true;
    tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 1, "no seed ever covered this chat's messages");
    assert_eq!(store_row(&app).unread, 1);
}

/// Reading a chat sends the app-state read patch
/// (MarkChatRead) whether or not the read-receipts toggle
/// allows the per-message receipts: the patch syncs state
/// between the user's own devices, the toggle governs ticks
/// shown to other people. With the toggle on, both go out.
#[test]
pub(super) fn engagement_sends_the_read_patch_with_or_without_receipts() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let arrival = |pid: &str, ts: i64| {
        BackendEvent::MessageUpsert(LiveMessage::text(
            pid,
            CHAT_JID,
            Some("Sender".to_owned()),
            "unread",
            ts,
            false,
        ))
    };
    tx.send(arrival("u1", BASE_TS)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 1);

    app.settings.read_receipts = false;
    app.chatlist.selected_chat = chat_id;
    assert_eq!(app.note_read_engagement(), 1, "the queued message is marked");
    // Other commands (a presence subscription for the open
    // chat) may share the channel; the claim is about which
    // read commands are among them.
    let sent: Vec<BackendCommand> = std::iter::from_fn(|| cmd_rx.try_recv().ok()).collect();
    assert!(
        sent.contains(&BackendCommand::MarkChatRead { chat_jid: CHAT_JID.to_owned() }),
        "the read patch goes out even with receipts off: {sent:?}"
    );
    // Since the receipts go out too: the library
    // downgrades them to read-self for the user's own
    // devices when the toggle is off, exactly like
    // WhatsApp, so the app no longer suppresses them.
    assert!(
        sent.contains(&BackendCommand::MarkAsRead {
            chat_jid: CHAT_JID.to_owned(),
            sender_jid: None,
            message_ids: vec!["u1".to_owned()],
        }),
        "the receipts follow even with the toggle off: {sent:?}"
    );
    // The conversation caller adopts the read locally, as
    // it does on the real engagement path.
    app.apply_chat_read_changed(chat_id, true, 0);
    assert_eq!(chat_unread(&app), 0, "the local badge clears with the mark");

    tx.send(arrival("u2", BASE_TS + 60)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 1);
    app.settings.read_receipts = true;
    assert_eq!(app.note_read_engagement(), 1);
    let sent: Vec<BackendCommand> = std::iter::from_fn(|| cmd_rx.try_recv().ok()).collect();
    let patch_at = sent
        .iter()
        .position(|c| *c == BackendCommand::MarkChatRead { chat_jid: CHAT_JID.to_owned() });
    let receipts_at = sent.iter().position(|c| {
        *c == BackendCommand::MarkAsRead {
            chat_jid: CHAT_JID.to_owned(),
            sender_jid: None,
            message_ids: vec!["u2".to_owned()],
        }
    });
    assert!(patch_at.is_some(), "the read patch goes out with receipts on too: {sent:?}");
    assert!(receipts_at.is_some(), "and the receipts follow when allowed: {sent:?}");
    assert!(
        patch_at < receipts_at,
        "the patch is sent before the receipts it accompanies: {sent:?}"
    );
}

/// The badge stands at
/// a seeded count whose messages are not in this session's
/// receipt queue (the queue starts empty on every start).
/// A genuine read action must still clear the badge in the
/// mirror and the archive, send exactly one MarkChatRead
/// patch, and send no MarkAsRead at all.
#[test]
pub(super) fn engagement_clears_a_seeded_badge_with_an_empty_receipt_queue() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    tx.send(counted_upsert(281)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    assert_eq!(chat_unread(&app), 281, "the seeded count stands");
    assert!(
        app.session.unread_live.get(&chat_id).is_none_or(Vec::is_empty),
        "nothing is queued for receipts in this session"
    );
    app.chatlist.selected_chat = chat_id;
    assert_eq!(
        app.note_read_engagement(),
        0,
        "no per-message receipts are marked, because none are queued"
    );
    assert_eq!(chat_unread(&app), 0, "the engagement itself clears the badge");
    assert_eq!(store_row(&app).unread, 0, "and the archive row follows");
    let sent: Vec<BackendCommand> = std::iter::from_fn(|| cmd_rx.try_recv().ok()).collect();
    let patches = sent
        .iter()
        .filter(|c| **c == BackendCommand::MarkChatRead { chat_jid: CHAT_JID.to_owned() })
        .count();
    assert_eq!(patches, 1, "exactly one read patch goes out: {sent:?}");
    assert!(
        !sent.iter().any(|c| matches!(c, BackendCommand::MarkAsRead { .. })),
        "no receipts go out for an empty queue: {sent:?}"
    );
}

/// the group shape of the same
/// manifestation (the owner's report was group-heavy): a
/// group chat's seeded badge with an empty receipt queue
/// clears on engagement exactly like a direct chat's, in
/// the mirror and the archive, with one read patch and no
/// per-message receipts.
#[test]
pub(super) fn engagement_clears_a_seeded_group_badge_with_an_empty_receipt_queue() {
    const GROUP_JID: &str = "120363412811529147@g.us";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: GROUP_JID.to_owned(),
        title: "Group".to_owned(),
        kind: LiveChatKind::Group,
        preview: "hello".to_owned(),
        preview_sender: None,
        timestamp: BASE_TS,
        unread: 16,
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
    let chat_id = jid_id(GROUP_JID);
    let unread_of = |app: &App| {
        app.chatlist.chats.iter().find(|c| c.id == chat_id).expect("group exists").unread
    };
    assert_eq!(unread_of(&app), 16, "the seeded group count stands");
    app.chatlist.selected_chat = chat_id;
    assert_eq!(app.note_read_engagement(), 0, "no receipts are queued to mark");
    assert_eq!(unread_of(&app), 0, "the engagement clears the group badge");
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let row = store
        .chats()
        .unwrap()
        .into_iter()
        .find(|c| c.jid == GROUP_JID)
        .expect("the group reached the archive");
    assert_eq!(row.unread, 0, "and the archive row follows");
    let sent: Vec<BackendCommand> = std::iter::from_fn(|| cmd_rx.try_recv().ok()).collect();
    let patches = sent
        .iter()
        .filter(|c| **c == BackendCommand::MarkChatRead { chat_jid: GROUP_JID.to_owned() })
        .count();
    assert_eq!(patches, 1, "exactly one read patch goes out: {sent:?}");
    assert!(
        !sent.iter().any(|c| matches!(c, BackendCommand::MarkAsRead { .. })),
        "no receipts go out for an empty queue: {sent:?}"
    );
}

/// A chat deleted on the phone leaves everywhere it exists
/// locally: the chat list, the session mirror and helper
/// maps, and the archive rows; the open selection moves to
/// a surviving chat, other chats are untouched, and the
/// adoption itself sends nothing back (the presence watch
/// following the moved selection aside).
#[test]
pub(super) fn server_chat_deleted_removes_the_chat_everywhere() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    tx.send(arrival_upsert_jid(OTHER_JID)).unwrap();
    let chat_id = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "d1");
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "d1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "delete me",
        BASE_TS,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = chat_id;
    app.sync_conversation();
    assert_eq!(app.conversation.conversation.len(), 1, "the doomed chat is open");

    tx.send(BackendEvent::ChatDeleted {
        chat_jid: CHAT_JID.to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);

    assert!(app.chatlist.chats.iter().all(|c| c.id != chat_id), "the chat leaves the list");
    assert_eq!(app.chatlist.chats.len(), 1, "the other chat stays");
    let session = app.session.live.as_ref().unwrap();
    assert!(!session.messages.contains_key(&chat_id), "the mirror drops its messages");
    assert!(!session.jids.contains_key(&chat_id), "and its JID mapping");
    assert!(!session.times.contains_key(&chat_id), "and its activity stamp");
    assert!(!session.flags.contains_key(&mid), "and its message flags");
    assert!(!app.session.protocol_ids.contains_key(&mid), "and its protocol-id entry");
    assert!(!app.session.unread_live.contains_key(&chat_id), "and its pending receipts");
    let store = session.store.as_ref().unwrap();
    assert!(
        store.chats().unwrap().iter().all(|c| c.jid != CHAT_JID),
        "the archive chat row is gone"
    );
    assert!(store.messages(CHAT_JID).unwrap().is_empty(), "and its archive messages");
    assert_eq!(store.chats().unwrap().len(), 1, "the other archive row stays");
    assert_eq!(app.chatlist.selected_chat, jid_id(OTHER_JID), "the selection moves to a survivor");
    assert!(
        app.conversation.conversation.is_empty(),
        "the open conversation follows the selection"
    );
    // The adoption itself sends nothing back. The only
    // commands on the channel are the presence watch
    // following the moved selection: it subscribes to the
    // survivor now open in the deleted chat's place.
    while let Ok(command) = cmd_rx.try_recv() {
        assert!(
            matches!(command, BackendCommand::SetPresenceSubscription { .. }),
            "adopting a deletion sent a command beyond the presence watch"
        );
    }
}

/// A chat cleared on the phone empties here too, on the
/// clear's own terms: messages past the bound survive,
/// starred messages survive a keep-starred clear, and the
/// chat itself (row, settings, list position) is exactly
/// as it was. A second, unbounded delete-starred clear
/// takes the rest. Nothing is sent back at any point.
#[test]
pub(super) fn server_chat_cleared_empties_messages_but_keeps_the_chat() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    // Settings the clear must not disturb, set the way the
    // server reports them.
    tx.send(BackendEvent::PinChanged { chat_jid: CHAT_JID.to_owned(), pinned: true }).unwrap();
    tx.send(BackendEvent::MuteChanged {
        chat_jid: CHAT_JID.to_owned(),
        muted: true,
        mute_until: 0,
    })
    .unwrap();
    for (pid, body, ts) in
        [("c1", "first", BASE_TS), ("c2", "starred", BASE_TS + 60), ("c3", "newest", BASE_TS + 120)]
    {
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            pid,
            CHAT_JID,
            Some("Sender".to_owned()),
            body,
            ts,
            false,
        )))
        .unwrap();
    }
    tx.send(BackendEvent::StarChanged {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "c2".to_owned(),
        starred: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = chat_id;
    app.sync_conversation();
    assert_eq!(app.conversation.conversation.len(), 3, "the chat is open with all three messages");
    // One settle frame: opening the conversation starts
    // its presence watch (a subscription command), which
    // belongs to the opening, not to the server events
    // measured below.
    app.poll_backend(&ctx);
    while cmd_rx.try_recv().is_ok() {}

    // Keep-starred clear bounded at the starred message:
    // the plain message at the bound goes, the starred one
    // at the bound stays, the newer one is out of reach.
    tx.send(BackendEvent::ChatCleared {
        chat_jid: CHAT_JID.to_owned(),
        delete_starred: false,
        last_message_timestamp: Some(BASE_TS + 60),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(mirror_bodies(&app, chat_id), ["starred", "newest"]);
    assert_eq!(archived_bodies(&app), ["starred", "newest"], "the archive clears with the mirror");
    assert_eq!(
        app.conversation.conversation.len(),
        2,
        "the open conversation rebuilds without the cleared message"
    );
    assert!(
        !app.session.protocol_ids.contains_key(&message_id(CHAT_JID, "c1")),
        "the cleared message's helper entries go with it"
    );
    let chat =
        app.chatlist.chats.iter().find(|c| c.id == chat_id).expect("the chat stays in the list");
    assert!(chat.pinned && chat.muted, "its settings are untouched");
    assert_eq!(chat.preview, "newest", "the preview follows the newest survivor");
    let row = store_row(&app);
    assert!(row.pinned && row.muted, "the archive row keeps its settings");
    assert_eq!(row.preview, "newest", "and its preview follows too");
    assert_eq!(
        row.timestamp,
        BASE_TS + 120,
        "its list position input is the activity stamp the session already held"
    );
    assert!(cmd_rx.try_recv().is_err(), "adopting a clear sends nothing back");

    // An unbounded delete-starred clear takes the rest;
    // the chat still stays.
    tx.send(BackendEvent::ChatCleared {
        chat_jid: CHAT_JID.to_owned(),
        delete_starred: true,
        last_message_timestamp: None,
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(mirror_bodies(&app, chat_id).is_empty(), "the mirror empties");
    assert!(archived_bodies(&app).is_empty(), "and so does the archive");
    assert!(app.conversation.conversation.is_empty(), "the open conversation empties with it");
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).expect("the chat still stays");
    assert_eq!(chat.preview, "", "with nothing left, the preview empties");
    assert!(chat.pinned && chat.muted, "and its settings still survive");
    assert!(cmd_rx.try_recv().is_err(), "adopting a clear sends nothing back");
}

/// Seeds a saved download and a cached playback file for
/// one message in the real data dir, under the stem the
/// removal helpers match, and returns their paths. Any
/// leftover from an earlier run is removed first.
fn seed_media_files(chat_jid: &str, message_id: &str) -> (std::path::PathBuf, std::path::PathBuf) {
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

/// A chat clear removes archive rows the
/// mirror never held (the deletion is keyed by the
/// event's JID); those rows' saved downloads and cached
/// playback files go with them (privacy audit A3), as
/// the mirrored rows' files already did. Before the
/// fix the download removal iterated only the mirrored
/// doomed set, so an unmirrored cleared message's
/// plaintext files stayed for the life of the install.
/// A starred row a keep-starred clear spares keeps its
/// files, like its row.
#[test]
pub(super) fn server_chat_cleared_removes_unmirrored_rows_media_files() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    for (pid, body, ts) in [("u1", "plain", BASE_TS), ("u2", "starred", BASE_TS + 60)] {
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            pid,
            CHAT_JID,
            Some("Sender".to_owned()),
            body,
            ts,
            false,
        )))
        .unwrap();
    }
    tx.send(BackendEvent::StarChanged {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "u2".to_owned(),
        starred: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    // Unmirror both rows: the archive holds them, the
    // mirror and the flag map hold nothing for them.
    let mids: Vec<u64> = ["u1", "u2"].iter().map(|pid| message_id(CHAT_JID, pid)).collect();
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
    assert_eq!(archived_bodies(&app), ["plain", "starred"], "the archive holds both rows");
    let (u1_download, u1_cache) = seed_media_files(CHAT_JID, "u1");
    let (u2_download, u2_cache) = seed_media_files(CHAT_JID, "u2");

    // A keep-starred clear takes the plain unmirrored
    // row and its files; the starred row and its files
    // are spared.
    tx.send(BackendEvent::ChatCleared {
        chat_jid: CHAT_JID.to_owned(),
        delete_starred: false,
        last_message_timestamp: None,
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(archived_bodies(&app), ["starred"], "the clear took the plain row");
    assert!(!u1_download.exists(), "the cleared row's saved download is removed");
    assert!(!u1_cache.exists(), "the cleared row's cached playback file is removed");
    assert!(u2_download.exists() && u2_cache.exists(), "the spared row's files survive");

    // A delete-starred clear takes the rest, files too.
    tx.send(BackendEvent::ChatCleared {
        chat_jid: CHAT_JID.to_owned(),
        delete_starred: true,
        last_message_timestamp: None,
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(archived_bodies(&app).is_empty(), "the archive empties");
    assert!(!u2_download.exists() && !u2_cache.exists(), "the starred row's files go too");
}

/// A message deleted for the account on the phone is
/// removed here too: exactly that message, from the
/// mirror, its helper entries, and the archive; its
/// neighbours and the chat are untouched, the open
/// conversation rebuilds, and deleting the newest message
/// moves the preview to the new newest. Nothing is sent
/// back.
#[test]
pub(super) fn server_message_deleted_for_me_removes_exactly_that_message() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    for (pid, body, ts) in
        [("m1", "one", BASE_TS), ("m2", "two", BASE_TS + 60), ("m3", "three", BASE_TS + 120)]
    {
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            pid,
            CHAT_JID,
            Some("Sender".to_owned()),
            body,
            ts,
            false,
        )))
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = chat_id;
    app.sync_conversation();
    assert_eq!(app.conversation.conversation.len(), 3);
    // One settle frame: opening the conversation starts
    // its presence watch (a subscription command), which
    // belongs to the opening, not to the server events
    // measured below.
    app.poll_backend(&ctx);
    while cmd_rx.try_recv().is_ok() {}

    // The middle message goes; its neighbours stay.
    tx.send(BackendEvent::MessageDeletedForMe {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "m2".to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(mirror_bodies(&app, chat_id), ["one", "three"]);
    assert_eq!(archived_bodies(&app), ["one", "three"], "the archive removes it too");
    assert_eq!(app.conversation.conversation.len(), 2, "the open conversation rebuilds without it");
    assert!(
        !app.session.protocol_ids.contains_key(&message_id(CHAT_JID, "m2")),
        "its helper entries go with it"
    );
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview,
        "three",
        "the preview still shows the newest message"
    );
    assert!(cmd_rx.try_recv().is_err(), "adopting a delete-for-me sends nothing back");

    // Deleting the newest moves the preview back.
    tx.send(BackendEvent::MessageDeletedForMe {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "m3".to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(mirror_bodies(&app, chat_id), ["one"]);
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview,
        "one",
        "the preview follows the new newest message"
    );
    assert_eq!(store_row(&app).preview, "one", "and the archive row follows");

    // A delete for a message that is not here changes
    // nothing and does not panic.
    tx.send(BackendEvent::MessageDeletedForMe {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "nope".to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(mirror_bodies(&app, chat_id), ["one"]);
    assert_eq!(archived_bodies(&app), ["one"]);
    assert!(cmd_rx.try_recv().is_err());
}


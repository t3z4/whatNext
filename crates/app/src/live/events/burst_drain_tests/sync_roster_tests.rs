// Burst-drain tests: sync lifecycle and roster naming under a full event burst.

/// An interrupted drain is not a completion:
/// the sync row stays up and synced_once stays unlatched
/// until a real completion arrives.
#[test]
pub(super) fn interrupted_sync_never_latches_synced_once() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::SyncProgress { percent: None }).unwrap();
    tx.send(BackendEvent::SyncInterrupted).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(session.syncing, "the row stays up after an interruption");
    assert!(!session.synced_once, "an interruption never latches synced_once");
    tx.send(BackendEvent::SyncCompleted).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(!session.syncing);
    assert!(session.synced_once);
}

/// C-6: Connected and the first SyncCompleted use the
/// same healable-title predicate, so a group chat with a
/// fully resolved title is reported by neither: on the
/// base tree SyncCompleted adds every group chat, so the
/// second half of this test emits a ResolveTitles naming
/// the group and fails.
#[test]
pub(super) fn resolved_group_title_is_reported_by_neither_connect_nor_first_sync() {
    const GROUP_JID: &str = "120363000000000042@g.us";
    let group_upsert = || {
        BackendEvent::ChatUpsert(LiveChat {
            jid: GROUP_JID.to_owned(),
            title: "Weekend Group".to_owned(),
            kind: LiveChatKind::Group,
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
    };
    let reported = |cmd_rx: &std::sync::mpsc::Receiver<BackendCommand>| -> Vec<String> {
        cmd_rx
            .try_iter()
            .filter_map(|cmd| match cmd {
                BackendCommand::ResolveTitles { jids } => Some(jids),
                _ => None,
            })
            .flatten()
            .collect()
    };
    // Connected path.
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(group_upsert()).unwrap();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let _ = reported(&cmd_rx);
    tx.send(BackendEvent::Connected { account: "Test account".to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        reported(&cmd_rx).is_empty(),
        "Connected reports no resolved title"
    );
    // First SyncCompleted path, on a fresh session whose
    // synced_once has not latched yet.
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(group_upsert()).unwrap();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let _ = reported(&cmd_rx);
    tx.send(BackendEvent::SyncCompleted).unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        reported(&cmd_rx).is_empty(),
        "the first SyncCompleted reports the same title set as Connected: no resolved titles"
    );
}

/// The library can deliver the completion before the
/// Connected event that nominally starts the episode
/// (both were observed in the same millisecond on a
/// fresh pairing). The trailing Connected must not
/// re-arm the sync row or clear the completion hold:
/// the row retires at the completion, not 180 s later
/// at the quiet fallback.
#[test]
pub(super) fn connected_after_sync_completed_does_not_rearm_the_sync_row() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::SyncCompleted).unwrap();
    tx.send(BackendEvent::Connected { account: "Test account".to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(session.synced_once);
    assert!(
        !session.syncing,
        "a trailing Connected re-armed a completed sync: the row would sit for 180 s"
    );
    assert!(
        session.sync_completed_at.is_some(),
        "the completion hold survives the trailing Connected"
    );
    assert_eq!(session.sync_percent, Some(100));
}

/// An episode whose completion never
/// arrives still ends at the quiet bound, even while
/// unrelated work sits in the event queue and a batch flush
/// is pending: the bound is measured from the last
/// sync-bearing activity only, and the fallback clear is
/// not a completion, so synced_once stays unlatched.
#[test]
pub(super) fn missing_completion_episode_ends_at_the_quiet_bound() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::SyncProgress { percent: Some(100) }).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(session.syncing && session.sync_finishing);
    // The last sync-bearing activity falls outside the
    // quiet window, an unrelated event waits unapplied in
    // the queue, and a batch flush is still pending: none
    // of that may hold the row past the bound.
    app.session
        .event_queue
        .push_back(BackendEvent::PinChanged { chat_jid: CHAT_JID.to_owned(), pinned: true });
    app.session.event_batch.flush_pending = true;
    if let Some(session) = &mut app.session.live {
        session.sync_last_activity =
            Some(std::time::Instant::now() - std::time::Duration::from_secs(181));
    }
    app.poll_backend(&ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(!session.syncing, "the episode ends at the quiet bound");
    assert!(!session.synced_once, "a fallback clear never latches synced_once");
    assert_eq!(session.sync_percent, None, "no invented completion percent survives");
    assert!(!session.sync_finishing, "the finishing phase ends with the episode");
}

/// A name learned under one of a person's
/// JID forms resolves under the other form too. The sender
/// name arrives under the LID form; the directory must
/// answer a phone-form query, and a name seeded under the
/// phone form before the pairing was known must answer a
/// LID-form query once the saved-contacts report lands.
#[test]
pub(super) fn names_resolve_under_both_jid_forms() {
    const PERSON_PN: &str = "6285550001111@s.whatsapp.net";
    const PERSON_LID: &str = "5550001111@lid";
    const GROUP: &str = "120363000000000009@g.us";
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![saved_contact(PERSON_PN, "Sarah", &[PERSON_LID])],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    // A group message whose sender is addressed by LID.
    let mut msg = LiveMessage::text("c1", GROUP, Some("Sarah".to_owned()), "hello", BASE_TS, false);
    msg.sender_jid = Some(PERSON_LID.to_owned());
    tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert_eq!(session.names.get(PERSON_LID).map(String::as_str), Some("Sarah"));
    assert_eq!(
        session.names_resolve(PERSON_PN),
        Some("Sarah"),
        "a name learned under the LID form resolves for a phone-form query"
    );
    assert_eq!(session.names_resolve(PERSON_LID), Some("Sarah"));

    // The other direction: the name is already in the
    // directory under the phone form when the pairing
    // report lands; the report backfills the LID form.
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    if let Some(session) = &mut app.session.live {
        session.names.insert(PERSON_PN.to_owned(), "Sarah".to_owned());
    }
    tx.send(BackendEvent::SavedContacts {
        contacts: vec![saved_contact(PERSON_PN, "Sarah", &[PERSON_LID])],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert_eq!(
        session.names_resolve(PERSON_LID),
        Some("Sarah"),
        "a name learned under the phone form resolves for a LID-form query"
    );
    assert_eq!(session.names.get(PERSON_LID).map(String::as_str), Some("Sarah"));
}

/// Only library-reported numbers are
/// kept, max-clamped within the episode, and a mid-sync stamp
/// never reads as 100: that value belongs to completion.
#[test]
pub(super) fn sync_percent_is_reported_max_clamped_and_never_100_mid_sync() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::SyncProgress { percent: None }).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.session.live.as_ref().unwrap().sync_percent, None, "no report, no number");
    tx.send(BackendEvent::SyncProgress { percent: Some(40) }).unwrap();
    tx.send(BackendEvent::SyncProgress { percent: Some(25) }).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert_eq!(session.sync_percent, Some(40), "the strongest stamp of the episode wins");
    assert!(session.syncing);
    tx.send(BackendEvent::SyncProgress { percent: Some(100) }).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert_eq!(session.sync_percent, Some(99), "a mid-sync stamp never displays as finished");
    assert!(session.syncing && !session.synced_once);
}

/// Completion is the only source of
/// 100 and starts the brief hold; fresh progress cancels the
/// hold and starts a clean episode.
#[test]
pub(super) fn sync_completion_holds_100_until_new_progress() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::SyncProgress { percent: Some(55) }).unwrap();
    tx.send(BackendEvent::SyncCompleted).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert_eq!(session.sync_percent, Some(100));
    assert!(session.sync_completed_at.is_some(), "the completed state holds briefly");
    tx.send(BackendEvent::SyncProgress { percent: Some(10) }).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(session.sync_completed_at.is_none(), "new progress cancels the hold");
    assert_eq!(session.sync_percent, Some(10), "a fresh episode starts from its own reports");
    assert!(session.syncing);
}

/// An interruption that arrives
/// after a completed episode starts a new episode, so the
/// completed 100 never displays as mid-sync progress.
#[test]
pub(super) fn sync_interruption_after_completion_starts_a_clean_episode() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::SyncProgress { percent: Some(80) }).unwrap();
    tx.send(BackendEvent::SyncCompleted).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.session.live.as_ref().unwrap().sync_percent, Some(100));
    tx.send(BackendEvent::SyncInterrupted).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(session.syncing, "the interrupted drain keeps the row up");
    assert!(session.sync_paused, "the interruption arms the Settings warning row");
    assert_eq!(session.sync_percent, None, "the completed 100 does not ride into the new episode");
    assert!(session.sync_completed_at.is_none());
    // Fresh progress means the drain resumed: the warning
    // row stands down, and completion keeps it down.
    tx.send(BackendEvent::SyncProgress { percent: Some(10) }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(!app.session.live.as_ref().unwrap().sync_paused);
    tx.send(BackendEvent::SyncInterrupted).unwrap();
    tx.send(BackendEvent::SyncCompleted).unwrap();
    drain_all(&mut app, &ctx);
    assert!(!app.session.live.as_ref().unwrap().sync_paused);
}

/// The flag needs both halves, the
/// episode stamp at its 99 ceiling AND sync work still
/// being applied after it (an app-state patch, or any
/// other event: the tail is receipts, messages and history
/// chunks too); completion and interruption clear it.
#[test]
pub(super) fn sync_finishing_needs_the_ceiling_and_late_work() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    // A patch before any progress: no episode, no flag.
    tx.send(BackendEvent::PinChanged { chat_jid: CHAT_JID.to_owned(), pinned: true }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(!app.session.live.as_ref().unwrap().sync_finishing);
    // Progress short of the ceiling, then a patch: still no.
    tx.send(BackendEvent::SyncProgress { percent: Some(50) }).unwrap();
    tx.send(BackendEvent::PinChanged { chat_jid: CHAT_JID.to_owned(), pinned: false }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        !app.session.live.as_ref().unwrap().sync_finishing,
        "a patch at 50 is mid-sync work, not finishing"
    );
    // The ceiling (a reported 100 clamps to 99 mid-sync),
    // then a patch: the finishing phase.
    tx.send(BackendEvent::SyncProgress { percent: Some(100) }).unwrap();
    tx.send(BackendEvent::MuteChanged {
        chat_jid: CHAT_JID.to_owned(),
        muted: true,
        mute_until: 0,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert_eq!(session.sync_percent, Some(99));
    assert!(session.sync_finishing, "a patch after the ceiling is the finishing phase");
    // Completion clears it.
    tx.send(BackendEvent::SyncCompleted).unwrap();
    drain_all(&mut app, &ctx);
    assert!(!app.session.live.as_ref().unwrap().sync_finishing, "completion clears the phase");
    // A new episode can reach finishing again through work
    // that is not an app-state patch at all: a roster
    // upsert landing while the stamp sits at the ceiling
    // is sync tail work, and the row must not sit at a bare
    // 99 through it.
    tx.send(BackendEvent::SyncProgress { percent: Some(100) }).unwrap();
    tx.send(dm_upsert("628999888777@s.whatsapp.net")).unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.session.live.as_ref().unwrap().sync_finishing,
        "non-patch work at the ceiling is the finishing phase too"
    );
    // An interruption clears it, and does not re-enter it
    // through the drain's own per-event note.
    tx.send(BackendEvent::SyncInterrupted).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(!session.sync_finishing, "an interruption clears the finishing phase");
    assert!(session.syncing, "the interrupted drain keeps the row up");
}

/// Inserts, renames, verified
/// changes and removals bump it, and so does a re-upsert
/// that moves only a filter field (the preview the search
/// reads, the unread count the Unread filter reads); a
/// re-upsert that changes nothing and a repeated verified
/// name do not.
#[test]
pub(super) fn roster_generation_tracks_roster_changes_only() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let generation = |app: &App| app.session.live.as_ref().unwrap().roster_generation;
    assert_eq!(generation(&app), 0);
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(generation(&app), 1, "the insert bumps it");
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(generation(&app), 1, "an identical re-upsert changes no roster entry");
    tx.send(BackendEvent::ChatRenamed {
        chat_jid: CHAT_JID.to_owned(),
        title: "Sarah Connor".to_owned(),
        authoritative: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(generation(&app), 2, "a rename bumps it");
    tx.send(BackendEvent::VerifiedNameResult {
        jid: CHAT_JID.to_owned(),
        name: Some("Sarah Connor".to_owned()),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(generation(&app), 3, "a verified name landing bumps it");
    tx.send(BackendEvent::VerifiedNameResult {
        jid: CHAT_JID.to_owned(),
        name: Some("Sarah Connor".to_owned()),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(generation(&app), 3, "the same verified name again does not");
    // A re-upsert that moves only the preview: the title
    // and every flag restate the current row, but the
    // search reads the preview, so this is a roster
    // change.
    let mut preview_only = dm_upsert(CHAT_JID);
    if let BackendEvent::ChatUpsert(chat) = &mut preview_only {
        chat.title = "Sarah Connor".to_owned();
        chat.preview = "a different preview".to_owned();
    }
    tx.send(preview_only).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(generation(&app), 4, "a preview-only re-upsert bumps it");
    // The same re-upsert again changes nothing at all.
    let mut identical = dm_upsert(CHAT_JID);
    if let BackendEvent::ChatUpsert(chat) = &mut identical {
        chat.title = "Sarah Connor".to_owned();
        chat.preview = "a different preview".to_owned();
    }
    tx.send(identical).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(generation(&app), 4, "an identical re-upsert still does not");
    // A re-upsert that moves only the unread count: the
    // Unread filter reads it, so this is a roster change
    // too.
    let mut unread_only = dm_upsert(CHAT_JID);
    if let BackendEvent::ChatUpsert(chat) = &mut unread_only {
        chat.title = "Sarah Connor".to_owned();
        chat.preview = "a different preview".to_owned();
        chat.unread = 2;
    }
    tx.send(unread_only).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(generation(&app), 5, "an unread-only re-upsert bumps it");
    tx.send(BackendEvent::ChatDeleted {
        chat_jid: CHAT_JID.to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(generation(&app), 6, "the removal bumps it");
}

/// The visible-chats memo keys
/// on the roster generation, so a re-upsert that moves
/// only a filter input must still move the visible set: a
/// preview-only change under a search query (the chat
/// stops matching), and an unread-only change under the
/// Unread filter (the chat starts matching).
#[test]
pub(super) fn visible_chats_follow_filter_only_upserts() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.search = "hello".to_owned();
    assert_eq!(app.visible_chats().len(), 1, "the preview matches the search");
    let mut preview_only = dm_upsert(CHAT_JID);
    if let BackendEvent::ChatUpsert(chat) = &mut preview_only {
        chat.preview = "goodbye".to_owned();
    }
    tx.send(preview_only).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.visible_chats().is_empty(), "a preview-only upsert leaves the search");
    app.chatlist.search = String::new();
    app.chatlist.filter = core::filter::ChatFilter::Unread;
    assert!(app.visible_chats().is_empty(), "no unread chats yet");
    let mut unread_only = dm_upsert(CHAT_JID);
    if let BackendEvent::ChatUpsert(chat) = &mut unread_only {
        chat.preview = "goodbye".to_owned();
        chat.unread = 2;
    }
    tx.send(unread_only).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.visible_chats().len(), 1, "an unread-only upsert enters the Unread view");
}

/// The label-filter memo keys on a
/// fold of the label's member set, not the member count,
/// so a tag/untag swap that preserves the count still
/// re-runs the filter and the visible set follows the
/// new member.
#[test]
pub(super) fn visible_chats_follow_a_same_count_label_swap() {
    const OTHER_JID: &str = "6289876543210@s.whatsapp.net";
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    tx.send(dm_upsert(OTHER_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let first_id = jid_id(CHAT_JID);
    let other_id = jid_id(OTHER_JID);
    let visible_ids = |app: &App| -> Vec<u64> {
        let indices: Vec<usize> = app.visible_chats().iter().copied().collect();
        indices.iter().map(|&index| app.chatlist.chats[index].id).collect()
    };
    app.panels.business.label_filter = Some("l1".to_owned());
    app.panels.business.chat_labels.entry(CHAT_JID.to_owned()).or_default().insert("l1".to_owned());
    assert_eq!(visible_ids(&app), vec![first_id], "only the tagged chat shows");
    // Untag the first chat and tag the second: the count
    // carrying the label is still one.
    if let Some(set) = app.panels.business.chat_labels.get_mut(CHAT_JID) {
        set.remove("l1");
    }
    app.panels
        .business
        .chat_labels
        .entry(OTHER_JID.to_owned())
        .or_default()
        .insert("l1".to_owned());
    assert_eq!(visible_ids(&app), vec![other_id], "the swap moves the visible set");
}

/// At or under
/// the cap nothing is held back; over the cap the first
/// chunk is exactly the cap and the remainder keeps every
/// remaining ID in order, so chunked application covers the
/// receipt exactly once.
#[test]
pub(super) fn receipt_split_holds_back_only_the_overflow() {
    let ids: Vec<String> = (0..300).map(|i| format!("m-{i}")).collect();
    let (chunk, rest) = split_receipt_ids(ids.clone(), MAX_EVENTS_PER_FRAME);
    assert_eq!(chunk.len(), MAX_EVENTS_PER_FRAME);
    assert_eq!(rest.len(), 300 - MAX_EVENTS_PER_FRAME);
    let mut rejoined = chunk.clone();
    rejoined.extend(rest.iter().cloned());
    assert_eq!(rejoined, ids, "the chunks rejoin into the receipt, in order");
    let (chunk, rest) = split_receipt_ids(ids[..10].to_vec(), MAX_EVENTS_PER_FRAME);
    assert_eq!(chunk.len(), 10);
    assert!(rest.is_empty(), "an in-cap receipt has no continuation");
}

/// One receipt naming
/// more messages than the per-frame cap still advances
/// every named message: the continuation chunks lose no ID
/// and duplicate none. The advance is durable at the levels
/// the design keeps whole: the archive's rows (the mirror
/// holds only its retained window, ) and the
/// receipt log, and the mirrored rows advance in place.
#[test]
pub(super) fn oversized_receipt_advances_every_message_across_chunks() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    let total = MAX_EVENTS_PER_FRAME + 44;
    let mut ids: Vec<String> = Vec::new();
    for i in 0..total {
        let pid = format!("own-{i}");
        ids.push(pid.clone());
        tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
            pid,
            CHAT_JID,
            None,
            "mine",
            BASE_TS + i as i64,
            true,
        )))
        .unwrap();
    }
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::Receipt {
        chat_jid: CHAT_JID.to_owned(),
        message_ids: ids,
        kind: ReceiptKind::Read,
        at: BASE_TS + 10_000,
        actor: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let rows = &app.session.live.as_ref().unwrap().messages[&chat_id];
    assert_eq!(rows.len(), MIRROR_RETENTION_BACKGROUND, "the mirror holds its window");
    assert!(
        rows.iter().all(|(_, m)| m.delivery == Some(Delivery::Read)),
        "every mirrored message the receipt named advanced to Read"
    );
    let archived =
        app.session.live.as_ref().unwrap().store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    assert_eq!(archived.len(), total, "no message was filed twice");
    let archived_ids: std::collections::HashSet<&str> =
        archived.iter().map(|(m, _)| m.id.as_str()).collect();
    assert_eq!(archived_ids.len(), total, "the archive holds each message exactly once");
    assert!(
        archived.iter().all(|(m, _)| m.delivery == Some(backend::DeliveryState::Read)),
        "every message the receipt named advanced to Read in the archive"
    );
    assert_eq!(
        app.session.receipt_log.len(),
        total,
        "the receipt log recorded each ID exactly once"
    );
}

/// Once a batch flush has rebuilt a
/// chat's position index, the index is complete, so a lookup
/// for a genuinely new message proves absence from the index
/// alone, and a second burst of new messages files each one
/// exactly once (a completeness lie would duplicate rows).
#[test]
pub(super) fn complete_index_files_new_bursts_without_duplicates() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    let chat_id = jid_id(CHAT_JID);
    let burst = |tx: &std::sync::mpsc::Sender<BackendEvent>, from: i64, to: i64| {
        for i in from..to {
            tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
                format!("c-{i}"),
                CHAT_JID,
                Some("Sender".to_owned()),
                "burst",
                BASE_TS + i,
                false,
            )))
            .unwrap();
        }
    };
    burst(&tx, 0, 30);
    drain_all(&mut app, &ctx);
    {
        let session = app.session.live.as_mut().unwrap();
        assert!(
            session.msg_index_complete.contains(&chat_id),
            "the flush rebuild completes the index"
        );
        assert!(session.message_position(chat_id, message_id(CHAT_JID, "c-7")).is_some());
        assert_eq!(session.message_position(chat_id, message_id(CHAT_JID, "absent")), None);
    }
    burst(&tx, 30, 60);
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert_eq!(session.messages[&chat_id].len(), 60, "every new message filed exactly once");
}

/// Files one pending local echo the way `send_live_text`
/// does: appended to the chat's vec and recorded in its
/// position index.
pub(super) fn file_sending_echo(app: &mut App, chat_id: u64, local_id: u64, body: &str, ts: i64) {
    let session = app.session.live.as_mut().unwrap();
    let mut echo = Message::mine(local_id, body.to_owned(), "…");
    echo.delivery = Some(Delivery::Sending);
    let entry = session.messages.entry(chat_id).or_default();
    entry.push((ts, echo));
    session.msg_index.entry(chat_id).or_default().insert(local_id, entry.len() - 1);
}

/// Seeds the chat and drives its position index complete
/// the way a batch flush does, returning the chat ID.
pub(super) fn seed_complete_chat(
    app: &mut App,
    tx: &std::sync::mpsc::Sender<BackendEvent>,
    ctx: &egui::Context,
) -> u64 {
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    tx.send(incoming("seed-1", BASE_TS)).unwrap();
    drain_all(app, ctx);
    let chat_id = jid_id(CHAT_JID);
    assert!(
        app.session.live.as_ref().unwrap().msg_index_complete.contains(&chat_id),
        "the flush rebuild completes the index"
    );
    chat_id
}

/// Binding an echo to its protocol ID must
/// move the index entry with it. While the index claims
/// completeness, a stale entry for the dead local ID and no
/// entry for the protocol ID make `message_position` prove
/// a false absence, and the backend's own upsert of the
/// sent message then files a duplicate row.
#[test]
pub(super) fn message_sent_bind_keeps_complete_index_truthful() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let chat_id = seed_complete_chat(&mut app, &tx, &ctx);
    let local_id = 9_000_001;
    file_sending_echo(&mut app, chat_id, local_id, "hello", BASE_TS + 10);
    tx.send(BackendEvent::MessageSent {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "proto-1".to_owned(),
        echo_id: None,
        link_preview: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let mid = message_id(CHAT_JID, "proto-1");
    {
        let session = app.session.live.as_mut().unwrap();
        assert_eq!(
            session.message_position(chat_id, mid),
            Some(1),
            "the bound protocol ID resolves to the echo's row"
        );
        assert_eq!(
            session.message_position(chat_id, local_id),
            None,
            "the dead local ID no longer resolves"
        );
    }
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "proto-1",
        CHAT_JID,
        None,
        "hello",
        BASE_TS + 10,
        true,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    let rows = &app.session.live.as_ref().unwrap().messages[&chat_id];
    assert_eq!(rows.len(), 2, "the upsert replaces the bound echo, never duplicates it");
    assert_eq!(rows.iter().filter(|(_, m)| m.id == mid).count(), 1);
}

/// The receipt fallback binds
/// the oldest pending echo when the backend never upserted
/// the send; that bind must move the index entry too, for
/// the same completeness reason as the MessageSent bind.
#[test]
pub(super) fn receipt_fallback_bind_keeps_complete_index_truthful() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let chat_id = seed_complete_chat(&mut app, &tx, &ctx);
    let local_id = 9_000_002;
    file_sending_echo(&mut app, chat_id, local_id, "hello again", BASE_TS + 10);
    tx.send(BackendEvent::Receipt {
        chat_jid: CHAT_JID.to_owned(),
        message_ids: vec!["proto-2".to_owned()],
        kind: ReceiptKind::Delivered,
        at: BASE_TS + 11,
        actor: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let mid = message_id(CHAT_JID, "proto-2");
    {
        let session = app.session.live.as_mut().unwrap();
        assert_eq!(
            session.message_position(chat_id, mid),
            Some(1),
            "the receipt-bound protocol ID resolves to the echo's row"
        );
        assert_eq!(session.message_position(chat_id, local_id), None);
    }
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "proto-2",
        CHAT_JID,
        None,
        "hello again",
        BASE_TS + 10,
        true,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    let rows = &app.session.live.as_ref().unwrap().messages[&chat_id];
    assert_eq!(rows.len(), 2, "the upsert replaces the bound echo, never duplicates it");
    assert_eq!(rows.iter().filter(|(_, m)| m.id == mid).count(), 1);
}

/// A sender naming that lands in the
/// same batch as the message's own upsert still rewrites the
/// ARCHIVE row: the rename defers to the batch flush instead
/// of UPDATEing a row that does not exist yet and being
/// overwritten by the queued upsert copy.
#[test]
pub(super) fn sender_naming_in_the_upserts_batch_rewrites_the_archive() {
    const GROUP: &str = "120363000000000002@g.us";
    const SENDER: &str = "6281234567890@s.whatsapp.net";
    let (mut app, tx, ctx, _cmd_rx) = live_app();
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
    let mut msg = LiveMessage::text("g-1", GROUP, None, "hello group", BASE_TS, false);
    msg.sender = Some("6281234567890".to_owned());
    msg.sender_jid = Some(SENDER.to_owned());
    // One drain applies both events in a single batch.
    tx.send(BackendEvent::MessageUpsert(msg)).unwrap();
    tx.send(BackendEvent::SenderNamed { sender_jid: SENDER.to_owned(), name: "Sarah".to_owned() })
        .unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    let mirror = &session.messages[&jid_id(GROUP)];
    assert_eq!(mirror[0].1.sender.as_deref(), Some("Sarah"), "the mirror label is renamed");
    let stored = session.store.as_ref().unwrap().messages(GROUP).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(
        stored[0].0.sender.as_deref(),
        Some("Sarah"),
        "the archive row is renamed too, not overwritten by the queued copy"
    );
}

/// A fake roster with a parent group and a
/// linked child yields one community containing the child.
#[test]
pub(super) fn community_structure_derives_from_parent_links() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    for chat in backend::fake::scripted_chats() {
        tx.send(BackendEvent::ChatUpsert(chat)).unwrap();
    }
    drain_all(&mut app, &ctx);
    let communities = app.communities();
    assert_eq!(communities.len(), 1, "one community from the parent link");
    let community = &communities[0];
    assert_eq!(community.name, "Weekend Community (live demo)");
    assert_eq!(
        community.announcement_chat_id,
        jid_id(backend::fake::FAKE_COMMUNITY_JID),
        "the parent is the announcement chat"
    );
    assert_eq!(
        community.group_chat_ids,
        vec![jid_id(backend::fake::FAKE_GROUP_JID)],
        "the linked group is its member"
    );
}

/// P6: a ChatCommunity report with no parent stands a
/// linked group alone again (the unlink answer's shape),
/// and a CommunityDeactivated answer removes the parent
/// chat while its subgroups keep their chats, unlinked.
#[test]
pub(super) fn community_unlink_and_deactivation_apply() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    for chat in backend::fake::scripted_chats() {
        tx.send(BackendEvent::ChatUpsert(chat)).unwrap();
    }
    drain_all(&mut app, &ctx);
    assert_eq!(app.communities().len(), 1, "the scripted community derives");
    let group_id = jid_id(backend::fake::FAKE_GROUP_JID);
    tx.send(BackendEvent::ChatCommunity {
        chat_jid: backend::fake::FAKE_GROUP_JID.to_owned(),
        parent_jid: None,
        is_parent: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.chatlist.chats.iter().find(|c| c.id == group_id).is_some_and(|c| c.community.is_none()),
        "the unlinked group's tag clears"
    );
    assert_eq!(
        app.communities()[0].group_chat_ids,
        Vec::<u64>::new(),
        "the community remains, with no linked groups"
    );
    tx.send(BackendEvent::ChatCommunity {
        chat_jid: backend::fake::FAKE_GROUP_JID.to_owned(),
        parent_jid: Some(backend::fake::FAKE_COMMUNITY_JID.to_owned()),
        is_parent: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.communities().len(), 1, "the re-linked community derives again");
    tx.send(BackendEvent::CommunityDeactivated {
        community_jid: backend::fake::FAKE_COMMUNITY_JID.to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let parent_id = jid_id(backend::fake::FAKE_COMMUNITY_JID);
    assert!(!app.chatlist.chats.iter().any(|c| c.id == parent_id), "the parent chat is removed");
    assert!(
        app.chatlist.chats.iter().find(|c| c.id == group_id).is_some_and(|c| c.community.is_none()),
        "the subgroup survives, unlinked"
    );
    assert_eq!(app.communities().len(), 0, "no community remains");
}


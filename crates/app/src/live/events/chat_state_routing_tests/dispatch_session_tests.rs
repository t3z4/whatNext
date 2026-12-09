// Chat-state routing tests: dispatch and session events.

/// A history fetch whose dispatch fails arms
/// no Fetching latch, in the chat path and the channel
/// path alike: the latch clears only in the fetch's
/// event arms, which a dead channel can never produce.
#[test]
pub(super) fn history_latches_release_when_the_dispatch_fails() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store
            .upsert_message(
                &LiveMessage::text(
                    "history-anchor",
                    CHAT_JID,
                    Some("Sender".to_owned()),
                    "old",
                    BASE_TS,
                    false,
                ),
                0,
            )
            .unwrap();
    }
    drop(cmd_rx);
    app.request_older_page(chat_id);
    assert_ne!(
        app.session.live.as_ref().unwrap().history.get(&chat_id),
        Some(&crate::live::HistoryFetch::Fetching),
        "a failed chat history dispatch releases the latch"
    );
    app.fetch_channel_page(CHAT_JID, None);
    assert_ne!(
        app.session.live.as_ref().unwrap().channel_history.get(&chat_id),
        Some(&crate::live::HistoryFetch::Fetching),
        "a failed channel history dispatch releases the latch"
    );
}

/// Opening a channel on a dead channel strands
/// neither the list mark nor the per-channel info mark.
#[test]
pub(super) fn channel_requests_release_when_the_dispatch_fails() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    drop(cmd_rx);
    app.open_channel(chat_id);
    let session = app.session.live.as_ref().unwrap();
    assert!(!session.channels_list_requested, "the list mark releases on dispatch failure");
    assert!(
        !session.channel_info_requested.contains(CHAT_JID),
        "the info mark releases on dispatch failure"
    );
}

/// A media fetch whose dispatch fails records
/// Failed, never a stranded Loading (photo leg; the
/// sticker, voice and video legs share the shape and
/// are covered by media_fetches_release below).
#[test]
pub(super) fn photo_fetch_releases_when_the_dispatch_fails() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(photo_message("fetch-fail-photo", BASE_TS, false)))
        .unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "fetch-fail-photo");
    drop(cmd_rx);
    app.ensure_photo_fetch(mid);
    assert_eq!(
        app.media.photo_fetch.get(&mid),
        Some(&crate::state::PhotoFetchState::Failed),
        "a failed dispatch records Failed, not a stranded Loading"
    );
}

/// The sticker, voice and video fetch states
/// settle the same way on a failed dispatch.
#[test]
pub(super) fn media_fetches_release_when_the_dispatch_fails() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(sticker_message("fetch-fail-sticker", false))).unwrap();
    tx.send(BackendEvent::MessageUpsert(voice_message("fetch-fail-voice", BASE_TS))).unwrap();
    tx.send(BackendEvent::MessageUpsert(video_message("fetch-fail-video", BASE_TS, false, false)))
        .unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    drop(cmd_rx);
    let sticker_mid = message_id(CHAT_JID, "fetch-fail-sticker");
    app.ensure_sticker_fetch(sticker_mid);
    assert_eq!(
        app.media.sticker_fetch.get(&sticker_mid),
        Some(&crate::state::PhotoFetchState::Failed),
        "a failed sticker dispatch records Failed"
    );
    let voice_mid = message_id(CHAT_JID, "fetch-fail-voice");
    app.begin_voice(voice_mid, None);
    assert_eq!(
        app.media.voice_fetch.get(&voice_mid),
        Some(&crate::state::VoiceFetchState::Failed),
        "a failed voice dispatch records Failed"
    );
    let video_mid = message_id(CHAT_JID, "fetch-fail-video");
    app.ensure_video_fetch(video_mid, false);
    assert_eq!(
        app.media.video_fetch.get(&video_mid),
        Some(&crate::state::PhotoFetchState::Failed),
        "a failed video dispatch records Failed"
    );
}

/// A fetch-once avatar mark armed for a
/// dispatch that never leaves is released, so a later
/// frame can ask again.
#[test]
pub(super) fn avatar_request_releases_when_the_dispatch_fails() {
    let (mut app, _tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    drop(cmd_rx);
    app.ensure_avatar(&ctx, CHAT_JID);
    assert!(
        !app.session.live.as_ref().unwrap().avatar_requested.contains(CHAT_JID),
        "a failed avatar dispatch releases the fetch-once mark"
    );
}

/// Seeds one text message into the open conversation
/// of the seeded chat (the sends-batch tests' helper).
pub(super) fn seed_open_message(app: &mut App, from_me: bool) -> u64 {
    app.session.event_batch.active = false;
    app.apply_message_upsert(&LiveMessage::text(
        "m1",
        CHAT_JID,
        if from_me { None } else { Some("Sender".to_owned()) },
        "hello body",
        BASE_TS,
        from_me,
    ));
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    app.sync_conversation();
    message_id(CHAT_JID, "m1")
}

/// A media download whose dispatch fails
/// strands neither the in-flight entry nor the Busy
/// notice.
#[test]
pub(super) fn download_releases_when_the_dispatch_fails() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    tx.send(BackendEvent::MessageUpsert(photo_message("dl-1", BASE_TS, false))).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    app.sync_conversation();
    let mid = message_id(CHAT_JID, "dl-1");
    drop(cmd_rx);
    app.download_media(mid);
    assert!(!app.media.downloads.contains(&mid), "no in-flight entry survives a failed dispatch");
    assert!(
        app.shell.notice.as_ref().is_none_or(|n| n.kind != crate::state::NoticeKind::Busy),
        "the Busy notice must not stand for a download that never left"
    );
}

/// Delete-for-me on a dead channel does not
/// destroy the archive row: the local apply waits for
/// the dispatch (the clear_chat discipline).
#[test]
pub(super) fn delete_for_me_waits_for_the_dispatch() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let mid = seed_open_message(&mut app, false);
    {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        assert!(
            store.messages(CHAT_JID).unwrap().iter().any(|(m, _)| m.body == "hello body"),
            "control: the row is archived"
        );
    }
    drop(cmd_rx);
    app.delete_for_me(mid);
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    assert!(
        store.messages(CHAT_JID).unwrap().iter().any(|(m, _)| m.body == "hello body"),
        "the archive row survives a delete whose dispatch failed"
    );
}

/// A revoke whose dispatch fails does not
/// tombstone the local row.
#[test]
pub(super) fn delete_for_everyone_waits_for_the_dispatch() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let mid = seed_open_message(&mut app, false);
    drop(cmd_rx);
    app.delete_for_everyone(mid);
    let row = app.conversation.conversation.iter().find(|m| m.id == mid).expect("the row stays");
    assert!(!row.deleted, "no tombstone lands when the revoke never left");
}

/// A star toggle whose dispatch fails
/// persists no flag to the archive and flips no mirror.
#[test]
pub(super) fn star_toggle_waits_for_the_dispatch() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let mid = seed_open_message(&mut app, false);
    drop(cmd_rx);
    app.toggle_star_message(mid);
    let row = app.conversation.conversation.iter().find(|m| m.id == mid).expect("the row stays");
    assert!(!row.starred, "the mirror star waits for the dispatch");
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let archived = store.messages(CHAT_JID).unwrap();
    let flags = archived.iter().find(|(m, _)| m.body == "hello body").map(|(_, f)| *f).unwrap_or(0);
    assert!(flags & store::FLAG_STARRED == 0, "the archive star waits for the dispatch");
}

/// The pin and keep toggles wait the same
/// way.
#[test]
pub(super) fn pin_and_keep_toggles_wait_for_the_dispatch() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let mid = seed_open_message(&mut app, false);
    drop(cmd_rx);
    app.toggle_pin_message(mid, backend::PinDuration::Days7);
    let row = app.conversation.conversation.iter().find(|m| m.id == mid).expect("the row stays");
    assert!(!row.pinned, "the mirror pin waits for the dispatch");
    let (mut app2, tx2, ctx2, cmd_rx2, _data_dir_guard) = live_app();
    seed_chat(&mut app2, &tx2, &ctx2);
    let chat_id = jid_id(CHAT_JID);
    let mut msg =
        LiveMessage::text("k1", CHAT_JID, Some("Sender".to_owned()), "fleeting", BASE_TS, false);
    msg.expires_at = BASE_TS + 100;
    app2.apply_message_upsert(&msg);
    app2.chatlist.selected_chat = chat_id;
    app2.sync_conversation();
    let kmid = message_id(CHAT_JID, "k1");
    drop(cmd_rx2);
    app2.toggle_keep_message(kmid);
    let row = app2.conversation.conversation.iter().find(|m| m.id == kmid).expect("the row stays");
    assert!(!row.kept, "the mirror keep waits for the dispatch");
}

/// A reaction and an edit whose dispatches
/// fail do not apply locally.
#[test]
pub(super) fn reaction_and_edit_wait_for_the_dispatch() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let mid = seed_open_message(&mut app, true);
    drop(cmd_rx);
    app.apply_reaction(mid, "\u{1f44d}");
    let row = app.conversation.conversation.iter().find(|m| m.id == mid).expect("the row stays");
    assert!(row.reactions.is_empty(), "the reaction waits for the dispatch");
    assert!(
        !app.conversation.my_reactions.contains_key(&mid),
        "my reaction waits for the dispatch"
    );
    app.apply_edit(mid, "edited body");
    let row = app.conversation.conversation.iter().find(|m| m.id == mid).expect("the row stays");
    assert_eq!(row.body, "hello body", "the edit waits for the dispatch");
}

/// An edit on an echo whose send never settled
/// has nothing to edit on the server, and the composer's
/// local apply is view-only, so the next conversation
/// rebuild would silently restore the original body. The
/// composer path therefore never arms the edit: no
/// EditMessage leaves and the original body stands.
#[test]
pub(super) fn editing_an_unsettled_echo_is_refused() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let mid = seed_open_message(&mut app, true);
    let chat_id = jid_id(CHAT_JID);
    // The echo's send failed: it never landed.
    {
        let session = app.session.live.as_mut().unwrap();
        let row = session
            .messages
            .get_mut(&chat_id)
            .unwrap()
            .iter_mut()
            .find(|(_, m)| m.id == mid)
            .unwrap();
        row.1.delivery = Some(Delivery::Failed);
    }
    app.sync_conversation();
    app.start_edit(mid);
    assert_eq!(
        app.conversation.composer.editing_id, None,
        "an unsettled echo cannot be armed for editing"
    );
    // The composer send path applies an edit only for an
    // armed target; unarmed, nothing is dispatched.
    if let Some(edit_id) = app.conversation.composer.editing_id {
        app.apply_edit(edit_id, "edited body");
    }
    let dispatched_edit = std::iter::from_fn(|| cmd_rx.try_recv().ok())
        .any(|command| matches!(command, BackendCommand::EditMessage { .. }));
    assert!(!dispatched_edit, "no edit leaves for a message that never landed");
    app.sync_conversation();
    let row = app.conversation.conversation.iter().find(|m| m.id == mid).expect("the row stays");
    assert_eq!(row.body, "hello body", "the original body stands");
}

/// The text-message edit
/// rollback snapshot is session-scoped, so an edit
/// dispatched in a session that ends before its outcome
/// arrives must not leave its pending_edits entry behind
/// for the next session to spend. On this tree the entry
/// survives end_live_session, keyed by the message's
/// deterministic id, so a later EditMessageFailed in the
/// next session would roll the message back to the ended
/// session's pre-edit body.
#[test]
pub(super) fn a_text_edit_snapshot_from_an_ended_session_is_not_spent_by_the_next_session() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let mid = seed_open_message(&mut app, true);
    // Session 1: the edit leaves and parks its rollback
    // snapshot; no outcome ever arrives for it.
    app.apply_edit(mid, "a corrected body");
    let left = std::iter::from_fn(|| cmd_rx.try_recv().ok()).find_map(|command| match command {
        BackendCommand::EditMessage { new_body, .. } => Some(new_body),
        _ => None,
    });
    assert_eq!(left, Some("a corrected body".to_owned()), "control: the edit left");
    assert_eq!(
        app.conversation.pending_edits.get(&mid),
        Some(&("hello body".to_owned(), false)),
        "control: the snapshot holds the pre-edit body"
    );
    // The session ends with the edit unsettled: its
    // event channel drops with the session, so no
    // outcome for it can ever land.
    app.end_live_session();
    assert!(app.session.live.is_none(), "control: the session is gone");
    // Discriminating assert: the snapshot is gone at
    // the boundary, not spent by the next session.
    assert!(
        !app.conversation.pending_edits.contains_key(&mid),
        "the ended session's edit snapshot does not survive the boundary"
    );
}

/// The
/// text-message edit rollback snapshot is run-scoped,
/// so an edit dispatched in a run that crashes before
/// its outcome arrives must not leave its pending_edits
/// entry behind for the restarted run to spend. On this
/// tree the entry survives the Crashed arm, keyed by the
/// message's deterministic id, so a later
/// EditMessageFailed in the restarted run would roll
/// the message back to the crashed run's pre-edit body.
#[test]
pub(super) fn a_text_edit_snapshot_from_a_crashed_run_is_not_spent_by_the_restarted_run() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let mid = seed_open_message(&mut app, true);
    // Run 1: the edit leaves and parks its rollback
    // snapshot; no outcome ever arrives for it.
    app.apply_edit(mid, "a corrected body");
    let left = std::iter::from_fn(|| cmd_rx.try_recv().ok()).find_map(|command| match command {
        BackendCommand::EditMessage { new_body, .. } => Some(new_body),
        _ => None,
    });
    assert_eq!(left, Some("a corrected body".to_owned()), "control: the edit left");
    assert_eq!(
        app.conversation.pending_edits.get(&mid),
        Some(&("hello body".to_owned(), false)),
        "control: the snapshot holds the pre-edit body"
    );
    // The backend crashes and restarts on the same
    // session object: the dead run's outcome for the
    // edit can never land.
    tx.send(BackendEvent::Crashed { summary: "worker died".to_owned(), restarted: true }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.session.live.is_some(), "control: the session survives the crash restart");
    // Discriminating assert: the snapshot is gone at
    // the crash boundary, not spent by the restarted run.
    assert!(
        !app.conversation.pending_edits.contains_key(&mid),
        "the crashed run's edit snapshot does not survive the crash boundary"
    );
}

/// The crash boundary releases every in-flight
/// rollback snapshot and adoption latch, not only
/// the first family that was swept: each map below
/// is documented as settled by its run's report or
/// restored by its run's failure event, and message
/// ids are deterministic across sessions, so a
/// survivor is consumed by the restarted run as if
/// it were its own (the next send's snapshot insert
/// is first-wins, so the dead run's snapshot is even
/// the one a failure restores). On the tree before
/// this sweep every release assert below fails: the
/// maps and flags cross the crash untouched.
#[test]
fn a_crash_releases_every_in_flight_snapshot_and_latch() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    // One entry in each snapshot or latch whose
    // settling event belonged to the crashed run.
    app.conversation.pending_reactions.insert(42, Some("👍".to_owned()));
    app.conversation.pending_channel_reactions.insert(42, vec![("👍".to_owned(), 1)]);
    app.conversation.pending_stars.insert(42, true);
    app.conversation.pending_pins.insert(42, true);
    app.conversation.pending_keeps.insert(42, true);
    app.conversation.pending_chat_actions.insert((42, "archive"), (false, false, false, 0));
    app.conversation.pending_lock_actions.insert(42, true);
    app.conversation.pending_blocks.insert(42, false);
    app.conversation.pending_leave.insert(42, false);
    app.conversation.pending_timers.insert(42, 3_600);
    app.conversation.pending_revokes.insert(42, false);
    app.conversation
        .pending_delete_for_me
        .insert(42, (7, photo_message("m-del", BASE_TS, false), BASE_TS));
    app.conversation.pending_clears.insert(42, true);
    app.conversation.pending_chat_deletes.insert(42);
    app.panels.business.pending_label_saves.insert("l1".to_owned(), None);
    app.panels.business.pending_chat_labels.insert(("l1".to_owned(), CHAT_JID.to_owned()), true);
    app.panels
        .business
        .pending_message_labels
        .insert(("l1".to_owned(), CHAT_JID.to_owned(), "m1".to_owned()), false);
    app.panels.business.pending_quick_saves.insert("q1".to_owned(), None);
    app.panels.business.order_dialog = Some(crate::state::OrderDialog {
        chat_jid: CHAT_JID.to_owned(),
        order_id: "o1".to_owned(),
        item_count: 1,
        total_amount_1000: 1_000,
        currency: "IDR".to_owned(),
        status: "paid".to_owned(),
        state: crate::state::OrderDialogState::Loading,
    });
    app.panels.groups.create_pending = true;
    app.panels.groups.participant_add_awaiting = Some((42, CHAT_JID.to_owned()));
    app.calls.outgoing_video = true;
    app.calls.outgoing_link = true;
    app.media.downloads.insert(42);
    app.panels.updates.reaction_pending.insert("st1".to_owned(), None);
    app.panels.updates.status_privacy_synced = true;
    app.session.contact_about_requested.insert(CHAT_JID.to_owned());
    app.panels.new_chat.checking = Some("+62".to_owned());
    // Preservation control: a recorded profile fetch
    // failure is the retry latch, not in-flight
    // state, and the boundary deliberately keeps it.
    app.panels.business.profiles_failed.insert(CHAT_JID.to_owned(), "boom".to_owned());

    tx.send(BackendEvent::Crashed { summary: "worker died".to_owned(), restarted: true }).unwrap();
    drain_all(&mut app, &ctx);

    assert!(app.session.live.is_some(), "control: the session restarts in place");
    assert!(app.conversation.pending_reactions.is_empty(), "reaction snapshot released");
    assert!(
        app.conversation.pending_channel_reactions.is_empty(),
        "channel reaction snapshot released"
    );
    assert!(app.conversation.pending_stars.is_empty(), "star snapshot released");
    assert!(app.conversation.pending_pins.is_empty(), "pin snapshot released");
    assert!(app.conversation.pending_keeps.is_empty(), "keep snapshot released");
    assert!(app.conversation.pending_chat_actions.is_empty(), "chat action snapshot released");
    assert!(app.conversation.pending_lock_actions.is_empty(), "lock action snapshot released");
    assert!(app.conversation.pending_blocks.is_empty(), "block snapshot released");
    assert!(app.conversation.pending_leave.is_empty(), "leave snapshot released");
    assert!(app.conversation.pending_timers.is_empty(), "timer snapshot released");
    assert!(app.conversation.pending_revokes.is_empty(), "revoke snapshot released");
    assert!(app.conversation.pending_delete_for_me.is_empty(), "delete-for-me snapshot released");
    assert!(app.conversation.pending_clears.is_empty(), "clear snapshot released");
    assert!(app.conversation.pending_chat_deletes.is_empty(), "chat delete snapshot released");
    assert!(app.panels.business.pending_label_saves.is_empty(), "label save snapshot released");
    assert!(app.panels.business.pending_chat_labels.is_empty(), "chat label snapshot released");
    assert!(
        app.panels.business.pending_message_labels.is_empty(),
        "message label snapshot released"
    );
    assert!(app.panels.business.pending_quick_saves.is_empty(), "quick reply snapshot released");
    assert!(
        app.panels.business.order_dialog.is_none(),
        "the order dialog's Loading state released"
    );
    assert!(!app.panels.groups.create_pending, "the group create claim released");
    assert!(
        app.panels.groups.participant_add_awaiting.is_none(),
        "the participant add wait released"
    );
    assert!(!app.calls.outgoing_video, "the outgoing video adoption flag released");
    assert!(!app.calls.outgoing_link, "the outgoing link adoption flag released");
    assert!(app.media.downloads.is_empty(), "the in-flight download set released");
    assert!(app.panels.updates.reaction_pending.is_empty(), "status reaction snapshot released");
    assert!(
        !app.panels.updates.status_privacy_synced,
        "the status privacy adoption latch released"
    );
    assert!(app.session.contact_about_requested.is_empty(), "about fetch marks released");
    assert!(app.panels.new_chat.checking.is_none(), "the number lookup in flight released");
    assert_eq!(
        app.panels.business.profiles_failed.get(CHAT_JID).map(String::as_str),
        Some("boom"),
        "the failure latch is kept on purpose"
    );
}

/// Logout drops the mirrors that belong to the
/// account that just unlinked: the Updates state is
/// documented as session-scoped, the about and
/// privacy mirrors describe the unlinked account,
/// and the account's own business profile must not
/// stand as the next account's own (its fetch is
/// skipped while a profile is held). On the tree
/// before this fix every clear assert below fails.
#[test]
fn logout_clears_the_unlinked_accounts_mirrors() {
    let (mut app, _tx, _ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.apply_status_received(viewed_status("st1", CHAT_JID));
    let mut mine = viewed_status("st2", CHAT_JID);
    mine.from_me = true;
    mine.author_name = None;
    app.apply_status_received(mine);
    app.panels.updates.viewed.insert("st1".to_owned());
    app.panels.updates.status_muted.insert(CHAT_JID.to_owned());
    app.panels.updates.reaction_actors.insert("st1".to_owned(), std::collections::HashMap::new());
    app.panels.updates.viewer = Some(crate::state::StatusViewer {
        author_jid: CHAT_JID.to_owned(),
        mine: false,
        index: 0,
        reply: String::new(),
        error: None,
        deleting: false,
        dispatched: None,
        show_viewers: false,
        started_at: None,
        held_since: None,
    });
    app.panels
        .updates
        .status_viewers
        .insert("st1".to_owned(), vec![(CHAT_JID.to_owned(), BASE_TS)]);
    app.session.contact_about.insert(CHAT_JID.to_owned(), "busy".to_owned());
    app.session.privacy_state.insert("lastseen".to_owned(), "none".to_owned());
    app.session.privacy_exception_lists.insert("lastseen".to_owned(), vec![CHAT_JID.to_owned()]);
    app.panels.business.own_profile = Some(None);
    app.panels.business.own_profile_failed = Some("boom".to_owned());
    app.conversation.pending_stars.insert(42, true);
    app.panels.groups.create_pending = true;
    // Preservation control: the other contacts'
    // profile failure latch is kept (see above).
    app.panels.business.profiles_failed.insert(CHAT_JID.to_owned(), "boom".to_owned());
    assert!(!app.panels.updates.feed.is_empty(), "control: the feed was seeded");
    assert!(!app.panels.updates.mine.is_empty(), "control: my statuses were seeded");

    app.end_live_session();

    assert!(app.session.live.is_none(), "control: the session is gone");
    assert!(app.panels.updates.feed.is_empty(), "the unlinked account's statuses leave with it");
    assert!(
        app.panels.updates.mine.is_empty(),
        "the unlinked account's own statuses leave with it"
    );
    assert!(app.panels.updates.viewed.is_empty(), "viewed marks cleared");
    assert!(app.panels.updates.status_muted.is_empty(), "status mutes cleared");
    assert!(app.panels.updates.reaction_actors.is_empty(), "reaction viewers cleared");
    assert!(app.panels.updates.status_viewers.is_empty(), "status viewer lists cleared");
    assert!(app.panels.updates.viewer.is_none(), "the open status viewer cleared");
    assert!(app.session.contact_about.is_empty(), "about mirrors cleared");
    assert!(app.session.privacy_state.is_empty(), "privacy values cleared");
    assert!(app.session.privacy_exception_lists.is_empty(), "privacy exception lists cleared");
    assert!(app.panels.business.own_profile.is_none(), "the own business profile cleared");
    assert!(app.panels.business.own_profile_failed.is_none(), "the own profile failure cleared");
    assert!(app.conversation.pending_stars.is_empty(), "logout releases in-flight state too");
    assert!(!app.panels.groups.create_pending, "logout releases the group create claim too");
    assert!(
        app.panels.business.profiles_failed.contains_key(CHAT_JID),
        "the failure latch is kept on purpose"
    );
}

/// A picture picked on the group-info page is set on
/// the new group once its answering upsert lands:
/// creation itself carries no photo, so the pending
/// bytes ride the upsert (the channel create's pattern).
#[test]
pub(super) fn a_picked_create_picture_is_set_on_the_created_group() {
    const GROUP_JID: &str = "120363412811529148@g.us";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    drain_all(&mut app, &ctx);
    while cmd_rx.try_recv().is_ok() {}
    let picture = vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];
    app.panels.groups.create_pending = true;
    app.panels.groups.pending_create_picture = Some(picture.clone());
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: GROUP_JID.to_owned(),
        title: "Weekend Builds".to_owned(),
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
    drain_all(&mut app, &ctx);
    let mut commands = Vec::new();
    while let Ok(cmd) = cmd_rx.try_recv() {
        commands.push(cmd);
    }
    assert!(
        commands.iter().any(|cmd| matches!(
            cmd,
            BackendCommand::SetGroupPicture { chat_jid, image }
                if chat_jid == GROUP_JID && image.as_deref() == Some(picture.as_slice())
        )),
        "the created group gets its picked picture: {commands:?}"
    );
    assert!(
        app.panels.groups.pending_create_picture.is_none(),
        "the pending picture is consumed by the answering upsert"
    );
    assert!(!app.panels.groups.create_pending, "the in-flight mark is cleared");
}

/// The archive flip and the mark-unread badge
/// wait for their dispatches.
#[test]
pub(super) fn chat_actions_wait_for_the_dispatch() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    drop(cmd_rx);
    app.apply_chat_action(chat_id, true, false, false);
    assert!(
        !app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().archived,
        "the archive flip waits for the dispatch"
    );
    app.mark_chat_unread(chat_id);
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().unread,
        0,
        "the unread mark waits for the dispatch"
    );
}

/// Mute, lock, the disappearing timer, leave
/// and block wait the same way.
#[test]
pub(super) fn more_chat_actions_wait_for_the_dispatch() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    drop(cmd_rx);
    app.apply_mute_for(chat_id, crate::live::MuteChoice::Always);
    assert!(
        !app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().muted,
        "the mute waits for the dispatch"
    );
    app.apply_lock_chat(chat_id, true);
    assert!(
        !app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().locked,
        "the lock waits for the dispatch"
    );
    app.set_disappearing_timer(chat_id, 86_400);
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().ephemeral_secs,
        0,
        "the timer waits for the dispatch"
    );
    app.leave_group(chat_id);
    assert!(
        !app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().archived,
        "the leave archive waits for the dispatch"
    );
    app.toggle_block_contact(chat_id);
    assert!(!app.session.blocked_chats.contains(&chat_id), "the block waits for the dispatch");
}

/// The member-label pending flag armed for a
/// dispatch that never leaves is released, so the
/// editor's Save is not disabled for the session.
#[test]
pub(super) fn member_label_pending_releases_when_the_dispatch_fails() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.panels.groups.member_label_draft = "Crew".to_owned();
    drop(cmd_rx);
    app.set_own_member_label(chat_id);
    assert!(app.panels.groups.member_label_pending.is_none(), "the pending flag releases");
}

/// A group-picture dispatch failure keeps the
/// dispatch error standing; no Busy notice overwrites
/// it, because only the outcome events can replace a
/// Busy and a failed dispatch produces none.
#[test]
pub(super) fn a_group_picture_dispatch_failure_keeps_the_error() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    drop(cmd_rx);
    app.set_group_picture(chat_id, Some(vec![1, 2, 3]));
    let notice = app.shell.notice.as_ref().expect("the dispatch error stands");
    assert_eq!(
        notice.text,
        "That action could not be sent: the session is not running. Reconnect and try again."
    );
    assert_ne!(notice.kind, crate::state::NoticeKind::Busy);
}


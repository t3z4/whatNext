// Chat-state routing tests: chat-row flush failure handling.

// Audit C-4: the batch flush surfaces its message-upsert
// failures through the archive-write notice, and every
// other store write in the same flush (favorite, delivery,
// poll tally, event tally, and the deferred writes) must
// surface the same way instead of dropping its result.
// Each test puts the archive into a state where the queued
// write really fails, drives the flush step that owns the
// write, and asserts the failure reached the notice.

/// Runs one raw SQL batch against the harness store, so a
/// test can make the archive fail on demand (a corrupt
/// message payload, a missing table).
pub(super) fn fail_store(app: &App, sql: &str) {
    app.session
        .live
        .as_ref()
        .unwrap()
        .store
        .as_ref()
        .unwrap()
        .test_support_execute(sql)
        .unwrap();
}

/// Asserts the flush surfaced an archive write failure in
/// the user notice, the shape `surface_archive_write_failure`
/// produces for the flush's upsert step.
pub(super) fn assert_archive_failure_notice(app: &App) {
    let notice = app.shell.notice.as_ref().expect("the failed flush write is surfaced");
    assert_eq!(notice.kind, crate::state::NoticeKind::Error, "the notice is an error");
    assert!(
        notice.text.contains("could not be saved to the local archive"),
        "the notice is the archive write failure, got: {}",
        notice.text
    );
}

/// Seeds the chat and one archived text message in it, then
/// corrupts that message's stored payload, so every store
/// writer that must decode the payload fails on it.
pub(super) fn seed_chat_with_corrupt_message(
    app: &mut App,
    tx: &std::sync::mpsc::Sender<BackendEvent>,
    ctx: &egui::Context,
) {
    seed_chat(app, tx, ctx);
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "m1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "archived message",
        BASE_TS + 60,
        false,
    )))
    .unwrap();
    drain_all(app, ctx);
    fail_store(
        app,
        "UPDATE messages SET data = 'not-json' WHERE chat_jid = '6281234567890@s.whatsapp.net' AND id = 'm1'",
    );
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    assert!(
        store.set_message_delivery(CHAT_JID, "m1", backend::DeliveryState::Read).is_err(),
        "control: the corrupted payload really makes payload writers fail"
    );
}

/// Queues one flush step's work, points the flush cursor at
/// that step, and runs the flush to completion.
pub(super) fn run_flush_from(app: &mut App, step: FlushStep) {
    app.shell.notice = None;
    app.session.event_batch.flush_step = step;
    app.session.event_batch.flush_pending = true;
    app.finish_event_batch();
}

#[test]
pub(super) fn a_failed_favorite_write_in_the_flush_is_surfaced() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    fail_store(&app, "DROP TABLE chats");
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    assert!(store.set_chat_favorite(CHAT_JID, true).is_err(), "control: the favorite write fails");
    app.session.event_batch.favorite_writes.push((CHAT_JID.to_owned(), true));
    run_flush_from(&mut app, FlushStep::Favorites);
    assert_archive_failure_notice(&app);
}

#[test]
pub(super) fn a_failed_delivery_write_in_the_flush_is_surfaced() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat_with_corrupt_message(&mut app, &tx, &ctx);
    app.session
        .event_batch
        .delivery_writes
        .push((CHAT_JID.to_owned(), "m1".to_owned(), backend::DeliveryState::Read));
    run_flush_from(&mut app, FlushStep::DeliveryWrites);
    assert_archive_failure_notice(&app);
}

#[test]
pub(super) fn a_failed_poll_tally_write_in_the_flush_is_surfaced() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat_with_corrupt_message(&mut app, &tx, &ctx);
    app.session.event_batch.poll_tally_writes.push(PollTallyWrite {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "m1".to_owned(),
        counts: vec![1],
        my_votes: Vec::new(),
        ballots: Vec::new(),
    });
    run_flush_from(&mut app, FlushStep::PollTallies);
    assert_archive_failure_notice(&app);
}

#[test]
pub(super) fn a_failed_event_tally_write_in_the_flush_is_surfaced() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat_with_corrupt_message(&mut app, &tx, &ctx);
    app.session.event_batch.event_tally_writes.push(EventTallyWrite {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "m1".to_owned(),
        going: 1,
        maybe: 0,
        not_going: 0,
        my_rsvp: None,
        ballots: Vec::new(),
    });
    run_flush_from(&mut app, FlushStep::EventTallies);
    assert_archive_failure_notice(&app);
}

#[test]
pub(super) fn failed_deferred_body_and_reaction_writes_in_the_flush_are_surfaced() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat_with_corrupt_message(&mut app, &tx, &ctx);
    app.session.event_batch.deferred_writes.push(DeferredStoreWrite::SetMessageBody {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "m1".to_owned(),
        body: "edited body".to_owned(),
    });
    app.session.event_batch.deferred_writes.push(DeferredStoreWrite::SetMessageReactions {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "m1".to_owned(),
        reactions: vec![("👍".to_owned(), 1)],
        my_reaction: None,
    });
    run_flush_from(&mut app, FlushStep::DeferredWrites);
    assert_archive_failure_notice(&app);
}

#[test]
pub(super) fn failed_deferred_event_and_media_writes_in_the_flush_are_surfaced() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat_with_corrupt_message(&mut app, &tx, &ctx);
    app.session.event_batch.deferred_writes.push(DeferredStoreWrite::SetEventFields {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "m1".to_owned(),
        name: "Event".to_owned(),
        description: String::new(),
        start_time: BASE_TS,
        end_time: BASE_TS + 3600,
        location: String::new(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: false,
        canceled: false,
        body: "Event".to_owned(),
    });
    app.session.event_batch.deferred_writes.push(DeferredStoreWrite::MediaDirectPath {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "m1".to_owned(),
        direct_path: "/direct/path".to_owned(),
    });
    app.session.event_batch.deferred_writes.push(DeferredStoreWrite::VideoThumbnail {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "m1".to_owned(),
        bytes: vec![1, 2, 3],
    });
    run_flush_from(&mut app, FlushStep::DeferredWrites);
    assert_archive_failure_notice(&app);
}

#[test]
pub(super) fn a_failed_deferred_rename_write_in_the_flush_is_surfaced() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    fail_store(&app, "DROP TABLE chats");
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    assert!(
        store.rename_senders(&[("6281234567890@s.whatsapp.net".to_owned(), "Sender".to_owned())]).is_err(),
        "control: the rename write fails"
    );
    app.session.event_batch.deferred_writes.push(DeferredStoreWrite::RenameSender {
        sender_jid: CHAT_JID.to_owned(),
        name: "Sender".to_owned(),
    });
    run_flush_from(&mut app, FlushStep::DeferredWrites);
    assert_archive_failure_notice(&app);
}

// Chat-state routing tests: call controls.

/// Call Accept and Decline whose dispatches
/// fail arm no pending latch and mark nothing declined.
#[test]
pub(super) fn call_actions_release_when_the_dispatch_fails() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.on_incoming_call("call-1", chat_id, false, false);
    drop(cmd_rx);
    app.accept_active_call();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.action_pending, "a failed Accept dispatch arms no pending latch");
    app.on_incoming_call("call-2", chat_id, false, false);
    app.reject_active_call();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.action_pending, "a failed Decline dispatch arms no pending latch");
    assert!(!call.declined, "a failed Decline dispatch marks nothing declined");
}

/// A phase report for a different call must not release
/// this call's action latch: the latch means "my action
/// on THIS call is unconfirmed", and a foreign call's
/// events confirm nothing about it. A second call ringing
/// behind this one is exactly the foreign event that
/// occurs in practice.
#[test]
pub(super) fn a_foreign_call_changed_keeps_the_action_latch() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.on_incoming_call("call-1", chat_id, false, false);
    app.accept_active_call();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.action_pending, "control: the accept arms the latch");
    tx.send(call_changed("call-2", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(call.call_id, "call-1", "the foreign event does not touch the call");
    assert!(call.action_pending, "a foreign call's phase report releases nothing");
    // Control: this call's own phase report releases it.
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.action_pending, "the call's own phase report releases the latch");
}

/// A second call ringing while a call is active is
/// presented when the active call's stage clears: the
/// backend held its offer, so the ring the user never saw
/// still gets its chance instead of vanishing with the
/// first call's stage.
#[test]
pub(super) fn a_second_call_is_presented_when_the_active_stage_clears() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.on_incoming_call("call-1", chat_id, false, false);
    app.accept_active_call();
    tx.send(call_changed("call-1", backend::CallPhase::Active, 12, None)).unwrap();
    drain_all(&mut app, &ctx);
    // The second call rings behind the active one.
    app.on_incoming_call("call-2", chat_id, true, false);
    let call = app.calls.active.as_ref().expect("the first call stands");
    assert_eq!(call.call_id, "call-1", "the active call is not displaced");
    // The first call ends; the ended stage dismisses at
    // once, and the waiting call's ring takes the cleared
    // stage's place.
    tx.send(call_changed("call-1", backend::CallPhase::Ended, 12, Some("Call ended"))).unwrap();
    drain_all(&mut app, &ctx);
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::Vec2::new(1200.0, 800.0),
        )),
        ..Default::default()
    };
    let mut out = ctx.run_pass(input, |ctx| app.draw_call_overlay(ctx));
    out.textures_delta.clear();
    let call = app.calls.active.as_ref().expect("the waiting call is presented");
    assert_eq!(call.call_id, "call-2");
    assert_eq!(call.phase, crate::call_ui::CallUiPhase::Incoming);
    assert!(call.video, "the waiting call keeps its kind");
}

/// A call that is live when the backend crashes leaves
/// its history entry: the crash is the only end this call
/// gets, so the boundary writes the record from the
/// call's tracked state at its last reported duration.
/// The harness archive starts seeded with other calls'
/// records (one of them also named call-1), so the live
/// call gets an id of its own and the assertions filter
/// to it.
#[test]
pub(super) fn a_call_live_at_a_crash_is_recorded() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.on_incoming_call("call-crash-1", chat_id, false, false);
    app.accept_active_call();
    tx.send(call_changed("call-crash-1", backend::CallPhase::Active, 65, None)).unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        super::burst_drain_tests::archived_calls(&app).iter().all(|r| r.call_id != "call-crash-1"),
        "control: the live call is not recorded mid-call"
    );
    tx.send(BackendEvent::Crashed { summary: "worker died".to_owned(), restarted: false }).unwrap();
    drain_all(&mut app, &ctx);
    let records: Vec<_> = super::burst_drain_tests::archived_calls(&app)
        .into_iter()
        .filter(|r| r.call_id == "call-crash-1")
        .collect();
    assert_eq!(records.len(), 1, "the crashed call leaves exactly one record: {records:?}");
    assert_eq!(records[0].duration_secs, 65, "at its last reported duration");
    assert!(!records[0].missed, "a connected call is not a missed one");
    assert!(app.calls.active.is_none(), "the dead call's stage still clears");
}

/// Logging out mid-call records the call in the archive
/// before the session goes: the archive on disk is what
/// survives a logout, and no end event can arrive after
/// teardown.
#[test]
pub(super) fn a_call_live_at_logout_is_recorded_in_the_archive() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let dir =
        std::env::temp_dir().join(format!("whatNext-call-logout-record-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("archive.db");
    let _ = std::fs::remove_file(&path);
    let key = [7u8; 32];
    app.session.live.as_mut().unwrap().store = Some(store::Store::open(&path, &key).unwrap());
    // An id of its own: the harness seed already recorded
    // a call-1, and the dedup set would (rightly) refuse a
    // second record under the same id.
    app.on_incoming_call("call-logout-1", chat_id, false, false);
    app.accept_active_call();
    tx.send(call_changed("call-logout-1", backend::CallPhase::Active, 30, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.end_live_session();
    let reopened = store::Store::open(&path, &key).unwrap();
    let records = reopened.call_history().unwrap();
    assert_eq!(records.len(), 1, "the archive holds the call after logout: {records:?}");
    assert_eq!(records[0].call_id, "call-logout-1");
    assert_eq!(records[0].duration_secs, 30);
    assert!(!records[0].missed, "a connected call is not a missed one");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Stages a group call whose waiting room holds one
/// guest, for the cycle-18 waiting-room legs: the chat
/// is seeded, the call stands on it, and the backend's
/// waiting-room snapshot has landed.
pub(super) fn seed_waiting_call(
    app: &mut App,
    tx: &std::sync::mpsc::Sender<BackendEvent>,
    ctx: &egui::Context,
) {
    seed_chat(app, tx, ctx);
    let chat_id = jid_id(CHAT_JID);
    app.on_incoming_call("call-1", chat_id, false, true);
    app.on_call_waiting_room(crate::call_ui::WaitingRoomUi {
        is_admin: true,
        approval_required: true,
        users: vec![backend::CallWaitingUser {
            jid: "guest@s.whatsapp.net".to_owned(),
            phone: None,
        }],
    });
}

/// A waiting-room admit or deny
/// releases the waiting latch on failure. The latch clears
/// only on a fresh waiting-room snapshot, and neither
/// failure leg produces one: a dispatch that never left
/// produces no events at all, and the backend's
/// CallControlFailed answer restores only the video and
/// hand backup. While the latch stands, the draw paints
/// no Admit or Deny button for that user.
#[test]
pub(super) fn call_waiting_pending_releases_on_failure() {
    // Leg A: the Admit dispatch never leaves.
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_waiting_call(&mut app, &tx, &ctx);
    drop(cmd_rx);
    app.admit_waiting_user("guest@s.whatsapp.net");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.waiting_queue.is_empty(), "a failed Admit dispatch releases the latch");
    // Leg A, the Deny twin: the dispatch never leaves.
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_waiting_call(&mut app, &tx, &ctx);
    drop(cmd_rx);
    app.deny_waiting_user("guest@s.whatsapp.net");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.waiting_queue.is_empty(), "a failed Deny dispatch releases the latch");
    // Leg B: the backend answers the Admit with
    // CallControlFailed.
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_waiting_call(&mut app, &tx, &ctx);
    app.admit_waiting_user("guest@s.whatsapp.net");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(
        call.waiting_queue.last().map(String::as_str),
        Some("guest@s.whatsapp.net"),
        "control: the admit arms the latch"
    );
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::WaitingAdmit,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.waiting_queue.is_empty(), "a backend-rejected Admit releases the latch");
    // Leg B, the Deny twin.
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_waiting_call(&mut app, &tx, &ctx);
    app.deny_waiting_user("guest@s.whatsapp.net");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(
        call.waiting_queue.last().map(String::as_str),
        Some("guest@s.whatsapp.net"),
        "control: the deny arms the latch"
    );
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::WaitingAdmit,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.waiting_queue.is_empty(), "a backend-rejected Deny releases the latch");
}

/// An in-call reaction the
/// backend never saw does not stick. my_reaction is set
/// optimistically around a discarded dispatch and no
/// event arm settles it: a dispatch failure produces no
/// event, and CallControlFailed restores only the video
/// and hand backup, so the reaction row would paint the
/// emoji as chosen for the rest of the call.
#[test]
pub(super) fn a_call_reaction_the_backend_rejects_does_not_stick() {
    // Leg A: the dispatch never leaves.
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    drop(cmd_rx);
    app.send_call_reaction("👍");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.my_reaction.is_none(), "a reaction that never left does not read as chosen");
    // Leg B: the backend answers CallControlFailed.
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.send_call_reaction("👍");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(call.my_reaction.as_deref(), Some("👍"), "control: the reaction stands");
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Reaction,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.my_reaction.is_none(), "a backend-rejected reaction does not stick");
}

/// The backend answers reaction sends in send order,
/// so with two sends unsettled the first failure is
/// the first send's. It restores nothing while the
/// second send is still unanswered (its backup
/// splices forward), and the second send's own
/// failure then restores the original reaction, not
/// the rejected first one. The cycle-19 reading (the
/// single failure belongs to the second send) cannot
/// hold under in-order answers.
#[test]
pub(super) fn two_call_reaction_failures_restore_the_original_reaction() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.send_call_reaction("👍");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(call.my_reaction.as_deref(), Some("👍"), "control: the first reaction stands");
    app.send_call_reaction("❤️");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(call.my_reaction.as_deref(), Some("❤️"), "control: the second reaction stands");
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Reaction,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(
        call.my_reaction.as_deref(),
        Some("❤️"),
        "the first send's failure restores nothing while the second is unanswered"
    );
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Reaction,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(
        call.my_reaction.is_none(),
        "both reaction sends were rejected, so the original empty reaction restores"
    );
}
/// One control's failure
/// does not release a waiting latch that is still in
/// flight. The failure event is tagged with the control
/// that failed, and the handler spends it on
/// that kind only, so a rejected reaction leaves the
/// unanswered admit's latch standing instead of
/// repainting its Admit and Deny buttons.
#[test]
pub(super) fn an_unrelated_call_control_failure_keeps_an_accepted_reaction_and_the_waiting_latch() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_waiting_call(&mut app, &tx, &ctx);
    app.admit_waiting_user("guest@s.whatsapp.net");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(
        call.waiting_queue.last().map(String::as_str),
        Some("guest@s.whatsapp.net"),
        "control: the admit arms the latch"
    );
    app.send_call_reaction("👍");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(call.my_reaction.as_deref(), Some("👍"), "control: the reaction stands");
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Reaction,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(
        call.waiting_queue.last().map(String::as_str),
        Some("guest@s.whatsapp.net"),
        "the reaction failure leaves the unanswered admit latched"
    );
}
/// An unrelated control's
/// failure does not roll back a reaction the backend
/// already accepted. The approval toggle's rejection
/// reaches the same handler, which takes the reaction backup
/// and restores the pre-reaction value even though the
/// reaction itself never failed.
#[test]
pub(super) fn an_unrelated_call_control_failure_keeps_an_accepted_reaction() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.send_call_reaction("👍");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(call.my_reaction.as_deref(), Some("👍"), "control: the reaction stands");
    app.set_call_approval_enabled(true);
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Approval,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(
        call.my_reaction.as_deref(),
        Some("👍"),
        "an unrelated control failure keeps the accepted reaction"
    );
}
/// A roster snapshot does not
/// settle an unconfirmed hand flip. on_call_participants
/// rewrites the backup's hand half from the current
/// optimistic value on every snapshot, so after any
/// snapshot the failure restore puts back the very value
/// the backend rejected.
#[test]
pub(super) fn a_roster_snapshot_does_not_settle_an_unconfirmed_hand_flip() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.toggle_call_hand();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.hand_raised, "control: the hand flip stands");
    assert_eq!(
        call.hand_queue.last().copied(),
        Some(false),
        "control: the backup holds the pre-flip value"
    );
    app.on_call_participants(Vec::new());
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Hand,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.hand_raised, "the rejected hand flip reverts");
}
/// Primary action discs the 1:1 row paints: mute,
/// speaker, and end everywhere, plus the video toggle
/// off Windows, where there is no camera capture to
/// offer (see draw_call_active_discs).
pub(super) const PRIMARY_DISCS: usize = if cfg!(target_os = "windows") { 3 } else { 4 };

/// Paints one frame of the call overlay at the minimum
/// window size and returns the action discs' centers
/// (radius 28, sorted top to bottom then left to right),
/// the call_ui paint harness's disc measure.
pub(super) fn paint_call_discs(
    app: &mut App,
    ctx: &egui::Context,
    time: &mut f64,
) -> Vec<(f32, f32)> {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 480.0));
    // Three frames, like the call_ui paint harness: the
    // last frame's shapes are the settled stage.
    let mut out = None;
    for _ in 0..3 {
        *time += 0.05;
        let input =
            egui::RawInput { screen_rect: Some(screen), time: Some(*time), ..Default::default() };
        let mut frame_out = ctx.run_pass(input, |ctx| app.draw_call_overlay(ctx));
        frame_out.textures_delta.clear();
        out = Some(frame_out);
    }
    let out = out.unwrap();
    let mut discs = Vec::new();
    for clipped in &out.shapes {
        if let egui::Shape::Circle(circle) = &clipped.shape {
            if (circle.radius - 28.0).abs() < 0.5 {
                discs.push((circle.center.x, circle.center.y));
            }
        }
    }
    discs.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)));
    discs
}

/// A full click on a call disc (press in one frame,
/// release in the next): egui reports `clicked()` on
/// the release frame, the split the shell tests use.
pub(super) fn click_call_disc(app: &mut App, ctx: &egui::Context, at: egui::Pos2, time: &mut f64) {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 480.0));
    *time += 0.05;
    let press = egui::RawInput {
        screen_rect: Some(screen),
        time: Some(*time),
        events: vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        ..Default::default()
    };
    let mut out = ctx.run_pass(press, |ctx| app.draw_call_overlay(ctx));
    out.textures_delta.clear();
    *time += 0.05;
    let release = egui::RawInput {
        screen_rect: Some(screen),
        time: Some(*time),
        events: vec![egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    let mut out = ctx.run_pass(release, |ctx| app.draw_call_overlay(ctx));
    out.textures_delta.clear();
}

/// A mute failure after a
/// speaker toggle restores mute off. Each audio toggle
/// overwrites the pair backup with the current pair, so the
/// speaker click replaces the mute backup with one
/// holding the optimistic muted value; the mute
/// rejection then restores muted on, and the speaker
/// confirmation that follows carries muted: None and
/// cannot correct it.
#[test]
pub(super) fn a_mute_failure_after_a_speaker_toggle_restores_mute_off() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    let mut time = 0.0;
    let discs = paint_call_discs(&mut app, &ctx, &mut time);
    assert_eq!(discs.len(), PRIMARY_DISCS, "control: the 1:1 action row paints its discs");
    click_call_disc(&mut app, &ctx, egui::Pos2::new(discs[0].0, discs[0].1), &mut time);
    let discs = paint_call_discs(&mut app, &ctx, &mut time);
    assert_eq!(discs.len(), PRIMARY_DISCS, "control: the action row still paints its discs");
    click_call_disc(&mut app, &ctx, egui::Pos2::new(discs[1].0, discs[1].1), &mut time);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.muted, "control: the mute flip stands");
    assert!(call.speaker, "control: the speaker flip stands");
    assert_eq!(
        call.mute_queue.last().copied(),
        Some(false),
        "control: the mute backup holds the pre-mute value"
    );
    assert_eq!(
        call.speaker_queue.last().copied(),
        Some(false),
        "control: the speaker backup holds the pre-speaker value"
    );
    tx.send(BackendEvent::CallAudioFailed {
        control: backend::CallAudioControl::Mute,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::CallAudioState { muted: None, speaker: Some(true) }).unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.muted, "the rejected mute is off");
    assert!(call.speaker, "the confirmed speaker stays on");
}

/// Failure attribution pops the
/// newest pending kind, but the backend answers
/// failures in send order. The hand toggle sent first
/// and the reaction second; the one failure event is
/// the hand's, so the hand reverts and the still
/// unanswered reaction stands.
#[test]
pub(super) fn a_first_failed_call_control_reverts_itself_not_the_newest_send() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-216", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-216", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.toggle_call_hand();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.hand_raised, "control: the hand flip stands");
    assert_eq!(
        call.hand_queue.last().copied(),
        Some(false),
        "control: the backup holds the pre-flip value"
    );
    app.send_call_reaction("👍");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(call.my_reaction.as_deref(), Some("👍"), "control: the reaction stands");
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Hand,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.hand_raised, "the first-sent, first-failed control reverts");
    assert_eq!(
        call.my_reaction.as_deref(),
        Some("👍"),
        "the still-unanswered newest send is not rolled back"
    );
}

/// Snapshot leg: video and
/// hand share the VideoHand pending entry, and a roster
/// snapshot settles it from the hand half alone. With
/// only a video toggle in flight the hand never moved,
/// so any snapshot carrying the self participant
/// settles the entry and drops the backup; the video
/// send's later rejection then restores nothing.
#[test]
pub(super) fn a_roster_snapshot_does_not_settle_a_pending_video_toggle() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-217a", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-217a", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.toggle_call_video();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.video_local, "control: the video flip stands");
    assert_eq!(
        call.video_queue.last().copied(),
        Some(false),
        "control: the backup holds the pre-flip value"
    );
    assert_eq!(
        call.control_pending,
        vec![crate::call_ui::CallControlKind::VideoHand],
        "control: the video flip registers the shared pending entry"
    );
    app.on_call_participants(vec![backend::CallParticipant {
        jid: backend::fake::FAKE_OWN_JID.to_owned(),
        state: "connected".to_owned(),
        hand_raised: false,
        sharing: false,
    }]);
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Video,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.video_local, "the rejected camera flip reverts");
}

/// Video-state leg: a CallVideoState settles the shared VideoHand entry
/// from the video half alone. With only a hand toggle
/// in flight the local video value never moved, so any
/// video-state event matches it and drops the backup;
/// the hand send's later rejection then restores
/// nothing.
#[test]
pub(super) fn a_video_state_event_does_not_settle_a_pending_hand_flip() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-217b", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-217b", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.toggle_call_hand();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.hand_raised, "control: the hand flip stands");
    assert_eq!(
        call.hand_queue.last().copied(),
        Some(false),
        "control: the backup holds the pre-flip value"
    );
    tx.send(BackendEvent::CallVideoState { local_on: false, remote_on: true, local_note: None })
        .unwrap();
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Hand,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.hand_raised, "the rejected hand flip reverts");
}

/// Failure leg: one CallControlFailed for the shared
/// VideoHand entry restores both halves from the pair
/// backup, rolling back a hand raise whose send
/// succeeded. No later event re-assigns hand_raised
/// from authoritative data, so the rollback strands.
#[test]
pub(super) fn a_video_failure_with_a_hand_raise_in_flight_keeps_the_hand_raised() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-217c", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-217c", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.toggle_call_hand();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.hand_raised, "control: the hand flip stands");
    assert_eq!(
        call.hand_queue.last().copied(),
        Some(false),
        "control: the backup holds the pre-flip value"
    );
    app.toggle_call_video();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.video_local, "control: the video flip stands");
    assert_eq!(
        call.control_pending,
        vec![crate::call_ui::CallControlKind::VideoHand],
        "control: both flips share the single pending entry"
    );
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Video,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.video_local, "control: the failed video flip reverts");
    assert!(call.hand_raised, "the successful hand raise stands");
    app.on_call_participants(vec![backend::CallParticipant {
        jid: backend::fake::FAKE_OWN_JID.to_owned(),
        state: "connected".to_owned(),
        hand_raised: true,
        sharing: false,
    }]);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.hand_raised, "a roster snapshot does not restore a rolled-back hand either");
}

/// Any waiting-room snapshot
/// settles WaitingAdmit regardless of its content. A
/// snapshot still listing the guest as waiting answers
/// nothing, yet it spends the admit's settlement, so
/// the admit's later rejection is attributed to the
/// reaction sent after it.
#[test]
pub(super) fn a_stale_waiting_snapshot_does_not_spend_the_admits_failure() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_waiting_call(&mut app, &tx, &ctx);
    app.admit_waiting_user("guest@s.whatsapp.net");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(
        call.waiting_queue.last().map(String::as_str),
        Some("guest@s.whatsapp.net"),
        "control: the admit arms the latch"
    );
    app.send_call_reaction("👍");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(call.my_reaction.as_deref(), Some("👍"), "control: the reaction stands");
    app.on_call_waiting_room(crate::call_ui::WaitingRoomUi {
        is_admin: true,
        approval_required: true,
        users: vec![backend::CallWaitingUser {
            jid: "guest@s.whatsapp.net".to_owned(),
            phone: None,
        }],
    });
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::WaitingAdmit,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(
        call.my_reaction.as_deref(),
        Some("👍"),
        "the admit's failure is not attributed to the reaction"
    );
}

/// Speaker-rejected ordering: an audio failure restores the
/// whole (muted, speaker) pair from a backup that
/// still covers the mute half after a CallAudioState
/// already confirmed it, so the speaker's rejection
/// rolls back a mute the backend holds.
#[test]
pub(super) fn an_audio_failure_does_not_roll_back_a_confirmed_mute() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-219a", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-219a", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    let mut time = 0.0;
    let discs = paint_call_discs(&mut app, &ctx, &mut time);
    assert_eq!(discs.len(), PRIMARY_DISCS, "control: the 1:1 action row paints its discs");
    click_call_disc(&mut app, &ctx, egui::Pos2::new(discs[0].0, discs[0].1), &mut time);
    let discs = paint_call_discs(&mut app, &ctx, &mut time);
    assert_eq!(discs.len(), PRIMARY_DISCS, "control: the action row still paints its discs");
    click_call_disc(&mut app, &ctx, egui::Pos2::new(discs[1].0, discs[1].1), &mut time);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.muted, "control: the mute flip stands");
    assert!(call.speaker, "control: the speaker flip stands");
    assert_eq!(
        call.mute_queue.last().copied(),
        Some(false),
        "control: the mute backup holds the pre-mute value"
    );
    assert_eq!(
        call.speaker_queue.last().copied(),
        Some(false),
        "control: the speaker backup holds the pre-mute speaker value"
    );
    tx.send(BackendEvent::CallAudioState { muted: Some(true), speaker: None }).unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.muted, "control: the mute confirmation applies");
    tx.send(BackendEvent::CallAudioFailed {
        control: backend::CallAudioControl::Speaker,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.muted, "the confirmed mute stands");
    assert!(!call.speaker, "the rejected speaker reverts");
}

/// Mute-rejected ordering: the same pair restore, one
/// ordering over. A CallAudioState confirms the
/// speaker half first; the mute's later failure then
/// restores the stale speaker value from the pair
/// backup, and no later event corrects it.
#[test]
pub(super) fn a_mute_failure_after_a_speaker_confirmation_keeps_the_confirmed_speaker() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-219b", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-219b", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    let mut time = 0.0;
    let discs = paint_call_discs(&mut app, &ctx, &mut time);
    assert_eq!(discs.len(), PRIMARY_DISCS, "control: the 1:1 action row paints its discs");
    click_call_disc(&mut app, &ctx, egui::Pos2::new(discs[0].0, discs[0].1), &mut time);
    let discs = paint_call_discs(&mut app, &ctx, &mut time);
    assert_eq!(discs.len(), PRIMARY_DISCS, "control: the action row still paints its discs");
    click_call_disc(&mut app, &ctx, egui::Pos2::new(discs[1].0, discs[1].1), &mut time);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.muted, "control: the mute flip stands");
    assert!(call.speaker, "control: the speaker flip stands");
    assert_eq!(
        call.mute_queue.last().copied(),
        Some(false),
        "control: the mute backup holds the pre-mute value"
    );
    assert_eq!(
        call.speaker_queue.last().copied(),
        Some(false),
        "control: the speaker backup holds the pre-mute speaker value"
    );
    tx.send(BackendEvent::CallAudioState { muted: None, speaker: Some(true) }).unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.speaker, "control: the speaker confirmation applies");
    tx.send(BackendEvent::CallAudioFailed {
        control: backend::CallAudioControl::Mute,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.speaker, "the confirmed speaker stays on");
    assert!(!call.muted, "the rejected mute reverts");
}

/// InviteCallParticipant registers
/// no pending kind, yet its backend rejection emits
/// the shared CallControlFailed, which the handler
/// attributes to the newest unrelated pending kind:
/// an accepted in-flight reaction is rolled back by an
/// invite it had nothing to do with.
#[test]
pub(super) fn a_rejected_call_invite_does_not_roll_back_an_accepted_reaction() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-220", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-220", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.send_call_reaction("👍");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(call.my_reaction.as_deref(), Some("👍"), "control: the reaction stands");
    assert_eq!(
        call.control_pending,
        vec![crate::call_ui::CallControlKind::Reaction],
        "control: the reaction is the only pending kind"
    );
    app.invite_call_participant("guest@s.whatsapp.net");
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Invite,
        message: "Inviting them failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(
        call.my_reaction.as_deref(),
        Some("👍"),
        "the invite's failure is not attributed to the reaction"
    );
}

/// The invite leaves the picker open either way: the
/// invited row reads Ringing until the roster settles it,
/// so on a dead channel the picker stays open on a command
/// that never left.
#[test]
pub(super) fn a_call_invite_that_never_left_keeps_the_picker_open() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-220b", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-220b", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.calls.invite_open = true;
    drop(cmd_rx);
    app.invite_call_participant("guest@s.whatsapp.net");
    assert!(app.calls.invite_open, "the picker stays open when the invite never left");
}

/// A mute or speaker toggle
/// clicked on a dead channel does not flip. The overlay's
/// action match flips muted / speaker and arms a
/// backup before a discarded dispatch; only
/// CallAudioState or CallAudioFailed settles the flip,
/// and a dispatch failure produces neither, so the stage
/// would claim the mic is muted (or the speaker on) for
/// the rest of the call.
#[test]
pub(super) fn a_mute_toggle_on_a_dead_channel_does_not_flip() {
    // The Mute disc: the action row's first disc.
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    drop(cmd_rx);
    let mut time = 0.0;
    let discs = paint_call_discs(&mut app, &ctx, &mut time);
    assert_eq!(discs.len(), PRIMARY_DISCS, "control: the 1:1 action row paints its discs");
    click_call_disc(&mut app, &ctx, egui::Pos2::new(discs[0].0, discs[0].1), &mut time);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.muted, "the mute flip waits for the dispatch");
    assert!(call.mute_queue.is_empty(), "no mute backup arms when nothing left");
    // The Speaker disc: the action row's second disc, on
    // a fresh app.
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    drop(cmd_rx);
    let mut time = 0.0;
    let discs = paint_call_discs(&mut app, &ctx, &mut time);
    assert_eq!(discs.len(), PRIMARY_DISCS, "control: the 1:1 action row paints its discs");
    click_call_disc(&mut app, &ctx, egui::Pos2::new(discs[1].0, discs[1].1), &mut time);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.speaker, "the speaker flip waits for the dispatch");
    assert!(call.speaker_queue.is_empty(), "no speaker backup arms when nothing left");
}

/// The camera and hand-raise
/// toggles wait for the dispatch. toggle_call_video and
/// toggle_call_hand take a backup and flip before
/// a discarded dispatch; the flips settle only on
/// backend events (CallVideoState, the roster snapshot,
/// CallControlFailed), which a dispatch failure cannot
/// produce.
#[test]
pub(super) fn call_video_and_hand_toggles_wait_for_the_dispatch() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    drop(cmd_rx);
    app.toggle_call_video();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.video_local, "the camera flip waits for the dispatch");
    assert!(call.video_queue.is_empty(), "no video backup arms when nothing left");
    app.toggle_call_hand();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.hand_raised, "the hand flip waits for the dispatch");
    assert!(call.hand_queue.is_empty(), "no hand backup arms when nothing left");
}

/// A member fetch for the call
/// invite picker whose dispatch fails leaves no
/// fetch-once mark behind. ensure_call_members inserts
/// the chat into members_requested before a discarded
/// dispatch, and the mark is removed only by the
/// GroupMembers event a command that never left cannot
/// produce, so every later ensure call (the picker
/// re-runs it each time it opens) would be refused and
/// the picker would stay empty for the session.
#[test]
pub(super) fn a_failed_member_fetch_for_a_call_can_be_retried() {
    const GROUP_JID: &str = "120363412811529147@g.us";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: GROUP_JID.to_owned(),
        title: "Group".to_owned(),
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
    }))
    .unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(GROUP_JID);
    app.session.live.as_mut().unwrap().jids.insert(chat_id, GROUP_JID.to_owned());
    app.on_incoming_call("call-1", chat_id, false, true);
    drop(cmd_rx);
    app.ensure_call_members();
    assert!(
        !app.panels.groups.members_requested.contains(&chat_id),
        "the fetch-once mark releases when the dispatch fails"
    );
    app.ensure_call_members();
    assert!(
        !app.panels.groups.members_requested.contains(&chat_id),
        "a retry is not refused by a stranded mark"
    );
}

/// A mute
/// double toggle whose two sends both fail ends
/// unmuted. note_control_send keeps one AudioMute entry
/// for both sends and the second click overwrites
/// the mute backup with the intermediate optimistic value,
/// so the first CallAudioFailed restores muted on and
/// the second finds nothing to pop or restore.
#[test]
pub(super) fn double_mute_toggle_rejected_twice_keeps_the_call_unmuted() {
    // Control: one toggle, one failure, the flip reverts.
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    let mut time = 0.0;
    let discs = paint_call_discs(&mut app, &ctx, &mut time);
    assert_eq!(discs.len(), PRIMARY_DISCS, "control: the 1:1 action row paints its discs");
    click_call_disc(&mut app, &ctx, egui::Pos2::new(discs[0].0, discs[0].1), &mut time);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.muted, "control: the mute flip stands");
    assert_eq!(
        call.mute_queue.last().copied(),
        Some(false),
        "control: the backup holds the pre-flip value"
    );
    tx.send(BackendEvent::CallAudioFailed {
        control: backend::CallAudioControl::Mute,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.muted, "control: the single rejected mute reverts");
    assert!(call.mute_queue.is_empty(), "control: the single failure spends the backup");
    // The double toggle: two sends, no answer in between.
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    let mut time = 0.0;
    let discs = paint_call_discs(&mut app, &ctx, &mut time);
    assert_eq!(discs.len(), PRIMARY_DISCS, "control: the 1:1 action row paints its discs");
    click_call_disc(&mut app, &ctx, egui::Pos2::new(discs[0].0, discs[0].1), &mut time);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.muted, "control: the first mute flip stands");
    assert_eq!(
        call.mute_queue.last().copied(),
        Some(false),
        "control: the first backup holds the pre-first-toggle value"
    );
    let discs = paint_call_discs(&mut app, &ctx, &mut time);
    assert_eq!(discs.len(), PRIMARY_DISCS, "control: the action row still paints its discs");
    click_call_disc(&mut app, &ctx, egui::Pos2::new(discs[0].0, discs[0].1), &mut time);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.muted, "control: the second mute flip stands");
    assert_eq!(
        call.mute_queue.last().copied(),
        Some(true),
        "control: the second send overwrote the backup with the intermediate value"
    );
    assert_eq!(
        call.control_pending,
        vec![crate::call_ui::CallControlKind::AudioMute],
        "control: two sends collapse into the single AudioMute entry"
    );
    tx.send(BackendEvent::CallAudioFailed {
        control: backend::CallAudioControl::Mute,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::CallAudioFailed {
        control: backend::CallAudioControl::Mute,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.muted, "both mute sends were rejected, so the call stays unmuted");
}

/// A video double toggle whose two
/// sends both fail ends with the camera off. The second
/// toggle overwrites the video backup with the intermediate
/// optimistic value over the shared VideoHand entry, so
/// the first CallControlFailed restores video on and the
/// second restores nothing.
#[test]
pub(super) fn double_video_toggle_rejected_twice_keeps_video_off() {
    // Control: one toggle, one failure, the flip reverts.
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), true, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.toggle_call_video();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.video_local, "control: the video flip stands");
    assert_eq!(
        call.video_queue.last().copied(),
        Some(false),
        "control: the backup holds the pre-flip value"
    );
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Video,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.video_local, "control: the single rejected video flip reverts");
    // The double toggle: two sends, no answer in between.
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), true, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.toggle_call_video();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.video_local, "control: the first video flip stands");
    assert_eq!(
        call.video_queue.last().copied(),
        Some(false),
        "control: the first backup holds the pre-first-toggle value"
    );
    app.toggle_call_video();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.video_local, "control: the second video flip stands");
    assert_eq!(
        call.video_queue.last().copied(),
        Some(true),
        "control: the second send overwrote the backup with the intermediate value"
    );
    assert_eq!(
        call.control_pending,
        vec![crate::call_ui::CallControlKind::VideoHand],
        "control: two sends collapse into the single VideoHand entry"
    );
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Video,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Video,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.video_local, "both video sends were rejected, so the camera stays off");
}

/// A hand double toggle whose two
/// sends both fail ends with the hand down. The second
/// toggle overwrites the hand backup with the intermediate
/// optimistic value over the shared VideoHand entry, so
/// the first CallControlFailed restores the hand up and
/// the second restores nothing, and no roster event ever
/// re-assigns the local hand field.
#[test]
pub(super) fn double_hand_toggle_rejected_twice_keeps_the_hand_down() {
    // Control: one toggle, one failure, the flip reverts.
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, true);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.toggle_call_hand();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.hand_raised, "control: the hand flip stands");
    assert_eq!(
        call.hand_queue.last().copied(),
        Some(false),
        "control: the backup holds the pre-flip value"
    );
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Hand,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.hand_raised, "control: the single rejected hand flip reverts");
    // The double toggle: two sends, no answer in between.
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, true);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.toggle_call_hand();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.hand_raised, "control: the first hand flip stands");
    assert_eq!(
        call.hand_queue.last().copied(),
        Some(false),
        "control: the first backup holds the pre-first-toggle value"
    );
    app.toggle_call_hand();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.hand_raised, "control: the second hand flip stands");
    assert_eq!(
        call.hand_queue.last().copied(),
        Some(true),
        "control: the second send overwrote the backup with the intermediate value"
    );
    assert_eq!(
        call.control_pending,
        vec![crate::call_ui::CallControlKind::VideoHand],
        "control: two sends collapse into the single VideoHand entry"
    );
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Hand,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Hand,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.hand_raised, "both hand sends were rejected, so the hand stays down");
}

/// A failed first reaction send does not roll
/// back the reaction that replaced it. The second send
/// overwrites the reaction backup with the first reaction
/// over the single Reaction entry, so the first send's
/// CallControlFailed restores the rejected first
/// reaction, and no backend event confirms a reaction,
/// so nothing ever re-applies the replacement.
#[test]
pub(super) fn failed_first_reaction_does_not_roll_back_its_replacement() {
    // Control: one send, one failure, the reaction clears.
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.send_call_reaction("👍");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(call.my_reaction.as_deref(), Some("👍"), "control: the reaction stands");
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Reaction,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.my_reaction.is_none(), "control: the single rejected reaction clears");
    // The superseded send: a second reaction lands before
    // the first send's answer.
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.send_call_reaction("👍");
    app.send_call_reaction("❤️");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(call.my_reaction.as_deref(), Some("❤️"), "control: the replacement stands");
    assert_eq!(
        call.reaction_queue.last().cloned(),
        Some(Some("👍".to_owned())),
        "control: the second send overwrote the backup with the first reaction"
    );
    assert_eq!(
        call.control_pending,
        vec![crate::call_ui::CallControlKind::Reaction],
        "control: two sends collapse into the single Reaction entry"
    );
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::Reaction,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(
        call.my_reaction.as_deref(),
        Some("❤️"),
        "the failed first send restores nothing; the still-unanswered replacement stands"
    );
}

/// The backend confirmations
/// for two video toggles settle the video half. Each
/// CallVideoState is equality-gated against the current
/// optimistic value but applied unconditionally, so the
/// first confirmation clobbers video_local back on, the
/// second compares against the clobbered value, and
/// neither settles: the video backup stays armed and the
/// VideoHand entry stays pending although both sends
/// were confirmed.
#[test]
pub(super) fn video_confirmations_for_two_toggles_settle_the_video_half() {
    // Control: one toggle, its matching confirmation
    // settles the video half.
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), true, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.toggle_call_video();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.video_local, "control: the video flip stands");
    tx.send(BackendEvent::CallVideoState { local_on: true, remote_on: false, local_note: None })
        .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.video_local, "control: the confirmed video stays on");
    assert!(call.video_queue.is_empty(), "control: the single confirmation spends the backup");
    assert!(
        !call.control_pending.contains(&crate::call_ui::CallControlKind::VideoHand),
        "control: the single confirmation settles the VideoHand entry"
    );
    // Two toggles in flight, confirmations in send order.
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), true, false);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.toggle_call_video();
    app.toggle_call_video();
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.video_local, "control: the second video flip stands");
    assert_eq!(
        call.video_queue.last().copied(),
        Some(true),
        "control: the second send overwrote the backup with the intermediate value"
    );
    assert_eq!(
        call.control_pending,
        vec![crate::call_ui::CallControlKind::VideoHand],
        "control: the two flips share the single VideoHand entry"
    );
    tx.send(BackendEvent::CallVideoState { local_on: true, remote_on: false, local_note: None })
        .unwrap();
    drain_all(&mut app, &ctx);
    tx.send(BackendEvent::CallVideoState { local_on: false, remote_on: false, local_note: None })
        .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(!call.video_local, "the displayed value ends where the second toggle left it");
    assert!(call.video_queue.is_empty(), "both confirmations landed, so the video backup settles");
    assert!(
        !call.control_pending.contains(&crate::call_ui::CallControlKind::VideoHand),
        "both confirmations landed, so the VideoHand entry settles"
    );
}

/// A failed admit for one user
/// keeps another user's in-flight admit latched. Two
/// admits share the single waiting latch and the
/// single WaitingAdmit entry, so the first user's
/// CallControlFailed pops the entry and clears the
/// second user's latch outright, reopening a
/// duplicate-send window on the second user's row while
/// its send is still unanswered.
#[test]
pub(super) fn failed_admit_for_one_user_keeps_another_users_admit_latched() {
    // Control: one admit, its failure releases its latch.
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_waiting_call(&mut app, &tx, &ctx);
    app.admit_waiting_user("a@s.whatsapp.net");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(
        call.waiting_queue.last().map(String::as_str),
        Some("a@s.whatsapp.net"),
        "control: the admit arms the latch"
    );
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::WaitingAdmit,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert!(call.waiting_queue.is_empty(), "control: the single rejected admit releases");
    assert!(
        !call.control_pending.contains(&crate::call_ui::CallControlKind::WaitingAdmit),
        "control: the single failure spends the WaitingAdmit entry"
    );
    // Two users in flight: the second admit overwrites
    // the latch while the first is unanswered.
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_waiting_call(&mut app, &tx, &ctx);
    app.admit_waiting_user("a@s.whatsapp.net");
    app.admit_waiting_user("b@s.whatsapp.net");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(
        call.waiting_queue.last().map(String::as_str),
        Some("b@s.whatsapp.net"),
        "control: the second admit holds the latch"
    );
    assert_eq!(
        call.control_pending,
        vec![crate::call_ui::CallControlKind::WaitingAdmit],
        "control: two sends collapse into the single WaitingAdmit entry"
    );
    tx.send(BackendEvent::CallControlFailed {
        control: backend::CallControl::WaitingAdmit,
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(
        call.waiting_queue.last().map(String::as_str),
        Some("b@s.whatsapp.net"),
        "the first user's failure leaves the second user's in-flight admit latched"
    );
    assert!(
        call.control_pending.contains(&crate::call_ui::CallControlKind::WaitingAdmit),
        "the first user's failure does not spend the second user's pending entry"
    );
}

/// A live call with unsettled
/// per-send control queues is never torn down when its
/// session ends. end_live_session clears only the call
/// history mirrors, never calls.active, and start_live
/// does not reset it either, so the dead session's call
/// survives into the next session with its waiting queue
/// and pending kind intact, and while it stands every
/// later call is refused: on_incoming_call returns early
/// when calls.active is some, and on_call_changed's
/// live-call branch returns on a call-id mismatch.
#[test]
pub(super) fn a_call_with_unsettled_controls_does_not_survive_session_end() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, true);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.admit_waiting_user("guest@s.whatsapp.net");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(
        call.waiting_queue,
        vec!["guest@s.whatsapp.net".to_owned()],
        "control: the admit queues the waiting user"
    );
    assert!(
        call.control_pending.contains(&crate::call_ui::CallControlKind::WaitingAdmit),
        "control: the admit holds the WaitingAdmit entry"
    );
    app.end_live_session();
    assert!(app.session.live.is_none(), "control: the session is gone");
    assert!(
        app.calls.active.is_none(),
        "the ended session's call is torn down, not left standing with its unsettled controls"
    );
    // The next call is adopted instead of being refused
    // by the dead session's surviving call.
    app.on_incoming_call("call-2", jid_id(CHAT_JID), false, true);
    let call = app.calls.active.as_ref().expect("the next call stands");
    assert_eq!(call.call_id, "call-2", "the next call is adopted as the active call");
    assert_eq!(
        call.phase,
        crate::call_ui::CallUiPhase::Incoming,
        "the next call stands as incoming, not the dead session's call-1"
    );
}

/// A live call with unsettled
/// per-send control queues is never torn down when its
/// backend crashes. The Crashed arm fails the pending
/// echoes but never touches calls.active, so the dead
/// backend's call survives the crash with its waiting
/// queue and pending kind intact and blocks every later
/// call the same way the session-end leg does.
#[test]
pub(super) fn a_call_with_unsettled_controls_does_not_survive_a_backend_crash() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.on_incoming_call("call-1", jid_id(CHAT_JID), false, true);
    tx.send(call_changed("call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    app.admit_waiting_user("guest@s.whatsapp.net");
    let call = app.calls.active.as_ref().expect("the call stands");
    assert_eq!(
        call.waiting_queue,
        vec!["guest@s.whatsapp.net".to_owned()],
        "control: the admit queues the waiting user"
    );
    assert!(
        call.control_pending.contains(&crate::call_ui::CallControlKind::WaitingAdmit),
        "control: the admit holds the WaitingAdmit entry"
    );
    tx.send(BackendEvent::Crashed { summary: "worker died".to_owned(), restarted: false }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.calls.active.is_none(),
        "the crashed backend's call is torn down, not left standing with its unsettled controls"
    );
}

#[test]
pub(super) fn a_call_link_create_in_flight_at_session_end_releases_the_busy_flag() {
    let (mut app, _tx, _ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.start_call_link_create();
    assert!(app.calls.link_busy, "control: the dispatch left");
    app.end_live_session();
    assert!(!app.calls.link_busy);
}

#[test]
pub(super) fn a_call_link_create_in_flight_at_a_crash_releases_the_busy_flag() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    app.start_call_link_create();
    assert!(app.calls.link_busy, "control: the dispatch left");
    let _cmd_rx = &cmd_rx;
    tx.send(BackendEvent::Crashed { summary: "worker died".into(), restarted: true }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(!app.calls.link_busy);
}

/// A join resolution failure for the attempt the field
/// still holds stands inline in the dialog: the error is
/// set, the busy flag clears, and no toast fires.
#[test]
pub(super) fn a_call_link_failure_for_the_current_attempt_paints_inline() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    app.calls.link_join_open = true;
    app.calls.link_input = "https://call.whatsapp.com/video/link-a".to_owned();
    app.start_call_link_preview();
    assert!(app.calls.link_busy, "control: the dispatch left");
    let _ = cmd_rx.try_iter().count();
    tx.send(BackendEvent::CallLinkFailed { message: "bad link".to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(!app.calls.link_busy, "the failure clears the busy flag");
    assert!(app.calls.link_error.is_some(), "the failure stands inline under the field");
    assert!(app.shell.notice.is_none(), "an inline failure does not also fire a toast");
}

/// A slow failure for a link the field no longer holds is
/// stale: it must not paint under the emptied field (the
/// user cleared the link while its resolution was in
/// flight), and nothing is re-dispatched for an empty field.
#[test]
pub(super) fn a_stale_call_link_failure_paints_nothing_under_an_emptied_field() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    app.calls.link_join_open = true;
    app.calls.link_input = "https://call.whatsapp.com/video/link-a".to_owned();
    app.start_call_link_preview();
    assert!(app.calls.link_busy, "control: the dispatch left");
    let _ = cmd_rx.try_iter().count();
    app.calls.link_input.clear();
    tx.send(BackendEvent::CallLinkFailed { message: "bad link".to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(!app.calls.link_busy, "the failure still clears the busy flag");
    assert!(app.calls.link_error.is_none(), "the stale failure paints no inline error");
    assert!(app.shell.notice.is_none(), "the stale failure does not fall back to a toast");
    assert!(
        !cmd_rx.try_iter().any(|cmd| matches!(cmd, BackendCommand::PreviewCallLink { .. })),
        "an emptied field dispatches nothing once busy clears"
    );
}

/// A second link pasted over an in-flight resolution is
/// blocked by the busy guard in the dialog; when the first
/// attempt's failure lands, that failure must not paint
/// under the new link, and the blocked link's resolution
/// must go out on its own now that busy has cleared.
#[test]
pub(super) fn a_blocked_link_attempt_resolves_once_busy_clears() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    app.calls.link_join_open = true;
    app.calls.link_input = "https://call.whatsapp.com/video/link-a".to_owned();
    app.start_call_link_preview();
    assert!(app.calls.link_busy, "control: the first dispatch left");
    let _ = cmd_rx.try_iter().count();
    // The paste of link B lands in the field while A is in
    // flight; the dialog's busy guard blocks its dispatch.
    app.calls.link_input = "https://call.whatsapp.com/video/link-b".to_owned();
    tx.send(BackendEvent::CallLinkFailed { message: "bad link".to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.calls.link_error.is_none(), "link A's failure does not paint under link B's text");
    assert_eq!(
        app.calls.link_attempt, "https://call.whatsapp.com/video/link-b",
        "the blocked attempt becomes the current attempt"
    );
    assert!(app.calls.link_busy, "the re-dispatch arms the busy flag again");
    assert!(
        cmd_rx.try_iter().any(|cmd| matches!(
            cmd,
            BackendCommand::PreviewCallLink { link }
                if link == "https://call.whatsapp.com/video/link-b"
        )),
        "the blocked link's resolution is dispatched once busy clears"
    );
}

/// A link created with approval on applies that choice
/// when this device joins it: the create dialog cannot
/// change server state (the backend exposes approval only
/// through the live call handle), so the choice rides
/// with the link and is sent once the joined call is live.
/// A link created with approval off applies nothing.
#[test]
pub(super) fn a_link_created_with_approval_applies_it_when_this_device_joins() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    app.calls.link_create_approval = true;
    let url = "https://call.whatsapp.com/video/link-approval".to_owned();
    tx.send(BackendEvent::CallLinkCreated { url: url.clone(), video: true }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        matches!(&app.calls.pending_link_approval, Some((pending_url, true)) if pending_url == &url),
        "the created link remembers the approval choice"
    );
    // Joining that link arms the remembered choice; the
    // join itself dispatches first.
    app.join_call_link(&url, true);
    assert_eq!(
        app.calls.join_link_approval,
        Some(true),
        "the join arms the remembered choice"
    );
    let _ = cmd_rx.try_iter().count();
    // The backend adopts the join as a link call on its
    // first Connecting report, and the choice is applied
    // once the call is live.
    tx.send(call_changed("link-call-1", backend::CallPhase::Connecting, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    let call = app.calls.active.as_ref().expect("the joined link call stands");
    assert!(call.link, "the adopted call is a link call");
    tx.send(call_changed("link-call-1", backend::CallPhase::Active, 0, None)).unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        cmd_rx
            .try_iter()
            .any(|cmd| matches!(cmd, BackendCommand::SetCallApproval { enabled: true })),
        "the remembered approval reaches the live call handle"
    );
    assert!(app.calls.join_link_approval.is_none(), "the choice applies once");
}

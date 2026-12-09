// Chat-state routing tests: dead channels and session snapshots.

/// The other half of the merge rule: an upsert that does
/// carry the state (the fake's chat-action and LeaveGroup
/// echoes) still lands, so demo-mode flows that report
/// archive/pin through upserts keep working.
#[test]
pub(super) fn informed_upsert_still_lands() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);

    tx.send(state_upsert(true, true)).unwrap();
    drain_all(&mut app, &ctx);
    assert!(chat_archived(&app), "an informed upsert archives the mirror");
    assert!(chat_pinned(&app), "an informed upsert pins the mirror");
    assert!(archived_archived(&app), "and the archive row follows");
    assert!(archived_pinned(&app));
}

/// A call-link join whose
/// dispatch fails arms no outgoing-link flag, and a later
/// Connecting phase for a real chat is not adopted as a
/// link call.
#[test]
pub(super) fn a_call_link_join_on_a_dead_channel_arms_no_outgoing_link() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    drop(cmd_rx);
    app.join_call_link("https://call.whatsapp.com/dead-channel", false);
    assert!(!app.calls.outgoing_link, "a join that never left arms no outgoing-link flag");
    tx.send(BackendEvent::CallChanged {
        call_id: "call-c18-7".to_owned(),
        chat_jid: CHAT_JID.to_owned(),
        phase: backend::CallPhase::Connecting,
        seconds: 0,
        reason: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.calls.active.is_none(),
        "no link-shaped call is adopted for a real chat: {:?}",
        app.calls.active.as_ref().map(|c| (c.chat_id, c.link))
    );
}
/// A collections fetch whose
/// dispatch fails releases its collections loading flag,
/// and the released flag puts the collections leg back
/// in the reopen fetch plan.
#[test]
pub(super) fn a_collections_dispatch_failure_is_recorded_and_retried_on_reopen() {
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    let visible = backend::LiveProduct {
        id: "p1".to_owned(),
        name: Some("Thing".to_owned()),
        description: None,
        price_amount_1000: None,
        sale_amount_1000: None,
        price_currency: None,
        availability: None,
        hidden: false,
        image_url: None,
    };
    app.apply_catalog_fetched(CHAT_JID.to_owned(), vec![visible], None);
    if let Some(state) = app.panels.business.catalogs.get_mut(CHAT_JID) {
        state.collections_loading = true;
    }
    drop(cmd_rx);
    app.dispatch_dock_commands(vec![BackendCommand::FetchCollections {
        chat_jid: CHAT_JID.to_owned(),
    }]);
    let state = app.panels.business.catalogs.get(CHAT_JID).expect("the catalog state exists");
    assert!(
        !state.collections_loading,
        "the dispatch failure releases the collections loading flag"
    );
    assert!(state.collections.is_none(), "the dispatch failure landed no collections answer");
    assert!(state.fetch_plan().1, "the released flag puts collections back in the reopen plan");
}

/// A
/// product image fetch queued by a catalog paint whose
/// dispatch fails releases the Loading state the paint
/// armed, the way the catalog leg does.
#[test]
pub(super) fn a_product_image_dispatch_failure_releases_the_loading_state() {
    let (mut app, _tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    const IMAGE_URL: &str = "https://example.test/p1.jpg";
    let visible = backend::LiveProduct {
        id: "p1".to_owned(),
        name: Some("Thing".to_owned()),
        description: None,
        price_amount_1000: None,
        sale_amount_1000: None,
        price_currency: None,
        availability: None,
        hidden: false,
        image_url: Some(IMAGE_URL.to_owned()),
    };
    app.apply_catalog_fetched(CHAT_JID.to_owned(), vec![visible], None);
    let tokens = app.tokens();
    let mut commands: Vec<BackendCommand> = Vec::new();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 480.0));
    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let mut out = ctx.run_pass(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("catalog-adj18-root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        crate::profile::business::catalog_body(
            &mut root,
            tokens,
            &mut app.panels.business,
            CHAT_JID,
            BUSINESS_NAME,
            &mut commands,
        );
    });
    out.textures_delta.clear();
    assert!(
        commands.iter().any(|cmd| matches!(
            cmd,
            BackendCommand::FetchProductImage { url } if url == IMAGE_URL
        )),
        "control: the paint queues the product image fetch"
    );
    assert!(
        matches!(
            app.panels.business.product_images.get(IMAGE_URL),
            Some(crate::state::ProductImageState::Loading)
        ),
        "control: the paint arms the image's Loading state"
    );
    drop(cmd_rx);
    app.dispatch_dock_commands(commands);
    assert!(
        matches!(
            app.panels.business.product_images.get(IMAGE_URL),
            Some(crate::state::ProductImageState::Failed)
        ),
        "a failed dispatch releases the image state to Failed, not stranded Loading"
    );
}

/// An order details fetch whose
/// dispatch fails does not strand the open dialog on
/// Loading: the dialog settles to Failed.
#[test]
pub(super) fn an_order_details_dispatch_failure_does_not_strand_the_dialog_loading() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let mut order =
        LiveMessage::text("ord-1", CHAT_JID, Some("Sender".to_owned()), "", BASE_TS, false);
    order.kind = backend::LiveMessageKind::Order {
        order_id: "order-1".to_owned(),
        token: "tok-1".to_owned(),
        item_count: 2,
        total_amount_1000: 5_000,
        currency: "IDR".to_owned(),
        status: "INQUIRY".to_owned(),
    };
    tx.send(BackendEvent::MessageUpsert(order)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    app.chatlist.selected_chat = chat_id;
    app.sync_conversation();
    let mid = message_id(CHAT_JID, "ord-1");
    drop(cmd_rx);
    app.open_order_dialog(chat_id, mid);
    let dialog = app.panels.business.order_dialog.as_ref().expect("the order dialog opens");
    assert!(
        matches!(dialog.state, crate::state::OrderDialogState::Failed(_)),
        "a failed dispatch settles the dialog to Failed, not stranded Loading"
    );
}

/// A video
/// poster fetch whose dispatch fails records Failed, the
/// state the retry gestures re-run, never a stranded
/// Loading.
#[test]
pub(super) fn poster_fetch_releases_when_the_dispatch_fails() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    make_real(&mut app);
    let mut live = video_message("vid-p", BASE_TS, false, false);
    live.poster_ref = Some(backend::PosterRef {
        direct_path: "/v/t62.7118-24/poster.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![11u8; 32],
        file_enc_sha256: vec![12u8; 32],
    });
    tx.send(BackendEvent::MessageUpsert(live)).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "vid-p");
    drop(cmd_rx);
    app.ensure_poster_fetch(mid);
    assert_eq!(
        app.media.poster_fetch.get(&mid),
        Some(&crate::state::PhotoFetchState::Failed),
        "a failed poster dispatch records Failed, not a stranded Loading"
    );
}

/// A verified-name fetch whose
/// direct channel send fails keeps the identity
/// unchecked, so a later frame can ask again. The session
/// is made real first: a fake session never fetches.
#[test]
pub(super) fn a_verified_name_fetch_on_a_dead_channel_keeps_the_identity_unchecked() {
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    make_real(&mut app);
    drop(cmd_rx);
    app.ensure_verified_name(CHAT_JID);
    assert!(
        !app.session.live.as_ref().unwrap().verified_checked.contains(CHAT_JID),
        "a fetch that never left keeps the identity unchecked"
    );
}

/// The profile dock's reported
/// messages fetch must not spend its fetch-once mark on
/// a dispatch that never left. The fetch block lives
/// only in the dock paint path, so the dock is painted
/// the way the / 158 run_pass tests paint their
/// surfaces, with the chat staged as an own-admin group.
#[test]
pub(super) fn a_reported_messages_fetch_on_a_dead_channel_keeps_the_chat_unrequested() {
    const GROUP_JID: &str = "120363001234567892@g.us";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    app.panels.groups.own_admin.insert(chat_id, true);
    app.chatlist.selected_chat = chat_id;
    drop(cmd_rx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(480.0, 800.0));
    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let mut out = ctx.run_pass(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("reported-c18-root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        app.draw_profile_dock(&mut root, false);
    });
    out.textures_delta.clear();
    assert!(
        !app.panels.groups.reported_requested.contains(&chat_id),
        "a reported-messages fetch that never left keeps the chat unrequested"
    );
}

/// A group
/// info save whose dispatch fails files no pending
/// snapshot, and cannot poison the next save: after a
/// live channel is re-seeded, a "Beta" save confirmed by
/// GroupInfoSaved lands "Beta" in the roster and the
/// archive, never the failed attempt's "Alpha".
#[test]
pub(super) fn a_group_info_save_on_a_dead_channel_files_no_pending_snapshot_and_cannot_poison_the_next_save(
) {
    const GROUP_JID: &str = "120363001234567893@g.us";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    app.panels.group_subject_edit = "Alpha".to_owned();
    app.panels.group_desc_edit = String::new();
    drop(cmd_rx);
    app.save_group_info(chat_id);
    assert!(
        app.conversation.pending_group_info.is_empty(),
        "a save that never left files no snapshot"
    );
    assert_eq!(
        app.shell.notice.as_ref().map(|n| n.kind),
        Some(crate::state::NoticeKind::Error),
        "the notice kind is the dispatch error"
    );
    // Poisoning leg: a live command channel again, a new
    // subject, and the backend's confirmation.
    let (cmd_tx, _cmd_rx2) = std::sync::mpsc::channel::<BackendCommand>();
    app.session.live.as_mut().unwrap().channels.commands = cmd_tx;
    app.panels.group_subject_edit = "Beta".to_owned();
    app.save_group_info(chat_id);
    tx.send(BackendEvent::GroupInfoSaved { chat_jid: GROUP_JID.to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    let roster_title = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.id == chat_id)
        .map(|c| c.title.clone())
        .unwrap_or_default();
    assert_eq!(roster_title, "Beta", "the roster takes the confirmed save's subject");
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let archive_title = store
        .chats()
        .unwrap()
        .into_iter()
        .find(|c| c.jid == GROUP_JID)
        .map(|c| c.title)
        .unwrap_or_default();
    assert_eq!(archive_title, "Beta", "the archive takes the confirmed save's subject");
}

/// Seeds a live group chat
/// titled "Group" through a chat upsert and returns its
/// chat id.
pub(super) fn seed_group_chat_c18(
    app: &mut App,
    tx: &std::sync::mpsc::Sender<BackendEvent>,
    ctx: &egui::Context,
    group_jid: &str,
) -> u64 {
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: group_jid.to_owned(),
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
    drain_all(app, ctx);
    let chat_id = jid_id(group_jid);
    assert!(app.chatlist.chats.iter().any(|c| c.id == chat_id), "the upsert seeds the group");
    chat_id
}

/// A clear whose dispatch fails
/// arms no pending clear. The entry is removed only by
/// the ChatCleared / ClearChatFailed arms, which a
/// command that never left can never produce.
#[test]
pub(super) fn a_clear_chat_on_a_dead_channel_arms_no_pending_clear() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    drop(cmd_rx);
    app.clear_chat(chat_id, true);
    assert!(
        app.conversation.pending_clears.is_empty(),
        "a clear that never left arms no pending clear"
    );
    assert_eq!(
        app.shell.notice.as_ref().map(|n| n.kind),
        Some(crate::state::NoticeKind::Error),
        "the notice is the dispatch error"
    );
}

/// A delete whose dispatch fails
/// arms no pending chat delete, for the same reason as
/// the clear above.
#[test]
pub(super) fn a_delete_chat_on_a_dead_channel_arms_no_pending_delete() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    drop(cmd_rx);
    app.delete_chat(chat_id);
    assert!(
        app.conversation.pending_chat_deletes.is_empty(),
        "a delete that never left arms no pending delete"
    );
}

/// A read-receipts toggle whose
/// dispatch fails keeps the known value; no PrivacyState
/// or failure answer can reconcile a command that never
/// left.
#[test]
pub(super) fn a_read_receipts_toggle_on_a_dead_channel_keeps_the_known_value() {
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    assert!(app.settings.read_receipts, "control: receipts start on");
    drop(cmd_rx);
    app.set_read_receipts(false);
    assert!(app.settings.read_receipts, "a toggle that never left keeps the known value");
}

/// The link-previews handover
/// in poll_workers must not mark the preference synced
/// when its dispatch fails, or no later frame re-issues
/// it. poll_workers takes the egui context the harness
/// already holds, so it is driven directly.
#[test]
pub(super) fn a_link_previews_handover_on_a_dead_channel_stays_unsynced() {
    let (mut app, _tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    app.settings.link_previews = true;
    // The handover only leaves for a linked, once-synced
    // session (the readiness gate); the fixture's session is
    // linked, so mark it synced, or the gate rather than the
    // dead channel is what keeps the marker unset here.
    app.session.live.as_mut().unwrap().synced_once = true;
    assert_eq!(app.settings.link_previews_synced, None, "control: the session is untold");
    drop(cmd_rx);
    app.poll_workers(&ctx);
    assert_eq!(
        app.settings.link_previews_synced, None,
        "a handover that never left stays unsynced, so a later frame retries"
    );
}

/// The frame loop's group
/// member sync (sync_presence_watch) must not spend its
/// fetch-once mark on a dispatch that never left, on
/// either of two calls.
#[test]
pub(super) fn a_group_member_fetch_on_a_dead_channel_keeps_the_chat_unrequested() {
    const GROUP_JID: &str = "120363001234567891@g.us";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    app.chatlist.selected_chat = chat_id;
    drop(cmd_rx);
    app.sync_presence_watch();
    app.sync_presence_watch();
    assert!(
        !app.panels.groups.members_requested.contains(&chat_id),
        "a member fetch that never left keeps the chat unrequested"
    );
}

/// The fetched group member
/// state is session-scoped, so a member list fetched in
/// a session that ends must not ride into the next
/// session. On this tree live_members and the
/// fetch-once members_requested mark both survive
/// end_live_session, so the next session never refetches
/// the group and paints the ended session's roster.
#[test]
pub(super) fn a_member_fetch_from_an_ended_session_does_not_suppress_the_next_sessions_fetch() {
    const GROUP_JID: &str = "120363001234567893@g.us";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    app.chatlist.selected_chat = chat_id;
    app.sync_presence_watch();
    tx.send(BackendEvent::GroupMembers {
        chat_jid: GROUP_JID.to_owned(),
        members: vec![(
            "6281111111111@s.whatsapp.net".to_owned(),
            "Alice Johnson".to_owned(),
            true,
            None,
        )],
        own_admin: true,
        own_label: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.panels.groups.live_members.contains_key(&chat_id),
        "control: the fetched member rows are stored"
    );
    assert_eq!(
        app.panels.groups.own_admin.get(&chat_id),
        Some(&true),
        "control: the fetched own-admin flag is stored"
    );
    assert!(
        app.panels.groups.members_requested.contains(&chat_id),
        "control: the member fetch is marked requested"
    );
    // The session ends: its event channel drops with it,
    // so the fetched state belongs to a dead session.
    app.end_live_session();
    assert!(app.session.live.is_none(), "control: the session is gone");
    // Discriminating asserts: nothing from the ended
    // session's fetch survives the boundary, so the next
    // session asks for the member list again.
    assert!(
        !app.panels.groups.live_members.contains_key(&chat_id),
        "the ended session's member rows do not survive the boundary"
    );
    assert!(
        !app.panels.groups.members_requested.contains(&chat_id),
        "the ended session's fetch-once mark does not suppress the next session's fetch"
    );
}

/// Crash twin of the
/// session-end test above.
#[test]
pub(super) fn a_member_fetch_from_a_crashed_run_does_not_suppress_the_restarted_runs_fetch() {
    const GROUP_JID: &str = "120363001234567893@g.us";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    app.chatlist.selected_chat = chat_id;
    app.sync_presence_watch();
    tx.send(BackendEvent::GroupMembers {
        chat_jid: GROUP_JID.to_owned(),
        members: vec![(
            "6281111111111@s.whatsapp.net".to_owned(),
            "Alice Johnson".to_owned(),
            true,
            None,
        )],
        own_admin: true,
        own_label: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.panels.groups.live_members.contains_key(&chat_id),
        "control: the fetched member rows are stored"
    );
    assert_eq!(
        app.panels.groups.own_admin.get(&chat_id),
        Some(&true),
        "control: the fetched own-admin flag is stored"
    );
    assert!(
        app.panels.groups.members_requested.contains(&chat_id),
        "control: the member fetch is marked requested"
    );
    tx.send(BackendEvent::Crashed { summary: "boom".to_owned(), restarted: true }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.session.live.is_some(), "control: the session survives the crash restart");
    assert!(
        !app.panels.groups.live_members.contains_key(&chat_id),
        "the crashed run's member rows do not survive the boundary"
    );
    assert!(
        !app.panels.groups.own_admin.contains_key(&chat_id),
        "the crashed run's own-admin flag does not survive the boundary"
    );
    assert!(
        !app.panels.groups.own_member_labels.contains_key(&chat_id),
        "the crashed run's own member labels do not survive the boundary"
    );
    assert!(
        !app.panels.groups.members_requested.contains(&chat_id),
        "the crashed run's fetch-once mark does not suppress the restarted run's fetch"
    );
}

/// A PrivacyState without the
/// statusprivacy keys must not spend the session's one
/// status-privacy ask on a dispatch that never left.
#[test]
pub(super) fn a_status_privacy_ask_on_a_dead_channel_stays_unasked() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    drop(cmd_rx);
    let mut map = std::collections::BTreeMap::new();
    map.insert("profilephoto".to_owned(), "all".to_owned());
    tx.send(BackendEvent::PrivacyState(map)).unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        !app.panels.updates.status_privacy_synced,
        "an ask that never left stays unasked, so the next PrivacyState re-asks"
    );
}

#[test]
pub(super) fn a_qr_expiry_while_a_pair_code_is_on_screen_keeps_the_code_panel() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.session.pair_mode = crate::state::PairMode::Code;
    app.session.pair_code_shown = true;
    {
        let session = app.session.live.as_mut().unwrap();
        session.status = crate::live::LinkStatus::CodeReady;
        session.pair_code = Some("12345678".to_owned());
        session.pair_code_at = Some(std::time::Instant::now());
    }
    tx.send(BackendEvent::QrExpired).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(
        matches!(session.status, crate::live::LinkStatus::CodeReady),
        "control: the held code's status survives the expiry"
    );
    assert_eq!(
        session.pair_code.as_deref(),
        Some("12345678"),
        "control: the held code survives the expiry"
    );
    assert!(app.session.pair_code_shown, "a pairing code still on screen keeps the code panel");
}

#[test]
pub(super) fn a_ban_while_a_pair_code_is_on_screen_clears_the_code_panel() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.session.pair_mode = crate::state::PairMode::Code;
    app.session.pair_code_shown = true;
    {
        let session = app.session.live.as_mut().unwrap();
        session.status = crate::live::LinkStatus::CodeReady;
        session.pair_code = Some("12345678".to_owned());
        session.pair_code_at = Some(std::time::Instant::now());
    }
    tx.send(BackendEvent::TemporaryBan { code: 401 }).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(
        matches!(session.status, crate::live::LinkStatus::Banned(401)),
        "control: the ban lands as the banned status"
    );
    assert!(!app.session.pair_code_shown, "a ban resets the shown latch");
    assert!(session.pair_code.is_none(), "a ban clears the held code");
}

#[test]
pub(super) fn a_logout_while_a_pair_code_is_on_screen_resets_the_latch_for_the_next_session() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.session.pair_mode = crate::state::PairMode::Code;
    app.session.pair_code_shown = true;
    {
        let session = app.session.live.as_mut().unwrap();
        session.status = crate::live::LinkStatus::CodeReady;
        session.pair_code = Some("12345678".to_owned());
        session.pair_code_at = Some(std::time::Instant::now());
    }
    tx.send(BackendEvent::LoggedOut).unwrap();
    drain_all(&mut app, &ctx);
    assert!(!app.session.pair_code_shown, "a logout resets the shown latch");
    app.start_live(&ctx, true, false);
    assert!(
        !app.session.pair_code_shown,
        "the next session starts on the number form, not the empty tiles"
    );
}

#[test]
pub(super) fn a_presence_subscribe_on_a_dead_channel_does_not_arm_the_watch() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    // The drain can legitimately arm the watch on its own:
    // the app selects the first chat as the session links
    // and syncs the watch as events land, all while the
    // channel is alive. Move the selection away first so
    // the watch is provably unarmed before the channel dies.
    app.chatlist.selected_chat = 0;
    app.sync_presence_watch();
    assert!(app.session.presence_watch.is_none(), "control: the watch is unarmed");
    drop(cmd_rx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    app.sync_presence_watch();
    assert!(
        app.session.presence_watch.is_none(),
        "no subscription left, so the watch stays unarmed"
    );
}

/// A second group info save
/// filed while the first is unsettled replaces the
/// pending subject, so the two confirmations land the
/// second save's subject, the one the server holds.
#[test]
pub(super) fn a_second_group_info_save_before_the_first_confirms_applies_the_second_subject() {
    const GROUP_JID: &str = "120363001234567893@g.us";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    app.panels.group_subject_edit = "Alpha".to_owned();
    app.panels.group_desc_edit = String::new();
    app.save_group_info(chat_id);
    app.panels.group_subject_edit = "Beta".to_owned();
    app.save_group_info(chat_id);
    tx.send(BackendEvent::GroupInfoSaved { chat_jid: GROUP_JID.to_owned() }).unwrap();
    tx.send(BackendEvent::GroupInfoSaved { chat_jid: GROUP_JID.to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    let roster_title = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.id == chat_id)
        .map(|c| c.title.clone())
        .unwrap_or_default();
    assert_eq!(roster_title, "Beta", "the roster takes the second save's subject");
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let archive_title = store
        .chats()
        .unwrap()
        .into_iter()
        .find(|c| c.jid == GROUP_JID)
        .map(|c| c.title)
        .unwrap_or_default();
    assert_eq!(archive_title, "Beta", "the archive takes the second save's subject");
}

/// When the first
/// of two in-flight saves fails and the second succeeds,
/// the success still applies the second subject instead
/// of being stranded by the failure's pending removal.
#[test]
pub(super) fn a_group_info_failure_for_the_first_of_two_saves_does_not_strand_the_second() {
    const GROUP_JID: &str = "120363001234567893@g.us";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    app.panels.group_subject_edit = "Alpha".to_owned();
    app.panels.group_desc_edit = String::new();
    app.save_group_info(chat_id);
    app.panels.group_subject_edit = "Beta".to_owned();
    app.save_group_info(chat_id);
    tx.send(BackendEvent::GroupInfoFailed {
        chat_jid: GROUP_JID.to_owned(),
        message: "boom".to_owned(),
    })
    .unwrap();
    tx.send(BackendEvent::GroupInfoSaved { chat_jid: GROUP_JID.to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    let roster_title = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.id == chat_id)
        .map(|c| c.title.clone())
        .unwrap_or_default();
    assert_eq!(roster_title, "Beta", "the roster takes the surviving save's subject");
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let archive_title = store
        .chats()
        .unwrap()
        .into_iter()
        .find(|c| c.jid == GROUP_JID)
        .map(|c| c.title)
        .unwrap_or_default();
    assert_eq!(archive_title, "Beta", "the archive takes the surviving save's subject");
}

/// The group-info FIFO queue is session-scoped
/// state, so a save dispatched in a session that ends
/// before its outcome arrives must not ride into the next
/// session. On this tree the queue survives
/// end_live_session: session 2's "Beta" save queues behind
/// the stale "Alpha", and session 2's first GroupInfoSaved
/// pops and applies "Alpha" to the roster and the archive
/// while "Beta" stays queued.
#[test]
pub(super) fn a_group_info_save_from_an_ended_session_cannot_rename_the_next_session() {
    const GROUP_JID: &str = "120363001234567893@g.us";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    // Session 1: the "Alpha" save leaves and its subject
    // queues; no outcome ever arrives for it.
    app.panels.group_subject_edit = "Alpha".to_owned();
    app.panels.group_desc_edit = String::new();
    app.save_group_info(chat_id);
    let left = std::iter::from_fn(|| cmd_rx.try_recv().ok()).find_map(|command| match command {
        BackendCommand::SetGroupInfo { subject, .. } => Some(subject),
        _ => None,
    });
    assert_eq!(left, Some(Some("Alpha".to_owned())), "control: the session 1 save left");
    assert_eq!(
        app.conversation.pending_group_info.get(&chat_id).map(|(_, queue)| queue.len()),
        Some(1),
        "control: the dispatched subject is queued"
    );
    // The session ends with the save unsettled: its event
    // channel drops with the session, so no outcome for
    // "Alpha" can ever be applied.
    app.end_live_session();
    assert!(app.session.live.is_none(), "control: the session is gone");
    // Session 2 in the same app run: a fresh harness
    // session on the same app (the pending queue lives on
    // the app, not the session), the group re-seeded under
    // its deterministic chat id, and a new subject saved
    // and confirmed.
    let (mut app2, tx2, _ctx2, cmd_rx2, _data_dir_guard) = live_app();
    app.session.live = app2.session.live.take();
    let chat_id2 = seed_group_chat_c18(&mut app, &tx2, &ctx, GROUP_JID);
    assert_eq!(chat_id2, chat_id, "control: the re-seeded group keeps its chat id");
    app.panels.group_subject_edit = "Beta".to_owned();
    app.panels.group_desc_edit = String::new();
    app.save_group_info(chat_id);
    let left = std::iter::from_fn(|| cmd_rx2.try_recv().ok()).find_map(|command| match command {
        BackendCommand::SetGroupInfo { subject, .. } => Some(subject),
        _ => None,
    });
    assert_eq!(left, Some(Some("Beta".to_owned())), "control: the session 2 save left");
    tx2.send(BackendEvent::GroupInfoSaved { chat_jid: GROUP_JID.to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    // Discriminating asserts: nothing from the ended
    // session survives into this one, and the one
    // confirmed save applies its own subject.
    assert!(
        app.conversation.pending_group_info.is_empty(),
        "the ended session's queued save is gone, not spent on the next session"
    );
    let roster_title = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.id == chat_id)
        .map(|c| c.title.clone())
        .unwrap_or_default();
    assert_eq!(roster_title, "Beta", "the roster takes the session 2 save's subject");
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let archive_title = store
        .chats()
        .unwrap()
        .into_iter()
        .find(|c| c.jid == GROUP_JID)
        .map(|c| c.title)
        .unwrap_or_default();
    assert_eq!(archive_title, "Beta", "the archive takes the session 2 save's subject");
}

/// The member-label pending flag clears only in the
/// MemberLabelSet / MemberLabelFailed outcome events, so
/// a label set in a session that ends before its outcome
/// arrives must be released at the boundary. On this tree
/// the flag survives end_live_session, and after a relink
/// in the same app run it still equals the chat's
/// deterministic id, which is exactly the condition that
/// disables the editor's Save (panel.rs: the Save is the
/// only path that dispatches SetOwnMemberLabel, so no
/// outcome that could clear the flag can ever be produced
/// for that chat until the app restarts).
#[test]
pub(super) fn a_member_label_pending_from_an_ended_session_does_not_disable_save() {
    const GROUP_JID: &str = "120363001234567893@g.us";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    // Session 1: the label set leaves and arms the
    // pending flag; no outcome ever arrives for it.
    app.panels.groups.member_label_draft = "Crew".to_owned();
    app.set_own_member_label(chat_id);
    let left = std::iter::from_fn(|| cmd_rx.try_recv().ok()).find_map(|command| match command {
        BackendCommand::SetOwnMemberLabel { label, .. } => Some(label),
        _ => None,
    });
    assert_eq!(left, Some("Crew".to_owned()), "control: the label set left");
    assert_eq!(
        app.panels.groups.member_label_pending,
        Some(chat_id),
        "control: the dispatched set arms the pending flag"
    );
    // The session ends with the set unsettled: its event
    // channel drops with the session, so no outcome for it
    // can ever land.
    app.end_live_session();
    assert!(app.session.live.is_none(), "control: the session is gone");
    // Session 2 in the same app run: a fresh harness
    // session on the same app, the group re-seeded under
    // the same deterministic chat id the flag is keyed by.
    let (mut app2, tx2, _ctx2, _cmd_rx2, _data_dir_guard) = live_app();
    app.session.live = app2.session.live.take();
    let chat_id2 = seed_group_chat_c18(&mut app, &tx2, &ctx, GROUP_JID);
    assert_eq!(chat_id2, chat_id, "control: the re-seeded group keeps its chat id");
    // Discriminating assert: the flag is released at the
    // boundary, so it no longer equals the relinked chat's
    // id and the editor's Save is enabled again.
    assert!(
        app.panels.groups.member_label_pending.is_none(),
        "the ended session's pending flag is released at the boundary"
    );
}

/// A backend crash is a second session boundary,
/// because the Crashed arm
/// restarts by re-issuing ConnectQr on the same session
/// object and never traverses end_live_session, so the
/// group-info FIFO queue is never cleared there. The new
/// run can never emit an outcome for the dead run's save,
/// so its first GroupInfoSaved pops and applies the stale
/// queued subject instead of the new run's own save.
#[test]
pub(super) fn a_group_info_save_from_a_crashed_run_cannot_rename_the_relinked_group() {
    const GROUP_JID: &str = "120363001234567893@g.us";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    // Run 1: the "Alpha" save leaves and its subject
    // queues; no outcome ever arrives for it.
    app.panels.group_subject_edit = "Alpha".to_owned();
    app.panels.group_desc_edit = String::new();
    app.save_group_info(chat_id);
    let left = std::iter::from_fn(|| cmd_rx.try_recv().ok()).find_map(|command| match command {
        BackendCommand::SetGroupInfo { subject, .. } => Some(subject),
        _ => None,
    });
    assert_eq!(left, Some(Some("Alpha".to_owned())), "control: the run 1 save left");
    assert_eq!(
        app.conversation.pending_group_info.get(&chat_id).map(|(_, queue)| queue.len()),
        Some(1),
        "control: the dispatched subject is queued"
    );
    // The backend crashes and restarts on the same
    // session object: the dead run's save can never
    // settle, because the new run emits outcomes only for
    // its own commands.
    tx.send(BackendEvent::Crashed { summary: "boom".to_owned(), restarted: true }).unwrap();
    drain_all(&mut app, &ctx);
    // Run 2 on the same session: a new subject is saved
    // and confirmed by the run's first GroupInfoSaved.
    app.panels.group_subject_edit = "Beta".to_owned();
    app.panels.group_desc_edit = String::new();
    app.save_group_info(chat_id);
    let left = std::iter::from_fn(|| cmd_rx.try_recv().ok()).find_map(|command| match command {
        BackendCommand::SetGroupInfo { subject, .. } => Some(subject),
        _ => None,
    });
    assert_eq!(left, Some(Some("Beta".to_owned())), "control: the run 2 save left");
    tx.send(BackendEvent::GroupInfoSaved { chat_jid: GROUP_JID.to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    // Discriminating asserts: nothing from the crashed
    // run survives into this one, and the one confirmed
    // save applies its own subject.
    let roster_title = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.id == chat_id)
        .map(|c| c.title.clone())
        .unwrap_or_default();
    assert_eq!(roster_title, "Beta", "the roster takes the relinked run's save subject");
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let archive_title = store
        .chats()
        .unwrap()
        .into_iter()
        .find(|c| c.jid == GROUP_JID)
        .map(|c| c.title)
        .unwrap_or_default();
    assert_eq!(archive_title, "Beta", "the archive takes the relinked run's save subject");
    assert_eq!(
        app.conversation
            .pending_group_info
            .get(&chat_id)
            .map(|(_, queue)| queue.len())
            .unwrap_or(0),
        0,
        "the crashed run's queued save is gone, not spent on the relinked run"
    );
}

/// The member-label pending flag is cleared
/// only by end_live_session and by the MemberLabelSet /
/// MemberLabelFailed outcomes, and a crash restart on the
/// same session object reaches neither, so the dead run's
/// flag survives the Crashed arm. The new run can never
/// emit an outcome for the dead run's label set, so the
/// stale flag keeps disabling that group's member-label
/// Save for the rest of the run.
#[test]
pub(super) fn a_member_label_pending_from_a_crashed_run_does_not_disable_save() {
    const GROUP_JID: &str = "120363001234567893@g.us";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    // Run 1: the label set leaves and arms the pending
    // flag; no outcome ever arrives for it.
    app.panels.groups.member_label_draft = "Crew".to_owned();
    app.set_own_member_label(chat_id);
    let left = std::iter::from_fn(|| cmd_rx.try_recv().ok()).find_map(|command| match command {
        BackendCommand::SetOwnMemberLabel { label, .. } => Some(label),
        _ => None,
    });
    assert_eq!(left, Some("Crew".to_owned()), "control: the label set left");
    assert_eq!(
        app.panels.groups.member_label_pending,
        Some(chat_id),
        "control: the dispatched set arms the pending flag"
    );
    // The backend crashes and restarts on the same
    // session object instead of ending the session: the
    // dead run's set can never settle, so no outcome can
    // ever release the flag.
    tx.send(BackendEvent::Crashed { summary: "boom".to_owned(), restarted: true }).unwrap();
    drain_all(&mut app, &ctx);
    // Discriminating assert: the flag is released at the
    // crash boundary, so the relinked group's Save is
    // enabled again.
    assert!(
        app.panels.groups.member_label_pending.is_none(),
        "the crashed run's pending flag is released at the crash boundary"
    );
}

/// The
/// mark-unread snapshot in `pending_unread` is
/// session-scoped state, because it is consumed only by
/// the ended session's ChatReadChanged / MarkUnreadFailed
/// outcomes, so a snapshot filed in a session that ends
/// must not ride into the next session. On this tree the
/// snapshot survives end_live_session: session 2's fresh
/// mark-unread keeps the stale session 1 snapshot via
/// `or_insert`, and its MarkUnreadFailed then rolls the
/// badge back to session 1's count instead of session
/// 2's true pre-mark count.
#[test]
pub(super) fn a_mark_unread_snapshot_from_an_ended_session_cannot_roll_back_the_next_session() {
    const DM_JID: &str = "6287771234567@s.whatsapp.net";
    // A history-sync DM upsert carrying a reported unread
    // count, in the shape of `history_upsert` above but
    // keyed by this test's own JID.
    let counted_history_upsert = |unread: u32| {
        BackendEvent::ChatUpsert(LiveChat {
            jid: DM_JID.to_owned(),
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
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let chat_id = jid_id(DM_JID);
    // Session 1: the chat arrives with a badge of 3, and
    // the mark-unread (which the keyboard shortcut calls
    // unconditionally) snapshots that count.
    tx.send(counted_history_upsert(3)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).map_or(9, |c| c.unread),
        3,
        "control: the reported count seeds the badge"
    );
    app.mark_chat_unread(chat_id);
    assert_eq!(
        app.conversation.pending_unread.get(&chat_id),
        Some(&3),
        "control: the session 1 mark snapshots the current count"
    );
    // The session ends with the mark unsettled: its event
    // channel drops with the session, so no outcome for it
    // can ever consume the snapshot.
    app.end_live_session();
    assert!(app.session.live.is_none(), "control: the session is gone");
    assert!(
        app.conversation.pending_unread.is_empty(),
        "the ended session's mark-unread snapshot is gone at the boundary"
    );
    // Session 2 in the same app run: a fresh harness
    // session on the same app (the snapshot lives on the
    // app, not the session), the chat re-seeded under its
    // deterministic chat id with a badge of 0, and a fresh
    // mark-unread dispatched from there.
    let (mut app2, tx2, _ctx2, _cmd_rx2, _data_dir_guard) = live_app();
    app.session.live = app2.session.live.take();
    tx2.send(counted_history_upsert(0)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).map_or(9, |c| c.unread),
        0,
        "control: the re-seeded chat starts read in session 2"
    );
    app.mark_chat_unread(chat_id);
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).map_or(9, |c| c.unread),
        1,
        "control: the session 2 mark raises the badge"
    );
    tx2.send(BackendEvent::MarkUnreadFailed {
        chat_jid: DM_JID.to_owned(),
        message: "Marking the chat unread failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    // Discriminating asserts: the failure rolls back to
    // session 2's true pre-mark count (0), in the mirror
    // and the archive, not to the stale session 1 count.
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).map_or(9, |c| c.unread),
        0,
        "the failed session 2 mark rolls back to 0, not the stale session 1 count"
    );
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let archive_unread =
        store.chats().unwrap().into_iter().find(|c| c.jid == DM_JID).map_or(9, |c| c.unread);
    assert_eq!(archive_unread, 0, "the archive row rolls back to 0 too");
}

/// The
/// mark-unread snapshot in `pending_unread` is
/// run-scoped state, because it is consumed only by the
/// crashed run's ChatReadChanged / MarkUnreadFailed
/// outcomes, so a snapshot filed in a run that crashes
/// must not ride into the restarted run. On this tree
/// the snapshot survives the Crashed arm: the restarted
/// run's fresh mark-unread keeps the stale crashed-run
/// snapshot via `or_insert`, and its MarkUnreadFailed
/// then rolls the badge back to the crashed run's count
/// instead of the restarted run's true pre-mark count.
#[test]
pub(super) fn a_mark_unread_snapshot_from_a_crashed_run_cannot_roll_back_the_restarted_run() {
    const DM_JID: &str = "6287771234567@s.whatsapp.net";
    // A history-sync DM upsert carrying a reported unread
    // count, in the shape of `history_upsert` above but
    // keyed by this test's own JID.
    let counted_history_upsert = |unread: u32| {
        BackendEvent::ChatUpsert(LiveChat {
            jid: DM_JID.to_owned(),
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
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let chat_id = jid_id(DM_JID);
    // Run 1: the chat arrives with a badge of 3, and
    // the mark-unread (which the keyboard shortcut calls
    // unconditionally) snapshots that count.
    tx.send(counted_history_upsert(3)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).map_or(9, |c| c.unread),
        3,
        "control: the reported count seeds the badge"
    );
    app.mark_chat_unread(chat_id);
    assert_eq!(
        app.conversation.pending_unread.get(&chat_id),
        Some(&3),
        "control: the run 1 mark snapshots the current count"
    );
    // The backend crashes and restarts on the same
    // session object: the dead run's outcome for the
    // mark can never consume the snapshot.
    tx.send(BackendEvent::Crashed { summary: "worker died".to_owned(), restarted: true }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.session.live.is_some(), "control: the session survives the crash restart");
    assert!(
        app.conversation.pending_unread.is_empty(),
        "the crashed run's mark-unread snapshot is gone at the crash boundary"
    );
    // The restarted run on the same session object: the
    // post-crash resync reports the chat read, and a
    // fresh mark-unread is dispatched from there.
    tx.send(counted_history_upsert(0)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).map_or(9, |c| c.unread),
        0,
        "control: the resynced chat starts read in the restarted run"
    );
    app.mark_chat_unread(chat_id);
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).map_or(9, |c| c.unread),
        1,
        "control: the restarted run's mark raises the badge"
    );
    tx.send(BackendEvent::MarkUnreadFailed {
        chat_jid: DM_JID.to_owned(),
        message: "Marking the chat unread failed: connection lost".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    // Discriminating asserts: the failure rolls back to
    // the restarted run's true pre-mark count (0), in the
    // mirror and the archive, not to the stale crashed
    // run's count.
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).map_or(9, |c| c.unread),
        0,
        "the failed restarted run mark rolls back to 0, not the stale crashed run count"
    );
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let archive_unread =
        store.chats().unwrap().into_iter().find(|c| c.jid == DM_JID).map_or(9, |c| c.unread);
    assert_eq!(archive_unread, 0, "the archive row rolls back to 0 too");
}

/// The order dialog's line
/// total must not overflow on wire-maximum price and
/// quantity. On this tree the paint panics with
/// "attempt to multiply with overflow" at
/// crates/app/src/business.rs:109.
#[test]
pub(super) fn an_order_line_total_from_wire_maximum_price_and_quantity_does_not_overflow() {
    let (mut app, _tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.panels.business.order_dialog = Some(crate::state::OrderDialog {
        chat_jid: CHAT_JID.to_owned(),
        order_id: "o1".to_owned(),
        item_count: 1,
        total_amount_1000: 0,
        currency: "USD".to_owned(),
        status: "ACCEPTED".to_owned(),
        state: crate::state::OrderDialogState::Loaded(backend::LiveOrder {
            items: vec![backend::LiveOrderItem {
                name: Some("x".to_owned()),
                price_amount_1000: Some(i64::MAX),
                price_currency: Some("USD".to_owned()),
                quantity: Some(2),
                variant: Vec::new(),
            }],
            subtotal_amount_1000: None,
            total_amount_1000: None,
            currency: Some("USD".to_owned()),
        }),
    });
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(480.0, 800.0));
    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let mut out = ctx.run_pass(input, |ctx| app.draw_order_dialog(ctx));
    out.textures_delta.clear();
}

/// A read mark whose
/// dispatches never leave keeps the receipt queue and
/// the badge, so the mark can be earned again.
#[test]
pub(super) fn a_read_mark_on_a_dead_channel_keeps_the_queue_and_the_badge() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "r1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "unread",
        BASE_TS,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(chat_unread(&app), 1, "control: the arrival raises the badge");
    app.session.unread_live.insert(chat_id, vec!["r1".to_owned()]);
    app.session.live.as_mut().unwrap().engaged_chats.insert(chat_id);
    app.chatlist.selected_chat = chat_id;
    drop(cmd_rx);
    app.mark_selected_chat_read();
    assert_eq!(
        app.session.unread_live.get(&chat_id),
        Some(&vec!["r1".to_owned()]),
        "a mark that never left keeps the queued protocol id"
    );
    assert_eq!(chat_unread(&app), 1, "a mark that never left keeps the badge");
}

/// Picking
/// the 24 hours default timer on a dead channel flips
/// and persists nothing.
#[test]
pub(super) fn a_default_timer_pick_on_a_dead_channel_does_not_flip_or_persist() {
    fn paint(
        app: &mut App,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        time: f64,
    ) -> egui::FullOutput {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1180.0, 760.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("timer-c19-root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_settings(&mut root);
        });
        out.textures_delta.clear();
        out
    }
    let (mut app, _tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    app.settings.settings_tab.tab = "Privacy & Security";
    // The state the row clicks leave behind: the picked
    // page open in the panel and the Privacy page drilled
    // into its default-timer sub-page, where the duration
    // radios live in the current settings anatomy.
    app.shell.settings_dest_open = true;
    app.panels.privacy_subpage = Some("timer");
    assert_eq!(app.settings.default_ephemeral_secs, 0, "control: the default timer starts off");
    let mut out = paint(&mut app, &ctx, Vec::new(), 0.05);
    for frame in 1..3 {
        out = paint(&mut app, &ctx, Vec::new(), 0.05 * f64::from(frame + 1));
    }
    let row = out
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(t) if t.galley.job.text.contains("24 hours") => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("the 24 hours radio row paints");
    let at = row.center();
    drop(cmd_rx);
    paint(
        &mut app,
        &ctx,
        vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        0.20,
    );
    paint(
        &mut app,
        &ctx,
        vec![egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
        0.25,
    );
    assert_eq!(
        app.settings.default_ephemeral_secs, 0,
        "a pick that never left keeps the known default"
    );
    assert_eq!(
        app.settings_json()["default_ephemeral_secs"],
        serde_json::json!(0),
        "a pick that never left persists nothing"
    );
}

/// A status privacy change on
/// a dead channel leaves the audience mirror alone.
#[test]
pub(super) fn a_status_privacy_change_on_a_dead_channel_leaves_the_mirror_alone() {
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    assert_eq!(app.panels.updates.status_privacy_mode, "contacts", "control: the known mode");
    assert!(app.panels.updates.status_privacy_list.is_empty(), "control: the known list is empty");
    drop(cmd_rx);
    app.set_status_privacy("except", vec![CHAT_JID.to_owned()]);
    assert_eq!(
        app.panels.updates.status_privacy_mode, "contacts",
        "a change that never left keeps the known mode"
    );
    assert!(
        app.panels.updates.status_privacy_list.is_empty(),
        "a change that never left keeps the known list"
    );
}

/// A privacy exception edit on
/// a dead channel leaves the exception mirror alone.
#[test]
pub(super) fn a_privacy_exception_edit_on_a_dead_channel_leaves_the_mirror_alone() {
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    assert!(!app.session.privacy_exception_lists.contains_key("last"), "control: no entry yet");
    drop(cmd_rx);
    app.set_privacy_exceptions("last", vec![CHAT_JID.to_owned()]);
    assert!(
        !app.session.privacy_exception_lists.contains_key("last"),
        "an edit that never left records no exception list"
    );
}

/// A status mute on a dead
/// channel does not flip the session mirror.
#[test]
pub(super) fn a_status_mute_on_a_dead_channel_does_not_flip_the_mirror() {
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    assert!(!app.panels.updates.status_muted.contains(CHAT_JID), "control: the author is unmuted");
    drop(cmd_rx);
    app.set_status_muted(CHAT_JID, true);
    assert!(
        !app.panels.updates.status_muted.contains(CHAT_JID),
        "a mute that never left does not flip the mirror"
    );
}

#[test]
pub(super) fn the_encryption_notice_fits_the_dock_at_the_minimum_window() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(dm_upsert(CHAT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let fill = crate::theme::rgb(app.tokens().bg_panel);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 480.0));
    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let mut out = ctx.run_pass(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("adj19-dock-en"),
            egui::UiBuilder::new().max_rect(screen),
        );
        egui::Panel::right("profile_dock")
            .exact_size(320.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(16, 12)))
            .show(&mut root, |ui| {
                app.draw_profile_dock(ui, false);
            });
    });
    out.textures_delta.clear();
    let notice = out
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text)
                if text.galley.job.text
                    == "Messages are end-to-end encrypted. Click to verify." =>
            {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("the encryption notice paints");
    assert!(
        notice.right() <= 304.5,
        "the encryption notice ends at {:.1}, past the dock's right edge (304)",
        notice.right()
    );
}

/// Two group info
/// saves are in flight, the first lands and the second is
/// rejected. The first confirmation must apply only the
/// first save's subject: the rejected second subject must
/// not strand in the roster or the archive.
#[test]
pub(super) fn a_group_info_success_for_the_first_of_two_saves_does_not_apply_the_second_subject_when_the_second_fails(
) {
    const GROUP_JID: &str = "120363001234567921@g.us";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    app.panels.group_subject_edit = "Alpha".to_owned();
    app.panels.group_desc_edit = String::new();
    app.save_group_info(chat_id);
    app.panels.group_subject_edit = "Beta".to_owned();
    app.panels.group_desc_edit = String::new();
    app.save_group_info(chat_id);
    assert_eq!(
        app.conversation.pending_group_info.get(&chat_id).map(|(_, q)| q.len()),
        Some(2),
        "control: both saves are queued in flight"
    );
    let roster_title = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.id == chat_id)
        .map(|c| c.title.clone())
        .unwrap_or_default();
    assert_eq!(roster_title, "Group", "control: no title applies before any outcome");
    tx.send(BackendEvent::GroupInfoSaved { chat_jid: GROUP_JID.to_owned() }).unwrap();
    tx.send(BackendEvent::GroupInfoFailed {
        chat_jid: GROUP_JID.to_owned(),
        message: "boom".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let roster_title = app
        .chatlist
        .chats
        .iter()
        .find(|c| c.id == chat_id)
        .map(|c| c.title.clone())
        .unwrap_or_default();
    assert_eq!(roster_title, "Alpha", "the roster keeps the subject of the save that landed");
    let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
    let archive_title = store
        .chats()
        .unwrap()
        .into_iter()
        .find(|c| c.jid == GROUP_JID)
        .map(|c| c.title)
        .unwrap_or_default();
    assert_eq!(archive_title, "Alpha", "the archive keeps the subject of the save that landed");
}

/// A QR rotation
/// landing while a pair code is held must not regress the
/// session out of CodeReady, and the later QrExpired must
/// then leave the held code and its panel alone, per item
/// 192's contract.
#[test]
pub(super) fn a_qr_rotation_during_a_pair_code_flow_keeps_the_code_panel() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.session.pair_mode = crate::state::PairMode::Code;
    app.session.pair_code_shown = true;
    app.session.live.as_mut().unwrap().status = crate::live::LinkStatus::WaitingQr;
    tx.send(BackendEvent::PairCode { code: "12345678".to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    {
        let session = app.session.live.as_ref().unwrap();
        assert!(
            matches!(session.status, crate::live::LinkStatus::CodeReady),
            "control: the landed pair code puts the session in CodeReady"
        );
        assert_eq!(
            session.pair_code.as_deref(),
            Some("12345678"),
            "control: the pair code is held"
        );
    }
    assert!(app.session.pair_code_shown, "control: the code panel is shown");
    tx.send(BackendEvent::QrCode {
        payload: "2@qc1665,deadbeef".to_owned(),
        valid_for: std::time::Duration::from_secs(20),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    {
        let session = app.session.live.as_ref().unwrap();
        assert!(
            matches!(session.status, crate::live::LinkStatus::CodeReady),
            "a QR rotation must not regress a held pair code out of CodeReady"
        );
        assert_eq!(
            session.pair_code.as_deref(),
            Some("12345678"),
            "the rotation leaves the held code in place"
        );
    }
    tx.send(BackendEvent::QrExpired).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(
        matches!(session.status, crate::live::LinkStatus::CodeReady),
        "the expiry must not fail a session whose pair code is still live"
    );
    assert!(app.session.pair_code_shown, "the code panel stays up after the expiry");
    assert_eq!(session.pair_code.as_deref(), Some("12345678"), "the held code survives the expiry");
}

/// The Error arm never clears a
/// held pair code, unlike TemporaryBan, Crashed and
/// Connected, so the QrCode guard then leaves the
/// session Failed with a fresh QR unpresentable until the
/// TTL sweep.
#[test]
pub(super) fn an_error_while_a_pair_code_is_held_does_not_block_the_next_qr_rotation() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.session.pair_mode = crate::state::PairMode::Code;
    app.session.pair_code_shown = true;
    app.session.live.as_mut().unwrap().status = crate::live::LinkStatus::WaitingQr;
    tx.send(BackendEvent::PairCode { code: "12345678".to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    {
        let session = app.session.live.as_ref().unwrap();
        assert!(
            matches!(session.status, crate::live::LinkStatus::CodeReady),
            "control: the landed pair code puts the session in CodeReady"
        );
        assert_eq!(
            session.pair_code.as_deref(),
            Some("12345678"),
            "control: the pair code is held"
        );
    }
    assert!(app.session.pair_code_shown, "control: the code panel is shown");
    tx.send(BackendEvent::Error { message: "Pairing code request failed: boom".to_owned() })
        .unwrap();
    drain_all(&mut app, &ctx);
    {
        let session = app.session.live.as_ref().unwrap();
        assert!(
            session.pair_code.is_none(),
            "the Error arm must clear the held pair code like its sibling arms"
        );
        assert!(
            session.pair_code_at.is_none(),
            "the Error arm must clear the held pair code stamp"
        );
    }
    tx.send(BackendEvent::QrCode {
        payload: "2@qc1665,deadbeef".to_owned(),
        valid_for: std::time::Duration::from_secs(20),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(session.qr.is_some(), "control: the fresh rotation is stored");
    assert!(
        matches!(session.status, crate::live::LinkStatus::WaitingQr),
        "the fresh rotation must restore the waiting state after the error"
    );
    assert!(
        matches!(app.connect_qr(), crate::live::ConnectQr::Live(_)),
        "the fresh QR must be presentable instead of staying blocked"
    );
}

/// The per-frame
/// pair-code TTL sweep is the expiry teardown, so after it
/// runs the status must no longer name the dead code's
/// state.
#[test]
pub(super) fn a_pair_code_ttl_expiry_does_not_leave_the_status_code_ready() {
    let (mut app, _tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.session.pair_mode = crate::state::PairMode::Code;
    app.session.pair_code_shown = true;
    {
        let session = app.session.live.as_mut().unwrap();
        session.status = crate::live::LinkStatus::CodeReady;
        session.pair_code = Some("12345678".to_owned());
        session.pair_code_at =
            Some(std::time::Instant::now() - std::time::Duration::from_secs(181));
    }
    app.poll_backend(&ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(session.pair_code.is_none(), "control: the sweep clears the held code");
    assert!(session.pair_code_at.is_none(), "control: the sweep clears the code stamp");
    assert!(!app.session.pair_code_shown, "control: the sweep resets the shown latch");
    assert!(
        !matches!(session.status, crate::live::LinkStatus::CodeReady),
        "the status must not stay CodeReady after the code it names expired"
    );
}

/// A crash
/// during a pair-code flow clears the QR and resets the
/// shown latch but, unlike the TemporaryBan arm,
/// never clears the held pair code, so the QrCode
/// guard (which requires pair_code.is_none()) refuses to
/// restore WaitingQr for the recovery rotation the Crashed
/// arm itself re-issues, and the stored QR is never painted
/// until the TTL sweep clears the dead code.
#[test]
pub(super) fn a_crash_during_a_pair_code_flow_does_not_block_the_recovery_qr() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    app.session.pair_mode = crate::state::PairMode::Code;
    app.session.pair_code_shown = true;
    app.session.live.as_mut().unwrap().status = crate::live::LinkStatus::WaitingQr;
    tx.send(BackendEvent::PairCode { code: "12345678".to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    {
        let session = app.session.live.as_ref().unwrap();
        assert!(
            matches!(session.status, crate::live::LinkStatus::CodeReady),
            "control: the landed pair code puts the session in CodeReady"
        );
        assert_eq!(
            session.pair_code.as_deref(),
            Some("12345678"),
            "control: the pair code is held"
        );
    }
    assert!(app.session.pair_code_shown, "control: the code panel is shown");
    tx.send(BackendEvent::Crashed { summary: "worker died".to_owned(), restarted: true }).unwrap();
    drain_all(&mut app, &ctx);
    {
        let session = app.session.live.as_ref().unwrap();
        assert!(
            matches!(session.status, crate::live::LinkStatus::Crashed(_)),
            "control: the crash lands as the crashed status"
        );
    }
    assert!(!app.session.pair_code_shown, "control: the crash resets the shown latch");
    let mut reissued = false;
    while let Ok(command) = cmd_rx.try_recv() {
        if matches!(command, BackendCommand::ConnectQr) {
            reissued = true;
        }
    }
    assert!(reissued, "control: the crash arm re-issues ConnectQr on a restart");
    tx.send(BackendEvent::QrCode {
        payload: "2@qc1665,recovery".to_owned(),
        valid_for: std::time::Duration::from_secs(20),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(session.qr.is_some(), "control: the recovery rotation is stored");
    assert!(
        matches!(session.status, crate::live::LinkStatus::WaitingQr),
        "the recovery rotation must restore the waiting state"
    );
    assert!(
        matches!(app.connect_qr(), crate::live::ConnectQr::Live(_)),
        "the recovery QR must be paintable"
    );
}

/// The
/// pair-code TTL sweep writes WaitingQr over any non-linked
/// status (its only guard is !is_linked(), not
/// status == CodeReady), so with a code held under
/// Crashed the sweep erases the crash state and its
/// summary instead of only tearing down the dead code.
#[test]
pub(super) fn a_pair_code_ttl_expiry_after_a_crash_keeps_the_crash_status() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.session.pair_mode = crate::state::PairMode::Code;
    app.session.pair_code_shown = true;
    {
        let session = app.session.live.as_mut().unwrap();
        session.status = crate::live::LinkStatus::CodeReady;
        session.pair_code = Some("12345678".to_owned());
        session.pair_code_at = Some(std::time::Instant::now());
    }
    tx.send(BackendEvent::Crashed { summary: "worker died".to_owned(), restarted: false }).unwrap();
    drain_all(&mut app, &ctx);
    {
        let session = app.session.live.as_ref().unwrap();
        assert!(
            matches!(session.status, crate::live::LinkStatus::Crashed(_)),
            "control: the crash lands as the crashed status"
        );
        assert!(
            session.pair_code.is_none(),
            "control: the crash arm clears the held code, like the ban arm"
        );
    }
    // Re-hold a code under the crash status directly: the
    // sweep's guard must hold for a code held under any
    // terminal status, not only for the crash arm's own
    // residue (which the crash fix above now clears).
    {
        let session = app.session.live.as_mut().unwrap();
        session.pair_code = Some("12345678".to_owned());
        session.pair_code_at = Some(std::time::Instant::now());
    }
    app.session.live.as_mut().unwrap().pair_code_at =
        Some(std::time::Instant::now() - std::time::Duration::from_secs(181));
    app.poll_backend(&ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(session.pair_code.is_none(), "control: the sweep clears the held code");
    assert!(session.pair_code_at.is_none(), "control: the sweep clears the code stamp");
    assert!(
        matches!(session.status, crate::live::LinkStatus::Crashed(_)),
        "the expiry of a dead code must not rewrite the crash state"
    );
}

/// The
/// QrCode guard keys on the pair_code_shown latch, which is
/// armed at click time before any code exists, so when a
/// connection loss lands while a pair-code request is still
/// outstanding (latch armed, no code held) the fresh QrCode
/// payload the reconnect delivers is stored but never
/// restores WaitingQr, and the TTL sweep cannot rescue the
/// session because it fires only on a held code.
#[test]
pub(super) fn a_qr_rotation_after_a_connection_loss_revives_a_session_whose_pair_code_request_is_outstanding(
) {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.session.pair_mode = crate::state::PairMode::Code;
    app.session.pair_code_shown = true;
    {
        let session = app.session.live.as_mut().unwrap();
        session.status = crate::live::LinkStatus::WaitingQr;
        session.pair_code = None;
        session.pair_code_at = None;
    }
    tx.send(BackendEvent::ConnectionLost { reason: "stream ended".to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    {
        let session = app.session.live.as_ref().unwrap();
        assert!(
            matches!(session.status, crate::live::LinkStatus::Lost(_)),
            "control: the loss lands as the lost status"
        );
        assert!(
            session.pair_code.is_none(),
            "control: no pair code ever landed for the outstanding request"
        );
    }
    assert!(app.session.pair_code_shown, "control: the loss leaves the shown latch armed");
    tx.send(BackendEvent::QrCode {
        payload: "ref,noise,identity,adv,1".to_owned(),
        valid_for: std::time::Duration::from_secs(60),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(session.qr.is_some(), "control: the fresh payload is stored");
    assert!(
        matches!(session.status, crate::live::LinkStatus::WaitingQr),
        "the fresh rotation must revive the session to the waiting state"
    );
    assert!(
        matches!(app.connect_qr(), crate::live::ConnectQr::Live(_)),
        "the stored QR must be paintable after the reconnect"
    );
}

/// QrExpired
/// kills an in-flight pair-code flow, because its arm
/// exempts only a code that already landed (CodeReady),
/// not the waiting panel the contract describes:
/// with the latch armed and no code held yet, the expiry
/// tears down the panel and fails the status, and the
/// PairCode that then lands is held invisibly.
#[test]
pub(super) fn a_qr_expiry_while_a_pair_code_is_still_coming_keeps_the_waiting_panel() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.session.pair_mode = crate::state::PairMode::Code;
    app.session.pair_code_shown = true;
    {
        let session = app.session.live.as_mut().unwrap();
        session.status = crate::live::LinkStatus::WaitingQr;
        session.pair_code = None;
        session.pair_code_at = None;
    }
    tx.send(BackendEvent::QrExpired).unwrap();
    drain_all(&mut app, &ctx);
    {
        let session = app.session.live.as_ref().unwrap();
        assert!(session.pair_code.is_none(), "control: no pair code has landed yet");
        assert!(
            matches!(session.status, crate::live::LinkStatus::WaitingQr),
            "a pairing code is still on screen; the expiry leaves the flow alone"
        );
    }
    assert!(app.session.pair_code_shown, "the waiting panel survives the expiry");
    tx.send(BackendEvent::PairCode { code: "12345678".to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    let session = app.session.live.as_ref().unwrap();
    assert!(
        matches!(session.status, crate::live::LinkStatus::CodeReady),
        "control: the landed pair code puts the session in CodeReady"
    );
    assert_eq!(session.pair_code.as_deref(), Some("12345678"), "control: the pair code is held");
    assert!(app.session.pair_code_shown, "the landed code lands on a panel that is still shown");
}


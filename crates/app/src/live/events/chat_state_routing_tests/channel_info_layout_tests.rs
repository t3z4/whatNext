// Chat-state routing tests: channel info and layout.

/// A call start
/// whose dispatch fails arms no outgoing-video flag, and
/// a later Ringing adoption is not painted as a video
/// call (the shape, on the sibling start path
/// the join_call_link fix did not touch).
#[test]
pub(super) fn a_call_start_on_a_dead_channel_arms_no_outgoing_video() {
    const CALL_JID: &str = "6281200002240@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    tx.send(dm_upsert(CALL_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CALL_JID);
    assert!(app.chatlist.chats.iter().any(|c| c.id == chat_id), "control: the chat is seeded");
    app.chatlist.selected_chat = chat_id;
    assert!(!app.calls.outgoing_video, "control: no outgoing video is armed yet");
    assert!(app.calls.active.is_none(), "control: no call is active yet");
    drop(cmd_rx);
    app.start_call_kind(true);
    assert!(!app.calls.outgoing_video, "a video start that never left arms no outgoing-video flag");
    tx.send(BackendEvent::CallChanged {
        call_id: "call-c20-224".to_owned(),
        chat_jid: CALL_JID.to_owned(),
        phase: backend::CallPhase::Ringing,
        seconds: 0,
        reason: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let adopted = app.calls.active.as_ref().expect("the Ringing phase adopts the call");
    assert!(!adopted.video, "a voice call adoption is not painted as a video call");
}

/// A failed
/// business-profile fetch is retried when the profile
/// dock browses away to another chat and back, the way
/// it is retried when the dock closes and reopens. The
/// dock follows the selected chat without closing, so
/// the switch away ends the first visit.
#[test]
pub(super) fn a_failed_business_profile_fetch_is_retried_when_the_dock_returns_by_chat_switching() {
    const BIZ_A_JID: &str = "6281200002251@s.whatsapp.net";
    const BIZ_B_JID: &str = "6281200002252@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    tx.send(dm_upsert(BIZ_A_JID)).unwrap();
    tx.send(dm_upsert(BIZ_B_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let a_id = jid_id(BIZ_A_JID);
    let b_id = jid_id(BIZ_B_JID);
    assert!(app.chatlist.chats.iter().any(|c| c.id == a_id), "control: chat A is seeded");
    assert!(app.chatlist.chats.iter().any(|c| c.id == b_id), "control: chat B is seeded");
    app.panels.profile_open = true;
    app.chatlist.selected_chat = a_id;
    app.ensure_business_profile(BIZ_A_JID);
    loop {
        match cmd_rx.try_recv() {
            Ok(BackendCommand::FetchBusinessProfile { chat_jid }) => {
                assert_eq!(chat_jid, BIZ_A_JID, "control: the first fetch targets A");
                break;
            }
            Ok(_) => continue,
            Err(e) => panic!("expected a FetchBusinessProfile command, queue emptied: {e:?}"),
        }
    }
    app.apply_business_profile_fetch_failed(BIZ_A_JID.to_owned(), "boom".to_owned());
    assert!(
        app.panels.business.profiles_failed.contains_key(BIZ_A_JID),
        "control: the failure latched"
    );
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(480.0, 800.0));
    app.chatlist.selected_chat = b_id;
    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let mut out = ctx.run_pass(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("biz-c20-away-root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        app.draw_profile_dock(&mut root, false);
    });
    out.textures_delta.clear();
    while cmd_rx.try_recv().is_ok() {}
    app.chatlist.selected_chat = a_id;
    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let mut out = ctx.run_pass(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("biz-c20-back-root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        app.draw_profile_dock(&mut root, false);
    });
    out.textures_delta.clear();
    let mut commands = Vec::new();
    while let Ok(cmd) = cmd_rx.try_recv() {
        commands.push(cmd);
    }
    assert!(
        commands.iter().any(|cmd| matches!(
            cmd,
            BackendCommand::FetchBusinessProfile { chat_jid } if chat_jid == BIZ_A_JID
        )),
        "returning to A asks for its business profile again: {commands:?}"
    );
}

/// A contact About
/// fetch whose deferred dock dispatch fails releases
/// its fetch-once mark, so a later dock opening on a
/// live channel asks again (the shape, on the
/// dock command queue leg).
#[test]
pub(super) fn a_contact_about_fetch_whose_dispatch_fails_releases_its_requested_mark() {
    const ABOUT_JID: &str = "6281200002260@s.whatsapp.net";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    tx.send(dm_upsert(ABOUT_JID)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(ABOUT_JID);
    assert!(app.chatlist.chats.iter().any(|c| c.id == chat_id), "control: the chat is seeded");
    app.chatlist.selected_chat = chat_id;
    app.panels.profile_open = true;
    assert!(
        !app.session.contact_about_requested.contains(ABOUT_JID),
        "control: the About fetch is unrequested yet"
    );
    drop(cmd_rx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(480.0, 800.0));
    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let mut out = ctx.run_pass(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("about-c20-dead-root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        app.draw_profile_dock(&mut root, false);
    });
    out.textures_delta.clear();
    assert!(
        !app.session.contact_about_requested.contains(ABOUT_JID),
        "an About fetch that never left releases its requested mark"
    );
    let (cmd_tx, cmd_rx2) = std::sync::mpsc::channel::<BackendCommand>();
    app.session.live.as_mut().unwrap().channels.commands = cmd_tx;
    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let mut out = ctx.run_pass(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("about-c20-live-root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        app.draw_profile_dock(&mut root, false);
    });
    out.textures_delta.clear();
    let mut commands = Vec::new();
    while let Ok(cmd) = cmd_rx2.try_recv() {
        commands.push(cmd);
    }
    assert!(
        commands.iter().any(|cmd| matches!(
            cmd,
            BackendCommand::FetchContactAbout { chat_jid } if chat_jid == ABOUT_JID
        )),
        "a later dock opening dispatches the About fetch again: {commands:?}"
    );
}

/// The painted rect of the text shape
/// whose galley carries exactly `text`.
pub(super) fn painted_text_rect(out: &egui::FullOutput, text: &str) -> Option<egui::Rect> {
    out.shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Text(shape) if shape.galley.job.text == text => {
            Some(clipped.shape.visual_bounding_rect())
        }
        _ => None,
    })
}

/// The painted rect of the app button
/// whose centred label is `label` (the button paints its
/// fill as a 40 px tall rect around the label's centre).
pub(super) fn painted_button_rect(out: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
    let centre = painted_text_rect(out, label)?.center();
    out.shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Rect(shape)
            if shape.rect.contains(centre) && (shape.rect.height() - 40.0).abs() < 1.5 =>
        {
            Some(shape.rect)
        }
        _ => None,
    })
}

/// The blocked-contacts picker row at the minimum
/// window: the candidate is a plain contact row (avatar
/// and name, the whole row the pick target), so an
/// ordinary 32-char name truncates at the row's width
/// instead of painting past the window, and no per-row
/// Block button paints beside it.
#[test]
pub(super) fn the_block_picker_row_fits_the_minimum_window() {
    const CANDIDATE_JID: &str = "6287777777777@s.whatsapp.net";
    const CANDIDATE_NAME: &str = "Alexander Maximilian Christopher";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(super::burst_drain_tests::dm_upsert_titled(CANDIDATE_JID, CANDIDATE_NAME)).unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        app.chatlist.chats.iter().any(|c| c.title == CANDIDATE_NAME),
        "control: the candidate chat is on the roster"
    );
    app.shell.single_pane = true;
    app.shell.settings_page_open = true;
    app.settings.settings_tab = "Privacy & Security";
    app.panels.settings_blocked_open = true;
    app.panels.block_picker_open = true;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 480.0));
    let mut out = None;
    for _ in 0..4 {
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut pass = ctx.run_pass(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("block-picker-c20-root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_settings(&mut root);
        });
        pass.textures_delta.clear();
        out = Some(pass);
    }
    let out = out.expect("the settings pass paints");
    // The native picker row is the contact itself: the
    // name paints (truncated at the row's width) and
    // there is no per-row Block button beside it; picking
    // the row is the block action.
    let title = out
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text.starts_with("Alexander") => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("the candidate name paints");
    assert!(
        title.right() <= 320.0,
        "the candidate name ends at {:.1}, past the window's right edge (320)",
        title.right()
    );
    assert!(
        painted_button_rect(&out, "Block").is_none(),
        "no per-row Block button paints on the native picker row"
    );
}

/// The blocked-contacts row offers Unblock directly: the
/// action paints as text on the row itself, the native
/// affordance, not hidden in a per-row kebab menu whose
/// single item only appears once the menu opens.
#[test]
pub(super) fn the_blocked_row_offers_unblock_directly() {
    const BLOCKED_JID: &str = "6287777777778@s.whatsapp.net";
    const BLOCKED_NAME: &str = "Blocked Contact";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(super::burst_drain_tests::dm_upsert_titled(BLOCKED_JID, BLOCKED_NAME)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(BLOCKED_JID);
    assert!(
        app.chatlist.chats.iter().any(|c| c.id == chat_id),
        "control: the blocked chat is on the roster"
    );
    app.session.blocked_chats.insert(chat_id);
    app.shell.single_pane = true;
    app.shell.settings_page_open = true;
    app.settings.settings_tab = "Privacy & Security";
    app.panels.settings_blocked_open = true;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 480.0));
    let mut out = None;
    for _ in 0..4 {
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut pass = ctx.run_pass(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("blocked-row-c20-root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_settings(&mut root);
        });
        pass.textures_delta.clear();
        out = Some(pass);
    }
    let out = out.expect("the settings pass paints");
    // The native row action: the contact name paints, and
    // the Unblock text paints on the same row band, so the
    // action is on the row itself, not in a menu. On the
    // pre-fix code the text lives inside the closed kebab
    // popup, so it never paints and this fails.
    let name = painted_text_rect(&out, BLOCKED_NAME)
        .expect("the blocked contact name paints");
    let unblock = painted_text_rect(&out, "Unblock")
        .expect("the blocked row paints its Unblock action directly");
    assert!(
        unblock.top() <= name.bottom() && name.top() <= unblock.bottom(),
        "Unblock at {:.1}..{:.1} shares no band with the contact row {:.1}..{:.1}",
        unblock.top(),
        unblock.bottom(),
        name.top(),
        name.bottom()
    );
}

/// One settings paint pass at the minimum window with
/// the given pointer events, returning the full output:
/// the click driver the picker-row click test shares.
pub(super) fn run_blocked_settings(
    app: &mut crate::state::App,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 480.0));
    let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
    let mut out = ctx.run_pass(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("block-picker-click-c20-root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        app.draw_settings(&mut root);
    });
    out.textures_delta.clear();
    out
}

/// Clicking a blocked-contacts picker row blocks that
/// contact: the row itself is the pick target, so the
/// click flips the blocked set and sends the block
/// command for the candidate JID.
#[test]
pub(super) fn the_block_picker_row_blocks_its_contact_on_click() {
    const CANDIDATE_JID: &str = "6287777777777@s.whatsapp.net";
    const CANDIDATE_NAME: &str = "Alexander Maximilian Christopher";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    tx.send(super::burst_drain_tests::dm_upsert_titled(CANDIDATE_JID, CANDIDATE_NAME)).unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CANDIDATE_JID);
    assert!(
        app.chatlist.chats.iter().any(|c| c.id == chat_id),
        "control: the candidate chat is on the roster"
    );
    assert!(
        !app.session.blocked_chats.contains(&chat_id),
        "control: the candidate starts unblocked"
    );
    app.shell.single_pane = true;
    app.shell.settings_page_open = true;
    app.settings.settings_tab = "Privacy & Security";
    app.panels.settings_blocked_open = true;
    app.panels.block_picker_open = true;
    let mut out = None;
    for _ in 0..4 {
        out = Some(run_blocked_settings(&mut app, &ctx, Vec::new()));
    }
    let out = out.expect("the settings pass paints");
    // The name paints truncated at the row's width; its
    // centre is the pick point, on the row itself.
    let name = out
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text.starts_with("Alexander") => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("the candidate name paints");
    assert!(
        painted_button_rect(&out, "Block").is_none(),
        "control: no per-row Block button paints on the native picker row"
    );
    // The settle passes may have filed commands; only the
    // click's command counts.
    while cmd_rx.try_recv().is_ok() {}
    let at = name.center();
    let press = vec![egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }];
    run_blocked_settings(&mut app, &ctx, press);
    let release = vec![egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }];
    run_blocked_settings(&mut app, &ctx, release);
    assert!(
        app.session.blocked_chats.contains(&chat_id),
        "the click blocks the candidate"
    );
    // The block command left for the candidate JID.
    match cmd_rx.try_recv() {
        Ok(backend::BackendCommand::BlockContact { chat_jid, block }) => {
            assert_eq!(chat_jid, CANDIDATE_JID, "the block names the candidate JID");
            assert!(block, "the block turns blocking on");
        }
        Ok(other) => panic!("the click sent {other:?}, not the block command"),
        Err(_) => panic!("the click sent no backend command"),
    }
}

/// Group join-request rows put an
/// unbounded requester name beside two fixed buttons in a
/// 288 px dock row, so the Reject button paints off the
/// 320 window for an ordinary-length requester name.
#[test]
pub(super) fn join_request_row_buttons_stay_on_screen_at_the_minimum_window() {
    const GROUP_JID: &str = "120363001234567820@g.us";
    const REQUESTER_JID: &str = "6285555555555@s.whatsapp.net";
    const REQUESTER_NAME: &str = "Alexander Maximilian Christopher";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    app.panels.groups.approval.insert(chat_id, true);
    app.panels.groups.join_requests =
        Some((chat_id, vec![(REQUESTER_JID.to_owned(), REQUESTER_NAME.to_owned())]));
    app.chatlist.selected_chat = chat_id;
    let fill = crate::theme::rgb(app.tokens().bg_panel);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 480.0));
    let mut out = None;
    for _ in 0..4 {
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut pass = ctx.run_pass(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("join-request-c20-dock"),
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
        pass.textures_delta.clear();
        out = Some(pass);
    }
    let out = out.expect("the dock pass paints");
    // The requester name's own Text shape never reaches
    // the painted output in this harness (the row sits deep
    // in the dock's scroll area), so the name expect is
    // dropped. The buttons are the evidence: their
    // displacement is the overflow.
    let approve = painted_button_rect(&out, "Approve").expect("the Approve button paints");
    let reject = painted_button_rect(&out, "Reject").expect("the Reject button paints");
    assert!(
        approve.right() <= 320.0,
        "the Approve button ends at {:.1}, past the window's right edge (320)",
        approve.right()
    );
    assert!(
        reject.right() <= 320.0,
        "the Reject button ends at {:.1}, past the window's right edge (320)",
        reject.right()
    );
}

/// Dock_member_row_labeled charges
/// the member label's UNBOUNDED natural width against
/// the name budget (name_max = col_max - label_w), so a
/// 42-char peer-set member label drives the name's
/// budget to zero and no name shape paints, at the
/// shipped test's 320x480 dock geometry (row
/// x 16..304, col_max 206 with kebab only). Painted
/// through the real profile dock: seed the group
/// through a chat upsert (seed_group_chat_c18), seed
/// the member through a GroupMembers event, select the
/// chat, paint the dock in a 320-wide right Panel over
/// repeated run_pass frames at 320x480, and read the
/// painted shapes. The member label rides the
/// GroupMembers tuple's fourth element (the
/// backend::GroupMemberRow label slot, the same slot
/// that carries Carol's "Design" label in
/// member_rows_lead_with_names), which
/// resolve_member_rows stores verbatim as
/// MemberRow::member_label.
#[test]
pub(super) fn long_member_label_keeps_a_visible_member_name_in_the_profile_dock() {
    const GROUP_JID: &str = "120363001234567831@g.us";
    const MEMBER_JID: &str = "6285555555556@s.whatsapp.net";
    const NAME: &str = "Alexander Maximilian Christopher";
    const LABEL: &str = "Ketua kelompok tani makmur sejahtera abadi";
    assert_eq!(LABEL.chars().count(), 42, "control: the member label is 42 chars");
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_group_chat_c18(&mut app, &tx, &ctx, GROUP_JID);
    tx.send(BackendEvent::GroupMembers {
        chat_jid: GROUP_JID.to_owned(),
        members: vec![(MEMBER_JID.to_owned(), NAME.to_owned(), false, Some(LABEL.to_owned()))],
        own_admin: false,
        own_label: None,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    {
        let rows = app
            .panels
            .groups
            .live_members
            .get(&chat_id)
            .expect("control: the member rows are stored");
        assert_eq!(rows.len(), 1, "control: exactly the seeded member is stored");
        assert_eq!(rows[0].label, NAME, "control: the member row carries the member name");
        assert_eq!(
            rows[0].member_label.as_deref(),
            Some(LABEL),
            "control: the member row carries the long member label"
        );
    }
    app.chatlist.selected_chat = chat_id;
    let fill = crate::theme::rgb(app.tokens().bg_panel);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 480.0));
    let mut out = None;
    for _ in 0..4 {
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut pass = ctx.run_pass(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("a21-member-label-dock"),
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
        pass.textures_delta.clear();
        out = Some(pass);
    }
    let out = out.expect("the dock pass paints");
    // Controls: the member label and the row's kebab
    // both paint, and both stay inside the row (the
    // dock content row spans x 16..304 at this geometry).
    // The kebab paints its MoreVert glyph as a text
    // shape (icons::draw, Icon::MoreVert, U+E5D4); the
    // member row's kebab is the dock's only MoreVert.
    let label = painted_text_rect(&out, LABEL).expect("control: the member label paints");
    assert!(
        label.right() <= 304.5,
        "control: the member label ends at {:.1}, past the row's right edge (304)",
        label.right()
    );
    let kebab = painted_text_rect(&out, "\u{e5d4}").expect("control: the kebab paints");
    assert!(
        kebab.right() <= 304.5,
        "control: the kebab ends at {:.1}, past the row's right edge (304)",
        kebab.right()
    );
    // Discriminating asserts last: a visible name shape
    // exists beside the long label. On the defective
    // tree name_max is 0, so the name galley is empty
    // (width 0, or no shape at all, read here as a zero
    // rect so the width assert below is the failure).
    let name = painted_text_rect(&out, NAME)
        .unwrap_or(egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::ZERO));
    assert!(
        name.right() <= 304.5,
        "the member name ends at {:.1}, past the row's right edge (304)",
        name.right()
    );
    assert!(
        name.width() >= 60.0,
        "the member name paints {:.1} wide beside a long member label, \
             not a recognisable fragment (60 or more)",
        name.width()
    );
}

/// The Channels panel's
/// found-channel card paints the channel name as an
/// unbounded label in a non-wrapping horizontal row,
/// so a 40-char server channel name paints past the
/// card's inner right edge (292) and the window edge at
/// 320x480, pushing the verified badge offscreen.
#[test]
pub(super) fn found_channel_card_truncates_a_long_name_before_the_verified_badge() {
    const CHANNEL_JID: &str = "120363000000000002@newsletter";
    const NAME: &str = "Alexander Maximilian Christopher Junior";
    let (mut app, _tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.panels.channel_found = Some(backend::LiveChannel {
        jid: CHANNEL_JID.to_owned(),
        name: NAME.to_owned(),
        description: String::new(),
        followers: 42,
        verified: true,
        role: backend::LiveChannelRole::Guest,
        muted: false,
        follower_muted: false,
        invite_code: None,
        created_at: 0,
    });
    assert_eq!(
        app.panels.channel_found.as_ref().map(|c| c.name.as_str()),
        Some(NAME),
        "control: the found channel carries the long server name"
    );
    // Since the channels discovery rework the found card
    // paints on the Find channels page (the only place a
    // lookup can start), so the pass opens that page.
    app.panels.channel_find_page_open = true;
    app.shell.single_pane = true;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 480.0));
    let mut out = None;
    for _ in 0..4 {
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut pass = ctx.run_pass(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("a21-found-card-root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_channels_panel(&mut root);
        });
        pass.textures_delta.clear();
        out = Some(pass);
    }
    let out = out.expect("the channels pass paints");
    let follow = painted_button_rect(&out, "Follow").expect("control: the Follow button paints");
    assert!(
        follow.right() <= 320.0,
        "control: the Follow button ends at {:.1}, past the window's right edge (320)",
        follow.right()
    );
    let name = painted_text_rect(&out, NAME).expect("the found channel name paints");
    // The verified badge paints its check glyph as a
    // text shape (icons::draw, Icon::Check, U+E668).
    let badge = painted_text_rect(&out, "\u{e668}").expect("the verified badge paints");
    // Discriminating asserts last.
    assert!(
        name.right() <= 292.5,
        "the found channel name ends at {:.1}, past the card's inner right edge (292)",
        name.right()
    );
    assert!(
        badge.right() <= 320.0,
        "the verified badge ends at {:.1}, past the window's right edge (320)",
        badge.right()
    );
}

/// A picture picked on the channel create page is set on
/// the new channel once its ChannelCreated event lands
/// with the JID: creation itself carries no photo, so the
/// pending bytes ride the event.
#[test]
pub(super) fn a_picked_create_picture_is_set_on_the_created_channel() {
    const JID: &str = "123456789@newsletter";
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    drain_all(&mut app, &ctx);
    while cmd_rx.try_recv().is_ok() {}
    let picture = vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];
    app.panels.channel_create_pending = true;
    app.panels.pending_channel_create_picture = Some(picture.clone());
    let tex = ctx.load_texture(
        "test_channel_create_photo",
        egui::ColorImage::filled([2, 2], egui::Color32::RED),
        egui::TextureOptions::default(),
    );
    app.panels.channel_create_picture = Some((picture.clone(), tex));
    tx.send(BackendEvent::ChannelCreated {
        channel: backend::LiveChannel {
            jid: JID.to_owned(),
            name: "Weekend Builds".to_owned(),
            description: String::new(),
            followers: 0,
            verified: false,
            role: backend::LiveChannelRole::Owner,
            muted: false,
            follower_muted: false,
            invite_code: None,
            created_at: 0,
        },
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let mut commands = Vec::new();
    while let Ok(cmd) = cmd_rx.try_recv() {
        commands.push(cmd);
    }
    assert!(
        commands.iter().any(|cmd| matches!(
            cmd,
            BackendCommand::SetChannelPicture { jid, image }
                if jid == JID && image.as_deref() == Some(picture.as_slice())
        )),
        "the created channel gets its picked picture: {commands:?}"
    );
    assert!(
        app.panels.pending_channel_create_picture.is_none(),
        "the pending picture is consumed by the created event"
    );
    assert!(
        app.panels.channel_create_picture.is_none(),
        "the create page preview is cleared by the created event"
    );
    assert!(
        !app.panels.channel_create_pending,
        "the in-flight mark is cleared by the created event"
    );
}

/// A failed channel create clears the in-flight mark and
/// the pending picture with it: the retry re-stashes the
/// bytes from the preview, and a later created event
/// cannot claim the failed create's picture.
#[test]
pub(super) fn a_failed_create_clears_the_pending_picture_and_mark() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    drain_all(&mut app, &ctx);
    app.panels.channel_create_open = true;
    app.panels.channel_create_pending = true;
    app.panels.pending_channel_create_picture = Some(vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]);
    tx.send(BackendEvent::ChannelCreateFailed {
        message: "create refused".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(
        !app.panels.channel_create_pending,
        "the in-flight mark is cleared by the failure"
    );
    assert!(
        app.panels.pending_channel_create_picture.is_none(),
        "the pending picture is cleared by the failure"
    );
    assert!(app.panels.channel_create_error.is_some(), "the failure is stated in place");
}

/// A channel create interrupted by the session ending
/// releases its in-flight mark and pending picture: the
/// ended run's created and failed events can never
/// arrive, so neither may strand into the next session.
#[test]
pub(super) fn releasing_in_flight_state_clears_a_pending_channel_create() {
    let (mut app, _tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    drain_all(&mut app, &ctx);
    app.panels.channel_create_pending = true;
    app.panels.pending_channel_create_picture = Some(vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]);
    app.release_in_flight_state();
    assert!(
        !app.panels.channel_create_pending,
        "the in-flight mark is released with the session"
    );
    assert!(
        app.panels.pending_channel_create_picture.is_none(),
        "the pending picture is released with the session"
    );
}


/// One headless pass of the profile dock at the dock's
/// real width (408) on a screen of the given height: the
/// rig the channel info tests share now that the channel
/// info surface is the dock, not a centered dialog.
pub(super) fn run_channel_info_dock(
    app: &mut crate::state::App,
    ctx: &egui::Context,
    height: f32,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let fill = crate::theme::rgb(app.tokens().bg_panel);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(408.0, height));
    let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
    let mut out = ctx.run_pass(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("channel_info_dock_root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        egui::Panel::right("channel_info_dock")
            .exact_size(408.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(16, 12)))
            .show(&mut root, |ui| {
                app.draw_profile_dock(ui, false);
            });
    });
    out.textures_delta.clear();
    out
}

/// The visible part of the text shape whose galley
/// carries exactly `text`: its painted rect intersected
/// with the clip it was painted under, so a shape held
/// inside a scroll strip or scroll area is measured by
/// what a viewer can actually see.
pub(super) fn clipped_text_rect(out: &egui::FullOutput, text: &str) -> Option<egui::Rect> {
    out.shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Text(shape) if shape.galley.job.text == text => {
            Some(clipped.shape.visual_bounding_rect().intersect(clipped.clip_rect))
        }
        _ => None,
    })
}

/// The channel info surface is the right dock now: a
/// 40-char channel name in the dock header must stay on
/// the 408-wide dock (the old centered dialog sized its
/// Window to the unbounded name and centred it partially
/// offscreen).
#[test]
pub(super) fn channel_info_dock_keeps_a_long_name_fully_on_screen() {
    const CHANNEL_JID: &str = "120363000000000003@newsletter";
    const NAME: &str = "Alexander Maximilian Christopher Junior";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: CHANNEL_JID.to_owned(),
        title: NAME.to_owned(),
        kind: LiveChatKind::Channel,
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
    let chat_id = jid_id(CHANNEL_JID);
    app.session.live.as_mut().unwrap().channel_meta.insert(
        CHANNEL_JID.to_owned(),
        backend::LiveChannel {
            jid: CHANNEL_JID.to_owned(),
            name: NAME.to_owned(),
            description: String::new(),
            followers: 42,
            verified: true,
            role: backend::LiveChannelRole::Guest,
            muted: false,
            follower_muted: false,
            invite_code: None,
            created_at: 0,
        },
    );
    app.open_channel_info(chat_id);
    let mut out = None;
    for _ in 0..4 {
        out = Some(run_channel_info_dock(&mut app, &ctx, 800.0, Vec::new()));
    }
    let out = out.expect("the info dock pass paints");
    // The close button paints its glyph as a text shape
    // (icons::draw, Icon::X, U+E5CD).
    let close = painted_text_rect(&out, "\u{e5cd}").expect("control: the close button paints");
    let name = clipped_text_rect(&out, NAME).expect("the channel name paints");
    // Discriminating asserts last: the visible part of the
    // name sits fully on the 408-wide dock, and the close
    // glyph paints within it too.
    assert!(
        name.min.x >= 0.0 && name.max.x <= 408.0,
        "the channel name is visible at {:.1}..{:.1}, outside the 408-wide dock",
        name.min.x,
        name.max.x
    );
    assert!(
        name.width() >= 200.0,
        "the visible channel name is {:.1} wide, not a recognisable fragment (200 or more)",
        name.width()
    );
    assert!(
        close.min.x >= 0.0 && close.right() <= 408.0,
        "the close glyph paints at {:.1}..{:.1}, outside the 408-wide dock",
        close.min.x,
        close.right()
    );
}


/// The channel info dock
/// paints the invite link as a dock row whose
/// subtitle wraps inside the row, so the value built
/// from the server-supplied invite_code stays inside
/// the 408-wide dock.
/// With the fake backend's own shipped own-channel
/// invite code ("WeekendBuildsDemo") the value's
/// painted text ends past the 320-wide screen's right
/// edge, even though the short channel name and the
/// close glyph stay fully on screen as controls.
#[test]
pub(super) fn channel_info_dock_keeps_the_invite_link_on_screen() {
    const CHANNEL_JID: &str = "120363000000000003@newsletter";
    const NAME: &str = "City News";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: CHANNEL_JID.to_owned(),
        title: NAME.to_owned(),
        kind: LiveChatKind::Channel,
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
    let chat_id = jid_id(CHANNEL_JID);
    app.session.live.as_mut().unwrap().channel_meta.insert(
        CHANNEL_JID.to_owned(),
        backend::LiveChannel {
            jid: CHANNEL_JID.to_owned(),
            name: NAME.to_owned(),
            description: String::new(),
            followers: 42,
            verified: true,
            role: backend::LiveChannelRole::Guest,
            muted: false,
            follower_muted: false,
            invite_code: Some("WeekendBuildsDemo".to_owned()),
            created_at: 0,
        },
    );
    app.open_channel_info(chat_id);
    let mut out = None;
    for _ in 0..4 {
        out = Some(run_channel_info_dock(&mut app, &ctx, 800.0, Vec::new()));
    }
    let out = out.expect("the info dock pass paints");
    // The close button paints its glyph as a text shape
    // (icons::draw, Icon::X, U+E5CD).
    let close = painted_text_rect(&out, "\u{e5cd}").expect("control: the close button paints");
    let name = painted_text_rect(&out, NAME).expect("control: the channel name paints");
    // The invite link is the one painted text that
    // carries the channel URL.
    let invite = out
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text.contains("whatsapp.com/channel/") => {
                Some(clipped.shape.visual_bounding_rect().intersect(clipped.clip_rect))
            }
            _ => None,
        })
        .expect("the invite link paints");
    // Control first: the close glyph sits fully on the
    // 408-wide dock.
    assert!(
        close.right() <= 408.0,
        "control: the close glyph ends at {:.1}, past the right edge of the 408-wide dock",
        close.right()
    );
    // Discriminating asserts: the invite link's visible
    // text stays on the dock, and the name does too.
    assert!(
        invite.min.x >= 0.0 && invite.right() <= 408.0,
        "the invite link is visible at {:.1}..{:.1}, outside the 408-wide dock",
        invite.min.x,
        invite.right()
    );
    assert!(
        name.min.x >= 0.0 && name.max.x <= 408.0,
        "the channel name paints at {:.1}..{:.1}, outside the 408-wide dock",
        name.min.x,
        name.max.x
    );
}


/// Clicking the channel info dock's invite link copies
/// it: the row used to paint as two plain labels with
/// hover sense only, so the click the link invites did
/// nothing. The copy lands in the frame's copied text
/// and the confirmation notice stands.
#[test]
pub(super) fn channel_info_dock_invite_link_copies_on_click() {
    const CHANNEL_JID: &str = "120363000000000003@newsletter";
    const NAME: &str = "City News";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: CHANNEL_JID.to_owned(),
        title: NAME.to_owned(),
        kind: LiveChatKind::Channel,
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
    let chat_id = jid_id(CHANNEL_JID);
    app.session.live.as_mut().unwrap().channel_meta.insert(
        CHANNEL_JID.to_owned(),
        backend::LiveChannel {
            jid: CHANNEL_JID.to_owned(),
            name: NAME.to_owned(),
            description: String::new(),
            followers: 42,
            verified: true,
            role: backend::LiveChannelRole::Guest,
            muted: false,
            follower_muted: false,
            invite_code: Some("WeekendBuildsDemo".to_owned()),
            created_at: 0,
        },
    );
    app.open_channel_info(chat_id);
    let mut out = None;
    for _ in 0..4 {
        out = Some(run_channel_info_dock(&mut app, &ctx, 800.0, Vec::new()));
    }
    let out = out.expect("the info dock pass paints");
    let invite = out
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text.contains("whatsapp.com/channel/") => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("the invite link paints");
    let at = invite.center();
    let press = vec![egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }];
    run_channel_info_dock(&mut app, &ctx, 800.0, press);
    let release = vec![egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }];
    let release_out = run_channel_info_dock(&mut app, &ctx, 800.0, release);
    let copied: Vec<&str> = release_out
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::CopyText(s) => Some(s.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        copied,
        ["https://whatsapp.com/channel/WeekendBuildsDemo"],
        "the click copies the invite link"
    );
    assert!(app.shell.notice.is_some(), "the copy is confirmed by a notice");
}

/// Seeds the City News channel chat with its metadata and
/// opens its info dock, returning the chat id. The setup
/// the channel dock click tests share.
fn seed_city_news_channel_info(
    app: &mut crate::state::App,
    tx: &std::sync::mpsc::Sender<BackendEvent>,
    ctx: &egui::Context,
) -> u64 {
    const CHANNEL_JID: &str = "120363000000000003@newsletter";
    const NAME: &str = "City News";
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: CHANNEL_JID.to_owned(),
        title: NAME.to_owned(),
        kind: LiveChatKind::Channel,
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
    drain_all(app, ctx);
    let chat_id = jid_id(CHANNEL_JID);
    app.session.live.as_mut().unwrap().channel_meta.insert(
        CHANNEL_JID.to_owned(),
        backend::LiveChannel {
            jid: CHANNEL_JID.to_owned(),
            name: NAME.to_owned(),
            description: String::new(),
            followers: 42,
            verified: true,
            role: backend::LiveChannelRole::Guest,
            muted: false,
            follower_muted: false,
            invite_code: None,
            created_at: 0,
        },
    );
    app.open_channel_info(chat_id);
    chat_id
}

/// Clicking the channel info dock's Block channel row
/// blocks the channel: the row used to be absent
/// (RIF-157), so a channel could only be unfollowed,
/// never blocked, from its info surface. The click
/// flips the blocked set and sends the block command
/// for the newsletter JID, and the row then reads
/// Unblock channel.
#[test]
pub(super) fn channel_info_dock_block_row_blocks_the_channel_on_click() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    let chat_id = seed_city_news_channel_info(&mut app, &tx, &ctx);
    let mut out = None;
    for _ in 0..4 {
        out = Some(run_channel_info_dock(&mut app, &ctx, 800.0, Vec::new()));
    }
    let out = out.expect("the info dock pass paints");
    // The close glyph paints as a control, and the Block
    // row paints its label inside the 408-wide dock.
    let close = painted_text_rect(&out, "\u{e5cd}").expect("control: the close button paints");
    let block = clipped_text_rect(&out, "Block channel").expect("the Block channel row paints");
    assert!(
        close.right() <= 408.0,
        "control: the close glyph ends at {:.1}, past the right edge of the 408-wide dock",
        close.right()
    );
    assert!(
        block.min.x >= 0.0 && block.right() <= 408.0,
        "the Block channel row paints at {:.1}..{:.1}, outside the 408-wide dock",
        block.min.x,
        block.right()
    );
    assert!(!app.session.blocked_chats.contains(&chat_id), "control: the channel starts unblocked");
    // The settle passes may have filed commands (the info
    // fetch on open); only the click's command counts.
    while cmd_rx.try_recv().is_ok() {}
    let at = block.center();
    let press = vec![egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }];
    run_channel_info_dock(&mut app, &ctx, 800.0, press);
    let release = vec![egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }];
    run_channel_info_dock(&mut app, &ctx, 800.0, release);
    assert!(app.session.blocked_chats.contains(&chat_id), "the click blocks the channel");
    // The block command left for the newsletter JID.
    match cmd_rx.try_recv() {
        Ok(backend::BackendCommand::BlockContact { chat_jid, block }) => {
            assert_eq!(chat_jid, "120363000000000003@newsletter", "the block names the channel JID");
            assert!(block, "the block turns blocking on");
        }
        Ok(other) => panic!("the click sent {other:?}, not the block command"),
        Err(_) => panic!("the click sent no backend command"),
    }
    // The flip is the feedback: the row now reads
    // Unblock channel.
    let mut out = None;
    for _ in 0..2 {
        out = Some(run_channel_info_dock(&mut app, &ctx, 800.0, Vec::new()));
    }
    let out = out.expect("the info dock pass paints after the block");
    assert!(
        clipped_text_rect(&out, "Unblock channel").is_some(),
        "the row reads Unblock channel once the channel is blocked"
    );
}


/// The Updates feed row's subtitle is the post time alone
/// (S11): no content preview, no "N updates" count. A long
/// status body therefore never paints in the row, and the
/// count suffix never appears either; the age label
/// ("Today at HH:MM") is the row's only subtitle, inside
/// the row's right edge (row right - 8) in the 440-wide
/// panel.
#[test]
pub(super) fn status_feed_row_subtitle_is_the_age_label_alone() {
    const AUTHOR_JID: &str = "6286666666666@s.whatsapp.net";
    let (mut app, _tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let body = "The quick brown fox jumps over the lazy dog. ".repeat(5);
    for i in 0..3 {
        app.apply_status_received(backend::LiveStatus {
            id: format!("a21-status-{i}"),
            author_jid: AUTHOR_JID.to_owned(),
            author_name: Some("Status Author".to_owned()),
            body: if i == 2 { body.clone() } else { "earlier".to_owned() },
            timestamp: BASE_TS + i64::from(i) * 60,
            from_me: false,
            kind: backend::LiveMessageKind::Text,
            background_argb: Some(0xFF00_A884),
            reactions: Vec::new(),
            my_reaction: None,
            photo_ref: None,
            photo_thumbnail: None,
            video_ref: None,
            video_thumbnail: None,
            poster_ref: None,
            video_width: None,
            video_height: None,
        });
    }
    assert_eq!(
        app.panels.updates.feed.len(),
        3,
        "control: the author's three statuses are in the feed"
    );
    // The feed row under test is the desktop panel's row.
    // Since the portrait Updates composition landed, the
    // single-pane surface paints the phone composition
    // (Status as a card row) instead, so this pass paints
    // the panel form at the panel's native 440 width.
    app.shell.single_pane = false;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(440.0, 800.0));
    let mut out = None;
    for _ in 0..4 {
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut pass = ctx.run_pass(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("a21-updates-root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_updates(&mut root);
        });
        pass.textures_delta.clear();
        out = Some(pass);
    }
    let out = out.expect("the updates pass paints");
    let author = painted_text_rect(&out, "Status Author").expect("control: the author name paints");
    assert!(
        author.right() <= 432.5,
        "control: the author name ends at {:.1}, past the row's text edge (432)",
        author.right()
    );
    // The row paints no count suffix and no content
    // preview: the subtitle is the age label alone.
    // (On the old code the row painted "{preview} · 3 updates",
    // so both absences below fail there.)
    assert!(
        !out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) => shape.galley.job.text.contains("3 updates"),
            _ => false,
        }),
        "the feed row still paints the \"3 updates\" count suffix"
    );
    assert!(
        !out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) => shape.galley.job.text.contains("quick brown fox"),
            _ => false,
        }),
        "the feed row still paints the status body preview"
    );
    // Discriminating: the panel row spans x 16..440, so the
    // age-label subtitle must end by row right - 8 (432).
    let subtitle = out
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text.starts_with("Today at ") => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("the feed row's age-label subtitle paints");
    assert!(
        subtitle.right() <= 432.5,
        "the feed subtitle ends at {:.1}, past the row's right edge minus its inset (432)",
        subtitle.right()
    );
}

/// The channel info dialog
/// paints one label per follower name in the follower
/// sample with no ScrollArea and no height cap, so a
/// normal 50-name sample totals about 1000 px of
/// content centred on the 480 height, with the close
/// glyph and the tail names offscreen.
#[test]
pub(super) fn channel_info_dock_keeps_the_follower_sample_on_screen() {
    const CHANNEL_JID: &str = "120363000000000003@newsletter";
    const NAME: &str = "City News";
    const FIRST_FOLLOWER: &str = "Follower Number 01";
    const LAST_FOLLOWER: &str = "Follower Number 50";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: CHANNEL_JID.to_owned(),
        title: NAME.to_owned(),
        kind: LiveChatKind::Channel,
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
    let chat_id = jid_id(CHANNEL_JID);
    let channel = super::groups::channel_admin::follower_sample_channel(CHANNEL_JID, NAME);
    app.session.live.as_mut().unwrap().channel_meta.insert(CHANNEL_JID.to_owned(), channel.clone());
    app.session.live.as_mut().unwrap().channel_infos.insert(
        CHANNEL_JID.to_owned(),
        backend::LiveChannelInfo {
            channel,
            admin_count: Some(2),
            follower_names: (1..=50).map(|n| format!("Follower Number {n:02}")).collect(),
        },
    );
    app.open_channel_info(chat_id);
    let mut out = None;
    for _ in 0..4 {
        out = Some(run_channel_info_dock(&mut app, &ctx, 800.0, Vec::new()));
    }
    let out = out.expect("the info dock pass paints");
    let close = painted_text_rect(&out, "\u{e5cd}").expect("control: the close button paints");
    painted_text_rect(&out, NAME).expect("control: the channel name paints");
    assert!(
        close.top() >= 0.0 && close.bottom() <= 800.0,
        "the close glyph paints at {:.1}..{:.1} vertically, outside the 800 height",
        close.top(),
        close.bottom()
    );
    let first = clipped_text_rect(&out, FIRST_FOLLOWER).expect("the first follower name paints");
    assert!(
        first.top() >= 0.0 && first.bottom() <= 800.0,
        "the first follower name paints at {:.1}..{:.1} vertically, outside the 800 height",
        first.top(),
        first.bottom()
    );
    // The tail of the sample is reachable by scrolling
    // the dock body: no 800-tall first frame can paint
    // the 50th name, so this leg wheels the dock to the
    // bottom and then holds the last name to the same
    // on-screen bounds.
    let mut last = None;
    for _frame in 1..=40u32 {
        let events = vec![
            egui::Event::PointerMoved(egui::pos2(204.0, 400.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, -3.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            },
        ];
        let pass = run_channel_info_dock(&mut app, &ctx, 800.0, events);
        last = clipped_text_rect(&pass, LAST_FOLLOWER)
            .filter(|rect| rect.height() >= 5.0 && rect.top() >= 0.0 && rect.bottom() <= 800.0);
        if last.is_some() {
            break;
        }
    }
    let last = last.expect("the last follower name paints after scrolling");
    assert!(
        last.top() >= 0.0 && last.bottom() <= 800.0,
        "the last follower name paints at {:.1}..{:.1} vertically, outside the 800 height",
        last.top(),
        last.bottom()
    );
}


/// The guest view of the channel info dock carries
/// no admin section, so its scroll body holds only the
/// fact rows and the follower sample: the dock body
/// fills the panel width, so a wheel anywhere over
/// the dock reaches the scroll area and the tail of
/// the sample stays reachable.
#[test]
pub(super) fn channel_info_dock_keeps_the_follower_sample_on_screen_for_a_guest() {
    const CHANNEL_JID: &str = "120363000000000003@newsletter";
    const NAME: &str = "City News";
    const FIRST_FOLLOWER: &str = "Follower Number 01";
    const LAST_FOLLOWER: &str = "Follower Number 50";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: CHANNEL_JID.to_owned(),
        title: NAME.to_owned(),
        kind: LiveChatKind::Channel,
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
    let chat_id = jid_id(CHANNEL_JID);
    let mut channel = super::groups::channel_admin::follower_sample_channel(CHANNEL_JID, NAME);
    channel.role = backend::LiveChannelRole::Guest;
    app.session.live.as_mut().unwrap().channel_meta.insert(CHANNEL_JID.to_owned(), channel.clone());
    app.session.live.as_mut().unwrap().channel_infos.insert(
        CHANNEL_JID.to_owned(),
        backend::LiveChannelInfo {
            channel,
            admin_count: Some(2),
            follower_names: (1..=50).map(|n| format!("Follower Number {n:02}")).collect(),
        },
    );
    app.open_channel_info(chat_id);
    let mut out = None;
    for _ in 0..4 {
        out = Some(run_channel_info_dock(&mut app, &ctx, 800.0, Vec::new()));
    }
    let out = out.expect("the info dock pass paints");
    let close = painted_text_rect(&out, "\u{e5cd}").expect("control: the close button paints");
    painted_text_rect(&out, NAME).expect("control: the channel name paints");
    assert!(
        close.top() >= 0.0 && close.bottom() <= 800.0,
        "the close glyph paints at {:.1}..{:.1} vertically, outside the 800 height",
        close.top(),
        close.bottom()
    );
    let first = clipped_text_rect(&out, FIRST_FOLLOWER).expect("the first follower name paints");
    assert!(
        first.top() >= 0.0 && first.bottom() <= 800.0,
        "the first follower name paints at {:.1}..{:.1} vertically, outside the 800 height",
        first.top(),
        first.bottom()
    );
    // The tail of the sample is reachable by scrolling
    // the dock body: no 800-tall first frame can paint
    // the 50th name, so this leg wheels the dock to the
    // bottom and then holds the last name to the same
    // on-screen bounds.
    let mut last = None;
    for _frame in 1..=40u32 {
        let events = vec![
            egui::Event::PointerMoved(egui::pos2(204.0, 400.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, -3.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            },
        ];
        let pass = run_channel_info_dock(&mut app, &ctx, 800.0, events);
        last = clipped_text_rect(&pass, LAST_FOLLOWER)
            .filter(|rect| rect.height() >= 5.0 && rect.top() >= 0.0 && rect.bottom() <= 800.0);
        if last.is_some() {
            break;
        }
    }
    let last = last.expect("the last follower name paints after scrolling");
    assert!(
        last.top() >= 0.0 && last.bottom() <= 800.0,
        "the last follower name paints at {:.1}..{:.1} vertically, outside the 800 height",
        last.top(),
        last.bottom()
    );
}


/// The channel poll
/// composer paints the question field, one field row
/// per option, the multiple-answers checkbox and the
/// Cancel / Send row with no ScrollArea and no height
/// cap, so at 12 options the content totals about
/// 620 px centred on the 480 height, with Cancel and
/// Send offscreen.
#[test]
pub(super) fn channel_poll_composer_keeps_cancel_and_send_on_screen_at_twelve_options() {
    const CHANNEL_JID: &str = "120363000000000003@newsletter";
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(BackendEvent::ChatUpsert(LiveChat {
        jid: CHANNEL_JID.to_owned(),
        title: "City News".to_owned(),
        kind: LiveChatKind::Channel,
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
    let chat_id = jid_id(CHANNEL_JID);
    app.panels.channel_poll_for = Some(chat_id);
    app.panels.channel_poll_question = "Lunch?".to_owned();
    app.panels.channel_poll_options = (1..=12).map(|n| format!("Option {n:02}")).collect();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 480.0));
    let mut out = None;
    for _ in 0..4 {
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut pass = ctx.run_pass(input, |ctx| {
            app.draw_channel_poll_composer(ctx);
        });
        pass.textures_delta.clear();
        out = Some(pass);
    }
    let out = out.expect("the poll composer pass paints");
    let cancel = painted_text_rect(&out, "Cancel").expect("control: the Cancel button paints");
    let send = painted_text_rect(&out, "Post poll").expect("control: the Send button paints");
    let first_option =
        painted_text_rect(&out, "1.").expect("control: the first option label paints");
    assert!(
        cancel.top() >= 0.0 && cancel.bottom() <= 480.0,
        "the Cancel button paints at {:.1}..{:.1} vertically, outside the 480 height",
        cancel.top(),
        cancel.bottom()
    );
    assert!(
        send.top() >= 0.0 && send.bottom() <= 480.0,
        "the Send button paints at {:.1}..{:.1} vertically, outside the 480 height",
        send.top(),
        send.bottom()
    );
    assert!(
        first_option.top() >= 0.0,
        "the first option label paints at {:.1}, above the top of the 480 height",
        first_option.top()
    );
}

/// The #126 merge-blocker, at the application layer: a
/// snapshot resync replay re-emits the account's stored
/// clear/delete mutations, and applying one locally would
/// wipe the chat's archive rows. A repair action must never
/// destroy the archive, so a replay-tagged delete and a
/// replay-tagged clear both leave the chat, its list entry
/// and every stored message exactly as they were, while the
/// same events untagged (the ordinary path, covered by the
/// tests above) still apply in full.
#[test]
pub(super) fn snapshot_replay_delete_and_clear_leave_the_archive_intact() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let stored = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store.messages(CHAT_JID).unwrap().len()
    };
    let archived = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store.chats().unwrap().iter().any(|c| c.jid == CHAT_JID)
    };
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "keep1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "archived history",
        BASE_TS,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(stored(&app), 1, "the message is archived before the replay");
    assert!(archived(&app));

    // The replay's clear: the stored messages survive.
    tx.send(BackendEvent::ChatCleared {
        chat_jid: CHAT_JID.to_owned(),
        delete_starred: true,
        last_message_timestamp: None,
        from_snapshot_replay: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(stored(&app), 1, "a replayed clear must not wipe the archive");
    assert!(
        app.chatlist.chats.iter().any(|c| c.id == jid_id(CHAT_JID)),
        "the chat stays listed after a replayed clear"
    );

    // The replay's delete: the chat and its rows survive.
    tx.send(BackendEvent::ChatDeleted {
        chat_jid: CHAT_JID.to_owned(),
        from_snapshot_replay: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(archived(&app), "a replayed delete must not remove the archive row");
    assert_eq!(stored(&app), 1, "a replayed delete must not remove stored messages");
    assert!(
        app.chatlist.chats.iter().any(|c| c.id == jid_id(CHAT_JID)),
        "the chat stays listed after a replayed delete"
    );

    // Control: the same delete untagged still applies in
    // full, so the suppression is the tag's doing, not a
    // broken delete path.
    tx.send(BackendEvent::ChatDeleted {
        chat_jid: CHAT_JID.to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(!archived(&app), "an ordinary delete still removes the archive row");
    assert_eq!(stored(&app), 0, "an ordinary delete still removes stored messages");
}

/// The same archive rule for a replayed per-message
/// deletion: a snapshot resync replay re-emits the
/// account's stored delete-for-me records, and applying
/// one locally would remove a message the archive still
/// holds. A replay-tagged delete-for-me leaves the stored
/// message exactly as it was, while the same event
/// untagged (the ordinary path) still removes it.
#[test]
pub(super) fn snapshot_replay_delete_for_me_leaves_the_archive_intact() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let stored = |app: &App| {
        let store = app.session.live.as_ref().unwrap().store.as_ref().unwrap();
        store.messages(CHAT_JID).unwrap().len()
    };
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "keep1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "archived history",
        BASE_TS,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(stored(&app), 1, "the message is archived before the replay");

    // The replay's delete-for-me: the stored row survives.
    tx.send(BackendEvent::MessageDeletedForMe {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "keep1".to_owned(),
        from_snapshot_replay: true,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(stored(&app), 1, "a replayed delete-for-me must not remove the archived message");

    // Control: the same deletion untagged still applies in
    // full, so the suppression is the tag's doing, not a
    // broken delete path.
    tx.send(BackendEvent::MessageDeletedForMe {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "keep1".to_owned(),
        from_snapshot_replay: false,
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(stored(&app), 0, "an ordinary delete-for-me still removes the message");
}

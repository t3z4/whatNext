use super::calls_favorites::favorite_chats;
use super::{
    call_back_icon, call_log_source, call_search_matches, day_time_line, format_duration_label,
    group_calls, missed_date_label, picker_call_actions, picker_targets, relative_day,
};
use crate::state::{App, Args};
use core::model::{CallDirection, CallEntry, CallKind, ChatKind};

fn entry(
    id: u64,
    chat_id: u64,
    direction: CallDirection,
    missed: bool,
    timestamp: i64,
) -> CallEntry {
    CallEntry { id, chat_id, kind: CallKind::Voice, direction, missed, duration_secs: 0, timestamp }
}

#[test]
fn durations_read_like_the_reference() {
    assert_eq!(format_duration_label(131), "2 min 11 s");
    assert_eq!(format_duration_label(45), "45 s");
    assert_eq!(format_duration_label(367), "6 min 7 s");
    assert_eq!(format_duration_label(120), "2 min");
    assert_eq!(format_duration_label(3900), "1 h 5 min");
    assert_eq!(format_duration_label(0), "0 s");
}

#[test]
fn epoch_day_states_its_date() {
    // Local midnight on 1970-01-01 is far outside the past
    // week, so the row states the calendar date instead of
    // a weekday that could mean any week. The raw epoch
    // instant is still 1969-12-31 west of UTC, so the test
    // names the local wall time instead.
    assert_eq!(relative_day(crate::live::unix_from_local_wall(0)), "01/01/1970");
}

#[test]
fn relative_days_name_today_yesterday_and_weekdays() {
    // The relative days are decided by the day distance,
    // not by matching the day formatter's words: today and
    // yesterday get their labels, older days their weekday.
    let now = crate::state::now_unix() as i64;
    // Noon on the local wall grid: a fixed 86_400-second
    // step back crosses the wrong day on DST days, and the
    // raw epoch is the previous day west of UTC.
    let today_wall = crate::live::local_day(now) * 86_400 + 43_200;
    let today = relative_day(crate::live::unix_from_local_wall(today_wall));
    let yesterday = relative_day(crate::live::unix_from_local_wall(today_wall - 86_400));
    let epoch = relative_day(crate::live::unix_from_local_wall(0));
    assert_eq!(today, "Today");
    assert_eq!(yesterday, "Yesterday");
    assert_eq!(epoch, "01/01/1970", "days past the week state their date");
}

#[test]
fn day_time_line_reads_like_the_reference_log() {
    // Local midnight on 1970-01-01 was 00:00 in every
    // zone: a connected call appends its
    // talk time, a missed call never does.
    let midnight = crate::live::unix_from_local_wall(0);
    let mut connected = entry(1, 4, CallDirection::Incoming, false, midnight);
    connected.duration_secs = 131;
    assert_eq!(day_time_line(&connected), "01/01/1970, 00:00 · 2 min 11 s");
    let missed = entry(2, 4, CallDirection::Incoming, true, midnight);
    assert_eq!(day_time_line(&missed), "01/01/1970, 00:00");
    // A connected call without a recorded duration shows
    // no suffix either.
    let unrecorded =
        entry(3, 4, CallDirection::Outgoing, false, crate::live::unix_from_local_wall(3_600));
    assert_eq!(day_time_line(&unrecorded), "01/01/1970, 01:00");
}

/// The Calls surfaces render exactly one source
/// per mode: the persisted live history in live mode, the
/// scripted demo log in demo mode, never a mixture.
#[test]
fn call_log_source_never_mixes_live_and_demo() {
    let live = vec![entry(101, 4, CallDirection::Incoming, true, 300)];
    let demo = vec![entry(1, 4, CallDirection::Incoming, false, 300)];
    let chosen = call_log_source(true, &live, &demo);
    assert_eq!(chosen.len(), 1);
    assert_eq!(chosen[0].id, 101, "live mode renders the live history");
    let chosen = call_log_source(false, &live, &demo);
    assert_eq!(chosen.len(), 1);
    assert_eq!(chosen[0].id, 1, "demo mode renders the demo log");
}

/// The Missed filter runs over the persisted live entries
/// the same way it runs over the demo log: filtering keeps
/// only the missed rows.
#[test]
fn missed_filter_runs_over_live_entries() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::from_env(), &ctx);
    // App::new may have attempted a real live start against
    // this machine's data dir; the test owns the state from
    // here.
    app.session.live = None;
    app.session.live_mode = true;
    app.calls.live_entries = vec![
        entry(11, 4, CallDirection::Incoming, true, 300),
        entry(12, 2, CallDirection::Outgoing, false, 200),
        entry(13, 4, CallDirection::Incoming, false, 100),
    ];
    app.calls.missed_only = true;
    let source =
        call_log_source(app.session.live_mode, &app.calls.live_entries, &app.calls.entries);
    let rows = app.visible_call_rows(source);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].entry.id, 11, "only the missed entry survives the filter");
    assert!(rows[0].entry.missed);
}

#[test]
fn consecutive_same_chat_entries_group_with_a_count() {
    let entries = [
        entry(1, 4, CallDirection::Incoming, false, 300),
        entry(2, 4, CallDirection::Incoming, false, 200),
        entry(3, 4, CallDirection::Outgoing, false, 150),
        entry(4, 7, CallDirection::Incoming, true, 100),
        entry(5, 4, CallDirection::Incoming, false, 50),
    ];
    let refs: Vec<&CallEntry> = entries.iter().collect();
    let rows = group_calls(&refs);
    // The first pair groups (newest entry kept, count 2);
    // the outgoing entry breaks the run, and the later
    // incoming entry for chat 4 starts a new row because
    // another chat intervened.
    assert_eq!(rows.len(), 4);
    assert_eq!((rows[0].entry.id, rows[0].count), (1, 2));
    assert_eq!((rows[1].entry.id, rows[1].count), (3, 1));
    assert_eq!((rows[2].entry.id, rows[2].count), (4, 1));
    assert_eq!((rows[3].entry.id, rows[3].count), (5, 1));
}

#[test]
fn consecutive_voice_and_video_entries_do_not_group() {
    // Same chat, direction and outcome, different kind: the
    // rows stay separate so each call-back restarts its own
    // kind instead of folding under the newest entry's.
    let mut video = entry(1, 4, CallDirection::Incoming, false, 300);
    video.kind = CallKind::Video;
    let voice = entry(2, 4, CallDirection::Incoming, false, 200);
    let entries = [video, voice];
    let refs: Vec<&CallEntry> = entries.iter().collect();
    let rows = group_calls(&refs);
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].entry.kind, rows[0].count), (CallKind::Video, 1));
    assert_eq!((rows[1].entry.kind, rows[1].count), (CallKind::Voice, 1));
}

/// Batch 6: the row's trailing call-back action carries the
/// entry's own kind, so calling back a video entry starts a
/// video call and a voice entry a voice call.
#[test]
fn call_back_icon_matches_the_entry_kind() {
    let mut video = entry(1, 4, CallDirection::Incoming, false, 0);
    video.kind = CallKind::Video;
    assert_eq!(call_back_icon(&video), crate::icons::Icon::Video);
    let voice = entry(2, 4, CallDirection::Outgoing, false, 0);
    assert_eq!(call_back_icon(&voice), crate::icons::Icon::Phone);
}

/// A picker row carries both call actions, voice and
/// video, each with its own glyph and locale label, in
/// demo and live rows alike: video calling is built, so
/// both modes offer both kinds. Windows is the one
/// exception: it has no camera capture, so the video
/// action is not offered there at all.
#[test]
fn picker_rows_carry_voice_and_video_actions() {
    for live_mode in [false, true] {
        let actions = picker_call_actions(live_mode);
        assert!(!actions[0].video);
        assert_eq!(actions[0].icon, crate::icons::Icon::Phone);
        assert_eq!(actions[0].label_key, "calls.voice");
        if cfg!(target_os = "windows") {
            assert_eq!(actions.len(), 1);
        } else {
            assert_eq!(actions.len(), 2);
            assert!(actions[1].video);
            assert_eq!(actions[1].icon, crate::icons::Icon::Video);
            assert_eq!(actions[1].label_key, "calls.video");
        }
    }
}

/// A chat list row for the picker tests: the demo group
/// chat with the kind, title and id under test.
fn picker_chat(id: u64, kind: ChatKind, title: &str) -> core::model::Chat {
    let mut chat = core::model::demo_announcement_chat();
    chat.id = id;
    chat.kind = kind;
    chat.title = title.to_owned();
    chat
}

/// The new-call picker lists group chats beside the DM
/// contacts: a group row starts a group call through the
/// shared start path, so the picker cannot be DM-only.
#[test]
fn picker_targets_include_group_chats() {
    let chats = vec![
        picker_chat(1, ChatKind::Dm, "Maya"),
        picker_chat(2, ChatKind::Group, "Weekend hikers"),
        picker_chat(3, ChatKind::Dm, "Jonas"),
    ];
    let targets = picker_targets(&chats, "");
    assert_eq!(targets.len(), 3, "DM and group chats alike are listed");
    assert!(targets.iter().any(|c| c.kind == ChatKind::Group), "a group chat is among the targets");
}

/// The picker search narrows by name, case-insensitively:
/// a query matching one chat leaves only that row, and an
/// empty query leaves the list alone.
#[test]
fn picker_search_narrows_by_name() {
    let chats = vec![
        picker_chat(1, ChatKind::Dm, "Maya Chen"),
        picker_chat(2, ChatKind::Group, "Weekend hikers"),
        picker_chat(3, ChatKind::Dm, "Jonas Berg"),
    ];
    let targets = picker_targets(&chats, "maya");
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].id, 1, "only the matching chat survives");
    let targets = picker_targets(&chats, "");
    assert_eq!(targets.len(), 3, "an empty query leaves the list alone");
}

/// The Calls search keeps the hint's promise: a number
/// typed with formatting finds the chat by its digits,
/// through the title of an unsaved chat or the live
/// address of a saved one, and the @ form matches the
/// name. A short digit run is a name query, not a
/// number match against every address carrying it.
#[test]
fn call_search_matches_numbers_and_usernames() {
    let saved = picker_chat(1, ChatKind::Dm, "Maya Chen");
    assert!(call_search_matches(&saved, Some("628123456789@s.whatsapp.net"), "+62 812-3456"));
    assert!(call_search_matches(&saved, None, "@maya"));
    assert!(!call_search_matches(&saved, Some("628123456789@s.whatsapp.net"), "62"));
    assert!(!call_search_matches(&saved, Some("628123456789@s.whatsapp.net"), "9999"));
    let unsaved = picker_chat(2, ChatKind::Dm, "+62 851-9651-9731");
    assert!(call_search_matches(&unsaved, None, "8519651"));
    let targets = picker_targets(&[saved, unsaved], "851 9651");
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].id, 2, "the picker search finds the number too");
}

/// Batch 6: the unified row has no per-row info button left
/// in either layout: the info dock is reached from the
/// opened chat's header instead. This reads the module's
/// own source because the button was a hand-painted click
/// zone, not a widget a frame test can query.
#[test]
fn no_per_row_info_button_remains() {
    let source = include_str!("calls.rs");
    // The searched spellings are assembled in pieces so
    // this test's own text cannot satisfy them.
    let zone = concat!("call", "_info");
    let glyph = concat!("Icon::", "Info");
    assert!(!source.contains(zone), "the info click zone is gone");
    assert!(!source.contains(glyph), "the info glyph is gone");
}

/// An app in live mode over a hand-fed fake session: the
/// command receiver stands in for the fake backend, so a
/// call the UI starts is observed as the exact backend
/// command it sends.
fn fake_call_app(
    ctx: &eframe::egui::Context,
) -> (App, std::sync::mpsc::Receiver<backend::BackendCommand>) {
    crate::theme::install_fonts(ctx);
    let mut app = App::new(Args::from_env(), ctx);
    let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<backend::BackendCommand>();
    let (_evt_tx, evt_rx) = std::sync::mpsc::channel::<backend::BackendEvent>();
    let mut jids = std::collections::HashMap::new();
    jids.insert(4, "6281234567890@s.whatsapp.net".to_owned());
    app.session.live = Some(crate::live::LiveSession {
        saved_contacts: std::collections::HashMap::new(),
        saved_contact_forms: std::collections::HashMap::new(),
        retired_contact_forms: std::collections::HashMap::new(),
        saved_contacts_report_step: 0,
        orphaned_contact_forms: std::collections::HashSet::new(),
        chat_positions: std::collections::HashMap::new(),
        roster_generation: 0,
        archive_starred_generation: 0,
        pending_archive: None,
        channels: backend::BackendChannels { commands: cmd_tx, events: evt_rx },
        status: crate::live::LinkStatus::Linked,
        qr: None,
        qr_expires_at: None,
        pair_code: None,
        pair_code_at: None,
        passkey: None,
        passkey_ceremony: Default::default(),
        account: "Test account".to_owned(),
        meta_ai_jid: None,
        connected_at: None,
        syncing: false,
        sync_paused: false,
        sync_last_activity: None,
        synced_once: false,
        seeded_unread: std::collections::HashSet::new(),
        msg_index: std::collections::HashMap::new(),
        msg_index_complete: std::collections::HashSet::new(),
        ephemeral_index: std::collections::BTreeMap::new(),
        store: None,
        jids,
        messages: std::collections::HashMap::new(),
        times: std::collections::HashMap::new(),
        fake: true,
        logout_requested: false,
        flags: std::collections::HashMap::new(),
        engaged_chats: std::collections::HashSet::new(),
        photo_refs: std::collections::HashMap::new(),
        voice_refs: std::collections::HashMap::new(),
        video_refs: std::collections::HashMap::new(),
        video_thumbs: std::collections::HashMap::new(),
        poster_refs: std::collections::HashMap::new(),
        video_dims: std::collections::HashMap::new(),
        document_refs: std::collections::HashMap::new(),
        gif_videos: std::collections::HashSet::new(),
        sticker_anim: std::collections::HashMap::new(),
        sticker_thumbs: std::collections::HashMap::new(),
        document_thumbs: std::collections::HashMap::new(),
        location_thumbs: std::collections::HashMap::new(),
        preview_thumbs: std::collections::HashMap::new(),
        view_once_ids: std::collections::HashSet::new(),
        verified_names: std::collections::HashMap::new(),
        verified_levels: std::collections::HashMap::new(),
        verified_checked: std::collections::HashSet::new(),
        sticker_refs: std::collections::HashMap::new(),
        photo_thumbs: std::collections::HashMap::new(),
        message_mentions: std::collections::HashMap::new(),
        names: std::collections::HashMap::new(),
        avatar_bytes: std::collections::HashMap::new(),
        media_thumb_budget: crate::live::ByteBudget::default(),
        avatar_byte_budget: crate::live::ByteBudget::default(),
        avatar_missing: std::collections::HashMap::new(),
        avatar_requested: std::collections::HashSet::new(),
        history: std::collections::HashMap::new(),
        channel_meta: std::collections::HashMap::new(),
        channel_infos: std::collections::HashMap::new(),
        server_ids: std::collections::HashMap::new(),
        channel_history: std::collections::HashMap::new(),
        pending_channel_votes: std::collections::HashMap::new(),
        channels_list_requested: false,
        channel_info_requested: std::collections::HashSet::new(),
        history_armed: std::collections::HashSet::new(),
        paged_chats: std::collections::HashSet::new(),
        paged_to_start: std::collections::HashSet::new(),
        history_boundary: std::collections::HashSet::new(),
        poll_ballots: std::collections::HashMap::new(),
        event_ballots: std::collections::HashMap::new(),
    });
    app.session.live_mode = true;
    app.chatlist.chats = core::model::demo_chats();
    (app, cmd_rx)
}

/// A video entry's call-back opens the chat but
/// starts nothing: video calling is not built, so the
/// action answers with the honest error notice and no
/// StartCall reaches the backend (a simulated video call
/// in the fake overstated the live gap). A voice entry's
/// call-back still starts its call through the same path.
#[test]
fn call_back_starts_the_entry_kind_through_the_fake_session() {
    let ctx = eframe::egui::Context::default();
    let (mut app, cmd_rx) = fake_call_app(&ctx);
    // Opening a chat warms its send cache, so the
    // StartCall is preceded by that warm command; drain to
    // the call command, skipping warms.
    let next_start_call = || loop {
        match cmd_rx.try_recv() {
            Ok(backend::BackendCommand::WarmChatCache { .. }) => continue,
            Ok(backend::BackendCommand::StartCall { chat_jid, video }) => {
                break (chat_jid, video);
            }
            other => panic!("expected one StartCall command, got {other:?}"),
        }
    };
    app.call_chat(4, CallKind::Video);
    assert_eq!(app.chatlist.selected_chat, 4, "the call-back opens the entry's chat");
    let (chat_jid, video) = next_start_call();
    assert_eq!(chat_jid, "6281234567890@s.whatsapp.net");
    assert!(video, "a video entry calls back as a video call");
    app.call_chat(4, CallKind::Voice);
    let (chat_jid, video) = next_start_call();
    assert_eq!(chat_jid, "6281234567890@s.whatsapp.net");
    assert!(!video, "a voice entry calls back as a voice call");
}

/// Batch 6: in demo mode a call-back opens the chat and
/// nothing else: the demo has no call path, so no call is
/// faked and no notice claims one.
#[test]
fn call_back_in_demo_opens_the_chat_without_a_call() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::from_env(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.chatlist.chats = core::model::demo_chats();
    app.chatlist.selected_chat = 2;
    app.shell.notice = None;
    app.call_chat(4, CallKind::Voice);
    assert_eq!(app.chatlist.selected_chat, 4);
    assert!(app.calls.active.is_none(), "no call is simulated in demo mode");
    assert!(app.shell.notice.is_none(), "no notice claims a call happened");
}

/// Whether any painted shape in the frame is a mesh
/// textured with `tex` (the way a profile photo paints:
/// a textured disc fan, see `paint_photo_avatar`).
fn frame_carries_texture(
    shapes: &[eframe::egui::epaint::ClippedShape],
    tex: eframe::egui::TextureId,
) -> bool {
    shapes.iter().any(|clipped| match &clipped.shape {
        eframe::egui::Shape::Mesh(mesh) => mesh.texture_id == tex,
        _ => false,
    })
}

/// Drives the desktop Calls panel for a few frames and
/// returns the last frame's shapes.
fn drive_calls_panel(
    app: &mut App,
    ctx: &eframe::egui::Context,
) -> Vec<eframe::egui::epaint::ClippedShape> {
    let mut time = 0.0f64;
    let mut shapes = Vec::new();
    for _ in 0..3 {
        time += 0.05;
        let input = eframe::egui::RawInput {
            screen_rect: Some(eframe::egui::Rect::from_min_size(
                eframe::egui::Pos2::ZERO,
                eframe::egui::Vec2::new(1180.0, 760.0),
            )),
            time: Some(time),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = eframe::egui::Ui::new(
                ctx.clone(),
                eframe::egui::Id::unique("calls_avatar_test_root"),
                eframe::egui::UiBuilder::new().max_rect(eframe::egui::Rect::from_min_size(
                    eframe::egui::Pos2::ZERO,
                    eframe::egui::Vec2::new(1180.0, 760.0),
                )),
            );
            app.draw_calls_panel(&mut root);
        });
        out.textures_delta.clear();
        shapes = out.shapes;
    }
    shapes
}

/// A small valid PNG: the staged picture's bytes.
fn staged_png() -> Vec<u8> {
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        2,
        2,
        image::Rgba([200, 30, 30, 255]),
    ))
    .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
    .unwrap();
    png
}

/// The defect this fix closes: in a real live session the
/// Calls panel took its photos from the demo map, which is
/// empty there by construction, so a caller whose real
/// picture the avatar pipeline already held still painted
/// as an initials disc. The funnel resolves the staged
/// picture (asserted first, so the photo is known to
/// exist); the painted panel frame must carry it.
#[test]
fn calls_panel_paints_the_callers_live_photo() {
    let ctx = eframe::egui::Context::default();
    let (mut app, _cmd_rx) = fake_call_app(&ctx);
    // A real live session, not the fake backend's test
    // mode: demo fixtures may not stand in as content.
    app.session.live.as_mut().unwrap().fake = false;
    app.shell.portrait = false;
    app.session
        .live
        .as_mut()
        .unwrap()
        .put_avatar_bytes("6281234567890@s.whatsapp.net".to_owned(), staged_png());
    app.calls.live_entries = vec![entry(11, 4, CallDirection::Incoming, false, 300)];
    let chat = app.chatlist.chats.iter().find(|c| c.id == 4).unwrap().clone();
    let photo = app
        .chat_avatar_state(&ctx, &chat)
        .photo()
        .expect("the funnel resolves the caller's staged picture");
    let shapes = drive_calls_panel(&mut app, &ctx);
    assert!(
        frame_carries_texture(&shapes, photo),
        "the panel paints the caller's live photo, not the initials disc"
    );
}

/// The hang regression guard: opening Calls on a live
/// account whose call log names more distinct chats than
/// the avatar texture cache holds must not resolve (and
/// synchronously decode) every caller's picture up front.
/// The rows are virtualized, so photo resolution is
/// bounded to a window around the painted range; resolving
/// the whole log thrashes the LRU cache and re-decodes
/// hundreds of pictures on the UI thread every frame,
/// which is the owner's Not Responding window.
#[test]
fn calls_panel_photo_resolution_stays_inside_the_painted_window() {
    let ctx = eframe::egui::Context::default();
    let (mut app, _cmd_rx) = fake_call_app(&ctx);
    app.session.live.as_mut().unwrap().fake = false;
    app.shell.portrait = false;
    let template = app.chatlist.chats[0].clone();
    let total = 400u64;
    app.chatlist.chats = (0..total)
        .map(|i| {
            let mut chat = template.clone();
            chat.id = 10_000 + i;
            chat.title = format!("Caller {i}");
            chat.favorite = false;
            chat.messages = Vec::new();
            chat
        })
        .collect();
    {
        let session = app.session.live.as_mut().unwrap();
        for i in 0..total {
            let jid = format!("62812{:07}@s.whatsapp.net", i);
            session.jids.insert(10_000 + i, jid.clone());
            session.put_avatar_bytes(jid, staged_png());
        }
    }
    app.calls.live_entries = (0..total)
        .map(|i| {
            entry(20_000 + i, 10_000 + i, CallDirection::Incoming, false, 1_700_000_000 - i as i64)
        })
        .collect();
    drive_calls_panel(&mut app, &ctx);
    let decoded = (0..total)
        .filter(|i| {
            app.media.live_avatar_textures.contains_key(&format!("62812{:07}@s.whatsapp.net", i))
        })
        .count();
    assert!(
        decoded <= 96,
        "one panel frame decoded {decoded} caller pictures; resolution must stay \
         inside the painted window, not walk the whole call log"
    );
}

/// The demo regression guard: in demo mode the panel
/// paints the bundled portraits exactly as before (the
/// caller's bundled portrait texture is in the frame).
#[test]
fn calls_panel_demo_frame_keeps_the_bundled_portraits() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::from_env(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.shell.portrait = false;
    app.chatlist.chats = core::model::demo_chats();
    app.calls.entries = super::demo_call_log(1_700_000_000);
    let photo =
        app.demo_avatar(&ctx, "Mike Johnson").expect("the demo fixture resolves in demo mode");
    let shapes = drive_calls_panel(&mut app, &ctx);
    assert!(
        frame_carries_texture(&shapes, photo),
        "the demo panel still paints the bundled portrait"
    );
}

/// The resolver the panel paints from: a DM caller and a
/// group with staged pictures resolve through the funnel;
/// a chat with no JID yet and a chat whose picture fetch is
/// in flight read Loading (the loading disc), and an
/// unknown chat id stays out of the map.
#[test]
fn call_photos_resolves_only_chats_with_a_picture() {
    let ctx = eframe::egui::Context::default();
    let (mut app, _cmd_rx) = fake_call_app(&ctx);
    app.session.live.as_mut().unwrap().fake = false;
    {
        let session = app.session.live.as_mut().unwrap();
        session.put_avatar_bytes("6281234567890@s.whatsapp.net".to_owned(), staged_png());
        // The Lake House group (chat 1) gets a JID and a
        // picture of its own; chat 7 gets a JID but no
        // picture anywhere.
        session.jids.insert(1, "120207035588901@g.us".to_owned());
        session.put_avatar_bytes("120207035588901@g.us".to_owned(), staged_png());
        session.jids.insert(7, "6281234567891@s.whatsapp.net".to_owned());
    }
    let photos = app.call_photos(&ctx, &[4, 1, 7, 2, 999]);
    assert!(photos.get(&4).is_some_and(|p| p.photo().is_some()), "the DM picture resolves");
    assert!(photos.get(&1).is_some_and(|p| p.photo().is_some()), "the group picture resolves");
    assert_eq!(photos.get(&7).copied(), Some(crate::widgets::AvatarPhoto::Loading));
    assert_eq!(photos.get(&2).copied(), Some(crate::widgets::AvatarPhoto::Loading));
    assert!(!photos.contains_key(&999), "an unknown chat id stays absent");
}

/// Demo identity at the map level: over the demo log's
/// chats, the funnel map agrees with the demo map wherever
/// the demo map resolves, and resolves nothing the demo
/// map does not, so demo frames cannot change.
#[test]
fn call_photos_in_demo_mode_matches_the_demo_map() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::from_env(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.chatlist.chats = core::model::demo_chats();
    let ids: Vec<u64> = super::demo_call_log(1_700_000_000).iter().map(|e| e.chat_id).collect();
    let via_funnel = app.call_photos(&ctx, &ids);
    let via_demo = app.demo_photos(&ctx);
    let mut checked = 0;
    for id in ids {
        match via_demo.get(&id) {
            Some(tex) => {
                assert_eq!(via_funnel.get(&id), Some(tex), "chat {id} keeps its portrait");
                checked += 1;
            }
            None => assert_eq!(
                via_funnel.get(&id).copied(),
                Some(crate::widgets::AvatarPhoto::Absent),
                "chat {id} gains no picture"
            ),
        }
    }
    assert!(checked > 0, "the demo log names chats with portraits");
}

#[test]
fn favorites_section_reads_the_roster_favorite_flag() {
    let chats = core::model::demo_chats();
    let favorites = favorite_chats(&chats, "");
    assert!(!favorites.is_empty(), "the demo roster carries a favorite");
    assert!(favorites
        .iter()
        .all(|c| c.favorite && !c.locked && c.kind != core::model::ChatKind::Channel));
    assert!(favorites.iter().any(|c| c.id == 1), "the pinned demo group is a favorite");
}

#[test]
fn favorites_section_honors_search_lock_and_channel_rules() {
    let mut chats = core::model::demo_chats();
    for chat in &mut chats {
        chat.favorite = false;
    }
    chats[0].favorite = true;
    let locked_id = chats[1].id;
    chats[1].favorite = true;
    chats[1].locked = true;
    let found = favorite_chats(&chats, "liam");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].title, "Liam Walker");
    assert!(favorite_chats(&chats, "").iter().all(|c| c.id != locked_id));
    assert!(favorite_chats(&chats, "nobody").is_empty());
}

#[test]
fn missed_date_label_uses_the_native_day_month_year_form() {
    assert_eq!(missed_date_label(crate::live::unix_from_local_wall(0)), "01/01/1970");
}

/// The Favorites section's See all pill is wired, not
/// decorative: a pointer click on the pill (located from
/// the frame's own painted text, not a guessed coordinate)
/// switches the panel to the full favorites list.
#[test]
fn see_all_pill_opens_the_full_favorites_list() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::from_env(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.shell.portrait = false;
    // The pill is part of the section header, so it
    // paints whenever the section renders; the roster is
    // arranged with several favorites so the section shows.
    let mut chats = core::model::demo_chats();
    let mut marked = 0;
    for chat in &mut chats {
        if marked > super::calls_favorites::FAVORITES_COLLAPSED {
            break;
        }
        if chat.kind != core::model::ChatKind::Channel && !chat.locked {
            if !chat.favorite {
                chat.favorite = true;
            }
            marked += 1;
        }
    }
    app.chatlist.chats = chats;
    app.calls.entries = super::demo_call_log(crate::state::now_unix() as i64);
    let shapes = drive_calls_panel(&mut app, &ctx);
    let center = shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            eframe::egui::Shape::Text(text) if text.galley.job.text == "See all" => Some(text.pos),
            _ => None,
        })
        .expect("the favorites section paints its See all pill");
    let click = |app: &mut App, events: Vec<eframe::egui::Event>| {
        let input = eframe::egui::RawInput {
            screen_rect: Some(eframe::egui::Rect::from_min_size(
                eframe::egui::Pos2::ZERO,
                eframe::egui::Vec2::new(1180.0, 760.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = eframe::egui::Ui::new(
                ctx.clone(),
                eframe::egui::Id::unique("calls_see_all_test_root"),
                eframe::egui::UiBuilder::new().max_rect(eframe::egui::Rect::from_min_size(
                    eframe::egui::Pos2::ZERO,
                    eframe::egui::Vec2::new(1180.0, 760.0),
                )),
            );
            app.draw_calls_panel(&mut root);
        });
        out.textures_delta.clear();
    };
    click(&mut app, vec![eframe::egui::Event::PointerMoved(center)]);
    click(
        &mut app,
        vec![eframe::egui::Event::PointerButton {
            pos: center,
            button: eframe::egui::PointerButton::Primary,
            pressed: true,
            modifiers: eframe::egui::Modifiers::default(),
        }],
    );
    click(
        &mut app,
        vec![eframe::egui::Event::PointerButton {
            pos: center,
            button: eframe::egui::PointerButton::Primary,
            pressed: false,
            modifiers: eframe::egui::Modifiers::default(),
        }],
    );
    click(&mut app, vec![]);
    assert!(
        super::calls_favorites::favorites_all_open(&ctx),
        "the pill click switches the panel to the full favorites list"
    );
}

/// The "See all" pill is part of the Favorites section
/// header's native anatomy (N24): it paints whenever the
/// section renders, at the collapsed cap and below it, and
/// is absent only when the section itself is absent (no
/// favorites at all). The collapsed cap still caps the rows
/// shown; the pill still opens the full list behind it.
#[test]
fn see_all_pill_offered_whenever_the_favorites_section_renders() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::from_env(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.shell.portrait = false;
    app.calls.entries = super::demo_call_log(crate::state::now_unix() as i64);
    let see_all_painted = |app: &mut App| {
        drive_calls_panel(app, &ctx).iter().any(|clipped| match &clipped.shape {
            eframe::egui::Shape::Text(text) => text.galley.job.text == "See all",
            _ => false,
        })
    };
    let set_favorites = |app: &mut App, count: usize| {
        let mut chats = core::model::demo_chats();
        for chat in &mut chats {
            chat.favorite = false;
            chat.locked = false;
        }
        let mut marked = 0;
        for chat in &mut chats {
            if marked >= count {
                break;
            }
            if chat.kind != core::model::ChatKind::Channel {
                chat.favorite = true;
                marked += 1;
            }
        }
        assert_eq!(marked, count, "the demo roster carries enough callable chats");
        app.chatlist.chats = chats;
    };
    set_favorites(&mut app, super::calls_favorites::FAVORITES_COLLAPSED);
    assert!(
        see_all_painted(&mut app),
        "at the collapsed cap the pill still paints: it is header anatomy, not an overflow door"
    );
    set_favorites(&mut app, 1);
    assert!(see_all_painted(&mut app), "one favorite still carries the pill");
    set_favorites(&mut app, 0);
    assert!(
        !see_all_painted(&mut app),
        "with no favorites the section itself is absent, so no pill"
    );
}

/// A missed row's date rides in the subtitle line (N26),
/// never at the title line's right: the frame paints the
/// date as part of the subtitle text (" · 24/10/2026"),
/// on the same line as the red Missed label, and no bare
/// date text (the old title-right painting) appears.
#[test]
fn missed_row_date_sits_in_the_subtitle_line() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::from_env(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.shell.portrait = false;
    app.chatlist.chats = core::model::demo_chats();
    let log = super::demo_call_log(crate::state::now_unix() as i64);
    let mut dates: Vec<String> =
        log.iter().filter(|e| e.missed).map(|e| missed_date_label(e.timestamp)).collect();
    dates.sort();
    dates.dedup();
    assert!(!dates.is_empty(), "the demo log carries missed entries");
    app.calls.entries = log;
    let shapes = drive_calls_panel(&mut app, &ctx);
    let texts: Vec<(eframe::egui::Pos2, String)> = shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            eframe::egui::Shape::Text(text) => Some((text.pos, text.galley.job.text.clone())),
            _ => None,
        })
        .collect();
    for date in &dates {
        // No bare date text: the old title-right painting
        // painted the date on its own.
        assert!(
            !texts.iter().any(|(_, t)| t == date),
            "no bare {date} text rides at a title line's right"
        );
        let subtitle = format!(" · {date}");
        let date_pos = texts
            .iter()
            .find(|(_, t)| t == &subtitle)
            .map(|(pos, _)| *pos)
            .unwrap_or_else(|| panic!("the missed subtitle carries {date}"));
        assert!(
            texts.iter().any(|(pos, t)| t == "Missed" && pos.y == date_pos.y && pos.x < date_pos.x),
            "the {date} text shares the Missed label's subtitle line"
        );
    }
}

/// Drives the portrait Calls panel for a few frames and
/// returns the last frame's shapes, at the phone width the
/// portrait slice is built for.
fn drive_calls_panel_portrait(
    app: &mut App,
    ctx: &eframe::egui::Context,
) -> Vec<eframe::egui::epaint::ClippedShape> {
    let mut time = 0.0f64;
    let mut shapes = Vec::new();
    for _ in 0..3 {
        time += 0.05;
        let input = eframe::egui::RawInput {
            screen_rect: Some(eframe::egui::Rect::from_min_size(
                eframe::egui::Pos2::ZERO,
                eframe::egui::Vec2::new(450.0, 800.0),
            )),
            time: Some(time),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            let mut root = eframe::egui::Ui::new(
                ctx.clone(),
                eframe::egui::Id::unique("calls_portrait_test_root"),
                eframe::egui::UiBuilder::new().max_rect(eframe::egui::Rect::from_min_size(
                    eframe::egui::Pos2::ZERO,
                    eframe::egui::Vec2::new(450.0, 800.0),
                )),
            );
            app.draw_calls_panel(&mut root);
        });
        out.textures_delta.clear();
        shapes = out.shapes;
    }
    shapes
}

/// Whether any painted text in the frame reads `label`.
fn frame_carries_text(shapes: &[eframe::egui::epaint::ClippedShape], label: &str) -> bool {
    shapes.iter().any(|clipped| match &clipped.shape {
        eframe::egui::Shape::Text(text) => text.galley.job.text == label,
        _ => false,
    })
}

/// Whether any painted text in the frame starts with `prefix`:
/// the shared favorite row ellipsizes long names at phone
/// width, so the row is proven by its visible start.
fn frame_carries_text_prefix(shapes: &[eframe::egui::epaint::ClippedShape], prefix: &str) -> bool {
    shapes.iter().any(|clipped| match &clipped.shape {
        eframe::egui::Shape::Text(text) => text.galley.job.text.starts_with(prefix),
        _ => false,
    })
}

/// CodeRabbit PR #232: the portrait Favorites section sat
/// inside Recent's non-empty branch, so an empty call log
/// hid it entirely. The section is built from the roster,
/// never from the log, so it renders above the empty state.
#[test]
fn portrait_favorites_render_when_the_call_log_is_empty() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::from_env(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.shell.portrait = true;
    app.chatlist.chats = core::model::demo_chats();
    app.calls.entries = Vec::new();
    let shapes = drive_calls_panel_portrait(&mut app, &ctx);
    assert!(
        frame_carries_text(&shapes, "Favorites"),
        "the section header paints over an empty log"
    );
    // No See all assertion here: the pill paints whenever
    // the section renders (its own test covers the rule).
    assert!(
        frame_carries_text_prefix(&shapes, "Lake House"),
        "the favorite row paints over an empty log"
    );
}

/// The same hole through search: a query that matches a
/// favorite but no log row hid the section behind the
/// "no match" empty state.
#[test]
fn portrait_favorites_render_when_search_matches_no_recent_row() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::from_env(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.shell.portrait = true;
    app.chatlist.chats = core::model::demo_chats();
    app.calls.entries = vec![entry(11, 4, CallDirection::Incoming, false, 300)];
    app.calls.search = "lake".to_owned();
    let shapes = drive_calls_panel_portrait(&mut app, &ctx);
    assert!(
        frame_carries_text(&shapes, "Favorites"),
        "the section header paints when search matches no log row"
    );
    // No See all assertion here: the pill paints whenever
    // the section renders (its own test covers the rule).
}

/// The Missed filter still hides the section: it filters
/// the call log, and the section is not part of the log.
#[test]
fn portrait_missed_filter_still_hides_the_favorites_section() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::from_env(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.shell.portrait = true;
    app.chatlist.chats = core::model::demo_chats();
    app.calls.entries = Vec::new();
    app.calls.missed_only = true;
    let shapes = drive_calls_panel_portrait(&mut app, &ctx);
    assert!(!frame_carries_text(&shapes, "Favorites"), "the Missed filter hides the section");
}

/// The desktop Calls panel carries no chip row and no Call
/// links block: search sits directly under the header (N20,
/// N22), and the hint names the username lookup (N21). Live
/// mode, where the block used to paint.
#[test]
fn calls_panel_has_no_chip_row_or_call_links_block() {
    let ctx = eframe::egui::Context::default();
    let (mut app, _cmd_rx) = fake_call_app(&ctx);
    app.session.live_mode = true;
    app.shell.portrait = false;
    let shapes = drive_calls_panel(&mut app, &ctx);
    assert!(!frame_carries_text(&shapes, "All"), "no All chip in the panel");
    assert!(!frame_carries_text(&shapes, "Missed"), "no Missed chip in the panel");
    assert!(!frame_carries_text(&shapes, "Call links"), "no Call links block in the panel");
    assert!(
        !frame_carries_text(&shapes, "Create a call link"),
        "no create-link button in the panel body"
    );
    assert!(
        frame_carries_text(&shapes, "Search name, number, or @username"),
        "the native search hint paints"
    );
}

/// The portrait slice keeps the All/Missed chips: they are
/// the phone reference's strip, not the panel's (N20).
#[test]
fn portrait_calls_panel_keeps_the_filter_chips() {
    let ctx = eframe::egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::from_env(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.shell.portrait = true;
    app.chatlist.chats = core::model::demo_chats();
    app.calls.entries = super::demo_call_log(crate::state::now_unix() as i64);
    let shapes = drive_calls_panel_portrait(&mut app, &ctx);
    assert!(frame_carries_text(&shapes, "All"), "the portrait slice keeps the All chip");
    assert!(frame_carries_text(&shapes, "Missed"), "the portrait slice keeps the Missed chip");
}

/// The dial sheet's Call action runs the entered number
/// through the existing contact lookup: exactly one
/// LookupContact leaves, carrying the number as typed, and
/// the sheet tracks it as its in-flight check.
#[test]
fn dial_sheet_call_dispatches_the_number_lookup() {
    let ctx = eframe::egui::Context::default();
    let (mut app, cmd_rx) = fake_call_app(&ctx);
    app.calls.dial.open = true;
    app.calls.dial.number = "+62 812-3456-7890".to_owned();
    app.start_call_dial_lookup();
    assert_eq!(
        app.calls.dial.checking.as_deref(),
        Some("+62 812-3456-7890"),
        "the sheet tracks the lookup it started"
    );
    let sent: Vec<backend::BackendCommand> = cmd_rx.try_iter().collect();
    assert_eq!(sent.len(), 1, "exactly one command leaves");
    match &sent[0] {
        backend::BackendCommand::LookupContact { phone } => {
            assert_eq!(phone, "+62 812-3456-7890");
        }
        other => panic!("expected the LookupContact, got {other:?}"),
    }
}

/// A number too short to be one never reaches the lookup:
/// no command leaves and no check is tracked.
#[test]
fn dial_sheet_call_ignores_a_short_number() {
    let ctx = eframe::egui::Context::default();
    let (mut app, cmd_rx) = fake_call_app(&ctx);
    app.calls.dial.open = true;
    app.calls.dial.number = "123".to_owned();
    app.start_call_dial_lookup();
    assert!(app.calls.dial.checking.is_none(), "no check is tracked");
    assert!(cmd_rx.try_iter().next().is_none(), "no command leaves");
}

/// The dial sheet's resolved lookup closes the sheet and
/// starts a voice call against the resolved chat, through
/// the same start path a picker choice takes.
#[test]
fn dial_resolution_starts_a_voice_call_to_the_resolved_chat() {
    let ctx = eframe::egui::Context::default();
    let (mut app, cmd_rx) = fake_call_app(&ctx);
    app.calls.dial.open = true;
    app.calls.dial.number = "6281234567890".to_owned();
    app.calls.dial.checking = Some("6281234567890".to_owned());
    let chat = backend::LiveChat {
        jid: "6281234567890@s.whatsapp.net".to_owned(),
        title: "Dialed Contact".to_owned(),
        kind: backend::LiveChatKind::Dm,
        preview: String::new(),
        preview_sender: None,
        timestamp: 0,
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
    };
    app.apply_call_dial_resolved(chat, None);
    assert!(!app.calls.dial.open, "the sheet closes on resolution");
    assert!(app.calls.dial.checking.is_none(), "the check is released");
    assert_eq!(
        app.chatlist.selected_chat,
        crate::live::jid_id("6281234567890@s.whatsapp.net"),
        "the resolved chat opens"
    );
    let sent: Vec<backend::BackendCommand> = cmd_rx.try_iter().collect();
    assert!(
        sent.iter().any(|cmd| matches!(
            cmd,
            backend::BackendCommand::StartCall { chat_jid, video }
                if chat_jid == "6281234567890@s.whatsapp.net" && !video
        )),
        "a voice StartCall leaves for the resolved JID, got {sent:?}"
    );
}

/// The join preview's creator name comes from the resolved
/// chat's title when the creator JID belongs to a chat; with
/// no chat it is the creator's number alone, never the raw
/// JID, and a chat title that is itself a raw address does
/// not count as a name either.
#[test]
fn link_creator_name_uses_the_resolved_name_or_the_number_never_the_jid() {
    let chats = core::model::demo_chats();
    let mike = chats.iter().find(|c| c.id == 4).unwrap();
    assert_eq!(
        super::link_creator_name(Some(mike), "6281234567890@s.whatsapp.net"),
        "Mike Johnson"
    );
    assert_eq!(
        super::link_creator_name(None, "6281234567890@s.whatsapp.net"),
        "6281234567890",
        "only a number resolvable: the number shows, not the JID"
    );
    let mut raw_titled = mike.clone();
    raw_titled.title = "6281234567890@s.whatsapp.net".to_owned();
    assert_eq!(
        super::link_creator_name(Some(&raw_titled), "6281234567890@s.whatsapp.net"),
        "6281234567890",
        "a raw-address title is not a name"
    );
    assert_eq!(
        super::link_creator_name(None, "abcdef@lid"),
        crate::i18n::t("call.unknown"),
        "a non-number identifier falls back to the unknown label"
    );
    assert_eq!(
        super::link_creator_name(None, "123456789012345@lid"),
        crate::i18n::t("call.unknown"),
        "a numeric LID is an opaque identifier, not a phone number: the raw id must not surface"
    );
    assert_eq!(
        super::link_creator_name(None, "120363000000000002@g.us"),
        crate::i18n::t("call.unknown"),
        "a numeric group id is not a phone number either: the raw id must not surface"
    );
}

/// Drives the join dialog alone for a few frames and returns
/// the last frame's shapes.
fn drive_join_dialog(
    app: &mut App,
    ctx: &eframe::egui::Context,
) -> Vec<eframe::egui::epaint::ClippedShape> {
    let mut time = 0.0f64;
    let mut shapes = Vec::new();
    for _ in 0..3 {
        time += 0.05;
        let input = eframe::egui::RawInput {
            screen_rect: Some(eframe::egui::Rect::from_min_size(
                eframe::egui::Pos2::ZERO,
                eframe::egui::Vec2::new(1180.0, 760.0),
            )),
            time: Some(time),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ctx| {
            app.draw_link_dialogs(ctx);
        });
        out.textures_delta.clear();
        shapes = out.shapes;
    }
    shapes
}

/// The rebuilt join dialog's preview state: the resolved
/// creator's name and the Join call and Share actions paint,
/// and the old Preview button is gone from the frame.
#[test]
fn join_dialog_preview_shows_the_creator_join_and_share_actions() {
    let ctx = eframe::egui::Context::default();
    let (mut app, _cmd_rx) = fake_call_app(&ctx);
    app.calls.link_join_open = true;
    app.calls.link_input = "https://call.whatsapp.com/video/fake-link-1622".to_owned();
    app.calls.link_attempt = app.calls.link_input.clone();
    app.calls.link_preview = Some(crate::call_ui::LinkPreviewUi {
        url: "https://call.whatsapp.com/video/fake-link-1622".to_owned(),
        creator_jid: "6281234567890@s.whatsapp.net".to_owned(),
        video: true,
        waiting_room: true,
    });
    let shapes = drive_join_dialog(&mut app, &ctx);
    assert!(frame_carries_text(&shapes, "Mike Johnson"), "the creator's resolved name paints");
    assert!(frame_carries_text(&shapes, "Join call"), "the primary action paints");
    assert!(frame_carries_text(&shapes, "Share link"), "the Share action paints beside it");
    assert!(frame_carries_text(&shapes, "Video call link"), "the call kind line paints");
    let join_actions = shapes
        .iter()
        .filter(|clipped| match &clipped.shape {
            eframe::egui::Shape::Text(text) => text.galley.job.text == "Join call",
            _ => false,
        })
        .count();
    assert_eq!(join_actions, 1, "exactly one Join action paints, not a second one beside it");
    let share_actions = shapes
        .iter()
        .filter(|clipped| match &clipped.shape {
            eframe::egui::Shape::Text(text) => text.galley.job.text == "Share link",
            _ => false,
        })
        .count();
    assert_eq!(share_actions, 1, "exactly one Share action paints");
    assert!(
        frame_carries_text(&shapes, "The host will need to let you in."),
        "the waiting-room note paints"
    );
    assert!(!frame_carries_text(&shapes, "Preview"), "the old Preview button is gone");
    assert!(
        !frame_carries_text(&shapes, "6281234567890@s.whatsapp.net"),
        "the raw creator JID never paints as the name"
    );
}

/// Clicking Share in the join preview opens the send picker
/// with the resolved link and closes the join dialog, so the
/// link can be sent to a chat instead of joined.
#[test]
fn join_dialog_share_opens_the_send_picker_with_the_resolved_link() {
    let ctx = eframe::egui::Context::default();
    let (mut app, _cmd_rx) = fake_call_app(&ctx);
    app.calls.link_join_open = true;
    app.calls.link_input = "https://call.whatsapp.com/video/fake-link-1622".to_owned();
    app.calls.link_attempt = app.calls.link_input.clone();
    app.calls.link_preview = Some(crate::call_ui::LinkPreviewUi {
        url: "https://call.whatsapp.com/video/fake-link-1622".to_owned(),
        creator_jid: "6281234567890@s.whatsapp.net".to_owned(),
        video: true,
        waiting_room: true,
    });
    let shapes = drive_join_dialog(&mut app, &ctx);
    let at = shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            eframe::egui::Shape::Text(text) if text.galley.job.text == "Share link" => {
                Some(text.pos)
            }
            _ => None,
        })
        .expect("the Share action paints in the preview");
    let button = |pressed: bool| eframe::egui::Event::PointerButton {
        pos: at,
        button: eframe::egui::PointerButton::Primary,
        pressed,
        modifiers: eframe::egui::Modifiers::default(),
    };
    drive_join_dialog_frame(&mut app, &ctx, vec![eframe::egui::Event::PointerMoved(at)]);
    drive_join_dialog_frame(&mut app, &ctx, vec![button(true)]);
    drive_join_dialog_frame(&mut app, &ctx, vec![button(false)]);
    drive_join_dialog_frame(&mut app, &ctx, vec![]);
    assert!(app.calls.link_send_open, "the send picker opens on Share");
    assert_eq!(
        app.calls.link_send_url, "https://call.whatsapp.com/video/fake-link-1622",
        "the picker carries the resolved link"
    );
    assert!(app.calls.link_send_from_join, "the picker knows it came from the join dialog");
    assert!(!app.calls.link_join_open, "the join dialog closes behind the picker");
    assert!(
        app.calls.link_preview.is_some(),
        "the preview state stays, so closing the picker returns to it"
    );
}

/// The preview's Join action anchors at the right edge of
/// the dialog (owner triage on ): the primary action
/// follows the standard dialog action placement, so its label
/// sits in the dialog's right half with its right edge at the
/// inner right edge, not dropped at the left where a plain
/// flow row would leave it; Share rides at the left.
#[test]
fn join_dialog_preview_places_the_join_action_at_the_right() {
    let ctx = eframe::egui::Context::default();
    let (mut app, _cmd_rx) = fake_call_app(&ctx);
    app.calls.link_join_open = true;
    app.calls.link_input = "https://call.whatsapp.com/video/fake-link-1622".to_owned();
    app.calls.link_attempt = app.calls.link_input.clone();
    app.calls.link_preview = Some(crate::call_ui::LinkPreviewUi {
        url: "https://call.whatsapp.com/video/fake-link-1622".to_owned(),
        creator_jid: "6281234567890@s.whatsapp.net".to_owned(),
        video: true,
        waiting_room: true,
    });
    let shapes = drive_join_dialog(&mut app, &ctx);
    let join_rect = shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            eframe::egui::Shape::Text(text) if text.galley.job.text == "Join call" => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("the Join call label paints");
    let dialog_rect = shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            eframe::egui::Shape::Rect(rect) if rect.rect.contains(join_rect.center()) => {
                Some(rect.rect)
            }
            _ => None,
        })
        // The dialog backdrop scrim spans the whole window, so
        // it would win "largest rect" by area; skip any rect
        // that touches a screen edge and keep the largest one
        // fully inside the window, which is the dialog frame.
        .filter(|rect| rect.left() > 0.0 && rect.right() < 1180.0)
        .max_by(|a, b| a.area().partial_cmp(&b.area()).unwrap_or(std::cmp::Ordering::Equal))
        .expect("the dialog frame paints around the action");
    assert!(
        join_rect.center().x > dialog_rect.center().x,
        "the Join action sits in the dialog's right half (label centre {} vs dialog centre {})",
        join_rect.center().x,
        dialog_rect.center().x
    );
    assert!(
        dialog_rect.right() - join_rect.right() < 48.0,
        "the Join label's right edge reaches the dialog's inner right edge (gap {})",
        dialog_rect.right() - join_rect.right()
    );
}

/// A failed resolution stands inline in the dialog: the
/// error text paints inside the frame and no Join action is
/// offered for the bad link.
#[test]
fn join_dialog_failed_resolution_shows_the_inline_error() {
    let ctx = eframe::egui::Context::default();
    let (mut app, _cmd_rx) = fake_call_app(&ctx);
    app.calls.link_join_open = true;
    app.calls.link_input = "not a call link".to_owned();
    app.calls.link_attempt = app.calls.link_input.clone();
    app.calls.link_error = Some("That call link could not be read: not a call link".to_owned());
    let shapes = drive_join_dialog(&mut app, &ctx);
    assert!(
        frame_carries_text(&shapes, "That call link could not be read: not a call link"),
        "the inline error paints in the dialog"
    );
    assert!(!frame_carries_text(&shapes, "Join call"), "no join is offered for a bad link");
}

/// Drives the join dialog for a single frame carrying the
/// given raw events, and returns that frame's shapes.
fn drive_join_dialog_frame(
    app: &mut App,
    ctx: &eframe::egui::Context,
    events: Vec<eframe::egui::Event>,
) -> Vec<eframe::egui::epaint::ClippedShape> {
    let input = eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::Vec2::new(1180.0, 760.0),
        )),
        time: Some(1.0),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ctx| {
        app.draw_link_dialogs(ctx);
    });
    out.textures_delta.clear();
    out.shapes
}

/// Pasting a link into the empty entry field resolves it at
/// once: the paste lands in the field and a PreviewCallLink
/// command leaves in the same frame, with no Enter press in
/// between. Regression: the paste decision once read the
/// field's pre-paint text, so a paste into the empty field
/// (the normal entry state) never dispatched at all.
#[test]
fn join_dialog_paste_into_the_empty_field_dispatches_a_resolution() {
    let ctx = eframe::egui::Context::default();
    let (mut app, cmd_rx) = fake_call_app(&ctx);
    app.calls.link_join_open = true;
    let shapes = drive_join_dialog(&mut app, &ctx);
    let hint = shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            eframe::egui::Shape::Text(text) if text.galley.job.text == "Paste a call link" => {
                Some(text.pos)
            }
            _ => None,
        })
        .expect("the entry field paints its paste hint");
    let at = hint + eframe::egui::Vec2::new(24.0, 8.0);
    let button = |pressed: bool| eframe::egui::Event::PointerButton {
        pos: at,
        button: eframe::egui::PointerButton::Primary,
        pressed,
        modifiers: eframe::egui::Modifiers::default(),
    };
    drive_join_dialog_frame(&mut app, &ctx, vec![eframe::egui::Event::PointerMoved(at)]);
    drive_join_dialog_frame(&mut app, &ctx, vec![button(true)]);
    drive_join_dialog_frame(&mut app, &ctx, vec![button(false)]);
    let pasted = "https://call.whatsapp.com/video/fake-link-1622".to_owned();
    drive_join_dialog_frame(&mut app, &ctx, vec![eframe::egui::Event::Paste(pasted)]);
    assert_eq!(
        app.calls.link_input, "https://call.whatsapp.com/video/fake-link-1622",
        "the paste lands in the field"
    );
    let sent: Vec<backend::BackendCommand> = cmd_rx.try_iter().collect();
    assert!(
        sent.iter().any(|cmd| matches!(
            cmd,
            backend::BackendCommand::PreviewCallLink { link }
                if link == "https://call.whatsapp.com/video/fake-link-1622"
        )),
        "the paste dispatches a resolution for the pasted link: {sent:?}"
    );
    assert!(app.calls.link_busy, "the dispatched resolution arms the busy flag");
}

/// The entry state paints the field alone: no Preview
/// button, no Join action, no Share action, nothing but the
/// title and the paste field until a link resolves.
#[test]
fn join_dialog_entry_state_has_no_preview_or_join_button() {
    let ctx = eframe::egui::Context::default();
    let (mut app, _cmd_rx) = fake_call_app(&ctx);
    app.calls.link_join_open = true;
    let shapes = drive_join_dialog(&mut app, &ctx);
    assert!(frame_carries_text(&shapes, "Join with a link"), "the title paints");
    assert!(!frame_carries_text(&shapes, "Preview"), "no Preview button in the entry state");
    assert!(!frame_carries_text(&shapes, "Join call"), "no Join action before a resolution");
    assert!(!frame_carries_text(&shapes, "Share link"), "no Share action before a resolution");
}

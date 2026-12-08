// Burst-drain tests: media fetch bytes and fetch failures under a full event burst.

/// Privacy finding B1: a received message containing a URL
/// must never make the client fetch a preview from the
/// sender-chosen host (that leaks the recipient's address and
/// online timing). Applying the upsert leaves the message
/// without a preview; previews exist only when the sender's
/// client attached one.
#[test]
pub(super) fn received_url_message_gets_no_fetched_preview() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::MessageUpsert(LiveMessage::text(
        "url-1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "look at https://example.com/page".to_owned(),
        BASE_TS,
        false,
    )))
    .unwrap();
    drain_all(&mut app, &ctx);
    let (_, msg) =
        stored_messages(&app).iter().find(|(_, m)| m.body.contains("example.com")).unwrap();
    assert!(msg.link_preview.is_none(), "a received link must not be fetched");
}

/// The other half of B1: a preview the sender's client
/// attached to the message is carried through to the mirror
/// untouched, so it can render with no network call.
#[test]
pub(super) fn sender_attached_preview_reaches_the_mirror() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let mut live = LiveMessage::text(
        "prev-1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "look at https://example.com/page".to_owned(),
        BASE_TS,
        false,
    );
    live.link_preview = Some(backend::LivePreview {
        title: "Example Page".to_owned(),
        description: "A page about examples".to_owned(),
        url: "https://example.com/page".to_owned(),
        thumbnail: None,
    });
    tx.send(BackendEvent::MessageUpsert(live)).unwrap();
    drain_all(&mut app, &ctx);
    let (_, msg) =
        stored_messages(&app).iter().find(|(_, m)| m.body.contains("example.com")).unwrap();
    let preview = msg.link_preview.as_ref().expect("the attached preview survives");
    assert_eq!(preview.title, "Example Page");
    assert_eq!(preview.description, "A page about examples");
    assert_eq!(preview.url, "https://example.com/page");
}

/// Builds a view-once photo upsert whose body is its
/// caption, the way the backend delivered it before the D2
/// fix taught it not to promote the caption. The app must
/// stay safe whatever body a view-once message carries.
pub(super) fn view_once_photo(id: &str, caption: &str, ts: i64) -> LiveMessage {
    let mut live = LiveMessage::text(id, CHAT_JID, Some("Sender".to_owned()), caption, ts, false);
    live.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Photo,
        caption: caption.to_owned(),
        seconds: 0,
        size_bytes: 42_000,
    };
    live.view_once = true;
    live
}

/// Privacy finding D2: a view-once message's caption is part
/// of its sealed payload and must not reach the chat-list
/// preview, a notification popup (the lock screen), or the
/// archive. The preview and the popup body carry only the
/// generic placeholder; the archive row keeps the kind and
/// the view-once flag but no caption.
#[test]
pub(super) fn view_once_caption_stays_out_of_preview_popups_and_archive() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::MessageUpsert(view_once_photo("vo-1", "a secret caption", BASE_TS)))
        .unwrap();
    drain_all(&mut app, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(chat.preview, core::model::VIEW_ONCE_PREVIEW, "the preview is the placeholder");
    assert!(!chat.preview.contains("secret"), "the caption must not be the preview");

    // The popup plan with the preview toggle on and off: the
    // caption appears in neither. On shows the placeholder,
    // off the generic notice.
    let on =
        crate::notify::NotifySettings { messages: true, groups: true, sound: false, preview: true };
    let popups = crate::notify::plan_popups(on, &app.session.pending_notifications, None);
    assert_eq!(popups.len(), 1, "one popup for the one new message");
    assert_eq!(popups[0].1, core::model::VIEW_ONCE_PREVIEW);
    assert!(
        !popups[0].0.contains("secret") && !popups[0].1.contains("secret"),
        "the caption must not reach the popup: {popups:?}"
    );
    let off = crate::notify::NotifySettings { preview: false, ..on };
    let popups = crate::notify::plan_popups(off, &app.session.pending_notifications, None);
    assert_eq!(popups.len(), 1);
    assert_eq!(popups[0].1, "New message");

    // The archive row: kind + flag survive, the caption does not.
    let session = app.session.live.as_ref().unwrap();
    let stored = session.store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    let row = &stored.iter().find(|(m, _)| m.id == "vo-1").unwrap().0;
    assert_eq!(row.body, "", "the archived body must not be the caption");
    assert!(row.view_once, "the view-once flag survives archiving");
    match &row.kind {
        backend::LiveMessageKind::Media { caption, .. } => {
            assert_eq!(caption, "", "the archived kind must not carry the caption");
        }
        other => panic!("expected the media kind to survive, got {other:?}"),
    }
}

/// Privacy finding D13: opening a view-once message
/// persists the opened state with the message's stored
/// flags, so the archive load after a restart seeds the
/// opened set from it and the message never presents as
/// unopened again.
#[test]
pub(super) fn view_once_opened_state_persists_with_the_message() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::MessageUpsert(view_once_photo("vo-1", "a caption", BASE_TS))).unwrap();
    drain_all(&mut app, &ctx);
    let msg_id = message_id(CHAT_JID, "vo-1");

    app.mark_view_once_opened(msg_id);
    assert!(app.media.opened_view_once.contains(&msg_id), "the session set knows");

    let session = app.session.live.as_ref().unwrap();
    let stored = session.store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    let (_, flags) = stored.iter().find(|(m, _)| m.id == "vo-1").unwrap();
    assert_ne!(
        flags & store::FLAG_VIEW_ONCE_OPENED,
        0,
        "the opened state is persisted with the message's flags"
    );
}

/// A played voice note persists its played state with the
/// message's stored flags, so the archive load after a
/// restart seeds the played set from it and the note never
/// wears the unplayed dot again.
#[test]
pub(super) fn voice_played_state_persists_with_the_message() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::MessageUpsert(voice_message("vn-played", BASE_TS))).unwrap();
    drain_all(&mut app, &ctx);
    let msg_id = message_id(CHAT_JID, "vn-played");

    app.mark_voice_played(msg_id);
    assert!(app.media.played_voice.contains(&msg_id), "the session set knows");

    let session = app.session.live.as_ref().unwrap();
    let stored = session.store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    let (_, flags) = stored.iter().find(|(m, _)| m.id == "vn-played").unwrap();
    assert_ne!(flags & store::FLAG_PLAYED, 0, "the played state is persisted with the message's flags");
}

/// A photo upsert carrying its re-download reference, the
/// shape the backend now delivers for every photo whose wire
/// payload was complete.
pub(super) fn photo_message(id: &str, ts: i64, view_once: bool) -> LiveMessage {
    let mut live =
        LiveMessage::text(id, CHAT_JID, Some("Sender".to_owned()), String::new(), ts, false);
    live.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Photo,
        caption: String::new(),
        seconds: 0,
        size_bytes: 123_456,
    };
    live.view_once = view_once;
    live.photo_ref = Some(backend::PhotoRef {
        direct_path: "/v/t62.7118-24/photo.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![8u8; 32],
        file_enc_sha256: vec![9u8; 32],
        file_length: 123_456,
    });
    live
}

/// A voice-note upsert carrying its re-download reference,
/// the shape the backend delivers for every voice note whose
/// wire payload was complete.
pub(super) fn voice_message(id: &str, ts: i64) -> LiveMessage {
    let mut live =
        LiveMessage::text(id, CHAT_JID, Some("Sender".to_owned()), String::new(), ts, false);
    live.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Voice,
        caption: String::new(),
        seconds: 1,
        size_bytes: 4_096,
    };
    live.voice_ref = Some(backend::VoiceRef {
        direct_path: "/v/t62.7119-24/voice.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![8u8; 32],
        file_enc_sha256: vec![9u8; 32],
        file_length: 4_096,
    });
    live
}

/// A small real voice note, encoded in memory with the app's
/// own recorder encoder: a one-second tone in Ogg/Opus.
pub(super) fn voice_bytes() -> Vec<u8> {
    let pcm: Vec<i16> = (0..48_000)
        .map(|i| {
            let t = i as f64 / 48_000.0;
            ((t * 440.0 * std::f64::consts::TAU).sin() * 12_000.0) as i16
        })
        .collect();
    crate::recorder::encode_ogg_opus(&pcm).unwrap()
}

/// A small real image, encoded in memory, standing in for
/// fetched photo bytes.
pub(super) fn png_bytes() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([200, 40, 40, 255]));
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img).write_to(&mut buf, image::ImageFormat::Png).unwrap();
    buf.into_inner()
}

/// Turns the harness session into a real one: the harness
/// runs the fake backend (test mode, where the fixture photo
/// is the disclosed content), while the photo-fetch behaviour
/// under test is the real live session's.
pub(super) fn make_real(app: &mut App) {
    app.session.live.as_mut().unwrap().fake = false;
}

/// A real live session never paints the demo
/// fixture for a received photo. Before any fetch the tile is
/// Idle, the fetch command carries the archived reference,
/// and a second request while one is running sends nothing.
#[test]
pub(super) fn photo_fetch_sends_the_command_with_the_archived_reference() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(photo_message("ph-1", BASE_TS, false))).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "ph-1");

    assert_eq!(app.photo_tile(mid), crate::media::PhotoTile::Idle);
    app.ensure_photo_fetch(mid);
    assert_eq!(app.photo_tile(mid), crate::media::PhotoTile::Loading);
    match cmd_rx.try_recv() {
        Ok(BackendCommand::FetchPhoto { chat_jid, message_id, photo_ref }) => {
            assert_eq!(chat_jid, CHAT_JID);
            assert_eq!(message_id, "ph-1");
            let reference = photo_ref.expect("the archived reference rides along");
            assert_eq!(reference.direct_path, "/v/t62.7118-24/photo.enc");
            assert_eq!(reference.file_length, 123_456);
        }
        other => panic!("expected a FetchPhoto command, got {other:?}"),
    }
    app.ensure_photo_fetch(mid);
    assert!(cmd_rx.try_recv().is_err(), "a running fetch is not duplicated");
}

/// Fetched bytes become the message's own texture,
/// and the tile flips to Real. In the fake session the same
/// message would have painted the fixture instead (the mode
/// split the honesty rule draws).
#[test]
pub(super) fn photo_bytes_install_the_real_texture() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::MessageUpsert(photo_message("ph-1", BASE_TS, false))).unwrap();
    drain_all(&mut app, &ctx);
    let mid = message_id(CHAT_JID, "ph-1");
    assert_eq!(app.photo_tile(mid), crate::media::PhotoTile::Demo, "test mode fixture");

    make_real(&mut app);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    app.ensure_photo_fetch(mid);
    tx.send(BackendEvent::PhotoBytes {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "ph-1".to_owned(),
        bytes: png_bytes(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.media.textures.contains_key(&mid), "the real bytes are the texture now");
    assert!(!app.media.photo_fetch.contains_key(&mid), "the fetch state clears");
    assert_eq!(app.photo_tile(mid), crate::media::PhotoTile::Real);
}

/// A failed fetch marks the tile Failed (the
/// placeholder state), and bytes that do not decode fail the
/// same way. Neither path ever falls back to the demo photo
/// in a real session.
#[test]
pub(super) fn photo_fetch_failure_marks_the_tile_failed() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(photo_message("ph-1", BASE_TS, false))).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "ph-1");

    app.ensure_photo_fetch(mid);
    tx.send(BackendEvent::PhotoFetchFailed {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "ph-1".to_owned(),
        message: "Download failed.".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.photo_tile(mid), crate::media::PhotoTile::Failed);

    app.retry_photo_fetch(mid);
    assert_eq!(app.photo_tile(mid), crate::media::PhotoTile::Loading);
    tx.send(BackendEvent::PhotoBytes {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "ph-1".to_owned(),
        bytes: vec![1, 2, 3],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.photo_tile(mid),
        crate::media::PhotoTile::Failed,
        "undecodable bytes are a failed fetch, not a photo"
    );
    assert!(!app.media.textures.contains_key(&mid));
}

/// Pressing play on a live voice note fetches its
/// bytes with the archived reference riding along, and a
/// second press while the fetch runs sends nothing new.
#[test]
pub(super) fn voice_play_fetches_with_the_archived_reference() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(voice_message("vn-1", BASE_TS))).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "vn-1");

    app.toggle_voice(mid);
    assert_eq!(app.media.voice_fetch.get(&mid), Some(&crate::state::VoiceFetchState::Loading));
    match cmd_rx.try_recv() {
        Ok(BackendCommand::FetchVoice { chat_jid, message_id, voice_ref }) => {
            assert_eq!(chat_jid, CHAT_JID);
            assert_eq!(message_id, "vn-1");
            let reference = voice_ref.expect("the archived reference rides along");
            assert_eq!(reference.direct_path, "/v/t62.7119-24/voice.enc");
            assert_eq!(reference.file_length, 4_096);
        }
        other => panic!("expected a FetchVoice command, got {other:?}"),
    }
    app.toggle_voice(mid);
    assert!(cmd_rx.try_recv().is_err(), "a running fetch is not duplicated");
    assert!(app.media.voice_player.is_none(), "nothing plays before the bytes land");
}

/// Fetched voice bytes decode and start the real
/// playback engine (against the null sink on this machine);
/// the play gesture then pauses the engine itself.
#[test]
pub(super) fn voice_bytes_start_the_playback_engine() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    make_real(&mut app);
    app.media.voice_sink = crate::player::VoiceSink::Null;
    tx.send(BackendEvent::MessageUpsert(voice_message("vn-1", BASE_TS))).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "vn-1");

    app.toggle_voice(mid);
    tx.send(BackendEvent::VoiceBytes {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "vn-1".to_owned(),
        bytes: voice_bytes(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let player = app.media.voice_player.as_ref().expect("the engine session exists");
    assert_eq!(player.id, mid);
    assert!(player.is_playing(), "the engine is consuming the note");
    assert!(!app.media.voice_fetch.contains_key(&mid), "the fetch state clears");
    assert!(app.media.played_voice.contains(&mid), "playback starting records the note as played");

    app.toggle_voice(mid);
    let player = app.media.voice_player.as_ref().expect("the session survives a pause");
    assert!(!player.is_playing(), "the pause reaches the engine");
}

/// A failed fetch and bytes that do not decode both
/// fail the note honestly: a Failed state and a spoken reason,
/// never a player animating over silence.
#[test]
pub(super) fn voice_failures_mark_the_note_failed() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    make_real(&mut app);
    app.media.voice_sink = crate::player::VoiceSink::Null;
    tx.send(BackendEvent::MessageUpsert(voice_message("vn-1", BASE_TS))).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "vn-1");

    app.toggle_voice(mid);
    tx.send(BackendEvent::VoiceFetchFailed {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "vn-1".to_owned(),
        message: "Download failed.".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.media.voice_fetch.get(&mid), Some(&crate::state::VoiceFetchState::Failed));
    assert!(app.media.voice_player.is_none());
    assert_eq!(app.notice_str(), Some("Download failed."));

    // Retrying fetches again; undecodable bytes fail the same
    // way instead of playing.
    app.toggle_voice(mid);
    assert_eq!(app.media.voice_fetch.get(&mid), Some(&crate::state::VoiceFetchState::Loading));
    tx.send(BackendEvent::VoiceBytes {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "vn-1".to_owned(),
        bytes: vec![1, 2, 3],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.media.voice_fetch.get(&mid),
        Some(&crate::state::VoiceFetchState::Failed),
        "undecodable bytes are a failed fetch, not playback"
    );
    assert!(app.media.voice_player.is_none());
    assert!(app.shell.notice.is_some(), "the decode failure is said out loud");
}

/// In demo (test) mode a voice note has no audio
/// behind it, so pressing play states that plainly and starts
/// nothing: no fetch, no player, no simulated playhead.
#[test]
pub(super) fn demo_voice_press_states_unavailable() {
    let (mut app, _tx, _ctx, cmd_rx) = live_app();
    app.session.live = None;
    app.session.live_mode = false;
    app.toggle_voice(42);
    assert_eq!(app.media.voice_fetch.get(&42), Some(&crate::state::VoiceFetchState::Failed));
    assert!(app.media.voice_player.is_none());
    assert_eq!(app.notice_str(), Some(crate::i18n::t("voice.demo_unavailable").as_str()));
    assert!(cmd_rx.try_recv().is_err(), "no fetch leaves a sessionless app");
}

/// Closing the viewer on a
/// view-once photo whose real pixels were never shown does
/// NOT spend the view. The opened set stays empty, the user
/// is told, and the archived re-download reference survives
/// so the photo can still be opened later.
#[test]
pub(super) fn view_once_close_without_shown_pixels_keeps_the_view() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(photo_message("vo-ph", BASE_TS, true))).unwrap();
    drain_all(&mut app, &ctx);
    let mid = message_id(CHAT_JID, "vo-ph");
    app.media.viewing_photo = Some(mid);

    app.close_photo_viewer(mid, true);
    assert!(!app.media.opened_view_once.contains(&mid), "an unshown photo has not been viewed");
    assert!(app.shell.notice.is_some(), "the kept view is said out loud");
    assert!(app.media.viewing_photo.is_none(), "the viewer still closes");
    let session = app.session.live.as_ref().unwrap();
    assert!(session.photo_refs.contains_key(&mid), "the reference survives for a retry");
    let stored = session.store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    let row = &stored.iter().find(|(m, _)| m.id == "vo-ph").unwrap().0;
    assert!(row.photo_ref.is_some(), "the archived reference survives too");
}

/// Once the real pixels were
/// actually painted, closing spends the view, and the spend
/// is complete: the opened state persists, the decoded pixels
/// are dropped, and the re-download reference is removed from
/// the session and the archive, so the photo cannot be
/// brought back.
#[test]
pub(super) fn view_once_close_after_shown_pixels_spends_the_view() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(photo_message("vo-ph", BASE_TS, true))).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "vo-ph");

    app.ensure_photo_fetch(mid);
    tx.send(BackendEvent::PhotoBytes {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "vo-ph".to_owned(),
        bytes: png_bytes(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.media.textures.contains_key(&mid));
    // The viewer painted the real pixels during this viewing.
    app.media.view_once_shown = Some(mid);
    app.media.viewing_photo = Some(mid);

    app.close_photo_viewer(mid, true);
    assert!(app.media.opened_view_once.contains(&mid), "the view is spent");
    assert!(!app.media.textures.contains_key(&mid), "the pixels are dropped");
    let session = app.session.live.as_ref().unwrap();
    assert!(!session.photo_refs.contains_key(&mid), "the session reference is dropped");
    let stored = session.store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    let (row, flags) = stored.iter().find(|(m, _)| m.id == "vo-ph").unwrap();
    assert_ne!(flags & store::FLAG_VIEW_ONCE_OPENED, 0, "the spend persists");
    assert!(row.photo_ref.is_none(), "the archived reference is dropped");
}

/// The mode split, pinned from the other side: in test mode
/// the fixture photo is the content, so closing the viewer on
/// a view-once photo spends the view exactly as before.
#[test]
pub(super) fn view_once_close_in_test_mode_still_spends_the_view() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::MessageUpsert(photo_message("vo-ph", BASE_TS, true))).unwrap();
    drain_all(&mut app, &ctx);
    let mid = message_id(CHAT_JID, "vo-ph");
    app.media.viewing_photo = Some(mid);
    app.close_photo_viewer(mid, true);
    assert!(app.media.opened_view_once.contains(&mid));
}

/// A small real JPEG, encoded in memory, standing in for a
/// video's wire thumbnail bytes.
pub(super) fn jpeg_bytes() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(4, 3, image::Rgba([40, 120, 200, 255]));
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img).write_to(&mut buf, image::ImageFormat::Jpeg).unwrap();
    buf.into_inner()
}

/// A video upsert carrying its re-download reference and,
/// optionally, its embedded thumbnail: the shape the backend
/// now delivers for every video whose wire payload was
/// complete.
pub(super) fn video_message(id: &str, ts: i64, view_once: bool, with_thumb: bool) -> LiveMessage {
    let mut live =
        LiveMessage::text(id, CHAT_JID, Some("Sender".to_owned()), String::new(), ts, false);
    live.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Video,
        caption: String::new(),
        seconds: 1,
        size_bytes: 3_992,
    };
    live.view_once = view_once;
    live.video_ref = Some(backend::VideoRef {
        direct_path: "/v/t62.7118-24/video.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![8u8; 32],
        file_enc_sha256: vec![9u8; 32],
        file_length: 3_992,
    });
    if with_thumb {
        live.video_thumbnail = Some(jpeg_bytes());
    }
    live
}

/// A video's tile is its own wire thumbnail when
/// those bytes arrived with the message, and the neutral
/// tile when they did not. There is no third option: no mode
/// ever paints a generated picture for a video.
#[test]
pub(super) fn video_tile_is_the_wire_thumbnail_or_neutral() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(video_message("vid-1", BASE_TS, false, true))).unwrap();
    tx.send(BackendEvent::MessageUpsert(video_message("vid-2", BASE_TS + 1, false, false)))
        .unwrap();
    drain_all(&mut app, &ctx);
    let with = message_id(CHAT_JID, "vid-1");
    let without = message_id(CHAT_JID, "vid-2");
    assert_eq!(app.video_tile(with), crate::media::VideoTile::Thumb);
    assert_eq!(app.video_tile(without), crate::media::VideoTile::Neutral);
    // The thumbnail decodes into a real texture, and the
    // tile learns the frame's aspect from the poster (the
    // fixture JPEG is 4:3).
    let tex = App::video_thumb_texture(&mut app.media, app.session.live.as_ref(), &ctx, with);
    let (_tex_id, aspect) = tex.expect("the wire thumbnail decodes");
    assert!((aspect - 4.0 / 3.0).abs() < 0.01, "poster aspect was {aspect}");
    assert!(app.media.video_textures.contains_key(&with));
    // The archived copy round-trips too (later sessions).
    let stored =
        app.session.live.as_ref().unwrap().store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    let row = &stored.iter().find(|(m, _)| m.id == "vid-1").unwrap().0;
    assert_eq!(row.video_thumbnail.as_deref(), Some(jpeg_bytes().as_slice()));
    assert!(row.video_ref.is_some());
}

/// Pressing play on a live video fetches its bytes
/// with the archived reference riding along (and the
/// view-once discipline for a view-once video); the route
/// tracks the fetch state, and a second request while one
/// runs sends nothing.
#[test]
pub(super) fn video_fetch_sends_the_command_with_the_archived_reference() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(video_message("vid-1", BASE_TS, false, true))).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "vid-1");

    assert_eq!(app.video_play_route(mid), crate::media::VideoPlayRoute::Idle);
    app.ensure_video_fetch(mid, false);
    assert_eq!(app.video_play_route(mid), crate::media::VideoPlayRoute::Loading);
    match cmd_rx.try_recv() {
        Ok(BackendCommand::FetchVideo { chat_jid, message_id, video_ref, view_once }) => {
            assert_eq!(chat_jid, CHAT_JID);
            assert_eq!(message_id, "vid-1");
            assert!(!view_once, "a regular video fetches to a cache file");
            let reference = video_ref.expect("the archived reference rides along");
            assert_eq!(reference.direct_path, "/v/t62.7118-24/video.enc");
            assert_eq!(reference.file_length, 3_992);
        }
        other => panic!("expected a FetchVideo command, got {other:?}"),
    }
    app.ensure_video_fetch(mid, false);
    assert!(cmd_rx.try_recv().is_err(), "a running fetch is not duplicated");

    // The landed file flips the route to Ready (the
    // route checks the cached file still exists, so the
    // fixture path is a real file).
    std::fs::write("/tmp/whatNext-test-video.mp4", b"video").unwrap();
    tx.send(BackendEvent::VideoReady {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "vid-1".to_owned(),
        path: "/tmp/whatNext-test-video.mp4".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.video_play_route(mid), crate::media::VideoPlayRoute::Ready);
    assert_eq!(
        app.media.video_files.get(&mid).map(String::as_str),
        Some("/tmp/whatNext-test-video.mp4")
    );
}

/// A failed video fetch marks the route Failed and
/// a retry runs the fetch again.
#[test]
pub(super) fn video_fetch_failure_marks_the_route_failed() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(video_message("vid-1", BASE_TS, false, false))).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "vid-1");

    app.ensure_video_fetch(mid, false);
    tx.send(BackendEvent::VideoFetchFailed {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "vid-1".to_owned(),
        message: "Download failed.".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.video_play_route(mid), crate::media::VideoPlayRoute::Failed);
    app.retry_video_fetch(mid, false);
    assert_eq!(app.video_play_route(mid), crate::media::VideoPlayRoute::Loading);
}

/// Row 22: a video whose payload carried no embedded
/// thumbnail fetches its hosted poster with the archived
/// reference riding along; the landed poster becomes the
/// message's thumbnail in the session and in the archive,
/// and the wire dimensions seed alongside.
#[test]
pub(super) fn poster_fetch_lands_as_the_videos_thumbnail() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    make_real(&mut app);
    let mut live = video_message("vid-p", BASE_TS, false, false);
    live.poster_ref = Some(backend::PosterRef {
        direct_path: "/v/t62.7118-24/poster.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![11u8; 32],
        file_enc_sha256: vec![12u8; 32],
    });
    live.video_width = Some(1280);
    live.video_height = Some(720);
    tx.send(BackendEvent::MessageUpsert(live)).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "vid-p");
    {
        let session = app.session.live.as_ref().unwrap();
        assert!(session.poster_refs.contains_key(&mid), "the poster reference is seeded");
        assert_eq!(session.video_dims.get(&mid), Some(&(1280, 720)));
    }
    assert_eq!(app.video_tile(mid), crate::media::VideoTile::Neutral);

    app.ensure_poster_fetch(mid);
    match cmd_rx.try_recv() {
        Ok(BackendCommand::FetchVideoPoster { chat_jid, message_id, poster_ref }) => {
            assert_eq!(chat_jid, CHAT_JID);
            assert_eq!(message_id, "vid-p");
            let reference = poster_ref.expect("the archived reference rides along");
            assert_eq!(reference.direct_path, "/v/t62.7118-24/poster.enc");
        }
        other => panic!("expected a FetchVideoPoster command, got {other:?}"),
    }
    app.ensure_poster_fetch(mid);
    assert!(cmd_rx.try_recv().is_err(), "a running poster fetch is not duplicated");

    tx.send(BackendEvent::VideoPosterBytes {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "vid-p".to_owned(),
        bytes: jpeg_bytes(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.video_tile(mid), crate::media::VideoTile::Thumb);
    assert!(!app.media.poster_fetch.contains_key(&mid), "the fetch state clears on landing");
    let stored =
        app.session.live.as_ref().unwrap().store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    let row = &stored.iter().find(|(m, _)| m.id == "vid-p").unwrap().0;
    assert_eq!(
        row.video_thumbnail.as_deref(),
        Some(jpeg_bytes().as_slice()),
        "the poster is archived as the video's thumbnail"
    );
}

/// Row 22: a failed poster fetch is recorded and quiet: the
/// tile stays neutral and no notice fires.
#[test]
pub(super) fn poster_fetch_failure_stays_neutral() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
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
    app.ensure_poster_fetch(mid);
    // Whatever the harness raised before is not this test's
    // concern; the failure event must add nothing.
    app.shell.notice = None;
    tx.send(BackendEvent::VideoPosterFetchFailed {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "vid-p".to_owned(),
        message: "Download failed.".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.media.poster_fetch.get(&mid), Some(&crate::state::PhotoFetchState::Failed));
    assert_eq!(app.video_tile(mid), crate::media::VideoTile::Neutral);
    assert!(app.shell.notice.is_none(), "a poster failure never raises a notice");
}

pub(super) fn sticker_message(id: &str, view_once: bool) -> LiveMessage {
    let mut live =
        LiveMessage::text(id, CHAT_JID, Some("Sender".to_owned()), String::new(), BASE_TS, false);
    live.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Sticker,
        caption: String::new(),
        seconds: 0,
        size_bytes: 12_345,
    };
    live.view_once = view_once;
    live.sticker_ref = Some(backend::StickerRef {
        direct_path: "/v/t62.7118-24/sticker.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![8u8; 32],
        file_enc_sha256: vec![9u8; 32],
        file_length: 12_345,
    });
    live
}

/// An audio file (no ptt flag) converts to the audio card
/// kind with its format label, duration and size, never to
/// the voice-note kind.
#[test]
pub(super) fn audio_file_converts_to_an_audio_card() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    make_real(&mut app);
    let mut live = LiveMessage::text(
        "aud-1",
        CHAT_JID,
        Some("Sender".to_owned()),
        String::new(),
        BASE_TS,
        false,
    );
    live.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Audio,
        caption: "MP3 audio file".to_owned(),
        seconds: 83,
        size_bytes: 1_234_567,
    };
    tx.send(BackendEvent::MessageUpsert(live)).unwrap();
    drain_all(&mut app, &ctx);
    let want = message_id(CHAT_JID, "aud-1");
    let (_, msg) = stored_messages(&app).iter().find(|(_, m)| m.id == want).unwrap();
    match &msg.kind {
        core::model::MessageKind::Audio { secs, name, size_bytes } => {
            assert_eq!(*secs, 83);
            assert_eq!(name, "MP3 audio file");
            assert_eq!(*size_bytes, 1_234_567);
        }
        other => panic!("an audio file must convert to the audio card, got {other:?}"),
    }
}

/// A document converts with its own name and page count
/// from the message's document fields, its real size in
/// bytes, and its caption as the body.
#[test]
pub(super) fn document_message_carries_its_own_metadata() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    make_real(&mut app);
    let mut live = LiveMessage::text(
        "doc-1",
        CHAT_JID,
        Some("Sender".to_owned()),
        "the quarterly report".to_owned(),
        BASE_TS,
        false,
    );
    live.kind = backend::LiveMessageKind::Media {
        media: backend::MediaKind::Document,
        caption: "the quarterly report".to_owned(),
        seconds: 0,
        size_bytes: 54_321,
    };
    live.document_name = Some("report.pdf".to_owned());
    live.document_page_count = Some(12);
    tx.send(BackendEvent::MessageUpsert(live)).unwrap();
    drain_all(&mut app, &ctx);
    let want = message_id(CHAT_JID, "doc-1");
    let (_, msg) = stored_messages(&app).iter().find(|(_, m)| m.id == want).unwrap();
    match &msg.kind {
        core::model::MessageKind::Document { name, size_bytes, page_count } => {
            assert_eq!(name, "report.pdf");
            assert_eq!(*size_bytes, 54_321);
            assert_eq!(*page_count, Some(12));
        }
        other => panic!("expected the document kind, got {other:?}"),
    }
    assert_eq!(msg.body, "the quarterly report");
}

/// A failed sticker fetch is retried on demand, like a
/// failed photo's: the retry sends the fetch command again
/// with the archived reference.
#[test]
pub(super) fn failed_sticker_retries_on_demand() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(sticker_message("stk-1", false))).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "stk-1");
    app.ensure_sticker_fetch(mid);
    // Other commands may already be queued; scan for the
    // fetch instead of assuming it is next.
    let mut sent_fetch = false;
    while let Ok(cmd) = cmd_rx.try_recv() {
        if matches!(cmd, BackendCommand::FetchSticker { ref message_id, .. } if message_id.as_str() == "stk-1")
        {
            sent_fetch = true;
            break;
        }
    }
    assert!(sent_fetch, "the first fetch command is sent");
    tx.send(BackendEvent::StickerFetchFailed {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "stk-1".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.sticker_tile(mid), crate::media::PhotoTile::Failed);
    app.retry_sticker_fetch(mid);
    assert_eq!(app.sticker_tile(mid), crate::media::PhotoTile::Loading);
    // A presence subscription for the open chat may be
    // queued ahead of the retry; scan for it.
    let mut retry_ref = None;
    while let Ok(cmd) = cmd_rx.try_recv() {
        if let BackendCommand::FetchSticker { sticker_ref, .. } = cmd {
            retry_ref = Some(sticker_ref);
            break;
        }
    }
    let reference =
        retry_ref.flatten().expect("the retry sends a FetchSticker with the archived reference");
    assert_eq!(reference.direct_path, "/v/t62.7118-24/sticker.enc");
}

/// A view-once sticker's view is spent when its bytes land
/// as a paintable picture: the opened state is recorded and
/// the archived reference is dropped.
#[test]
pub(super) fn view_once_sticker_spends_when_its_bytes_land() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(sticker_message("stk-vo", true))).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "stk-vo");
    tx.send(BackendEvent::StickerBytes {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "stk-vo".to_owned(),
        bytes: jpeg_bytes(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.media.opened_view_once.contains(&mid), "the spend is recorded");
    let session = app.session.live.as_ref().unwrap();
    assert!(!session.sticker_refs.contains_key(&mid), "the session reference is dropped");
    let stored = session.store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    let row = &stored.iter().find(|(m, _)| m.id == "stk-vo").unwrap().0;
    assert_eq!(row.sticker_ref, None, "the archived reference is dropped");
}

/// The badge hangs on the envelope's asserted tier, not
/// on the certified name: a usync answer and a history
/// payload can both prove the name (every business
/// account holds one) without badging the chat, a lower
/// asserted tier does not badge either, and only the top
/// tier sets the flag the list and the header paint from.
#[test]
pub(super) fn verified_badge_requires_the_top_tier() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    make_real(&mut app);
    let chat_id = jid_id(CHAT_JID);
    app.chatlist.chats.push(to_chat(&backend::LiveChat {
        jid: CHAT_JID.to_owned(),
        kind: backend::LiveChatKind::Dm,
        title: "Sender".to_owned(),
        preview: String::new(),
        preview_sender: None,
        timestamp: BASE_TS,
        unread: 0,
        unread_reported: false,
        pinned: false,
        archived: false,
        locked: false,
        muted: false,
        mute_until: 0,
        parent_jid: None,
        is_parent: false,
        from_history: false,
        ephemeral_secs: 0,
    }));
    {
        let session = app.session.live.as_mut().unwrap();
        session.jids.insert(chat_id, CHAT_JID.to_owned());
    }
    // The ask goes out once per identity.
    app.ensure_verified_name(CHAT_JID);
    app.ensure_verified_name(CHAT_JID);
    let asks =
        cmd_rx.try_iter().filter(|c| matches!(c, BackendCommand::FetchVerifiedName { .. })).count();
    assert_eq!(asks, 1, "one verified-name ask per identity per session");
    tx.send(BackendEvent::VerifiedNameResult {
        jid: CHAT_JID.to_owned(),
        name: Some("Toko Berkah".to_owned()),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    app.apply_verified_badges();
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert!(
        !chat.verified,
        "a proven certified name alone does not badge: every business account holds one"
    );
    // A history payload stating the name seeds the book
    // too, and still does not badge without a tier.
    let mut live = LiveMessage::text(
        "biz-1",
        CHAT_JID,
        Some("Toko Berkah".to_owned()),
        "promo today",
        BASE_TS,
        false,
    );
    live.sender_jid = Some(CHAT_JID.to_owned());
    live.sender_verified_name = Some("Toko Berkah".to_owned());
    tx.send(BackendEvent::MessageUpsert(live)).unwrap();
    drain_all(&mut app, &ctx);
    {
        let session = app.session.live.as_ref().unwrap();
        assert_eq!(session.verified_names.get(CHAT_JID).map(String::as_str), Some("Toko Berkah"));
    }
    app.apply_verified_badges();
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert!(!chat.verified, "the name in the book is not the badge");
    // A lower asserted tier does not badge either.
    let mut low = LiveMessage::text(
        "biz-2",
        CHAT_JID,
        Some("Toko Berkah".to_owned()),
        "still not verified",
        BASE_TS,
        false,
    );
    low.sender_jid = Some(CHAT_JID.to_owned());
    low.sender_verified_level = Some("low".to_owned());
    tx.send(BackendEvent::MessageUpsert(low)).unwrap();
    drain_all(&mut app, &ctx);
    app.apply_verified_badges();
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert!(!chat.verified, "a low asserted tier is not the badge");
    // The top tier badges.
    let mut high = LiveMessage::text(
        "biz-3",
        CHAT_JID,
        Some("Toko Berkah".to_owned()),
        "verified at last",
        BASE_TS,
        false,
    );
    high.sender_jid = Some(CHAT_JID.to_owned());
    high.sender_verified_level = Some("high".to_owned());
    tx.send(BackendEvent::MessageUpsert(high)).unwrap();
    drain_all(&mut app, &ctx);
    app.apply_verified_badges();
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert!(chat.verified, "the top asserted tier badges the chat");
    // A later assertion below the top tier retracts the
    // badge within the same session: the
    // book holds the latest word, not a ratchet.
    let mut downgraded = LiveMessage::text(
        "biz-4",
        CHAT_JID,
        Some("Toko Berkah".to_owned()),
        "tier dropped",
        BASE_TS,
        false,
    );
    downgraded.sender_jid = Some(CHAT_JID.to_owned());
    downgraded.sender_verified_level = Some("low".to_owned());
    tx.send(BackendEvent::MessageUpsert(downgraded)).unwrap();
    drain_all(&mut app, &ctx);
    app.apply_verified_badges();
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert!(!chat.verified, "a later low assertion retracts the badge");
}

/// The level book is keyed by the form the
/// envelope carried, and the chat is keyed by the person's
/// other form once the session knows the pairing: the
/// badge read follows the counterpart forms instead of
/// missing, and a downgrade asserted under the exact form
/// still retracts a badge the counterpart form granted.
#[test]
pub(super) fn verified_badge_resolves_the_assertion_across_jid_forms() {
    const LID_JID: &str = "123456789012345@lid";
    let (mut app, _tx, _ctx, _cmd_rx) = live_app();
    make_real(&mut app);
    let chat_id = jid_id(CHAT_JID);
    app.chatlist.chats.push(to_chat(&backend::LiveChat {
        jid: CHAT_JID.to_owned(),
        kind: backend::LiveChatKind::Dm,
        title: "Sender".to_owned(),
        preview: String::new(),
        preview_sender: None,
        timestamp: BASE_TS,
        unread: 0,
        unread_reported: false,
        pinned: false,
        archived: false,
        locked: false,
        muted: false,
        mute_until: 0,
        parent_jid: None,
        is_parent: false,
        from_history: false,
        ephemeral_secs: 0,
    }));
    {
        let session = app.session.live.as_mut().unwrap();
        session.jids.insert(chat_id, CHAT_JID.to_owned());
        // The pairing, as a saved-contacts report teaches
        // it: the LID form maps to the PN canonical.
        session.saved_contact_forms.insert(LID_JID.to_owned(), CHAT_JID.to_owned());
        // The only assertion arrived under the LID form.
        session.verified_levels.insert(LID_JID.to_owned(), "high".to_owned());
    }
    app.apply_verified_badges();
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert!(chat.verified, "the LID-form top-tier assertion badges the PN-keyed chat");
    // A downgrade under the chat's own form retracts it:
    // the exact form is read first.
    app.session
        .live
        .as_mut()
        .unwrap()
        .verified_levels
        .insert(CHAT_JID.to_owned(), "low".to_owned());
    app.apply_verified_badges();
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert!(!chat.verified, "the exact-form downgrade retracts the badge");
}

/// The tier fold covers the exact form
/// too. A downgrade asserted under the counterpart form
/// withholds the badge while the exact form's older
/// top-tier entry stands: the tier is one account-level
/// assertion, and the badge hangs on it being
/// unambiguous, not on which form happens to be read
/// first.
#[test]
pub(super) fn verified_badge_withholds_on_a_counterpart_downgrade() {
    const LID_JID: &str = "123456789012345@lid";
    let (mut app, _tx, _ctx, _cmd_rx) = live_app();
    make_real(&mut app);
    let chat_id = jid_id(CHAT_JID);
    app.chatlist.chats.push(to_chat(&backend::LiveChat {
        jid: CHAT_JID.to_owned(),
        kind: backend::LiveChatKind::Dm,
        title: "Sender".to_owned(),
        preview: String::new(),
        preview_sender: None,
        timestamp: BASE_TS,
        unread: 0,
        unread_reported: false,
        pinned: false,
        archived: false,
        locked: false,
        muted: false,
        mute_until: 0,
        parent_jid: None,
        is_parent: false,
        from_history: false,
        ephemeral_secs: 0,
    }));
    {
        let session = app.session.live.as_mut().unwrap();
        session.jids.insert(chat_id, CHAT_JID.to_owned());
        session.saved_contact_forms.insert(LID_JID.to_owned(), CHAT_JID.to_owned());
        // The exact form asserts the top tier; the
        // counterpart form's latest word is a downgrade.
        session.verified_levels.insert(CHAT_JID.to_owned(), "high".to_owned());
        session.verified_levels.insert(LID_JID.to_owned(), "low".to_owned());
    }
    app.apply_verified_badges();
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert!(!chat.verified, "a counterpart downgrade withholds the badge");
    // Once the counterpart form asserts the top tier
    // too, the assertion is unambiguous and badges.
    app.session
        .live
        .as_mut()
        .unwrap()
        .verified_levels
        .insert(LID_JID.to_owned(), "high".to_owned());
    app.apply_verified_badges();
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert!(chat.verified, "agreement at the top tier badges the chat");
}

/// The info dock's header resolves its
/// title through the shared display_chat_title, the
/// resolution the panel hands the header before painting
/// it, so the self chat reads "<own name> (You)" in the
/// dock like on every other surface, where it previously
/// painted the stored title raw.
#[test]
pub(super) fn self_chat_dock_title_carries_the_you_suffix() {
    let (mut app, _tx, _ctx, _cmd_rx) = live_app();
    app.panels.my_profile.name = "Rifan".to_owned();
    let own_jid = backend::fake::FAKE_OWN_JID;
    let live_chat = |jid: &str, title: &str| backend::LiveChat {
        jid: jid.to_owned(),
        kind: backend::LiveChatKind::Dm,
        title: title.to_owned(),
        preview: String::new(),
        preview_sender: None,
        timestamp: BASE_TS,
        unread: 0,
        unread_reported: false,
        pinned: false,
        archived: false,
        locked: false,
        muted: false,
        mute_until: 0,
        parent_jid: None,
        is_parent: false,
        from_history: false,
        ephemeral_secs: 0,
    };
    let self_chat = to_chat(&live_chat(own_jid, "+10000000000"));
    app.session.live.as_mut().unwrap().jids.insert(jid_id(own_jid), own_jid.to_owned());
    assert_eq!(app.display_chat_title(&self_chat), "Rifan (You)", "the self chat's dock title");
    let other = to_chat(&live_chat(CHAT_JID, "Sender"));
    app.session.live.as_mut().unwrap().jids.insert(jid_id(CHAT_JID), CHAT_JID.to_owned());
    assert_eq!(app.display_chat_title(&other), "Sender", "another chat keeps its stored title");
}

/// View-once video bytes land in memory (never a
/// file), the player starts from them and presents a real
/// decoded frame of the actual video. This is the fake
/// session's flow: a real linked session never serves
/// view-once bytes at all (see the refusal test below),
/// so the player-from-bytes path is exercised where it
/// remains reachable.
#[test]
pub(super) fn view_once_video_bytes_start_a_real_player() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    tx.send(BackendEvent::MessageUpsert(video_message("vid-vo", BASE_TS, true, true))).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "vid-vo");

    app.ensure_video_fetch(mid, true);
    match cmd_rx.try_recv() {
        Ok(BackendCommand::FetchVideo { view_once, .. }) => {
            assert!(view_once, "a view-once video fetches into memory only");
        }
        other => panic!("expected a FetchVideo command, got {other:?}"),
    }
    tx.send(BackendEvent::VideoBytes {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "vid-vo".to_owned(),
        bytes: include_bytes!("../../../testdata/tiny.mp4").to_vec(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.media.video_bytes.contains_key(&mid), "the bytes are held in memory");
    assert!(!app.media.video_files.contains_key(&mid), "never as a file");
    assert_eq!(app.video_play_route(mid), crate::media::VideoPlayRoute::Ready);

    app.start_video_player(mid, 1);
    let player = app.media.video_player.as_ref().expect("the player started");
    assert_eq!(player.key, mid);
    // Pump the app-side handle until the worker presents the
    // first real frame.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        let presented = {
            let player = app.media.video_player.as_mut().unwrap();
            player.pump();
            player.current.is_some()
        };
        if presented {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "the first frame never arrived");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let player = app.media.video_player.as_ref().unwrap();
    let frame = player.current.as_ref().unwrap();
    assert_eq!((frame.width, frame.height), (128, 96));
    assert_eq!(frame.pts, 0.0);
}

/// In a real linked session a view-once video is never
/// fetched: WhatsApp does not serve view-once content to
/// linked devices, so neither the video fetch nor the
/// poster fetch dispatches a command, and the bubble
/// stays the unavailable placeholder.
#[test]
pub(super) fn view_once_video_fetch_is_refused_in_a_real_session() {
    let (mut app, tx, ctx, cmd_rx) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(video_message("vid-vo", BASE_TS, true, true))).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let mid = message_id(CHAT_JID, "vid-vo");

    app.ensure_video_fetch(mid, true);
    assert!(
        cmd_rx.try_recv().is_err(),
        "no FetchVideo command may leave for view-once content in a real session"
    );
    app.ensure_poster_fetch(mid);
    assert!(
        cmd_rx.try_recv().is_err(),
        "no FetchVideoPoster command may leave for view-once content in a real session"
    );
}

/// Closing the
/// viewer on a view-once video whose real content was never
/// presented does NOT spend the view. The reference and the
/// thumbnail survive, in the session and in the archive.
#[test]
pub(super) fn view_once_video_close_without_presentation_keeps_the_view() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(video_message("vid-vo", BASE_TS, true, true))).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    app.sync_conversation();
    let mid = message_id(CHAT_JID, "vid-vo");
    app.media.viewing_photo = Some(mid);

    app.close_photo_viewer(mid, true);
    assert!(!app.media.opened_view_once.contains(&mid), "an unpresented video has not been viewed");
    assert!(app.shell.notice.is_some(), "the kept view is said out loud");
    assert_eq!(app.notice_str(), Some(crate::i18n::t("video.view_once_not_loaded").as_str()));
    let session = app.session.live.as_ref().unwrap();
    assert!(session.video_refs.contains_key(&mid), "the reference survives for a retry");
    assert!(session.video_thumbs.contains_key(&mid), "the thumbnail survives too");
    let stored = session.store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    let row = &stored.iter().find(|(m, _)| m.id == "vid-vo").unwrap().0;
    assert!(row.video_ref.is_some(), "the archived reference survives");
    assert!(row.video_thumbnail.is_some(), "the archived thumbnail survives");
}

/// Once the video's real content
/// was presented in the viewer, closing spends the view
/// completely: the opened state persists, the in-memory
/// bytes are dropped, and the reference and thumbnail are
/// removed from the session and the archive.
#[test]
pub(super) fn view_once_video_close_after_presentation_spends_the_view() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(video_message("vid-vo", BASE_TS, true, true))).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    app.sync_conversation();
    let mid = message_id(CHAT_JID, "vid-vo");
    app.media.video_bytes.insert(mid, vec![1, 2, 3]);
    // The viewer presented the video's real thumbnail during
    // this viewing.
    app.media.video_presented = Some(mid);
    app.media.viewing_photo = Some(mid);

    app.close_photo_viewer(mid, true);
    assert!(app.media.opened_view_once.contains(&mid), "the view is spent");
    assert!(!app.media.video_bytes.contains_key(&mid), "the in-memory bytes are dropped");
    assert!(app.media.video_presented.is_none(), "the presentation record clears");
    let session = app.session.live.as_ref().unwrap();
    assert!(!session.video_refs.contains_key(&mid), "the session reference is dropped");
    assert!(!session.video_thumbs.contains_key(&mid), "the session thumbnail is dropped");
    let stored = session.store.as_ref().unwrap().messages(CHAT_JID).unwrap();
    let (row, flags) = stored.iter().find(|(m, _)| m.id == "vid-vo").unwrap();
    assert_ne!(flags & store::FLAG_VIEW_ONCE_OPENED, 0, "the spend persists");
    assert!(row.video_ref.is_none(), "the archived reference is dropped");
    assert!(row.video_thumbnail.is_none(), "the archived thumbnail is dropped");
}

/// Without a live session there is nothing to
/// play: the route is the honest test-mode answer and no
/// fetch is ever sent.
#[test]
pub(super) fn video_route_without_a_session_is_demo_unavailable() {
    let (mut app, _tx, _ctx, cmd_rx) = live_app();
    app.session.live = None;
    app.session.live_mode = false;
    assert_eq!(app.video_play_route(42), crate::media::VideoPlayRoute::DemoUnavailable);
    app.ensure_video_fetch(42, false);
    assert!(cmd_rx.try_recv().is_err(), "no fetch leaves a sessionless app");
    assert!(!app.media.video_fetch.contains_key(&42));
}

/// Privacy finding C6: backend error text is largely library
/// Display output and can embed server-supplied strings,
/// phone numbers, and secret shapes. The surfaces that
/// display it (the notice banner, the pre-link status line)
/// must receive the scrubbed form.
#[test]
pub(super) fn backend_error_text_is_scrubbed_before_display() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    // Pre-link, so the status line takes the message too.
    app.session.live.as_mut().unwrap().status = LinkStatus::Starting;
    tx.send(BackendEvent::Error {
        message: "server refused the call from +62 812-3456-7890, token=zzz999888".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let notice = app.notice_str().expect("the error surfaces as a notice");
    assert!(!notice.contains("812-3456"), "phone leaked into the notice: {notice}");
    assert!(!notice.contains("zzz999888"), "secret leaked into the notice: {notice}");
    let status = app.session.live.as_ref().unwrap().status.label();
    assert!(!status.contains("812-3456"), "phone leaked into the status line: {status}");
    assert!(!status.contains("zzz999888"), "secret leaked into the status line: {status}");
}

/// The other half of C6: a plain error string with no secret
/// or phone shapes (the shape of the app's own authored
/// errors) reaches the notice banner byte-identical.
#[test]
pub(super) fn plain_backend_error_text_is_displayed_unchanged() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    tx.send(BackendEvent::Error { message: "The group settings could not be changed.".to_owned() })
        .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(app.notice_str(), Some("The group settings could not be changed."));
}

/// The removal-refresh path (delete-for-me, clear, expiry)
/// recomputes the preview from the mirror: falling back to
/// a view-once message must yield its placeholder, not the
/// caption its mirror body still carries for the viewer,
/// and the refreshed preview is written through to the
/// archive row.
#[test]
pub(super) fn preview_falls_back_to_the_view_once_placeholder() {
    let (mut app, tx, ctx, _cmd_rx) = live_app();
    let chat_id = jid_id(CHAT_JID);
    tx.send(BackendEvent::MessageUpsert(view_once_photo("vo-1", "a secret caption", BASE_TS)))
        .unwrap();
    tx.send(incoming("m2", BASE_TS + 10)).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap().preview,
        "message m2",
        "the newer text message previews as itself"
    );
    tx.send(BackendEvent::MessageDeletedForMe {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "m2".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    let chat = app.chatlist.chats.iter().find(|c| c.id == chat_id).unwrap();
    assert_eq!(chat.preview, core::model::VIEW_ONCE_PREVIEW, "the fallback is the placeholder");
    let session = app.session.live.as_ref().unwrap();
    let stored = session.store.as_ref().unwrap().chats().unwrap();
    assert_eq!(
        stored.iter().find(|c| c.jid == CHAT_JID).unwrap().preview,
        core::model::VIEW_ONCE_PREVIEW,
        "and the archive row follows"
    );
}


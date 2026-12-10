use super::*;

/// The mark-as-read banner the owner screenshotted read
/// "Marking the chat as read failed: it failed; try again":
/// every app-state error the library can return for
/// `mark_chat_as_read` whose words matched none of the
/// classifier's patterns fell through to the generic
/// fragment. The inputs below are the library's exact
/// Display strings for that call (AppStateError and the
/// anyhow errors of send_app_state_patch at the pinned
/// whatsapp-rust rev), and each must now name its actual
/// reason instead of the nested generic.
#[test]
fn app_state_error_words_name_the_actual_reason() {
    // The patch cannot be built until the collection's
    // bootstrap sync completes, the state in the owner's
    // screenshot (the banner over "Syncing chats...").
    assert_eq!(
        app_state_error_words(
            &"app-state patch for regular_low not attempted: its bootstrap has not completed"
                .to_owned()
        ),
        "chats are still syncing; wait for the sync to finish and try again"
    );
    // The same syncing window, one step earlier: no sync
    // key has been issued yet.
    assert_eq!(
        app_state_error_words(
            &"invalid app-state request: no app state sync key available".to_owned()
        ),
        "chats are still syncing; wait for the sync to finish and try again"
    );
    // The conflict rebuild loop exhausted its attempts.
    assert_eq!(
        app_state_error_words(
            &"app-state patch for regular_low still conflicting after 5 attempts".to_owned()
        ),
        "the chat kept changing on another device at the same time; try again"
    );
    // A server rejection keeps the server's own error as
    // the reason, code included.
    assert_eq!(
        app_state_error_words(
            &"app-state patch for regular_low rejected: retryable error 503: try again later"
                .to_owned()
        ),
        "WhatsApp rejected it: retryable error 503: try again later"
    );
    // A 404 rejection is a rejection, not a thing that "no
    // longer exists": the rejection path wins over the
    // generic classifier's code sniffing.
    assert_eq!(
        app_state_error_words(
            &"app-state patch for regular_low rejected: fatal error 404: item-not-found".to_owned()
        ),
        "WhatsApp rejected it: fatal error 404: item-not-found"
    );
    // The typed offline error still classifies as before.
    assert_eq!(
        app_state_error_words(&"no usable connection for the app-state request".to_owned()),
        "the connection had a problem; check the internet and try again"
    );
    // No app-state input may degrade to the generic
    // fragment the owner screenshotted.
    for raw in [
        "app-state patch for regular_low not attempted: its bootstrap has not completed",
        "invalid app-state request: no app state sync key available",
        "app-state patch for regular_low still conflicting after 5 attempts",
        "app-state patch response collection mismatch: requested regular_low, got regular_high",
        "unreadable app-state patch response for regular_low",
    ] {
        assert_ne!(app_state_error_words(&raw.to_owned()), "it failed; try again", "raw: {raw}");
    }
}

fn image_proto() -> wa::Message {
    let mut msg = wa::Message::default();
    msg.image_message = MessageField::some(wa::message::ImageMessage::default());
    msg
}

fn wrap_view_once(inner: wa::Message) -> wa::Message {
    let mut wrapper = wa::message::FutureProofMessage::default();
    wrapper.message = MessageField::some(inner);
    let mut msg = wa::Message::default();
    msg.view_once_message = MessageField::some(wrapper);
    msg
}

fn wrap_ephemeral(inner: wa::Message) -> wa::Message {
    let mut wrapper = wa::message::FutureProofMessage::default();
    wrapper.message = MessageField::some(inner);
    let mut msg = wa::Message::default();
    msg.ephemeral_message = MessageField::some(wrapper);
    msg
}

/// `download_proto` matches the media fields of the base message;
/// these are the wrapped shapes it must see through, including an
/// ephemeral chat carrying view-once media.
#[test]
fn wrapped_media_unwraps_to_the_payload_message() {
    for wrapped in [
        image_proto(),
        wrap_view_once(image_proto()),
        wrap_ephemeral(image_proto()),
        wrap_ephemeral(wrap_view_once(image_proto())),
    ] {
        assert!(wrapped.get_base_message().image_message.as_option().is_some());
    }
    // Orders and repetitions a single library pass cannot see
    // through: view-once outside ephemeral (the library checks
    // ephemeral first), and the same wrapper twice. The download
    // unwrap loop must still reach the payload.
    for wrapped in [
        wrap_view_once(wrap_ephemeral(image_proto())),
        wrap_ephemeral(wrap_ephemeral(image_proto())),
        wrap_view_once(wrap_view_once(image_proto())),
        wrap_ephemeral(wrap_view_once(wrap_ephemeral(image_proto()))),
    ] {
        assert!(unwrap_media_proto(&wrapped).image_message.as_option().is_some());
    }
    // The wrapped forms hide the payload from a direct field
    // match, which is the failure this guards against.
    assert!(wrap_view_once(image_proto()).image_message.as_option().is_none());
    assert!(wrap_ephemeral(image_proto()).image_message.as_option().is_none());
}

fn wrap_view_once_v2(inner: wa::Message) -> wa::Message {
    let mut wrapper = wa::message::FutureProofMessage::default();
    wrapper.message = MessageField::some(inner);
    let mut msg = wa::Message::default();
    msg.view_once_message_v2 = MessageField::some(wrapper);
    msg
}

/// View-once detection must see the wrapper in every nesting
/// order the sender can produce, and must not mistake a plain
/// ephemeral message for view-once (disappearing media stays
/// saveable and forwardable while it exists).
#[test]
fn view_once_detection_sees_through_wrappers() {
    assert!(!proto_is_view_once(&image_proto()));
    assert!(!proto_is_view_once(&wrap_ephemeral(image_proto())));
    assert!(!proto_is_view_once(&wrap_ephemeral(wrap_ephemeral(image_proto()))));
    for wrapped in [
        wrap_view_once(image_proto()),
        wrap_view_once_v2(image_proto()),
        wrap_ephemeral(wrap_view_once(image_proto())),
        wrap_view_once(wrap_ephemeral(image_proto())),
        wrap_ephemeral(wrap_view_once_v2(image_proto())),
        wrap_ephemeral(wrap_ephemeral(wrap_view_once(image_proto()))),
    ] {
        assert!(proto_is_view_once(&wrapped), "a view-once layer was missed");
    }
}

/// The size cap's fast path: a declared length over the cap is
/// refused before any network traffic, with the reason stated;
/// unknown and at-cap lengths pass (the library budget still
/// enforces the cap mid-transfer).
#[test]
fn declared_length_over_the_cap_is_rejected() {
    assert!(check_declared_length(None).is_ok());
    assert!(check_declared_length(Some(1024)).is_ok());
    assert!(check_declared_length(Some(MAX_DOWNLOAD_BYTES)).is_ok());
    let err = check_declared_length(Some(MAX_DOWNLOAD_BYTES + 1))
        .expect_err("one byte over the cap must be refused");
    assert!(err.contains("too large"), "the refusal says why: {err}");
}

/// The declared length the pre-check reads comes from the media
/// part itself: a document proto declaring an over-cap length
/// yields a part whose length the check rejects.
#[test]
fn media_part_exposes_the_declared_length() {
    let mut doc = wa::message::DocumentMessage::default();
    doc.file_length = Some(MAX_DOWNLOAD_BYTES + 1);
    let mut msg = wa::Message::default();
    msg.document_message = MessageField::some(doc);
    let (media, ext) = media_part(&msg).expect("a document is downloadable media");
    assert_eq!(ext, "bin");
    assert!(check_declared_length(media.file_length()).is_err());
}

/// A job replaced via `spawn_latest` must never deliver its
/// result: this is what stops a slow privacy fetch from an
/// earlier connect overwriting a newer connect's state.
#[test]
fn spawn_latest_discards_the_replaced_jobs_result() {
    let slot: LatestTask = std::sync::Arc::new(std::sync::Mutex::new(None));
    let landed = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let landed_in = landed.clone();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("test runtime builds")
        .block_on(async move {
            let stale = landed_in.clone();
            spawn_latest(&slot, async move {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                lock_cache(&stale).push("stale");
            });
            let fresh = landed_in.clone();
            spawn_latest(&slot, async move {
                lock_cache(&fresh).push("fresh");
            });
            // Long enough for the stale job to have landed, had
            // it not been replaced.
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        });
    assert_eq!(*lock_cache(&landed), vec!["fresh"]);
}

/// `abort_latest` stops the current job outright (the session
/// teardown path): its result never lands.
#[test]
fn abort_latest_stops_the_current_job() {
    let slot: LatestTask = std::sync::Arc::new(std::sync::Mutex::new(None));
    let landed = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let landed_in = landed.clone();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("test runtime builds")
        .block_on(async move {
            spawn_latest(&slot, async move {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                lock_cache(&landed_in).push("late");
            });
            abort_latest(&slot);
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        });
    assert!(lock_cache(&landed).is_empty());
}

/// A photo proto carrying a complete set of CDN fields, the
/// shape a real received photo arrives in.
fn photo_proto_complete() -> wa::Message {
    let mut image = wa::message::ImageMessage::default();
    image.direct_path = Some("/v/t62.7118-24/photo.enc".to_owned());
    image.media_key = Some(vec![7u8; 32]);
    image.file_sha256 = Some(vec![8u8; 32]);
    image.file_enc_sha256 = Some(vec![9u8; 32]);
    image.file_length = Some(123_456);
    let mut msg = wa::Message::default();
    msg.image_message = MessageField::some(image);
    msg
}

/// The photo reference is extracted whole from a complete
/// payload, including through the view-once and ephemeral
/// wrappers a photo can arrive inside.
#[test]
fn photo_ref_comes_from_a_complete_payload() {
    for proto in [
        photo_proto_complete(),
        wrap_view_once(photo_proto_complete()),
        wrap_ephemeral(photo_proto_complete()),
    ] {
        let reference = photo_ref_of(&proto).expect("a complete photo yields a reference");
        assert_eq!(reference.direct_path, "/v/t62.7118-24/photo.enc");
        assert_eq!(reference.media_key, vec![7u8; 32]);
        assert_eq!(reference.file_sha256, vec![8u8; 32]);
        assert_eq!(reference.file_enc_sha256, vec![9u8; 32]);
        assert_eq!(reference.file_length, 123_456);
    }
}

/// Any missing or malformed field makes the reference absent:
/// a partial reference can never be downloaded from later, so
/// archiving one would only defer the failure.
#[test]
fn photo_ref_rejects_incomplete_payloads() {
    // The bare default image (no CDN fields at all).
    assert!(photo_ref_of(&image_proto()).is_none());
    // One field short: no direct path.
    let mut image = wa::message::ImageMessage::default();
    image.media_key = Some(vec![7u8; 32]);
    image.file_sha256 = Some(vec![8u8; 32]);
    image.file_enc_sha256 = Some(vec![9u8; 32]);
    image.file_length = Some(10);
    let mut msg = wa::Message::default();
    msg.image_message = MessageField::some(image);
    assert!(photo_ref_of(&msg).is_none());
    // A key of the wrong length is malformed, not a reference.
    let mut image = wa::message::ImageMessage::default();
    image.direct_path = Some("/v/t62.7118-24/photo.enc".to_owned());
    image.media_key = Some(vec![1u8; 16]);
    image.file_sha256 = Some(vec![8u8; 32]);
    image.file_enc_sha256 = Some(vec![9u8; 32]);
    image.file_length = Some(10);
    let mut msg = wa::Message::default();
    msg.image_message = MessageField::some(image);
    assert!(photo_ref_of(&msg).is_none());
    // Not a photo at all.
    assert!(photo_ref_of(&wa::Message::default()).is_none());
}

/// An archived reference rebuilds validated download
/// parameters; a malformed one is refused with the user-facing
/// message instead of reaching the library half-built.
#[test]
fn photo_download_params_validate_the_reference() {
    let reference = crate::PhotoRef {
        direct_path: "/v/t62.7118-24/photo.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![8u8; 32],
        file_enc_sha256: vec![9u8; 32],
        file_length: 123_456,
    };
    assert!(photo_download_params(&reference).is_ok());
    let malformed = crate::PhotoRef { media_key: vec![1u8; 4], ..reference.clone() };
    assert!(photo_download_params(&malformed).is_err());
}

fn voice_proto_complete() -> wa::Message {
    let mut audio = wa::message::AudioMessage::default();
    audio.direct_path = Some("/v/t62.7118-24/voice.enc".to_owned());
    audio.media_key = Some(vec![7u8; 32]);
    audio.file_sha256 = Some(vec![8u8; 32]);
    audio.file_enc_sha256 = Some(vec![9u8; 32]);
    audio.file_length = Some(45_678);
    let mut msg = wa::Message::default();
    msg.audio_message = MessageField::some(audio);
    msg
}

/// The voice reference is extracted whole from a complete
/// payload, including through the wrappers a voice note can
/// arrive inside (an ephemeral chat carrying view-once audio
/// is the extreme shape).
#[test]
fn voice_ref_comes_from_a_complete_payload() {
    for proto in [
        voice_proto_complete(),
        wrap_view_once(voice_proto_complete()),
        wrap_ephemeral(voice_proto_complete()),
    ] {
        let reference = voice_ref_of(&proto).expect("a complete voice note yields a reference");
        assert_eq!(reference.direct_path, "/v/t62.7118-24/voice.enc");
        assert_eq!(reference.media_key, vec![7u8; 32]);
        assert_eq!(reference.file_sha256, vec![8u8; 32]);
        assert_eq!(reference.file_enc_sha256, vec![9u8; 32]);
        assert_eq!(reference.file_length, 45_678);
    }
}

/// Any missing or malformed field makes the voice reference
/// absent, exactly like the photo rule: a partial reference
/// can never be downloaded from later.
#[test]
fn voice_ref_rejects_incomplete_payloads() {
    // The bare default audio message (no CDN fields at all).
    let mut msg = wa::Message::default();
    msg.audio_message = MessageField::some(wa::message::AudioMessage::default());
    assert!(voice_ref_of(&msg).is_none());
    // One field short: no direct path.
    let mut audio = wa::message::AudioMessage::default();
    audio.media_key = Some(vec![7u8; 32]);
    audio.file_sha256 = Some(vec![8u8; 32]);
    audio.file_enc_sha256 = Some(vec![9u8; 32]);
    audio.file_length = Some(10);
    let mut msg = wa::Message::default();
    msg.audio_message = MessageField::some(audio);
    assert!(voice_ref_of(&msg).is_none());
    // A key of the wrong length is malformed, not a reference.
    let mut audio = wa::message::AudioMessage::default();
    audio.direct_path = Some("/v/t62.7118-24/voice.enc".to_owned());
    audio.media_key = Some(vec![1u8; 16]);
    audio.file_sha256 = Some(vec![8u8; 32]);
    audio.file_enc_sha256 = Some(vec![9u8; 32]);
    audio.file_length = Some(10);
    let mut msg = wa::Message::default();
    msg.audio_message = MessageField::some(audio);
    assert!(voice_ref_of(&msg).is_none());
    // A photo is not a voice note, and vice versa.
    assert!(voice_ref_of(&photo_proto_complete()).is_none());
    assert!(photo_ref_of(&voice_proto_complete()).is_none());
    assert!(voice_ref_of(&wa::Message::default()).is_none());
}

/// An archived voice reference rebuilds validated download
/// parameters; a malformed one is refused up front.
#[test]
fn voice_download_params_validate_the_reference() {
    let reference = crate::VoiceRef {
        direct_path: "/v/t62.7118-24/voice.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![8u8; 32],
        file_enc_sha256: vec![9u8; 32],
        file_length: 45_678,
    };
    assert!(voice_download_params(&reference).is_ok());
    let malformed = crate::VoiceRef { media_key: vec![1u8; 4], ..reference.clone() };
    assert!(voice_download_params(&malformed).is_err());
}

fn video_proto_complete() -> wa::Message {
    let mut video = wa::message::VideoMessage::default();
    video.direct_path = Some("/v/t62.7118-24/video.enc".to_owned());
    video.media_key = Some(vec![7u8; 32]);
    video.file_sha256 = Some(vec![8u8; 32]);
    video.file_enc_sha256 = Some(vec![9u8; 32]);
    video.file_length = Some(1_234_567);
    video.jpeg_thumbnail = Some(vec![0xFF, 0xD8, 0xFF, 0xE0]);
    let mut msg = wa::Message::default();
    msg.video_message = MessageField::some(video);
    msg
}

/// The video reference is extracted whole from a complete
/// payload, including through the wrappers a video can
/// arrive inside.
#[test]
fn video_ref_comes_from_a_complete_payload() {
    for proto in [
        video_proto_complete(),
        wrap_view_once(video_proto_complete()),
        wrap_ephemeral(video_proto_complete()),
    ] {
        let reference = video_ref_of(&proto).expect("a complete video yields a reference");
        assert_eq!(reference.direct_path, "/v/t62.7118-24/video.enc");
        assert_eq!(reference.media_key, vec![7u8; 32]);
        assert_eq!(reference.file_sha256, vec![8u8; 32]);
        assert_eq!(reference.file_enc_sha256, vec![9u8; 32]);
        assert_eq!(reference.file_length, 1_234_567);
    }
}

/// Any missing or malformed field makes the video reference
/// absent, exactly like the photo rule.
#[test]
fn video_ref_rejects_incomplete_payloads() {
    // The bare default video message (no CDN fields at all).
    let mut msg = wa::Message::default();
    msg.video_message = MessageField::some(wa::message::VideoMessage::default());
    assert!(video_ref_of(&msg).is_none());
    // One field short: no file length.
    let mut video = wa::message::VideoMessage::default();
    video.direct_path = Some("/v/t62.7118-24/video.enc".to_owned());
    video.media_key = Some(vec![7u8; 32]);
    video.file_sha256 = Some(vec![8u8; 32]);
    video.file_enc_sha256 = Some(vec![9u8; 32]);
    let mut msg = wa::Message::default();
    msg.video_message = MessageField::some(video);
    assert!(video_ref_of(&msg).is_none());
    // A digest of the wrong length is malformed, not a reference.
    let mut video = wa::message::VideoMessage::default();
    video.direct_path = Some("/v/t62.7118-24/video.enc".to_owned());
    video.media_key = Some(vec![7u8; 32]);
    video.file_sha256 = Some(vec![8u8; 16]);
    video.file_enc_sha256 = Some(vec![9u8; 32]);
    video.file_length = Some(10);
    let mut msg = wa::Message::default();
    msg.video_message = MessageField::some(video);
    assert!(video_ref_of(&msg).is_none());
    // A photo is not a video, and vice versa.
    assert!(video_ref_of(&photo_proto_complete()).is_none());
    assert!(photo_ref_of(&video_proto_complete()).is_none());
    assert!(video_ref_of(&wa::Message::default()).is_none());
}

/// The thumbnail is the payload's own JPEG bytes, taken
/// verbatim; absent, empty and oversized thumbnails yield
/// none (the video then presents its neutral tile, never a
/// generated picture).
#[test]
fn video_thumbnail_comes_from_the_payload() {
    let thumb = video_thumbnail_of(&video_proto_complete()).expect("a thumbnail is carried");
    assert_eq!(thumb, vec![0xFF, 0xD8, 0xFF, 0xE0]);
    // Through a wrapper, too.
    assert!(video_thumbnail_of(&wrap_view_once(video_proto_complete())).is_some());
    // No thumbnail on the payload.
    let mut video = wa::message::VideoMessage::default();
    video.jpeg_thumbnail = None;
    let mut msg = wa::Message::default();
    msg.video_message = MessageField::some(video);
    assert!(video_thumbnail_of(&msg).is_none());
    // An empty thumbnail is no thumbnail.
    let mut video = wa::message::VideoMessage::default();
    video.jpeg_thumbnail = Some(Vec::new());
    let mut msg = wa::Message::default();
    msg.video_message = MessageField::some(video);
    assert!(video_thumbnail_of(&msg).is_none());
    // Oversized is not a poster frame; it is refused.
    let mut video = wa::message::VideoMessage::default();
    video.jpeg_thumbnail = Some(vec![0u8; MAX_VIDEO_THUMBNAIL_BYTES + 1]);
    let mut msg = wa::Message::default();
    msg.video_message = MessageField::some(video);
    assert!(video_thumbnail_of(&msg).is_none());
    // Not a video at all.
    assert!(video_thumbnail_of(&voice_proto_complete()).is_none());
    assert!(video_thumbnail_of(&wa::Message::default()).is_none());
}

fn poster_proto_complete() -> wa::Message {
    let mut video = wa::message::VideoMessage::default();
    video.direct_path = Some("/v/t62.7118-24/video.enc".to_owned());
    video.media_key = Some(vec![7u8; 32]);
    video.file_sha256 = Some(vec![8u8; 32]);
    video.file_enc_sha256 = Some(vec![9u8; 32]);
    video.file_length = Some(1_234_567);
    video.thumbnail_direct_path = Some("/v/t62.7118-24/poster.enc".to_owned());
    video.thumbnail_sha256 = Some(vec![11u8; 32]);
    video.thumbnail_enc_sha256 = Some(vec![12u8; 32]);
    video.width = Some(1280);
    video.height = Some(720);
    let mut msg = wa::Message::default();
    msg.video_message = MessageField::some(video);
    msg
}

/// The poster reference is the thumbnail's own path and
/// digest pair under the video's media key; any missing or
/// malformed piece makes it absent, because a partial
/// reference can only fail later.
#[test]
fn poster_ref_comes_from_a_complete_payload() {
    for proto in [poster_proto_complete(), wrap_ephemeral(poster_proto_complete())] {
        let reference = poster_ref_of(&proto).expect("a complete poster yields a reference");
        assert_eq!(reference.direct_path, "/v/t62.7118-24/poster.enc");
        assert_eq!(reference.media_key, vec![7u8; 32], "the poster uses the video's key");
        assert_eq!(reference.file_sha256, vec![11u8; 32]);
        assert_eq!(reference.file_enc_sha256, vec![12u8; 32]);
        // The reference rebuilds validated download parameters.
        assert!(poster_download_params(&reference).is_ok());
    }
    // No poster fields at all.
    assert!(poster_ref_of(&video_proto_complete()).is_none());
    // One digest missing.
    let mut incomplete = poster_proto_complete();
    if let Some(video) = incomplete.video_message.as_option_mut() {
        video.thumbnail_enc_sha256 = None;
    }
    assert!(poster_ref_of(&incomplete).is_none());
    // Not a video at all.
    assert!(poster_ref_of(&photo_proto_complete()).is_none());
    assert!(poster_ref_of(&wa::Message::default()).is_none());
}

/// The wire dimensions are the video's own statement of its
/// proportions; a partial or zero statement is no statement.
#[test]
fn video_dimensions_come_from_the_payload() {
    assert_eq!(video_dimensions_of(&poster_proto_complete()), Some((1280, 720)));
    assert_eq!(video_dimensions_of(&video_proto_complete()), None);
    let mut zero = poster_proto_complete();
    if let Some(video) = zero.video_message.as_option_mut() {
        video.height = Some(0);
    }
    assert_eq!(video_dimensions_of(&zero), None);
    assert_eq!(video_dimensions_of(&wa::Message::default()), None);
}

fn document_proto_complete() -> wa::Message {
    let mut document = wa::message::DocumentMessage::default();
    document.direct_path = Some("/v/t62.7118-24/doc.enc".to_owned());
    document.media_key = Some(vec![7u8; 32]);
    document.file_sha256 = Some(vec![8u8; 32]);
    document.file_enc_sha256 = Some(vec![9u8; 32]);
    document.file_length = Some(54_321);
    document.file_name = Some("report.pdf".to_owned());
    document.page_count = Some(12);
    document.caption = Some("the quarterly report".to_owned());
    document.jpeg_thumbnail = Some(vec![0xFF, 0xD8, 0xFF, 0xE0]);
    let mut msg = wa::Message::default();
    msg.document_message = MessageField::some(document);
    msg
}

/// The document reference is extracted whole from a complete
/// payload, and the document's own metadata (name, page
/// count, thumbnail) reads from its own fields.
#[test]
fn document_ref_and_metadata_come_from_a_complete_payload() {
    for proto in [document_proto_complete(), wrap_ephemeral(document_proto_complete())] {
        let reference = document_ref_of(&proto).expect("a complete document yields a reference");
        assert_eq!(reference.direct_path, "/v/t62.7118-24/doc.enc");
        assert_eq!(reference.file_length, 54_321);
        assert!(document_download_params(&reference).is_ok());
        assert_eq!(document_name_of(&proto).as_deref(), Some("report.pdf"));
        assert_eq!(document_page_count_of(&proto), Some(12));
        assert!(document_thumbnail_of(&proto).is_some());
    }
    // A partial reference is no reference.
    let mut incomplete = document_proto_complete();
    if let Some(document) = incomplete.document_message.as_option_mut() {
        document.media_key = None;
    }
    assert!(document_ref_of(&incomplete).is_none());
    assert!(document_ref_of(&photo_proto_complete()).is_none());
}

/// The in-band view-once form (the media's own viewOnce
/// field, no wrapper) is view-once; an ordinary payload is
/// not, and neither is an ephemeral wrapper alone.
#[test]
fn view_once_probe_reads_the_in_band_flag() {
    let mut audio = wa::message::AudioMessage::default();
    audio.view_once = Some(true);
    let mut msg = wa::Message::default();
    msg.audio_message = MessageField::some(audio);
    assert!(proto_is_view_once(&msg), "in-band audio view-once is view-once");
    // Inside an ephemeral wrapper, too.
    assert!(proto_is_view_once(&wrap_ephemeral(msg)));
    // An ordinary voice note is not view-once.
    assert!(!proto_is_view_once(&voice_proto_complete()));
    assert!(!proto_is_view_once(&wrap_ephemeral(voice_proto_complete())));
}

/// Builds a wire poll-vote message the way a voter's client
/// does: the selection's option hashes encrypted under the
/// poll's creation secret with the library's own crypto.
fn vote_message(
    poll_id: &str,
    secret: &[u8],
    creator: &str,
    voter: &str,
    selected_names: &[&str],
) -> wa::Message {
    use whatsapp_rust::wacore::poll::{compute_option_hash, encrypt_poll_vote_with_secret};
    let hashes: Vec<Vec<u8>> =
        selected_names.iter().map(|name| compute_option_hash(name).to_vec()).collect();
    let (payload, iv) =
        encrypt_poll_vote_with_secret(&hashes, secret, poll_id, creator, voter).unwrap();
    let mut key = wa::MessageKey::default();
    key.id = Some(poll_id.to_owned());
    let mut vote = wa::message::PollEncValue::default();
    vote.enc_payload = Some(payload);
    vote.enc_iv = Some(iv.to_vec());
    let mut update = wa::message::PollUpdateMessage::default();
    update.poll_creation_message_key = MessageField::some(key);
    update.vote = MessageField::some(vote);
    let mut msg = wa::Message::default();
    msg.poll_update_message = MessageField::some(update);
    msg
}

/// A real encrypted vote payload extracts, decrypts and maps
/// back to the selected option indices; a changed vote is a
/// new payload whose selection replaces the old one wholesale.
#[test]
fn poll_vote_payload_round_trips_through_the_library_crypto() {
    use whatsapp_rust::wacore::poll::decrypt_poll_vote_with_secret;
    let secret = [7u8; 32];
    let creator = "10000000001@s.whatsapp.net";
    let voter = "10000000007@s.whatsapp.net";
    let names: Vec<String> = vec!["Alpha".into(), "Beta".into(), "Gamma".into()];

    let msg = vote_message("poll-1", &secret, creator, voter, &["Gamma", "Alpha"]);
    let (poll_id, payload, iv) = poll_vote_payload(&msg).expect("a vote extracts");
    assert_eq!(poll_id, "poll-1");
    let hashes = decrypt_poll_vote_with_secret(
        whatsapp_rust::PollVoteCiphertext { enc_payload: &payload, enc_iv: &iv },
        &secret,
        &poll_id,
        creator,
        voter,
    )
    .expect("the vote decrypts under the creation secret");
    assert_eq!(selected_indices(&names, &hashes), vec![0, 2]);

    // The voter's changed vote: a fresh payload selecting only
    // Beta. Decrypted the same way, it is the replacement set.
    let msg = vote_message("poll-1", &secret, creator, voter, &["Beta"]);
    let (poll_id, payload, iv) = poll_vote_payload(&msg).expect("a vote extracts");
    let hashes = decrypt_poll_vote_with_secret(
        whatsapp_rust::PollVoteCiphertext { enc_payload: &payload, enc_iv: &iv },
        &secret,
        &poll_id,
        creator,
        voter,
    )
    .unwrap();
    assert_eq!(selected_indices(&names, &hashes), vec![1]);

    // Under a different secret the same payload does not open.
    let wrong = [9u8; 32];
    assert!(decrypt_poll_vote_with_secret(
        whatsapp_rust::PollVoteCiphertext { enc_payload: &payload, enc_iv: &iv },
        &wrong,
        &poll_id,
        creator,
        voter,
    )
    .is_err());
}

/// Non-votes and incomplete votes extract as nothing.
#[test]
fn poll_vote_payload_rejects_non_votes() {
    assert!(poll_vote_payload(&wa::Message::default()).is_none());
    let mut update = wa::message::PollUpdateMessage::default();
    let mut key = wa::MessageKey::default();
    key.id = Some("poll-1".to_owned());
    update.poll_creation_message_key = MessageField::some(key);
    let mut msg = wa::Message::default();
    msg.poll_update_message = MessageField::some(update);
    assert!(poll_vote_payload(&msg).is_none(), "a vote without ciphertext is nothing");
}

/// Poll votes and event responses inside standard
/// wrappers extract like unwrapped ones. The session
/// handler keys decryption and its early return on
/// these two extractors alone, so a wrapped vote or
/// response must not extract as nothing.
#[test]
fn wrapped_poll_vote_and_event_response_payloads_are_extracted() {
    let secret = [7u8; 32];
    let creator = "10000000001@s.whatsapp.net";
    let voter = "10000000007@s.whatsapp.net";
    let vote = vote_message("poll-214215", &secret, creator, voter, &["Alpha"]);
    let (poll_id, payload, iv) =
        poll_vote_payload(&vote).expect("control: the unwrapped vote extracts");
    assert_eq!(poll_id, "poll-214215");
    let wrapped_vote = wrap_ephemeral(vote);
    assert!(
        wrapped_vote.poll_update_message.as_option().is_none(),
        "control: the vote payload sits under the wrapper, not on the outer message"
    );

    let mut key = wa::MessageKey::default();
    key.id = Some("event-214215".to_owned());
    let mut response = wa::message::EncEventResponseMessage::default();
    response.event_creation_message_key = MessageField::some(key);
    response.enc_payload = Some(vec![1u8; 16]);
    response.enc_iv = Some(vec![2u8; 16]);
    let mut response_msg = wa::Message::default();
    response_msg.enc_event_response_message = MessageField::some(response);
    assert_eq!(
        event_response_payload(&response_msg),
        Some(("event-214215".to_owned(), vec![1u8; 16], vec![2u8; 16])),
        "control: the unwrapped event response extracts"
    );
    let mut dsm = wa::message::DeviceSentMessage::default();
    dsm.message = MessageField::some(response_msg);
    let mut wrapped_response = wa::Message::default();
    wrapped_response.device_sent_message = MessageField::some(dsm);
    assert!(
        wrapped_response.enc_event_response_message.as_option().is_none(),
        "control: the response payload sits under the wrapper, not on the outer message"
    );

    assert_eq!(poll_vote_payload(&wrapped_vote), Some((poll_id, payload, iv)));
    assert_eq!(
        event_response_payload(&wrapped_response),
        Some(("event-214215".to_owned(), vec![1u8; 16], vec![2u8; 16]))
    );
}

/// Mentions ride in the context info of whichever
/// sub-message carries the body; the extractor returns them
/// deduplicated, in wire order, across sub-message kinds.
#[test]
fn mentions_come_from_context_info_deduped_in_wire_order() {
    let mut context = wa::ContextInfo::default();
    context.mentioned_jid = vec![
        "111@lid".to_owned(),
        "222@s.whatsapp.net".to_owned(),
        "111@lid".to_owned(),
        String::new(),
    ];
    let mut text = wa::message::ExtendedTextMessage::default();
    text.context_info = MessageField::some(context);
    let mut msg = wa::Message::default();
    msg.extended_text_message = MessageField::some(text);
    assert_eq!(
        mentioned_jids_of(&msg),
        vec!["111@lid".to_owned(), "222@s.whatsapp.net".to_owned()]
    );
    // A plain conversation message carries no context info.
    let mut plain = wa::Message::default();
    plain.conversation = Some("hello".to_owned());
    assert!(mentioned_jids_of(&plain).is_empty());
}

/// The quote context rides the carrying sub-message's
/// context info: the extractor returns the stanza ID, the
/// participant and the quoted payload's text from a text
/// reply and from a media reply alike, and nothing for a
/// message whose context states no stanza ID.
#[test]
fn quote_context_comes_from_whichever_slot_carries_it() {
    let mut quoted = wa::Message::default();
    quoted.conversation = Some("the original words".to_owned());
    let mut context = wa::ContextInfo::default();
    context.stanza_id = Some("wamid-original".to_owned());
    context.participant = Some("111@s.whatsapp.net".to_owned());
    context.quoted_message = MessageField::some(quoted);
    let mut text = wa::message::ExtendedTextMessage::default();
    text.context_info = MessageField::some(context.clone());
    let mut msg = wa::Message::default();
    msg.extended_text_message = MessageField::some(text);
    assert_eq!(
        quoted_context_of(&msg),
        Some((
            Some("111@s.whatsapp.net".to_owned()),
            Some("the original words".to_owned()),
            "wamid-original".to_owned()
        ))
    );

    // A captioned photo reply carries its context on the
    // image slot, not the text slot.
    let mut image = wa::message::ImageMessage::default();
    image.context_info = MessageField::some(context);
    let mut media_msg = wa::Message::default();
    media_msg.image_message = MessageField::some(image);
    assert_eq!(
        quoted_context_of(&media_msg).map(|(_, _, id)| id),
        Some("wamid-original".to_owned())
    );

    // No stanza ID, no quote: a context that only mentions
    // is not a reply.
    let mut mention_only = wa::ContextInfo::default();
    mention_only.mentioned_jid = vec!["111@lid".to_owned()];
    let mut text = wa::message::ExtendedTextMessage::default();
    text.context_info = MessageField::some(mention_only);
    let mut plain = wa::Message::default();
    plain.extended_text_message = MessageField::some(text);
    assert!(quoted_context_of(&plain).is_none());
}

/// A view-once or revoked quoted payload states no
/// excerpt: the stanza id still names the quote, the
/// sealed caption and the revoked words stay behind.
#[test]
fn quote_excerpt_never_carries_sealed_or_revoked_content() {
    let quote_of = |quoted: wa::Message| {
        let mut context = wa::ContextInfo::default();
        context.stanza_id = Some("wamid-original".to_owned());
        context.quoted_message = MessageField::some(quoted);
        let mut text = wa::message::ExtendedTextMessage::default();
        text.context_info = MessageField::some(context);
        let mut msg = wa::Message::default();
        msg.extended_text_message = MessageField::some(text);
        quoted_context_of(&msg)
    };
    let mut image = wa::message::ImageMessage::default();
    image.caption = Some("sealed caption".to_owned());
    image.view_once = Some(true);
    let mut sealed = wa::Message::default();
    sealed.image_message = MessageField::some(image);
    assert_eq!(
        quote_of(sealed).map(|(_, excerpt, _)| excerpt),
        Some(None),
        "view-once caption is not quote text"
    );
    let mut protocol = wa::message::ProtocolMessage::default();
    protocol.r#type = Some(wa::message::protocol_message::Type::REVOKE);
    let mut revoked = wa::Message::default();
    revoked.protocol_message = MessageField::some(protocol);
    revoked.conversation = Some("deleted words".to_owned());
    assert_eq!(
        quote_of(revoked).map(|(_, excerpt, _)| excerpt),
        Some(None),
        "revoked payload is not quote text"
    );
}

/// A sticker reference is usable only complete: every field
/// the download validation needs must be present and sized.
#[test]
fn sticker_ref_needs_the_complete_reference() {
    let mut sticker = wa::message::StickerMessage::default();
    sticker.direct_path = Some("/v/t62.15575-24/sticker.enc".to_owned());
    sticker.media_key = Some(vec![1u8; 32]);
    sticker.file_sha256 = Some(vec![2u8; 32]);
    sticker.file_enc_sha256 = Some(vec![3u8; 32]);
    sticker.file_length = Some(4321);
    let mut msg = wa::Message::default();
    msg.sticker_message = MessageField::some(sticker.clone());
    let found = sticker_ref_of(&msg).expect("a complete sticker reference");
    assert_eq!(found.file_length, 4321);
    assert!(sticker_download_params(&found).is_ok());

    sticker.media_key = Some(vec![1u8; 4]);
    let mut broken = wa::Message::default();
    broken.sticker_message = MessageField::some(sticker);
    assert!(sticker_ref_of(&broken).is_none(), "a short media key is no reference");
}

/// The photo thumbnail is the image message's embedded JPEG,
/// bounded like the video thumbnail: an oversized blob is
/// not a thumbnail.
#[test]
fn photo_thumbnail_comes_from_the_image_message_bounded() {
    let mut image = wa::message::ImageMessage::default();
    image.jpeg_thumbnail = Some(vec![0xFF, 0xD8, 0xFF, 0xD9]);
    let mut msg = wa::Message::default();
    msg.image_message = MessageField::some(image.clone());
    assert_eq!(photo_thumbnail_of(&msg).map(|t| t.len()), Some(4));

    image.jpeg_thumbnail = Some(vec![0u8; MAX_PHOTO_THUMBNAIL_BYTES + 1]);
    let mut big = wa::Message::default();
    big.image_message = MessageField::some(image);
    assert!(photo_thumbnail_of(&big).is_none());
}

/// An archived video reference rebuilds validated download
/// parameters; a malformed one is refused up front.
#[test]
fn video_download_params_validate_the_reference() {
    let reference = crate::VideoRef {
        direct_path: "/v/t62.7118-24/video.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![8u8; 32],
        file_enc_sha256: vec![9u8; 32],
        file_length: 1_234_567,
    };
    assert!(video_download_params(&reference).is_ok());
    let malformed = crate::VideoRef { media_key: vec![1u8; 4], ..reference.clone() };
    assert!(video_download_params(&malformed).is_err());
}

fn complete_image_proto() -> wa::Message {
    let mut image = wa::message::ImageMessage::default();
    image.direct_path = Some("/v/t62/photo".to_owned());
    image.media_key = Some(vec![7u8; 32]);
    image.file_sha256 = Some(vec![8u8; 32]);
    image.file_enc_sha256 = Some(vec![9u8; 32]);
    image.file_length = Some(1234);
    let mut msg = wa::Message::default();
    msg.image_message = MessageField::some(image);
    msg
}

/// Album children arrive wrapped in an associated-child
/// envelope: the media extractors must descend into it, or
/// every album photo is archived without a download path.
#[test]
fn associated_child_media_refs_descend() {
    let mut envelope = wa::message::FutureProofMessage::default();
    envelope.message = MessageField::some(complete_image_proto());
    let mut msg = wa::Message::default();
    msg.associated_child_message = MessageField::some(envelope);
    let reference = photo_ref_of(&msg).expect("the child photo's ref must be found");
    assert_eq!(reference.file_length, 1234);
}

/// The send classifier reads the typed variants: an IQ
/// timeout is a timeout at the preparatory stage the
/// chat kind implies, and a logged-out send is offline
/// with no stage claimed.
#[test]
fn send_failure_classifies_typed_errors() {
    use crate::{SendFailure, SendFailureKind as Kind, SendFailureStage as Stage};
    use whatsapp_rust::request::IqError;
    use whatsapp_rust::SendError;

    assert_eq!(
        send_failure(&SendError::Iq(IqError::Timeout), false),
        SendFailure { kind: Kind::Timeout, stage: Stage::PrepDevices }
    );
    assert_eq!(
        send_failure(&SendError::Iq(IqError::Timeout), true),
        SendFailure { kind: Kind::Timeout, stage: Stage::PrepGroup }
    );
    assert_eq!(
        send_failure(&SendError::NotLoggedIn, false),
        SendFailure { kind: Kind::Offline, stage: Stage::Other }
    );
    assert_eq!(
        send_failure(&SendError::InvalidRequest("bad target".to_owned()), false),
        SendFailure { kind: Kind::Rejected, stage: Stage::Other }
    );
}

/// The text fallback proves only the two kinds its words
/// can prove; a refusal-shaped text stays Other.
#[test]
fn send_failure_text_fallback_proves_only_timeout_and_offline() {
    use crate::{SendFailure, SendFailureKind as Kind, SendFailureStage as Stage};

    assert_eq!(
        send_failure_from_text("request timed out", Stage::Other),
        SendFailure { kind: Kind::Timeout, stage: Stage::Other }
    );
    assert_eq!(
        send_failure_from_text("socket closed", Stage::Write),
        SendFailure { kind: Kind::Offline, stage: Stage::Write }
    );
    assert_eq!(
        send_failure_from_text("403 forbidden", Stage::Other),
        SendFailure { kind: Kind::Other, stage: Stage::Other }
    );
}

/// A PTV (round video note) carries its ref in its own
/// slot: the video ref extractor reads it there.
#[test]
fn ptv_video_ref_reads_the_ptv_slot() {
    let mut video = wa::message::VideoMessage::default();
    video.direct_path = Some("/v/t62/ptv".to_owned());
    video.media_key = Some(vec![7u8; 32]);
    video.file_sha256 = Some(vec![8u8; 32]);
    video.file_enc_sha256 = Some(vec![9u8; 32]);
    video.file_length = Some(4321);
    let mut msg = wa::Message::default();
    msg.ptv_message = MessageField::some(video);
    let reference = video_ref_of(&msg).expect("the PTV ref must be found");
    assert_eq!(reference.file_length, 4321);
}

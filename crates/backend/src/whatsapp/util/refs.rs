use super::*;

/// Extracts the persistable re-download reference of a photo
/// message (see [`crate::PhotoRef`]), or `None` when the message
/// is not a photo or its payload does not carry a complete
/// reference. A reference is complete only when every field the
/// CDN download validates is present and well-formed; a partial
/// one is worthless after the session ends, so it is reported as
/// absent rather than archived in a shape that can only fail.
pub(in crate::whatsapp) fn photo_ref_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<crate::PhotoRef> {
    let base = unwrap_media_proto(proto);
    if let Some(image) =
        base.image_message.as_option().or_else(|| base.instant_image_message.as_option())
    {
        return photo_ref_from_image(image);
    }
    // A template message's header image is the message's
    // photo: the template kind has no media slot of its own,
    // so the header rides the same archived reference an image
    // message carries, and the same fetch path serves it.
    let hydrated = hydrated_template_of(base)?;
    match &hydrated.title {
        Some(
            whatsapp_rust::prelude::wa::message::template_message::hydrated_four_row_template::Title::ImageMessage(image),
        ) => photo_ref_from_image(image),
        _ => None,
    }
}

/// The archived reference of one image payload, under the
/// completeness rule [`photo_ref_of`] documents.
fn photo_ref_from_image(
    image: &whatsapp_rust::prelude::wa::message::ImageMessage,
) -> Option<crate::PhotoRef> {
    let direct_path = image.direct_path.clone().filter(|p| !p.is_empty())?;
    let media_key = image.media_key.clone().filter(|k| k.len() == 32)?;
    let file_sha256 = image.file_sha256.clone().filter(|h| h.len() == 32)?;
    let file_enc_sha256 = image.file_enc_sha256.clone().filter(|h| h.len() == 32)?;
    let file_length = image.file_length?;
    Some(crate::PhotoRef { direct_path, media_key, file_sha256, file_enc_sha256, file_length })
}

/// The hydrated template a message carries, in either of its
/// two slots: the dedicated field, or the format oneof's
/// hydrated variant.
fn hydrated_template_of(
    msg: &whatsapp_rust::prelude::wa::Message,
) -> Option<&whatsapp_rust::prelude::wa::message::template_message::HydratedFourRowTemplate> {
    let template = msg.template_message.as_option()?;
    if let Some(hydrated) = template.hydrated_template.as_option() {
        return Some(hydrated);
    }
    match &template.format {
        Some(
            whatsapp_rust::prelude::wa::message::template_message::Format::HydratedFourRowTemplate(
                hydrated,
            ),
        ) => Some(&**hydrated),
        _ => None,
    }
}

/// Rebuilds the library's validated download parameters from an
/// archived photo reference. The library re-validates every field
/// (key and digest lengths, encrypted media type), so a reference
/// that was archived complete cannot silently degrade: a failure
/// here means the stored value itself is malformed.
pub(in crate::whatsapp) fn photo_download_params(
    reference: &crate::PhotoRef,
) -> Result<whatsapp_rust::download::DownloadParams, String> {
    whatsapp_rust::download::DownloadParams::encrypted(
        reference.direct_path.clone(),
        &reference.media_key,
        &reference.file_sha256,
        &reference.file_enc_sha256,
        reference.file_length,
        whatsapp_rust::download::MediaType::Image,
    )
    .map_err(|_| "That photo's stored download reference is not usable.".to_owned())
}

/// Downloads a photo message's bytes into memory for display.
/// Unlike [`download_proto`] nothing is written to disk. Callers
/// refuse view-once photos before reaching this fetch (see
/// `VIEW_ONCE_UNAVAILABLE` in the session module): a linked
/// device serves no view-once content at all. The byte budget
/// still applies, so one hostile or accidental giant photo
/// cannot fill the app's memory either.
pub(in crate::whatsapp) async fn fetch_photo_bytes(
    client: &whatsapp_rust::Client,
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Result<Vec<u8>, String> {
    let proto = unwrap_media_proto(proto);
    let Some(image) =
        proto.image_message.as_option().or_else(|| proto.instant_image_message.as_option())
    else {
        return Err("That message is not a photo.".to_owned());
    };
    check_declared_length(image.file_length)?;
    client.download(image, download_limits()).await.map_err(download_error_message)
}

/// Downloads a photo's bytes into memory from its archived
/// reference, for messages the session's protocol cache no
/// longer holds. Same in-memory discipline as
/// [`fetch_photo_bytes`].
pub(in crate::whatsapp) async fn fetch_photo_by_ref(
    client: &whatsapp_rust::Client,
    reference: &crate::PhotoRef,
) -> Result<Vec<u8>, String> {
    check_declared_length(Some(reference.file_length))?;
    let params = photo_download_params(reference)?;
    client.download(&params, download_limits()).await.map_err(download_error_message)
}

/// Extracts the persistable re-download reference of a voice
/// message (see [`crate::VoiceRef`]), or `None` when the message
/// is not a voice message or its payload does not carry a
/// complete reference. The completeness rule is the photo one:
/// every field the CDN download validates must be present and
/// well-formed, because a partial reference can only fail later.
pub(in crate::whatsapp) fn voice_ref_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<crate::VoiceRef> {
    let audio = unwrap_media_proto(proto).audio_message.as_option()?;
    let direct_path = audio.direct_path.clone().filter(|p| !p.is_empty())?;
    let media_key = audio.media_key.clone().filter(|k| k.len() == 32)?;
    let file_sha256 = audio.file_sha256.clone().filter(|h| h.len() == 32)?;
    let file_enc_sha256 = audio.file_enc_sha256.clone().filter(|h| h.len() == 32)?;
    let file_length = audio.file_length?;
    Some(crate::VoiceRef { direct_path, media_key, file_sha256, file_enc_sha256, file_length })
}

/// Rebuilds the library's validated download parameters from an
/// archived voice reference (see [`photo_download_params`] for
/// why a rebuild failure means the stored value is malformed).
pub(in crate::whatsapp) fn voice_download_params(
    reference: &crate::VoiceRef,
) -> Result<whatsapp_rust::download::DownloadParams, String> {
    whatsapp_rust::download::DownloadParams::encrypted(
        reference.direct_path.clone(),
        &reference.media_key,
        &reference.file_sha256,
        &reference.file_enc_sha256,
        reference.file_length,
        whatsapp_rust::download::MediaType::Audio,
    )
    .map_err(|_| "That voice note's stored download reference is not usable.".to_owned())
}

/// Downloads a voice message's bytes into memory for playback.
/// Like [`fetch_photo_bytes`] nothing is written to disk: the
/// note is played from memory and no copy of it is left behind.
/// The byte budget still applies.
pub(in crate::whatsapp) async fn fetch_voice_bytes(
    client: &whatsapp_rust::Client,
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Result<Vec<u8>, String> {
    let proto = unwrap_media_proto(proto);
    let Some(audio) = proto.audio_message.as_option() else {
        return Err("That message is not a voice note.".to_owned());
    };
    check_declared_length(audio.file_length)?;
    client.download(audio, download_limits()).await.map_err(download_error_message)
}

/// Downloads a voice message's bytes into memory from its
/// archived reference, for messages the session's protocol cache
/// no longer holds. Same in-memory discipline as
/// [`fetch_voice_bytes`].
pub(in crate::whatsapp) async fn fetch_voice_by_ref(
    client: &whatsapp_rust::Client,
    reference: &crate::VoiceRef,
) -> Result<Vec<u8>, String> {
    check_declared_length(Some(reference.file_length))?;
    let params = voice_download_params(reference)?;
    client.download(&params, download_limits()).await.map_err(download_error_message)
}

/// Extracts the persistable re-download reference of a video
/// message (see [`crate::VideoRef`]), or `None` when the message
/// is not a video or its payload does not carry a complete
/// reference. The completeness rule is the photo one: every
/// field the CDN download validates must be present and
/// well-formed, because a partial reference can only fail later.
pub(in crate::whatsapp) fn video_ref_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<crate::VideoRef> {
    let proto = unwrap_media_proto(proto);
    if let Some(video) = proto.video_message.as_option().or_else(|| proto.ptv_message.as_option()) {
        return video_ref_from_video(video);
    }
    // A template message's header video rides the message's
    // video reference, the same arrangement as its header
    // photo (see [`photo_ref_of`]).
    let hydrated = hydrated_template_of(proto)?;
    match &hydrated.title {
        Some(
            whatsapp_rust::prelude::wa::message::template_message::hydrated_four_row_template::Title::VideoMessage(video),
        ) => video_ref_from_video(video),
        _ => None,
    }
}

/// The archived reference of one video payload, under the
/// completeness rule [`video_ref_of`] documents.
fn video_ref_from_video(
    video: &whatsapp_rust::prelude::wa::message::VideoMessage,
) -> Option<crate::VideoRef> {
    let direct_path = video.direct_path.clone().filter(|p| !p.is_empty())?;
    let media_key = video.media_key.clone().filter(|k| k.len() == 32)?;
    let file_sha256 = video.file_sha256.clone().filter(|h| h.len() == 32)?;
    let file_enc_sha256 = video.file_enc_sha256.clone().filter(|h| h.len() == 32)?;
    let file_length = video.file_length?;
    Some(crate::VideoRef { direct_path, media_key, file_sha256, file_enc_sha256, file_length })
}

/// The largest wire thumbnail a video reference will archive.
/// A video thumbnail is a small poster frame (WhatsApp's own
/// are a few kilobytes); anything larger is not a thumbnail
/// worth carrying in the message archive.
pub(in crate::whatsapp) const MAX_VIDEO_THUMBNAIL_BYTES: usize = 256 * 1024;

/// Extracts the JPEG thumbnail a video message's payload
/// carries: a real frame of the video, produced by the sender's
/// client. `None` when the message is not a video, carries no
/// thumbnail, or carries one too large to be a thumbnail.
pub(in crate::whatsapp) fn video_thumbnail_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<Vec<u8>> {
    let proto = unwrap_media_proto(proto);
    let video = proto.video_message.as_option().or_else(|| proto.ptv_message.as_option())?;
    video.jpeg_thumbnail.clone().filter(|t| !t.is_empty() && t.len() <= MAX_VIDEO_THUMBNAIL_BYTES)
}

/// Extracts the persistable download reference of a video's
/// hosted poster (see [`crate::PosterRef`]), or `None` when the
/// message is not a video or its payload does not carry a
/// complete poster reference (VideoMessage fields 21-23 plus
/// the video's own media key, under which the poster is
/// encrypted). The completeness rule is the photo one: every
/// field the CDN download validates must be present and
/// well-formed.
pub(in crate::whatsapp) fn poster_ref_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<crate::PosterRef> {
    let proto = unwrap_media_proto(proto);
    let video = proto.video_message.as_option().or_else(|| proto.ptv_message.as_option())?;
    let direct_path = video.thumbnail_direct_path.clone().filter(|p| !p.is_empty())?;
    let media_key = video.media_key.clone().filter(|k| k.len() == 32)?;
    let file_sha256 = video.thumbnail_sha256.clone().filter(|h| h.len() == 32)?;
    let file_enc_sha256 = video.thumbnail_enc_sha256.clone().filter(|h| h.len() == 32)?;
    Some(crate::PosterRef { direct_path, media_key, file_sha256, file_enc_sha256 })
}

/// The frame dimensions a video message's payload states
/// (VideoMessage fields 10 and 9), as `(width, height)`. `None`
/// when the message is not a video or either dimension is
/// absent or zero: a partial statement is not a proportion.
pub(in crate::whatsapp) fn video_dimensions_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<(u32, u32)> {
    let proto = unwrap_media_proto(proto);
    let video = proto.video_message.as_option().or_else(|| proto.ptv_message.as_option())?;
    match (video.width, video.height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => Some((w, h)),
        _ => None,
    }
}

/// The waveform preview bytes a voice note's payload carries
/// (AudioMessage field 19): the sender's client computed them
/// from the actual audio, and they are the only waveform a
/// received voice note may render. An absent or empty field
/// yields `None`, and the app renders a neutral flat form
/// rather than inventing a shape.
pub(in crate::whatsapp) fn voice_waveform_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<Vec<u8>> {
    let proto = unwrap_media_proto(proto);
    let audio = proto.audio_message.as_option()?;
    audio.waveform.clone().filter(|w| !w.is_empty())
}

/// Rebuilds the library's validated download parameters from an
/// archived video reference (see [`photo_download_params`] for
/// why a rebuild failure means the stored value is malformed).
pub(in crate::whatsapp) fn video_download_params(
    reference: &crate::VideoRef,
) -> Result<whatsapp_rust::download::DownloadParams, String> {
    whatsapp_rust::download::DownloadParams::encrypted(
        reference.direct_path.clone(),
        &reference.media_key,
        &reference.file_sha256,
        &reference.file_enc_sha256,
        reference.file_length,
        whatsapp_rust::download::MediaType::Video,
    )
    .map_err(|_| "That video's stored download reference is not usable.".to_owned())
}

/// The declared plaintext length a poster download runs under.
/// The wire states no length for the poster, so this is a
/// budget figure, not a measurement: a poster is one JPEG
/// frame, and 16 MiB sits far above any real frame while the
/// digest pair (not the length) carries the integrity check,
/// exactly as the library validates downloads.
pub(in crate::whatsapp) const POSTER_DECLARED_BYTES: u64 = 16 * 1024 * 1024;

/// Rebuilds the library's validated download parameters from a
/// poster reference (see [`photo_download_params`] for why a
/// rebuild failure means the stored value is malformed). The
/// poster is encrypted under the video's media key with the
/// video media type, the same key material the video itself
/// uses.
pub(in crate::whatsapp) fn poster_download_params(
    reference: &crate::PosterRef,
) -> Result<whatsapp_rust::download::DownloadParams, String> {
    whatsapp_rust::download::DownloadParams::encrypted(
        reference.direct_path.clone(),
        &reference.media_key,
        &reference.file_sha256,
        &reference.file_enc_sha256,
        POSTER_DECLARED_BYTES,
        whatsapp_rust::download::MediaType::Video,
    )
    .map_err(|_| "That video's stored poster reference is not usable.".to_owned())
}

/// Downloads a video's hosted poster bytes into memory for
/// display, from the session's protocol payload. Nothing is
/// written to disk, like the other display fetches.
pub(in crate::whatsapp) async fn fetch_poster_bytes(
    client: &whatsapp_rust::Client,
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Result<Vec<u8>, String> {
    let Some(reference) = poster_ref_of(proto) else {
        return Err("That video carries no hosted poster.".to_owned());
    };
    fetch_poster_by_ref(client, &reference).await
}

/// Downloads a video's hosted poster bytes into memory from
/// its archived reference, for messages the session's protocol
/// cache no longer holds. Same in-memory discipline as
/// [`fetch_poster_bytes`].
pub(in crate::whatsapp) async fn fetch_poster_by_ref(
    client: &whatsapp_rust::Client,
    reference: &crate::PosterRef,
) -> Result<Vec<u8>, String> {
    let params = poster_download_params(reference)?;
    client.download(&params, download_limits()).await.map_err(download_error_message)
}

/// Creates the cache file a video download streams into, with
/// the same owner-only discipline as [`download_proto`]'s file:
/// the contents are decrypted media in plaintext.
fn create_cache_file(dir: &std::path::Path, stem: &str) -> Result<std::fs::File, String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Could not create the video cache folder: {e}"))?;
    let path = dir.join(format!("{stem}.mp4"));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let file = opts.open(&path).map_err(|e| format!("Could not create the video file: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
    }
    Ok(file)
}

/// Streams a video message's bytes into a new file named
/// `<stem>.mp4` inside `dir`, returning the saved path. The
/// library streams the decrypted plaintext straight into the
/// file, so no whole-file buffer ever sits in memory. On failure
/// (or abandonment, see [`PartialFileGuard`]) the partial file
/// is removed, so a broken download never leaves a file behind
/// that looks complete. Only regular videos take this path;
/// view-once videos are fetched into memory instead.
pub(in crate::whatsapp) async fn fetch_video_to_file(
    client: &whatsapp_rust::Client,
    proto: &whatsapp_rust::prelude::wa::Message,
    dir: &std::path::Path,
    stem: &str,
) -> Result<std::path::PathBuf, String> {
    let proto = unwrap_media_proto(proto);
    let Some(video) = proto.video_message.as_option().or_else(|| proto.ptv_message.as_option())
    else {
        return Err("That message is not a video.".to_owned());
    };
    check_declared_length(video.file_length)?;
    let path = dir.join(format!("{stem}.mp4"));
    let file = create_cache_file(dir, stem)?;
    let mut guard = PartialFileGuard { path: path.clone(), armed: true };
    match client.download_to_writer(video, file, download_limits()).await {
        Ok(_file) => {
            guard.armed = false;
            Ok(path)
        }
        Err(e) => Err(download_error_message(e)),
    }
}

/// Streams a video's bytes into the cache file from its
/// archived reference, for messages the session's protocol
/// cache no longer holds. Same streaming discipline as
/// [`fetch_video_to_file`].
pub(in crate::whatsapp) async fn fetch_video_file_by_ref(
    client: &whatsapp_rust::Client,
    reference: &crate::VideoRef,
    dir: &std::path::Path,
    stem: &str,
) -> Result<std::path::PathBuf, String> {
    check_declared_length(Some(reference.file_length))?;
    let params = video_download_params(reference)?;
    let path = dir.join(format!("{stem}.mp4"));
    let file = create_cache_file(dir, stem)?;
    let mut guard = PartialFileGuard { path: path.clone(), armed: true };
    match client.download_to_writer(&params, file, download_limits()).await {
        Ok(_file) => {
            guard.armed = false;
            Ok(path)
        }
        Err(e) => Err(download_error_message(e)),
    }
}

/// Extracts the persistable re-download reference of a sticker
/// message (see [`crate::StickerRef`]), or `None` when the
/// message is not a sticker or its payload does not carry a
/// complete reference. The completeness rule is the photo one.
pub(in crate::whatsapp) fn sticker_ref_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<crate::StickerRef> {
    let sticker = unwrap_media_proto(proto).sticker_message.as_option()?;
    let direct_path = sticker.direct_path.clone().filter(|p| !p.is_empty())?;
    let media_key = sticker.media_key.clone().filter(|k| k.len() == 32)?;
    let file_sha256 = sticker.file_sha256.clone().filter(|h| h.len() == 32)?;
    let file_enc_sha256 = sticker.file_enc_sha256.clone().filter(|h| h.len() == 32)?;
    let file_length = sticker.file_length?;
    Some(crate::StickerRef { direct_path, media_key, file_sha256, file_enc_sha256, file_length })
}

/// Rebuilds the library's validated download parameters from an
/// archived sticker reference (see [`photo_download_params`]).
pub(in crate::whatsapp) fn sticker_download_params(
    reference: &crate::StickerRef,
) -> Result<whatsapp_rust::download::DownloadParams, String> {
    whatsapp_rust::download::DownloadParams::encrypted(
        reference.direct_path.clone(),
        &reference.media_key,
        &reference.file_sha256,
        &reference.file_enc_sha256,
        reference.file_length,
        whatsapp_rust::download::MediaType::Sticker,
    )
    .map_err(|_| "That sticker's stored download reference is not usable.".to_owned())
}

/// Downloads a sticker message's bytes into memory for display.
/// Same in-memory discipline as [`fetch_photo_bytes`].
pub(in crate::whatsapp) async fn fetch_sticker_bytes(
    client: &whatsapp_rust::Client,
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Result<Vec<u8>, String> {
    let proto = unwrap_media_proto(proto);
    let Some(sticker) = proto.sticker_message.as_option() else {
        return Err("That message is not a sticker.".to_owned());
    };
    check_declared_length(sticker.file_length)?;
    client.download(sticker, download_limits()).await.map_err(download_error_message)
}

/// Downloads a sticker's bytes into memory from its archived
/// reference, for messages the session's protocol cache no
/// longer holds. Same in-memory discipline as
/// [`fetch_sticker_bytes`].
pub(in crate::whatsapp) async fn fetch_sticker_by_ref(
    client: &whatsapp_rust::Client,
    reference: &crate::StickerRef,
) -> Result<Vec<u8>, String> {
    check_declared_length(Some(reference.file_length))?;
    let params = sticker_download_params(reference)?;
    client.download(&params, download_limits()).await.map_err(download_error_message)
}

/// Extracts the persistable re-download reference of a document
/// message (see [`crate::DocumentRef`]), or `None` when the
/// message is not a document or its payload does not carry a
/// complete reference. The completeness rule is the photo one.
pub(in crate::whatsapp) fn document_ref_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<crate::DocumentRef> {
    let document = unwrap_media_proto(proto).document_message.as_option()?;
    let direct_path = document.direct_path.clone().filter(|p| !p.is_empty())?;
    let media_key = document.media_key.clone().filter(|k| k.len() == 32)?;
    let file_sha256 = document.file_sha256.clone().filter(|h| h.len() == 32)?;
    let file_enc_sha256 = document.file_enc_sha256.clone().filter(|h| h.len() == 32)?;
    let file_length = document.file_length?;
    Some(crate::DocumentRef { direct_path, media_key, file_sha256, file_enc_sha256, file_length })
}

/// Rebuilds the library's validated download parameters from an
/// archived document reference (see [`photo_download_params`]).
pub(in crate::whatsapp) fn document_download_params(
    reference: &crate::DocumentRef,
) -> Result<whatsapp_rust::download::DownloadParams, String> {
    whatsapp_rust::download::DownloadParams::encrypted(
        reference.direct_path.clone(),
        &reference.media_key,
        &reference.file_sha256,
        &reference.file_enc_sha256,
        reference.file_length,
        whatsapp_rust::download::MediaType::Document,
    )
    .map_err(|_| "That document's stored download reference is not usable.".to_owned())
}

/// Downloads a document into a new file named `<stem>.bin`
/// inside `dir` from its archived reference, for messages the
/// session's protocol cache no longer holds. The library
/// streams the decrypted plaintext straight into the file, the
/// same discipline as [`download_proto`]: no whole-file buffer
/// in memory, the byte budget bounds the transfer, and a
/// partial file never survives a failure.
pub(in crate::whatsapp) async fn download_document_by_ref(
    client: &whatsapp_rust::Client,
    reference: &crate::DocumentRef,
    dir: &std::path::Path,
    stem: &str,
) -> Result<std::path::PathBuf, String> {
    check_declared_length(Some(reference.file_length))?;
    let params = document_download_params(reference)?;
    let path = dir.join(format!("{stem}.bin"));
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Could not create the downloads folder: {e}"))?;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let file = opts.open(&path).map_err(|e| format!("Could not create the download file: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
    }
    let mut guard = PartialFileGuard { path: path.clone(), armed: true };
    match client.download_to_writer(&params, file, download_limits()).await {
        Ok(_file) => {
            guard.armed = false;
            Ok(path)
        }
        Err(e) => Err(download_error_message(e)),
    }
}

use super::*;

/// The CDN-independent fields of one media reference, uniform
/// across media kinds so the media-retry flow and its retried
/// download can be written once. The kind decides the
/// decryption context the download validates against.
#[derive(Debug, Clone)]
pub(in crate::whatsapp) struct MediaRefFields {
    /// CDN path of the encrypted media.
    pub direct_path: String,
    /// Media decryption key (32 bytes).
    pub media_key: Vec<u8>,
    /// SHA-256 of the decrypted bytes (32 bytes).
    pub file_sha256: Vec<u8>,
    /// SHA-256 of the encrypted bytes (32 bytes).
    pub file_enc_sha256: Vec<u8>,
    /// Announced plaintext size in bytes.
    pub file_length: u64,
    /// The media kind, for the download parameters.
    pub media_type: whatsapp_rust::download::MediaType,
}

impl MediaRefFields {
    /// The fields with a different CDN path (the media-retry
    /// flow's answer replaces the path, nothing else).
    pub(in crate::whatsapp) fn with_direct_path(&self, direct_path: String) -> Self {
        Self { direct_path, ..self.clone() }
    }

    /// The validated download parameters for these fields.
    pub(in crate::whatsapp) fn download_params(
        &self,
    ) -> Result<whatsapp_rust::download::DownloadParams, String> {
        whatsapp_rust::download::DownloadParams::encrypted(
            self.direct_path.clone(),
            &self.media_key,
            &self.file_sha256,
            &self.file_enc_sha256,
            self.file_length,
            self.media_type,
        )
        .map_err(|_| "That media's stored download reference is not usable.".to_owned())
    }
}

/// The retry fields of an archived photo reference.
pub(in crate::whatsapp) fn photo_fields(reference: &crate::PhotoRef) -> MediaRefFields {
    MediaRefFields {
        direct_path: reference.direct_path.clone(),
        media_key: reference.media_key.clone(),
        file_sha256: reference.file_sha256.clone(),
        file_enc_sha256: reference.file_enc_sha256.clone(),
        file_length: reference.file_length,
        media_type: whatsapp_rust::download::MediaType::Image,
    }
}

/// The retry fields of an archived document reference.
pub(in crate::whatsapp) fn document_fields(reference: &crate::DocumentRef) -> MediaRefFields {
    MediaRefFields {
        direct_path: reference.direct_path.clone(),
        media_key: reference.media_key.clone(),
        file_sha256: reference.file_sha256.clone(),
        file_enc_sha256: reference.file_enc_sha256.clone(),
        file_length: reference.file_length,
        media_type: whatsapp_rust::download::MediaType::Document,
    }
}

/// The retry fields of an archived voice reference.
pub(in crate::whatsapp) fn voice_fields(reference: &crate::VoiceRef) -> MediaRefFields {
    MediaRefFields {
        direct_path: reference.direct_path.clone(),
        media_key: reference.media_key.clone(),
        file_sha256: reference.file_sha256.clone(),
        file_enc_sha256: reference.file_enc_sha256.clone(),
        file_length: reference.file_length,
        media_type: whatsapp_rust::download::MediaType::Audio,
    }
}

/// The retry fields of an archived video reference.
pub(in crate::whatsapp) fn video_fields(reference: &crate::VideoRef) -> MediaRefFields {
    MediaRefFields {
        direct_path: reference.direct_path.clone(),
        media_key: reference.media_key.clone(),
        file_sha256: reference.file_sha256.clone(),
        file_enc_sha256: reference.file_enc_sha256.clone(),
        file_length: reference.file_length,
        media_type: whatsapp_rust::download::MediaType::Video,
    }
}

/// The retry fields of an archived sticker reference.
pub(in crate::whatsapp) fn sticker_fields(reference: &crate::StickerRef) -> MediaRefFields {
    MediaRefFields {
        direct_path: reference.direct_path.clone(),
        media_key: reference.media_key.clone(),
        file_sha256: reference.file_sha256.clone(),
        file_enc_sha256: reference.file_enc_sha256.clone(),
        file_length: reference.file_length,
        media_type: whatsapp_rust::download::MediaType::Sticker,
    }
}

/// The retry fields of the media inside a protocol message,
/// whichever kind it is (documents included: their bytes are
/// only ever fetched through the save path, which retries the
/// same way). `None` when the message carries no media or its
/// reference is incomplete.
pub(in crate::whatsapp) fn media_fields_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<MediaRefFields> {
    if let Some(reference) = photo_ref_of(proto) {
        return Some(photo_fields(&reference));
    }
    if let Some(reference) = voice_ref_of(proto) {
        return Some(voice_fields(&reference));
    }
    if let Some(reference) = video_ref_of(proto) {
        return Some(video_fields(&reference));
    }
    if let Some(reference) = sticker_ref_of(proto) {
        return Some(sticker_fields(&reference));
    }
    let document = unwrap_media_proto(proto).document_message.as_option()?;
    let direct_path = document.direct_path.clone().filter(|p| !p.is_empty())?;
    let media_key = document.media_key.clone().filter(|k| k.len() == 32)?;
    let file_sha256 = document.file_sha256.clone().filter(|h| h.len() == 32)?;
    let file_enc_sha256 = document.file_enc_sha256.clone().filter(|h| h.len() == 32)?;
    let file_length = document.file_length?;
    Some(MediaRefFields {
        direct_path,
        media_key,
        file_sha256,
        file_enc_sha256,
        file_length,
        media_type: whatsapp_rust::download::MediaType::Document,
    })
}

/// Downloads media into memory from uniform reference fields.
/// Used for the media-retry flow's second attempt, where the
/// reference is the archived (or proto-extracted) one with its
/// CDN path replaced by the re-upload's fresh path.
pub(in crate::whatsapp) async fn fetch_media_by_fields(
    client: &whatsapp_rust::Client,
    fields: &MediaRefFields,
) -> Result<Vec<u8>, String> {
    check_declared_length(Some(fields.file_length))?;
    let params = fields.download_params()?;
    client.download(&params, download_limits()).await.map_err(download_error_message)
}

/// Streams media into a file from uniform reference fields,
/// with [`download_proto`]'s discipline (owner-only file,
/// partial-file guard). Used for the media-retry flow's second
/// attempt on the save path and the video cache path.
pub(in crate::whatsapp) async fn download_fields_to_file(
    client: &whatsapp_rust::Client,
    fields: &MediaRefFields,
    dir: &std::path::Path,
    stem: &str,
    ext: &str,
) -> Result<std::path::PathBuf, String> {
    check_declared_length(Some(fields.file_length))?;
    let params = fields.download_params()?;
    let path = dir.join(format!("{stem}.{ext}"));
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

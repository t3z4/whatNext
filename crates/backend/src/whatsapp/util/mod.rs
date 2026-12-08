//! Small shared helpers for the whatsapp backend: poll-secret
//! bookkeeping, cache locking, JID parsing and message-target
//! construction, and media download into a message protobuf.
//!
//! Split per subject (WP-24): `secrets` holds the poll and event
//! secret caches, `download` the download core and error wording,
//! `refs` the per-kind media references and fetches, `meta` the
//! payload metadata extractors and retry targets, and `fields`
//! the uniform media-reference fields. This module re-exports
//! every item, so `super::util::*` paths are unchanged.

mod download;
mod fields;
mod meta;
mod refs;
mod secrets;

#[allow(unused_imports)]
pub(super) use download::{
    app_state_error_words, check_declared_length, download_error_message, download_limits,
    download_proto, error_words, media_part, proto_is_view_once, send_failure,
    send_failure_from_text, unwrap_media_proto, PartialFileGuard, MAX_DOWNLOAD_BYTES,
    STILL_SYNCING_WORDS,
};
#[allow(unused_imports)]
pub(super) use fields::{
    document_fields, download_fields_to_file, fetch_media_by_fields, media_fields_of, photo_fields,
    sticker_fields, video_fields, voice_fields, MediaRefFields,
};
#[allow(unused_imports)]
pub(super) use meta::{
    document_name_of, document_page_count_of, document_thumbnail_of, forwarding_of,
    gif_playback_of, location_thumbnail_of, mentioned_jids_of, photo_thumbnail_of, quoted_context_of,
    preview_thumbnail_of, record_retry_target, sticker_flags_of, sticker_thumbnail_of, RetryMark,
    RetryTargets, MAX_PHOTO_THUMBNAIL_BYTES,
};
#[allow(unused_imports)]
pub(super) use refs::{
    document_download_params, document_ref_of, download_document_by_ref, fetch_photo_by_ref,
    fetch_photo_bytes, fetch_poster_by_ref, fetch_poster_bytes, fetch_sticker_by_ref,
    fetch_sticker_bytes, fetch_video_file_by_ref, fetch_video_to_file, fetch_voice_by_ref,
    fetch_voice_bytes, photo_download_params, photo_ref_of, poster_download_params, poster_ref_of,
    sticker_download_params, sticker_ref_of, video_dimensions_of, video_download_params,
    video_ref_of, video_thumbnail_of, voice_download_params, voice_ref_of, voice_waveform_of,
    MAX_VIDEO_THUMBNAIL_BYTES, POSTER_DECLARED_BYTES,
};
#[allow(unused_imports)]
pub(super) use secrets::{
    cap_event_secrets, cap_poll_secrets, event_response_payload, poll_vote_payload,
    received_event_secret, received_poll_secret, selected_indices, EventSecrets, PollSecrets,
    ProtoCache, EVENT_SECRETS_CAP, POLL_SECRETS_CAP,
};

use whatsapp_rust::prelude::*;

/// Locks a session cache, recovering from poisoning instead of
/// panicking: a poisoned cache must not take down message handling.
pub(super) fn lock_cache<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Slot for the session's current background job of one kind: a new
/// job replaces the running one instead of racing it, so results
/// from an older job can never land after (and overwrite) a newer
/// job's. Holds only the abort handle; dropping the join handle
/// detaches the job, and the abort handle is what stops it.
pub(super) type LatestTask = std::sync::Arc<std::sync::Mutex<Option<tokio::task::AbortHandle>>>;

/// Spawns `task` as the slot's current job, aborting the job it
/// replaces. The replaced job is cancelled wherever it is suspended,
/// so whatever it would have emitted or stored never happens.
pub(super) fn spawn_latest(
    slot: &LatestTask,
    task: impl std::future::Future<Output = ()> + Send + 'static,
) {
    let handle = tokio::spawn(task);
    let replaced = lock_cache(slot).replace(handle.abort_handle());
    if let Some(replaced) = replaced {
        replaced.abort();
    }
}

/// Aborts the slot's current job, if one is running (session
/// teardown: the job belongs to the dying session and must not
/// deliver its result after the session has ended).
pub(super) fn abort_latest(slot: &LatestTask) {
    if let Some(handle) = lock_cache(slot).take() {
        handle.abort();
    }
}

/// Parses the owned parts of a message reference; the caller builds
/// the borrowing `MessageRef` in its own scope (the reference
/// borrows these parts, so it cannot outlive them).
pub(super) fn build_message_target(
    chat_jid: &str,
    message_id: &str,
    sender_jid: Option<&String>,
    _from_me: bool,
) -> Result<(Jid, Option<Jid>, whatsapp_rust::MessageId), String> {
    let chat = chat_jid
        .parse::<Jid>()
        .map_err(|e| format!("Invalid chat address: {}", error_words(&e)))?;
    let sender = sender_jid.and_then(|s| s.parse::<Jid>().ok());
    let mid = whatsapp_rust::MessageId::new(message_id)
        .map_err(|e| format!("Invalid message id: {}", error_words(&e)))?;
    Ok((chat, sender, mid))
}

/// Parses a participant address: a full JID passes through, a bare
/// phone number (any formatting) becomes a user JID.
pub(super) fn parse_address(text: &str) -> Result<Jid, String> {
    let text = text.trim();
    if text.contains('@') {
        text.parse::<Jid>().map_err(|e| format!("Invalid address: {}", error_words(&e)))
    } else {
        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
        if digits.len() < 7 {
            return Err(format!("\"{text}\" does not look like a phone number or address."));
        }
        Ok(Jid::pn(&digits))
    }
}

/// Seconds since the Unix epoch (for locally created chat rows).
pub(super) fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

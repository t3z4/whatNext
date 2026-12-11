use whatsapp_rust::prelude::*;

use super::*;

/// The largest wire thumbnail a photo reference will archive.
/// Same bound as the video thumbnail: a preview frame is a few
/// kilobytes, anything larger is not a thumbnail worth carrying.
pub(in crate::whatsapp) const MAX_PHOTO_THUMBNAIL_BYTES: usize = 256 * 1024;

/// Extracts the JPEG thumbnail a photo message's payload
/// carries: the photo itself at preview fidelity, produced by
/// the sender's client. `None` when the message is not a photo,
/// carries no thumbnail, or carries one too large to be a
/// thumbnail.
pub(in crate::whatsapp) fn photo_thumbnail_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<Vec<u8>> {
    let base = unwrap_media_proto(proto);
    let image =
        base.image_message.as_option().or_else(|| base.instant_image_message.as_option())?;
    image.jpeg_thumbnail.clone().filter(|t| !t.is_empty() && t.len() <= MAX_PHOTO_THUMBNAIL_BYTES)
}

/// Whether a video payload is marked as a GIF (VideoMessage
/// `gifPlayback`): the clip loops and wears no playback
/// controls. `false` for every other payload.
pub(in crate::whatsapp) fn gif_playback_of(proto: &whatsapp_rust::prelude::wa::Message) -> bool {
    let base = unwrap_media_proto(proto);
    base.video_message
        .as_option()
        .or_else(|| base.ptv_message.as_option())
        .and_then(|v| v.gif_playback)
        .unwrap_or(false)
}

/// A sticker payload's animation flags (StickerMessage
/// `isAnimated`, `isLottie`), `(false, false)` for every other
/// payload.
pub(in crate::whatsapp) fn sticker_flags_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> (bool, bool) {
    let base = unwrap_media_proto(proto);
    match base.sticker_message.as_option() {
        Some(sticker) => (sticker.is_animated.unwrap_or(false), sticker.is_lottie.unwrap_or(false)),
        None => (false, false),
    }
}

/// Extracts the static PNG frame a sticker payload embeds
/// (StickerMessage `pngThumbnail`): the sticker's own still
/// image, the only picture a Lottie sticker's payload carries.
/// Same bound as the photo thumbnail.
pub(in crate::whatsapp) fn sticker_thumbnail_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<Vec<u8>> {
    let sticker = unwrap_media_proto(proto).sticker_message.as_option()?;
    sticker.png_thumbnail.clone().filter(|t| !t.is_empty() && t.len() <= MAX_PHOTO_THUMBNAIL_BYTES)
}

/// Extracts the JPEG thumbnail a document payload embeds
/// (DocumentMessage `jpegThumbnail`): the document's own
/// preview image. Same bound as the photo thumbnail.
pub(in crate::whatsapp) fn document_thumbnail_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<Vec<u8>> {
    let document = unwrap_media_proto(proto).document_message.as_option()?;
    document
        .jpeg_thumbnail
        .clone()
        .filter(|t| !t.is_empty() && t.len() <= MAX_PHOTO_THUMBNAIL_BYTES)
}

/// A document's own file name as the sender's client stated it
/// (DocumentMessage `fileName`, falling back to its `title`).
/// `None` when the payload states neither.
pub(in crate::whatsapp) fn document_name_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<String> {
    let document = unwrap_media_proto(proto).document_message.as_option()?;
    document
        .file_name
        .clone()
        .filter(|n| !n.is_empty())
        .or_else(|| document.title.clone().filter(|n| !n.is_empty()))
}

/// A document's stated page count (DocumentMessage
/// `pageCount`), when it stated a positive one.
pub(in crate::whatsapp) fn document_page_count_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<u32> {
    let document = unwrap_media_proto(proto).document_message.as_option()?;
    document.page_count.filter(|n| *n > 0)
}

/// Extracts the map snapshot a location payload embeds
/// (LocationMessage `jpegThumbnail`): a real picture of the
/// place, made by the sender's client. Same bound as the photo
/// thumbnail.
pub(in crate::whatsapp) fn location_thumbnail_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<Vec<u8>> {
    let base = unwrap_media_proto(proto);
    // Only the static pin's snapshot: a live location's
    // snapshot pictures the live position, and live locations
    // are unsupported on linked devices (their messages file
    // as placeholders, never as cards), so theirs is not
    // carried.
    let thumb = base.location_message.as_option().and_then(|l| l.jpeg_thumbnail.clone());
    thumb.filter(|t| !t.is_empty() && t.len() <= MAX_PHOTO_THUMBNAIL_BYTES)
}

/// Extracts the preview image an extended-text payload embeds
/// (ExtendedTextMessage `jpegThumbnail`): the preview's own
/// picture, attached by the sender's client. The receiver never
/// fetches a preview image itself. Same bound as the photo
/// thumbnail.
pub(in crate::whatsapp) fn preview_thumbnail_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<Vec<u8>> {
    let extended = proto.get_base_message().extended_text_message.as_option()?;
    extended
        .jpeg_thumbnail
        .clone()
        .filter(|t| !t.is_empty() && t.len() <= MAX_PHOTO_THUMBNAIL_BYTES)
}

/// The JIDs a message mentions, from the context info of
/// every sub-message kind that carries one (text, photo,
/// video, document, audio, sticker, buttons, list,
/// interactive, location, contact, product, template, group
/// invite, poll, event, album). The wire lists them as full
/// JID strings; the body text carries them as `@<user>`
/// spans. Order is wire order, duplicates removed.
pub(in crate::whatsapp) fn mentioned_jids_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Vec<String> {
    let base = unwrap_media_proto(proto);
    let mut out: Vec<String> = Vec::new();
    let mut push = |context: Option<&whatsapp_rust::prelude::wa::ContextInfo>| {
        if let Some(context) = context {
            for jid in &context.mentioned_jid {
                if !jid.is_empty() && !out.contains(jid) {
                    out.push(jid.clone());
                }
            }
        }
    };
    if let Some(m) = base.extended_text_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.image_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.video_message.as_option().or_else(|| base.ptv_message.as_option()) {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.document_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.audio_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.sticker_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.buttons_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.list_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.interactive_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.location_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.live_location_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.contact_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.contacts_array_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.product_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.template_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.group_invite_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.poll_creation_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.event_message.as_option() {
        push(m.context_info.as_option());
    }
    if let Some(m) = base.album_message.as_option() {
        push(m.context_info.as_option());
    }
    out
}

/// Where a media message can be re-addressed for the media
/// retry flow: who authored it, in which chat. The flow asks
/// the author's device to re-upload the media, so it needs the
/// same addressing a receipt for the message would carry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::whatsapp) struct RetryMark {
    /// True when this device sent the message.
    pub from_me: bool,
    /// Author JID (the participant, for a group message).
    pub sender_jid: Option<String>,
}

/// Session-scoped retry addressing, keyed by (chat JID,
/// message ID) like the proto cache. Filled for every message
/// the session translates (live and history), consulted only
/// when a media download fails.
pub(in crate::whatsapp) type RetryTargets = std::sync::Arc<
    std::sync::Mutex<(
        std::collections::HashMap<(String, String), RetryMark>,
        std::collections::VecDeque<(String, String)>,
    )>,
>;

/// The forwarding state a message's context info states: whether
/// the sender's client marked it forwarded, and the forwarding
/// counter it carried (`forwarding_score`). The counter is what
/// WhatsApp's "Forwarded many times" label reads (see
/// [`crate::FORWARDED_MANY_TIMES_THRESHOLD`]); a payload with no
/// context info, or one that states neither field, yields
/// `(false, 0)`. Read with the same per-kind walk as
/// [`mentioned_jids_of`]: in practice one content kind is set,
/// but the walk reads whichever slot the payload used.
pub(in crate::whatsapp) fn forwarding_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> (bool, u32) {
    let base = unwrap_media_proto(proto);
    let mut forwarded = false;
    let mut score = 0u32;
    let mut read = |context: Option<&whatsapp_rust::prelude::wa::ContextInfo>| {
        if let Some(context) = context {
            forwarded |= context.is_forwarded.unwrap_or(false);
            score = score.max(context.forwarding_score.unwrap_or(0));
        }
    };
    if let Some(m) = base.extended_text_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.image_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.video_message.as_option().or_else(|| base.ptv_message.as_option()) {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.document_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.audio_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.sticker_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.buttons_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.list_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.interactive_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.location_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.live_location_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.contact_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.contacts_array_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.product_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.template_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.group_invite_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.poll_creation_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.event_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.album_message.as_option() {
        read(m.context_info.as_option());
    }
    (forwarded, score)
}

/// The quote context a message carries, read with the same
/// per-kind walk as [`mentioned_jids_of`], returned as
/// `(participant, excerpt, stanza_id)`: the quoted author's
/// JID (the context's participant), the quoted payload's own
/// text (its caption for a media payload, never for a
/// view-once or revoked quoted payload) and the quoted
/// message's protocol ID (the context's stanza ID).
/// A reply can ride any content kind (a captioned photo
/// replying to a message carries its context on the image
/// slot, not the text slot), so every slot is read and the
/// first one stating a stanza ID wins. `None` when no slot
/// states one: the message quotes nothing the jump could
/// name.
pub(in crate::whatsapp) fn quoted_context_of(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> Option<(Option<String>, Option<String>, String)> {
    let base = unwrap_media_proto(proto);
    let mut found: Option<(Option<String>, Option<String>, String)> = None;
    let mut read = |context: Option<&whatsapp_rust::prelude::wa::ContextInfo>| {
        if found.is_some() {
            return;
        }
        let Some(context) = context else { return };
        let Some(stanza_id) = context.stanza_id.clone().filter(|id| !id.is_empty()) else {
            return;
        };
        // A sealed or revoked original carries no excerpt
        // across the boundary: a view-once payload's
        // caption and a revoke protocol payload are not
        // quote text, whatever a peer client stated.
        let excerpt = context.quoted_message.as_option().and_then(|q| {
            let revoked = q.protocol_message.as_option().is_some_and(|protocol| {
                protocol.r#type
                    == Some(whatsapp_rust::prelude::wa::message::protocol_message::Type::REVOKE)
            });
            if revoked || super::proto_is_view_once(q) {
                None
            } else {
                q.text_content().map(ToOwned::to_owned)
            }
        });
        found = Some((context.participant.clone(), excerpt, stanza_id));
    };
    if let Some(m) = base.extended_text_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.image_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.video_message.as_option().or_else(|| base.ptv_message.as_option()) {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.document_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.audio_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.sticker_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.buttons_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.list_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.interactive_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.location_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.live_location_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.contact_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.contacts_array_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.product_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.template_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.group_invite_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.poll_creation_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.event_message.as_option() {
        read(m.context_info.as_option());
    }
    if let Some(m) = base.album_message.as_option() {
        read(m.context_info.as_option());
    }
    found
}

/// Records one message's retry addressing, with the proto
/// cache's FIFO eviction discipline.
pub(in crate::whatsapp) fn record_retry_target(
    targets: &RetryTargets,
    chat_jid: &str,
    message_id: &str,
    mark: RetryMark,
) {
    let key = (chat_jid.to_owned(), message_id.to_owned());
    let mut guard = lock_cache(targets);
    if guard.0.len() > 4000 {
        for _ in 0..200 {
            if let Some(old) = guard.1.pop_front() {
                guard.0.remove(&old);
            }
        }
    }
    if !guard.0.contains_key(&key) {
        guard.1.push_back(key.clone());
    }
    guard.0.insert(key, mark);
}

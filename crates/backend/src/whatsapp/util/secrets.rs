use whatsapp_rust::prelude::*;

use super::*;

/// Session-scoped cache of protocol payloads, keyed by
/// (chat JID, message ID). Forward and media download need the
/// original payload (media keys live only there); the archive
/// deliberately does not store protocol payloads, so both actions
/// cover messages seen during the current session.
pub(in crate::whatsapp) type ProtoCache = std::sync::Arc<
    std::sync::Mutex<(
        std::collections::HashMap<
            (String, String),
            std::sync::Arc<whatsapp_rust::prelude::wa::Message>,
        >,
        std::collections::VecDeque<(String, String)>,
    )>,
>;

/// Session-scoped poll secrets, keyed by (chat JID, message ID):
/// voting needs the creation secret, and so does decrypting
/// other people's votes. The backend caches it when this session
/// creates a poll AND when a poll creation message arrives,
/// because the secret travels inside the creation message's
/// context info (that is how every WhatsApp client learns it).
/// The app additionally archives the secret with the poll in its
/// encrypted archive and hands it back at the start of later
/// sessions ([`crate::BackendCommand::RegisterPollSecret`]),
/// which is what keeps polls from before the session votable
/// and talliable. A poll whose secret none of those paths
/// supplied answers votes with an honest error and its incoming
/// votes are dropped undecrypted. Secrets are never logged.
pub(in crate::whatsapp) type PollSecrets = std::sync::Arc<
    std::sync::Mutex<std::collections::HashMap<(String, String), (String, Vec<u8>, Vec<String>)>>,
>;

/// The session's event-secret cache: `(chat JID, event message
/// ID) -> (creator JID, secret)`. The event counterpart of
/// [`PollSecrets`], with the same lifecycle: filled when this
/// device creates an event and when an event creation message
/// arrives (the secret travels inside the creation message's
/// context info), topped up from the app's archive through
/// [`crate::BackendCommand::RegisterEventSecret`]. An event
/// whose secret none of those paths supplied answers responses
/// and edits with an honest error, and its incoming responses
/// are dropped undecrypted. Secrets are never logged.
pub(in crate::whatsapp) type EventSecrets = std::sync::Arc<
    std::sync::Mutex<std::collections::HashMap<(String, String), (String, Vec<u8>)>>,
>;

/// Cap for the event-secret cache, with the same bound and the
/// same eviction safety as [`POLL_SECRETS_CAP`].
pub(in crate::whatsapp) const EVENT_SECRETS_CAP: usize = 1000;

pub(in crate::whatsapp) fn cap_event_secrets(secrets: &EventSecrets) {
    let mut map = lock_cache(secrets);
    while map.len() > EVENT_SECRETS_CAP {
        match map.keys().next().cloned() {
            Some(key) => {
                map.remove(&key);
            }
            None => break,
        }
    }
}

/// The inner message of one envelope layer around a creation
/// payload: a channel comment's body, or the message inside
/// any of the future-proof envelopes the classifier descends
/// into (`classify_unwrapped_deep` in translate.rs, whose
/// field set this mirrors exactly). The vendored base walk
/// peels none of these, so a creation carried in one of them
/// is invisible to a plain base walk.
fn creation_envelope_inner(
    msg: &whatsapp_rust::prelude::wa::Message,
) -> Option<&whatsapp_rust::prelude::wa::Message> {
    if let Some(inner) = msg.comment_message.as_option().and_then(|c| c.message.as_option()) {
        return Some(inner);
    }
    let envelope = msg
        .bot_invoke_message
        .as_option()
        .or_else(|| msg.bot_task_message.as_option())
        .or_else(|| msg.bot_forwarded_message.as_option())
        .or_else(|| msg.lottie_sticker_message.as_option())
        .or_else(|| msg.associated_child_message.as_option())
        .or_else(|| msg.question_message.as_option())
        .or_else(|| msg.question_reply_message.as_option())
        .or_else(|| msg.poll_creation_message_v4.as_option())
        .or_else(|| msg.group_mentioned_message.as_option())
        .or_else(|| msg.status_mention_message.as_option())
        .or_else(|| msg.group_status_mention_message.as_option())
        .or_else(|| msg.spoiler_message.as_option())
        .or_else(|| msg.limit_sharing_message.as_option())
        .or_else(|| msg.audio_sticker_message.as_option())
        .or_else(|| msg.event_cover_image.as_option())
        .or_else(|| msg.poll_creation_option_image_message.as_option())
        .or_else(|| msg.status_add_yours.as_option())
        .or_else(|| msg.newsletter_scheduled_message.as_option());
    envelope.and_then(|e| e.message.as_option())
}

/// The inner message of one standard-wrapper layer: the first
/// wrapper field the vendored base walk peels, in that walk's
/// own field order (`get_base_message` in the library's
/// proto_helpers.rs: device-sent, ephemeral, view-once,
/// view-once v2, view-once v2 extension, document-with-caption,
/// edited). The base walk peels every one of these in a single
/// pass and so never exposes the intermediate layers; this
/// descends exactly one layer, so a walk that inspects each
/// node on the way down visits them all.
fn standard_wrapper_inner(
    msg: &whatsapp_rust::prelude::wa::Message,
) -> Option<&whatsapp_rust::prelude::wa::Message> {
    msg.device_sent_message
        .as_option()
        .and_then(|w| w.message.as_option())
        .or_else(|| msg.ephemeral_message.as_option().and_then(|w| w.message.as_option()))
        .or_else(|| msg.view_once_message.as_option().and_then(|w| w.message.as_option()))
        .or_else(|| msg.view_once_message_v2.as_option().and_then(|w| w.message.as_option()))
        .or_else(|| {
            msg.view_once_message_v2_extension.as_option().and_then(|w| w.message.as_option())
        })
        .or_else(|| {
            msg.document_with_caption_message.as_option().and_then(|w| w.message.as_option())
        })
        .or_else(|| msg.edited_message.as_option().and_then(|w| w.message.as_option()))
}

/// One layer down through any wrapper a payload can sit
/// under: a standard wrapper, or one of the envelope layers
/// [`creation_envelope_inner`] descends. Shared by the walks
/// that must visit every node between the outer message and
/// the payload it carries.
fn wrapped_inner(
    msg: &whatsapp_rust::prelude::wa::Message,
) -> Option<&whatsapp_rust::prelude::wa::Message> {
    standard_wrapper_inner(msg).or_else(|| creation_envelope_inner(msg))
}

/// Whether a message itself carries a creation payload (any
/// poll creation slot the classifier accepts, or an event):
/// the descent stops here, because this is the base the
/// payload fields and its context secret are read from.
fn carries_creation(msg: &whatsapp_rust::prelude::wa::Message) -> bool {
    msg.poll_creation_message.as_option().is_some()
        || msg.poll_creation_message_v3.as_option().is_some()
        || msg.poll_creation_message_v2.as_option().is_some()
        || msg.poll_creation_message_v5.as_option().is_some()
        || msg.poll_creation_message_v6.as_option().is_some()
        || msg.event_message.as_option().is_some()
}

/// The unwrapped base message a creation payload lives on:
/// the library's base walk (device-sent, ephemeral, view-once
/// and the other standard wrappers), repeated to a fixed
/// point like [`unwrap_media_proto`], plus a descent through
/// every envelope layer the classifier accepts (comment and
/// future-proof envelopes, including the poll creation v4
/// envelope), whose inner message carries the payload.
/// Payload fields are read from here, never from a wrapper.
fn unwrapped_creation_base(
    msg: &whatsapp_rust::prelude::wa::Message,
) -> &whatsapp_rust::prelude::wa::Message {
    let mut current = msg.get_base_message();
    for _ in 0..8 {
        if carries_creation(current) {
            break;
        }
        if let Some(inner) = creation_envelope_inner(current) {
            current = inner.get_base_message();
            continue;
        }
        let next = current.get_base_message();
        if std::ptr::eq(next, current) {
            break;
        }
        current = next;
    }
    current
}

/// One message's context-info secret, when it carries a
/// non-empty one.
fn context_secret(msg: &whatsapp_rust::prelude::wa::Message) -> Option<Vec<u8>> {
    msg.message_context_info
        .as_option()
        .and_then(|ctx| ctx.message_secret.clone())
        .filter(|s| !s.is_empty())
}

/// A creation message's secret: the outer message's context
/// info first, then each wrapper layer's on the way in, and
/// the unwrapped base message's last, the order the library's
/// secret extraction uses (a wrapped creation may carry the
/// secret on any layer: a comment-wrapped poll, for instance,
/// keeps it on the envelope message inside the comment, which
/// is neither the outermost message nor the base).
fn creation_secret(
    msg: &whatsapp_rust::prelude::wa::Message,
    base: &whatsapp_rust::prelude::wa::Message,
) -> Option<Vec<u8>> {
    let mut current = msg;
    for _ in 0..16 {
        if let Some(secret) = context_secret(current) {
            return Some(secret);
        }
        if std::ptr::eq(current, base) {
            break;
        }
        // One layer at a time: the base walk would jump straight
        // to the base and skip the secret of any intermediate
        // wrapper layer (a device-sent over ephemeral stack, for
        // instance, carries it on the middle message).
        match wrapped_inner(current) {
            Some(inner) => current = inner,
            None => break,
        }
    }
    context_secret(base)
}

/// Extracts the creation secret from a received event creation
/// message, or None for anything else. The secret is the
/// `message_secret` of the message context info, exactly as
/// for polls ([`received_poll_secret`]).
pub(in crate::whatsapp) fn received_event_secret(
    msg: &whatsapp_rust::prelude::wa::Message,
) -> Option<Vec<u8>> {
    let base = unwrapped_creation_base(msg);
    base.event_message.as_option()?;
    creation_secret(msg, base)
}

/// Extracts an event response's routing and ciphertext from a
/// protocol message: the event's message ID (from the
/// response's creation message key) and the encrypted payload
/// with its IV. Returns `None` for anything that is not an event
/// response carrying both parts. Decryption itself needs the
/// creator and responder JIDs in their wire forms, so it
/// happens in the session's message handler, not here.
pub(in crate::whatsapp) fn event_response_payload(
    msg: &whatsapp_rust::prelude::wa::Message,
) -> Option<(String, Vec<u8>, Vec<u8>)> {
    // A response can arrive wrapped like a creation can (a
    // device-sent response from the account's other device, an
    // ephemeral chat): walk the wrapper chain node by node and
    // read the payload from whichever node carries it.
    let mut current = msg;
    for _ in 0..16 {
        if let Some(payload) = event_response_on(current) {
            return Some(payload);
        }
        current = wrapped_inner(current)?;
    }
    None
}

/// One node's own event response payload, without unwrapping.
fn event_response_on(
    msg: &whatsapp_rust::prelude::wa::Message,
) -> Option<(String, Vec<u8>, Vec<u8>)> {
    let response = msg.enc_event_response_message.as_option()?;
    let event_id = response
        .event_creation_message_key
        .as_option()
        .and_then(|key| key.id.clone())
        .filter(|id| !id.is_empty())?;
    let payload = response.enc_payload.clone().filter(|p| !p.is_empty())?;
    let iv = response.enc_iv.clone().filter(|iv| !iv.is_empty())?;
    Some((event_id, payload, iv))
}

/// Cap for the poll-secret cache, mirroring the proto cache's
/// bound. Secrets are a session convenience: evicting one only
/// means that poll answers with the honest "cannot vote" error, so
/// arbitrary eviction past the cap is safe.
pub(in crate::whatsapp) const POLL_SECRETS_CAP: usize = 1000;

pub(in crate::whatsapp) fn cap_poll_secrets(secrets: &PollSecrets) {
    let mut map = lock_cache(secrets);
    while map.len() > POLL_SECRETS_CAP {
        match map.keys().next().cloned() {
            Some(key) => {
                map.remove(&key);
            }
            None => break,
        }
    }
}

/// Extracts (creation secret, option names) from a received poll
/// creation message, or None for anything else. The secret is the
/// `message_secret` of the message context info; the option names
/// come from the poll body itself (the vote command refers to
/// options by index into this list).
pub(in crate::whatsapp) fn received_poll_secret(
    msg: &whatsapp_rust::prelude::wa::Message,
) -> Option<(Vec<u8>, Vec<String>)> {
    // Every poll creation field the classifier accepts: the
    // newer versions are the same struct in later slots and
    // carry their creation secret in the same context info.
    // The fields are read from the unwrapped base message,
    // so a wrapped creation (ephemeral, device-sent, the v4
    // future-proof envelope) yields its poll like the
    // classifier sees it.
    let base = unwrapped_creation_base(msg);
    let poll = base
        .poll_creation_message
        .as_option()
        .or_else(|| base.poll_creation_message_v3.as_option())
        .or_else(|| base.poll_creation_message_v2.as_option())
        .or_else(|| base.poll_creation_message_v5.as_option())
        .or_else(|| base.poll_creation_message_v6.as_option())?;
    let secret = creation_secret(msg, base)?;
    let names = poll.options.iter().map(|o| o.option_name.clone().unwrap_or_default()).collect();
    Some((secret, names))
}

/// Extracts a poll vote's routing and ciphertext from a protocol
/// message: the poll's message ID (from the vote's creation
/// message key) and the encrypted payload + IV. Returns `None`
/// for anything that is not a poll vote carrying both parts.
/// Decryption itself needs the client (the creator/voter PN/LID
/// aliases live in its mapping cache), so it happens in the
/// session's message handler, not here.
pub(in crate::whatsapp) fn poll_vote_payload(
    msg: &whatsapp_rust::prelude::wa::Message,
) -> Option<(String, Vec<u8>, Vec<u8>)> {
    // A vote can arrive wrapped like a creation can (an
    // ephemeral chat above all): walk the wrapper chain node
    // by node and read the payload from whichever node
    // carries it.
    let mut current = msg;
    for _ in 0..16 {
        if let Some(payload) = poll_vote_on(current) {
            return Some(payload);
        }
        current = wrapped_inner(current)?;
    }
    None
}

/// One node's own poll vote payload, without unwrapping.
fn poll_vote_on(msg: &whatsapp_rust::prelude::wa::Message) -> Option<(String, Vec<u8>, Vec<u8>)> {
    let update = msg.poll_update_message.as_option()?;
    let poll_id = update
        .poll_creation_message_key
        .as_option()
        .and_then(|key| key.id.clone())
        .filter(|id| !id.is_empty())?;
    let vote = update.vote.as_option()?;
    let payload = vote.enc_payload.clone().filter(|p| !p.is_empty())?;
    let iv = vote.enc_iv.clone().filter(|iv| !iv.is_empty())?;
    Some((poll_id, payload, iv))
}

/// Maps decrypted vote option hashes back to option indices.
/// Votes reference options by the SHA-256 of the option name
/// (see `wacore::poll::compute_option_hash`); a hash that names
/// no option of this poll is dropped. The result is sorted and
/// deduplicated: it is the voter's current selection set.
pub(in crate::whatsapp) fn selected_indices(
    option_names: &[String],
    hashes: &[Vec<u8>],
) -> Vec<usize> {
    let known: Vec<([u8; 32], usize)> = option_names
        .iter()
        .enumerate()
        .map(|(idx, name)| (whatsapp_rust::wacore::poll::compute_option_hash(name), idx))
        .collect();
    let mut out: Vec<usize> = hashes
        .iter()
        .filter_map(|hash| {
            let hash: &[u8; 32] = hash.as_slice().try_into().ok()?;
            known.iter().find(|(known, _)| known == hash).map(|(_, idx)| *idx)
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

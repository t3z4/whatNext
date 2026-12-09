use whatsapp_rust::prelude::*;

/// Peels every wrapper layer (ephemeral, view-once and its v2
/// forms, device-sent, edited, captioned documents) off a protocol
/// message, down to the message that carries the payload fields.
/// The library's `get_base_message` makes one pass in a fixed
/// wrapper order, so a view-once message inside an ephemeral one
/// (or any repeated nesting) survives a single call; repeat until
/// a pass changes nothing.
pub(in crate::whatsapp) fn unwrap_media_proto(
    proto: &whatsapp_rust::prelude::wa::Message,
) -> &whatsapp_rust::prelude::wa::Message {
    let mut current = proto.get_base_message();
    for _ in 0..8 {
        let next = current.get_base_message();
        if std::ptr::eq(next, current) {
            break;
        }
        current = next;
    }
    // An album child arrives inside an associated-child
    // envelope: the media payload lives in the envelope's inner
    // message, so the walk descends into it (and re-runs the
    // base walk there) before any extractor reads a slot.
    if let Some(inner) =
        current.associated_child_message.as_option().and_then(|e| e.message.as_option())
    {
        let mut inner_current = inner.get_base_message();
        for _ in 0..8 {
            let next = inner_current.get_base_message();
            if std::ptr::eq(next, inner_current) {
                break;
            }
            inner_current = next;
        }
        return inner_current;
    }
    current
}

/// Whether a protocol message carries view-once media, in any of
/// its wrapper forms (v1, v2, v2 extension) or in the in-band
/// form (the media's own `viewOnce` field, no wrapper). The walk cannot ride
/// on `get_base_message`: one library pass peels device-sent,
/// ephemeral, and view-once in a single fixed order, so it can
/// step clean over a view-once layer without ever exposing it as
/// the current message. Instead the wrappers that can enclose a
/// view-once message (device-sent, ephemeral) are descended one
/// layer at a time and every layer is checked. An ephemeral
/// wrapper alone does not make a message view-once: disappearing
/// media that is not view-once stays downloadable and
/// forwardable while it exists.
pub(in crate::whatsapp) fn proto_is_view_once(proto: &whatsapp_rust::prelude::wa::Message) -> bool {
    let mut current = proto;
    for _ in 0..8 {
        if current.view_once_message.as_option().is_some()
            || current.view_once_message_v2.as_option().is_some()
            || current.view_once_message_v2_extension.as_option().is_some()
        {
            return true;
        }
        // The in-band form: newer clients set the media's own
        // viewOnce field (image 25, video 20, audio 21) with no
        // wrapper at all. A wrapper-only probe reads those as
        // ordinary media, downloadable and forwardable, which
        // is exactly what the sender marked them not to be.
        let in_band = current
            .image_message
            .as_option()
            .and_then(|m| m.view_once)
            .or_else(|| current.video_message.as_option().and_then(|m| m.view_once))
            .or_else(|| current.ptv_message.as_option().and_then(|m| m.view_once))
            .or_else(|| current.audio_message.as_option().and_then(|m| m.view_once));
        if in_band == Some(true) {
            return true;
        }
        let inner = current
            .device_sent_message
            .as_option()
            .and_then(|dsm| dsm.message.as_option())
            .or_else(|| current.ephemeral_message.as_option().and_then(|w| w.message.as_option()));
        let Some(inner) = inner else { return false };
        current = inner;
    }
    false
}

/// Hard cap on one media download, in plaintext bytes. WhatsApp
/// allows documents up to about 2 GB and the declared length is
/// sender-controlled, so without a cap one hostile or accidental
/// giant file could fill the disk and the RAM of the machine
/// running whatNext. 512 MiB sits far above
/// anything WhatsApp itself produces in practice (its videos are
/// recompressed to tens of megabytes) while keeping a single save
/// bounded.
pub(in crate::whatsapp) const MAX_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;

/// Wire allowance on top of the plaintext cap: the ciphertext
/// carries CBC padding and a MAC beyond the plaintext, so the wire
/// budget needs a little slack or a file exactly at the cap would
/// fail on its overhead.
const DOWNLOAD_WIRE_SLACK_BYTES: u64 = 1024 * 1024;

pub(in crate::whatsapp) fn download_limits() -> whatsapp_rust::download::DownloadLimits {
    whatsapp_rust::download::DownloadLimits::new(
        MAX_DOWNLOAD_BYTES + DOWNLOAD_WIRE_SLACK_BYTES,
        MAX_DOWNLOAD_BYTES,
    )
}

fn too_large_message() -> String {
    format!(
        "That file is too large to download (the limit is {} MB).",
        MAX_DOWNLOAD_BYTES / 1024 / 1024
    )
}

/// Rejects a download whose declared plaintext length already
/// exceeds the cap, before any network traffic. The declared length
/// is sender-controlled, so this is only a fast path: the library
/// budget from [`download_limits`] enforces the same cap
/// mid-transfer when the declaration understates the real size.
pub(in crate::whatsapp) fn check_declared_length(declared: Option<u64>) -> Result<(), String> {
    match declared {
        Some(len) if len > MAX_DOWNLOAD_BYTES => Err(too_large_message()),
        _ => Ok(()),
    }
}

/// The downloadable media inside an unwrapped protocol message,
/// with the file extension for its kind.
pub(in crate::whatsapp) fn media_part<'p>(
    proto: &'p whatsapp_rust::prelude::wa::Message,
) -> Option<(&'p (dyn whatsapp_rust::download::Downloadable + 'p), &'static str)> {
    if let Some(m) = proto.image_message.as_option() {
        return Some((m, "jpg"));
    }
    if let Some(m) = proto.video_message.as_option().or_else(|| proto.ptv_message.as_option()) {
        return Some((m, "mp4"));
    }
    if let Some(m) = proto.audio_message.as_option() {
        return Some((m, "ogg"));
    }
    if let Some(m) = proto.document_message.as_option() {
        return Some((m, "bin"));
    }
    if let Some(m) = proto.sticker_message.as_option() {
        return Some((m, "webp"));
    }
    None
}

/// The classifier's fragment for an app-state write attempted
/// before the collection's bootstrap completed: a premature
/// attempt, not a failure of the action itself. Callers that
/// apply state on the session's behalf (the link-previews
/// handover) match on this fragment to stay silent in that
/// window instead of reporting an error the user cannot act
/// on; user-initiated chat actions keep the wording, where
/// waiting for the sync is the actionable answer.
pub(in crate::whatsapp) const STILL_SYNCING_WORDS: &str =
    "chats are still syncing; wait for the sync to finish and try again";

/// The backend boundary's error whitelist: a raw
/// library error never crosses into an event message. This
/// classifier maps a raw error to one of a fixed set of
/// category fragments; the call site keeps its own action
/// prefix ("Sending failed: " plus the fragment), and the raw
/// error is logged here so nothing is lost. Local I/O errors
/// never come through here: the call sites that create folders
/// and files keep the OS wording, which is the wording that
/// helps there. A fragment is a fixed point of the classifier,
/// so an error already classified by an inner layer (a send
/// helper's "upload: ..." string, say) classifies to the same
/// words again at the outer layer instead of degrading.
pub(in crate::whatsapp) fn error_words<E: std::fmt::Display + ?Sized>(error: &E) -> &'static str {
    let raw = error.to_string();
    tracing::warn!("backend error at the boundary: {raw}");
    let m = raw.to_lowercase();
    if m.contains("timed out") || m.contains("timeout") || m.contains("deadline") {
        "it took too long; check the connection and try again"
    } else if m.contains("connection")
        || m.contains("network")
        || m.contains("socket")
        || m.contains("dns")
        || m.contains("broken pipe")
        || m.contains("stream closed")
    {
        "the connection had a problem; check the internet and try again"
    } else if m.contains("not authorized")
        || m.contains("forbidden")
        || m.contains("401")
        || m.contains("403")
    {
        "WhatsApp refused it for this account"
    } else if (m.contains("rate") && m.contains("limit"))
        || m.contains("too many requests")
        || m.contains("429")
    {
        "WhatsApp is rate limiting this account; wait a while and try again"
    } else if m.contains("item-not-found") || m.contains("not found") || m.contains("404") {
        "it no longer exists"
    } else if m.contains("too large") || m.contains("limit exceeded") || m.contains("exceeds") {
        "it is too large"
    } else if m.contains("invalid") && (m.contains("jid") || m.contains("address")) {
        "the address was not accepted"
    } else if m.contains("bootstrap has not completed") || m.contains("no app state sync key") {
        // The app-state (syncd) patch a chat action sends cannot
        // be built until the collection's initial sync has
        // landed: the library refuses it while the bootstrap is
        // incomplete, and before that it may not even hold a sync
        // key. Both are the same user situation, a mark or other
        // chat action attempted while chats are still syncing.
        STILL_SYNCING_WORDS
    } else if m.contains("still conflicting") || m.contains("conflicted on") {
        // The library rebuilt the patch against the winning
        // device's base on every attempt and still lost: another
        // device kept changing the same chat at the same time.
        "the chat kept changing on another device at the same time; try again"
    } else if m.contains("collection mismatch") || m.contains("unreadable app-state patch response")
    {
        "WhatsApp sent a reply that could not be read; try again"
    } else {
        "it failed; try again"
    }
}

/// The error words for one app-state (syncd) chat action, the
/// failure domain of `mark_chat_as_read` and its siblings. Most
/// of that domain classifies through [`error_words`] like every
/// other backend error. The one shape it cannot carry is a
/// server rejection: the library's message ends with the
/// server's own error (`rejected: fatal error 404: ...`,
/// `rejected: retryable error 503: ...`), and the fixed
/// fragments would either flatten it to the generic fallback or
/// misread a code inside it (a 404 rejection is not a thing
/// that "no longer exists"). A rejection therefore keeps the
/// server's words as the reason, which is the actual reason the
/// action failed; the raw error is still logged at the boundary
/// by [`error_words`]'s contract, mirrored here for this path.
pub(in crate::whatsapp) fn app_state_error_words<E: std::fmt::Display + ?Sized>(
    error: &E,
) -> String {
    let raw = error.to_string();
    if let Some((_, tail)) = raw.split_once("rejected:") {
        let tail = tail.trim();
        if !tail.is_empty() {
            tracing::warn!("backend error at the boundary: {raw}");
            return format!("WhatsApp rejected it: {tail}");
        }
    }
    error_words(error).to_owned()
}

/// Classifies a typed library send error into the structured
/// failure the app localizes ([`crate::SendFailure`]), logging
/// the raw error with its stage. A typed classification
/// lets the app localize the failure and tell a timeout in
/// the preparatory queries from a refused write. The
/// library's `SendError` is typed, so the classification
/// matches variants, not words; only the internal catch-all
/// variants fall back to reading the error text, and only
/// for the kind. The stage of an IQ failure follows from the
/// chat kind, because the preparatory IQ a send pays is the
/// group routing fetch for a group and the device-list (and
/// LID) resolution for a direct chat, while the stanza write
/// itself is not an IQ at all.
pub(in crate::whatsapp) fn send_failure(
    error: &whatsapp_rust::SendError,
    is_group: bool,
) -> crate::SendFailure {
    use crate::{SendFailure, SendFailureKind as Kind, SendFailureStage as Stage};
    use whatsapp_rust::request::IqError;
    use whatsapp_rust::{ClientError, SendError};

    let prep_stage = if is_group { Stage::PrepGroup } else { Stage::PrepDevices };
    let iq_failure = |iq: &IqError| match iq {
        IqError::Timeout => SendFailure { kind: Kind::Timeout, stage: prep_stage },
        IqError::ServerError { .. } => SendFailure { kind: Kind::Rejected, stage: prep_stage },
        IqError::NotConnected | IqError::Socket(_) | IqError::Disconnected(_) => {
            SendFailure { kind: Kind::Offline, stage: prep_stage }
        }
        _ => SendFailure { kind: Kind::Other, stage: prep_stage },
    };
    let failure = match error {
        SendError::Iq(iq) => iq_failure(iq),
        SendError::Client(ClientError::Iq(iq)) => iq_failure(iq),
        SendError::NotLoggedIn
        | SendError::Client(ClientError::NotLoggedIn | ClientError::NotConnected) => {
            SendFailure { kind: Kind::Offline, stage: Stage::Other }
        }
        SendError::Client(ClientError::Socket(_)) => {
            SendFailure { kind: Kind::Offline, stage: Stage::Write }
        }
        SendError::Client(ClientError::EncryptSend(_)) => {
            SendFailure { kind: Kind::Other, stage: Stage::Write }
        }
        SendError::NoRecipientDevice(_) | SendError::PrimaryDeviceRejected(_) => {
            SendFailure { kind: Kind::Rejected, stage: Stage::PrepDevices }
        }
        SendError::InvalidRequest(_) | SendError::MessageRef(_) | SendError::InvalidSecret(_) => {
            SendFailure { kind: Kind::Rejected, stage: Stage::Other }
        }
        SendError::Client(_) | SendError::Internal(_) => SendFailure {
            kind: send_failure_kind_from_text(&error.to_string()),
            stage: Stage::Other,
        },
        _ => SendFailure { kind: Kind::Other, stage: Stage::Other },
    };
    tracing::warn!("send failed at stage {:?}: {error}", failure.stage);
    failure
}

/// The text fallback for send steps whose errors reach the
/// backend untyped (a media upload returns the library's
/// anyhow result): only the kind can be read from the words,
/// and only the two kinds the words can prove. The caller
/// names the stage and the raw error is logged here, the
/// same contract as [`send_failure`].
pub(in crate::whatsapp) fn send_failure_from_text(
    raw: &str,
    stage: crate::SendFailureStage,
) -> crate::SendFailure {
    tracing::warn!("send failed at stage {stage:?}: {raw}");
    crate::SendFailure { kind: send_failure_kind_from_text(raw), stage }
}

/// Reads only a send failure kind from raw error text: a
/// timeout, or a connection problem. Anything else is
/// [`crate::SendFailureKind::Other`]; unlike `error_words`
/// this never invents a refusal or a size verdict from
/// words that do not prove one.
fn send_failure_kind_from_text(raw: &str) -> crate::SendFailureKind {
    use crate::SendFailureKind as Kind;
    let m = raw.to_lowercase();
    if m.contains("timed out") || m.contains("timeout") || m.contains("deadline") {
        Kind::Timeout
    } else if m.contains("connection")
        || m.contains("network")
        || m.contains("socket")
        || m.contains("dns")
        || m.contains("broken pipe")
        || m.contains("stream closed")
        || m.contains("not connected")
        || m.contains("disconnected")
    {
        Kind::Offline
    } else {
        Kind::Other
    }
}

/// Maps a library download error to the user-facing message: a
/// budget refusal is the size cap speaking, everything else goes
/// through the boundary whitelist like every other library
/// error. A writer-cleanup failure wraps the real cause, so
/// look one level in.
pub(in crate::whatsapp) fn download_error_message(
    error: whatsapp_rust::download::ClientDownloadError,
) -> String {
    use whatsapp_rust::download::{ClientDownloadError, DownloadPolicyError};
    match error {
        ClientDownloadError::ResourcePolicy(DownloadPolicyError::LimitExceeded { .. }) => {
            too_large_message()
        }
        ClientDownloadError::WriterCleanup { failure, .. } => {
            download_error_message(*failure.into_box())
        }
        other => format!("Download failed: {}", error_words(&other)),
    }
}

/// Removes the file at `path` on drop unless disarmed. A
/// download can end three ways: success (disarm, keep the file),
/// failure (the error path returns and the drop removes the
/// partial file), and abandonment, where the download task is
/// dropped mid-transfer when the session runtime goes down and
/// no error path ever runs. The guard is what makes the third
/// way end like the second: no partial file that looks complete.
pub(in crate::whatsapp) struct PartialFileGuard {
    pub(in crate::whatsapp) path: std::path::PathBuf,
    pub(in crate::whatsapp) armed: bool,
}

impl Drop for PartialFileGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Downloads the media inside a protocol message into a new file
/// named `<stem>.<ext>` inside `dir`, returning the saved path.
/// The library streams the decrypted plaintext straight into the
/// file, so no whole-file buffer ever sits in memory, and the byte
/// budget bounds the transfer even when the declared length lies.
/// On failure (or abandonment, see [`PartialFileGuard`]) the
/// partial file is removed, so a broken download never leaves a
/// file behind that looks complete.
pub(in crate::whatsapp) async fn download_proto(
    client: &whatsapp_rust::Client,
    proto: &whatsapp_rust::prelude::wa::Message,
    dir: &std::path::Path,
    stem: &str,
) -> Result<std::path::PathBuf, String> {
    // View-once media is never written to disk: the sender marked
    // it to be viewed once inside the app, so the save path
    // refuses before any byte moves.
    if proto_is_view_once(proto) {
        return Err("View-once media cannot be saved.".to_owned());
    }
    // Media inside view-once and ephemeral messages travels wrapped:
    // the payload fields sit on the inner message, so unwrap first or
    // those messages report no downloadable media even though the
    // conversation view shows them fine.
    let proto = unwrap_media_proto(proto);
    let Some((media, ext)) = media_part(proto) else {
        return Err("That message has no downloadable media.".to_owned());
    };
    check_declared_length(media.file_length())?;
    let path = dir.join(format!("{stem}.{ext}"));
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Could not create the downloads folder: {e}"))?;
    // The file will hold decrypted media in plaintext: it is
    // owner-only from creation (0600 on Unix), not merely
    // tightened by the next startup's hardening pass.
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
        // create+truncate keeps an existing file's mode, so
        // assert 0600 explicitly before any media bytes land.
        use std::os::unix::fs::PermissionsExt;
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
    }
    let mut guard = PartialFileGuard { path: path.clone(), armed: true };
    match client.download_to_writer(media, file, download_limits()).await {
        Ok(_file) => {
            guard.armed = false;
            Ok(path)
        }
        Err(e) => Err(download_error_message(e)),
    }
}

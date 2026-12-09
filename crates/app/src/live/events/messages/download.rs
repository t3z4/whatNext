//! The MediaDownloadFailed settle: what a failed media
//! download ends.

use crate::live::{human_error, message_id};
use crate::state::{App, Notice};

/// A media download failed, naming its message: the
/// download's chip stops spinning, and the failure surfaces
/// as the error notice. Backend error text can embed
/// server-supplied strings, so it passes through the display
/// scrubber first, the same treatment the generic error arm
/// gives its text.
pub(super) fn apply_failed(app: &mut App, chat_jid: &str, pid: &str, message: String) {
    let mid = message_id(chat_jid, pid);
    app.media.downloads.remove(&mid);
    let message = core::crash::scrub_for_display(&message);
    tracing::warn!("media download failed: {message}");
    app.shell.notice = Some(Notice::error(human_error(&message)));
}

//! Channel directory answers: listed replaces the cache,
//! failure backs off and banners once with exact origin.

use super::*;
use crate::state::App;

/// Applies the channel directory answers ahead of the
/// family match: a listed answer replaces the directory
/// and clears the latch and backoff; a failure clears the
/// latch, backs off, keeps the cache, and banners once.
/// Both settle the Find skeleton. Non-directory events
/// return to the caller.
pub(super) fn try_apply_directory(app: &mut App, event: BackendEvent) -> Option<BackendEvent> {
    match event {
        BackendEvent::ChannelDirectoryListed { channels } => {
            app.panels.channel_find_loading = false;
            if let Some(session) = &mut app.session.live {
                session.channel_directory = channels;
                session.channel_directory_requested = false;
                session.channel_directory_failures = 0;
                session.channel_directory_retry_at = None;
            }
            None
        }
        BackendEvent::ChannelDirectoryFailed { message, detail } => {
            let message = core::crash::scrub_for_display(&message);
            let detail = core::crash::scrub_for_display(&detail);
            // Detail stays in the log, never the banner.
            tracing::warn!("channel directory failed: {message} ({detail})");
            app.panels.channel_find_loading = false;
            let mut cached = false;
            if let Some(session) = &mut app.session.live {
                session.channel_directory_requested = false;
                session.channel_directory_failures += 1;
                session.channel_directory_retry_at = Some(
                    crate::live::identity::directory_retry_at(session.channel_directory_failures),
                );
                cached = !session.channel_directory.is_empty();
            }
            // A cached directory is what the surfaces show, so
            // a refused refresh stays in the log; the banner is
            // only for an empty directory with nothing to show.
            if !cached {
                // Exact origin, not a guessed area: the MEX
                // persisted query that failed, the classified
                // refusal, and the backend detail as the chain.
                let kind = if detail.contains("429") {
                    "directory request rate limited"
                } else if detail.contains("404") {
                    "directory not found for account"
                } else {
                    "directory request refused"
                };
                app.shell.notice = Some(Notice::error_detailed(
                    directory_failure_notice(&message),
                    core::error_report::ErrorOrigin::new(
                        "channels",
                        "fetch_channel_directory",
                        kind,
                        vec![
                            detail.clone(),
                            "MEX persisted query fetch_recommended_newsletters".to_owned(),
                        ],
                    ),
                    detail,
                ));
            }
            None
        }
        event => Some(event),
    }
}


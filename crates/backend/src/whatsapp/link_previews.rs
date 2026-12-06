use super::util::{error_words, STILL_SYNCING_WORDS};
use crate::{BackendEvent, EventSink};

/// Applies a link-previews preference change (Settings >
/// Privacy & Security > Link previews) to the running
/// session: the local gate flips first, so sends honor the
/// new value at once, before the account sync below is
/// confirmed. The same choice is the account's app-state
/// setting, written with the flag inverted (the wire
/// carries previews-disabled).
pub(super) async fn sync_link_previews(
    gate: &std::sync::atomic::AtomicBool,
    client: &whatsapp_rust::Client,
    events: &EventSink,
    enabled: bool,
) {
    gate.store(enabled, std::sync::atomic::Ordering::Relaxed);
    if let Err(e) = client.app_state_settings().set_link_previews_disabled(!enabled).await {
        if let Some(message) = failure_message(&e) {
            events.emit(BackendEvent::Error { message });
        }
    }
}

/// The notice text for a failed account write, or None when
/// the write was attempted before the app-state bootstrap
/// completed. That window is a premature attempt, not a user
/// failure: the local gate above already flipped, so sends
/// honor the preference at once, and the account value
/// converges on the next handover (a later toggle, or the
/// next session, whose synced marker starts unset). The app
/// gates its handover on a linked, once-synced session, so
/// this is the backstop for a handover that still lands
/// early; reporting it put an error banner over the pairing
/// screen, where the user had not changed anything and
/// could not act on it. The raw error is still logged at
/// the boundary by `error_words`.
fn failure_message<E: std::fmt::Display + ?Sized>(error: &E) -> Option<String> {
    let words = error_words(error);
    if words == STILL_SYNCING_WORDS {
        None
    } else {
        Some(format!("Setting link previews failed: {words}"))
    }
}

/// Records a link-previews change reported by app-state
/// sync (set on another device) into the send gate: the
/// wire flag is previews-disabled, the gate stores the
/// enabled form. This is the only writer besides the
/// SetLinkPreviews command, so a remote change gates the
/// next send exactly like a local one.
pub(super) fn note_remote_link_previews(
    gate: &std::sync::atomic::AtomicBool,
    previews_disabled: bool,
) {
    gate.store(!previews_disabled, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_presync_failure_is_not_a_user_notice() {
        // The library's exact words for a patch attempted
        // before the collection's bootstrap completed, and
        // for the same window one step earlier, before any
        // sync key was issued (both pinned at the classifier
        // in util::tests): neither may become a notice.
        assert_eq!(
            super::failure_message(
                &"app-state patch for regular_low not attempted: its bootstrap has not completed"
                    .to_owned()
            ),
            None
        );
        assert_eq!(
            super::failure_message(
                &"invalid app-state request: no app state sync key available".to_owned()
            ),
            None
        );
    }

    #[test]
    fn a_real_failure_keeps_its_notice() {
        assert_eq!(
            super::failure_message(&"no usable connection for the app-state request".to_owned()),
            Some(
                "Setting link previews failed: the connection had a problem; \
                 check the internet and try again"
                    .to_owned()
            )
        );
    }

    #[test]
    fn remote_changes_land_in_the_gate_inverted() {
        let gate = std::sync::atomic::AtomicBool::new(true);
        super::note_remote_link_previews(&gate, true);
        assert!(!gate.load(std::sync::atomic::Ordering::Relaxed));
        super::note_remote_link_previews(&gate, false);
        assert!(gate.load(std::sync::atomic::Ordering::Relaxed));
    }
}

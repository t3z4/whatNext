#[cfg(feature = "calls")]
use whatsapp_rust::wacore::types::events::Event;

#[cfg(feature = "calls")]
use crate::{BackendEvent, EventSink};

#[cfg(feature = "calls")]
use super::super::util::{error_words, lock_cache};

#[cfg(feature = "calls")]
use super::*;

/// Turns the current call's local video on or off. Turning it
/// on builds the camera plumbing and starts the video session
/// (on a voice call this is the upgrade to a video call);
/// turning it off stops the session and releases the camera.
/// The confirmed state answers on
/// [`BackendEvent::CallVideoState`], a refusal on
/// [`BackendEvent::CallControlFailed`].
#[cfg(feature = "calls")]
pub(in crate::whatsapp) async fn set_call_video(events: &EventSink, active: &CallActive, on: bool) {
    let handle = lock_cache(active).as_ref().map(|a| a.handle.clone());
    let Some(handle) = handle else {
        events.emit(BackendEvent::CallControlFailed {
            control: crate::CallControl::Video,
            message: "No call is in progress.".to_owned(),
        });
        return;
    };
    if !on {
        // Detach the plumbing first: if stop_video then fails,
        // the camera is still released and the state event
        // below reports the local side off, which is the
        // user's intent either way.
        let taken = lock_cache(active).as_mut().and_then(|a| a.video.take());
        match handle.stop_video().await {
            Ok(()) => {
                if let Some(plumbing) = &taken {
                    plumbing.shutdown();
                }
                let remote = lock_cache(active)
                    .as_ref()
                    .is_some_and(|a| a.remote_video.load(std::sync::atomic::Ordering::Relaxed));
                emit_video_state(events, None, remote);
            }
            Err(e) => {
                // Restore the plumbing: the session is still
                // live, so the camera must stay owned by it.
                if let Some(plumbing) = taken {
                    if let Some(slot) = &mut *lock_cache(active) {
                        slot.video = Some(plumbing);
                    }
                }
                events.emit(BackendEvent::CallControlFailed {
                    control: crate::CallControl::Video,
                    message: format!("Stopping video failed: {}", error_words(&e)),
                });
            }
        }
        return;
    }
    if lock_cache(active).as_ref().is_some_and(|a| a.video.is_some()) {
        // Already on: confirm the standing state.
        let mut guard = lock_cache(active);
        if let Some(slot) = &mut *guard {
            let remote = slot.remote_video.load(std::sync::atomic::Ordering::Relaxed);
            emit_video_state(events, slot.video.as_ref(), remote);
        }
        return;
    }
    let plumbing = build_video(events).await;
    match handle.start_video(plumbing.source.clone(), plumbing.sink.clone()).await {
        Ok(()) => {
            let mut guard = lock_cache(active);
            match &mut *guard {
                Some(slot) if slot.handle.call_id() == handle.call_id() => {
                    slot.video = Some(plumbing);
                    let remote = slot.remote_video.load(std::sync::atomic::Ordering::Relaxed);
                    emit_video_state(events, slot.video.as_ref(), remote);
                }
                _ => {
                    // The call ended while the camera warmed
                    // up: release it and say the control found
                    // no call to act on.
                    plumbing.shutdown();
                    events.emit(BackendEvent::CallControlFailed {
                        control: crate::CallControl::Video,
                        message: "No call is in progress.".to_owned(),
                    });
                }
            }
        }
        Err(e) => {
            plumbing.shutdown();
            events.emit(BackendEvent::CallControlFailed {
                control: crate::CallControl::Video,
                message: format!("Starting video failed: {}", error_words(&e)),
            });
        }
    }
}

/// Whether the stored ringing event is the offer for `call_id`.
#[cfg(feature = "calls")]
pub(in crate::whatsapp) fn is_offer_for(event: &Event, call_id: &str) -> bool {
    use whatsapp_rust::wacore::types::call::CallAction;
    matches!(event, Event::IncomingCall(prev)
        if matches!(&prev.action, CallAction::Offer { call_id: id, .. } if id == call_id))
}

/// Takes a one-at-a-time slot's entry out only if it is still
/// the entry `is_owner` accepts. This is the call pump's exit
/// path and the ringing slot's conditional clear, and the check
/// is what makes the release safe: the entry is matched by call
/// id under the lock, so a pump finishing late can never evict a
/// newer call that has taken the slot since, a pump whose call
/// was already released finds nothing to do, and a ringing offer
/// for a different call is never taken out, not even briefly.
#[cfg(feature = "calls")]
pub(in crate::whatsapp) fn release_slot_if<T>(
    slot: &std::sync::Mutex<Option<T>>,
    is_owner: impl FnOnce(&T) -> bool,
) -> Option<T> {
    let mut guard = lock_cache(slot);
    if guard.as_ref().is_some_and(is_owner) {
        guard.take()
    } else {
        None
    }
}

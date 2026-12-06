//! Voice call signalling: incoming-call offers, outgoing and
//! incoming call setup, and the per-call media pump task.
//!
//! Split per subject (WP-24): this module keeps the shared call
//! slots, the incoming-offer translation and call adoption;
//! `setup` holds call setup and call links, `video` the video
//! switching, and `pump` the per-call media pump. This module
//! re-exports every item, so `super::calls::*` paths are
//! unchanged.

mod pump;
mod setup;
mod video;

#[cfg(all(test, feature = "calls"))]
#[allow(unused_imports)]
use pump::CallPumpBook;
#[cfg(feature = "calls")]
#[allow(unused_imports)]
pub(super) use pump::{pump_call, spawn_call_pump};
#[cfg(feature = "calls")]
#[allow(unused_imports)]
pub(super) use setup::{
    accept_incoming_call, create_call_link, decline_ringing_call, join_call_link,
    preview_call_link, reject_incoming_call, start_group_call, start_outgoing_call,
};
#[cfg(feature = "calls")]
#[allow(unused_imports)]
pub(super) use video::{is_offer_for, release_slot_if, set_call_video};
#[cfg(feature = "calls")]
#[allow(unused_imports)]
use whatsapp_rust::prelude::*;
#[cfg(feature = "calls")]
use whatsapp_rust::wacore::types::events::Event;

#[cfg(feature = "calls")]
use crate::{BackendEvent, EventSink};

#[cfg(feature = "calls")]
use super::util::lock_cache;

/// The ringing incoming call, kept as the whole protocol event
/// so accept/reject can borrow the offer out of it.
#[cfg(feature = "calls")]
pub(super) type CallIncoming = std::sync::Arc<std::sync::Mutex<Option<std::sync::Arc<Event>>>>;

/// The live call's shared state.
#[cfg(feature = "calls")]
pub(super) type CallActive = std::sync::Arc<std::sync::Mutex<Option<ActiveCall>>>;

/// A call-link join in flight: the flag the join task checks
/// when its long start finally returns, set by EndCall when the
/// user gives up waiting (the join's own Ended was already
/// emitted by the EndCall arm, so a cancelled join that still
/// connects is terminated silently instead of resurrecting a
/// call the user already closed).
#[cfg(feature = "calls")]
pub(super) type CallJoining =
    std::sync::Arc<std::sync::Mutex<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>>;

/// One live call: its protocol handle plus its media sessions.
#[cfg(feature = "calls")]
pub(super) struct ActiveCall {
    pub(super) call_id: String,
    pub(super) handle: whatsapp_rust::voip::CallHandle,
    pub(super) audio: crate::audio::CallAudio,
    /// The video endpoints, when the call carries video (it
    /// started as a video call, or video was switched on
    /// mid-call). Dropping this stops the camera and the frame
    /// forwarder, so the slot owns it for exactly the call's
    /// lifetime.
    pub(super) video: Option<crate::callvideo::CallVideo>,
    /// The other side's video is on, as the pump last reported
    /// it. Shared with the session's control arms, which
    /// compose [`BackendEvent::CallVideoState`] from the slot
    /// and need the remote half they do not own.
    pub(super) remote_video: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// (call id, caller chat) of an incoming offer event.
#[cfg(feature = "calls")]
pub(super) fn offer_call_id(
    ic: &whatsapp_rust::wacore::types::call::IncomingCall,
) -> (String, String) {
    use whatsapp_rust::wacore::types::call::CallAction;
    let call_id = match &ic.action {
        CallAction::Offer { call_id, .. } => call_id.clone(),
        _ => String::new(),
    };
    (call_id, ic.from.to_string())
}

/// Translates call protocol events into backend events and keeps
/// the ringing-call slot current. Runs before the generic event
/// translation, which ignores call events.
#[cfg(feature = "calls")]
pub(super) fn handle_call_event(
    event: &std::sync::Arc<Event>,
    slot: &CallIncoming,
    sink: &EventSink,
) {
    use whatsapp_rust::wacore::types::call::CallAction;
    match &**event {
        Event::IncomingCall(ic) => match &ic.action {
            CallAction::Offer { call_id, is_video, group_jid, .. } => {
                // Only one call rings at a time: a second offer
                // while one is already stored must not replace
                // it. The app is showing the first caller, so
                // keep the first offer and ignore the second;
                // swapping it here would make Accept answer a
                // different caller than the one on screen. A
                // group invitation rings the same way, keyed to
                // the group: the call belongs to the group,
                // whoever sent the invite.
                let stored_first = {
                    let mut guard = lock_cache(slot);
                    if guard.is_some() {
                        true
                    } else {
                        *guard = Some(event.clone());
                        false
                    }
                };
                if !stored_first {
                    sink.emit(BackendEvent::IncomingCall {
                        call_id: call_id.clone(),
                        chat_jid: group_jid
                            .as_ref()
                            .map(ToString::to_string)
                            .unwrap_or_else(|| ic.from.to_string()),
                        video: *is_video,
                        group_jid: group_jid.as_ref().map(ToString::to_string),
                    });
                }
            }
            CallAction::Terminate { call_id, .. } => {
                // Clear the ringing offer only if it is this
                // call's, decided and done under one lock hold
                // (release_slot_if). A take, check, restore would
                // read the slot as empty in between: a new offer
                // landing in that window would be stored and
                // announced, then overwritten by the restore, and
                // an Accept peeking in the window would see no
                // call at all.
                if release_slot_if(slot, |e| is_offer_for(e, call_id)).is_some() {
                    sink.emit(BackendEvent::CallChanged {
                        call_id: call_id.clone(),
                        chat_jid: ic.from.to_string(),
                        phase: crate::CallPhase::Ended,
                        seconds: 0,
                        reason: Some("Call ended".to_owned()),
                    });
                }
            }
            _ => {}
        },
        Event::MissedCall(missed) => {
            // Same conditional clear as Terminate above: one
            // lock hold, and another caller's offer is never
            // taken out of the slot, not even briefly.
            if release_slot_if(slot, |e| is_offer_for(e, &missed.call_id)).is_some() {
                sink.emit(BackendEvent::CallChanged {
                    call_id: missed.call_id.clone(),
                    chat_jid: missed.from.to_string(),
                    phase: crate::CallPhase::Ended,
                    seconds: 0,
                    reason: Some("Missed call".to_owned()),
                });
            } else {
                // The offer was never this slot's, so the app was
                // never told the call was ringing (another call
                // held the slot, or the library replayed the call
                // from the offline queue). The call still belongs
                // in the history: report it as missed, with the
                // protocol event's own ring timestamp.
                sink.emit(BackendEvent::CallMissed {
                    call_id: missed.call_id.clone(),
                    chat_jid: missed.from.to_string(),
                    at: missed.timestamp.as_secs(),
                });
            }
        }
        Event::CallEndedElsewhere(ended) => {
            use whatsapp_rust::wacore::types::call::ElsewhereOutcome;
            // The library dispatches this outcome before the
            // terminate stanza that follows it, so clearing the
            // ringing slot here (the same conditional clear as
            // Terminate and MissedCall) leaves that stanza
            // nothing to announce: the call ends exactly once,
            // through this event, carrying the outcome the other
            // device reached instead of a plain "Call ended"
            // the app would have to record as missed. Whether
            // the slot held the offer or not, the app hears the
            // same event: it ends the ringing prompt for a shown
            // call and records the history entry for an unshown
            // one.
            release_slot_if(slot, |e| is_offer_for(e, &ended.call_id));
            sink.emit(BackendEvent::CallEndedElsewhere {
                call_id: ended.call_id.clone(),
                chat_jid: ended.from.to_string(),
                answered: matches!(ended.outcome, ElsewhereOutcome::Accepted),
                at: ended.timestamp.as_secs(),
            });
        }
        _ => {}
    }
}

/// Builds the video plumbing for a call that carries video.
/// Runs the (potentially slow, camera-probing) construction on
/// a blocking thread so a wedged camera driver cannot stall
/// the session loop; the construction itself is bounded by its
/// own setup handshake.
#[cfg(feature = "calls")]
async fn build_video(events: &EventSink) -> crate::callvideo::CallVideo {
    let sink = events.clone();
    match tokio::task::spawn_blocking(move || crate::callvideo::CallVideo::real(sink)).await {
        Ok(video) => video,
        Err(_) => crate::callvideo::CallVideo::real(events.clone()),
    }
}

/// Emits the call's video state from a video session's camera
/// facts and the remote side's last known state.
#[cfg(feature = "calls")]
fn emit_video_state(
    events: &EventSink,
    video: Option<&crate::callvideo::CallVideo>,
    remote_on: bool,
) {
    let (local_on, local_note) = match video {
        Some(video) => (video.camera_on, video.camera_note.clone()),
        None => (false, None),
    };
    events.emit(BackendEvent::CallVideoState { local_on, remote_on, local_note });
}

/// Adopts a started call: announces its first phase, reports
/// its video state when it carries video, stores it in the
/// slot BEFORE spawning its pump, and spawns the pump. The
/// store-before-spawn order matters: the pump releases the
/// slot by call id when the call ends, and a call that ends
/// instantly (a buffered relay failure already waiting in its
/// event stream) must find its own entry there; spawning
/// first let the pump clean up an empty slot and left the
/// dead entry stored behind it, rejecting every later call
/// as "already in progress" until the app restarted.
#[cfg(feature = "calls")]
#[allow(clippy::too_many_arguments)]
fn adopt_call(
    events: &EventSink,
    active: &CallActive,
    handle: whatsapp_rust::voip::CallHandle,
    chat_jid: String,
    audio: crate::audio::CallAudio,
    video: Option<crate::callvideo::CallVideo>,
    first_phase: crate::CallPhase,
) {
    let call_id = handle.call_id().to_owned();
    events.emit(BackendEvent::CallChanged {
        call_id: call_id.clone(),
        chat_jid: chat_jid.clone(),
        phase: first_phase,
        seconds: 0,
        reason: None,
    });
    if video.is_some() {
        emit_video_state(events, video.as_ref(), false);
    }
    let pump_handle = handle.clone();
    *lock_cache(active) = Some(ActiveCall {
        call_id: call_id.clone(),
        handle,
        audio,
        video,
        remote_video: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    });
    spawn_call_pump(pump_handle, call_id, chat_jid, active, events);
}

#[cfg(all(test, feature = "calls"))]
#[path = "tests.rs"]
mod tests;

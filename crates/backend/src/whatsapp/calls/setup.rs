#[cfg(feature = "calls")]
use whatsapp_rust::prelude::*;
#[cfg(feature = "calls")]
use whatsapp_rust::wacore::types::events::Event;

#[cfg(feature = "calls")]
use crate::{BackendEvent, EventSink};

#[cfg(feature = "calls")]
use super::super::util::{error_words, lock_cache};

#[cfg(feature = "calls")]
use super::*;

/// Starts an outgoing 1:1 call: opens the audio devices first
/// (that is also the microphone permission request), then
/// places the call through the library facade. A video call
/// also builds the camera plumbing and attaches the video
/// endpoints; a machine without a camera still places the
/// call (receiving video, sending voice) and says so through
/// the video state event.
#[cfg(feature = "calls")]
pub(in crate::whatsapp) async fn start_outgoing_call(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    active: &CallActive,
    chat_jid: &str,
    video: bool,
) {
    if lock_cache(active).is_some() {
        events.emit(BackendEvent::Error { message: "A call is already in progress.".to_owned() });
        return;
    }
    let jid = match chat_jid.parse::<Jid>() {
        Ok(j) => j,
        Err(e) => {
            events.emit(BackendEvent::Error {
                message: format!("Invalid chat address: {}", error_words(&e)),
            });
            return;
        }
    };
    let audio = match crate::audio::CallAudio::real(false).await {
        Ok(a) => a,
        Err(e) => {
            events.emit(BackendEvent::Error { message: e });
            return;
        }
    };
    let video_plumbing = if video { Some(build_video(events).await) } else { None };
    let voip = client.voip();
    let mut builder = voip.call(&jid).audio(audio.source.clone(), audio.sink.clone());
    if let Some(plumbing) = &video_plumbing {
        builder = builder.video(plumbing.source.clone(), plumbing.sink.clone());
    }
    match builder.start().await {
        Ok(handle) => {
            adopt_call(
                events,
                active,
                handle,
                chat_jid.to_owned(),
                audio,
                video_plumbing,
                crate::CallPhase::Ringing,
            );
        }
        Err(e) => {
            audio.shutdown();
            if let Some(plumbing) = &video_plumbing {
                plumbing.shutdown();
            }
            events.emit(BackendEvent::Error {
                message: format!("Starting the call failed: {}", error_words(&e)),
            });
        }
    }
}

/// Starts an outgoing group call bound to a group chat: the
/// library resolves the group's current roster itself and
/// rings its members. Phases and roster then flow like any
/// group call's.
#[cfg(feature = "calls")]
pub(in crate::whatsapp) async fn start_group_call(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    active: &CallActive,
    chat_jid: &str,
    video: bool,
) {
    if lock_cache(active).is_some() {
        events.emit(BackendEvent::Error { message: "A call is already in progress.".to_owned() });
        return;
    }
    let jid = match chat_jid.parse::<Jid>() {
        Ok(j) => j,
        Err(e) => {
            events.emit(BackendEvent::Error {
                message: format!("Invalid chat address: {}", error_words(&e)),
            });
            return;
        }
    };
    let audio = match crate::audio::CallAudio::real(false).await {
        Ok(a) => a,
        Err(e) => {
            events.emit(BackendEvent::Error { message: e });
            return;
        }
    };
    let video_plumbing = if video { Some(build_video(events).await) } else { None };
    let voip = client.voip();
    let mut builder = voip.group_call_by_id(&jid).audio(audio.source.clone(), audio.sink.clone());
    if let Some(plumbing) = &video_plumbing {
        builder = builder.video(plumbing.source.clone(), plumbing.sink.clone());
    }
    match builder.start().await {
        Ok(handle) => {
            adopt_call(
                events,
                active,
                handle,
                chat_jid.to_owned(),
                audio,
                video_plumbing,
                crate::CallPhase::Ringing,
            );
        }
        Err(e) => {
            audio.shutdown();
            if let Some(plumbing) = &video_plumbing {
                plumbing.shutdown();
            }
            events.emit(BackendEvent::Error {
                message: format!("Starting the group call failed: {}", error_words(&e)),
            });
        }
    }
}

/// Accepts the ringing incoming call, with the same audio-first
/// flow as outgoing calls.
#[cfg(feature = "calls")]
pub(in crate::whatsapp) async fn accept_incoming_call(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    active: &CallActive,
    incoming: &CallIncoming,
) {
    if lock_cache(active).is_some() {
        events.emit(BackendEvent::Error { message: "A call is already in progress.".to_owned() });
        return;
    }
    // Peek at the ringing offer instead of taking it: the slot is
    // only cleared once the call is actually accepted below. If
    // audio setup or the voip accept fails, the caller is still
    // ringing and the user must be able to retry Accept, or use
    // Reject/EndCall, all of which read this same slot.
    let stored = lock_cache(incoming).clone();
    let Some(event) = stored else {
        events.emit(BackendEvent::Error {
            message: "There is no incoming call to accept.".to_owned(),
        });
        return;
    };
    let Event::IncomingCall(ic) = &*event else {
        return;
    };
    let (_, chat_jid) = offer_call_id(ic);
    // The offer's own facts decide the accept's shape: a video
    // offer is accepted with video endpoints (the facade builds
    // the group media spec itself when the offer is a group
    // invitation, so one accept path serves both).
    let offer_video = matches!(
        &ic.action,
        whatsapp_rust::wacore::types::call::CallAction::Offer { is_video: true, .. }
    );
    let offer_group = matches!(
        &ic.action,
        whatsapp_rust::wacore::types::call::CallAction::Offer { group_jid: Some(_), .. }
    );
    let audio = match crate::audio::CallAudio::real(false).await {
        Ok(a) => a,
        Err(e) => {
            events.emit(BackendEvent::Error { message: e });
            return;
        }
    };
    let video_plumbing = if offer_video { Some(build_video(events).await) } else { None };
    let voip = client.voip();
    let mut builder = voip.accept(ic).audio(audio.source.clone(), audio.sink.clone());
    if let Some(plumbing) = &video_plumbing {
        builder = builder.video(plumbing.source.clone(), plumbing.sink.clone());
    }
    match builder.start().await {
        Ok(handle) => {
            // Accepted: now the slot can go. Clear it only if it
            // still holds this offer (it cannot have been replaced,
            // handle_call_event keeps the first ringing offer, but
            // a Terminate/MissedCall may have taken it meanwhile).
            let mut guard = lock_cache(incoming);
            if guard.as_ref().is_some_and(|e| std::sync::Arc::ptr_eq(e, &event)) {
                *guard = None;
            }
            drop(guard);
            // A group call's history and overlay belong to the
            // group chat, not to whoever sent the invite.
            let owner_jid = if offer_group {
                match &ic.action {
                    whatsapp_rust::wacore::types::call::CallAction::Offer {
                        group_jid: Some(group),
                        ..
                    } => group.to_string(),
                    _ => chat_jid.clone(),
                }
            } else {
                chat_jid.clone()
            };
            adopt_call(
                events,
                active,
                handle,
                owner_jid,
                audio,
                video_plumbing,
                crate::CallPhase::Connecting,
            );
        }
        Err(e) => {
            audio.shutdown();
            if let Some(plumbing) = &video_plumbing {
                plumbing.shutdown();
            }
            events.emit(BackendEvent::Error {
                message: format!("Accepting the call failed: {}", error_words(&e)),
            });
        }
    }
}

/// Rejects the ringing call: sends the wire reject for the
/// stored offer and announces the call's end as declined.
/// The wire operation is the caller's closure so the slot
/// discipline around it can be driven in tests with a stub
/// reject.
///
/// The slot is peeked, not taken, the same discipline
/// `accept_incoming_call` keeps: it is cleared only once the
/// wire reject has actually landed. A failed reject leaves
/// the caller ringing, and the user must be able to retry
/// Reject, end the call, or still Accept, all of which read
/// this same slot; taking the offer first would strand a
/// still-ringing call with nothing able to act on it.
#[cfg(feature = "calls")]
pub(in crate::whatsapp) async fn reject_incoming_call<F, Fut>(
    incoming: &CallIncoming,
    events: &EventSink,
    reject: F,
) where
    F: FnOnce(std::sync::Arc<Event>) -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    let stored = lock_cache(incoming).clone();
    let Some(event) = stored else {
        events.emit(BackendEvent::Error {
            message: "There is no incoming call to reject.".to_owned(),
        });
        return;
    };
    let Event::IncomingCall(ic) = &*event else {
        return;
    };
    let (call_id, chat) = offer_call_id(ic);
    match reject(event.clone()).await {
        Ok(()) => {
            // Clear only if the slot still holds this offer:
            // a Terminate or MissedCall landing during the
            // await already resolved the call and announced
            // its end, so the decline is announced only when
            // this reject is the one that ends the call.
            if release_slot_if(incoming, |e| std::sync::Arc::ptr_eq(e, &event)).is_some() {
                events.emit(BackendEvent::CallChanged {
                    call_id,
                    chat_jid: chat,
                    phase: crate::CallPhase::Ended,
                    seconds: 0,
                    reason: Some("Declined".to_owned()),
                });
            }
        }
        Err(words) => events
            .emit(BackendEvent::Error { message: format!("Rejecting the call failed: {words}") }),
    }
}
/// Declines the ringing call on behalf of EndCall, which
/// reaches this path only when no call is active and no join
/// is in flight. The wire reject is the caller's closure so
/// the slot discipline around it can be driven in tests with
/// a stub reject, the same seam `reject_incoming_call` uses.
///
/// The slot discipline is `reject_incoming_call`'s: the offer
/// is peeked, not taken, and cleared only once the wire
/// reject has actually landed. A failed reject leaves the
/// caller ringing, and the user must be able to retry the
/// decline, Reject, or still Accept, all of which read this
/// same slot; taking the offer first and discarding the
/// reject result would strand a still-ringing call with
/// nothing able to act on it while the app was told it ended.
#[cfg(feature = "calls")]
pub(in crate::whatsapp) async fn decline_ringing_call<F, Fut>(
    incoming: &CallIncoming,
    events: &EventSink,
    reject: F,
) where
    F: FnOnce(std::sync::Arc<Event>) -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    let stored = lock_cache(incoming).clone();
    let Some(event) = stored else {
        events.emit(BackendEvent::Error {
            message: "No call is in progress.".to_owned(),
        });
        return;
    };
    let Event::IncomingCall(ic) = &*event else {
        return;
    };
    let (call_id, chat) = offer_call_id(ic);
    match reject(event.clone()).await {
        Ok(()) => {
            // Clear only if the slot still holds this offer:
            // a Terminate or MissedCall landing during the
            // await already resolved the call and announced
            // its end, so the decline is announced only when
            // this reject is the one that ends the call.
            if release_slot_if(incoming, |e| std::sync::Arc::ptr_eq(e, &event)).is_some() {
                events.emit(BackendEvent::CallChanged {
                    call_id,
                    chat_jid: chat,
                    phase: crate::CallPhase::Ended,
                    seconds: 0,
                    reason: Some("Declined".to_owned()),
                });
            }
        }
        Err(words) => events
            .emit(BackendEvent::Error { message: format!("Rejecting the call failed: {words}") }),
    }
}


/// Creates a call link of the asked kind and answers with its
/// URL.
#[cfg(feature = "calls")]
pub(in crate::whatsapp) async fn create_call_link(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    video: bool,
) {
    use whatsapp_rust::wacore::types::group_call::CallLinkMedia;
    let media = if video { CallLinkMedia::Video } else { CallLinkMedia::Audio };
    match client.voip().create_call_link(media).await {
        Ok(link) => {
            events.emit(BackendEvent::CallLinkCreated { url: link.url(), video });
        }
        Err(e) => {
            events.emit(BackendEvent::CallLinkFailed {
                message: format!("Creating the call link failed: {}", error_words(&e)),
            });
        }
    }
}

/// The media kind a call link string names, from its URL path
/// when it carries one. A bare token names no kind.
#[cfg(feature = "calls")]
fn link_media_from_url(
    link: &str,
) -> Option<whatsapp_rust::wacore::types::group_call::CallLinkMedia> {
    use whatsapp_rust::wacore::types::group_call::CallLinkMedia;
    if link.contains("/video/") {
        Some(CallLinkMedia::Video)
    } else if link.contains("/audio/") {
        Some(CallLinkMedia::Audio)
    } else {
        None
    }
}

/// Reads a call link's facts before joining. The preview call
/// needs the link's kind; a full URL names it, and for a bare
/// token the audio kind is tried first, then video (the
/// preview answers only for the kind the link was created
/// with, so the one that answers is the link's kind).
#[cfg(feature = "calls")]
pub(in crate::whatsapp) async fn preview_call_link(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    link: &str,
) {
    use whatsapp_rust::wacore::types::group_call::CallLinkMedia;
    let kinds: Vec<CallLinkMedia> = match link_media_from_url(link) {
        Some(media) => vec![media],
        None => vec![CallLinkMedia::Audio, CallLinkMedia::Video],
    };
    let mut last_error: Option<String> = None;
    for media in kinds {
        match client.voip().preview_call_link(link, media).await {
            Ok(preview) => {
                events.emit(BackendEvent::CallLinkPreview {
                    url: format!("https://call.whatsapp.com/{}/{}", media.as_str(), preview.token),
                    creator_jid: preview.creator.to_string(),
                    video: media == CallLinkMedia::Video,
                    waiting_room: preview.waiting_room_enabled,
                });
                return;
            }
            Err(e) => {
                last_error = Some(error_words(&e).to_owned());
            }
        }
    }
    events.emit(BackendEvent::CallLinkFailed {
        message: format!(
            "That call link could not be read: {}",
            last_error.unwrap_or_else(|| "unknown error".to_owned())
        ),
    });
}

/// Joins a call through a call link. The join can sit in the
/// link's waiting room for as long as the host takes, so it
/// runs as its own task: the overlay opens in Connecting at
/// once (with an empty call id, adopted by the real one when
/// the join lands), and the EndCall arm can cancel through
/// the joining slot while the wait runs.
#[cfg(feature = "calls")]
pub(in crate::whatsapp) async fn join_call_link(
    client: std::sync::Arc<whatsapp_rust::Client>,
    events: &EventSink,
    active: &CallActive,
    joining: &CallJoining,
    link: String,
    video: bool,
) {
    use whatsapp_rust::wacore::types::group_call::CallLinkMedia;
    if lock_cache(active).is_some() || lock_cache(joining).is_some() {
        events.emit(BackendEvent::Error { message: "A call is already in progress.".to_owned() });
        return;
    }
    let cancelled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    *lock_cache(joining) = Some(cancelled.clone());
    events.emit(BackendEvent::CallChanged {
        call_id: String::new(),
        chat_jid: String::new(),
        phase: crate::CallPhase::Connecting,
        seconds: 0,
        reason: None,
    });
    let media = if video { CallLinkMedia::Video } else { CallLinkMedia::Audio };
    let audio = match crate::audio::CallAudio::real(false).await {
        Ok(a) => a,
        Err(e) => {
            *lock_cache(joining) = None;
            events.emit(BackendEvent::CallChanged {
                call_id: String::new(),
                chat_jid: String::new(),
                phase: crate::CallPhase::Ended,
                seconds: 0,
                reason: Some(e),
            });
            return;
        }
    };
    let video_plumbing = if video { Some(build_video(events).await) } else { None };
    let active = active.clone();
    let joining = joining.clone();
    let events = events.clone();
    tokio::spawn(async move {
        // The builder borrows the client and the link string,
        // so it is built here, inside the task that owns both.
        let voip = client.voip();
        let mut builder =
            voip.call_link(&link, media).audio(audio.source.clone(), audio.sink.clone());
        if let Some(plumbing) = &video_plumbing {
            builder = builder.video(plumbing.source.clone(), plumbing.sink.clone());
        }
        let started = builder.start().await;
        *lock_cache(&joining) = None;
        if cancelled.load(std::sync::atomic::Ordering::Relaxed) {
            // The user already closed this call: end whatever
            // arrived and stay silent.
            if let Ok(handle) = started {
                let _ = handle.terminate().await;
            }
            audio.shutdown();
            if let Some(plumbing) = &video_plumbing {
                plumbing.shutdown();
            }
            return;
        }
        match started {
            Ok(handle) => {
                adopt_call(
                    &events,
                    &active,
                    handle,
                    String::new(),
                    audio,
                    video_plumbing,
                    crate::CallPhase::Connecting,
                );
            }
            Err(e) => {
                audio.shutdown();
                if let Some(plumbing) = &video_plumbing {
                    plumbing.shutdown();
                }
                events.emit(BackendEvent::CallChanged {
                    call_id: String::new(),
                    chat_jid: String::new(),
                    phase: crate::CallPhase::Ended,
                    seconds: 0,
                    reason: Some(format!("Joining the call failed: {}", error_words(&e))),
                });
            }
        }
    });
}

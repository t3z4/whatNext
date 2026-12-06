#[cfg(feature = "calls")]
use crate::{BackendEvent, EventSink};

#[cfg(feature = "calls")]
use super::super::util::lock_cache;

#[cfg(feature = "calls")]
use super::*;

/// The outcome of translating one library event in the pump:
/// keep pumping, open the stage for a share that just
/// started, or end the call with the given reason.
#[cfg(feature = "calls")]
pub(super) enum PumpFlow {
    Continue,
    ShareStarted,
    End(String),
}

/// One call pump's translation state: the media clock (when
/// the call connected, and the last whole second the pump
/// reported) and the group bookkeeping. The engine's roster
/// snapshots are authoritative for membership; the hand and
/// share flags arrive on their own events and are folded in
/// by JID.
///
/// Split out of `pump_call` so the translation can be driven
/// event by event in tests: a real `CallHandle` cannot be
/// constructed outside a live call, so the pump loop itself
/// is unreachable from a unit test.
#[cfg(feature = "calls")]
#[derive(Default)]
pub(super) struct CallPumpBook {
    active_since: Option<std::time::Instant>,
    last_seconds: u32,
    roster: Vec<crate::CallParticipant>,
    hand_raised: std::collections::HashMap<String, bool>,
    sharing: std::collections::HashMap<String, bool>,
}

#[cfg(feature = "calls")]
impl CallPumpBook {
    /// Translates one library event into backend events.
    /// The two arms that need the call handle itself (a
    /// peer's video state change, a keyframe request) stay in
    /// `pump_call`, which matches them before delegating here.
    pub(super) fn on_event(
        &mut self,
        ev: &whatsapp_rust::voip::CallEvent,
        events: &EventSink,
        call_id: &str,
        chat_jid: &str,
    ) -> PumpFlow {
        use whatsapp_rust::voip::CallEvent;
        match ev {
            CallEvent::MediaConnected => {
                if self.active_since.is_none() {
                    self.active_since = Some(std::time::Instant::now());
                    self.last_seconds = 0;
                    events.emit(BackendEvent::CallChanged {
                        call_id: call_id.to_owned(),
                        chat_jid: chat_jid.to_owned(),
                        phase: crate::CallPhase::Active,
                        seconds: 0,
                        reason: None,
                    });
                }
                PumpFlow::Continue
            }
            CallEvent::RelayAllocateFailed(code) => {
                PumpFlow::End(format!("The call could not connect (relay error {code})."))
            }
            CallEvent::RelayAllocateTimedOut => {
                PumpFlow::End("The call could not connect (the relay did not answer).".to_owned())
            }
            CallEvent::MediaSetupFailed(msg) => {
                PumpFlow::End(format!("The call could not start: {msg}"))
            }
            CallEvent::RelayReconnectTimedOut => {
                PumpFlow::End("The call dropped (reconnect timed out).".to_owned())
            }
            CallEvent::AudioFormatMismatch { .. } => {
                PumpFlow::End("The other side's audio format is not supported.".to_owned())
            }
            CallEvent::GroupUpdated(update) => {
                self.roster = update
                    .participants
                    .iter()
                    .map(|p| crate::CallParticipant {
                        jid: p.jid.to_string(),
                        state: p.state.clone().unwrap_or_default(),
                        hand_raised: false,
                        sharing: false,
                    })
                    .collect();
                // The flag maps outlive snapshots by design
                // (the engine's participant records carry no
                // flags), so a flag for someone the new
                // snapshot no longer holds is a leftover of a
                // membership that has ended: drop it, or it
                // greets their rejoin as if still raised or
                // still sharing.
                self.hand_raised.retain(|jid, _| self.roster.iter().any(|p| &p.jid == jid));
                self.sharing.retain(|jid, _| self.roster.iter().any(|p| &p.jid == jid));
                self.emit_roster(events);
                PumpFlow::Continue
            }
            CallEvent::GroupControlRejected { control } => {
                // The facade's group controls succeed at queue
                // time; an engine rejection arrives here, later,
                // on the event stream. A reaction is the one
                // rejected control the app settles through
                // CallControlFailed: its send queued an
                // optimistic entry that only this failure pops.
                // Update and epoch rejections carry no app-side
                // send to settle, so they stay silent.
                if matches!(
                    control,
                    whatsapp_rust::wacore::voip_control::MediaGroupControlKind::Reaction
                ) {
                    events.emit(BackendEvent::CallControlFailed {
                        control: crate::CallControl::Reaction,
                        message: "Sending the reaction failed: the call rejected it.".to_owned(),
                    });
                }
                PumpFlow::Continue
            }
            CallEvent::HandRaised { participant, raised } => {
                self.hand_raised.insert(participant.to_string(), *raised);
                self.emit_roster(events);
                PumpFlow::Continue
            }
            CallEvent::ScreenShareChanged { participant, screen_share } => {
                use whatsapp_rust::wacore::types::group_call::ScreenShareState;
                let on = screen_share.state == ScreenShareState::Started;
                self.sharing.insert(participant.to_string(), on);
                self.emit_roster(events);
                if on {
                    PumpFlow::ShareStarted
                } else {
                    PumpFlow::Continue
                }
            }
            CallEvent::Reaction { participant, emoji, removed, .. } => {
                events.emit(BackendEvent::CallReaction {
                    jid: participant.to_string(),
                    emoji: if *removed { None } else { emoji.clone() },
                });
                PumpFlow::Continue
            }
            CallEvent::WaitingRoomUpdated(room) => {
                events.emit(BackendEvent::CallWaitingRoom {
                    is_admin: room.is_admin,
                    approval_required: room.enabled,
                    users: room
                        .users
                        .iter()
                        .map(|u| crate::CallWaitingUser {
                            jid: u.jid.to_string(),
                            phone: u.pn.as_ref().map(ToString::to_string),
                        })
                        .collect(),
                });
                PumpFlow::Continue
            }
            _ => PumpFlow::Continue,
        }
    }

    /// Emits the roster with the folded-in hand and share
    /// flags applied.
    fn emit_roster(&self, events: &EventSink) {
        let participants = self
            .roster
            .iter()
            .map(|p| crate::CallParticipant {
                jid: p.jid.clone(),
                state: p.state.clone(),
                hand_raised: self.hand_raised.get(&p.jid).copied().unwrap_or(p.hand_raised),
                sharing: self.sharing.get(&p.jid).copied().unwrap_or(p.sharing),
            })
            .collect();
        events.emit(BackendEvent::CallParticipants { participants });
    }

    /// The duration tick: the connected whole seconds, when
    /// they have advanced since the last report.
    fn poll_seconds(&mut self) -> Option<u32> {
        let since = self.active_since?;
        let secs = u32::try_from(since.elapsed().as_secs()).unwrap_or(u32::MAX);
        if secs != self.last_seconds {
            self.last_seconds = secs;
            Some(secs)
        } else {
            None
        }
    }

    /// The connected whole seconds, for the end report.
    fn final_seconds(&self) -> u32 {
        self.active_since.map_or(0, |s| u32::try_from(s.elapsed().as_secs()).unwrap_or(0))
    }
}

/// Spawns the per-call pump task (see [`pump_call`]).
#[cfg(feature = "calls")]
pub(in crate::whatsapp) fn spawn_call_pump(
    handle: whatsapp_rust::voip::CallHandle,
    call_id: String,
    chat_jid: String,
    active: &CallActive,
    events: &EventSink,
) {
    let active = active.clone();
    let events = events.clone();
    tokio::spawn(async move {
        pump_call(handle, call_id, chat_jid, active, events).await;
    });
}

/// Pumps one call's event stream into backend events: media
/// connected flips the call Active and starts the duration
/// clock; terminal library events end it with their reason; a
/// half-second phase poll catches ends that arrive without an
/// event. Group and link calls additionally translate the
/// roster snapshots, hand raises, screen-share changes,
/// reactions and waiting-room updates; video state changes
/// are answered here too (a peer's upgrade request is
/// accepted with the call's own endpoints, or starts video
/// on a voice call). On the way out it releases the call slot
/// and the media devices.
#[cfg(feature = "calls")]
pub(in crate::whatsapp) async fn pump_call(
    handle: whatsapp_rust::voip::CallHandle,
    call_id: String,
    chat_jid: String,
    active: CallActive,
    events: EventSink,
) {
    use whatsapp_rust::voip::CallEvent;
    let mut stream = handle.take_events();
    let mut book = CallPumpBook::default();
    let mut end_reason: Option<String> = None;
    let mut last_dropped: u64 = 0;
    'pump: loop {
        let tick = tokio::time::sleep(std::time::Duration::from_millis(500));
        tokio::select! {
            ev = async {
                match &mut stream {
                    Some(s) => s.recv().await.map_err(|_| ()),
                    None => std::future::pending().await,
                }
            } => {
                match ev {
                    Ok(CallEvent::PeerVideoStateChanged { state, upgrade_token, .. }) => {
                        use whatsapp_rust::wacore::types::call::VideoState;
                        let remote_on = matches!(
                            state,
                            VideoState::Enabled
                                | VideoState::Paused
                                | VideoState::UpgradeAccept
                        );
                        set_remote_video(&active, &call_id, remote_on);
                        if state == VideoState::UpgradeRequest {
                            accept_peer_video_upgrade(
                                &handle, &active, &call_id, &events, upgrade_token,
                            )
                            .await;
                        }
                        emit_slot_video_state(&events, &active, &call_id);
                    }
                    Ok(CallEvent::VideoKeyframeNeeded) => {
                        if let Some(slot) = &*lock_cache(&active) {
                            if slot.call_id == call_id {
                                if let Some(video) = &slot.video {
                                    video
                                        .force_keyframe
                                        .store(true, std::sync::atomic::Ordering::Relaxed);
                                }
                            }
                        }
                    }
                    Ok(ev) => match book.on_event(&ev, &events, &call_id, &chat_jid) {
                        PumpFlow::Continue => {}
                        PumpFlow::ShareStarted => {
                            // A share is remote video: the
                            // stage opens for the sharer's
                            // frames.
                            set_remote_video(&active, &call_id, true);
                            emit_slot_video_state(&events, &active, &call_id);
                        }
                        PumpFlow::End(reason) => {
                            end_reason = Some(reason);
                            break 'pump;
                        }
                    },
                    Err(()) => break 'pump,
                }
            }
            () = tick => {
                if matches!(handle.phase(), Some(whatsapp_rust::wacore::voip_control::CallPhase::Ended)) {
                    break 'pump;
                }
                // Keyframe repair: when the video forwarder
                // had to shed frames, ask the peer for a fresh
                // keyframe so the app's decoder resyncs (the
                // handle method is the sink consumer's documented
                // recovery; it is throttled inside the engine).
                {
                    let dropped_now = lock_cache(&active).as_ref().and_then(|slot| {
                        (slot.call_id == call_id)
                            .then(|| slot.video.as_ref().map(|v| {
                                v.dropped_frames.load(std::sync::atomic::Ordering::Relaxed)
                            }))
                            .flatten()
                    });
                    if let Some(dropped_now) = dropped_now {
                        if dropped_now > last_dropped {
                            last_dropped = dropped_now;
                            handle.request_peer_keyframe(
                                whatsapp_rust::voip::KeyframeUrgency::Immediate,
                            );
                        }
                    }
                }
                if let Some(secs) = book.poll_seconds() {
                    events.emit(BackendEvent::CallChanged {
                        call_id: call_id.clone(),
                        chat_jid: chat_jid.clone(),
                        phase: crate::CallPhase::Active,
                        seconds: secs,
                        reason: None,
                    });
                }
            }
        }
    }
    let seconds = book.final_seconds();
    // Release the slot and the devices if this pump still owns
    // them (a replacement call may already be live).
    if let Some(finished) = release_slot_if(&active, |a| a.call_id == call_id) {
        finished.audio.shutdown();
        if let Some(video) = &finished.video {
            video.shutdown();
        }
    }
    events.emit(BackendEvent::CallChanged {
        call_id,
        chat_jid,
        phase: crate::CallPhase::Ended,
        seconds,
        reason: Some(end_reason.unwrap_or_else(|| "Call ended".to_owned())),
    });
}

/// Records the remote side's video state on the call slot (the
/// session's control arms compose their video state events
/// from it).
#[cfg(feature = "calls")]
fn set_remote_video(active: &CallActive, call_id: &str, on: bool) {
    if let Some(slot) = &*lock_cache(active) {
        if slot.call_id == call_id {
            slot.remote_video.store(on, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// Emits the video state composed from the call slot: the
/// local half from its video plumbing, the remote half from
/// the flag the pump maintains.
#[cfg(feature = "calls")]
fn emit_slot_video_state(events: &EventSink, active: &CallActive, call_id: &str) {
    let guard = lock_cache(active);
    if let Some(slot) = &*guard {
        if slot.call_id == call_id {
            let remote = slot.remote_video.load(std::sync::atomic::Ordering::Relaxed);
            emit_video_state(events, slot.video.as_ref(), remote);
        }
    }
}

/// Answers a peer's video upgrade request: with the call's
/// own video endpoints when it already carries video (the
/// user consented to a video call when they started or
/// accepted it as one), or by starting video on a voice call,
/// which builds the camera plumbing and stores it in the
/// slot like the SetCallVideo arm does.
#[cfg(feature = "calls")]
async fn accept_peer_video_upgrade(
    handle: &whatsapp_rust::voip::CallHandle,
    active: &CallActive,
    call_id: &str,
    events: &EventSink,
    upgrade_token: Option<whatsapp_rust::wacore::voip_control::MediaVideoUpgradeToken>,
) {
    let existing = {
        let guard = lock_cache(active);
        guard.as_ref().and_then(|slot| {
            (slot.call_id == call_id)
                .then(|| slot.video.as_ref().map(|v| (v.source.clone(), v.sink.clone())))
        })
    };
    match existing {
        Some(Some((source, sink))) => {
            if let Some(token) = upgrade_token {
                let _ = handle.accept_video(token, source, sink).await;
            }
        }
        Some(None) => {
            let plumbing = build_video(events).await;
            if handle.start_video(plumbing.source.clone(), plumbing.sink.clone()).await.is_ok() {
                let mut guard = lock_cache(active);
                if let Some(slot) = &mut *guard {
                    if slot.call_id == call_id && slot.video.is_none() {
                        slot.video = Some(plumbing);
                        return;
                    }
                }
                plumbing.shutdown();
            } else {
                plumbing.shutdown();
            }
        }
        _ => {}
    }
}

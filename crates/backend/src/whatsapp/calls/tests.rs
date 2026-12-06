use super::*;

/// Stand-in for `ActiveCall`: a real one needs a live
/// library call handle, and the slot logic only ever looks
/// at the call id.
struct FakeCall {
    call_id: String,
}

fn slot_with(call_id: &str) -> std::sync::Mutex<Option<FakeCall>> {
    std::sync::Mutex::new(Some(FakeCall { call_id: call_id.to_owned() }))
}

/// The start paths store the call before spawning its pump,
/// so a call that ends instantly still finds its own entry
/// when the pump runs its exit path: the release takes it,
/// and the slot is free for the next call to claim. (With
/// the old spawn-first order the pump cleaned up an empty
/// slot and the dead entry was stored behind it, wedging
/// the slot for the rest of the session.)
#[test]
fn instantly_finished_call_leaves_the_slot_usable() {
    let slot = slot_with("call-a");
    let released = release_slot_if(&slot, |c| c.call_id == "call-a");
    assert!(released.is_some_and(|c| c.call_id == "call-a"));
    assert!(lock_cache(&slot).is_none(), "the slot is free for the next call");
}

/// A pump finishing late must not evict the newer call that
/// took the slot after its own call ended.
#[test]
fn stale_cleanup_cannot_evict_a_newer_call() {
    let slot = slot_with("call-b");
    let released = release_slot_if(&slot, |c| c.call_id == "call-a");
    assert!(released.is_none());
    let guard = lock_cache(&slot);
    assert!(guard.as_ref().is_some_and(|c| c.call_id == "call-b"));
}

/// Cleanup against an empty slot is a no-op: this is the
/// pump of a call the command loop already released.
#[test]
fn cleanup_on_an_empty_slot_is_a_no_op() {
    let slot: std::sync::Mutex<Option<FakeCall>> = std::sync::Mutex::new(None);
    assert!(release_slot_if(&slot, |c| c.call_id == "call-a").is_none());
    assert!(lock_cache(&slot).is_none());
}

use whatsapp_rust::wacore::types::call::{CallAction, IncomingCall, MissedCall, MissedReason};

fn caller() -> Jid {
    "12025550111@s.whatsapp.net".parse().expect("caller jid parses")
}

/// Builds a protocol call event carrying `action` from the
/// test caller, the shape `handle_call_event` consumes.
fn call_event(action: CallAction) -> std::sync::Arc<Event> {
    let ic = IncomingCall::builder()
        .from(caller())
        .stanza_id("stanza-1".to_owned())
        .offline(false)
        .action(action)
        .build();
    std::sync::Arc::new(Event::IncomingCall(Box::new(ic)))
}

fn offer_action(call_id: &str) -> CallAction {
    CallAction::Offer {
        call_id: call_id.to_owned(),
        call_creator: caller(),
        caller_pn: None,
        caller_country_code: None,
        device_class: None,
        joinable: false,
        is_video: false,
        audio: Vec::new(),
        group_jid: None,
    }
}

fn terminate_action(call_id: &str) -> CallAction {
    CallAction::Terminate {
        call_id: call_id.to_owned(),
        call_creator: caller(),
        reason: None,
        duration: None,
        audio_duration: None,
    }
}

/// An event sink over a small bounded channel, plus the
/// receiving end for assertions.
fn test_sink() -> (EventSink, std::sync::mpsc::Receiver<crate::BackendEvent>) {
    let (tx, rx) = std::sync::mpsc::sync_channel::<crate::BackendEvent>(16);
    (EventSink { tx, wake: std::sync::Arc::new(|| {}) }, rx)
}

fn ringing_slot(call_id: &str) -> CallIncoming {
    std::sync::Arc::new(std::sync::Mutex::new(Some(call_event(offer_action(call_id)))))
}

/// A Terminate for a different call must leave the ringing
/// offer in the slot, untouched and peekable, and announce
/// nothing. A take, check, restore would empty the slot
/// for the duration of the check, so an Accept peeking in
/// that window would report "no incoming call" for a call
/// that was still ringing, and a new offer stored in the
/// window would be overwritten by the restore.
#[test]
fn terminate_for_another_call_keeps_the_ringing_offer() {
    let slot = ringing_slot("call-a");
    let (sink, rx) = test_sink();
    handle_call_event(&call_event(terminate_action("call-b")), &slot, &sink);
    let peeked = lock_cache(&slot).clone();
    assert!(
        peeked.is_some_and(|e| is_offer_for(&e, "call-a")),
        "the ringing offer survives a Terminate for another call"
    );
    assert!(rx.try_recv().is_err(), "nothing is announced for another call's Terminate");
}

/// A Terminate for the ringing call itself clears the slot
/// and announces the end.
#[test]
fn terminate_for_the_ringing_call_clears_and_announces() {
    let slot = ringing_slot("call-a");
    let (sink, rx) = test_sink();
    handle_call_event(&call_event(terminate_action("call-a")), &slot, &sink);
    assert!(lock_cache(&slot).is_none(), "the slot is cleared");
    let announced = rx.try_recv().expect("the end is announced");
    assert!(matches!(
        announced,
        crate::BackendEvent::CallChanged { ref call_id, phase: crate::CallPhase::Ended, .. }
        if call_id == "call-a"
    ));
}

/// A MissedCall follows the same slot rule: only the ringing
/// call's own missed event clears its offer. A missed event
/// for a call whose offer is not the slot's (it rang while
/// another call held the slot) leaves the offer untouched and
/// is reported as a history-only CallMissed instead of a
/// CallChanged: the app never showed that call ringing, so it
/// must not see a phase change for it, but the call still
/// belongs in the history.
#[test]
fn missed_call_clears_only_its_own_offer() {
    let slot = ringing_slot("call-a");
    let (sink, rx) = test_sink();
    let other = std::sync::Arc::new(Event::MissedCall(MissedCall::new(
        caller(),
        "call-b".to_owned(),
        whatsapp_rust::wacore::time::now_utc(),
        MissedReason::Remote,
    )));
    handle_call_event(&other, &slot, &sink);
    assert!(lock_cache(&slot).is_some(), "another call's missed event keeps the offer");
    let announced = rx.try_recv().expect("the unshown missed call is reported");
    assert!(
        matches!(
            announced,
            crate::BackendEvent::CallMissed { ref call_id, .. } if call_id == "call-b"
        ),
        "an unshown missed call is a CallMissed, not a phase change: {announced:?}"
    );

    let own = std::sync::Arc::new(Event::MissedCall(MissedCall::new(
        caller(),
        "call-a".to_owned(),
        whatsapp_rust::wacore::time::now_utc(),
        MissedReason::Remote,
    )));
    handle_call_event(&own, &slot, &sink);
    assert!(lock_cache(&slot).is_none(), "the missed call's own offer is cleared");
    let announced = rx.try_recv().expect("the missed call is announced");
    assert!(matches!(
        announced,
        crate::BackendEvent::CallChanged { ref call_id, phase: crate::CallPhase::Ended, .. }
        if call_id == "call-a"
    ));
    assert!(rx.try_recv().is_err(), "a shown call's missed event is not reported twice");
}

/// A missed call replayed from the offline queue never had an
/// offer in the slot at all: it is reported as a CallMissed
/// carrying the protocol event's own ring timestamp, so the
/// history entry is stamped when the call actually rang, not
/// when the device reconnected.
#[test]
fn missed_call_without_an_offer_reports_its_ring_time() {
    let slot: CallIncoming = std::sync::Arc::new(std::sync::Mutex::new(None));
    let (sink, rx) = test_sink();
    let at = whatsapp_rust::Timestamp::from_secs(1_700_000_000).expect("valid timestamp");
    let missed = std::sync::Arc::new(Event::MissedCall(MissedCall::new(
        caller(),
        "call-offline".to_owned(),
        at,
        MissedReason::Offline,
    )));
    handle_call_event(&missed, &slot, &sink);
    let announced = rx.try_recv().expect("the replayed missed call is reported");
    assert!(matches!(
        announced,
        crate::BackendEvent::CallMissed { ref call_id, ref chat_jid, at: 1_700_000_000 }
        if call_id == "call-offline" && chat_jid == "12025550111@s.whatsapp.net"
    ));
}

use whatsapp_rust::wacore::types::call::{CallEndedElsewhere, ElsewhereOutcome};

/// Builds a protocol ended-elsewhere event from the test
/// caller, stamped `at_secs`.
fn elsewhere_event(
    call_id: &str,
    outcome: ElsewhereOutcome,
    at_secs: i64,
) -> std::sync::Arc<Event> {
    let at = whatsapp_rust::Timestamp::from_secs(at_secs).expect("valid timestamp");
    std::sync::Arc::new(Event::CallEndedElsewhere(CallEndedElsewhere::new(
        caller(),
        call_id.to_owned(),
        at,
        outcome,
    )))
}

/// The ringing call was answered on the phone: the outcome
/// clears the slot and is reported as an answered
/// CallEndedElsewhere. The terminate stanza the library
/// dispatches right after the outcome then finds the slot
/// empty and announces nothing, so the call ends exactly
/// once, with the elsewhere outcome, instead of a plain
/// "Call ended" the app would record as missed.
#[test]
fn answered_elsewhere_clears_the_ringing_call_and_reports_once() {
    let slot = ringing_slot("call-a");
    let (sink, rx) = test_sink();
    handle_call_event(
        &elsewhere_event("call-a", ElsewhereOutcome::Accepted, 1_700_000_100),
        &slot,
        &sink,
    );
    assert!(lock_cache(&slot).is_none(), "the slot is cleared");
    let announced = rx.try_recv().expect("the elsewhere outcome is reported");
    assert!(matches!(
        announced,
        crate::BackendEvent::CallEndedElsewhere {
            ref call_id, ref chat_jid, answered: true, at: 1_700_000_100
        } if call_id == "call-a" && chat_jid == "12025550111@s.whatsapp.net"
    ));
    handle_call_event(&call_event(terminate_action("call-a")), &slot, &sink);
    assert!(rx.try_recv().is_err(), "the trailing Terminate announces nothing more");
}

/// An ended-elsewhere report for a call whose offer is not
/// the slot's (it rang while another call held the line)
/// leaves the ringing offer untouched and is still reported,
/// with the declined outcome: the app never showed that
/// call, but it belongs in the history as answered
/// elsewhere, not missed.
#[test]
fn rejected_elsewhere_for_an_unshown_call_keeps_the_ringing_offer() {
    let slot = ringing_slot("call-a");
    let (sink, rx) = test_sink();
    handle_call_event(
        &elsewhere_event("call-b", ElsewhereOutcome::Rejected, 1_700_000_200),
        &slot,
        &sink,
    );
    let peeked = lock_cache(&slot).clone();
    assert!(
        peeked.is_some_and(|e| is_offer_for(&e, "call-a")),
        "the ringing offer survives another call's elsewhere outcome"
    );
    let announced = rx.try_recv().expect("the unshown call's outcome is reported");
    assert!(matches!(
        announced,
        crate::BackendEvent::CallEndedElsewhere {
            ref call_id, answered: false, at: 1_700_000_200, ..
        } if call_id == "call-b"
    ));
}

/// A call that rang and ended elsewhere while this device
/// was away never had an offer in the slot: the outcome is
/// reported as-is, stamped with the protocol event's own
/// timestamp.
#[test]
fn ended_elsewhere_without_an_offer_reports_the_outcome() {
    let slot: CallIncoming = std::sync::Arc::new(std::sync::Mutex::new(None));
    let (sink, rx) = test_sink();
    handle_call_event(
        &elsewhere_event("call-offline", ElsewhereOutcome::Accepted, 1_700_000_300),
        &slot,
        &sink,
    );
    let announced = rx.try_recv().expect("the replayed outcome is reported");
    assert!(matches!(
        announced,
        crate::BackendEvent::CallEndedElsewhere {
            ref call_id, answered: true, at: 1_700_000_300, ..
        } if call_id == "call-offline"
    ));
}

use whatsapp_rust::voip::CallEvent;

/// A group reaction the engine rejects after queueing it
/// must still settle the app's send: the facade's
/// `send_reaction` returns as soon as the reaction is
/// queued, so the rejection event on the call's stream is
/// the only failure signal there is, and the app's queued
/// reaction entry pops only when a CallControlFailed for
/// the reaction arrives. Update and epoch rejections
/// settle nothing (no app send waits on them), so they
/// must stay silent.
#[test]
fn group_reaction_rejection_settles_the_reaction_send() {
    let mut book = CallPumpBook::default();
    let (sink, rx) = test_sink();
    book.on_event(
        &CallEvent::GroupControlRejected {
            control: whatsapp_rust::wacore::voip_control::MediaGroupControlKind::Reaction,
        },
        &sink,
        "call-1",
        "120207978164425@g.us",
    );
    let announced = rx.try_recv().expect("the rejection is reported");
    assert!(
        matches!(
            announced,
            crate::BackendEvent::CallControlFailed { control: crate::CallControl::Reaction, .. }
        ),
        "a rejected reaction answers with its own failure event: {announced:?}"
    );
    book.on_event(
        &CallEvent::GroupControlRejected {
            control: whatsapp_rust::wacore::voip_control::MediaGroupControlKind::Epoch,
        },
        &sink,
        "call-1",
        "120207978164425@g.us",
    );
    assert!(rx.try_recv().is_err(), "an epoch rejection settles no app send");
}

fn group_update(members: &[&str]) -> CallEvent {
    use whatsapp_rust::wacore::types::group_call::{GroupCallParticipant, GroupCallUpdate};
    // The library's call types are non-exhaustive: values
    // arrive from the wire, so the tests assemble them
    // through the provided constructor and builder rather
    // than struct literals.
    let participants = members
        .iter()
        .map(|jid| {
            let mut participant =
                GroupCallParticipant::new(jid.parse().expect("participant jid parses"), Vec::new());
            participant.state = Some("connected".to_owned());
            participant
        })
        .collect();
    CallEvent::GroupUpdated(Box::new(
        GroupCallUpdate::builder()
            .call_id("call-1".to_owned())
            .call_creator(caller())
            .transaction_id(1)
            .media("audio".to_owned())
            .connected_limit(0)
            .joinable(false)
            .av_upgradable(false)
            .rekey_requested(false)
            .participants(participants)
            .build(),
    ))
}

fn roster_participants(
    rx: &std::sync::mpsc::Receiver<crate::BackendEvent>,
) -> Vec<crate::CallParticipant> {
    match rx.try_recv().expect("a roster is emitted") {
        crate::BackendEvent::CallParticipants { participants } => participants,
        other => panic!("expected a roster, got {other:?}"),
    }
}

/// The hand and share flags are folded into JID-keyed maps
/// that outlive roster snapshots (the engine's participant
/// records carry no such fields). A flag set during one
/// membership must not survive the member leaving: when
/// they rejoin, the fresh snapshot's member starts with no
/// hand raised and no share running.
#[test]
fn hand_and_share_flags_do_not_survive_a_leave_and_rejoin() {
    let mut book = CallPumpBook::default();
    let (sink, rx) = test_sink();
    let member = "12025550111@s.whatsapp.net";
    book.on_event(&group_update(&[member]), &sink, "call-1", "120207978164425@g.us");
    let roster = roster_participants(&rx);
    assert!(
        !roster[0].hand_raised && !roster[0].sharing,
        "control: a fresh member carries no flags"
    );
    book.on_event(
        &CallEvent::HandRaised { participant: caller(), raised: true },
        &sink,
        "call-1",
        "120207978164425@g.us",
    );
    let roster = roster_participants(&rx);
    assert!(roster[0].hand_raised, "control: the raise lands while the member is in");
    book.on_event(
        &CallEvent::ScreenShareChanged {
            participant: caller(),
            screen_share: whatsapp_rust::wacore::types::group_call::ScreenShare::builder()
                .state(whatsapp_rust::wacore::types::group_call::ScreenShareState::Started)
                .version(1)
                .build(),
        },
        &sink,
        "call-1",
        "120207978164425@g.us",
    );
    let roster = roster_participants(&rx);
    assert!(roster[0].sharing, "control: the share lands while the member is in");
    // The member leaves: the next snapshot has no trace
    // of them.
    book.on_event(&group_update(&[]), &sink, "call-1", "120207978164425@g.us");
    assert!(roster_participants(&rx).is_empty(), "control: the leave empties the roster");
    // They rejoin on a fresh snapshot: the previous
    // membership's raise and share are over.
    book.on_event(&group_update(&[member]), &sink, "call-1", "120207978164425@g.us");
    let roster = roster_participants(&rx);
    assert!(!roster[0].hand_raised, "a rejoined member's hand starts lowered");
    assert!(!roster[0].sharing, "a rejoined member is not still sharing");
}

/// A wire reject that fails must leave the ringing offer
/// in its slot: the caller is still ringing, so a retry,
/// an EndCall, an Accept, and the caller's own Terminate
/// all still have a call to act on. A reject that lands
/// clears the slot and announces the decline.
#[test]
fn a_failed_reject_keeps_the_ringing_offer() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("test runtime builds");
    runtime.block_on(async {
        let slot = ringing_slot("call-a");
        let (sink, rx) = test_sink();
        reject_incoming_call(&slot, &sink, |_event| async {
            Err("the connection dropped".to_owned())
        })
        .await;
        let announced = rx.try_recv().expect("the failure is announced");
        assert!(
            matches!(announced, crate::BackendEvent::Error { .. }),
            "a failed reject answers with an error, not an end: {announced:?}"
        );
        assert!(
            lock_cache(&slot).as_ref().is_some_and(|e| is_offer_for(e, "call-a")),
            "the ringing offer survives a failed reject"
        );
        // The caller's own Terminate still resolves the
        // call afterwards.
        handle_call_event(&call_event(terminate_action("call-a")), &slot, &sink);
        assert!(lock_cache(&slot).is_none(), "the Terminate clears the slot");
        let announced = rx.try_recv().expect("the Terminate is announced");
        assert!(
            matches!(
                announced,
                crate::BackendEvent::CallChanged { phase: crate::CallPhase::Ended, .. }
            ),
            "the surviving call still ends through its Terminate: {announced:?}"
        );
    });
}

/// The successful leg of the reject: the slot clears and
/// the call ends as declined.
#[test]
fn a_landed_reject_clears_the_slot_and_declines() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("test runtime builds");
    runtime.block_on(async {
        let slot = ringing_slot("call-a");
        let (sink, rx) = test_sink();
        reject_incoming_call(&slot, &sink, |_event| async { Ok(()) }).await;
        assert!(lock_cache(&slot).is_none(), "a landed reject clears the slot");
        let announced = rx.try_recv().expect("the decline is announced");
        assert!(
            matches!(
                announced,
                crate::BackendEvent::CallChanged {
                    phase: crate::CallPhase::Ended,
                    ref reason,
                    ..
                } if reason.as_deref() == Some("Declined")
            ),
            "the call ends as declined: {announced:?}"
        );
    });
}
            let announced = rx.try_recv().expect("the decline is announced");
            assert!(
                matches!(
                    announced,
                    crate::BackendEvent::CallChanged {
                        phase: crate::CallPhase::Ended,
                        ref reason,
                        ..
                    } if reason.as_deref() == Some("Declined")
                ),
                "the call ends as declined: {announced:?}"
            );
        });
    }

    /// EndCall used on a ringing call is a decline, so it
    /// owes the caller the same discipline as RejectCall: a
    /// wire reject that fails must leave the ringing offer in
    /// its slot and answer with an Error, never an Ended. The
    /// caller is still ringing, so a retry, an Accept, and
    /// the caller's own Terminate all still have a call to
    /// act on.
    #[test]
    fn a_failed_end_call_decline_keeps_the_ringing_offer() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime builds");
        runtime.block_on(async {
            let slot = ringing_slot("call-a");
            let (sink, rx) = test_sink();
            decline_ringing_call(&slot, &sink, |_event| async {
                Err("the connection dropped".to_owned())
            })
            .await;
            let announced = rx.try_recv().expect("the failure is announced");
            assert!(
                matches!(announced, crate::BackendEvent::Error { .. }),
                "a failed EndCall decline answers with an error, not an end: {announced:?}"
            );
            assert!(rx.try_recv().is_err(), "no Ended follows a failed EndCall decline");
            assert!(
                lock_cache(&slot).as_ref().is_some_and(|e| is_offer_for(e, "call-a")),
                "the ringing offer survives a failed EndCall decline"
            );
        });
    }

    /// The successful leg of the EndCall decline: the slot
    /// clears and the call ends as declined.
    #[test]
    fn a_landed_end_call_decline_clears_the_slot_and_declines() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime builds");
        runtime.block_on(async {
            let slot = ringing_slot("call-a");
            let (sink, rx) = test_sink();
            decline_ringing_call(&slot, &sink, |_event| async { Ok(()) }).await;
            assert!(lock_cache(&slot).is_none(), "a landed EndCall decline clears the slot");

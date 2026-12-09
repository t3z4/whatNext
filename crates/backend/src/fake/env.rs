//! Fake fixture environment toggles.

/// Whether the marathon fixture joins the scripted roster.
pub(super) fn marathon_enabled() -> bool {
    std::env::var_os("WHATNEXT_FAKE_MARATHON").is_some()
}

/// Whether the Meta AI fixture is scripted: the bot directory
/// offer for the scripted Meta AI chat, the chat itself, its
/// scripted conversation (a physics summary whose formulas
/// exercise the math rendering), and a streamed reply to sends
/// in it. Gated like the marathon chat so the standard
/// fixtures (and every screenshot pair built on them) are
/// unchanged unless a capture asks for them.
pub(super) fn meta_ai_fixture_enabled() -> bool {
    std::env::var_os("WHATNEXT_FAKE_META_AI").is_some()
}

/// Whether the classic Meta AI fixture is scripted: the same
/// assistant reached under its legacy phone-number address
/// (`13135550002@s.whatsapp.net`), the form an older phone-side
/// conversation keeps. The fixture stages the conversation
/// shell only; what the real backend resolves for that address
/// (its name, its reply payloads) is proven by the translate
/// tests, never by this fixture. Gated like the Meta AI fixture
/// so the standard fixtures are unchanged unless a capture
/// asks for it.
pub(super) fn meta_ai_classic_fixture_enabled() -> bool {
    std::env::var_os("WHATNEXT_FAKE_META_AI_CLASSIC").is_some()
}

/// Whether the classic Meta AI fixture's chat carries the
/// resolved name instead of the raw number: the two states of
/// the real backend's title resolution for that address,
/// staged for the before and after captures of the fix.
pub(super) fn meta_ai_classic_named() -> bool {
    std::env::var_os("WHATNEXT_FAKE_META_AI_CLASSIC_NAMED").is_some()
}

/// Whether the lock-fixture chats are scripted: a locked DM
/// and a blocked promo DM, for the chat-lock and
/// blocked-contacts surfaces. Gated like the marathon chat
/// so the standard fixtures (and every screenshot pair built
/// on them) are unchanged unless a capture asks for them.
pub(super) fn lock_fixture_enabled() -> bool {
    std::env::var_os("WHATNEXT_FAKE_LOCKED").is_some()
}

/// Whether the status-views fixture is scripted: view
/// receipts for the scripted statuses (two viewers for my
/// own status, and my own phone-side view of Mike's), as the
/// real backend delivers them from the broadcast's receipt
/// addressing, plus a phone-side mute of Emma's statuses as
/// app-state sync delivers it. Gated like the lock fixture
/// so the standard
/// fixtures (and every screenshot pair built on them) are
/// unchanged unless a capture asks for them.
pub(super) fn status_views_fixture_enabled() -> bool {
    std::env::var_os("WHATNEXT_FAKE_STATUS_VIEWS").is_some()
}

/// Whether the bidi-fixture chats are scripted: an Arabic
/// and a Hebrew DM, for the RTL display surfaces. Gated like
/// the lock fixture so the standard fixtures are unchanged
/// unless a capture asks for them.
pub(super) fn bidi_fixture_enabled() -> bool {
    std::env::var_os("WHATNEXT_FAKE_BIDI").is_some()
}

/// Whether the business fixture is scripted: a verified
/// business DM with a profile, a two-page catalog, one
/// collection and an order message, plus two synced labels
/// and two synced quick replies delivered at connect. Gated
/// like the other fixture families so the standard fixtures
/// (and every screenshot pair built on them) are unchanged
/// unless a capture asks for them.
pub(super) fn business_fixture_enabled() -> bool {
    std::env::var_os("WHATNEXT_FAKE_BUSINESS").is_some()
}

/// Whether the unsaved-numbers fixture is scripted: three
/// direct chats with raw-number titles and no saved entry,
/// the owner report's shape (RIF-257: a +55 number and +62
/// numbers flooding New chat with photos and About lines).
/// Gated like the other fixture families so the standard
/// fixtures (and every screenshot pair built on them) are
/// unchanged unless a capture asks for it.
pub(super) fn unsaved_fixture_enabled() -> bool {
    std::env::var_os("WHATNEXT_FAKE_UNSAVED").is_some()
}

/// Whether the demo's pairing is gated behind a passkey
/// check (SHORTCAKE_PASSKEY): the demo fake arms its
/// `passkey_required` fixture, so the connect flow stops at
/// the passkey gate instead of linking. From
/// `WHATNEXT_FAKE_PASSKEY`, gated like the other fixture
/// families so the standard fixtures (and every screenshot
/// pair built on them) are unchanged unless a capture asks
/// for the gate.
pub(super) fn passkey_fixture_enabled() -> bool {
    std::env::var_os("WHATNEXT_FAKE_PASSKEY").is_some()
}

/// Which scripted incoming call the linked script rings with,
/// from `WHATNEXT_FAKE_CALL`: "video" rings a 1:1 video call
/// from the DM contact, "group" a group voice call, and
/// "group-video" a group video call. Unset (the default) rings
/// the plain 1:1 voice call every existing capture is built
/// on, and "none" rings nothing, for captures of surfaces
/// the call stage would cover. Gated like the other fixture
/// fixtures are unchanged unless a capture asks for them.
pub(super) fn call_fixture() -> Option<&'static str> {
    match std::env::var("WHATNEXT_FAKE_CALL").ok().as_deref() {
        Some("video") => Some("video"),
        Some("group") => Some("group"),
        Some("group-video") => Some("group-video"),
        Some("none") => Some("none"),
        _ => None,
    }
}

/// Whether the sync-paused fixture is scripted: the linked
/// script reports its catch-up drain interrupted instead of
/// completed, so the Settings home's conditional sync-paused
/// warning row stands. From `WHATNEXT_FAKE_SYNC_PAUSED`,
/// gated like the other fixture families so the standard
/// fixtures are unchanged unless a capture asks for it.
pub(super) fn sync_paused_fixture_enabled() -> bool {
    std::env::var_os("WHATNEXT_FAKE_SYNC_PAUSED").is_some()
}

/// Whether the waiting-room fixture is scripted: during any
/// active call, a guest arrives in the waiting room (the fake
/// hosts every call it is asked about) and Admit/Deny answer.
/// From `WHATNEXT_FAKE_WAITING`, gated like the other fixture
/// families.
pub(super) fn waiting_fixture_enabled() -> bool {
    std::env::var_os("WHATNEXT_FAKE_WAITING").is_some()
}

/// Whether the stress fixture is scripted: one DM whose
/// messages are adversarial layout content (unbroken tokens,
/// multi-paragraph text, long quotes, RTL runs, long media
/// captions, long interactive labels) plus a few long-sender
/// group messages, for visual QA of the conversation stream.
/// From `WHATNEXT_FAKE_STRESS`, gated like the other fixture
/// families so the standard fixtures (and every screenshot
/// pair built on them) are unchanged unless a capture asks
/// for them.
pub(super) fn stress_fixture_enabled() -> bool {
    std::env::var_os("WHATNEXT_FAKE_STRESS").is_some()
}

/// The failure-injection list the app demo starts with, from
/// `WHATNEXT_FAKE_FAIL` (comma-separated command kind names).
/// Names are leaked to `&'static str`: the list is built once at
/// startup and lives as long as the process.
pub(super) fn env_failures() -> Vec<&'static str> {
    std::env::var("WHATNEXT_FAKE_FAIL")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| &*Box::leak(name.to_owned().into_boxed_str()))
        .collect()
}

/// The demo's scripted account restriction, from
/// `WHATNEXT_FAKE_RESTRICTION`: "timelock" reports an active
/// reachout timelock and "cap" a used-up new-chat cap, both
/// ending three days out. Anything else (including unset) is
/// an unrestricted account, so standard captures are unchanged.
pub(super) fn env_restriction() -> Option<crate::AccountRestriction> {
    let ends_at = Some(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64)
            + 3 * 24 * 60 * 60,
    );
    match std::env::var("WHATNEXT_FAKE_RESTRICTION").as_deref() {
        Ok("timelock") => Some(crate::AccountRestriction {
            kind: crate::AccountRestrictionKind::ReachoutTimelock,
            ends_at,
        }),
        Ok("cap") => Some(crate::AccountRestriction {
            kind: crate::AccountRestrictionKind::NewChatCap,
            ends_at,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    /// The lock serializing the test that flips the
    /// process-wide passkey fixture gate:
    /// `passkey_fixture_enabled` reads the WHATNEXT_FAKE_PASSKEY
    /// environment variable on every call, so a parallel test
    /// building a demo fake could observe the gate mid-flip.
    /// Hold the guard for the whole test body. A poisoned lock
    /// is recovered because the test sets the variable itself
    /// first.
    static PASSKEY_FIXTURE_GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// The demo fake arms the passkey gate only from the
    /// environment toggle: with WHATNEXT_FAKE_PASSKEY set, the
    /// demo's connect flow stops at the gate (the DX-10 demo
    /// reachability the `connect-passkey-gate` screenshot
    /// scenario uses); without it, the demo links as before,
    /// so every existing demo capture is unchanged.
    #[test]
    fn the_demo_fake_arms_the_passkey_gate_only_from_the_environment() {
        let _gate = PASSKEY_FIXTURE_GATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        std::env::remove_var("WHATNEXT_FAKE_PASSKEY");
        assert!(!super::super::FakeBackend::demo().passkey_required);
        std::env::set_var("WHATNEXT_FAKE_PASSKEY", "1");
        assert!(super::super::FakeBackend::demo().passkey_required);
        std::env::remove_var("WHATNEXT_FAKE_PASSKEY");
        assert!(!super::super::FakeBackend::demo().passkey_required);
    }
}

//! The confirmation classification and focus-guard tests,
//! split out of [`super`] so the prompt definitions stay
//! under the module fence ceilings.

use super::{ConfirmFocusGuard, UiConfirm};

fn s(v: &str) -> String {
    v.to_owned()
}

/// One instance of every variant, in enum order.
fn all_variants() -> Vec<UiConfirm> {
    vec![
        UiConfirm::RemoveMember { chat_id: 1, address: s("a"), name: s("n"), group: s("g") },
        UiConfirm::RemoveGroupPhoto { chat_id: 1, name: s("n") },
        UiConfirm::LeaveGroup { chat_id: 1, name: s("n") },
        UiConfirm::ReplaceExceptionList { category: s("c"), label: s("l"), target: None },
        UiConfirm::ClearChat { chat_id: 1, name: s("n") },
        UiConfirm::DeleteChat { chat_id: 1, name: s("n") },
        UiConfirm::RemoveContact { chat_id: 1, name: s("n") },
        UiConfirm::UnfollowChannel { chat_id: 1, name: s("n") },
        UiConfirm::TransferChannelOwnership { chat_id: 1, user_jid: s("j"), name: s("n") },
        UiConfirm::DemoteChannelAdmin { chat_id: 1, user_jid: s("j"), name: s("n") },
        UiConfirm::RemoveChannelPicture { chat_id: 1, name: s("n") },
        UiConfirm::CancelEvent { chat_id: 1, msg_id: 1, name: s("n") },
        UiConfirm::UnlinkCommunityGroup { parent_id: 1, group_id: 2, name: s("n") },
        UiConfirm::RemoveCommunityMember {
            parent_id: 1,
            address: s("a"),
            name: s("n"),
            group: s("g"),
        },
        UiConfirm::DeactivateCommunity { parent_id: 1, name: s("n") },
        UiConfirm::ReportSpam { chat_id: 1, msg_id: 1, name: s("n") },
        UiConfirm::ReportToAdmins { chat_id: 1, msg_id: 1, name: s("n") },
        UiConfirm::DeleteStatus { message_id: s("m") },
        UiConfirm::LogOut,
        UiConfirm::DeleteLabel { label_id: s("l"), name: s("n") },
        UiConfirm::StartFresh,
    ]
}

#[test]
fn destructive_classification_covers_all_21_variants() {
    let all = all_variants();
    assert_eq!(all.len(), 21, "the UiConfirm family has 21 variants");
    let accent: Vec<&UiConfirm> = all.iter().filter(|c| !c.is_destructive()).collect();
    assert_eq!(accent.len(), 8, "exactly the eight non-destructive variants take the accent");
    let destructive: Vec<&UiConfirm> = all.iter().filter(|c| c.is_destructive()).collect();
    assert_eq!(destructive.len(), 13);
}

#[test]
fn destructive_classification_names_the_accent_eight() {
    let all = all_variants();
    let accent_names: Vec<String> = all
        .iter()
        .filter(|c| !c.is_destructive())
        .map(|c| format!("{c:?}").split_whitespace().next().unwrap_or("").to_owned())
        .collect();
    assert_eq!(
        accent_names,
        [
            "ReplaceExceptionList",
            "TransferChannelOwnership",
            "DemoteChannelAdmin",
            "UnlinkCommunityGroup",
            "ReportSpam",
            "ReportToAdmins",
            "LogOut",
            "StartFresh",
        ]
    );
}

#[test]
fn confirm_guard_first_frame_focuses_cancel_and_forbids_enter() {
    let mut guard = ConfirmFocusGuard::default();
    let a = UiConfirm::LogOut;
    let first = guard.observe(Some(&a), None);
    assert!(first.focus_cancel, "the opening frame focuses Cancel");
    assert!(!first.enter_allowed, "Enter cannot confirm on the first frame");
    let second = guard.observe(Some(&a), None);
    assert!(!second.focus_cancel, "Cancel is focused exactly once per opening");
    assert!(second.enter_allowed, "Enter confirms from the second frame on");
    let third = guard.observe(Some(&a), None);
    assert_eq!(third, second, "later frames of the same opening stay armed");
}

#[test]
fn confirm_guard_rearms_after_a_close_with_no_exit_frame() {
    // Motion off: the closed dialog draws no exit frame,
    // so the only reset is the None observation itself.
    // Reopening the very same confirm value must still be
    // a new opening.
    let mut guard = ConfirmFocusGuard::default();
    let a = UiConfirm::LogOut;
    guard.observe(Some(&a), None);
    guard.observe(Some(&a), None);
    let closed = guard.observe(None, None);
    assert!(!closed.focus_cancel && !closed.enter_allowed);
    let reopened = guard.observe(Some(&a), None);
    assert!(reopened.focus_cancel, "a reopened dialog focuses Cancel again");
    assert!(!reopened.enter_allowed, "a reopened dialog forbids first-frame Enter");
}

#[test]
fn confirm_guard_rearms_on_a_direct_swap() {
    let mut guard = ConfirmFocusGuard::default();
    let a = UiConfirm::LogOut;
    let b = UiConfirm::StartFresh;
    guard.observe(Some(&a), None);
    assert!(guard.observe(Some(&a), None).enter_allowed);
    let swapped = guard.observe(Some(&b), None);
    assert!(swapped.focus_cancel, "a swapped-in dialog focuses Cancel");
    assert!(!swapped.enter_allowed, "a swapped-in dialog forbids first-frame Enter");
    assert!(guard.observe(Some(&b), None).enter_allowed);
}

#[test]
fn confirm_guard_stays_disarmed_while_closed() {
    let mut guard = ConfirmFocusGuard::default();
    for _ in 0..3 {
        let frame = guard.observe(None, None);
        assert!(!frame.focus_cancel && !frame.enter_allowed);
    }
}

#[test]
fn confirm_guard_returns_focus_to_the_opening_widget() {
    let mut guard = ConfirmFocusGuard::default();
    let a = UiConfirm::LogOut;
    let trigger = egui::Id::unique("confirm_trigger");
    let cancel = egui::Id::unique("confirm_cancel");
    guard.observe(Some(&a), Some(trigger));
    // Focus now stands on Cancel; a direct swap keeps
    // the original return target.
    guard.observe(Some(&UiConfirm::StartFresh), Some(cancel));
    let closed = guard.observe(None, Some(cancel));
    assert_eq!(closed.restore_focus, Some(trigger));
    // The restore fires once, not on every closed frame.
    assert_eq!(guard.observe(None, Some(trigger)).restore_focus, None);
}

#[test]
fn deletes_removes_and_leaves_are_destructive() {
    for c in all_variants() {
        let name = format!("{c:?}");
        let verb = name.split_whitespace().next().unwrap_or("");
        if verb.starts_with("Delete")
            || verb.starts_with("Remove")
            || verb == "LeaveGroup"
            || verb == "ClearChat"
            || verb == "UnfollowChannel"
            || verb == "CancelEvent"
            || verb == "DeactivateCommunity"
        {
            assert!(c.is_destructive(), "{verb} must take the danger treatment");
        }
    }
}

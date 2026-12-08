//! Pairing modes and the modal prompt choices.

use super::*;

/// How the connect screen links: QR scan or 8-character pairing code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PairMode {
    Qr,
    Code,
}

/// What a code prompt unlocks when the entered code
/// verifies. The prompt is the app's modal code entry: the
/// locked-chats folder gate, and the create-code flow that
/// runs before a first lock when no code exists yet (the
/// folder and the app lock share one code; see
/// core::lockcode for what the code does and does not
/// protect).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CodePrompt {
    /// Enter the code to open the locked-chats folder.
    OpenFolder,
    /// Create the code (no code is set yet), then open the
    /// locked-chats folder.
    CreateThenFolder,
    /// Create the code (no code is set yet), then lock this
    /// chat.
    CreateThenLock(u64),
    /// Create the code (no code is set yet), then enable
    /// the app lock (the Settings switch's first turn-on).
    CreateThenAppLock,
    /// Replace the code with a new one (the current code
    /// was verified by the prompt before this one).
    ReplaceCode,
    /// Verify the current code, then open the replace-code
    /// create form.
    VerifyThenChangeCode,
    /// Verify the current code, then remove it and disable
    /// the app lock.
    VerifyThenRemoveCode,
    /// Verify the current code, then disable the app lock
    /// (the code itself stays for the locked folder).
    VerifyThenDisableAppLock,
}

/// Why the code prompt's last submit failed, rendered inline
/// in the prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CodeError {
    /// The entered code does not match the stored verifier.
    Wrong,
    /// The two create fields do not agree.
    Mismatch,
    /// The new code is shorter than the minimum length.
    TooShort,
}

/// Validates a create-form pair exactly as the prompt's
/// submit does: length first, then agreement. The length is
/// counted in characters and compared against
/// [`core::lockcode::MIN_CODE_LEN`]; an empty code is a
/// short code.
pub(crate) fn validate_new_code(code: &str, repeat: &str) -> Result<(), CodeError> {
    if code.chars().count() < core::lockcode::MIN_CODE_LEN {
        return Err(CodeError::TooShort);
    }
    if code != repeat {
        return Err(CodeError::Mismatch);
    }
    Ok(())
}

/// The create form's live error while typing: the same
/// checks as [`validate_new_code`], but a field the user has
/// not reached yet stays silent (an empty code is not yet
/// "too short" and an empty repeat does not yet
/// "mismatch"), so the form only speaks about what has
/// actually been typed.
pub(crate) fn live_create_error(code: &str, repeat: &str) -> Option<CodeError> {
    if !code.is_empty() && code.chars().count() < core::lockcode::MIN_CODE_LEN {
        return Some(CodeError::TooShort);
    }
    if !repeat.is_empty() && code != repeat {
        return Some(CodeError::Mismatch);
    }
    None
}

/// The code prompt a QA rig flag opens at startup, if any:
/// --lock-prompt opens the locked folder's code prompt, the
/// --lock-create flags open the create form (screenshots).
pub(crate) fn qa_code_prompt(args: &Args) -> Option<CodePrompt> {
    if args.lock_prompt {
        Some(CodePrompt::OpenFolder)
    } else if args.lock_create || args.lock_create_mismatch {
        Some(CodePrompt::CreateThenFolder)
    } else {
        None
    }
}

/// The first field's QA seed: the mismatch rig state types
/// a valid-length code so only the mismatch can fire.
pub(crate) fn qa_code_entry(args: &Args) -> String {
    if args.lock_create_mismatch { "2468".to_owned() } else { String::new() }
}

/// The repeat field's QA seed: one digit off the first
/// field's seed, so the pair mismatches.
pub(crate) fn qa_code_repeat(args: &Args) -> String {
    if args.lock_create_mismatch { "2469".to_owned() } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::{live_create_error, validate_new_code, CodeError};

    #[test]
    fn an_empty_create_form_is_too_short_not_ok() {
        assert_eq!(validate_new_code("", ""), Err(CodeError::TooShort));
    }

    #[test]
    fn a_short_code_fails_before_the_match_is_checked() {
        assert_eq!(validate_new_code("abc", "abc"), Err(CodeError::TooShort));
        assert_eq!(validate_new_code("abc", "abcd"), Err(CodeError::TooShort));
    }

    #[test]
    fn a_mismatched_repeat_is_a_mismatch() {
        assert_eq!(validate_new_code("abcd", "abce"), Err(CodeError::Mismatch));
        assert_eq!(validate_new_code("abcd", "abc"), Err(CodeError::Mismatch));
    }

    #[test]
    fn a_matching_code_at_the_minimum_validates() {
        assert_eq!(validate_new_code("abcd", "abcd"), Ok(()));
        assert_eq!(validate_new_code("a longer passphrase", "a longer passphrase"), Ok(()));
    }

    #[test]
    fn the_length_counts_characters_not_bytes() {
        assert_eq!(
            validate_new_code("\u{1f511}\u{1f511}\u{1f511}", "\u{1f511}\u{1f511}\u{1f511}"),
            Err(CodeError::TooShort)
        );
        assert_eq!(
            validate_new_code(
                "\u{1f511}\u{1f511}\u{1f511}\u{1f511}",
                "\u{1f511}\u{1f511}\u{1f511}\u{1f511}"
            ),
            Ok(())
        );
    }

    #[test]
    fn live_validation_stays_silent_on_untouched_fields() {
        assert_eq!(live_create_error("", ""), None);
        assert_eq!(live_create_error("abcd", ""), None);
        assert_eq!(live_create_error("abcd", "abcd"), None);
    }

    #[test]
    fn live_validation_speaks_about_what_was_typed() {
        assert_eq!(live_create_error("ab", ""), Some(CodeError::TooShort));
        assert_eq!(live_create_error("ab", "ab"), Some(CodeError::TooShort));
        assert_eq!(live_create_error("abcd", "ab"), Some(CodeError::Mismatch));
        assert_eq!(live_create_error("", "ab"), Some(CodeError::Mismatch));
    }
}

/// A destructive action parked for the house confirmation
/// modal. The surface that asked (a dock row, a kebab menu)
/// A choice a menu defers to a small dialog
/// of its own, the way the official client follows its Delete
/// and Pin rows with a choice sheet instead of a submenu: the
/// menu closes, the dialog names the options, and picking one
/// performs it. Stored in `App::menu_choice`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuChoice {
    /// A delete form applies to this message (mine, or a
    /// group admin on another member's message): the dialog
    /// offers each applicable form (Delete for everyone and
    /// Delete for me, or the single one that applies), and it
    /// is the message deletion's only confirmation step, the
    /// native shape. The
    /// chat is bound at open time: a pick only dispatches
    /// while that chat is still the selected one, so a
    /// chat switch behind the dialog (the next/previous
    /// chat shortcuts stay live) can never aim the delete
    /// at another chat's JID with this message's id.
    DeleteForms { msg_id: u64, chat_id: u64, everyone: bool, for_me: bool },
    /// Pin this message: the dialog offers the three durations
    /// the wire carries (24 hours, 7 days, 30 days). The
    /// intent is fixed to pinning, and the chat is bound the
    /// same way as the delete choice.
    PinDuration { msg_id: u64, chat_id: u64 },
    /// Mute this chat: the dialog offers the three durations
    /// the wire carries (8 hours, 1 week, always), performed
    /// by `apply_mute_for`. The chat id is the roster id, not
    /// a per-chat message id, so a pick applies to the named
    /// chat even if the selection moved while the dialog was
    /// parked.
    MuteDuration { chat_id: u64 },
    /// Pick one row of this list message: the dialog names
    /// the message's sections and rows (read back from the
    /// message at draw time), and picking a row answers the
    /// message with it. Opened from the bubble's opener row,
    /// not from the context menu; the chat binds the same
    /// way as the other choices.
    ListPick { msg_id: u64, chat_id: u64 },
}

/// stores one of these in `App::ui_confirm`; the modal names
/// the target and only its confirm button performs the action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UiConfirm {
    /// Remove one member from a group (live participant op).
    /// The group name rides along because the native title
    /// names both: "Remove {name} from {group}?".
    RemoveMember { chat_id: u64, address: String, name: String, group: String },
    /// Remove a group's profile picture (design standard
    /// section 23): destructive in effect (the picture is gone
    /// for every member), so it confirms like the other
    /// destructive actions before the command is sent.
    RemoveGroupPhoto { chat_id: u64, name: String },
    /// Leave a group; confirming closes the info dock, as the
    /// chat is archived by the leave itself.
    LeaveGroup { chat_id: u64, name: String },
    /// Move a privacy category away from `contact_blacklist`:
    /// the value names an exception list configured on the
    /// phone, and replacing it discards the association with
    /// that list, which this client cannot restore. Confirming
    /// performs the change the pick asked for: the picked
    /// audience when `target` names one (the radio picker
    /// path), or the cycle when it is `None`.
    ReplaceExceptionList { category: String, label: String, target: Option<String> },
    /// Clear a chat's messages (design standard section 24):
    /// every message in the chat goes, on every device. The
    /// modal carries the keep-starred choice the wire supports;
    /// the checkbox state lives in
    /// [`ZapApp::clear_keep_starred`].
    ClearChat { chat_id: u64, name: String },
    /// Delete a chat (design standard section 24): the chat and
    /// its messages go, on every device. Nothing about it is
    /// recoverable from this client.
    DeleteChat { chat_id: u64, name: String },
    /// Remove a saved contact (the contact info dock's
    /// danger row, shown only for a saved contact): the
    /// saved entry leaves the contact list on every device;
    /// the chat and its messages stay, so it confirms like
    /// the other destructive actions.
    RemoveContact { chat_id: u64, name: String },
    /// Unfollow a channel (design standard section 24): the
    /// channel leaves the roster and its updates stop arriving;
    /// following again needs the invite link, so it confirms
    /// like the other destructive actions.
    UnfollowChannel { chat_id: u64, name: String },
    /// Transfer a channel's ownership: the channel leaves
    /// this account's ownership for good (the account stays
    /// on as an admin), so it confirms like the other
    /// destructive actions. Carries the target's address as
    /// typed; the backend resolves it.
    TransferChannelOwnership { chat_id: u64, user_jid: String, name: String },
    /// Demote one of a channel's admins to follower: their
    /// posting and management rights go at once, so it
    /// confirms like the other destructive actions.
    DemoteChannelAdmin { chat_id: u64, user_jid: String, name: String },
    /// Remove a channel's picture (the group picture
    /// removal's counterpart): the picture is gone for every
    /// follower, so it confirms first.
    RemoveChannelPicture { chat_id: u64, name: String },
    /// Cancel one of my events: every member sees
    /// the event as canceled, and this client cannot un-cancel
    /// it, so it confirms like the other destructive actions.
    /// Carries the event's chat, message and name.
    CancelEvent { chat_id: u64, msg_id: u64, name: String },
    /// Unlink a group from its community: the group survives as
    /// a standalone group, but the community tie is cut for
    /// every member, so it confirms like the other destructive
    /// actions. Carries the community's announcement chat id
    /// (the parent) and the group's chat id.
    UnlinkCommunityGroup { parent_id: u64, group_id: u64, name: String },
    /// Remove a member from a community entirely: the parent
    /// group and every linked subgroup lose them at once, so it
    /// confirms like the other destructive actions.
    RemoveCommunityMember { parent_id: u64, address: String, name: String, group: String },
    /// Deactivate a community: the community and its
    /// announcement group go away for every member; subgroups
    /// survive as ordinary groups. Nothing about it is
    /// recoverable from this client.
    DeactivateCommunity { parent_id: u64, name: String },
    /// Report a message as spam (design standard section 24):
    /// the report goes to WhatsApp with the message's identity;
    /// confirming sends it. The chat and message are named so
    /// the outcome notice can say what was reported.
    ReportSpam { chat_id: u64, msg_id: u64, name: String },
    /// Report a group message to the group's admins (row
    /// 65): the admins receive the message for review; the
    /// group is named in the modal. Confirming sends the
    /// report; the outcome arrives as MessageReportedToAdmins
    /// or ReportToAdminsFailed.
    ReportToAdmins { chat_id: u64, msg_id: u64, name: String },
    /// Delete a local sticker pack (design standard
    /// section 24): the pack's folder is removed from disk,
    /// which no undo in this client can reverse, so it
    /// confirms like the other destructive actions; the
    /// deletion's result is reported, never swallowed.
    DeleteStickerPack { dir: std::path::PathBuf, name: String },
    /// Delete one of my own status updates (design standard
    /// section 24): the revoke fans out to the status's whole
    /// audience and cannot be undone, so it confirms like the
    /// other destructive actions. The status is named by its
    /// protocol ID; the modal's body is generic because a
    /// status has no title.
    DeleteStatus { message_id: String },
    /// Log out: unlink this device from the account. Confirming
    /// sends the backend's disconnect command; the local chats
    /// stay in the archive on this computer.
    LogOut,
    /// Delete a synced label: the label and every chat and
    /// message association go, on every device, and this
    /// client cannot restore them, so it confirms like the
    /// other destructive actions.
    DeleteLabel { label_id: String, name: String },
    /// Start fresh after an unlock failure: the databases and
    /// the key file are set aside into a backup folder and a
    /// normal live start runs from zero. Destructive in effect
    /// (the set-aside data cannot be opened without its missing
    /// key), so it is confirmed like the other destructive
    /// actions, never run from the panel button directly.
    StartFresh,
}

/// What one frame of the confirmation modal may do with the
/// keyboard, decided by [`ConfirmFocusGuard::observe`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ConfirmFocusFrame {
    /// True only on the first frame of an opening: that frame
    /// gives the safe (Cancel) action the initial focus.
    pub(crate) focus_cancel: bool,
    /// True only on frames after the first frame of the same
    /// opening: only then may Enter confirm.
    pub(crate) enter_allowed: bool,
}

/// The confirmation modal's first-frame guard, keyed to the
/// parked confirm itself instead of a bare armed flag.
///
/// A bare bool reset when the dialog closes goes stale
/// whenever the close is never drawn: with Motion off the
/// phase machine returns `None` instantly for a closed
/// dialog, so a reset placed after that early return never
/// runs, and a direct swap of one parked confirm for another
/// has no closing frame at all. Keying the guard to the
/// confirm value fixes both: a frame whose confirm differs
/// from the one the guard last saw (including a reopen of the
/// same value after a `None` frame reset the guard) is a new
/// opening, so it focuses Cancel and forbids Enter; only a
/// frame that repeats the exact confirm the guard already
/// saw may let Enter confirm. Observing `None` resets the
/// guard, and the caller observes every frame before any
/// phase early return, so no motion setting can skip it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ConfirmFocusGuard {
    seen: Option<UiConfirm>,
}

impl ConfirmFocusGuard {
    /// Records one drawn frame's parked confirm (or its
    /// absence) and says what that frame may do.
    pub(crate) fn observe(&mut self, current: Option<&UiConfirm>) -> ConfirmFocusFrame {
        let Some(confirm) = current else {
            self.seen = None;
            return ConfirmFocusFrame { focus_cancel: false, enter_allowed: false };
        };
        if self.seen.as_ref() == Some(confirm) {
            ConfirmFocusFrame { focus_cancel: false, enter_allowed: true }
        } else {
            self.seen = Some(confirm.clone());
            ConfirmFocusFrame { focus_cancel: true, enter_allowed: false }
        }
    }
}

impl UiConfirm {
    /// Whether the native treatment paints this confirmation's
    /// confirm button in the danger (red) treatment. Native
    /// reserves red for the actions that delete, remove, clear,
    /// leave, unfollow, cancel or deactivate something the user
    /// has: the message, chat, member, picture, label, pack,
    /// status or community goes away. The eight remaining
    /// variants confirm with the accent primary instead,
    /// because nothing is destroyed by the act itself: a
    /// privacy list is replaced, a report is sent, a channel
    /// ownership transfer or admin demote changes roles, a
    /// group is unlinked (it keeps its members and messages),
    /// a log out ends only this linked session, and a start
    /// fresh sets the old data aside in a backup folder rather
    /// than deleting it. The renderer reads this flag so the
    /// classification lives with the variant, not at a call
    /// site.
    pub(crate) fn is_destructive(&self) -> bool {
        !matches!(
            self,
            UiConfirm::ReplaceExceptionList { .. }
                | UiConfirm::TransferChannelOwnership { .. }
                | UiConfirm::DemoteChannelAdmin { .. }
                | UiConfirm::UnlinkCommunityGroup { .. }
                | UiConfirm::ReportSpam { .. }
                | UiConfirm::ReportToAdmins { .. }
                | UiConfirm::LogOut
                | UiConfirm::StartFresh
        )
    }
}

#[cfg(test)]
mod confirm_tests {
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
            UiConfirm::DeleteStickerPack { dir: std::path::PathBuf::from("p"), name: s("n") },
            UiConfirm::DeleteStatus { message_id: s("m") },
            UiConfirm::LogOut,
            UiConfirm::DeleteLabel { label_id: s("l"), name: s("n") },
            UiConfirm::StartFresh,
        ]
    }

    #[test]
    fn destructive_classification_covers_all_22_variants() {
        let all = all_variants();
        assert_eq!(all.len(), 22, "the UiConfirm family has 22 variants");
        let accent: Vec<&UiConfirm> = all.iter().filter(|c| !c.is_destructive()).collect();
        assert_eq!(accent.len(), 8, "exactly the eight non-destructive variants take the accent");
        let destructive: Vec<&UiConfirm> = all.iter().filter(|c| c.is_destructive()).collect();
        assert_eq!(destructive.len(), 14);
    }

    #[test]
    fn destructive_classification_names_the_accent_eight() {
        let all = all_variants();
        let accent_names: Vec<String> = all
            .iter()
            .filter(|c| !c.is_destructive())
            .map(|c| format!("{c:?}").split([' ', '{']).next().unwrap_or("").to_owned())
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
        let first = guard.observe(Some(&a));
        assert!(first.focus_cancel, "the opening frame focuses Cancel");
        assert!(!first.enter_allowed, "Enter cannot confirm on the first frame");
        let second = guard.observe(Some(&a));
        assert!(!second.focus_cancel, "Cancel is focused exactly once per opening");
        assert!(second.enter_allowed, "Enter confirms from the second frame on");
        let third = guard.observe(Some(&a));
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
        guard.observe(Some(&a));
        guard.observe(Some(&a));
        let closed = guard.observe(None);
        assert!(!closed.focus_cancel && !closed.enter_allowed);
        let reopened = guard.observe(Some(&a));
        assert!(reopened.focus_cancel, "a reopened dialog focuses Cancel again");
        assert!(!reopened.enter_allowed, "a reopened dialog forbids first-frame Enter");
    }

    #[test]
    fn confirm_guard_rearms_on_a_direct_swap() {
        let mut guard = ConfirmFocusGuard::default();
        let a = UiConfirm::LogOut;
        let b = UiConfirm::StartFresh;
        guard.observe(Some(&a));
        assert!(guard.observe(Some(&a)).enter_allowed);
        let swapped = guard.observe(Some(&b));
        assert!(swapped.focus_cancel, "a swapped-in dialog focuses Cancel");
        assert!(!swapped.enter_allowed, "a swapped-in dialog forbids first-frame Enter");
        assert!(guard.observe(Some(&b)).enter_allowed);
    }

    #[test]
    fn confirm_guard_stays_disarmed_while_closed() {
        let mut guard = ConfirmFocusGuard::default();
        for _ in 0..3 {
            let frame = guard.observe(None);
            assert!(!frame.focus_cancel && !frame.enter_allowed);
        }
    }

    #[test]
    fn deletes_removes_and_leaves_are_destructive() {
        for c in all_variants() {
            let name = format!("{c:?}");
            let verb = name.split([' ', '{']).next().unwrap_or("");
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
}

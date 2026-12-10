//! Confirmation-modal text (title, body, confirm label) for
//! the confirmations rich_ui's modal draw resolves before
//! its own match: the channel family (the ported feature's
//! four kinds plus unfollow) and the two chat kinds. Split
//! out of rich_ui's modal draw so the frozen draw function
//! stays under its size fence. Returns None for every other
//! confirmation kind.

use crate::state::UiConfirm;

/// The (title, body, confirm label) for one of the
/// pre-resolved confirmations, or None when the
/// confirmation belongs to another family.
pub(super) fn pre_confirm_text(confirm: &UiConfirm) -> Option<(String, String, String)> {
    match confirm {
        UiConfirm::ClearChat { .. } => Some((
            crate::i18n::t("chat.clear_title"),
            String::new(),
            crate::i18n::t("chat.clear_confirm"),
        )),
        UiConfirm::DeleteChat { name, .. } => Some((
            crate::i18n::tf("chat.delete_title", "name", name),
            String::new(),
            crate::i18n::t("common.delete"),
        )),
        UiConfirm::UnfollowChannel { name, .. } => Some((
            crate::i18n::tf("channels.unfollow_title", "name", name),
            String::new(),
            crate::i18n::t("channels.unfollow_confirm"),
        )),
        UiConfirm::TransferChannelOwnership { name, .. } => Some((
            crate::i18n::tf("channels.transfer_title", "name", name),
            String::new(),
            crate::i18n::t("channels.transfer_confirm"),
        )),
        UiConfirm::DemoteChannelAdmin { name, .. } => Some((
            crate::i18n::tf("channels.demote_title", "name", name),
            String::new(),
            crate::i18n::t("channels.demote_confirm"),
        )),
        UiConfirm::RemoveChannelPicture { .. } => Some((
            crate::i18n::t("channels.remove_picture_title"),
            String::new(),
            crate::i18n::t("common.remove"),
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::pre_confirm_text;
    use crate::state::UiConfirm;

    /// The ownership transfer is the dock's most
    /// destructive action: its confirmation names the
    /// recipient, like the demote confirmation does,
    /// instead of asking about an unnamed transfer.
    #[test]
    fn transfer_confirmation_names_the_recipient() {
        let confirm = UiConfirm::TransferChannelOwnership {
            chat_id: 1,
            user_jid: "15551234567@s.whatsapp.net".to_owned(),
            name: "15551234567@s.whatsapp.net".to_owned(),
        };
        let (title, _, _) = pre_confirm_text(&confirm).expect("the transfer text resolves");
        assert!(
            title.contains("15551234567@s.whatsapp.net"),
            "the title names the recipient: {title}"
        );
    }
}

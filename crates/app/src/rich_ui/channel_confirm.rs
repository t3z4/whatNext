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
        UiConfirm::TransferChannelOwnership { .. } => Some((
            crate::i18n::t("channels.transfer_title"),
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

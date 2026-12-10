//! Chat profile screens: the standard WhatsApp info layout for
//! contacts, groups, channels and communities, plus an AI profile in the style
//! of Meta AI's. Opened from the conversation header (avatar or
//! title) or the header menu; the surface is a panel docked to
//! the right of the conversation (Telegram-style), and
//! [`crate::state::App::draw_profile_dock`] picks a [`ProfileKind`] and renders
//! the matching body into it.
//!
//! Layout language: a large centered avatar, the name with its
//! badges, a status line, then flat sections of full-width rows
//! separated by hairlines. The AI variant swaps the rows for a capability
//! description and suggestion chips, the way Meta AI presents
//! itself. Only actions that do something real in the app are
//! wired; the dock's audio action rides the real call path
//! (there is no video action, because video calling is not
//! built).

use core::model::{Chat, ChatKind, Community};

pub(crate) mod business;
#[cfg(test)]
mod business_tests;
mod channel_dock;
mod community;
mod contact;
mod disappearing;
pub(crate) mod dock;
pub(crate) mod gallery;
pub(crate) mod group_permissions;
pub(crate) mod identity;
pub(crate) mod members;
mod members_panel;
mod my_profile;
pub(crate) mod own_business;
mod own_business_hours;
mod panel;
pub(crate) mod remove_contact;
mod subpages;

pub use my_profile::{
    draw_my_profile_body, my_profile_sync_photo, paint_my_avatar_disc, prepare_profile_jpeg,
    AccountProfile, MyProfileIntents, MyProfileMode, MyProfileRows, MyProfileState, SavePhase,
};

/// Which profile layout a chat gets. The signed-in user's own
/// profile is not a variant here: it has no chat to classify, and
/// its editor is a separate panel with its own state and intents
/// ([`draw_my_profile_body`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProfileKind {
    /// A one-to-one contact.
    User,
    /// A group chat.
    Group,
    /// A channel (newsletter).
    Channel,
    /// A community: the announcement chat of a known community
    /// gets the community info layout, not the group one
    /// . The announcement chat IS the community's own
    /// chat, so its info surface describes the community.
    Community,
    /// An AI contact: Meta AI.
    Ai,
}

/// Classifies a chat for the profile screen. A chat flagged
/// `meta_ai` gets the AI layout regardless of its stored kind.
/// A group chat that is a known community's announcement chat
/// gets the community layout: its info surface describes the
/// community (name, description, announcement group, member
/// groups), not the chat as an ordinary group. Any other group
/// chat, including a community's member groups, stays Group.
#[must_use]
pub(crate) fn profile_kind(chat: &Chat, communities: &[Community]) -> ProfileKind {
    if chat.meta_ai {
        ProfileKind::Ai
    } else if chat.kind == ChatKind::Group
        && communities.iter().any(|c| c.announcement_chat_id == chat.id)
    {
        ProfileKind::Community
    } else {
        match chat.kind {
            ChatKind::Dm => ProfileKind::User,
            ChatKind::Group => ProfileKind::Group,
            ChatKind::Channel => ProfileKind::Channel,
        }
    }
}

/// Clicks collected while a profile body renders. Bodies are free
/// functions without `App` access; the shell applies the intents
/// after the panel draws, the same flag pattern the rest of the
/// panel uses.
#[derive(Debug, Default)]
pub(crate) struct ProfileIntents {
    /// Close the panel.
    pub close: bool,
    /// Toggle block on the contact (user variant danger rows).
    pub toggle_block: bool,
    /// Remove the saved contact (user variant danger row,
    /// only painted for a saved contact): parks the removal
    /// confirmation.
    pub remove_contact: bool,
    /// Report the contact (user variant danger rows): opens the
    /// spam-report confirmation for the chat's latest incoming
    /// message, the same flow the message menu's Report uses.
    pub report: bool,
    /// Focus the chat-list search (user variant Search action).
    pub focus_search: bool,
    /// An AI suggestion chip was clicked: put this text in the
    /// composer draft.
    pub suggestion: Option<String>,
    /// An audio/video action was clicked: whatNext has no calls
    /// surface yet, so the shell answers with a notice.
    pub start_call: bool,
    /// A "Media, links and docs" row was clicked: open the
    /// gallery on this section (section 25).
    pub gallery: Option<crate::state::GallerySection>,
    /// A disappearing-messages duration was picked (user and
    /// group variants): seconds, `0` for off.
    pub ephemeral_pick: Option<u32>,
    /// The Disappearing messages row was clicked: swap the
    /// dock body to the disappearing-messages panel, the
    /// native surface for this choice (the same panel the
    /// conversation header menu opens).
    pub open_disappearing: bool,
    /// The Encryption row was clicked: swap the dock body to
    /// the verify-security-code panel.
    pub open_verify: bool,
    /// The Starred messages row was clicked: swap the dock
    /// body to this chat's starred-messages page.
    pub open_starred: bool,
    /// The favorites row was clicked: flip the chat's favorite
    /// state through the same path the chat-list menu uses.
    pub toggle_favorite: bool,
    /// The Add to list row was clicked (user variant): open
    /// the label checklist for this chat, the same picker the
    /// chat row menu's Labels entry opens.
    pub open_labels: bool,
    /// A common-group row was clicked (user variant): open
    /// that group chat, the way the community sibling rows do.
    pub open_chat: Option<u64>,
    /// The Chat lock row was clicked: swap the dock body to
    /// the chat lock page. (The page's own switch flips the
    /// lock state through this same intent.)
    pub open_chat_lock: bool,
    /// A group management row was clicked: drill the dock
    /// body to that management page ("settings", "invite",
    /// "reported" or "requests").
    pub open_group_page: Option<&'static str>,
    /// The Notification settings row was clicked (group
    /// variant): swap the dock body to the notifications
    /// page. (The page's own switch flips the mute state
    /// through `toggle_mute`.)
    pub open_notifications: bool,
    /// The chat lock page's switch was flipped: flip the
    /// chat's lock state through the lock entry point (which
    /// runs the create-code prompt first when no code exists).
    pub toggle_lock: bool,
    /// The mute toggle row was flipped (business contact
    /// variant): the shell routes it through the same
    /// apply_chat_action path as every other mute control.
    pub toggle_mute: bool,
    /// The Clear chat row was clicked: park the clear
    /// confirmation for this chat.
    pub clear_chat: bool,
    /// The Delete chat row was clicked (contact variant):
    /// park the delete confirmation for this chat.
    pub delete_chat: bool,
    /// The Exit group row was clicked (group variant): park
    /// the leave confirmation for this chat.
    pub exit_group: bool,
}

/// What one member kebab menu asked for. The menu only records
/// the pick; the dock applies it after the menu has closed, so
/// no action ever runs inside the popup that requested it.
enum MemberAction {
    /// Open the member's DM chat (only offered when one exists).
    Message(u64),
    /// Promote or demote the member at this address.
    Op(String, backend::ParticipantOp),
    /// Remove the member at this address (parks a confirmation).
    Remove(String, String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::model::{demo_announcement_chat, demo_chats, demo_communities};

    #[test]
    fn profile_kind_community_for_the_announcement_chat() {
        let communities = demo_communities();
        assert_eq!(
            profile_kind(&demo_announcement_chat(), &communities),
            ProfileKind::Community,
            "the announcement chat is the community's own chat"
        );
    }

    #[test]
    fn profile_kind_group_for_a_member_group() {
        let communities = demo_communities();
        let member = demo_chats().into_iter().find(|c| c.id == 1).expect("demo group 1");
        assert_eq!(profile_kind(&member, &communities), ProfileKind::Group);
    }

    #[test]
    fn profile_kind_group_when_no_community_is_known() {
        assert_eq!(
            profile_kind(&demo_announcement_chat(), &[]),
            ProfileKind::Group,
            "without a matching community the announcement chat is just a group"
        );
    }

    #[test]
    fn profile_kind_user_and_channel_are_unchanged() {
        let communities = demo_communities();
        let chats = demo_chats();
        let dm = chats.iter().find(|c| c.id == 13).expect("demo DM 13");
        let channel = chats.iter().find(|c| c.id == 5).expect("demo channel 5");
        assert_eq!(profile_kind(dm, &communities), ProfileKind::User);
        assert_eq!(profile_kind(channel, &communities), ProfileKind::Channel);
    }
}

//! The message context menu's row set, pure: which rows
//! stand, in which order, for one message in one chat.
//! The order and gating copy the egui menu
//! (`crates/app/src/rich_ui/menus.rs` `draw_context_menu`)
//! row for row, which itself copies the native menu: the
//! quick-reaction strip paints above these rows, then
//! Reply, React, Copy text, Edit, Forward, Star, Pin
//! message, Report, Report to admins, Download, and the
//! Delete form last. Report to admins is the one row the
//! egui menu does not carry; it stands in the Report
//! position the group surface already shipped. Message
//! info is the one egui row not carried: no receipts
//! surface stands behind it in this shell yet, and a row
//! that opens nothing would be a fake door.
//!
//! The shell paints these rows and runs the picks; this
//! module only decides, so the menu order per context is
//! testable without a window.

use crate::model::{Message, MessageKind, Sender};

/// One pickable row of the message menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageMenuRow {
    Reply,
    React,
    CopyText,
    Edit,
    Forward,
    Star,
    Unstar,
    Pin,
    Unpin,
    Report,
    ReportToAdmins,
    Download,
    /// One Delete row opening the forms dialog with both
    /// forms (mine, or an admin deleting a member's).
    Delete,
    /// The single-form row a received message carries;
    /// the dialog behind it names only this form.
    DeleteForMe,
    /// The single-form row a channel's own post carries.
    DeleteForEveryone,
}

impl MessageMenuRow {
    /// The i18n key the row's label resolves through.
    #[must_use]
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Reply => "menu.reply",
            Self::React => "menu.react",
            Self::CopyText => "menu.copy_text",
            Self::Edit => "common.edit",
            Self::Forward => "menu.forward",
            Self::Star => "menu.star",
            Self::Unstar => "menu.unstar",
            Self::Pin => "menu.pin_message",
            Self::Unpin => "menu.unpin_message",
            Self::Report => "menu.report",
            Self::ReportToAdmins => "menu.report_to_admins",
            Self::Download => "menu.save_to_device",
            Self::Delete => "common.delete",
            Self::DeleteForMe => "menu.delete_for_me",
            Self::DeleteForEveryone => "menu.delete_for_everyone",
        }
    }

    /// Destructive ink: the delete forms and Report, the
    /// egui danger rows.
    #[must_use]
    pub fn danger(self) -> bool {
        matches!(self, Self::Report | Self::Delete | Self::DeleteForMe | Self::DeleteForEveryone)
    }
}

/// The chat facts the menu gating reads beside the
/// message itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MessageMenuContext {
    /// The open chat is a channel: the subset menu the
    /// channel contract backs (react, copy, own edit,
    /// download, own delete for everyone).
    pub in_channel: bool,
    /// A live session stands behind the shell: Report
    /// and Download are live-only rows in egui, never
    /// offered in demo where nothing could settle them.
    pub live: bool,
    /// My account is an admin of this group, so another
    /// member's message can be deleted for everyone.
    /// Unknown never offers it.
    pub admin_can_delete: bool,
    /// The group allows member reports to its admins.
    pub admin_reports_allowed: bool,
    /// The message is inside the native edit window and
    /// settled, the shell's `can_edit` verdict.
    pub editable: bool,
}

/// The rows for one message, top to bottom, the egui
/// draw order. A deleted tombstone keeps only the rows
/// that still mean something on it (react and the delete
/// forms leave with the content: the native tombstone
/// menu offers neither, and quoting, copying or
/// forwarding a placeholder would relay nothing).
#[must_use]
pub fn message_menu_rows(message: &Message, context: MessageMenuContext) -> Vec<MessageMenuRow> {
    let mine = message.sender == Sender::Me;
    let is_text = message.kind == MessageKind::Text;
    let is_media = matches!(
        message.kind,
        MessageKind::Image | MessageKind::Video | MessageKind::Voice | MessageKind::Document
    );
    let mut rows = Vec::new();
    if message.deleted {
        // The tombstone: delete-for-me clears it locally;
        // an admin may still clear a member's tombstone
        // for everyone. Nothing else stands.
        if !context.in_channel {
            if context.admin_can_delete && !mine {
                rows.push(MessageMenuRow::Delete);
            } else {
                rows.push(MessageMenuRow::DeleteForMe);
            }
        }
        return rows;
    }
    if !context.in_channel {
        rows.push(MessageMenuRow::Reply);
    }
    rows.push(MessageMenuRow::React);
    if is_text {
        rows.push(MessageMenuRow::CopyText);
    }
    if mine && is_text && context.editable {
        rows.push(MessageMenuRow::Edit);
    }
    // View-once media is viewed once, in place: no
    // Forward row ever stands on it.
    if !message.view_once && !context.in_channel {
        rows.push(MessageMenuRow::Forward);
    }
    if !context.in_channel {
        rows.push(if message.starred { MessageMenuRow::Unstar } else { MessageMenuRow::Star });
        rows.push(if message.pinned { MessageMenuRow::Unpin } else { MessageMenuRow::Pin });
    }
    if !mine && !context.in_channel && context.live {
        rows.push(MessageMenuRow::Report);
    }
    if !mine && !context.in_channel && context.admin_reports_allowed {
        rows.push(MessageMenuRow::ReportToAdmins);
    }
    if is_media && !message.view_once && context.live {
        rows.push(MessageMenuRow::Download);
    }
    let can_delete_everyone = mine || context.admin_can_delete;
    let can_delete_for_me = !context.in_channel;
    if can_delete_everyone && can_delete_for_me {
        rows.push(MessageMenuRow::Delete);
    } else if can_delete_everyone {
        rows.push(MessageMenuRow::DeleteForEveryone);
    } else if can_delete_for_me {
        rows.push(MessageMenuRow::DeleteForMe);
    }
    rows
}

/// The delete forms the follow-up dialog stacks for one
/// message, in dialog order: everyone first, then for
/// me, the egui alert. Empty when neither form stands
/// (a channel post that is not mine).
#[must_use]
pub fn delete_forms(message: &Message, context: MessageMenuContext) -> (bool, bool) {
    let mine = message.sender == Sender::Me;
    (mine || context.admin_can_delete, !context.in_channel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ChatId, MessageId, MessageStatus};

    fn message(mine: bool, kind: MessageKind) -> Message {
        Message {
            id: MessageId(1),
            chat_id: ChatId(1),
            sender: if mine { Sender::Me } else { Sender::Other("Alya".to_owned()) },
            kind,
            body: "hello".to_owned(),
            sent_at: 0,
            status: MessageStatus::Read,
            starred: false,
            pinned: false,
            deleted: false,
            reply_to: None,
            quoted_sender: None,
            quoted_body: None,
            reactions: Vec::new(),
            my_reaction: None,
            media_bytes: None,
            view_once: false,
            view_once_opened: false,
            edited: false,
            voice_secs: 0,
            voice_waveform: None,
            voice_played: false,
            video_secs: 0,
            gif_playback: false,
            video_source: None,
            video_fetch: crate::model::StatusMediaFetch::Ready,
        }
    }

    #[test]
    fn received_text_rows_match_the_egui_menu() {
        // The egui test's exact row list for a received
        // text message in demo (Report is live-only).
        let rows = message_menu_rows(&message(false, MessageKind::Text), Default::default());
        assert_eq!(
            rows,
            [
                MessageMenuRow::Reply,
                MessageMenuRow::React,
                MessageMenuRow::CopyText,
                MessageMenuRow::Forward,
                MessageMenuRow::Star,
                MessageMenuRow::Pin,
                MessageMenuRow::DeleteForMe,
            ]
        );
    }

    #[test]
    fn own_text_rows_carry_edit_and_one_delete() {
        let context = MessageMenuContext { editable: true, ..Default::default() };
        let rows = message_menu_rows(&message(true, MessageKind::Text), context);
        assert_eq!(
            rows,
            [
                MessageMenuRow::Reply,
                MessageMenuRow::React,
                MessageMenuRow::CopyText,
                MessageMenuRow::Edit,
                MessageMenuRow::Forward,
                MessageMenuRow::Star,
                MessageMenuRow::Pin,
                MessageMenuRow::Delete,
            ]
        );
        // Outside the edit window the Edit row leaves.
        let rows = message_menu_rows(&message(true, MessageKind::Text), Default::default());
        assert!(!rows.contains(&MessageMenuRow::Edit));
    }

    #[test]
    fn live_received_media_carries_report_and_download() {
        let context = MessageMenuContext { live: true, ..Default::default() };
        let rows = message_menu_rows(&message(false, MessageKind::Image), context);
        assert_eq!(
            rows,
            [
                MessageMenuRow::Reply,
                MessageMenuRow::React,
                MessageMenuRow::Forward,
                MessageMenuRow::Star,
                MessageMenuRow::Pin,
                MessageMenuRow::Report,
                MessageMenuRow::Download,
                MessageMenuRow::DeleteForMe,
            ]
        );
    }

    #[test]
    fn view_once_never_forwards_or_downloads() {
        let context = MessageMenuContext { live: true, ..Default::default() };
        let mut sealed = message(false, MessageKind::Image);
        sealed.view_once = true;
        let rows = message_menu_rows(&sealed, context);
        assert!(!rows.contains(&MessageMenuRow::Forward));
        assert!(!rows.contains(&MessageMenuRow::Download));
        assert!(rows.contains(&MessageMenuRow::Reply), "reply stands, sealed-safe");
    }

    #[test]
    fn channel_rows_are_the_channel_subset() {
        let context = MessageMenuContext {
            in_channel: true,
            live: true,
            editable: true,
            ..Default::default()
        };
        assert_eq!(
            message_menu_rows(&message(true, MessageKind::Text), context),
            [
                MessageMenuRow::React,
                MessageMenuRow::CopyText,
                MessageMenuRow::Edit,
                MessageMenuRow::DeleteForEveryone,
            ]
        );
        assert_eq!(
            message_menu_rows(&message(false, MessageKind::Text), context),
            [MessageMenuRow::React, MessageMenuRow::CopyText]
        );
    }

    #[test]
    fn group_admin_and_report_rows_gate_on_role() {
        let context = MessageMenuContext {
            live: true,
            admin_can_delete: true,
            admin_reports_allowed: true,
            ..Default::default()
        };
        let rows = message_menu_rows(&message(false, MessageKind::Text), context);
        assert!(rows.contains(&MessageMenuRow::Report));
        assert!(rows.contains(&MessageMenuRow::ReportToAdmins));
        assert_eq!(rows.last(), Some(&MessageMenuRow::Delete), "admin delete opens both forms");
        assert_eq!(delete_forms(&message(false, MessageKind::Text), context), (true, true));
        // Without the role the same message is for-me only.
        let rows = message_menu_rows(&message(false, MessageKind::Text), Default::default());
        assert_eq!(rows.last(), Some(&MessageMenuRow::DeleteForMe));
    }

    #[test]
    fn starred_and_pinned_rows_flip() {
        let mut message = message(false, MessageKind::Text);
        message.starred = true;
        message.pinned = true;
        let rows = message_menu_rows(&message, Default::default());
        assert!(rows.contains(&MessageMenuRow::Unstar));
        assert!(rows.contains(&MessageMenuRow::Unpin));
    }

    #[test]
    fn tombstone_keeps_only_delete_forms() {
        let mut message = message(false, MessageKind::Text);
        message.deleted = true;
        assert_eq!(message_menu_rows(&message, Default::default()), [MessageMenuRow::DeleteForMe]);
        let admin = MessageMenuContext { admin_can_delete: true, ..Default::default() };
        assert_eq!(message_menu_rows(&message, admin), [MessageMenuRow::Delete]);
    }
}

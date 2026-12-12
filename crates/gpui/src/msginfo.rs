//! Message info and message multi-select, pure: the
//! receipt sections one message's history supports, the
//! delivery fallback when it supports none, and the
//! standing selection the header menu's Select messages
//! mode carries. The rules copy the egui surfaces
//! (`crates/app/src/rich_ui/menus.rs`
//! `derive_info_sections`, `crates/app/src/conversation/
//! message_select.rs`) whole, so the shell only paints
//! and dispatches.

use std::collections::{BTreeMap, HashSet, VecDeque};

use crate::model::{
    ChatId, ChatKind, Message, MessageId, MessageKind, MessageReceipt, MessageStatus, ReceiptKind,
};

/// One per-person row of a message-info section: who,
/// and the receipt's wall minute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoPersonRow {
    pub label: String,
    pub at_minutes: i64,
}

/// The message-info sections derived from one message's
/// receipt history. A person row is built only from a
/// receipt entry that carries an actor identity: in a
/// group that is the entry's actor label; in a direct
/// chat an actor-less entry can only name the chat's one
/// other person, so it takes the peer label the caller
/// passes. Actor-less group entries and every Sent entry
/// carry no per-person identity the data supports, so
/// they stay in `status` as aggregate lines. A person
/// who read (or played) a message is not also listed as
/// merely delivered to.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct MessageInfoSections {
    pub read_by: Vec<InfoPersonRow>,
    pub delivered_to: Vec<InfoPersonRow>,
    pub played_by: Vec<InfoPersonRow>,
    pub status: Vec<(ReceiptKind, i64)>,
}

impl MessageInfoSections {
    /// Whether any section stands; with none, the panel
    /// owes the delivery fallback instead.
    #[must_use]
    pub fn any(&self) -> bool {
        !self.read_by.is_empty()
            || !self.delivered_to.is_empty()
            || !self.played_by.is_empty()
            || !self.status.is_empty()
    }
}

fn info_push(rows: &mut Vec<InfoPersonRow>, label: String, at_minutes: i64) {
    if let Some(row) = rows.iter_mut().find(|row| row.label == label) {
        row.at_minutes = at_minutes;
    } else {
        rows.push(InfoPersonRow { label, at_minutes });
    }
}

/// Derive the sections from one message's receipts, the
/// egui `derive_info_sections` rule: the peer fallback
/// names the chat's one other person, which only a
/// direct chat has, so a channel's actor-less receipts
/// are never labelled with the channel's own title and a
/// broadcast's never with the list's.
#[must_use]
pub fn derive_info_sections(
    entries: &[MessageReceipt],
    kind: ChatKind,
    peer_label: Option<&str>,
) -> MessageInfoSections {
    let mut out = MessageInfoSections::default();
    for entry in entries {
        let person: Option<String> = match &entry.actor {
            Some(actor) => Some(actor.clone()),
            None if kind == ChatKind::Direct => peer_label.map(str::to_owned),
            None => None,
        };
        match (entry.kind, person) {
            (ReceiptKind::Read | ReceiptKind::ReadSelf, Some(label)) => {
                info_push(&mut out.read_by, label, entry.at_minutes);
            }
            (ReceiptKind::Played | ReceiptKind::PlayedSelf, Some(label)) => {
                info_push(&mut out.played_by, label, entry.at_minutes);
            }
            (ReceiptKind::Delivered, Some(label)) => {
                info_push(&mut out.delivered_to, label, entry.at_minutes);
            }
            (kind, _) => out.status.push((kind, entry.at_minutes)),
        }
    }
    let settled: Vec<String> =
        out.read_by.iter().chain(out.played_by.iter()).map(|row| row.label.clone()).collect();
    out.delivered_to.retain(|row| !settled.contains(&row.label));
    out
}

/// The delivery state the panel falls back to when no
/// receipt section stands: the message's own rung as one
/// status row, the egui fallback. Every outgoing rung
/// names itself; there is no unknown rung in this model,
/// so the fallback always stands.
#[must_use]
pub fn fallback_status(status: MessageStatus) -> &'static str {
    match status {
        MessageStatus::Failed => "menu.status_failed",
        MessageStatus::Sending => "menu.status_sending",
        MessageStatus::Sent => "menu.status_sent",
        MessageStatus::Delivered => "menu.status_delivered",
        MessageStatus::Read => "menu.status_read",
    }
}

/// The receipt log's bounds, the egui caps: at most 32
/// entries per message and 4,096 message histories,
/// oldest histories dropping first. Clearing wholesale
/// at the cap would silently empty every history at
/// once.
pub const RECEIPT_ENTRIES_CAP: usize = 32;
pub const RECEIPT_LOG_CAP: usize = 4_096;

/// File one receipt into a bounded log keyed by message,
/// pruning by first-insertion order. Keys already
/// forgotten leave a stale slot in the order queue; the
/// prune skips them.
pub fn push_receipt(
    log: &mut BTreeMap<MessageId, Vec<MessageReceipt>>,
    order: &mut VecDeque<MessageId>,
    id: MessageId,
    receipt: MessageReceipt,
) {
    if !log.contains_key(&id) {
        order.push_back(id);
    }
    let entries = log.entry(id).or_default();
    entries.push(receipt);
    if entries.len() > RECEIPT_ENTRIES_CAP {
        entries.drain(..entries.len() - RECEIPT_ENTRIES_CAP);
    }
    while log.len() > RECEIPT_LOG_CAP {
        let Some(oldest) = order.pop_front() else { break };
        log.remove(&oldest);
    }
}

/// Forget one message's receipt history whole, log and
/// order queue together, the egui mirror rule: a
/// message that leaves the mirror takes its history
/// with it, so a recycled id never inherits receipts
/// that were never its own.
pub fn forget_receipt(
    log: &mut BTreeMap<MessageId, Vec<MessageReceipt>>,
    order: &mut VecDeque<MessageId>,
    id: MessageId,
) {
    log.remove(&id);
    order.retain(|held| *held != id);
}

/// The Message info card width for a window width: the
/// egui dialog's 272 pt content preference yields to a
/// narrow window by `dialog_content_width_for` (the
/// frame padding and both edge margins come off
/// first, no floor), and the card adds this shell's
/// own 16 pt padding on both sides back.
#[must_use]
pub fn message_info_card_width(window_width: f32) -> f32 {
    272.0_f32.min((window_width - 80.0).max(0.0)) + 32.0
}

/// The Message info scroll cap for a window height:
/// the egui 300 pt preference yields so the header and
/// mini bubble stay on screen, `min(300, height - 180)`
/// floored at zero.
#[must_use]
pub fn message_info_scroll_max_height(window_height: f32) -> f32 {
    300.0_f32.min((window_height - 180.0).max(0.0))
}

/// The standing multi-selection: its chat, the picked
/// message ids, and whether the bulk delete stands
/// armed (the first click arms, the second fires, the
/// house confirmation for a destructive bulk action
/// with no modal of its own). Transient UI state: it
/// never outlives the chat it was made in, and any pick
/// change disarms the delete, so an armed confirm never
/// fires over a different set than the one it named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageSelection {
    pub chat_id: ChatId,
    selected: HashSet<MessageId>,
    pub delete_armed: bool,
}

impl MessageSelection {
    #[must_use]
    pub fn new(chat_id: ChatId) -> Self {
        Self { chat_id, selected: HashSet::new(), delete_armed: false }
    }

    #[must_use]
    pub fn count(&self) -> usize {
        self.selected.len()
    }

    #[must_use]
    pub fn contains(&self, id: MessageId) -> bool {
        self.selected.contains(&id)
    }

    /// The picked ids, unordered; bulk actions walk the
    /// conversation for order, never this set.
    pub fn selected(&self) -> &HashSet<MessageId> {
        &self.selected
    }

    pub fn toggle(&mut self, id: MessageId) {
        if !self.selected.remove(&id) {
            self.selected.insert(id);
        }
        self.delete_armed = false;
    }

    /// Drop picks whose messages left the conversation,
    /// so the bar's count never names a message it
    /// cannot act on. A pruned set disarms the delete.
    pub fn retain_present(&mut self, present: &HashSet<MessageId>) {
        let before = self.selected.len();
        self.selected.retain(|id| present.contains(id));
        if self.selected.len() != before {
            self.delete_armed = false;
        }
    }
}

/// The text one message contributes to a bulk copy: a
/// text message's body, a photo or video caption, a
/// document's file name, the core `visible_text` rule.
/// A view-once caption is part of its sealed payload and
/// a deleted message's body is gone with its content,
/// so both contribute nothing.
#[must_use]
pub fn visible_text(message: &Message) -> &str {
    if message.deleted || message.view_once {
        return "";
    }
    match message.kind {
        MessageKind::Text | MessageKind::Image | MessageKind::Video | MessageKind::Document => {
            &message.body
        }
        MessageKind::Voice
        | MessageKind::Location
        | MessageKind::Contact
        | MessageKind::Unsupported
        | MessageKind::Poll
        | MessageKind::Event
        | MessageKind::Order
        | MessageKind::Notice => "",
    }
}

/// The text a bulk copy puts on the clipboard: the
/// selected messages' visible text in conversation
/// order, one per line. Empty selections copy nothing.
#[must_use]
pub fn selected_copy_text(messages: &[&Message], selection: &MessageSelection) -> String {
    messages
        .iter()
        .filter(|message| selection.contains(message.id))
        .map(|message| visible_text(message))
        .filter(|text| !text.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The ids a bulk star applies to, conversation order:
/// the unstarred selected messages through the message
/// menu's own toggle, so an already starred message
/// keeps its star and the bulk action never unstars by
/// accident.
#[must_use]
pub fn selected_star_ids(messages: &[&Message], selection: &MessageSelection) -> Vec<MessageId> {
    messages
        .iter()
        .filter(|message| selection.contains(message.id) && !message.starred)
        .map(|message| message.id)
        .collect()
}

/// The ids a bulk delete-for-me applies to,
/// conversation order.
#[must_use]
pub fn selected_delete_ids(messages: &[&Message], selection: &MessageSelection) -> Vec<MessageId> {
    messages
        .iter()
        .filter(|message| selection.contains(message.id))
        .map(|message| message.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Sender;

    fn receipt(kind: ReceiptKind, at: i64, actor: Option<&str>) -> MessageReceipt {
        MessageReceipt { kind, at_minutes: at, actor: actor.map(str::to_owned) }
    }

    fn message(id: u64, body: &str) -> Message {
        Message {
            id: MessageId(id),
            chat_id: ChatId(1),
            sender: Sender::Me,
            kind: MessageKind::Text,
            body: body.to_owned(),
            sent_at: 0,
            status: MessageStatus::Read,
            starred: false,
            pinned: false,
            forwarded: false,
            forwarding_score: 0,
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
            poll: None,
            contact: None,
            event: None,
            order: None,
            link_preview: None,
            notice: None,
            display_body: None,
            mention_spans: Vec::new(),
            document_name: None,
            document_size_bytes: 0,
            document_page_count: None,
        }
    }

    #[test]
    fn sections_derive_from_the_actors_the_receipts_carry() {
        // Named actors in a group head their own rows;
        // Sent and actor-less entries stay aggregate, and
        // a reader leaves the delivered list.
        let entries = vec![
            receipt(ReceiptKind::Sent, 10, None),
            receipt(ReceiptKind::Delivered, 11, Some("Alya")),
            receipt(ReceiptKind::Delivered, 11, Some("Bimo")),
            receipt(ReceiptKind::Read, 12, Some("Alya")),
            receipt(ReceiptKind::Delivered, 13, None),
        ];
        let sections = derive_info_sections(&entries, ChatKind::Group, Some("Studio"));
        assert_eq!(sections.read_by, [InfoPersonRow { label: "Alya".to_owned(), at_minutes: 12 }]);
        assert_eq!(
            sections.delivered_to,
            [InfoPersonRow { label: "Bimo".to_owned(), at_minutes: 11 }]
        );
        assert_eq!(sections.status, [(ReceiptKind::Sent, 10), (ReceiptKind::Delivered, 13)]);
        assert!(sections.any());
    }

    #[test]
    fn actorless_dm_receipts_name_the_peer_and_played_settles() {
        let entries =
            vec![receipt(ReceiptKind::Delivered, 11, None), receipt(ReceiptKind::Played, 12, None)];
        let sections = derive_info_sections(&entries, ChatKind::Direct, Some("Alya"));
        assert_eq!(
            sections.played_by,
            [InfoPersonRow { label: "Alya".to_owned(), at_minutes: 12 }]
        );
        assert!(sections.delivered_to.is_empty(), "played settles delivered");
        // A repeated receipt updates the row's time in
        // place instead of doubling the person.
        let entries =
            vec![receipt(ReceiptKind::Read, 12, None), receipt(ReceiptKind::Read, 14, None)];
        let sections = derive_info_sections(&entries, ChatKind::Direct, Some("Alya"));
        assert_eq!(sections.read_by.len(), 1);
        assert_eq!(sections.read_by[0].at_minutes, 14);
    }

    #[test]
    fn channel_receipts_never_take_the_channel_title() {
        let entries =
            vec![receipt(ReceiptKind::Delivered, 11, None), receipt(ReceiptKind::Read, 12, None)];
        for kind in [ChatKind::Channel, ChatKind::Broadcast] {
            let sections = derive_info_sections(&entries, kind, Some("Announcements"));
            assert!(sections.read_by.is_empty() && sections.delivered_to.is_empty());
            assert_eq!(sections.status.len(), 2, "actor-less stays aggregate");
        }
        // No receipts at all: no section, fallback owed.
        assert!(!derive_info_sections(&[], ChatKind::Direct, Some("Alya")).any());
    }

    #[test]
    fn fallback_names_every_rung() {
        assert_eq!(fallback_status(MessageStatus::Sending), "menu.status_sending");
        assert_eq!(fallback_status(MessageStatus::Sent), "menu.status_sent");
        assert_eq!(fallback_status(MessageStatus::Delivered), "menu.status_delivered");
        assert_eq!(fallback_status(MessageStatus::Read), "menu.status_read");
        assert_eq!(fallback_status(MessageStatus::Failed), "menu.status_failed");
    }

    #[test]
    fn receipt_log_keeps_the_newest_entries_and_histories() {
        let mut log = BTreeMap::new();
        let mut order = VecDeque::new();
        for at in 0..40 {
            push_receipt(
                &mut log,
                &mut order,
                MessageId(1),
                receipt(ReceiptKind::Delivered, at, None),
            );
        }
        let entries = &log[&MessageId(1)];
        assert_eq!(entries.len(), RECEIPT_ENTRIES_CAP);
        assert_eq!(entries.first().map(|entry| entry.at_minutes), Some(8));
        assert_eq!(entries.last().map(|entry| entry.at_minutes), Some(39));
        // The history cap drops the oldest, never all.
        let mut log = BTreeMap::new();
        let mut order = VecDeque::new();
        for id in 0..(RECEIPT_LOG_CAP as u64 + 4) {
            push_receipt(&mut log, &mut order, MessageId(id), receipt(ReceiptKind::Read, 1, None));
        }
        assert_eq!(log.len(), RECEIPT_LOG_CAP);
        assert!(!log.contains_key(&MessageId(0)));
        assert!(log.contains_key(&MessageId(RECEIPT_LOG_CAP as u64 + 3)));
    }

    #[test]
    fn forgotten_receipts_leave_log_and_order_together() {
        let mut log = BTreeMap::new();
        let mut order = VecDeque::new();
        for id in [1, 2, 3] {
            push_receipt(&mut log, &mut order, MessageId(id), receipt(ReceiptKind::Read, 1, None));
        }
        forget_receipt(&mut log, &mut order, MessageId(2));
        assert!(!log.contains_key(&MessageId(2)));
        assert_eq!(order, VecDeque::from([MessageId(1), MessageId(3)]));
        // Forgetting a message with no history is a
        // no-op, and a later receipt files fresh.
        forget_receipt(&mut log, &mut order, MessageId(9));
        push_receipt(&mut log, &mut order, MessageId(2), receipt(ReceiptKind::Sent, 2, None));
        assert_eq!(log[&MessageId(2)].len(), 1);
        assert_eq!(order.back(), Some(&MessageId(2)));
    }

    #[test]
    fn message_info_geometry_yields_on_small_windows() {
        // Desktop: the 272 content preference inside
        // the card padding, the full 300 scroll cap.
        assert_eq!(message_info_card_width(1440.0), 304.0);
        assert_eq!(message_info_scroll_max_height(900.0), 300.0);
        // Narrow and short: content and scroll yield by
        // the egui formulas, with no floor pushing the
        // card past the edge.
        assert_eq!(message_info_card_width(320.0), 272.0);
        assert_eq!(message_info_card_width(240.0), 192.0);
        assert_eq!(message_info_card_width(60.0), 32.0);
        assert_eq!(message_info_scroll_max_height(400.0), 220.0);
        assert_eq!(message_info_scroll_max_height(180.0), 0.0);
        assert_eq!(message_info_scroll_max_height(120.0), 0.0);
    }

    #[test]
    fn bulk_copy_keeps_order_and_redacts_sealed_and_deleted() {
        let first = message(1, "first");
        let mut sealed = message(2, "sealed caption");
        sealed.kind = MessageKind::Image;
        sealed.view_once = true;
        let mut gone = message(3, "deleted body");
        gone.deleted = true;
        let mut photo = message(4, "the caption");
        photo.kind = MessageKind::Image;
        let messages = vec![&first, &sealed, &gone, &photo];
        let mut selection = MessageSelection::new(ChatId(1));
        for id in [4, 2, 1, 3] {
            selection.toggle(MessageId(id));
        }
        assert_eq!(selected_copy_text(&messages, &selection), "first\nthe caption");
        let empty = MessageSelection::new(ChatId(1));
        assert_eq!(selected_copy_text(&messages, &empty), "");
    }

    #[test]
    fn bulk_star_skips_starred_and_delete_keeps_order() {
        let mut starred = message(1, "already");
        starred.starred = true;
        let plain = message(2, "plain");
        let other = message(3, "other");
        let messages = vec![&starred, &plain, &other];
        let mut selection = MessageSelection::new(ChatId(1));
        selection.toggle(MessageId(2));
        selection.toggle(MessageId(1));
        assert_eq!(selected_star_ids(&messages, &selection), [MessageId(2)]);
        assert_eq!(selected_delete_ids(&messages, &selection), [MessageId(1), MessageId(2)]);
    }

    #[test]
    fn pick_changes_and_prunes_disarm_the_delete() {
        let mut selection = MessageSelection::new(ChatId(1));
        selection.toggle(MessageId(1));
        selection.delete_armed = true;
        selection.toggle(MessageId(2));
        assert!(!selection.delete_armed, "a new pick disarms");
        selection.delete_armed = true;
        selection.retain_present(&HashSet::from([MessageId(1), MessageId(2)]));
        assert!(selection.delete_armed, "no prune, arm stands");
        selection.retain_present(&HashSet::from([MessageId(1)]));
        assert!(!selection.delete_armed, "a pruned pick disarms");
        assert_eq!(selection.count(), 1);
    }
}

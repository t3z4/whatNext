//! The chat-row context menu and chat multi-select, pure:
//! which rows stand, in which order, for one chat, and what
//! a standing selection asks for in bulk. The order and
//! gating copy the egui shell row for row
//! (`crates/app/src/chatlist/row_menu.rs`, which copies the
//! native menu the owner measured: Archive, Mute with its
//! duration flyout or Unmute, Pin, Mark unread or read,
//! Favorite, Add to list or Change list, Block on direct
//! chats only, Clear, Delete) and the selection bar copies
//! `crates/app/src/chatlist/select.rs` (entered from the
//! header kebab's Select chats row only, never from the row
//! menu; bulk archive, mute always, mark read and a
//! two-click delete).
//!
//! The shell paints these rows and runs the picks through
//! the backend port; this module only decides, so the menu
//! order per chat state and the bulk plan per selection are
//! testable without a window.

use std::collections::HashSet;

use crate::icons::Icon;
use crate::model::{Chat, ChatId, ChatKind};

/// The mute durations the flyout offers, in native order:
/// 8 hours, 1 week, always. The wire end each choice
/// carries is the egui `apply_mute_for` arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MuteChoice {
    Hours8,
    Week,
    Always,
}

impl MuteChoice {
    /// Every choice in flyout order.
    pub const ALL: [Self; 3] = [Self::Hours8, Self::Week, Self::Always];

    /// The i18n key the flyout row resolves through.
    #[must_use]
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Hours8 => "conversation.mute_8_hours",
            Self::Week => "conversation.mute_1_week",
            Self::Always => "conversation.mute_always",
        }
    }

    /// The mute end in unix seconds for a choice made at
    /// `now_secs`; `None` is the indefinite mute. A timed
    /// end is what the wire `MuteUntil` carries in
    /// milliseconds.
    #[must_use]
    pub fn until_secs(self, now_secs: i64) -> Option<i64> {
        match self {
            Self::Hours8 => Some(now_secs + 8 * 3_600),
            Self::Week => Some(now_secs + 7 * 86_400),
            Self::Always => None,
        }
    }
}

/// One pickable row of the chat-row menu. The target state
/// rides the row as it stood at open, so a pick never
/// re-reads a roster that moved underneath the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowMenuRow {
    SetArchived(bool),
    /// Opens the duration flyout beside the menu; the
    /// shell swaps the standing menu for the flyout rows.
    Mute,
    Unmute,
    SetPinned(bool),
    MarkUnread,
    MarkRead,
    SetFavorite(bool),
    /// Opens the label checklist for the chat.
    List,
    /// Block or unblock, direct chats only, no confirm:
    /// the flip is the feedback, the egui rule.
    ToggleBlock,
    ClearChat,
    DeleteChat,
}

impl RowMenuRow {
    /// The i18n key the row's label resolves through.
    #[must_use]
    pub fn label_key(self, has_list: bool, blocked: bool) -> &'static str {
        match self {
            Self::SetArchived(true) => "chats.archive_chat",
            Self::SetArchived(false) => "chats.unarchive_chat",
            Self::Mute => "chats.mute_chat",
            Self::Unmute => "chats.unmute_chat",
            Self::SetPinned(true) => "conversation.pin",
            Self::SetPinned(false) => "conversation.unpin",
            Self::MarkUnread => "conversation.mark_unread",
            Self::MarkRead => "chats.mark_read",
            Self::SetFavorite(true) => "profile.add_favorite",
            Self::SetFavorite(false) => "profile.remove_favorite",
            Self::List => {
                if has_list {
                    "lists.change_list"
                } else {
                    "lists.add_to_list"
                }
            }
            Self::ToggleBlock => {
                if blocked {
                    "common.unblock"
                } else {
                    "conversation.safety_block"
                }
            }
            Self::ClearChat => "chat.clear_menu",
            Self::DeleteChat => "chat.delete_menu",
        }
    }

    /// The row's icon-gutter glyph, the egui menu's set.
    #[must_use]
    pub fn icon(self) -> Icon {
        match self {
            Self::SetArchived(_) => Icon::Archive,
            Self::Mute => Icon::BellOff,
            Self::Unmute => Icon::Bell,
            Self::SetPinned(_) => Icon::Pin,
            Self::MarkUnread | Self::MarkRead => Icon::Chat,
            Self::SetFavorite(_) => Icon::Heart,
            Self::List => Icon::ListBulleted,
            Self::ToggleBlock => Icon::Block,
            Self::ClearChat | Self::DeleteChat => Icon::Delete,
        }
    }

    /// Destructive tail rows wear the danger ink.
    #[must_use]
    pub fn danger(self) -> bool {
        matches!(self, Self::ToggleBlock | Self::ClearChat | Self::DeleteChat)
    }

    /// Rows that open a flyout beside the menu and carry
    /// the trailing chevron.
    #[must_use]
    pub fn submenu(self) -> bool {
        matches!(self, Self::Mute | Self::List)
    }
}

/// The rows one chat's menu carries, in native order. A
/// group, channel or broadcast chat carries no Block row,
/// exactly the egui gating (direct chats only).
#[must_use]
pub fn row_menu_rows(chat: &Chat) -> Vec<RowMenuRow> {
    let mut rows = vec![
        RowMenuRow::SetArchived(!chat.archived),
        if chat.muted { RowMenuRow::Unmute } else { RowMenuRow::Mute },
        RowMenuRow::SetPinned(!chat.pinned),
        if chat.unread_count == 0 { RowMenuRow::MarkUnread } else { RowMenuRow::MarkRead },
        RowMenuRow::SetFavorite(!chat.favorite),
        RowMenuRow::List,
    ];
    if chat.kind == ChatKind::Direct {
        rows.push(RowMenuRow::ToggleBlock);
    }
    rows.push(RowMenuRow::ClearChat);
    rows.push(RowMenuRow::DeleteChat);
    rows
}

/// The menu's widest box (the measured native cap) and the
/// narrowest it may hug to, the egui row-menu metrics.
pub const ROW_MENU_MAX_W: f32 = 244.0;
/// The hug floor, so a short-label locale still reads as a
/// menu, not a sliver.
pub const ROW_MENU_MIN_W: f32 = 184.0;
/// The mute flyout's measured width.
pub const MUTE_FLYOUT_W: f32 = 216.0;

/// The menu width hugging its longest label: the 52 pt
/// label inset plus the label plus the chevron slot,
/// clamped to the measured floor and cap. The label width
/// is estimated at the context row's type step because the
/// shell has no text measure at menu-open time; the clamp
/// keeps the estimate inside the native box either way.
#[must_use]
pub fn row_menu_width(longest_label_chars: usize) -> f32 {
    (52.0 + longest_label_chars as f32 * 7.2 + 36.0).clamp(ROW_MENU_MIN_W, ROW_MENU_MAX_W)
}

/// Where the menu goes: its top-left at the anchor,
/// shifted back inside the window when the box would spill
/// past the right edge and opened upward from the anchor
/// when it would spill below, the egui placement rule.
#[must_use]
pub fn row_menu_origin(anchor: (f32, f32), size: (f32, f32), viewport: (f32, f32)) -> (f32, f32) {
    let mut pos = anchor;
    if pos.0 + size.0 > viewport.0 - 4.0 {
        pos.0 = (viewport.0 - 4.0 - size.0).max(4.0);
    }
    if pos.1 + size.1 > viewport.1 - 4.0 {
        pos.1 = (anchor.1 - size.1).max(4.0);
    }
    pos
}

/// Where the mute flyout stands beside the menu: right
/// when it fits, left otherwise, aligned to the Mute row
/// (the second row) and clamped inside the window.
#[must_use]
pub fn mute_flyout_origin(
    menu_origin: (f32, f32),
    menu_width: f32,
    flyout_height: f32,
    viewport: (f32, f32),
) -> (f32, f32) {
    let x = if menu_origin.0 + menu_width + 4.0 + MUTE_FLYOUT_W <= viewport.0 - 4.0 {
        menu_origin.0 + menu_width + 4.0
    } else {
        (menu_origin.0 - 4.0 - MUTE_FLYOUT_W).max(4.0)
    };
    let y = (menu_origin.1 + 9.0 + 41.0).min(viewport.1 - 4.0 - flyout_height).max(4.0);
    (x, y)
}

/// The standing Select chats mode: the picked chats and
/// the delete arm. Transient UI state; it never outlives
/// the list it was made in, and the arm belongs to one
/// standing selection, cleared on enter and leave so a
/// delete armed in an earlier selection can never fire
/// unconfirmed on the next one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChatSelection {
    picked: HashSet<ChatId>,
    delete_armed: bool,
}

impl ChatSelection {
    /// A fresh mode with nothing picked and delete unarmed.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Toggle one chat in or out of the selection.
    pub fn toggle(&mut self, id: ChatId) {
        if !self.picked.remove(&id) {
            self.picked.insert(id);
        }
        if self.picked.is_empty() {
            // An emptied selection disarms delete: re-picking
            // is a new decision and earns its own
            // confirmation click.
            self.delete_armed = false;
        }
    }

    /// Whether one chat stands picked.
    #[must_use]
    pub fn contains(&self, id: ChatId) -> bool {
        self.picked.contains(&id)
    }

    /// How many chats stand picked.
    #[must_use]
    pub fn count(&self) -> usize {
        self.picked.len()
    }

    /// Whether the delete button stands armed for its
    /// confirming second click.
    #[must_use]
    pub fn delete_armed(&self) -> bool {
        self.delete_armed && !self.picked.is_empty()
    }

    /// Arm delete for the confirming click.
    pub fn arm_delete(&mut self) {
        if !self.picked.is_empty() {
            self.delete_armed = true;
        }
    }

    /// Narrow the selection to the chats the list
    /// currently shows, so the count never names a chat
    /// the bar cannot act on. Returns whether anything
    /// left.
    pub fn retain_visible(&mut self, visible: &[ChatId]) -> bool {
        let before = self.picked.len();
        self.picked.retain(|id| visible.contains(id));
        if self.picked.is_empty() {
            self.delete_armed = false;
        }
        self.picked.len() != before
    }

    /// The picked chats in roster order, so bulk commands
    /// leave in the order the user read the list in.
    #[must_use]
    pub fn picked_in_roster_order(&self, roster: &[Chat]) -> Vec<ChatId> {
        roster.iter().filter(|chat| self.picked.contains(&chat.id)).map(|chat| chat.id).collect()
    }
}

/// One bulk action the selection bar offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkAction {
    Archive,
    Mute,
    MarkRead,
    Delete,
}

/// What one bulk pick dispatches: the chats it touches in
/// roster order and, for archive, the target state. The
/// egui rules: archive flips to unarchive only when every
/// picked chat already stands archived; mute touches the
/// unmuted picked chats for good and leaves a standing
/// mute's end alone; mark read touches the picked chats
/// that carry unread; delete touches every picked chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkPlan {
    pub action: BulkAction,
    pub ids: Vec<ChatId>,
    pub archive_target: bool,
}

/// Whether every picked chat already stands archived, the
/// one toggle the Archived panel needs; the bar's archive
/// label says unarchive then.
#[must_use]
pub fn selection_all_archived(selection: &ChatSelection, roster: &[Chat]) -> bool {
    selection.count() > 0
        && roster.iter().filter(|chat| selection.contains(chat.id)).all(|chat| chat.archived)
}

/// The bar's archive label key for the standing selection.
#[must_use]
pub fn archive_label_key(all_archived: bool) -> &'static str {
    if all_archived {
        "chats.unarchive_selected"
    } else {
        "chats.archive_selected"
    }
}

/// Plan one bulk pick against the roster as it stands.
#[must_use]
pub fn bulk_plan(action: BulkAction, selection: &ChatSelection, roster: &[Chat]) -> BulkPlan {
    let picked: Vec<&Chat> = roster.iter().filter(|chat| selection.contains(chat.id)).collect();
    let archive_target = picked.iter().any(|chat| !chat.archived);
    let ids = match action {
        BulkAction::Archive | BulkAction::Delete => picked.iter().map(|chat| chat.id).collect(),
        BulkAction::Mute => picked.iter().filter(|chat| !chat.muted).map(|chat| chat.id).collect(),
        BulkAction::MarkRead => {
            picked.iter().filter(|chat| chat.unread_count > 0).map(|chat| chat.id).collect()
        }
    };
    BulkPlan { action, ids, archive_target }
}

/// Where keyboard focus lands in the visible row list:
/// the egui list walk (Down from no focus enters at the
/// first row, every step clamps at the ends, Home and End
/// jump, Page keys step a viewport of rows).
#[must_use]
pub fn focus_target(
    current: Option<usize>,
    len: usize,
    delta: isize,
    page: usize,
) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let last = len - 1;
    Some(match current {
        None if delta > 0 => 0,
        None => return None,
        Some(index) => {
            let step = if delta.abs() > 1 { delta.signum() * page.max(1) as isize } else { delta };
            (index as isize + step).clamp(0, last as isize) as usize
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::DemoModel;

    fn demo_chat(id: u32) -> Chat {
        DemoModel::demo().chat(ChatId(id)).expect("demo chat").clone()
    }

    #[test]
    fn direct_menu_carries_the_nine_native_rows_in_order() {
        let chat = demo_chat(1);
        assert_eq!(chat.kind, ChatKind::Direct);
        let rows = row_menu_rows(&chat);
        assert_eq!(rows.len(), 9);
        assert_eq!(rows[0], RowMenuRow::SetArchived(true));
        assert_eq!(rows[3], RowMenuRow::MarkRead);
        assert_eq!(rows[6], RowMenuRow::ToggleBlock);
        assert_eq!(rows[7], RowMenuRow::ClearChat);
        assert_eq!(rows[8], RowMenuRow::DeleteChat);
        assert!(rows[1].submenu() && rows[5].submenu());
        assert!(rows[6].danger() && rows[7].danger() && rows[8].danger());
        assert!(!rows[0].danger());
    }

    #[test]
    fn group_menu_carries_no_block_row() {
        let group = demo_chat(2);
        assert_eq!(group.kind, ChatKind::Group);
        let rows = row_menu_rows(&group);
        assert_eq!(rows.len(), 8);
        assert!(!rows.contains(&RowMenuRow::ToggleBlock));
    }

    #[test]
    fn row_labels_flip_with_the_standing_state() {
        let mut chat = demo_chat(1);
        chat.archived = true;
        chat.muted = true;
        chat.pinned = true;
        chat.unread_count = 0;
        chat.favorite = true;
        let rows = row_menu_rows(&chat);
        assert_eq!(rows[0].label_key(false, false), "chats.unarchive_chat");
        assert_eq!(rows[1], RowMenuRow::Unmute);
        assert_eq!(rows[1].label_key(false, false), "chats.unmute_chat");
        assert_eq!(rows[2].label_key(false, false), "conversation.unpin");
        assert_eq!(rows[3], RowMenuRow::MarkUnread);
        assert_eq!(rows[4].label_key(false, false), "profile.remove_favorite");
        assert_eq!(rows[5].label_key(false, false), "lists.add_to_list");
        assert_eq!(rows[5].label_key(true, false), "lists.change_list");
        assert_eq!(rows[6].label_key(false, false), "conversation.safety_block");
        assert_eq!(rows[6].label_key(false, true), "common.unblock");
    }

    #[test]
    fn mute_choices_carry_the_egui_wire_ends() {
        assert_eq!(MuteChoice::Hours8.until_secs(1_000), Some(1_000 + 28_800));
        assert_eq!(MuteChoice::Week.until_secs(1_000), Some(1_000 + 604_800));
        assert_eq!(MuteChoice::Always.until_secs(1_000), None);
        assert_eq!(MuteChoice::ALL.len(), 3);
    }

    #[test]
    fn menu_origin_keeps_the_box_on_screen() {
        let viewport = (1440.0, 900.0);
        let size = (ROW_MENU_MAX_W, 387.0);
        assert_eq!(row_menu_origin((100.0, 100.0), size, viewport), (100.0, 100.0));
        let pos = row_menu_origin((1400.0, 850.0), size, viewport);
        assert_eq!(pos.0, 1440.0 - 4.0 - ROW_MENU_MAX_W);
        assert_eq!(pos.1, 850.0 - 387.0);
        assert_eq!(row_menu_width(0), ROW_MENU_MIN_W);
        assert_eq!(row_menu_width(100), ROW_MENU_MAX_W);
        let fly = mute_flyout_origin((100.0, 100.0), 200.0, 141.0, viewport);
        assert_eq!(fly, (304.0, 150.0));
        let fly = mute_flyout_origin((1200.0, 100.0), 200.0, 141.0, viewport);
        assert_eq!(fly.0, 1200.0 - 4.0 - MUTE_FLYOUT_W);
    }

    #[test]
    fn selection_toggles_prunes_and_disarms() {
        let mut selection = ChatSelection::new();
        selection.toggle(ChatId(7));
        selection.toggle(ChatId(9));
        assert_eq!(selection.count(), 2);
        selection.arm_delete();
        assert!(selection.delete_armed());
        assert!(selection.retain_visible(&[ChatId(9), ChatId(11)]));
        assert_eq!(selection.count(), 1);
        assert!(selection.delete_armed());
        selection.toggle(ChatId(9));
        assert_eq!(selection.count(), 0);
        assert!(!selection.delete_armed());
        selection.arm_delete();
        assert!(!selection.delete_armed(), "an empty selection never arms");
    }

    #[test]
    fn focus_walk_enters_clamps_and_pages() {
        assert_eq!(focus_target(None, 5, 1, 3), Some(0));
        assert_eq!(focus_target(None, 5, -1, 3), None);
        assert_eq!(focus_target(Some(0), 5, -1, 3), Some(0));
        assert_eq!(focus_target(Some(4), 5, 1, 3), Some(4));
        assert_eq!(focus_target(Some(1), 5, 2, 3), Some(4));
        assert_eq!(focus_target(Some(4), 5, -2, 3), Some(1));
        assert_eq!(focus_target(Some(0), 0, 1, 3), None);
    }

    #[test]
    fn bulk_plans_follow_the_egui_rules() {
        let model = DemoModel::demo();
        let roster = model.chats().to_vec();
        let mut selection = ChatSelection::new();
        // Alya (unread, unmuted, unarchived) and Dimas
        // (archived) stand picked.
        selection.toggle(ChatId(1));
        selection.toggle(ChatId(6));
        let archive = bulk_plan(BulkAction::Archive, &selection, &roster);
        assert!(archive.archive_target, "one unarchived pick archives all");
        assert_eq!(archive.ids, vec![ChatId(1), ChatId(6)]);
        assert!(!selection_all_archived(&selection, &roster));
        assert_eq!(archive_label_key(false), "chats.archive_selected");
        let mut archived_only = ChatSelection::new();
        archived_only.toggle(ChatId(6));
        assert!(selection_all_archived(&archived_only, &roster));
        assert_eq!(archive_label_key(true), "chats.unarchive_selected");
        assert!(!bulk_plan(BulkAction::Archive, &archived_only, &roster).archive_target);
        let mute = bulk_plan(BulkAction::Mute, &selection, &roster);
        assert!(mute.ids.iter().all(|id| {
            roster.iter().find(|chat| chat.id == *id).is_some_and(|chat| !chat.muted)
        }));
        let read = bulk_plan(BulkAction::MarkRead, &selection, &roster);
        assert!(read.ids.contains(&ChatId(1)));
        assert!(read.ids.iter().all(|id| {
            roster.iter().find(|chat| chat.id == *id).is_some_and(|chat| chat.unread_count > 0)
        }));
        let delete = bulk_plan(BulkAction::Delete, &selection, &roster);
        assert_eq!(delete.ids.len(), 2);
    }
}

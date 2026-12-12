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
    /// the flip is the feedback, the egui rule. The
    /// target rides the row as painted, so a block state
    /// that moved under the open menu cannot turn the
    /// Block row into an unblock.
    SetBlocked(bool),
    ClearChat,
    DeleteChat,
}

impl RowMenuRow {
    /// The i18n key the row's label resolves through.
    #[must_use]
    pub fn label_key(self, has_list: bool) -> &'static str {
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
            Self::SetBlocked(true) => "conversation.safety_block",
            Self::SetBlocked(false) => "common.unblock",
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
            Self::SetBlocked(_) => Icon::Block,
            Self::ClearChat | Self::DeleteChat => Icon::Delete,
        }
    }

    /// Destructive tail rows wear the danger ink.
    #[must_use]
    pub fn danger(self) -> bool {
        matches!(self, Self::SetBlocked(_) | Self::ClearChat | Self::DeleteChat)
    }

    /// Rows that open a flyout beside the menu and carry
    /// the trailing chevron.
    #[must_use]
    pub fn submenu(self) -> bool {
        matches!(self, Self::Mute | Self::List)
    }
}

/// The rows one chat's menu carries, in native order. A
/// group or broadcast chat carries no Block row, exactly
/// the egui gating (direct chats only). A channel carries
/// no row menu at all: channels live in the Channels
/// list, never the chat list, the egui filter rule.
#[must_use]
pub fn row_menu_rows(chat: &Chat) -> Vec<RowMenuRow> {
    if chat.is_channel() {
        return Vec::new();
    }
    let mut rows = vec![
        RowMenuRow::SetArchived(!chat.archived),
        if chat.muted { RowMenuRow::Unmute } else { RowMenuRow::Mute },
        RowMenuRow::SetPinned(!chat.pinned),
        if chat.unread_count == 0 { RowMenuRow::MarkUnread } else { RowMenuRow::MarkRead },
        RowMenuRow::SetFavorite(!chat.favorite),
        RowMenuRow::List,
    ];
    if chat.kind == ChatKind::Direct {
        rows.push(RowMenuRow::SetBlocked(!chat.blocked));
    }
    rows.push(RowMenuRow::ClearChat);
    rows.push(RowMenuRow::DeleteChat);
    rows
}

/// Whether opening this chat must pass the locked-folder
/// gate first: a locked chat opens only while the folder
/// stands unlocked, whichever door named it (a list row,
/// a notification click, a search hit), the egui rule
/// that a locked chat is never opened around its gate.
#[must_use]
pub fn locked_gate_required(chat: &Chat, folder_unlocked: bool) -> bool {
    chat.locked && !folder_unlocked
}

/// The folder unlock that survives opening this chat:
/// it stands only for the locked chat it revealed.
/// Opening an ordinary chat leaves the locked context,
/// so the folder re-locks and the next locked open asks
/// for the code again, the egui rule that the unlock
/// lasts only while the locked surface is on screen.
#[must_use]
pub fn folder_unlock_after_open(chat: &Chat, folder_unlocked: bool) -> bool {
    chat.locked && folder_unlocked
}

/// Whether the row menu may open for this chat: never
/// for a channel, and for a locked chat only while the
/// folder stands unlocked, so clear, delete and mark
/// unread stay behind the same gate as the chat itself
/// even when a stale focus or hover names the row.
#[must_use]
pub fn row_menu_allowed(chat: &Chat, folder_unlocked: bool) -> bool {
    !chat.is_channel() && !locked_gate_required(chat, folder_unlocked)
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

/// The kebab menu's hug floor and cap, the egui popup
/// menu range (`MENU_MIN_W`..=`MENU_MAX_W` in ui-kit):
/// the menu is as wide as its longest row, never a fixed
/// slab, the caller's 220 pt only a legacy ceiling the
/// rows already cap under.
pub const KEBAB_MENU_MIN_W: f32 = 168.0;
/// The kebab hug cap; a longer label truncates instead
/// of widening the menu.
pub const KEBAB_MENU_MAX_W: f32 = 256.0;

/// The kebab width hugging its longest label: the 38 pt
/// label inset of a standard menu row plus the label at
/// the caption step plus the 16 pt right padding,
/// clamped to the egui popup range. The label width is
/// estimated per character because the shell has no text
/// measure at menu-open time, the row menu's rule.
#[must_use]
pub fn kebab_menu_width(longest_label_chars: usize) -> f32 {
    (38.0 + longest_label_chars as f32 * 6.2 + 16.0).clamp(KEBAB_MENU_MIN_W, KEBAB_MENU_MAX_W)
}

/// One row of the chat-list kebab. The native personal
/// rows stand first in native order (New group, Starred,
/// Labels for a known business account, Select chats,
/// separator, Log out), the egui `list_kebab_menu` set;
/// the shell rows this rewrite already carried stand
/// after them as the named deviation, Business tools
/// gated on the same known-business fact as Labels so a
/// business row never shows on a guess.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KebabRow {
    NewGroup,
    Starred,
    Labels,
    SelectChats,
    Separator,
    LogOut,
    BusinessTools,
    Media,
    Shortcuts,
    Settings,
    LinkedDevices,
    About,
}

impl KebabRow {
    /// The i18n key the row's label resolves through;
    /// empty for the separator.
    #[must_use]
    pub fn label_key(self) -> &'static str {
        match self {
            Self::NewGroup => "chats.new_group",
            Self::Starred => "profile.starred_messages",
            Self::Labels => "nav.labels",
            Self::SelectChats => "chats.select_chats",
            Self::Separator => "",
            Self::LogOut => "account.log_out",
            Self::BusinessTools => "business.tools",
            Self::Media => "profile.media",
            Self::Shortcuts => "settings.panel_shortcuts",
            Self::Settings => "nav.settings",
            Self::LinkedDevices => "connect.linked_devices",
            Self::About => "settings.about",
        }
    }

    /// The row's icon-gutter glyph: the egui kebab set
    /// for the native rows, the facade glyph for the
    /// shell rows beside them.
    #[must_use]
    pub fn icon(self) -> Icon {
        match self {
            Self::NewGroup => Icon::GroupAdd,
            Self::Starred => Icon::Star,
            Self::Labels => Icon::Label,
            Self::SelectChats => Icon::CheckCircle,
            Self::Separator => Icon::Check,
            Self::LogOut => Icon::LogOut,
            Self::BusinessTools => Icon::Storefront,
            Self::Media => Icon::Image,
            Self::Shortcuts => Icon::Keyboard,
            Self::Settings => Icon::Settings,
            Self::LinkedDevices => Icon::Link,
            Self::About => Icon::Info,
        }
    }
}

/// The kebab rows for the standing account. Labels and
/// Business tools stand only while the account is known
/// to be a business account, the egui gating.
#[must_use]
pub fn kebab_rows(is_business: bool) -> Vec<KebabRow> {
    let mut rows = vec![KebabRow::NewGroup, KebabRow::Starred];
    if is_business {
        rows.push(KebabRow::Labels);
    }
    rows.extend([
        KebabRow::SelectChats,
        KebabRow::Separator,
        KebabRow::LogOut,
        KebabRow::Separator,
    ]);
    if is_business {
        rows.push(KebabRow::BusinessTools);
    }
    rows.extend([
        KebabRow::Media,
        KebabRow::Shortcuts,
        KebabRow::Settings,
        KebabRow::LinkedDevices,
        KebabRow::About,
    ]);
    rows
}

/// The label checklist's painted height: the egui
/// `labels * 41 + 20` (200 for the empty state), capped
/// to the viewport less 16 so a long list scrolls inside
/// the surface instead of running off the window foot.
#[must_use]
pub fn checklist_height(label_count: usize, viewport_height: f32) -> f32 {
    let content = if label_count == 0 { 200.0 } else { label_count as f32 * 41.0 + 20.0 };
    content.min((viewport_height - 16.0).max(0.0))
}

/// Where the label checklist stands: clamped inside the
/// screen at the egui margins (right less 32, bottom
/// less 8, never past 8 from the top or left), not
/// flipped above the row like the row menu.
#[must_use]
pub fn checklist_origin(anchor: (f32, f32), size: (f32, f32), viewport: (f32, f32)) -> (f32, f32) {
    (
        anchor.0.min(viewport.0 - size.0 - 32.0).max(8.0),
        anchor.1.min(viewport.1 - size.1 - 8.0).max(8.0),
    )
}

/// How many rows one Page key steps: the list viewport's
/// own height in rows, between its painted top and the
/// foot it actually ends at (above the Portrait bottom
/// bar, not the window foot), so the header, search,
/// chip rows and bottom bar never inflate the step.
#[must_use]
pub fn page_rows(list_top: f32, list_bottom: f32, row_height: f32) -> usize {
    (((list_bottom - list_top).max(0.0)) / row_height).floor().max(1.0) as usize
}

/// The checklist rows' checked state read live from the
/// standing associations, in the open-time label order:
/// a toggle or a rollback repaint flips the check on the
/// row it names, the egui picker painting from
/// `active_ids` every frame, while the row order a pick
/// indexes into never moves under the open menu.
#[must_use]
pub fn checklist_checked(label_ids: &[String], labeled_ids: &HashSet<String>) -> Vec<bool> {
    label_ids.iter().map(|id| labeled_ids.contains(id)).collect()
}

/// The clear and delete dispatches still waiting on
/// their confirming or failure report, by chat: the busy
/// notice belongs to these and no others, so a report
/// for a chat this shell never dispatched (another
/// device's delete, a community deactivation) leaves it
/// standing, and a bulk delete keeps it up until the
/// last of its own reports lands, the egui
/// pending-clears and pending-deletes rule.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PendingBusy {
    clears: HashSet<ChatId>,
    deletes: HashSet<ChatId>,
}

impl PendingBusy {
    /// Nothing in flight.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Arm one dispatched clear.
    pub fn arm_clear(&mut self, id: ChatId) {
        self.clears.insert(id);
    }

    /// Arm the dispatched deletes of one bulk or sweep.
    pub fn arm_deletes(&mut self, ids: impl IntoIterator<Item = ChatId>) {
        self.deletes.extend(ids);
    }

    /// Arm the dispatched clears of one sweep.
    pub fn arm_clears(&mut self, ids: impl IntoIterator<Item = ChatId>) {
        self.clears.extend(ids);
    }

    /// One clear report landed (confirming or failure):
    /// whether the busy notice retires with it, which is
    /// only when the report was this shell's own and
    /// nothing else stands pending.
    pub fn settle_clear(&mut self, id: ChatId) -> bool {
        self.clears.remove(&id) && self.is_empty()
    }

    /// One delete report landed; same rule as the clear.
    pub fn settle_delete(&mut self, id: ChatId) -> bool {
        self.deletes.remove(&id) && self.is_empty()
    }

    /// Whether no clear or delete stands pending.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.clears.is_empty() && self.deletes.is_empty()
    }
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
    let picked: Vec<&Chat> = roster
        .iter()
        .filter(|chat| selection.contains(chat.id) && !chat.is_channel() && !chat.locked)
        .collect();
    !picked.is_empty() && picked.iter().all(|chat| chat.archived)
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
    // A channel never rides a bulk pick, however it
    // entered the selection: channels live in the
    // Channels list, the egui filter rule. A locked
    // chat rides none either: it stands in no ordinary
    // list, so a pick that predates its locking must
    // not delete it around the folder gate.
    let picked: Vec<&Chat> = roster
        .iter()
        .filter(|chat| selection.contains(chat.id) && !chat.is_channel() && !chat.locked)
        .collect();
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

/// Whether one bulk archive dispatch closes the open
/// pane: only an accepted archive of the open chat does,
/// the single row's dispatch-first rule. A refused
/// dispatch leaves the pane standing on the chat that
/// never archived.
#[must_use]
pub fn bulk_archive_closes_pane(
    action: BulkAction,
    archive_target: bool,
    open_chat: Option<ChatId>,
    id: ChatId,
    accepted: bool,
) -> bool {
    accepted && action == BulkAction::Archive && archive_target && open_chat == Some(id)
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
        // The exact egui set, whole: no remind row
        // stands in the measured native menu, in the
        // egui shell, or in the core command set, so
        // none is invented here.
        assert_eq!(
            rows,
            vec![
                RowMenuRow::SetArchived(true),
                RowMenuRow::Mute,
                RowMenuRow::SetPinned(false),
                RowMenuRow::MarkRead,
                RowMenuRow::SetFavorite(false),
                RowMenuRow::List,
                RowMenuRow::SetBlocked(true),
                RowMenuRow::ClearChat,
                RowMenuRow::DeleteChat,
            ]
        );
        assert_eq!(rows[0], RowMenuRow::SetArchived(true));
        assert_eq!(rows[3], RowMenuRow::MarkRead);
        assert_eq!(rows[6], RowMenuRow::SetBlocked(true));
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
        assert!(!rows.contains(&RowMenuRow::SetBlocked(true)));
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
        assert_eq!(rows[0].label_key(false), "chats.unarchive_chat");
        assert_eq!(rows[1], RowMenuRow::Unmute);
        assert_eq!(rows[1].label_key(false), "chats.unmute_chat");
        assert_eq!(rows[2].label_key(false), "conversation.unpin");
        assert_eq!(rows[3], RowMenuRow::MarkUnread);
        assert_eq!(rows[4].label_key(false), "profile.remove_favorite");
        assert_eq!(rows[5].label_key(false), "lists.add_to_list");
        assert_eq!(rows[5].label_key(true), "lists.change_list");
        assert_eq!(rows[6].label_key(false), "conversation.safety_block");
        assert_eq!(RowMenuRow::SetBlocked(false).label_key(false), "common.unblock");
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

    #[test]
    fn bulk_archive_closes_the_pane_only_when_accepted() {
        let open = Some(ChatId(1));
        assert!(bulk_archive_closes_pane(BulkAction::Archive, true, open, ChatId(1), true));
        // A refused dispatch leaves the pane standing.
        assert!(!bulk_archive_closes_pane(BulkAction::Archive, true, open, ChatId(1), false));
        // Unarchiving, another chat, and other actions
        // never close it.
        assert!(!bulk_archive_closes_pane(BulkAction::Archive, false, open, ChatId(1), true));
        assert!(!bulk_archive_closes_pane(BulkAction::Archive, true, open, ChatId(2), true));
        assert!(!bulk_archive_closes_pane(BulkAction::Delete, true, open, ChatId(1), true));
        assert!(!bulk_archive_closes_pane(BulkAction::Archive, true, None, ChatId(1), true));
    }

    #[test]
    fn locked_chat_opens_only_through_the_folder_gate() {
        let mut locked = demo_chat(1);
        locked.locked = true;
        // Every door naming the locked chat meets the
        // gate while the folder stands locked, the row
        // menu with its clear, delete and mark rows
        // included; the standing unlock admits both.
        assert!(locked_gate_required(&locked, false));
        assert!(!locked_gate_required(&locked, true));
        assert!(!row_menu_allowed(&locked, false));
        assert!(row_menu_allowed(&locked, true));
        // The unlock survives only the locked chat it
        // revealed: opening an ordinary chat re-locks
        // the folder for the next locked open.
        assert!(folder_unlock_after_open(&locked, true));
        assert!(!folder_unlock_after_open(&demo_chat(1), true));
        assert!(!folder_unlock_after_open(&locked, false));
        // A pick made before the locking rides no bulk
        // action, delete included.
        let roster = vec![locked, demo_chat(3)];
        let mut selection = ChatSelection::new();
        selection.toggle(ChatId(1));
        selection.toggle(ChatId(3));
        for action in
            [BulkAction::Archive, BulkAction::Mute, BulkAction::MarkRead, BulkAction::Delete]
        {
            let plan = bulk_plan(action, &selection, &roster);
            assert!(!plan.ids.contains(&ChatId(1)), "{action:?} reaches no locked chat");
        }
        // An archived locked pick alone never makes the
        // bar read unarchive.
        let mut archived_locked = demo_chat(1);
        archived_locked.locked = true;
        archived_locked.archived = true;
        let mut only_locked = ChatSelection::new();
        only_locked.toggle(ChatId(1));
        assert!(!selection_all_archived(&only_locked, &[archived_locked]));
    }

    #[test]
    fn channel_carries_no_row_menu_and_no_bulk_pick() {
        let mut channel = demo_chat(1);
        channel.kind = ChatKind::Channel;
        assert!(row_menu_rows(&channel).is_empty());
        let roster = vec![channel, demo_chat(3)];
        let mut selection = ChatSelection::new();
        selection.toggle(ChatId(1));
        selection.toggle(ChatId(3));
        for action in
            [BulkAction::Archive, BulkAction::Mute, BulkAction::MarkRead, BulkAction::Delete]
        {
            let plan = bulk_plan(action, &selection, &roster);
            assert!(!plan.ids.contains(&ChatId(1)), "{action:?} reaches no channel");
        }
        assert!(!selection_all_archived(&selection, &roster));
    }

    #[test]
    fn kebab_rows_carry_the_native_set_and_business_gating() {
        let personal = kebab_rows(false);
        assert_eq!(
            &personal[..5],
            &[
                KebabRow::NewGroup,
                KebabRow::Starred,
                KebabRow::SelectChats,
                KebabRow::Separator,
                KebabRow::LogOut,
            ]
        );
        assert!(!personal.contains(&KebabRow::Labels));
        assert!(!personal.contains(&KebabRow::BusinessTools));
        let business = kebab_rows(true);
        assert_eq!(business[2], KebabRow::Labels, "Labels after Starred, the native slot");
        assert!(business.contains(&KebabRow::BusinessTools));
        // The kebab hugs its longest label inside the
        // egui popup range, never the fixed 220 slab:
        // short labels rest on the floor, a long locale
        // label widens past it, and the cap truncates.
        assert_eq!(kebab_menu_width(0), KEBAB_MENU_MIN_W);
        assert_eq!(kebab_menu_width(16), KEBAB_MENU_MIN_W);
        assert!(kebab_menu_width(24) > KEBAB_MENU_MIN_W);
        assert!(kebab_menu_width(24) < 220.0);
        assert_eq!(kebab_menu_width(100), KEBAB_MENU_MAX_W);
    }

    #[test]
    fn checklist_check_reads_the_live_associations_in_open_order() {
        let ids = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        let labeled: HashSet<String> = ["c".to_owned()].into_iter().collect();
        assert_eq!(checklist_checked(&ids, &labeled), [false, false, true]);
        // A toggle lands in the associations and the
        // repaint flips exactly its row; a rollback
        // removing it flips it back.
        let labeled: HashSet<String> = ["a".to_owned(), "c".to_owned()].into_iter().collect();
        assert_eq!(checklist_checked(&ids, &labeled), [true, false, true]);
        assert_eq!(checklist_checked(&ids, &HashSet::new()), [false, false, false]);
    }

    #[test]
    fn busy_notice_retires_only_with_its_own_last_report() {
        let mut pending = PendingBusy::new();
        // A report this shell never dispatched retires
        // nothing.
        assert!(!pending.settle_delete(ChatId(9)));
        pending.arm_deletes([ChatId(1), ChatId(2)]);
        pending.arm_clear(ChatId(3));
        // An unrelated delete (another device, a
        // community deactivation) leaves the notice.
        assert!(!pending.settle_delete(ChatId(9)));
        // The bulk's first report and the clear report
        // keep it standing while work remains.
        assert!(!pending.settle_delete(ChatId(1)));
        assert!(!pending.settle_clear(ChatId(3)));
        // The last own report retires it, and a repeat
        // report after that retires nothing again.
        assert!(pending.settle_delete(ChatId(2)));
        assert!(pending.is_empty());
        assert!(!pending.settle_delete(ChatId(2)));
    }

    #[test]
    fn checklist_clamps_inside_the_screen_and_caps_to_the_viewport() {
        assert_eq!(checklist_height(0, 900.0), 200.0);
        assert_eq!(checklist_height(3, 900.0), 143.0);
        assert_eq!(checklist_height(40, 900.0), 884.0, "capped at viewport less 16");
        let origin = checklist_origin((1300.0, 850.0), (240.0, 143.0), (1440.0, 900.0));
        assert_eq!(origin, (1440.0 - 240.0 - 32.0, 900.0 - 143.0 - 8.0));
        assert_eq!(
            checklist_origin((100.0, 100.0), (240.0, 143.0), (1440.0, 900.0)),
            (100.0, 100.0)
        );
        assert_eq!(page_rows(168.0, 900.0, 72.0), 10);
        // Portrait: the viewport ends above the 65 pt
        // bottom bar, so the page steps one row less
        // than the window height would give.
        assert_eq!(page_rows(168.0, 900.0 - 65.0, 72.0), 9);
        assert_eq!(page_rows(880.0, 900.0, 72.0), 1, "never below one row");
    }
}

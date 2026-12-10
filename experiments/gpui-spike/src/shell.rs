//! The shell entity: navigation, layout, overlays, shortcuts.
//!
//! One entity owns every long-lived thing the frame reads: the
//! [`DemoModel`], the active [`Scheme`], the [`Platform`] layout
//! state, the composer entity, the conversation row snapshot and
//! its `ListState`, and the floating-surface state (menu, dialog,
//! toast, emoji picker) from `primitives`. Render builds a fresh
//! element tree from that state and nothing else; handlers mutate
//! state, then `cx.notify()`. That is the GPUI entity/element
//! split the official docs describe (docs.rs/gpui-ce): entities
//! survive between frames, elements are thrown away after paint.
//!
//! Layout is a pure function of the window bounds, read from
//! `Window::viewport_size` every frame and mirrored into
//! [`Platform`] through `Context::observe_window_bounds`, so the
//! breakpoint decision and the painted tree can never disagree:
//!
//! * two-pane: 64 pt rail, list panel (440 pt floor, growing at
//!   the platform share), conversation zone; the info drawer is
//!   a push column that wraps the conversation narrower, and
//!   only overlays it when the zone is under the conversation
//!   minimum (`platform::drawer_layout` decides, this module
//!   only places what it returns);
//! * single-pane: rail kept, panel and conversation take turns
//!   full-width, drawer is the whole screen;
//! * portrait (true 9:16 only, per `platform::PORTRAIT_MIN_ASPECT`):
//!   no rail, single-pane pages over a bottom navigation bar in
//!   the phone nav colors; the bar leaves while a conversation
//!   or the drawer is open, like the native phone shell.
//!
//! The panel switches between the chat list and one secondary
//! [`Surface`]; the rail and the bottom bar are the same
//! destination list painted two ways, so they cannot drift.
//! Menus, the confirm dialog and the toast render through
//! `primitives` and anchor with GPUI's `deferred`/`anchored`
//! pair, clamped into the window by `primitives::clamp_origin`.
//! Keyboard commands are the `platform` shortcut registry: this
//! module registers the bindings, declares the `Workspace` key
//! context (and `Call` while the calls surface stands), and
//! answers every action through the `ShortcutGate` rule.
//!
//! Wiring the caller still owes: declare `mod shell;`, call
//! [`register`] once at startup, and open the window with
//! [`window_options`] and `cx.new(|cx| Shell::new(window, cx))`.
//!
//! Honesty notes: glyphs stand in for the WDS SVG icons until
//! the asset pipeline lands (the surfaces precedent); the panel
//! and drawer modules paint at their fixed native widths
//! (440 / 408 pt), so in a narrower single-pane window or a
//! share-capped push drawer this shell clips them with
//! `overflow_hidden` rather than reflowing their internals;
//! actions with no backing model transition yet (calls, group
//! creation, attachment pickers, block/clear/delete-chat) say
//! so in a toast instead of pretending to work. UNVERIFIED
//! against gpui-ce 0.2 specifically (read in the latest
//! docs.rs/gpui-ce and in the sibling modules, not compiled;
//! no build runs on this VM, the Upstash gate decides):
//! `observe_window_bounds`, `Context::subscribe` delivery
//! timing (the composer `Changed` handler reads the composer
//! entity), `Entity` as a child element, `deferred` priority,
//! `anchored` position/snap builders, `on_mouse_up_out`,
//! `KeyDownEvent` keystroke fields, the background executor
//! timer with `Context::spawn`, `f32::from(Pixels)`, and focus applied
//! from the render pass for the pending-focus flag.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    anchored, deferred, div, point, prelude::*, px, App, Context, Div, Entity, FocusHandle,
    FontWeight, KeyDownEvent, ListState, MouseButton, Subscription, Task, Window,
    WindowOptions,
};

use crate::chat_list::{self, ChatListAction, ChatListState};
use crate::composer_view::{self, ComposerEvent, ComposerView, MentionCandidate};
use crate::conversation::{
    self, Conversation, ConversationAction, ConversationRow,
};
use crate::info_dock::{
    self, Disappearing, GalleryItem, InfoAction, InfoDockProps, InfoSubpage, MediaCounts,
    MediaTab, Member, StarredEntry,
};
use crate::model::{ChatFilter, ChatId, DemoModel, MessageId, MessageKind, Sender};
use crate::platform::{
    self, DrawerPlacement, LayoutMode, Platform, ShortcutAction, ShortcutDecision, ShortcutGate,
    WindowPlacement, WindowSize, CONTEXT_CALL, CONTEXT_WORKSPACE,
};
use crate::primitives::{
    self, ContextMenuState, DialogAction, DialogState, MenuItem, MenuState, NavKey, ToastKind,
    ToastState,
};
use crate::surfaces::Surface;
use crate::theme::{Scheme, Theme};

/// Register every key binding the shell answers: the platform
/// shortcut registry and the composer editing bindings. Call
/// once at startup, before opening the window.
pub fn register(cx: &mut App) {
    platform::bind_shortcuts(cx);
    composer_view::register_key_bindings(cx);
}

/// The main window's options for a first launch: the platform
/// default placement, sanitized, with the resize minimums.
#[must_use]
pub fn window_options() -> WindowOptions {
    platform::main_window_options(WindowPlacement::default())
}

// ---------------------------------------------------------------------------
// Navigation vocabulary
// ---------------------------------------------------------------------------

/// What the list panel shows. `Chats` is the chat list; every
/// other destination is a secondary surface in the same panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Destination {
    Chats,
    Surface(Surface),
}

/// One rail / bottom-bar entry. The two bars paint this same
/// list, so a destination can never exist on one and not the
/// other.
#[derive(Debug, Clone, Copy)]
struct NavItem {
    destination: Destination,
    label: &'static str,
    glyph: &'static str,
    id: &'static str,
    /// Show in the phone bottom bar (the native five).
    bottom_bar: bool,
}

const NAV_ITEMS: &[NavItem] = &[
    NavItem {
        destination: Destination::Chats,
        label: "Chats",
        glyph: "\u{25eb}",
        id: "nav-chats",
        bottom_bar: true,
    },
    NavItem {
        destination: Destination::Surface(Surface::Status),
        label: "Status",
        glyph: "\u{25c9}",
        id: "nav-status",
        bottom_bar: true,
    },
    NavItem {
        destination: Destination::Surface(Surface::Channels),
        label: "Channels",
        glyph: "\u{25ce}",
        id: "nav-channels",
        bottom_bar: false,
    },
    NavItem {
        destination: Destination::Surface(Surface::Communities),
        label: "Communities",
        glyph: "\u{25cd}",
        id: "nav-communities",
        bottom_bar: true,
    },
    NavItem {
        destination: Destination::Surface(Surface::Calls),
        label: "Calls",
        glyph: "\u{260e}",
        id: "nav-calls",
        bottom_bar: true,
    },
    NavItem {
        destination: Destination::Surface(Surface::Search),
        label: "Search",
        glyph: "\u{2315}",
        id: "nav-search",
        bottom_bar: false,
    },
];

/// Which page a single-pane window shows. Two-pane ignores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum MobilePage {
    #[default]
    Panel,
    Conversation,
}

/// Focus the next render must apply. Module callbacks
/// (`ChatListHandler` and friends) receive no `Window`, so a
/// handler records intent here and render, which has the
/// window, performs it exactly once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum PendingFocus {
    #[default]
    None,
    Shell,
    Composer,
}

// ---------------------------------------------------------------------------
// Overlays
// ---------------------------------------------------------------------------

/// Which menu stands open; the pick index maps back through
/// this, so menu items stay plain labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuKind {
    ListKebab,
    ConversationMore,
    Message(MessageId),
    Attach,
}

/// A destructive or consequential action waiting on the
/// confirm dialog. Only transitions the model really has run
/// on confirm; the rest report honestly (see `run_confirm`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConfirmAction {
    DeleteMessage(MessageId),
    ClearChat(ChatId),
    BlockChat(ChatId),
    ReportChat(ChatId),
    DeleteChat(ChatId),
    ExitGroup(ChatId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum DialogKind {
    Confirm {
        title: String,
        body: String,
        confirm_label: String,
        danger: bool,
        action: ConfirmAction,
    },
    Shortcuts,
}

/// The one undo a standing toast can offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Undo {
    Archived(ChatId, bool),
    Muted(ChatId, bool),
}

/// How a row-snapshot refresh must tell `ListState` what
/// changed, per the GPUI lists guide: reset for a whole new
/// conversation, splice for inserted/removed rows, remeasure
/// when a standing row changes height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowsRefresh {
    Reset,
    Append,
    Remeasure,
    Remove(usize),
}

// ---------------------------------------------------------------------------
// Entity
// ---------------------------------------------------------------------------

/// The shell view entity. Construct with [`Shell::new`] inside
/// `cx.new`; it creates and subscribes to the composer entity
/// itself, so the caller only keeps the window's root handle.
pub struct Shell {
    model: DemoModel,
    scheme: Scheme,
    platform: Platform,
    destination: Destination,
    mobile_page: MobilePage,
    /// The chat the conversation pane shows. Shell-owned, not
    /// the model's selection: Escape can close the pane while
    /// the model keeps its send target, and a single-pane
    /// window can rest on the list with a chat already open
    /// behind it.
    open_chat: Option<ChatId>,
    chat_list_state: ChatListState,
    rows: Rc<Vec<ConversationRow>>,
    list_state: ListState,
    composer: Entity<ComposerView>,
    focus_handle: FocusHandle,
    pending_focus: PendingFocus,
    /// Search text as typed; the model stores the trimmed
    /// query it matches with, this keeps the trailing space
    /// the trim would eat mid-word.
    search_text: String,
    search_focused: bool,
    drawer_subpage: InfoSubpage,
    disappearing: HashMap<ChatId, Disappearing>,
    locked_chats: HashSet<ChatId>,
    blocked_chats: HashSet<ChatId>,
    menu: Option<MenuKind>,
    menu_state: MenuState,
    context_menu_state: ContextMenuState,
    menu_origin: (f32, f32),
    dialog: Option<DialogKind>,
    dialog_state: DialogState,
    toasts: ToastState,
    toast_undo: Option<Undo>,
    toast_timer: Option<Task<()>>,
    emoji_open: bool,
    started: Instant,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = DemoModel::demo();
        let scheme = scheme_of(model.settings.theme);
        let open_chat = model.visible_chats().first().map(|chat| chat.id);

        let composer = cx.new(ComposerView::new);
        let subscriptions = vec![
            cx.subscribe(&composer, |this, composer, event, cx| {
                this.on_composer_event(&composer, event.clone(), cx);
            }),
            cx.observe_window_bounds(window, |this, window, cx| {
                let size = window.viewport_size();
                let before = this.platform.mode;
                this.platform.on_resize(f32::from(size.width), f32::from(size.height));
                if this.platform.mode != before {
                    cx.notify();
                }
            }),
        ];

        let mut shell = Self {
            model,
            scheme,
            platform: Platform::new(WindowSize::default()),
            destination: Destination::Chats,
            mobile_page: MobilePage::Panel,
            open_chat,
            chat_list_state: ChatListState::new(),
            rows: Rc::new(Vec::new()),
            list_state: conversation::new_list_state(0),
            composer,
            focus_handle: cx.focus_handle(),
            pending_focus: PendingFocus::Shell,
            search_text: String::new(),
            search_focused: false,
            drawer_subpage: InfoSubpage::Root,
            disappearing: HashMap::new(),
            locked_chats: HashSet::new(),
            blocked_chats: HashSet::new(),
            menu: None,
            menu_state: MenuState::new(),
            context_menu_state: ContextMenuState::new(),
            menu_origin: (0.0, 0.0),
            dialog: None,
            dialog_state: DialogState::new(2),
            toasts: ToastState::new(),
            toast_undo: None,
            toast_timer: None,
            emoji_open: false,
            started: Instant::now(),
            _subscriptions: subscriptions,
        };
        if let Some(id) = open_chat {
            shell.model.select_chat(id);
        }
        shell.refresh_rows(RowsRefresh::Reset);
        shell.sync_composer(cx);
        shell
    }

    /// The active color scheme, for callers that paint chrome
    /// outside the shell (title bar, tray icon).
    #[must_use]
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    fn theme(&self) -> Theme {
        Theme::for_scheme(self.scheme)
    }

    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    // -- conversation snapshot -------------------------------------------

    fn refresh_rows(&mut self, refresh: RowsRefresh) {
        let old_len = self.rows.len();
        let rows = match self.open_chat.and_then(|id| self.model.chat(id)) {
            Some(chat) => {
                let messages = self.model.messages_for(chat.id);
                conversation::build_rows(chat, &messages, self.model.now_minutes(), None)
            }
            None => Vec::new(),
        };
        let new_len = rows.len();
        self.rows = Rc::new(rows);
        match refresh {
            RowsRefresh::Reset => self.list_state.reset(new_len),
            RowsRefresh::Append if new_len >= old_len => {
                self.list_state.splice(old_len..old_len, new_len - old_len);
            }
            RowsRefresh::Remeasure if new_len == old_len => {
                self.list_state.remeasure_items(0..new_len);
            }
            RowsRefresh::Remove(index) if new_len + 1 == old_len && index < old_len => {
                self.list_state.splice(index..index + 1, 0);
            }
            _ => self.list_state.reset(new_len),
        }
    }

    /// Push scheme, draft and mention candidates into the
    /// composer entity after a chat or theme switch.
    fn sync_composer(&mut self, cx: &mut Context<Self>) {
        let scheme = self.scheme;
        let draft = self
            .open_chat
            .map(|id| self.model.draft(id).to_owned())
            .unwrap_or_default();
        let mentions = self.mention_candidates();
        self.composer.update(cx, |composer, cx| {
            composer.set_scheme(scheme, cx);
            composer.set_text(&draft, cx);
            composer.set_mentions(mentions, cx);
        });
    }

    fn mention_candidates(&self) -> Vec<MentionCandidate> {
        let Some(chat) = self.open_chat.and_then(|id| self.model.chat(id)) else {
            return Vec::new();
        };
        if !chat.is_group() {
            return Vec::new();
        }
        let mut names: Vec<String> = Vec::new();
        for message in self.model.messages_for(chat.id) {
            if let Sender::Other(name) = &message.sender {
                if !names.contains(name) {
                    names.push(name.clone());
                }
            }
        }
        names
            .into_iter()
            .map(|name| MentionCandidate::new(name, ""))
            .collect()
    }

    fn save_draft(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.open_chat {
            let text = self.composer.read(cx).text().to_owned();
            self.model.set_draft(id, &text);
        }
    }

    // -- navigation -------------------------------------------------------

    fn go(&mut self, destination: Destination, cx: &mut Context<Self>) {
        self.destination = destination;
        self.mobile_page = MobilePage::Panel;
        self.search_focused = false;
        self.close_menu();
        cx.notify();
    }

    fn activate_chat(&mut self, id: ChatId, cx: &mut Context<Self>) {
        self.save_draft(cx);
        if !self.model.select_chat(id) {
            return;
        }
        self.open_chat = Some(id);
        self.destination = Destination::Chats;
        self.mobile_page = MobilePage::Conversation;
        self.drawer_subpage = InfoSubpage::Root;
        self.search_focused = false;
        self.refresh_rows(RowsRefresh::Reset);
        self.sync_composer(cx);
        self.pending_focus = PendingFocus::Composer;
        cx.notify();
    }

    fn close_conversation(&mut self, cx: &mut Context<Self>) {
        self.save_draft(cx);
        self.open_chat = None;
        self.platform.drawer_open = false;
        self.mobile_page = MobilePage::Panel;
        self.emoji_open = false;
        self.refresh_rows(RowsRefresh::Reset);
        self.pending_focus = PendingFocus::Shell;
        cx.notify();
    }

    fn toggle_scheme(&mut self, cx: &mut Context<Self>) {
        self.model.toggle_theme();
        self.scheme = scheme_of(self.model.settings.theme);
        let scheme = self.scheme;
        self.composer.update(cx, |composer, cx| composer.set_scheme(scheme, cx));
        cx.notify();
    }

    fn toggle_drawer(&mut self, cx: &mut Context<Self>) {
        if self.open_chat.is_none() {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
            return;
        }
        self.platform.drawer_open = !self.platform.drawer_open;
        if self.platform.drawer_open {
            self.drawer_subpage = InfoSubpage::Root;
        }
        cx.notify();
    }

    // -- toast ------------------------------------------------------------

    fn toast(
        &mut self,
        kind: ToastKind,
        text: impl Into<String>,
        undo: Option<Undo>,
        cx: &mut Context<Self>,
    ) {
        let action_label = undo.map(|_| "Undo".to_owned());
        self.toasts.push(kind, text, action_label, self.now_ms());
        self.toast_undo = undo;
        // Wake once at the TTL so the toast dismisses itself
        // even if nothing else redraws; a busy toast never
        // expires and needs no timer.
        self.toast_timer = kind.ttl().map(|ttl| {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(ttl + Duration::from_millis(50))
                    .await;
                this.update(cx, |shell, cx| {
                    if shell.toasts.tick(shell.now_ms()) {
                        shell.toast_undo = None;
                        cx.notify();
                    }
                })
                .ok();
            })
        });
        cx.notify();
    }

    fn on_toast_action(&mut self, cx: &mut Context<Self>) {
        self.toasts.dismiss();
        if let Some(undo) = self.toast_undo.take() {
            match undo {
                Undo::Archived(id, was_archived) => {
                    self.model.set_archived(id, was_archived);
                }
                Undo::Muted(id, was_muted) => {
                    self.model.set_muted(id, was_muted);
                }
            }
        }
        cx.notify();
    }

    // -- menus and dialogs --------------------------------------------------

    fn menu_items(&self, kind: MenuKind) -> Vec<MenuItem> {
        match kind {
            MenuKind::ListKebab => vec![
                MenuItem::new("New group"),
                MenuItem::new("Starred messages"),
                MenuItem::separator(),
                MenuItem::new(if self.scheme.is_dark() { "Theme: Dark" } else { "Theme: Light" }),
                MenuItem::new("Keyboard shortcuts"),
                MenuItem::new("Settings"),
                MenuItem::new("About"),
            ],
            MenuKind::ConversationMore => {
                let group = self
                    .open_chat
                    .and_then(|id| self.model.chat(id))
                    .is_some_and(|chat| chat.is_group());
                let muted = self
                    .open_chat
                    .and_then(|id| self.model.chat(id))
                    .is_some_and(|chat| chat.muted);
                vec![
                    MenuItem::new(if group { "Group info" } else { "Contact info" }),
                    MenuItem::new("Search"),
                    MenuItem::new(if muted {
                        "Unmute notifications"
                    } else {
                        "Mute notifications"
                    }),
                    MenuItem::separator(),
                    MenuItem::new("Clear chat"),
                    MenuItem::danger(if group { "Exit group" } else { "Block" }),
                ]
            }
            MenuKind::Message(id) => {
                let starred = self.message_starred(id);
                vec![
                    MenuItem::new("React \u{2764}"),
                    MenuItem::new(if starred { "Unstar" } else { "Star" }),
                    MenuItem::new("Copy"),
                    MenuItem::separator(),
                    MenuItem::danger("Delete"),
                ]
            }
            MenuKind::Attach => vec![
                MenuItem::new("Document"),
                MenuItem::new("Photos and videos"),
                MenuItem::new("Camera"),
                MenuItem::new("Contact"),
                MenuItem::new("Poll"),
                MenuItem::new("Location"),
            ],
        }
    }

    fn message_starred(&self, id: MessageId) -> bool {
        self.open_chat.is_some_and(|chat_id| {
            self.model
                .messages_for(chat_id)
                .iter()
                .any(|message| message.id == id && message.starred)
        })
    }

    fn open_menu(&mut self, kind: MenuKind, cx: &mut Context<Self>) {
        let viewport = (self.platform.window.width, self.platform.window.height);
        let items = self.menu_items(kind);
        let height = items.len() as f32 * primitives::MENU_ROW_H + 16.0;
        let (x, y) = match kind {
            MenuKind::ListKebab => {
                let rail = if self.platform.mode.shows_rail() { platform::RAIL_WIDTH } else { 0.0 };
                (rail + platform::LIST_PANEL_WIDTH - 256.0, 56.0)
            }
            MenuKind::ConversationMore => (viewport.0 - 272.0, 56.0),
            MenuKind::Message(_) => (viewport.0 / 2.0 - 120.0, viewport.1 / 3.0),
            MenuKind::Attach => {
                let x = if self.platform.mode == LayoutMode::TwoPane {
                    platform::RAIL_WIDTH
                        + platform::list_panel_width(viewport.0)
                        + 16.0
                } else {
                    16.0
                };
                (x, viewport.1 - height - 88.0)
            }
        };
        self.menu_origin = primitives::clamp_origin(x, y, 240.0, height, viewport, 8.0);
        self.menu = Some(kind);
        self.menu_state.open_pointer();
        self.context_menu_state.open_at(self.menu_origin.0, self.menu_origin.1);
        self.pending_focus = PendingFocus::Shell;
        cx.notify();
    }

    fn close_menu(&mut self) {
        self.menu = None;
        self.menu_state.close();
        self.context_menu_state.close();
    }

    fn on_menu_pick(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(kind) = self.menu else { return };
        let items = self.menu_items(kind);
        if self.menu_state.pick(&items, index).is_none() {
            return;
        }
        self.close_menu();
        match (kind, index) {
            (MenuKind::ListKebab, 0) => self.unavailable("New group", cx),
            (MenuKind::ListKebab, 1) => {
                if self.open_chat.is_some() {
                    self.platform.drawer_open = true;
                    self.drawer_subpage = InfoSubpage::Starred;
                    cx.notify();
                } else {
                    self.toast(ToastKind::Info, "Select a chat first", None, cx);
                }
            }
            (MenuKind::ListKebab, 3) => self.toggle_scheme(cx),
            (MenuKind::ListKebab, 4) => self.open_dialog(DialogKind::Shortcuts, cx),
            (MenuKind::ListKebab, 5) => self.go(Destination::Surface(Surface::Settings), cx),
            (MenuKind::ListKebab, 6) => self.go(Destination::Surface(Surface::About), cx),
            (MenuKind::ConversationMore, 0) => self.toggle_drawer(cx),
            (MenuKind::ConversationMore, 1) => {
                self.go(Destination::Surface(Surface::Search), cx)
            }
            (MenuKind::ConversationMore, 2) => self.toggle_mute_open(cx),
            (MenuKind::ConversationMore, 4) => self.confirm_open_chat(ConfirmAction::ClearChat, cx),
            (MenuKind::ConversationMore, 5) => {
                let group = self
                    .open_chat
                    .and_then(|id| self.model.chat(id))
                    .is_some_and(|chat| chat.is_group());
                if group {
                    self.confirm_open_chat(ConfirmAction::ExitGroup, cx);
                } else {
                    self.confirm_open_chat(ConfirmAction::BlockChat, cx);
                }
            }
            (MenuKind::Message(id), 0) => {
                self.model.toggle_reaction(id, '\u{2764}');
                self.refresh_rows(RowsRefresh::Remeasure);
                cx.notify();
            }
            (MenuKind::Message(id), 1) => {
                self.model.toggle_starred(id);
                self.refresh_rows(RowsRefresh::Remeasure);
                cx.notify();
            }
            (MenuKind::Message(id), 2) => {
                if let Some(body) = self.message_body(id) {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(body));
                    self.toast(ToastKind::Info, "Message copied", None, cx);
                }
            }
            (MenuKind::Message(id), 4) => self.open_confirm(
                "Delete message?",
                "This message will be deleted for you.",
                "Delete",
                true,
                ConfirmAction::DeleteMessage(id),
                cx,
            ),
            (MenuKind::Attach, 5) => self.go(Destination::Surface(Surface::Location), cx),
            (MenuKind::Attach, _) => self.unavailable("Attachments", cx),
            _ => {}
        }
    }

    fn message_body(&self, id: MessageId) -> Option<String> {
        let chat_id = self.open_chat?;
        self.model
            .messages_for(chat_id)
            .iter()
            .find(|message| message.id == id)
            .map(|message| message.body.clone())
    }

    fn unavailable(&mut self, what: &str, cx: &mut Context<Self>) {
        self.toast(
            ToastKind::Info,
            format!("{what} is not available in this build yet"),
            None,
            cx,
        );
    }

    fn open_dialog(&mut self, kind: DialogKind, cx: &mut Context<Self>) {
        self.close_menu();
        self.dialog = Some(kind);
        self.dialog_state.open();
        self.pending_focus = PendingFocus::Shell;
        cx.notify();
    }

    fn open_confirm(
        &mut self,
        title: &str,
        body: &str,
        confirm_label: &str,
        danger: bool,
        action: ConfirmAction,
        cx: &mut Context<Self>,
    ) {
        self.open_dialog(
            DialogKind::Confirm {
                title: title.to_owned(),
                body: body.to_owned(),
                confirm_label: confirm_label.to_owned(),
                danger,
                action,
            },
            cx,
        );
    }

    /// Confirm dialog for a chat-scoped danger action, worded
    /// with the chat's real name.
    fn confirm_open_chat(
        &mut self,
        make: fn(ChatId) -> ConfirmAction,
        cx: &mut Context<Self>,
    ) {
        let Some(chat) = self.open_chat.and_then(|id| self.model.chat(id)) else {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
            return;
        };
        let (id, name) = (chat.id, chat.name.clone());
        let action = make(id);
        let (title, body, label) = match action {
            ConfirmAction::ClearChat(_) => (
                format!("Clear chat with {name}?"),
                "All messages in this chat will be cleared.".to_owned(),
                "Clear",
            ),
            ConfirmAction::BlockChat(_) => (
                format!("Block {name}?"),
                "Blocked contacts will no longer be able to call or message you.".to_owned(),
                "Block",
            ),
            ConfirmAction::ReportChat(_) => (
                format!("Report {name}?"),
                "The last messages from this chat will be forwarded for review.".to_owned(),
                "Report",
            ),
            ConfirmAction::DeleteChat(_) => (
                format!("Delete chat with {name}?"),
                "This chat will be deleted from your chat list.".to_owned(),
                "Delete",
            ),
            ConfirmAction::ExitGroup(_) => (
                format!("Exit {name}?"),
                "You will no longer receive messages from this group.".to_owned(),
                "Exit",
            ),
            ConfirmAction::DeleteMessage(_) => unreachable!("message confirm has its own path"),
        };
        self.open_confirm(&title, &body, label, true, action, cx);
    }

    fn on_dialog_action(&mut self, action: DialogAction, cx: &mut Context<Self>) {
        match action {
            DialogAction::Cancel => {
                self.dialog = None;
                self.dialog_state.close();
                cx.notify();
            }
            DialogAction::Confirm => {
                let kind = self.dialog.take();
                self.dialog_state.close();
                if let Some(DialogKind::Confirm { action, .. }) = kind {
                    self.run_confirm(action, cx);
                }
                cx.notify();
            }
        }
    }

    fn run_confirm(&mut self, action: ConfirmAction, cx: &mut Context<Self>) {
        match action {
            ConfirmAction::DeleteMessage(id) => {
                let row = self.rows.iter().position(|row| {
                    matches!(row, ConversationRow::Message(message) if message.message.id == id)
                });
                if self.model.delete_message(id) {
                    match row {
                        Some(row) => self.refresh_rows(RowsRefresh::Remove(row)),
                        None => self.refresh_rows(RowsRefresh::Reset),
                    }
                    self.toast(ToastKind::Info, "Message deleted", None, cx);
                }
            }
            ConfirmAction::BlockChat(id) => {
                if self.blocked_chats.insert(id) {
                    self.toast(ToastKind::Info, "Contact blocked", None, cx);
                } else {
                    self.blocked_chats.remove(&id);
                    self.toast(ToastKind::Info, "Contact unblocked", None, cx);
                }
            }
            ConfirmAction::ClearChat(_) => self.unavailable("Clear chat", cx),
            ConfirmAction::ReportChat(_) => self.unavailable("Report", cx),
            ConfirmAction::DeleteChat(_) => self.unavailable("Delete chat", cx),
            ConfirmAction::ExitGroup(_) => self.unavailable("Exit group", cx),
        }
    }

    // -- module action handlers ---------------------------------------------
    // Plain function pointers, matching each module's handler
    // contract; ownership of every mutation stays here.

    fn on_chat_list_action(&mut self, action: ChatListAction, cx: &mut Context<Self>) {
        match action {
            ChatListAction::OpenChat(id) => self.activate_chat(id, cx),
            ChatListAction::SelectFilter(filter) => {
                self.model.set_filter(filter);
                cx.notify();
            }
            ChatListAction::OpenArchived => {
                self.model.set_filter(ChatFilter::Archived);
                cx.notify();
            }
            ChatListAction::NewChat => {
                self.destination = Destination::Chats;
                self.mobile_page = MobilePage::Panel;
                self.search_focused = true;
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
            }
            ChatListAction::OpenMenu => self.open_menu(MenuKind::ListKebab, cx),
            ChatListAction::FocusSearch => {
                self.search_text = self.model.search_query().to_owned();
                self.search_focused = true;
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
            }
            ChatListAction::ClearSearch => {
                self.search_text.clear();
                self.model.clear_search();
                cx.notify();
            }
        }
    }

    fn on_conversation_action(
        &mut self,
        action: ConversationAction,
        cx: &mut Context<Self>,
    ) {
        match action {
            ConversationAction::OpenInfo => self.toggle_drawer(cx),
            ConversationAction::VideoCall => self.unavailable("Video calls", cx),
            ConversationAction::VoiceCall => self.unavailable("Voice calls", cx),
            ConversationAction::Search => {
                self.go(Destination::Surface(Surface::Search), cx)
            }
            ConversationAction::More => self.open_menu(MenuKind::ConversationMore, cx),
            ConversationAction::Message(id) => self.open_menu(MenuKind::Message(id), cx),
            ConversationAction::ScrollToBottom => {
                conversation::scroll_to_bottom(&self.list_state);
                cx.notify();
            }
        }
    }

    fn on_info_action(&mut self, action: InfoAction, cx: &mut Context<Self>) {
        match action {
            InfoAction::Close => {
                self.platform.drawer_open = false;
                cx.notify();
            }
            InfoAction::Back => {
                self.drawer_subpage = InfoSubpage::Root;
                cx.notify();
            }
            InfoAction::OpenSubpage(page) => {
                self.drawer_subpage = page;
                cx.notify();
            }
            InfoAction::AudioCall => self.unavailable("Voice calls", cx),
            InfoAction::VideoCall => self.unavailable("Video calls", cx),
            InfoAction::SearchInChat => {
                self.go(Destination::Surface(Surface::Search), cx)
            }
            InfoAction::ToggleMute => self.toggle_mute_open(cx),
            InfoAction::ToggleChatLock => {
                if let Some(id) = self.open_chat {
                    if !self.locked_chats.remove(&id) {
                        self.locked_chats.insert(id);
                    }
                    cx.notify();
                }
            }
            InfoAction::SetDisappearing(value) => {
                if let Some(id) = self.open_chat {
                    self.disappearing.insert(id, value);
                    self.drawer_subpage = InfoSubpage::Root;
                    cx.notify();
                }
            }
            InfoAction::OpenStarred(index) => {
                if let Some(row) = self.starred_row(index) {
                    self.list_state.scroll_to_reveal_item(row);
                    if self.platform.mode.is_single_pane() {
                        self.platform.drawer_open = false;
                        self.mobile_page = MobilePage::Conversation;
                    }
                    cx.notify();
                }
            }
            InfoAction::OpenGalleryItem(_) => self.unavailable("Media viewer", cx),
            InfoAction::OpenMember(_) => {}
            InfoAction::ToggleFavorite => {
                if let Some(id) = self.open_chat {
                    self.model.toggle_favorite(id);
                    cx.notify();
                }
            }
            InfoAction::ClearChat => self.confirm_open_chat(ConfirmAction::ClearChat, cx),
            InfoAction::ToggleBlock => self.confirm_open_chat(ConfirmAction::BlockChat, cx),
            InfoAction::Report => self.confirm_open_chat(ConfirmAction::ReportChat, cx),
            InfoAction::DeleteChat => self.confirm_open_chat(ConfirmAction::DeleteChat, cx),
            InfoAction::ExitGroup => self.confirm_open_chat(ConfirmAction::ExitGroup, cx),
        }
    }

    fn starred_row(&self, index: usize) -> Option<usize> {
        let starred: Vec<MessageId> = self
            .rows
            .iter()
            .filter_map(|row| match row {
                ConversationRow::Message(message) if message.message.starred => {
                    Some(message.message.id)
                }
                _ => None,
            })
            .collect();
        // The dock lists newest first; rows run oldest first.
        let id = starred.iter().rev().nth(index)?;
        self.rows.iter().position(|row| {
            matches!(row, ConversationRow::Message(message) if message.message.id == *id)
        })
    }

    fn toggle_mute_open(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.open_chat else {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
            return;
        };
        let was_muted = self.model.chat(id).is_some_and(|chat| chat.muted);
        self.model.toggle_muted(id);
        self.toast(
            ToastKind::Info,
            if was_muted { "Notifications unmuted" } else { "Notifications muted" },
            Some(Undo::Muted(id, was_muted)),
            cx,
        );
    }

    fn attach_requested(&mut self, cx: &mut Context<Self>) {
        if self.open_chat.is_some() {
            self.open_menu(MenuKind::Attach, cx);
        } else {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
        }
    }

    fn on_composer_event(
        &mut self,
        composer: &Entity<ComposerView>,
        event: ComposerEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            ComposerEvent::Send(text) => {
                if let Some(id) = self.open_chat {
                    if self.model.send_message_to(id, &text).is_some() {
                        self.refresh_rows(RowsRefresh::Append);
                        conversation::scroll_to_bottom(&self.list_state);
                    }
                }
                cx.notify();
            }
            ComposerEvent::AttachRequested => self.attach_requested(cx),
            ComposerEvent::MicPressed => self.unavailable("Voice messages", cx),
            ComposerEvent::EmojiToggled(open) => {
                self.emoji_open = open;
                cx.notify();
            }
            ComposerEvent::PasteAttachments(paths) => {
                self.toast(
                    ToastKind::Info,
                    format!("{} file(s) ready to attach", paths.len()),
                    None,
                    cx,
                );
            }
            ComposerEvent::Changed => {
                self.search_focused = false;
                if let Some(id) = self.open_chat {
                    let text = composer.read(cx).text().to_owned();
                    self.model.set_draft(id, &text);
                }
                cx.notify();
            }
        }
    }

    // -- keyboard -----------------------------------------------------------

    fn shortcut_gate(&self) -> ShortcutGate {
        ShortcutGate {
            modal_open: matches!(self.dialog, Some(DialogKind::Confirm { .. })),
            locked: self.destination == Destination::Surface(Surface::Lock),
            shortcuts_dialog_open: matches!(self.dialog, Some(DialogKind::Shortcuts)),
            connect_gate: false,
        }
    }

    /// One registry shortcut, gated first. Escape is the
    /// registry's CloseChat; the overlay stack gets it before
    /// the conversation does, innermost first.
    fn shortcut(&mut self, action: ShortcutAction, cx: &mut Context<Self>) {
        match self.shortcut_gate().decision(action) {
            ShortcutDecision::Suppress => return,
            ShortcutDecision::CloseShortcutsDialog => {
                self.dialog = None;
                self.dialog_state.close();
                cx.notify();
                return;
            }
            ShortcutDecision::Run => {}
        }
        match action {
            ShortcutAction::NewChat => {
                self.on_chat_list_action(ChatListAction::NewChat, cx)
            }
            ShortcutAction::NewGroup => self.unavailable("New group", cx),
            ShortcutAction::NextChat => self.step_chat(1, cx),
            ShortcutAction::PrevChat => self.step_chat(-1, cx),
            ShortcutAction::CloseChat => self.escape(cx),
            ShortcutAction::ToggleArchive => self.toggle_archive_open(cx),
            ShortcutAction::TogglePin => {
                if let Some(id) = self.open_chat {
                    if !self.model.toggle_pinned(id) {
                        self.toast(
                            ToastKind::Info,
                            format!("You can pin up to {} chats", crate::model::MAX_PINNED_CHATS),
                            None,
                            cx,
                        );
                    } else {
                        cx.notify();
                    }
                }
            }
            ShortcutAction::ToggleMute => self.toggle_mute_open(cx),
            ShortcutAction::MarkUnread => {
                if let Some(id) = self.open_chat {
                    self.model.mark_unread(id);
                    cx.notify();
                }
            }
            ShortcutAction::BlockChat => {
                self.confirm_open_chat(ConfirmAction::BlockChat, cx)
            }
            ShortcutAction::FocusSearch => {
                self.destination = Destination::Chats;
                self.mobile_page = MobilePage::Panel;
                self.on_chat_list_action(ChatListAction::FocusSearch, cx);
            }
            ShortcutAction::SearchChat => {
                self.go(Destination::Surface(Surface::Search), cx)
            }
            ShortcutAction::OpenSettings => {
                self.go(Destination::Surface(Surface::Settings), cx)
            }
            ShortcutAction::ProfileAbout => {
                self.go(Destination::Surface(Surface::Settings), cx)
            }
            ShortcutAction::ChatInfo => self.toggle_drawer(cx),
            ShortcutAction::AttachOptions => self.attach_requested(cx),
            ShortcutAction::EmojiPanel => {
                self.emoji_open = !self.emoji_open;
                cx.notify();
            }
            ShortcutAction::StickerPanel => self.unavailable("Stickers", cx),
            ShortcutAction::VoiceSpeedUp | ShortcutAction::VoiceSpeedDown => {
                self.unavailable("Voice playback speed", cx)
            }
            ShortcutAction::SendPtt => self.unavailable("Voice messages", cx),
            ShortcutAction::EditLastMessage => self.unavailable("Message editing", cx),
            ShortcutAction::CallCamera
            | ShortcutAction::CallMute
            | ShortcutAction::CallHand
            | ShortcutAction::CallEnd => {
                self.toast(ToastKind::Info, "No active call", None, cx)
            }
        }
    }

    fn escape(&mut self, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            self.dialog = None;
            self.dialog_state.close();
        } else if self.menu.is_some() {
            self.close_menu();
        } else if self.emoji_open {
            self.emoji_open = false;
        } else if self.search_focused {
            self.search_focused = false;
            self.search_text.clear();
            self.model.clear_search();
        } else if self.platform.drawer_open {
            self.platform.drawer_open = false;
        } else if self.platform.mode.is_single_pane()
            && self.mobile_page == MobilePage::Conversation
        {
            self.mobile_page = MobilePage::Panel;
            self.pending_focus = PendingFocus::Shell;
        } else if self.open_chat.is_some() {
            self.close_conversation(cx);
            return;
        } else {
            return;
        }
        cx.notify();
    }

    fn step_chat(&mut self, delta: i32, cx: &mut Context<Self>) {
        let visible: Vec<ChatId> =
            self.model.visible_chats().iter().map(|chat| chat.id).collect();
        if let Some(id) = stepped_chat(&visible, self.open_chat, delta) {
            self.activate_chat(id, cx);
        }
    }

    fn toggle_archive_open(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.open_chat else {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
            return;
        };
        let was_archived = self.model.chat(id).is_some_and(|chat| chat.archived);
        self.model.toggle_archived(id);
        if !was_archived {
            // Archiving the open chat closes the pane, the
            // native move; the model already dropped its
            // selection for the same reason.
            self.open_chat = None;
            self.platform.drawer_open = false;
            self.mobile_page = MobilePage::Panel;
            self.refresh_rows(RowsRefresh::Reset);
        }
        self.toast(
            ToastKind::Info,
            if was_archived { "Chat unarchived" } else { "Chat archived" },
            Some(Undo::Archived(id, was_archived)),
            cx,
        );
    }

    /// Raw keys the action registry does not cover: menu and
    /// dialog navigation through the primitives' `NavKey`
    /// vocabulary, and search typing while the pill holds
    /// focus. Guarded on the shell itself holding focus, so
    /// composer keystrokes bubbling through the root are never
    /// stolen.
    fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.focused(cx) != Some(self.focus_handle.clone()) {
            return;
        }
        let key = event.keystroke.key.as_str();
        let nav = match key {
            "up" => Some(NavKey::Up),
            "down" => Some(NavKey::Down),
            "left" => Some(NavKey::Left),
            "right" => Some(NavKey::Right),
            "home" => Some(NavKey::Home),
            "end" => Some(NavKey::End),
            "pageup" => Some(NavKey::PageUp),
            "pagedown" => Some(NavKey::PageDown),
            "enter" | "space" => Some(NavKey::Activate),
            "escape" => Some(NavKey::Escape),
            "tab" if event.keystroke.modifiers.shift => Some(NavKey::BackTab),
            "tab" => Some(NavKey::Tab),
            _ => event
                .keystroke
                .key_char
                .as_deref()
                .and_then(|text| text.chars().next())
                .filter(|ch| !ch.is_control())
                .map(NavKey::Char),
        };

        if self.dialog.is_some() {
            if let Some(nav) = nav {
                match self.dialog_state.handle_key(nav) {
                    primitives::DialogOutcome::Cancelled => {
                        self.dialog = None;
                        cx.notify();
                    }
                    primitives::DialogOutcome::Confirmed => {
                        self.on_dialog_action(DialogAction::Confirm, cx)
                    }
                    primitives::DialogOutcome::None => {
                        if nav == NavKey::Activate {
                            // Enter runs the trapped focus: the
                            // safe action first, confirm second.
                            let action = if self.dialog_state.focus_index == 0 {
                                DialogAction::Cancel
                            } else {
                                DialogAction::Confirm
                            };
                            self.on_dialog_action(action, cx);
                        } else {
                            cx.notify();
                        }
                    }
                }
                cx.stop_propagation();
            }
            return;
        }

        if let Some(kind) = self.menu {
            if let Some(nav) = nav {
                let items = self.menu_items(kind);
                match self.menu_state.handle_key(&items, nav) {
                    primitives::MenuOutcome::Picked(index) => {
                        self.on_menu_pick(index, cx)
                    }
                    primitives::MenuOutcome::Closed => {
                        self.close_menu();
                        cx.notify();
                    }
                    primitives::MenuOutcome::Highlighted => cx.notify(),
                    primitives::MenuOutcome::None => {}
                }
                cx.stop_propagation();
            }
            return;
        }

        if self.search_focused {
            match key {
                "backspace" => {
                    self.search_text.pop();
                    let query = self.search_text.clone();
                    self.model.set_search_query(&query);
                    cx.notify();
                    cx.stop_propagation();
                }
                "escape" => self.escape(cx),
                _ => {
                    if let Some(text) = event.keystroke.key_char.as_deref() {
                        if !text.chars().any(char::is_control) {
                            self.search_text.push_str(text);
                            let query = self.search_text.clone();
                            self.model.set_search_query(&query);
                            cx.notify();
                            cx.stop_propagation();
                        }
                    }
                }
            }
        }
    }

    // -- render helpers -----------------------------------------------------

    fn badge(&self, destination: Destination) -> u32 {
        match destination {
            Destination::Chats => self.model.unread_badge_count(),
            Destination::Surface(Surface::Status) => {
                self.model.unseen_status_count() as u32
            }
            Destination::Surface(Surface::Channels) => {
                self.model.channel_unread_count()
            }
            Destination::Surface(Surface::Calls) => self.model.missed_call_count() as u32,
            Destination::Surface(_) => 0,
        }
    }

    fn rail(&mut self, theme: Theme, cx: &mut Context<Self>) -> Div {
        let colors = theme.colors;
        let items: Vec<_> = NAV_ITEMS
            .iter()
            .map(|item| self.nav_button(theme, *item, cx))
            .collect();
        let initial = self
            .model
            .settings
            .profile_name
            .chars()
            .next()
            .unwrap_or('Y')
            .to_string();
        div()
            .w(px(theme.layout.rail))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .py(px(theme.spacing.s3))
            .gap(px(theme.spacing.s1))
            .bg(colors.bg_app.gpui())
            .children(items)
            .child(div().flex_1())
            .child(self.rail_action(
                theme,
                "nav-theme",
                if self.scheme.is_dark() { "Light theme" } else { "Dark theme" },
                "\u{25d0}",
                cx,
                |shell, cx| shell.toggle_scheme(cx),
            ))
            .child(self.nav_button(
                theme,
                NavItem {
                    destination: Destination::Surface(Surface::Settings),
                    label: "Settings",
                    glyph: "\u{2699}",
                    id: "nav-settings",
                    bottom_bar: true,
                },
                cx,
            ))
            .child(
                div()
                    .id("nav-profile")
                    .role(gpui::Role::Button)
                    .aria_label("Profile")
                    .size(px(40.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(colors.bg_search.gpui())
                    .text_color(colors.text_primary.gpui())
                    .text_size(px(theme.type_scale.body))
                    .cursor_pointer()
                    .child(initial)
                    .on_click(cx.listener(|shell, _event, _window, cx| {
                        shell.go(Destination::Surface(Surface::Settings), cx);
                    })),
            )
    }

    fn nav_button(
        &mut self,
        theme: Theme,
        item: NavItem,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let colors = theme.colors;
        let active = self.destination == item.destination;
        let badge = self.badge(item.destination);
        div()
            .id(item.id)
            .role(gpui::Role::Button)
            .aria_label(item.label)
            .relative()
            .size(px(48.0))
            .flex_none()
            .rounded(px(theme.radius.panel))
            .flex()
            .items_center()
            .justify_center()
            .when(active, |button| button.bg(colors.chip_active.gpui()))
            .text_color(
                if active { colors.accent } else { colors.text_secondary }.gpui(),
            )
            .text_size(px(20.0))
            .cursor_pointer()
            .hover(move |style| style.bg(colors.bg_search.gpui()))
            .child(item.glyph)
            .when(badge > 0, |button| {
                button.child(badge_disc(theme, badge).absolute().top(px(2.0)).right(px(2.0)))
            })
            .on_click(cx.listener(move |shell, _event, _window, cx| {
                shell.go(item.destination, cx);
            }))
    }

    fn rail_action(
        &mut self,
        theme: Theme,
        id: &'static str,
        label: &'static str,
        glyph: &'static str,
        cx: &mut Context<Self>,
        action: fn(&mut Self, &mut Context<Self>),
    ) -> gpui::Stateful<Div> {
        let colors = theme.colors;
        div()
            .id(id)
            .role(gpui::Role::Button)
            .aria_label(label)
            .size(px(48.0))
            .flex_none()
            .rounded(px(theme.radius.panel))
            .flex()
            .items_center()
            .justify_center()
            .text_color(colors.text_secondary.gpui())
            .text_size(px(20.0))
            .cursor_pointer()
            .hover(move |style| style.bg(colors.bg_search.gpui()))
            .child(glyph)
            .on_click(cx.listener(move |shell, _event, _window, cx| action(shell, cx)))
    }

    /// The phone bottom bar: only the true 9:16 portrait mode
    /// paints it, in the nav-bar tokens, never the rail fill.
    fn bottom_bar(&mut self, theme: Theme, cx: &mut Context<Self>) -> Div {
        let colors = theme.colors;
        let settings = NavItem {
            destination: Destination::Surface(Surface::Settings),
            label: "Settings",
            glyph: "\u{2699}",
            id: "bottom-settings",
            bottom_bar: true,
        };
        let items: Vec<_> = NAV_ITEMS
            .iter()
            .filter(|item| item.bottom_bar)
            .copied()
            .chain([settings])
            .map(|item| {
                let active = self.destination == item.destination;
                let badge = self.badge(item.destination);
                div()
                    .id(item.id)
                    .role(gpui::Role::Button)
                    .aria_label(item.label)
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(theme.spacing.half))
                    .cursor_pointer()
                    .child(
                        div()
                            .relative()
                            .w(px(56.0))
                            .h(px(32.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(active, |pill| pill.bg(colors.chip_active.gpui()))
                            .text_color(
                                if active {
                                    colors.nav_selected_glyph
                                } else {
                                    colors.text_secondary
                                }
                                .gpui(),
                            )
                            .text_size(px(20.0))
                            .child(item.glyph)
                            .when(badge > 0, |pill| {
                                pill.child(
                                    badge_disc(theme, badge)
                                        .absolute()
                                        .top(px(0.0))
                                        .right(px(6.0)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(theme.type_scale.caption))
                            .text_color(
                                if active {
                                    colors.text_primary
                                } else {
                                    colors.text_secondary
                                }
                                .gpui(),
                            )
                            .child(item.label),
                    )
                    .on_click(cx.listener(move |shell, _event, _window, cx| {
                        shell.go(item.destination, cx);
                    }))
            })
            .collect();
        div()
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(colors.bg_nav_bar.gpui())
            .child(div().w_full().h(px(1.0)).bg(colors.border.gpui()))
            .child(div().h(px(64.0)).flex().items_center().children(items))
    }

    /// The list panel: chat list or one secondary surface, at
    /// `width` in two-pane mode or flexing full-width in
    /// single-pane. The modules paint their fixed 440 pt; the
    /// wrapper clips or pads, never reflows them.
    fn panel(&mut self, theme: Theme, width: Option<f32>, cx: &mut Context<Self>) -> Div {
        let content = match self.destination {
            Destination::Chats => chat_list::render(
                theme,
                &self.model,
                &self.chat_list_state,
                cx,
                Self::on_chat_list_action,
            ),
            Destination::Surface(surface) => {
                crate::surfaces::render(surface, self.scheme.is_dark())
            }
        };
        let wrapper = div()
            .h_full()
            .overflow_hidden()
            .bg(theme.colors.bg_panel.gpui())
            .when(self.destination == Destination::Surface(Surface::Calls), |panel| {
                panel.key_context(CONTEXT_CALL)
            })
            .child(content);
        match width {
            Some(width) => wrapper.w(px(width)).flex_none(),
            None => wrapper.flex_1(),
        }
    }

    fn conversation_column(&mut self, theme: Theme, cx: &mut Context<Self>) -> Div {
        let chat = self.open_chat.and_then(|id| self.model.chat(id));
        let mut pane = Conversation::new(
            theme,
            chat,
            self.rows.clone(),
            self.list_state.clone(),
        );
        pane.show_scroll_pill = conversation::should_show_scroll_pill(&self.list_state);
        let column = div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.colors.bg_chat.gpui())
            .child(pane.render(cx, Self::on_conversation_action));
        if chat.is_some() {
            column.child(
                div()
                    .flex_none()
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s2))
                    .bg(theme.colors.bg_panel.gpui())
                    .child(self.composer.clone()),
            )
        } else {
            column
        }
    }

    /// The info drawer element, built from the open chat's
    /// real loaded data; unloaded rows stay empty states
    /// inside the dock, never invented here.
    fn drawer(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<Div> {
        let chat = self.open_chat.and_then(|id| self.model.chat(id))?;
        let messages = self.model.messages_for(chat.id);
        let counts = MediaCounts {
            media: messages.iter().filter(|m| m.kind == MessageKind::Image).count(),
            links: messages.iter().filter(|m| m.body.contains("http")).count(),
            docs: messages
                .iter()
                .filter(|m| m.kind == MessageKind::Document)
                .count(),
        };
        let tab = match self.drawer_subpage {
            InfoSubpage::Media(tab) => tab,
            _ => MediaTab::Media,
        };
        let gallery_owned: Vec<(String, String)> = messages
            .iter()
            .filter(|message| match tab {
                MediaTab::Media => message.kind == MessageKind::Image,
                MediaTab::Links => message.body.contains("http"),
                MediaTab::Docs => message.kind == MessageKind::Document,
            })
            .map(|message| {
                (
                    message.preview(),
                    crate::model::format_clock(message.sent_at),
                )
            })
            .collect();
        let gallery: Vec<GalleryItem<'_>> = gallery_owned
            .iter()
            .map(|(title, subtitle)| GalleryItem { title, subtitle })
            .collect();
        let starred_owned: Vec<(String, String, String)> = messages
            .iter()
            .filter(|message| message.starred)
            .rev()
            .map(|message| {
                let sender = match &message.sender {
                    Sender::Me => "You".to_owned(),
                    Sender::Other(name) => name.clone(),
                };
                (
                    sender,
                    crate::model::format_clock(message.sent_at),
                    message.preview(),
                )
            })
            .collect();
        let starred: Vec<StarredEntry<'_>> = starred_owned
            .iter()
            .map(|(sender, meta, snippet)| StarredEntry { sender, meta, snippet })
            .collect();
        let members: Vec<Member<'_>> = if chat.is_group() {
            chat.subtitle
                .split(", ")
                .map(|name| Member { name, subtitle: "", admin: false })
                .collect()
        } else {
            Vec::new()
        };
        let mut props = InfoDockProps::new(theme, chat);
        props.subpage = self.drawer_subpage;
        props.counts = counts;
        props.gallery_items = &gallery;
        props.starred = &starred;
        props.members = &members;
        props.disappearing = self
            .disappearing
            .get(&chat.id)
            .copied()
            .unwrap_or_default();
        props.locked = self.locked_chats.contains(&chat.id);
        props.blocked = self.blocked_chats.contains(&chat.id);
        Some(info_dock::render(&props, cx, Self::on_info_action))
    }

    /// Conversation plus drawer in the zone beside the panel:
    /// push column at desktop widths (the conversation wraps
    /// narrower), overlay only under the conversation minimum.
    fn conversation_zone(&mut self, theme: Theme, cx: &mut Context<Self>) -> Div {
        let zone_width =
            platform::conversation_zone_width(self.platform.window.width, self.platform.mode);
        let placement = platform::drawer_layout(
            zone_width,
            self.platform.mode,
            self.platform.drawer_open && self.open_chat.is_some(),
        );
        let zone = div()
            .relative()
            .flex_1()
            .h_full()
            .flex()
            .child(self.conversation_column(theme, cx));
        match placement {
            DrawerPlacement::Closed => zone,
            DrawerPlacement::Push { width } => match self.drawer(theme, cx) {
                Some(dock) => zone.child(
                    div()
                        .w(px(width))
                        .h_full()
                        .flex_none()
                        .overflow_hidden()
                        .child(dock),
                ),
                None => zone,
            },
            DrawerPlacement::Overlay { width } | DrawerPlacement::FullScreen { width } => {
                match self.drawer(theme, cx) {
                    Some(dock) => zone.child(
                        div()
                            .absolute()
                            .top(px(0.0))
                            .right(px(0.0))
                            .w(px(width))
                            .h_full()
                            .overflow_hidden()
                            .child(dock),
                    ),
                    None => zone,
                }
            }
        }
    }

    /// The single-pane page: drawer, conversation (with a back
    /// rail the conversation module does not paint), or panel.
    fn single_pane_page(&mut self, theme: Theme, cx: &mut Context<Self>) -> Div {
        if self.platform.drawer_open && self.open_chat.is_some() {
            if let Some(dock) = self.drawer(theme, cx) {
                return div()
                    .flex_1()
                    .h_full()
                    .overflow_hidden()
                    .bg(theme.colors.bg_panel.gpui())
                    .child(dock);
            }
        }
        if self.mobile_page == MobilePage::Conversation && self.open_chat.is_some() {
            let colors = theme.colors;
            return div()
                .flex_1()
                .h_full()
                .flex()
                .child(
                    div()
                        .w(px(48.0))
                        .h_full()
                        .flex_none()
                        .flex()
                        .flex_col()
                        .items_center()
                        .pt(px(theme.spacing.s3))
                        .bg(colors.bg_panel.gpui())
                        .child(
                            div()
                                .id("shell-back")
                                .role(gpui::Role::Button)
                                .aria_label("Back to chats")
                                .size(px(40.0))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(colors.text_secondary.gpui())
                                .text_size(px(theme.type_scale.heading))
                                .cursor_pointer()
                                .hover(move |style| style.bg(colors.bg_search.gpui()))
                                .child("\u{2039}")
                                .on_click(cx.listener(|shell, _event, _window, cx| {
                                    shell.mobile_page = MobilePage::Panel;
                                    shell.pending_focus = PendingFocus::Shell;
                                    cx.notify();
                                })),
                        ),
                )
                .child(self.conversation_column(theme, cx));
        }
        div().flex_1().h_full().flex().child(self.panel(theme, None, cx))
    }

    // -- overlays -----------------------------------------------------------

    fn menu_overlay(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let kind = self.menu?;
        let items = self.menu_items(kind);
        let surface = if matches!(kind, MenuKind::Message(_)) {
            primitives::context_menu(
                theme,
                &self.context_menu_state,
                &items,
                240.0,
                "shell-context-menu",
                cx,
                Self::on_menu_pick,
            )
        } else {
            primitives::menu(
                theme,
                &self.menu_state,
                &items,
                240.0,
                "shell-menu",
                cx,
                Self::on_menu_pick,
            )
        };
        let wrapped = div()
            .id("shell-menu-dismiss")
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|shell, _event, _window, cx| {
                    shell.close_menu();
                    cx.notify();
                }),
            )
            .child(surface);
        Some(
            deferred(
                anchored()
                    .position(point(px(self.menu_origin.0), px(self.menu_origin.1)))
                    .snap_to_window_with_margin(px(8.0))
                    .child(wrapped),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    fn dialog_overlay(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let kind = self.dialog.clone()?;
        let element = match kind {
            DialogKind::Confirm { title, body, confirm_label, danger, .. } => div()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .child(primitives::dialog(
                    theme,
                    &title,
                    &body,
                    "Cancel",
                    &confirm_label,
                    danger,
                    cx,
                    Self::on_dialog_action,
                )),
            DialogKind::Shortcuts => self.shortcuts_dialog(theme, cx),
        };
        Some(deferred(element).with_priority(3).into_any_element())
    }

    fn shortcuts_dialog(&mut self, theme: Theme, cx: &mut Context<Self>) -> Div {
        let colors = theme.colors;
        let rows: Vec<_> = platform::SHORTCUTS
            .iter()
            .map(|shortcut| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .py(px(theme.spacing.s1_5))
                    .child(
                        div()
                            .text_size(px(theme.type_scale.body2))
                            .text_color(colors.text_primary.gpui())
                            .child(shortcut_label(shortcut.action)),
                    )
                    .child(
                        div()
                            .px(px(theme.spacing.s2))
                            .py(px(theme.spacing.half))
                            .rounded(px(theme.radius.micro))
                            .bg(colors.bg_search.gpui())
                            .text_size(px(theme.type_scale.caption))
                            .text_color(colors.text_secondary.gpui())
                            .child(shortcut.chord),
                    )
            })
            .collect();
        div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(colors.modal_backdrop.gpui())
            .child(
                primitives::surface(theme)
                    .w(px(560.0))
                    .max_h(px(560.0))
                    .p(px(theme.layout.dialog_padding))
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing.s3))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(theme.type_scale.dialog_title))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Keyboard shortcuts"),
                            )
                            .child(
                                div()
                                    .id("shortcuts-close")
                                    .role(gpui::Role::Button)
                                    .aria_label("Close")
                                    .size(px(32.0))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(colors.text_secondary.gpui())
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(colors.bg_search.gpui()))
                                    .child("\u{2715}")
                                    .on_click(cx.listener(|shell, _event, _window, cx| {
                                        shell.dialog = None;
                                        shell.dialog_state.close();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .id("shortcuts-scroll")
                            .flex_1()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .children(rows),
                    ),
            )
    }

    fn emoji_overlay(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if !self.emoji_open || self.open_chat.is_none() {
            return None;
        }
        const EMOJI: &[&str] = &[
            "\u{1f600}", "\u{1f602}", "\u{1f923}", "\u{1f60a}", "\u{1f60d}", "\u{1f618}",
            "\u{1f60e}", "\u{1f914}", "\u{1f622}", "\u{1f62d}", "\u{1f621}", "\u{1f64f}",
            "\u{1f44d}", "\u{1f44e}", "\u{1f44f}", "\u{1f525}", "\u{2764}", "\u{1f389}",
            "\u{1f440}", "\u{1f4af}", "\u{2705}", "\u{274c}", "\u{2b50}", "\u{1f319}",
        ];
        let cells: Vec<_> = EMOJI
            .iter()
            .enumerate()
            .map(|(index, emoji)| {
                let emoji = *emoji;
                div()
                    .id(("shell-emoji", index))
                    .size(px(40.0))
                    .rounded(px(theme.radius.small))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(22.0))
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.colors.bg_search.gpui()))
                    .child(emoji)
                    .on_click(cx.listener(move |shell, _event, window, cx| {
                        shell.composer.update(cx, |composer, cx| {
                            composer.insert_emoji(emoji, window, cx);
                        });
                    }))
            })
            .collect();
        Some(
            deferred(
                div()
                    .absolute()
                    .right(px(theme.spacing.s4))
                    .bottom(px(88.0))
                    .child(
                        primitives::surface(theme)
                            .w(px(352.0))
                            .p(px(theme.spacing.s3))
                            .flex()
                            .flex_wrap()
                            .children(cells),
                    ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    fn toast_overlay(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let toast = self.toasts.current()?.clone();
        Some(
            deferred(
                div()
                    .absolute()
                    .left(px(0.0))
                    .bottom(px(0.0))
                    .w_full()
                    .child(primitives::toast(theme, &toast, cx, Self::on_toast_action)),
            )
            .with_priority(4)
            .into_any_element(),
        )
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Window bounds are the layout truth: mirror them into
        // the platform state, then paint the mode they imply.
        let viewport = window.viewport_size();
        self.platform
            .on_resize(f32::from(viewport.width), f32::from(viewport.height));
        if self.toasts.tick(self.now_ms()) {
            self.toast_undo = None;
        }
        match std::mem::take(&mut self.pending_focus) {
            PendingFocus::None => {}
            PendingFocus::Shell => window.focus(&self.focus_handle, cx),
            PendingFocus::Composer => {
                let handle = gpui::Focusable::focus_handle(self.composer.read(cx), cx);
                window.focus(&handle, cx);
            }
        }

        let theme = self.theme();
        let mode = self.platform.mode;
        let body = match mode {
            LayoutMode::TwoPane => {
                let panel_width = platform::list_panel_width(self.platform.window.width);
                div()
                    .size_full()
                    .flex()
                    .child(self.rail(theme, cx))
                    .child(self.panel(theme, Some(panel_width), cx))
                    .child(self.conversation_zone(theme, cx))
            }
            LayoutMode::SinglePane => div()
                .size_full()
                .flex()
                .child(self.rail(theme, cx))
                .child(self.single_pane_page(theme, cx)),
            LayoutMode::Portrait => {
                let page_is_panel = self.mobile_page == MobilePage::Panel
                    && !self.platform.drawer_open;
                let page = self.single_pane_page(theme, cx);
                let column = div().size_full().flex().flex_col().child(page);
                if page_is_panel {
                    column.child(self.bottom_bar(theme, cx))
                } else {
                    column
                }
            }
        };

        let mut root = div()
            .relative()
            .size_full()
            .bg(theme.colors.bg_app.gpui())
            .text_color(theme.colors.text_primary.gpui())
            .font_family("sans-serif")
            .key_context(CONTEXT_WORKSPACE)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_action(cx.listener(|s, _: &platform::NewChat, _w, cx| {
                s.shortcut(ShortcutAction::NewChat, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::NewGroup, _w, cx| {
                s.shortcut(ShortcutAction::NewGroup, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::NextChat, _w, cx| {
                s.shortcut(ShortcutAction::NextChat, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::PrevChat, _w, cx| {
                s.shortcut(ShortcutAction::PrevChat, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::CloseChat, _w, cx| {
                s.shortcut(ShortcutAction::CloseChat, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::ToggleArchive, _w, cx| {
                s.shortcut(ShortcutAction::ToggleArchive, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::TogglePin, _w, cx| {
                s.shortcut(ShortcutAction::TogglePin, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::ToggleMute, _w, cx| {
                s.shortcut(ShortcutAction::ToggleMute, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::MarkUnread, _w, cx| {
                s.shortcut(ShortcutAction::MarkUnread, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::BlockChat, _w, cx| {
                s.shortcut(ShortcutAction::BlockChat, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::FocusSearch, _w, cx| {
                s.shortcut(ShortcutAction::FocusSearch, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::SearchChat, _w, cx| {
                s.shortcut(ShortcutAction::SearchChat, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::OpenSettings, _w, cx| {
                s.shortcut(ShortcutAction::OpenSettings, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::ProfileAbout, _w, cx| {
                s.shortcut(ShortcutAction::ProfileAbout, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::ChatInfo, _w, cx| {
                s.shortcut(ShortcutAction::ChatInfo, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::AttachOptions, _w, cx| {
                s.shortcut(ShortcutAction::AttachOptions, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::EmojiPanel, _w, cx| {
                s.shortcut(ShortcutAction::EmojiPanel, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::StickerPanel, _w, cx| {
                s.shortcut(ShortcutAction::StickerPanel, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::VoiceSpeedUp, _w, cx| {
                s.shortcut(ShortcutAction::VoiceSpeedUp, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::VoiceSpeedDown, _w, cx| {
                s.shortcut(ShortcutAction::VoiceSpeedDown, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::SendPtt, _w, cx| {
                s.shortcut(ShortcutAction::SendPtt, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::EditLastMessage, _w, cx| {
                s.shortcut(ShortcutAction::EditLastMessage, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::CallCamera, _w, cx| {
                s.shortcut(ShortcutAction::CallCamera, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::CallMute, _w, cx| {
                s.shortcut(ShortcutAction::CallMute, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::CallHand, _w, cx| {
                s.shortcut(ShortcutAction::CallHand, cx)
            }))
            .on_action(cx.listener(|s, _: &platform::CallEnd, _w, cx| {
                s.shortcut(ShortcutAction::CallEnd, cx)
            }))
            .child(body);
        if let Some(overlay) = self.emoji_overlay(theme, cx) {
            root = root.child(overlay);
        }
        if let Some(overlay) = self.menu_overlay(theme, cx) {
            root = root.child(overlay);
        }
        if let Some(overlay) = self.dialog_overlay(theme, cx) {
            root = root.child(overlay);
        }
        if let Some(overlay) = self.toast_overlay(theme, cx) {
            root = root.child(overlay);
        }
        root
    }
}

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

fn scheme_of(theme: crate::model::Theme) -> Scheme {
    match theme {
        crate::model::Theme::Dark => Scheme::Dark,
        crate::model::Theme::Light => Scheme::Light,
    }
}

/// The chat `delta` steps from `current` in the visible
/// order, wrapping at both ends; the first chat when nothing
/// is open or the open chat left the visible set.
fn stepped_chat(visible: &[ChatId], current: Option<ChatId>, delta: i32) -> Option<ChatId> {
    if visible.is_empty() {
        return None;
    }
    let Some(position) = current.and_then(|id| visible.iter().position(|chat| *chat == id))
    else {
        return visible.first().copied();
    };
    let len = visible.len() as i32;
    let next = (position as i32 + delta).rem_euclid(len) as usize;
    Some(visible[next])
}

fn badge_disc(theme: Theme, count: u32) -> Div {
    div()
        .min_w(px(18.0))
        .h(px(18.0))
        .px(px(theme.spacing.s1))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.colors.badge_bg.gpui())
        .text_color(theme.colors.badge_text.gpui())
        .text_size(px(theme.type_scale.caption))
        .font_weight(FontWeight::SEMIBOLD)
        .child(if count > 99 { "99+".to_owned() } else { count.to_string() })
}

/// Display label for one registry shortcut, in the dialog's
/// voice; the registry's `label_key` stays the i18n handle.
fn shortcut_label(action: ShortcutAction) -> &'static str {
    match action {
        ShortcutAction::NewChat => "New chat",
        ShortcutAction::NewGroup => "New group",
        ShortcutAction::NextChat => "Next chat",
        ShortcutAction::PrevChat => "Previous chat",
        ShortcutAction::CloseChat => "Close chat",
        ShortcutAction::ToggleArchive => "Archive chat",
        ShortcutAction::TogglePin => "Pin chat",
        ShortcutAction::ToggleMute => "Mute chat",
        ShortcutAction::MarkUnread => "Mark as unread",
        ShortcutAction::BlockChat => "Block chat",
        ShortcutAction::FocusSearch => "Search",
        ShortcutAction::SearchChat => "Search in chat",
        ShortcutAction::OpenSettings => "Settings",
        ShortcutAction::ProfileAbout => "Profile and about",
        ShortcutAction::ChatInfo => "Chat info",
        ShortcutAction::AttachOptions => "Attach",
        ShortcutAction::EmojiPanel => "Emoji panel",
        ShortcutAction::StickerPanel => "Sticker panel",
        ShortcutAction::VoiceSpeedUp => "Voice speed up",
        ShortcutAction::VoiceSpeedDown => "Voice speed down",
        ShortcutAction::SendPtt => "Send voice message",
        ShortcutAction::EditLastMessage => "Edit last message",
        ShortcutAction::CallCamera => "Call camera",
        ShortcutAction::CallMute => "Call mute",
        ShortcutAction::CallHand => "Raise hand",
        ShortcutAction::CallEnd => "End call",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stepping_wraps_and_recovers() {
        let visible = [ChatId(1), ChatId(2), ChatId(3)];
        assert_eq!(stepped_chat(&visible, Some(ChatId(1)), 1), Some(ChatId(2)));
        assert_eq!(stepped_chat(&visible, Some(ChatId(3)), 1), Some(ChatId(1)));
        assert_eq!(stepped_chat(&visible, Some(ChatId(1)), -1), Some(ChatId(3)));
        assert_eq!(stepped_chat(&visible, None, 1), Some(ChatId(1)));
        assert_eq!(stepped_chat(&visible, Some(ChatId(9)), 1), Some(ChatId(1)));
        assert_eq!(stepped_chat(&[], Some(ChatId(1)), 1), None);
    }

    #[test]
    fn scheme_follows_model_theme() {
        assert_eq!(scheme_of(crate::model::Theme::Dark), Scheme::Dark);
        assert_eq!(scheme_of(crate::model::Theme::Light), Scheme::Light);
    }

    #[test]
    fn every_shortcut_has_a_label() {
        for shortcut in platform::SHORTCUTS {
            assert!(!shortcut_label(shortcut.action).is_empty());
        }
    }

    #[test]
    fn bottom_bar_is_the_native_five() {
        let bottom: Vec<&str> = NAV_ITEMS
            .iter()
            .filter(|item| item.bottom_bar)
            .map(|item| item.label)
            .collect();
        assert_eq!(bottom, ["Chats", "Status", "Communities", "Calls"]);
    }
}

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
//! destination: a [`Surface`], the deep settings pages, the
//! business tools, or the media gallery. The connect screen
//! takes the whole window, and the account switcher, bug
//! center, attach picker and its sub-pickers stand as
//! overlays. The rail and the bottom bar are the same
//! destination list painted two ways, so they cannot drift.
//! Navigation labels resolve through `i18n` in the shell's
//! [`Locale`]; the deep modules keep their own source-locale
//! wording until their string tables land, except `connect`,
//! whose [`ConnectStrings`] fields the shell overrides from
//! the catalog where a key exists. Icon controls stamp their
//! accessibility node through `a11y` constructors, and Tab
//! walks the `a11y` focus registry the shell rebuilds each
//! frame from the destinations and overlays standing open.
//!
//! Data comes from [`DemoBackend`] behind the `BackendPort`
//! contract: reads snapshot through `backend.model()` for
//! the surfaces sliced against [`DemoModel`], mutations the
//! port covers go through the port, and its events drain
//! once per frame into connection, scheme and row refresh.
//! Model-only UI state the port does not model yet (filter,
//! search, drafts, star, reaction, selection) mutates
//! through one documented swap helper, never a second model
//! copy, so the backend stays the single source.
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
//! actions with no backing transition yet (calls, group
//! creation, file and camera pickers, business saves, sends
//! of location/contact/poll/event payloads, external help
//! pages, block/clear/delete-chat) say so in a toast instead
//! of pretending to work. The demo backend carries no
//! business data, so the business pages paint their native
//! empty and unavailable states, never invented products,
//! orders or balances; the connect screen stands in demo
//! mode with no QR payload, because no live session exists
//! to issue one. UNVERIFIED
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

use crate::a11y::{self, FocusEntry, FocusGroup, FocusRegistry};
use crate::backend::{BackendEvent, BackendPort, DemoBackend};
use crate::business::{self, BusinessAction, BusinessState};
use crate::chat_list::{self, ChatListAction, ChatListState};
use crate::connect::{self, ConnectAction, ConnectStrings, ConnectionState};
use crate::composer_view::{self, ComposerEvent, ComposerView, MentionCandidate};
use crate::conversation::{
    self, Conversation, ConversationAction, ConversationRow,
};
use crate::i18n::{self, Locale};
use crate::info_dock::{
    self, Disappearing, GalleryItem, InfoAction, InfoDockProps, InfoSubpage, MediaCounts,
    MediaTab, Member, StarredEntry,
};
use crate::media::{self, AttachKind, GalleryState, MediaAction, PickerState, PickerTab};
use crate::model::{
    ChatFilter, ChatId, ChatKind, DemoModel, MessageId, MessageKind, Privacy, Sender,
};
use crate::platform::{
    self, DrawerPlacement, IssueFilter, LayoutMode, Platform, ShortcutAction,
    ShortcutDecision, ShortcutGate, WindowPlacement, WindowSize, CONTEXT_CALL,
    CONTEXT_WORKSPACE,
};
use crate::primitives::{
    self, ContextMenuState, DialogAction, DialogState, MenuItem, MenuState, NavKey, ToastKind,
    ToastState,
};
use crate::settings_deep::{
    self, LanguageChoice, SettingsAction, SettingsDeepState, ThemeChoice,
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
    /// Business tools and their drilled pages, in the panel.
    Business,
    /// The connect screen, whole window. A demo session can
    /// leave it; a live pairing gate would hold it through
    /// the shortcut gate's connect flag.
    Connect,
}

/// One rail / bottom-bar entry. The two bars paint this same
/// list, so a destination can never exist on one and not the
/// other.
#[derive(Debug, Clone, Copy)]
struct NavItem {
    destination: Destination,
    /// Catalog key for the visible and accessible label.
    label_key: &'static str,
    /// Source-locale label for destinations the core catalog
    /// subset has not copied a key for yet; the key wins
    /// whenever the catalog carries it.
    fallback: &'static str,
    glyph: &'static str,
    id: &'static str,
    /// Show in the phone bottom bar (the native five).
    bottom_bar: bool,
}

impl NavItem {
    fn label(self, locale: Locale) -> &'static str {
        i18n::try_t(self.label_key, locale).unwrap_or(self.fallback)
    }
}

const NAV_ITEMS: &[NavItem] = &[
    NavItem {
        destination: Destination::Chats,
        label_key: "nav.chats",
        fallback: "Chats",
        glyph: "\u{25eb}",
        id: "nav-chats",
        bottom_bar: true,
    },
    NavItem {
        destination: Destination::Surface(Surface::Status),
        label_key: "status.title",
        fallback: "Status",
        glyph: "\u{25c9}",
        id: "nav-status",
        bottom_bar: true,
    },
    NavItem {
        destination: Destination::Surface(Surface::Channels),
        label_key: "nav.channels",
        fallback: "Channels",
        glyph: "\u{25ce}",
        id: "nav-channels",
        bottom_bar: false,
    },
    NavItem {
        destination: Destination::Surface(Surface::Communities),
        label_key: "nav.communities",
        fallback: "Communities",
        glyph: "\u{25cd}",
        id: "nav-communities",
        bottom_bar: true,
    },
    NavItem {
        destination: Destination::Surface(Surface::Calls),
        label_key: "nav.calls",
        fallback: "Calls",
        glyph: "\u{260e}",
        id: "nav-calls",
        bottom_bar: true,
    },
    NavItem {
        destination: Destination::Surface(Surface::Media),
        label_key: "profile.media",
        fallback: "Media",
        glyph: "\u{25a3}",
        id: "nav-media",
        bottom_bar: false,
    },
    NavItem {
        destination: Destination::Business,
        label_key: "business.tools",
        fallback: "Business tools",
        glyph: "\u{25a6}",
        id: "nav-business",
        bottom_bar: false,
    },
    NavItem {
        destination: Destination::Surface(Surface::Search),
        label_key: "profile.search",
        fallback: "Search",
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

/// Which painted text field the shell's keyboard edits. The
/// deep modules paint values and ask for focus; the shell
/// owns the typing, one target at a time, exactly as it
/// already did for the chat-list search pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum TextTarget {
    #[default]
    None,
    ChatSearch,
    SettingsSearch,
    GallerySearch,
    PickerSearch,
    BusinessCatalogSearch,
    BusinessOrdersSearch,
    BugSearch,
    LocationSearch,
    ContactSearch,
}

/// Which attach sub-picker stands over the conversation.
/// The attach menu itself is `attach_state.open`; picking a
/// row that opens a picker swaps the menu for that picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MediaOverlay {
    Location,
    Contacts,
    Poll,
    Event,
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
    backend: DemoBackend,
    scheme: Scheme,
    locale: Locale,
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
    text_target: TextTarget,
    settings_state: SettingsDeepState,
    settings_search: String,
    business_state: BusinessState,
    business_catalog: business::CatalogData,
    business_profile: business::ProfileLoad,
    business_payments: business::PaymentsAvailability,
    gallery_state: GalleryState,
    picker_state: PickerState,
    attach_state: media::AttachState,
    media_overlay: Option<MediaOverlay>,
    media_focused: Option<media::FieldId>,
    location_state: media::LocationState,
    contact_state: media::ContactState,
    poll_draft: media::PollDraft,
    event_draft: media::EventDraft,
    connection: ConnectionState,
    banner_dismissed: bool,
    phone_form: connect::PhoneForm,
    ceremony: connect::PasskeyCeremony,
    account_open: bool,
    bug_open: bool,
    bug_filter: IssueFilter,
    bug_query: String,
    bug_expanded: Option<usize>,
    focus_registry: FocusRegistry,
    focus_stop: Option<String>,
    focus_return: Option<String>,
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
    /// Emoji picked in the media picker, inserted on the
    /// next frame: the handler has no `Window`, the
    /// composer insertion needs one.
    pending_emoji: Option<String>,
    started: Instant,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let backend = DemoBackend::demo();
        let scheme = scheme_of(backend.model().settings.theme);
        let open_chat = backend.model().visible_chats().first().map(|chat| chat.id);
        let settings_state = settings_seed(backend.model());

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
            backend,
            scheme,
            locale: Locale::default(),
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
            text_target: TextTarget::None,
            settings_state,
            settings_search: String::new(),
            business_state: BusinessState::default(),
            // Landed and empty: the demo backend has no
            // catalog to fetch, so the page paints its empty
            // state instead of loading forever.
            business_catalog: business::CatalogData {
                collections: Some(Vec::new()),
                landed: true,
                ..business::CatalogData::default()
            },
            business_profile: business::ProfileLoad::NotBusiness,
            business_payments: business::PaymentsAvailability::Unavailable(
                "Payments are not available in this build".to_owned(),
            ),
            gallery_state: GalleryState::global(),
            picker_state: PickerState::default(),
            attach_state: media::AttachState::default(),
            media_overlay: None,
            media_focused: None,
            location_state: media::LocationState::default(),
            contact_state: media::ContactState::default(),
            poll_draft: media::PollDraft::default(),
            event_draft: media::EventDraft::default(),
            connection: ConnectionState::Online,
            banner_dismissed: false,
            phone_form: connect::PhoneForm::default(),
            ceremony: connect::PasskeyCeremony::default(),
            account_open: false,
            bug_open: false,
            bug_filter: IssueFilter::default(),
            bug_query: String::new(),
            bug_expanded: None,
            focus_registry: FocusRegistry::new(),
            focus_stop: Some("nav-chats".to_owned()),
            focus_return: None,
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
            pending_emoji: None,
            started: Instant::now(),
            _subscriptions: subscriptions,
        };
        // The demo session stands linked; the connect screen
        // is reachable for inspection but holds no gate.
        shell.platform.connect.linked();
        if let Some(id) = open_chat {
            shell.with_model_mut(|model| model.select_chat(id));
        }
        shell.drain_backend_events();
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

    /// The model every surface reads, owned by the backend.
    fn model(&self) -> &DemoModel {
        self.backend.model()
    }

    /// Mutate model-only UI state the port does not model
    /// yet (filter, search, drafts, star, reaction,
    /// selection). The model leaves the backend and returns
    /// in the same call; queued events drain first and the
    /// fresh backend's synthetic `Connected` is dropped, so
    /// no event is invented or lost. Everything the port
    /// covers goes through the port instead.
    fn with_model_mut<R>(&mut self, edit: impl FnOnce(&mut DemoModel) -> R) -> R {
        self.drain_backend_events();
        let mut model = std::mem::take(&mut self.backend).into_model();
        let out = edit(&mut model);
        self.backend = DemoBackend::from_model(model);
        let _ = self.backend.drain_events();
        out
    }

    /// Route queued backend events into shell state. Called
    /// once per frame and before the model swap above.
    fn drain_backend_events(&mut self) {
        let mut refresh = false;
        for event in self.backend.drain_events() {
            match event {
                BackendEvent::Connected => {
                    self.connection = ConnectionState::Online;
                    self.banner_dismissed = false;
                }
                BackendEvent::Disconnected => {
                    self.connection = ConnectionState::Offline;
                    self.banner_dismissed = false;
                }
                BackendEvent::SettingsChanged(settings) => {
                    self.scheme = scheme_of(settings.theme);
                }
                BackendEvent::MessageReceived(message) => {
                    refresh |= Some(message.chat_id) == self.open_chat;
                }
                BackendEvent::MessageSent { chat_id, .. }
                | BackendEvent::MessageDeleted { chat_id, .. } => {
                    refresh |= Some(chat_id) == self.open_chat;
                }
                BackendEvent::ChatUpserted(_)
                | BackendEvent::StatusSeen(_)
                | BackendEvent::ChannelUpdated(_)
                | BackendEvent::CommunityUpdated(_) => {}
            }
        }
        if refresh {
            self.refresh_rows(RowsRefresh::Reset);
        }
    }

    /// A catalog label in the shell locale, falling back to
    /// the source wording for keys the core subset lacks.
    fn label(&self, key: &str, fallback: &'static str) -> &'static str {
        i18n::try_t(key, self.locale).unwrap_or(fallback)
    }

    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    // -- conversation snapshot -------------------------------------------

    fn refresh_rows(&mut self, refresh: RowsRefresh) {
        let old_len = self.rows.len();
        let rows = match self.open_chat.and_then(|id| self.model().chat(id)) {
            Some(chat) => {
                let messages = self.model().messages_for(chat.id);
                conversation::build_rows(chat, &messages, self.model().now_minutes(), None)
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
            .map(|id| self.model().draft(id).to_owned())
            .unwrap_or_default();
        let mentions = self.mention_candidates();
        self.composer.update(cx, |composer, cx| {
            composer.set_scheme(scheme, cx);
            composer.set_text(&draft, cx);
            composer.set_mentions(mentions, cx);
        });
    }

    fn mention_candidates(&self) -> Vec<MentionCandidate> {
        let Some(chat) = self.open_chat.and_then(|id| self.model().chat(id)) else {
            return Vec::new();
        };
        if !chat.is_group() {
            return Vec::new();
        }
        let mut names: Vec<String> = Vec::new();
        for message in self.model().messages_for(chat.id) {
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
            self.with_model_mut(|model| model.set_draft(id, &text));
        }
    }

    // -- navigation -------------------------------------------------------

    fn go(&mut self, destination: Destination, cx: &mut Context<Self>) {
        self.destination = destination;
        self.mobile_page = MobilePage::Panel;
        // The settings root search paints a query but has
        // no focus action; the shell edits it while the
        // settings panel stands and the root holds focus.
        self.text_target = if destination == Destination::Surface(Surface::Settings) {
            TextTarget::SettingsSearch
        } else {
            TextTarget::None
        };
        self.close_menu();
        self.account_open = false;
        self.attach_state.close();
        self.media_overlay = None;
        // Focus lands on the destination's own nav stop, so
        // Tab continues from where the user just navigated.
        self.focus_stop = nav_id(destination).map(str::to_owned);
        self.pending_focus = PendingFocus::Shell;
        cx.notify();
    }

    fn activate_chat(&mut self, id: ChatId, cx: &mut Context<Self>) {
        self.save_draft(cx);
        if !self.with_model_mut(|model| model.select_chat(id)) {
            return;
        }
        self.open_chat = Some(id);
        self.destination = Destination::Chats;
        self.mobile_page = MobilePage::Conversation;
        self.drawer_subpage = InfoSubpage::Root;
        self.text_target = TextTarget::None;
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
        let mut settings = self.backend.settings();
        settings.theme = match settings.theme {
            crate::model::Theme::Dark => crate::model::Theme::Light,
            crate::model::Theme::Light => crate::model::Theme::Dark,
        };
        let _ = self.backend.update_settings(settings);
        self.drain_backend_events();
        self.settings_state.theme_choice = match self.scheme {
            Scheme::Dark => ThemeChoice::Dark,
            Scheme::Light => ThemeChoice::Light,
        };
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
                    let _ = self.backend.set_archived(id, was_archived);
                }
                Undo::Muted(id, was_muted) => {
                    let _ = self.backend.set_muted(id, was_muted);
                }
            }
        }
        cx.notify();
    }

    // -- menus and dialogs --------------------------------------------------

    fn menu_items(&self, kind: MenuKind) -> Vec<MenuItem> {
        match kind {
            MenuKind::ListKebab => vec![
                MenuItem::new(self.label("chats.new_group", "New group")),
                MenuItem::new(self.label("profile.starred_messages", "Starred messages")),
                MenuItem::new(self.label("business.tools", "Business tools")),
                MenuItem::new(self.label("profile.media", "Media, links and docs")),
                MenuItem::separator(),
                MenuItem::new(if self.scheme.is_dark() { "Theme: Dark" } else { "Theme: Light" }),
                MenuItem::new(self.label("settings.panel_shortcuts", "Keyboard shortcuts")),
                MenuItem::new(self.label("nav.settings", "Settings")),
                MenuItem::new(self.label("connect.linked_devices", "Linked devices")),
                MenuItem::new(self.label("settings.about", "About")),
            ],
            MenuKind::ConversationMore => {
                let group = self
                    .open_chat
                    .and_then(|id| self.model().chat(id))
                    .is_some_and(|chat| chat.is_group());
                let muted = self
                    .open_chat
                    .and_then(|id| self.model().chat(id))
                    .is_some_and(|chat| chat.muted);
                vec![
                    MenuItem::new(if group {
                        self.label("profile.group_info", "Group info")
                    } else {
                        self.label("profile.contact_info", "Contact info")
                    }),
                    MenuItem::new(self.label("profile.search", "Search")),
                    MenuItem::new(if muted {
                        "Unmute notifications"
                    } else {
                        "Mute notifications"
                    }),
                    MenuItem::separator(),
                    MenuItem::new(self.label("profile.clear_chat", "Clear chat")),
                    MenuItem::danger(if group { "Exit group" } else { "Block" }),
                ]
            }
            MenuKind::Message(id) => {
                let starred = self.message_starred(id);
                vec![
                    MenuItem::new("React \u{2764}"),
                    MenuItem::new(if starred { "Unstar" } else { "Star" }),
                    MenuItem::new(self.label("common.copy", "Copy")),
                    MenuItem::separator(),
                    MenuItem::danger(self.label("common.delete", "Delete")),
                ]
            }
        }
    }

    fn message_starred(&self, id: MessageId) -> bool {
        self.open_chat.is_some_and(|chat_id| {
            self.model()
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
        };
        self.menu_origin = primitives::clamp_origin(x, y, 240.0, height, viewport, 8.0);
        self.focus_return = self.focus_stop.clone();
        self.focus_stop = Some("shell-menu".to_owned());
        self.menu = Some(kind);
        self.menu_state.open_pointer();
        self.context_menu_state.open_at(self.menu_origin.0, self.menu_origin.1);
        self.pending_focus = PendingFocus::Shell;
        cx.notify();
    }

    fn close_menu(&mut self) {
        if self.menu.is_some() {
            self.focus_stop = self.focus_return.take().or_else(|| self.focus_stop.clone());
        }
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
            (MenuKind::ListKebab, 2) => self.go(Destination::Business, cx),
            (MenuKind::ListKebab, 3) => {
                self.gallery_state = GalleryState::global();
                self.go(Destination::Surface(Surface::Media), cx);
            }
            (MenuKind::ListKebab, 5) => self.toggle_scheme(cx),
            (MenuKind::ListKebab, 6) => self.open_dialog(DialogKind::Shortcuts, cx),
            (MenuKind::ListKebab, 7) => self.go(Destination::Surface(Surface::Settings), cx),
            (MenuKind::ListKebab, 8) => self.go(Destination::Connect, cx),
            (MenuKind::ListKebab, 9) => self.go(Destination::Surface(Surface::About), cx),
            (MenuKind::ConversationMore, 0) => self.toggle_drawer(cx),
            (MenuKind::ConversationMore, 1) => {
                self.go(Destination::Surface(Surface::Search), cx)
            }
            (MenuKind::ConversationMore, 2) => self.toggle_mute_open(cx),
            (MenuKind::ConversationMore, 4) => self.confirm_open_chat(ConfirmAction::ClearChat, cx),
            (MenuKind::ConversationMore, 5) => {
                let group = self
                    .open_chat
                    .and_then(|id| self.model().chat(id))
                    .is_some_and(|chat| chat.is_group());
                if group {
                    self.confirm_open_chat(ConfirmAction::ExitGroup, cx);
                } else {
                    self.confirm_open_chat(ConfirmAction::BlockChat, cx);
                }
            }
            (MenuKind::Message(id), 0) => {
                self.with_model_mut(|model| model.toggle_reaction(id, '\u{2764}'));
                self.refresh_rows(RowsRefresh::Remeasure);
                cx.notify();
            }
            (MenuKind::Message(id), 1) => {
                self.with_model_mut(|model| model.toggle_starred(id));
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
            _ => {}
        }
    }

    fn message_body(&self, id: MessageId) -> Option<String> {
        let chat_id = self.open_chat?;
        self.model()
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
        self.focus_return = self.focus_stop.clone();
        self.focus_stop = Some("shell-dialog".to_owned());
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
        let Some(chat) = self.open_chat.and_then(|id| self.model().chat(id)) else {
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
                if self.backend.delete_message(id).is_ok() {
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
                self.with_model_mut(|model| model.set_filter(filter));
                cx.notify();
            }
            ChatListAction::OpenArchived => {
                self.with_model_mut(|model| model.set_filter(ChatFilter::Archived));
                cx.notify();
            }
            ChatListAction::NewChat => {
                self.destination = Destination::Chats;
                self.mobile_page = MobilePage::Panel;
                self.text_target = TextTarget::ChatSearch;
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
            }
            ChatListAction::OpenMenu => self.open_menu(MenuKind::ListKebab, cx),
            ChatListAction::FocusSearch => {
                self.search_text = self.model().search_query().to_owned();
                self.text_target = TextTarget::ChatSearch;
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
            }
            ChatListAction::ClearSearch => {
                self.search_text.clear();
                self.with_model_mut(|model| model.clear_search());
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
            InfoAction::OpenGalleryItem(index) => {
                // The dock lists this chat's media newest
                // first; the gallery opens scoped to the
                // chat, on that item in the viewer.
                if let Some(chat) = self.open_chat.and_then(|id| self.model().chat(id)) {
                    let (id, name) = (chat.id, chat.name.clone());
                    self.gallery_state = GalleryState::for_chat(id, name);
                    let items = self.media_items();
                    let item = items
                        .iter()
                        .filter(|item| item.chat == Some(id) && item.kind.viewable())
                        .nth(index)
                        .cloned();
                    if let Some(item) = &item {
                        self.gallery_state.open_viewer(item);
                    }
                    self.platform.drawer_open = false;
                    self.go(Destination::Surface(Surface::Media), cx);
                }
            }
            InfoAction::OpenMember(_) => {}
            InfoAction::ToggleFavorite => {
                if let Some(id) = self.open_chat {
                    let favorite =
                        self.model().chat(id).is_some_and(|chat| chat.favorite);
                    let _ = self.backend.set_favorite(id, !favorite);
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

    // -- deep settings ------------------------------------------------------

    /// Fold the settings pages' standing values back into
    /// the backend settings the model carries, and apply
    /// the two that change the shell itself: scheme and
    /// locale. Values with no model counterpart (wallpaper,
    /// renderer, audiences past last seen) stay in
    /// `settings_state` until a live adapter persists them.
    fn sync_settings(&mut self, cx: &mut Context<Self>) {
        let state = self.settings_state;
        let mut settings = self.backend.settings();
        settings.read_receipts = state.read_receipts;
        settings.enter_to_send = state.enter_to_send;
        settings.keep_chats_archived = state.keep_chats_archived;
        settings.notifications_enabled = state.show_notifications;
        settings.message_preview_in_notifications = state.notification_preview;
        settings.last_seen_privacy = state.last_seen.to_model();
        match state.theme_choice {
            ThemeChoice::Dark => settings.theme = crate::model::Theme::Dark,
            ThemeChoice::Light => settings.theme = crate::model::Theme::Light,
            // System has no probe in this shell yet; the
            // standing scheme stays rather than guessing.
            ThemeChoice::System => {}
        }
        let _ = self.backend.update_settings(settings);
        self.drain_backend_events();
        self.locale = match state.language {
            LanguageChoice::Indonesian => Locale::Id,
            LanguageChoice::English | LanguageChoice::System => Locale::En,
        };
        let scheme = self.scheme;
        self.composer.update(cx, |composer, cx| composer.set_scheme(scheme, cx));
    }

    fn on_settings_action(&mut self, action: SettingsAction, cx: &mut Context<Self>) {
        // Caller-owned effects first, where the shell has a
        // real surface or transition for them.
        match action {
            SettingsAction::Back if self.settings_state.page.parent().is_none() => {
                self.go(Destination::Chats, cx);
                return;
            }
            SettingsAction::ClearSearch => {
                self.settings_search.clear();
                cx.notify();
                return;
            }
            SettingsAction::UnblockContact(index) => {
                if let Some(id) = self.blocked_ids().get(index).copied() {
                    self.blocked_chats.remove(&id);
                }
                cx.notify();
                return;
            }
            SettingsAction::OpenLockedChat(index) => {
                if let Some(id) = self.locked_ids().get(index).copied() {
                    self.activate_chat(id, cx);
                }
                return;
            }
            SettingsAction::ReportBug => {
                self.open_bug_center(cx);
                return;
            }
            SettingsAction::LockNow => {
                self.go(Destination::Surface(Surface::Lock), cx);
                return;
            }
            SettingsAction::SetAudience { audience, .. } if audience.needs_list() => {
                // The choice settles in state; the contact
                // list picker it needs has no backend yet.
                self.settings_state.apply(action);
                self.sync_settings(cx);
                self.unavailable("Contact list picker", cx);
                return;
            }
            _ => {}
        }
        if self.settings_state.apply(action) {
            self.sync_settings(cx);
            cx.notify();
            return;
        }
        // Everything `apply` leaves to the caller and the
        // shell cannot run yet says so, by name.
        let what = match action {
            SettingsAction::EditProfile => "Profile editing",
            SettingsAction::EditAbout => "About editing",
            SettingsAction::ChangeNumber => "Change number",
            SettingsAction::TwoStepVerification => "Two-step verification",
            SettingsAction::RequestAccountInfo => "Account info report",
            SettingsAction::DeleteAccount => "Delete account",
            SettingsAction::BlockContact => "Block contact picker",
            SettingsAction::PickWallpaperPhoto => "Wallpaper photo picker",
            SettingsAction::BackUpNow => "Chat backup",
            SettingsAction::ExportChat => "Export chat",
            SettingsAction::ArchiveAllChats => "Archive all chats",
            SettingsAction::ClearAllChats => "Clear all chats",
            SettingsAction::DeleteAllChats => "Delete all chats",
            SettingsAction::SendTestNotification => "Test notification",
            SettingsAction::ManageStorage => "Manage storage",
            SettingsAction::OpenHelpCenter => "Help Center",
            SettingsAction::ContactUs => "Contact us",
            SettingsAction::OpenPrivacyPolicy => "Privacy Policy",
            SettingsAction::OpenTerms => "Terms",
            SettingsAction::OpenReleases => "Releases",
            SettingsAction::CheckForUpdates => "Update check",
            SettingsAction::EditGradientStop { .. } => "Gradient stop editing",
            SettingsAction::ChangeAppLockCode => "Change app lock code",
            _ => "Settings action",
        };
        self.unavailable(what, cx);
    }

    /// Blocked chat ids in the order the settings page
    /// lists them, so an index action resolves to the row
    /// the user tapped.
    fn blocked_ids(&self) -> Vec<ChatId> {
        let mut ids: Vec<ChatId> = self.blocked_chats.iter().copied().collect();
        ids.sort_by_key(|id| id.0);
        ids
    }

    fn locked_ids(&self) -> Vec<ChatId> {
        let mut ids: Vec<ChatId> = self.locked_chats.iter().copied().collect();
        ids.sort_by_key(|id| id.0);
        ids
    }

    // -- business -----------------------------------------------------------

    fn on_business_action(&mut self, action: BusinessAction, cx: &mut Context<Self>) {
        match &action {
            BusinessAction::Back if self.business_state.page.parent().is_none() => {
                self.go(Destination::Chats, cx);
                return;
            }
            BusinessAction::FocusField(field) => {
                self.text_target = match field {
                    business::FieldId::CatalogSearch => TextTarget::BusinessCatalogSearch,
                    business::FieldId::OrdersSearch => TextTarget::BusinessOrdersSearch,
                    // Form fields paint the draft; text entry
                    // for them has no editor entity yet.
                    _ => TextTarget::None,
                };
                self.business_state.apply(action);
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
                return;
            }
            BusinessAction::AddToCart(product_id) => {
                // The cart needs the product itself from the
                // catalog data; an empty catalog has none.
                let product = self
                    .business_catalog
                    .products
                    .iter()
                    .find(|product| &product.id == product_id)
                    .cloned();
                match product {
                    Some(product) => {
                        self.business_state.cart.add(product);
                        self.business_state.page = business::BusinessPage::Cart;
                        cx.notify();
                    }
                    None => self.unavailable("Add to cart", cx),
                }
                return;
            }
            BusinessAction::EditQuickReply(id) => {
                self.business_state.quick_reply_draft = match id {
                    Some(id) => {
                        let _ = id;
                        business::QuickReplyDraft::default()
                    }
                    None => business::QuickReplyDraft::default(),
                };
                self.business_state.page = business::BusinessPage::QuickReplyEditor;
                cx.notify();
                return;
            }
            BusinessAction::EditLabel(_) => {
                self.business_state.label_draft = business::LabelDraft::default();
                self.business_state.page = business::BusinessPage::LabelEditor;
                cx.notify();
                return;
            }
            BusinessAction::EditCatalogItem(_) => {
                self.business_state.product_draft = business::ProductDraft::default();
                self.business_state.page = business::BusinessPage::CatalogItemEditor;
                cx.notify();
                return;
            }
            BusinessAction::FilterByLabel(_) => {
                self.go(Destination::Chats, cx);
                return;
            }
            _ => {}
        }
        if self.business_state.apply(action.clone()) {
            cx.notify();
            return;
        }
        let what = match action {
            BusinessAction::RetryCatalog
            | BusinessAction::LoadMoreCatalog
            | BusinessAction::RetryCollections
            | BusinessAction::RetryOrder
            | BusinessAction::RetryProfile => "Business retry",
            BusinessAction::MessageBusiness(_) => "Message business",
            BusinessAction::PlaceOrder => "Place order",
            BusinessAction::SetOrderAccepted(_) => "Order status update",
            BusinessAction::OpenLink(_) => "Open link",
            BusinessAction::ShareProfile => "Share profile",
            BusinessAction::AddContact => "Add contact",
            BusinessAction::EditProfileField(_) => "Profile field editing",
            BusinessAction::SaveProfile => "Save profile",
            BusinessAction::SaveHours => "Save hours",
            BusinessAction::SaveAutoMessage(_) => "Save automatic message",
            BusinessAction::SaveQuickReply => "Save quick reply",
            BusinessAction::DeleteQuickReply => "Delete quick reply",
            BusinessAction::SaveLabel => "Save label",
            BusinessAction::DeleteLabel => "Delete label",
            BusinessAction::SaveCatalogItem => "Save catalog item",
            BusinessAction::DeleteCatalogItem => "Delete catalog item",
            BusinessAction::AddPaymentMethod => "Add payment method",
            BusinessAction::OpenPaymentMethod(_) => "Payment method",
            BusinessAction::OpenPaymentRecord(_) => "Payment record",
            BusinessAction::SetRecipients { .. } => "Recipient list picker",
            _ => "Business action",
        };
        self.unavailable(what, cx);
    }

    // -- media --------------------------------------------------------------

    /// Gallery items resolved from the backend messages:
    /// photos, documents and links, newest first. The demo
    /// messages carry no pixels, so tiles paint their
    /// placeholder; nothing is invented to fill them.
    fn media_items(&self) -> Vec<media::MediaItem> {
        let mut items = Vec::new();
        for chat in self.model().chats() {
            let Ok(messages) = self.backend.messages(chat.id) else {
                continue;
            };
            for message in messages {
                let kind = match message.kind {
                    MessageKind::Image => media::MediaKind::Photo,
                    MessageKind::Document => media::MediaKind::Document {
                        name: message.body.clone(),
                        size_bytes: 0,
                        page_count: None,
                    },
                    MessageKind::Text => {
                        let Some(url) = message
                            .body
                            .split_whitespace()
                            .find(|word| word.starts_with("http"))
                        else {
                            continue;
                        };
                        media::MediaKind::Link {
                            url: url.to_owned(),
                            title: String::new(),
                        }
                    }
                    MessageKind::Voice | MessageKind::Location => continue,
                };
                let mut item = media::MediaItem::photo(
                    message.id.0,
                    match &message.sender {
                        Sender::Me => "You".to_owned(),
                        Sender::Other(name) => name.clone(),
                    },
                    crate::model::format_day_label(
                        message.sent_at,
                        self.model().now_minutes(),
                    ),
                );
                item.chat = Some(chat.id);
                item.chat_name = chat.name.clone();
                item.caption = match message.kind {
                    MessageKind::Image => message.body.clone(),
                    _ => String::new(),
                };
                item.kind = kind;
                item.starred = message.starred;
                item.mine = matches!(message.sender, Sender::Me);
                items.push((message.sent_at, item));
            }
        }
        items.sort_by_key(|(sent_at, _)| std::cmp::Reverse(*sent_at));
        items.into_iter().map(|(_, item)| item).collect()
    }

    fn on_media_action(&mut self, action: MediaAction, cx: &mut Context<Self>) {
        match action {
            MediaAction::CloseGallery => self.go(Destination::Chats, cx),
            MediaAction::SelectTab(tab) => {
                self.gallery_state.set_tab(tab);
                cx.notify();
            }
            MediaAction::OpenItem(id) => {
                let items = self.media_items();
                let opened = items
                    .iter()
                    .find(|item| item.id == id)
                    .is_some_and(|item| self.gallery_state.open_viewer(item));
                if !opened {
                    self.unavailable("Open media item", cx);
                } else {
                    self.focus_return = self.focus_stop.clone();
                    self.focus_stop = Some("media-viewer".to_owned());
                    cx.notify();
                }
            }
            MediaAction::ToggleSelect(id) => {
                self.gallery_state.toggle_select(id);
                cx.notify();
            }
            MediaAction::EnterSelection => {
                self.gallery_state.set_selecting(true);
                cx.notify();
            }
            MediaAction::SelectAllVisible => {
                let items = self.media_items();
                self.gallery_state.select_all_visible(&items);
                cx.notify();
            }
            MediaAction::ClearSelection => {
                self.gallery_state.clear_selection();
                cx.notify();
            }
            MediaAction::ForwardSelection => self.unavailable("Forward media", cx),
            MediaAction::DeleteSelection => self.unavailable("Delete media", cx),
            MediaAction::OpenItemMenu(id) => {
                self.gallery_state.menu_for = Some(id);
                cx.notify();
            }
            MediaAction::CloseItemMenu => {
                self.gallery_state.menu_for = None;
                cx.notify();
            }
            MediaAction::Item { id, action } => self.on_media_item(id, action, cx),
            MediaAction::ViewerClose => {
                self.gallery_state.close_viewer();
                self.focus_stop = self.focus_return.take().or_else(|| self.focus_stop.clone());
                cx.notify();
            }
            MediaAction::ViewerPrevious => {
                let items = self.media_items();
                let viewable = self.gallery_state.viewable_ids(&items);
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.previous(&viewable);
                }
                cx.notify();
            }
            MediaAction::ViewerNext => {
                let items = self.media_items();
                let viewable = self.gallery_state.viewable_ids(&items);
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.next(&viewable);
                }
                cx.notify();
            }
            MediaAction::ViewerTogglePlay => {
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.playing = !viewer.playing;
                }
                cx.notify();
            }
            MediaAction::ViewerSeekBy(delta) => {
                let items = self.media_items();
                let duration = self
                    .gallery_state
                    .viewer
                    .as_ref()
                    .and_then(|viewer| items.iter().find(|item| item.id == viewer.current))
                    .and_then(|item| item.kind.duration_secs())
                    .unwrap_or(0);
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.seek_by(delta, duration);
                }
                cx.notify();
            }
            MediaAction::ViewerZoomIn => {
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.zoom_in();
                }
                cx.notify();
            }
            MediaAction::ViewerZoomOut => {
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.zoom_out();
                }
                cx.notify();
            }
            MediaAction::ViewerZoomReset => {
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.zoom = 1.0;
                }
                cx.notify();
            }
            MediaAction::ViewerToggleChrome => {
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.chrome = !viewer.chrome;
                }
                cx.notify();
            }
            MediaAction::ViewerToggleFullscreen => {
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.fullscreen = !viewer.fullscreen;
                }
                cx.notify();
            }
            MediaAction::ViewerJump(id) => {
                if let Some(viewer) = &mut self.gallery_state.viewer {
                    viewer.current = id;
                    viewer.playing = false;
                    viewer.position_secs = 0.0;
                    viewer.zoom = 1.0;
                }
                cx.notify();
            }
            MediaAction::Attach(kind) => self.on_attach_kind(kind, cx),
            MediaAction::CloseAttach => {
                self.attach_state.close();
                cx.notify();
            }
            MediaAction::RemoveStaged(_) | MediaAction::ToggleStagedViewOnce => {
                self.unavailable("Staged attachments", cx)
            }
            MediaAction::SendStaged => self.unavailable("Send attachments", cx),
            MediaAction::SelectPickerTab(tab) => {
                self.picker_state.tab = tab;
                cx.notify();
            }
            MediaAction::SelectEmojiCategory(category) => {
                self.picker_state.category = category;
                cx.notify();
            }
            MediaAction::SetSkinTone(tone) => {
                self.picker_state.skin_tone = tone;
                cx.notify();
            }
            MediaAction::SelectStickerPack(pack) => {
                self.picker_state.pack = pack;
                cx.notify();
            }
            MediaAction::PickEmoji(glyph) => {
                self.pending_emoji = Some(glyph);
                cx.notify();
            }
            MediaAction::PickSticker(_) => self.unavailable("Send sticker", cx),
            MediaAction::ToggleStickerFavorite(_) => {
                self.unavailable("Sticker favorites", cx)
            }
            MediaAction::PickGif(_) => self.unavailable("Send GIF", cx),
            MediaAction::LocationSearch => self.unavailable("Place search", cx),
            MediaAction::PickPlace(_) => self.unavailable("Pick place", cx),
            MediaAction::LocationZoomBy(steps) => {
                self.location_state.zoom_by(steps);
                cx.notify();
            }
            MediaAction::SendLocation => self.unavailable("Send location", cx),
            MediaAction::CloseLocation
            | MediaAction::CloseContacts
            | MediaAction::ClosePoll
            | MediaAction::CloseEvent => {
                self.media_overlay = None;
                self.text_target = TextTarget::None;
                cx.notify();
            }
            MediaAction::ToggleContact(id) => {
                self.contact_state.toggle(id);
                cx.notify();
            }
            MediaAction::SendContacts => self.unavailable("Send contacts", cx),
            MediaAction::PollAddOption => {
                self.poll_draft.add_option();
                cx.notify();
            }
            MediaAction::PollRemoveOption(index) => {
                self.poll_draft.remove_option(index);
                cx.notify();
            }
            MediaAction::PollToggleMultiple => {
                self.poll_draft.allow_multiple = !self.poll_draft.allow_multiple;
                cx.notify();
            }
            MediaAction::SendPoll => self.unavailable("Send poll", cx),
            MediaAction::EventToggleExtraGuests => {
                self.event_draft.allow_extra_guests = !self.event_draft.allow_extra_guests;
                cx.notify();
            }
            MediaAction::CreateEvent => self.unavailable("Create event", cx),
            MediaAction::FocusField(field) => {
                self.media_focused = Some(field);
                self.text_target = match field {
                    media::FieldId::GallerySearch => TextTarget::GallerySearch,
                    media::FieldId::PickerSearch => TextTarget::PickerSearch,
                    media::FieldId::LocationSearch => TextTarget::LocationSearch,
                    media::FieldId::ContactSearch => TextTarget::ContactSearch,
                    // Draft fields paint caller text; entry
                    // has no editor entity yet.
                    _ => TextTarget::None,
                };
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
            }
            MediaAction::ClearSearch(target) => {
                match target {
                    media::SearchTarget::Gallery => self.gallery_state.query.clear(),
                    media::SearchTarget::Picker => self.picker_state.query.clear(),
                    media::SearchTarget::Location => self.location_state.query.clear(),
                    media::SearchTarget::Contact => self.contact_state.query.clear(),
                }
                cx.notify();
            }
        }
    }

    fn on_media_item(
        &mut self,
        id: media::MediaId,
        action: media::ItemAction,
        cx: &mut Context<Self>,
    ) {
        self.gallery_state.menu_for = None;
        match action {
            media::ItemAction::Open => self.on_media_action(MediaAction::OpenItem(id), cx),
            media::ItemAction::ToggleStar => {
                self.with_model_mut(|model| model.toggle_starred(MessageId(id.0)));
                cx.notify();
            }
            media::ItemAction::CopyLink => {
                let link = self.media_items().into_iter().find_map(|item| {
                    if item.id != id {
                        return None;
                    }
                    match item.kind {
                        media::MediaKind::Link { url, .. } => Some(url),
                        _ => None,
                    }
                });
                if let Some(url) = link {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(url));
                    self.toast(ToastKind::Info, "Link copied", None, cx);
                }
            }
            media::ItemAction::ShowInChat => {
                let chat = self
                    .media_items()
                    .iter()
                    .find(|item| item.id == id)
                    .and_then(|item| item.chat);
                match chat {
                    Some(chat) => self.activate_chat(chat, cx),
                    None => cx.notify(),
                }
            }
            media::ItemAction::Forward => self.unavailable("Forward media", cx),
            media::ItemAction::Download => self.unavailable("Download media", cx),
            media::ItemAction::Delete => self.unavailable("Delete media", cx),
        }
    }

    fn on_attach_kind(&mut self, kind: AttachKind, cx: &mut Context<Self>) {
        self.attach_state.close();
        match kind {
            AttachKind::Location => self.media_overlay = Some(MediaOverlay::Location),
            AttachKind::Contact => self.media_overlay = Some(MediaOverlay::Contacts),
            AttachKind::Poll => self.media_overlay = Some(MediaOverlay::Poll),
            AttachKind::Event => self.media_overlay = Some(MediaOverlay::Event),
            // Platform file and camera dialogs have no
            // backing in this shell yet.
            AttachKind::PhotoVideo => {
                self.unavailable("Photo and video picker", cx);
                return;
            }
            AttachKind::Document => {
                self.unavailable("Document picker", cx);
                return;
            }
            AttachKind::Audio => {
                self.unavailable("Audio picker", cx);
                return;
            }
            AttachKind::Camera => {
                self.unavailable("Camera", cx);
                return;
            }
        }
        self.focus_return = self.focus_stop.clone();
        self.focus_stop = Some("media-picker".to_owned());
        self.pending_focus = PendingFocus::Shell;
        cx.notify();
    }

    // -- connect ------------------------------------------------------------

    /// Connect strings with the catalog's wording where the
    /// core subset carries the key.
    fn connect_strings(&self) -> ConnectStrings {
        let mut strings = ConnectStrings::default();
        strings.back = self.label("common.back", strings.back);
        strings.close = self.label("common.close", strings.close);
        strings.add_account = self.label("account.add_account", strings.add_account);
        strings.log_out = self.label("account.log_out", strings.log_out);
        strings.quit = self.label("account.quit", strings.quit);
        strings
    }

    fn open_bug_center(&mut self, cx: &mut Context<Self>) {
        self.platform.bugs.mark_opened();
        self.bug_open = true;
        self.focus_return = self.focus_stop.clone();
        self.focus_stop = Some("bug-center".to_owned());
        self.pending_focus = PendingFocus::Shell;
        cx.notify();
    }

    fn on_connect_action(&mut self, action: ConnectAction, cx: &mut Context<Self>) {
        match action {
            ConnectAction::Back | ConnectAction::TryDemo => {
                self.account_open = false;
                self.go(Destination::Chats, cx);
            }
            ConnectAction::SetPairMode(mode) => {
                self.platform.connect.pair_mode = mode;
                self.phone_form.picker_open = false;
                cx.notify();
            }
            ConnectAction::ToggleCountryPicker => {
                self.phone_form.picker_open = !self.phone_form.picker_open;
                cx.notify();
            }
            ConnectAction::FocusCountrySearch
            | ConnectAction::FocusPhoneNumber
            | ConnectAction::FocusPasskeyPin => {
                // The editors belong to a text field this
                // shell does not own yet; focus intent is
                // recorded on the shell root.
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
            }
            ConnectAction::PickCountry(iso) => {
                if let Some(country) =
                    self.phone_form.countries.iter().find(|c| c.iso == iso).cloned()
                {
                    self.phone_form.country_name = country.name;
                    self.phone_form.flag = country.flag;
                    self.phone_form.dial_code = country.dial;
                    self.phone_form.selected_iso = country.iso;
                }
                self.phone_form.picker_open = false;
                cx.notify();
            }
            ConnectAction::MyProfile => {
                self.account_open = false;
                self.go(Destination::Surface(Surface::Settings), cx);
            }
            ConnectAction::ManageProfiles | ConnectAction::AddAccount => {
                self.account_open = false;
                self.go(Destination::Connect, cx);
            }
            ConnectAction::LockNow => {
                self.account_open = false;
                self.go(Destination::Surface(Surface::Lock), cx);
            }
            ConnectAction::BannerRetry => {
                self.banner_dismissed = false;
                cx.notify();
            }
            ConnectAction::BannerDismiss => {
                self.banner_dismissed = true;
                cx.notify();
            }
            ConnectAction::UpdateLater => {
                cx.notify();
            }
            ConnectAction::ClosePanel => {
                self.bug_open = false;
                self.focus_stop =
                    self.focus_return.take().or_else(|| self.focus_stop.clone());
                cx.notify();
            }
            ConnectAction::FocusBugSearch => {
                self.text_target = TextTarget::BugSearch;
                self.pending_focus = PendingFocus::Shell;
                cx.notify();
            }
            ConnectAction::ClearBugSearch => {
                self.bug_query.clear();
                cx.notify();
            }
            ConnectAction::SetBugFilter(filter) => {
                self.bug_filter = filter;
                cx.notify();
            }
            ConnectAction::ToggleBugDetails(index) => {
                self.bug_expanded =
                    if self.bug_expanded == Some(index) { None } else { Some(index) };
                cx.notify();
            }
            ConnectAction::SetBugState(index, state) => {
                let version = (state == platform::IssueState::Fixed)
                    .then(|| env!("CARGO_PKG_VERSION").to_owned());
                self.platform.bugs.set_state(index, state, version);
                cx.notify();
            }
            ConnectAction::DismissBug(index) => {
                self.platform.bugs.dismiss(index);
                self.bug_expanded = None;
                cx.notify();
            }
            ConnectAction::ClearBugs => {
                self.platform.bugs.clear();
                self.bug_expanded = None;
                cx.notify();
            }
            ConnectAction::CopyBugDetails(index) => {
                let text = index
                    .and_then(|index| self.platform.bugs.entries().get(index))
                    .map(|entry| entry.message.clone());
                match text {
                    Some(text) => {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                        self.toast(ToastKind::Info, "Error details copied", None, cx);
                    }
                    None => self.unavailable("Copy error details", cx),
                }
            }
            _ => {
                let what = match action {
                    ConnectAction::NeedHelp => "Help Center",
                    ConnectAction::RequestPairCode => "Pairing code request",
                    ConnectAction::RetryStart => "Connect retry",
                    ConnectAction::StartFresh => "Start fresh",
                    ConnectAction::GetStarted => "Get started",
                    ConnectAction::TermsPrivacy => "Terms and Privacy Policy",
                    ConnectAction::StartPasskeyCeremony(_) => "Passkey ceremony",
                    ConnectAction::AnswerPasskeyPin => "Passkey PIN",
                    ConnectAction::CancelPasskeyPin => "Passkey PIN cancel",
                    ConnectAction::ConfirmPasskey => "Passkey confirmation",
                    ConnectAction::SwitchAccount(_) => "Switch account",
                    ConnectAction::ExitDemo => "Exit demo",
                    ConnectAction::LogOut => "Log out",
                    ConnectAction::Quit => "Quit",
                    ConnectAction::UpdatePrimary => "Update",
                    ConnectAction::UpdateReleasePage => "Release page",
                    ConnectAction::CrashRestart => "Restart",
                    ConnectAction::ReportBug(_) => "Report bug",
                    ConnectAction::ReportAllBugs => "Report all bugs",
                    ConnectAction::CopyBugBundle => "Copy bug bundle",
                    ConnectAction::ExportBugBundle => "Export bug bundle",
                    _ => "Connect action",
                };
                self.unavailable(what, cx);
            }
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
        let was_muted = self.model().chat(id).is_some_and(|chat| chat.muted);
        let _ = self.backend.set_muted(id, !was_muted);
        self.toast(
            ToastKind::Info,
            if was_muted { "Notifications unmuted" } else { "Notifications muted" },
            Some(Undo::Muted(id, was_muted)),
            cx,
        );
    }

    fn attach_requested(&mut self, cx: &mut Context<Self>) {
        if self.open_chat.is_some() {
            self.attach_state.open_first(&[]);
            self.focus_return = self.focus_stop.clone();
            self.focus_stop = Some("media-attach".to_owned());
            self.pending_focus = PendingFocus::Shell;
            cx.notify();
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
                    if self.backend.send_message(id, &text).is_ok() {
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
                self.text_target = TextTarget::None;
                if let Some(id) = self.open_chat {
                    let text = composer.read(cx).text().to_owned();
                    self.with_model_mut(|model| model.set_draft(id, &text));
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
            connect_gate: self.destination == Destination::Connect
                && self.platform.connect.gate_holds(),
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
                    let pinned = self.model().chat(id).is_some_and(|chat| chat.pinned);
                    if self.backend.set_pinned(id, !pinned).is_err() {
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
                    let _ = self.backend.mark_unread(id);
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
                self.settings_state.page = settings_deep::SettingsPage::Account;
                self.go(Destination::Surface(Surface::Settings), cx);
            }
            ShortcutAction::ChatInfo => self.toggle_drawer(cx),
            ShortcutAction::AttachOptions => self.attach_requested(cx),
            ShortcutAction::EmojiPanel => {
                self.picker_state.tab = PickerTab::Emoji;
                self.emoji_open = !self.emoji_open;
                cx.notify();
            }
            ShortcutAction::StickerPanel => {
                self.picker_state.tab = PickerTab::Stickers;
                self.emoji_open = true;
                cx.notify();
            }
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
            self.focus_stop = self.focus_return.take().or_else(|| self.focus_stop.clone());
        } else if self.menu.is_some() {
            self.close_menu();
        } else if self.bug_open {
            self.bug_open = false;
            self.text_target = TextTarget::None;
            self.focus_stop = self.focus_return.take().or_else(|| self.focus_stop.clone());
        } else if self.account_open {
            self.account_open = false;
        } else if self.media_overlay.is_some() {
            self.media_overlay = None;
            self.text_target = TextTarget::None;
            self.focus_stop = self.focus_return.take().or_else(|| self.focus_stop.clone());
        } else if self.attach_state.open {
            self.attach_state.close();
            self.focus_stop = self.focus_return.take().or_else(|| self.focus_stop.clone());
        } else if self.emoji_open {
            self.emoji_open = false;
            self.text_target = TextTarget::None;
        } else if self.destination == Destination::Surface(Surface::Media)
            && self.gallery_state.escape()
        {
            // Menu, viewer, then selection unwind inside
            // the gallery before the destination itself.
        } else if self.text_target == TextTarget::ChatSearch {
            self.text_target = TextTarget::None;
            self.search_text.clear();
            self.with_model_mut(|model| model.clear_search());
        } else if self.platform.drawer_open {
            self.platform.drawer_open = false;
        } else if self.destination == Destination::Business
            && self.business_state.page.parent().is_some()
        {
            self.business_state.apply(BusinessAction::Back);
        } else if self.destination == Destination::Surface(Surface::Settings)
            && self.settings_state.page.parent().is_some()
        {
            self.settings_state.apply(SettingsAction::Back);
        } else if self.destination != Destination::Chats
            && self.destination != Destination::Surface(Surface::Lock)
        {
            self.go(Destination::Chats, cx);
            return;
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
            self.model().visible_chats().iter().map(|chat| chat.id).collect();
        if let Some(id) = stepped_chat(&visible, self.open_chat, delta) {
            self.activate_chat(id, cx);
        }
    }

    fn toggle_archive_open(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.open_chat else {
            self.toast(ToastKind::Info, "Select a chat first", None, cx);
            return;
        };
        let was_archived = self.model().chat(id).is_some_and(|chat| chat.archived);
        let _ = self.backend.set_archived(id, !was_archived);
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

        if self.attach_state.open {
            if let Some(nav) = nav {
                if let Some(kind) = self.attach_state.handle_key(nav, &[]) {
                    self.on_attach_kind(kind, cx);
                } else if nav == NavKey::Escape {
                    self.escape(cx);
                } else {
                    cx.notify();
                }
                cx.stop_propagation();
            }
            return;
        }

        if self.gallery_state.viewer.is_some() {
            if let Some(nav) = nav {
                let items = self.media_items();
                let viewable = self.gallery_state.viewable_ids(&items);
                let consumed = self
                    .gallery_state
                    .viewer
                    .as_mut()
                    .is_some_and(|viewer| viewer.handle_key(nav, &viewable));
                if consumed {
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                if nav == NavKey::Escape {
                    self.escape(cx);
                    cx.stop_propagation();
                    return;
                }
            }
        }

        if self.text_target != TextTarget::None {
            match key {
                "backspace" => {
                    self.edit_text_target(|text| {
                        text.pop();
                    });
                    cx.notify();
                    cx.stop_propagation();
                }
                "escape" => self.escape(cx),
                "tab" => self.walk_focus(event.keystroke.modifiers.shift, cx),
                _ => {
                    if let Some(text) = event.keystroke.key_char.as_deref() {
                        if !text.chars().any(char::is_control) {
                            let text = text.to_owned();
                            self.edit_text_target(|target| target.push_str(&text));
                            cx.notify();
                            cx.stop_propagation();
                        }
                    }
                }
            }
            return;
        }

        // Tab walks the accessibility focus registry; the
        // stop it lands on is the shell's focus record, and
        // the composer stop hands real focus to the composer
        // entity, every other stop to the shell root.
        if key == "tab" {
            self.walk_focus(event.keystroke.modifiers.shift, cx);
            cx.stop_propagation();
        } else if key == "escape" {
            self.escape(cx);
            cx.stop_propagation();
        }
    }

    fn walk_focus(&mut self, backwards: bool, cx: &mut Context<Self>) {
        let current = self.focus_stop.as_deref();
        let next = if backwards {
            self.focus_registry.previous(current)
        } else {
            self.focus_registry.next(current)
        };
        if let Some(entry) = next {
            let id = entry.id.clone();
            self.pending_focus = if id == "composer" {
                PendingFocus::Composer
            } else {
                PendingFocus::Shell
            };
            self.focus_stop = Some(id);
            cx.notify();
        }
    }

    /// Apply one typing edit to the field the shell is
    /// editing, then mirror the chat search into the model
    /// the list filters by.
    fn edit_text_target(&mut self, edit: impl FnOnce(&mut String)) {
        match self.text_target {
            TextTarget::None => {}
            TextTarget::ChatSearch => {
                edit(&mut self.search_text);
                let query = self.search_text.clone();
                self.with_model_mut(|model| model.set_search_query(&query));
            }
            TextTarget::SettingsSearch => edit(&mut self.settings_search),
            TextTarget::GallerySearch => edit(&mut self.gallery_state.query),
            TextTarget::PickerSearch => edit(&mut self.picker_state.query),
            TextTarget::BusinessCatalogSearch => {
                edit(&mut self.business_state.catalog_query)
            }
            TextTarget::BusinessOrdersSearch => {
                edit(&mut self.business_state.orders_query)
            }
            TextTarget::BugSearch => edit(&mut self.bug_query),
            TextTarget::LocationSearch => edit(&mut self.location_state.query),
            TextTarget::ContactSearch => edit(&mut self.contact_state.query),
        }
    }

    // -- render helpers -----------------------------------------------------

    fn badge(&self, destination: Destination) -> u32 {
        match destination {
            Destination::Chats => self.backend.unread_badge_count(),
            Destination::Surface(Surface::Status) => {
                self.model().unseen_status_count() as u32
            }
            Destination::Surface(Surface::Channels) => {
                self.backend.channel_unread_count()
            }
            Destination::Surface(Surface::Calls) => self.backend.missed_call_count() as u32,
            Destination::Surface(_) | Destination::Business | Destination::Connect => 0,
        }
    }

    fn rail(&mut self, theme: Theme, cx: &mut Context<Self>) -> Div {
        let colors = theme.colors;
        let items: Vec<_> = NAV_ITEMS
            .iter()
            .map(|item| self.nav_button(theme, *item, cx))
            .collect();
        let initial = self
            .model()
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
                self.scheme.is_dark(),
                cx,
                |shell, cx| shell.toggle_scheme(cx),
            ))
            .child(self.nav_button(
                theme,
                NavItem {
                    destination: Destination::Surface(Surface::Settings),
                    label_key: "nav.settings",
                    fallback: "Settings",
                    glyph: "\u{2699}",
                    id: "nav-settings",
                    bottom_bar: true,
                },
                cx,
            ))
            .child(
                a11y::disclosure_button(
                    self.label("settings.panel_profile", "Profile"),
                    self.account_open,
                )
                .with_accessibility_id("nav-profile")
                .apply(div().id("nav-profile"))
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
                        shell.account_open = !shell.account_open;
                        if shell.account_open {
                            shell.focus_return = shell.focus_stop.clone();
                            shell.focus_stop = Some("account-switcher".to_owned());
                        }
                        cx.notify();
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
        let focused = self.focus_stop.as_deref() == Some(item.id);
        let mut node = a11y::toggle_button(item.label(self.locale), active)
            .with_accessibility_id(item.id);
        if badge > 0 {
            node = node.with_description(i18n::plural(
                "nav.badge_unread_one",
                "nav.badge_unread",
                u64::from(badge),
                self.locale,
            ));
        }
        node.apply(div().id(item.id))
            .relative()
            .size(px(48.0))
            .flex_none()
            .rounded(px(theme.radius.panel))
            .flex()
            .items_center()
            .justify_center()
            .when(active, |button| button.bg(colors.chip_active.gpui()))
            .when(focused, |button| {
                button.border_2().border_color(colors.accent.gpui())
            })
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

    #[allow(clippy::too_many_arguments)]
    fn rail_action(
        &mut self,
        theme: Theme,
        id: &'static str,
        label: &'static str,
        glyph: &'static str,
        pressed: bool,
        cx: &mut Context<Self>,
        action: fn(&mut Self, &mut Context<Self>),
    ) -> gpui::Stateful<Div> {
        let colors = theme.colors;
        a11y::toggle_button(label, pressed)
            .with_accessibility_id(id)
            .apply(div().id(id))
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
            label_key: "nav.settings",
            fallback: "Settings",
            glyph: "\u{2699}",
            id: "bottom-settings",
            bottom_bar: true,
        };
        let entries: Vec<NavItem> = NAV_ITEMS
            .iter()
            .filter(|item| item.bottom_bar)
            .copied()
            .chain([settings])
            .collect();
        let size = entries.len();
        let items: Vec<_> = entries
            .into_iter()
            .enumerate()
            .map(|(index, item)| {
                let active = self.destination == item.destination;
                let badge = self.badge(item.destination);
                a11y::tab(item.label(self.locale), active, index + 1, size)
                    .with_accessibility_id(item.id)
                    .apply(div().id(item.id))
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
                            .child(item.label(self.locale)),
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
        let content: gpui::AnyElement = match self.destination {
            Destination::Chats => chat_list::render(
                theme,
                self.model(),
                &self.chat_list_state,
                cx,
                Self::on_chat_list_action,
            )
            .into_any_element(),
            Destination::Business => {
                let props = business::BusinessProps {
                    theme,
                    state: &self.business_state,
                    own: true,
                    business_name: &self.model().settings.profile_name,
                    profile: &self.business_profile,
                    catalog: &self.business_catalog,
                    orders: &[],
                    order_load: None,
                    quick_replies: &[],
                    labels: &[],
                    payments: &self.business_payments,
                    payment_methods: &[],
                    payment_history: &[],
                    now: None,
                    width: business::WIDTH,
                };
                business::render(&props, cx, Self::on_business_action).into_any_element()
            }
            Destination::Surface(Surface::Settings) => {
                let blocked: Vec<settings_deep::PersonRow<'_>> = self
                    .blocked_ids()
                    .iter()
                    .filter_map(|id| self.model().chat(*id))
                    .map(|chat| settings_deep::PersonRow {
                        name: &chat.name,
                        subtitle: &chat.subtitle,
                    })
                    .collect();
                let locked: Vec<settings_deep::PersonRow<'_>> = self
                    .locked_ids()
                    .iter()
                    .filter_map(|id| self.model().chat(*id))
                    .map(|chat| settings_deep::PersonRow {
                        name: &chat.name,
                        subtitle: &chat.subtitle,
                    })
                    .collect();
                let settings = &self.model().settings;
                let mut props =
                    settings_deep::SettingsDeepProps::new(theme, &self.settings_state);
                props.profile_name = &settings.profile_name;
                props.about = &settings.about;
                props.blocked = &blocked;
                props.locked_chats = &locked;
                props.version = Some(env!("CARGO_PKG_VERSION"));
                props.search_query = &self.settings_search;
                settings_deep::render(&props, cx, Self::on_settings_action)
                    .into_any_element()
            }
            Destination::Surface(Surface::Media) => {
                let items = self.media_items();
                let mut props =
                    media::GalleryProps::new(theme, &self.gallery_state, &items);
                props.width = width.unwrap_or(440.0);
                media::render_gallery(&props, cx, Self::on_media_action)
            }
            Destination::Surface(surface) => {
                crate::surfaces::render(surface, self.scheme.is_dark()).into_any_element()
            }
            // The connect screen replaces the whole window in
            // `render`; the panel never paints it.
            Destination::Connect => div().into_any_element(),
        };
        let strings = self.connect_strings();
        let banner = if self.banner_dismissed {
            None
        } else {
            connect::connection_banner(
                theme,
                &self.connection,
                &strings,
                cx,
                Self::on_connect_action,
            )
        };
        let mut wrapper = div()
            .h_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(theme.colors.bg_panel.gpui())
            .when(self.destination == Destination::Surface(Surface::Calls), |panel| {
                panel.key_context(CONTEXT_CALL)
            });
        if let Some(banner) = banner {
            wrapper = wrapper.child(banner);
        }
        let wrapper = wrapper.child(div().flex_1().overflow_hidden().child(content));
        match width {
            Some(width) => wrapper.w(px(width)).flex_none(),
            None => wrapper.flex_1(),
        }
    }

    fn conversation_column(&mut self, theme: Theme, cx: &mut Context<Self>) -> Div {
        let chat = self.open_chat.and_then(|id| self.model().chat(id));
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
        let chat = self.open_chat.and_then(|id| self.model().chat(id))?;
        let messages = self.model().messages_for(chat.id);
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
                    self.label("common.cancel", "Cancel"),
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
        let emojis = emoji_entries();
        let props = media::PickerProps::new(theme, &self.picker_state, &emojis, &[], &[]);
        Some(
            deferred(
                div()
                    .absolute()
                    .right(px(theme.spacing.s4))
                    .bottom(px(88.0))
                    .child(media::render_picker(&props, cx, Self::on_media_action)),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    fn attach_overlay(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if !self.attach_state.open {
            return None;
        }
        let props = media::AttachProps {
            theme,
            state: &self.attach_state,
            disabled: &[],
        };
        Some(
            deferred(
                div()
                    .absolute()
                    .left(px(theme.spacing.s4))
                    .bottom(px(88.0))
                    .child(media::render_attach(&props, cx, Self::on_media_action)),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    /// Location, contact, poll and event pickers over the
    /// conversation, in the dialog layer. Contacts resolve
    /// from the backend's direct chats; places stay empty
    /// until a place search backend exists.
    fn media_overlay(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let overlay = self.media_overlay?;
        let width = 440.0_f32.min((self.platform.window.width - 32.0).max(280.0));
        let body: gpui::AnyElement = match overlay {
            MediaOverlay::Location => {
                let props = media::LocationProps {
                    theme,
                    state: &self.location_state,
                    places: &[],
                    map: None,
                    width,
                };
                media::render_location(&props, cx, Self::on_media_action)
            }
            MediaOverlay::Contacts => {
                let contacts: Vec<media::ContactEntry> = self
                    .model()
                    .chats()
                    .iter()
                    .filter(|chat| chat.kind == ChatKind::Direct)
                    .map(|chat| media::ContactEntry {
                        id: u64::from(chat.id.0),
                        name: chat.name.clone(),
                        subtitle: chat.subtitle.clone(),
                        avatar: None,
                    })
                    .collect();
                let props = media::ContactProps {
                    theme,
                    state: &self.contact_state,
                    contacts: &contacts,
                    width,
                };
                media::render_contacts(&props, cx, Self::on_media_action)
            }
            MediaOverlay::Poll => {
                let props = media::PollProps {
                    theme,
                    draft: &self.poll_draft,
                    focused: self.media_focused,
                    width,
                };
                media::render_poll(&props, cx, Self::on_media_action).into_any_element()
            }
            MediaOverlay::Event => {
                let props = media::EventProps {
                    theme,
                    draft: &self.event_draft,
                    focused: self.media_focused,
                    width,
                };
                media::render_event(&props, cx, Self::on_media_action).into_any_element()
            }
        };
        Some(
            deferred(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(theme.colors.modal_backdrop.gpui())
                    .child(body),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    fn account_overlay(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if !self.account_open {
            return None;
        }
        let strings = self.connect_strings();
        let settings = &self.model().settings;
        let current = connect::AccountSlotView {
            id: "demo".to_owned(),
            label: settings.profile_name.clone(),
            subtitle: connect::phase_label(&self.platform.connect.phase, &strings),
            initial: settings
                .profile_name
                .chars()
                .next()
                .unwrap_or('Y')
                .to_string(),
            unread: self.backend.unread_badge_count(),
        };
        let view = connect::AccountSwitcherView {
            current: &current,
            others: &[],
            can_log_out: false,
            demo_active: true,
            app_lock_enabled: self.settings_state.app_lock_enabled,
            window_width: self.platform.window.width,
            window_height: self.platform.window.height,
        };
        Some(
            deferred(
                div()
                    .absolute()
                    .left(px(theme.layout.rail + theme.spacing.s2))
                    .bottom(px(theme.spacing.s3))
                    .child(connect::account_switcher(
                        theme,
                        &view,
                        &strings,
                        cx,
                        Self::on_connect_action,
                    )),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    fn bug_overlay(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if !self.bug_open {
            return None;
        }
        let strings = self.connect_strings();
        let query = self.bug_query.trim().to_lowercase();
        let visible: Vec<usize> = self
            .platform
            .bugs
            .visible_indices(self.bug_filter)
            .into_iter()
            .filter(|index| {
                query.is_empty()
                    || self
                        .platform
                        .bugs
                        .entries()
                        .get(*index)
                        .is_some_and(|entry| entry.message.to_lowercase().contains(&query))
            })
            .collect();
        let view = connect::BugCenterView {
            log: &self.platform.bugs,
            filter: self.bug_filter,
            query: &self.bug_query,
            visible: &visible,
            expanded: self.bug_expanded,
            width: 560.0_f32.min((self.platform.window.width - 32.0).max(280.0)),
            height: 520.0_f32.min((self.platform.window.height - 32.0).max(280.0)),
        };
        Some(
            deferred(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(theme.colors.modal_backdrop.gpui())
                    .child(connect::bug_center(
                        theme,
                        &view,
                        &strings,
                        cx,
                        Self::on_connect_action,
                    )),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    /// Update dialog and toast, painted only while the
    /// platform update machine stands in a phase that owns
    /// them. No updater runs in this shell yet, so the
    /// machine rests idle and both stay silent.
    fn update_overlay(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let strings = self.connect_strings();
        let view = connect::UpdateView {
            state: &self.platform.update,
            current_version: env!("CARGO_PKG_VERSION"),
            notes: None,
            staged_installer: false,
            system_package: false,
            dialog_open: true,
        };
        if let Some(dialog) =
            connect::update_dialog(theme, &view, &strings, cx, Self::on_connect_action)
        {
            return Some(
                deferred(
                    div()
                        .absolute()
                        .top(px(0.0))
                        .left(px(0.0))
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(theme.colors.modal_backdrop.gpui())
                        .child(dialog),
                )
                .with_priority(3)
                .into_any_element(),
            );
        }
        connect::update_toast(theme, &view, &strings, cx, Self::on_connect_action).map(
            |toast| {
                deferred(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .bottom(px(0.0))
                        .w_full()
                        .child(toast),
                )
                .with_priority(4)
                .into_any_element()
            },
        )
    }

    /// The connect screen as the whole window. Demo mode:
    /// no QR payload exists to paint, and Back returns to
    /// the chats because the demo session stands linked.
    fn connect_body(&mut self, theme: Theme, cx: &mut Context<Self>) -> Div {
        let strings = self.connect_strings();
        let view = connect::ConnectView {
            state: &self.platform.connect,
            qr: None,
            phone: &self.phone_form,
            ceremony: &self.ceremony,
            start_error: None,
            demo: true,
            can_go_back: true,
            window_width: self.platform.window.width,
        };
        connect::connect_screen(theme, &view, &strings, cx, Self::on_connect_action)
    }

    /// Rebuild the focus registry from what stands open:
    /// rail destinations, the panel, conversation and
    /// composer, then whichever overlay traps traversal.
    fn rebuild_focus_registry(&mut self) {
        let mut registry = FocusRegistry::new();
        for entry in focus_entries(
            self.destination,
            self.locale,
            self.dialog.is_some(),
            self.menu.is_some(),
            self.bug_open || self.media_overlay.is_some(),
            self.attach_state.open,
            self.account_open,
            self.platform.drawer_open,
        ) {
            let _ = registry.register(entry);
        }
        self.focus_registry = registry;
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
        self.drain_backend_events();
        if let Some(glyph) = self.pending_emoji.take() {
            self.composer.update(cx, |composer, cx| {
                composer.insert_emoji(&glyph, window, cx);
            });
        }
        self.rebuild_focus_registry();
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
        let body = if self.destination == Destination::Connect {
            div().size_full().child(self.connect_body(theme, cx))
        } else {
            match mode {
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
        if let Some(overlay) = self.attach_overlay(theme, cx) {
            root = root.child(overlay);
        }
        if let Some(overlay) = self.account_overlay(theme, cx) {
            root = root.child(overlay);
        }
        if let Some(overlay) = self.media_overlay(theme, cx) {
            root = root.child(overlay);
        }
        if let Some(overlay) = self.bug_overlay(theme, cx) {
            root = root.child(overlay);
        }
        if let Some(overlay) = self.update_overlay(theme, cx) {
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

/// Seed the deep settings state from the backend settings,
/// so the pages open on the standing values instead of the
/// module defaults where the model already has an answer.
fn settings_seed(model: &DemoModel) -> SettingsDeepState {
    let settings = &model.settings;
    SettingsDeepState {
        theme_choice: match settings.theme {
            crate::model::Theme::Dark => ThemeChoice::Dark,
            crate::model::Theme::Light => ThemeChoice::Light,
        },
        read_receipts: settings.read_receipts,
        enter_to_send: settings.enter_to_send,
        keep_chats_archived: settings.keep_chats_archived,
        show_notifications: settings.notifications_enabled,
        notification_preview: settings.message_preview_in_notifications,
        last_seen: match settings.last_seen_privacy {
            Privacy::Everyone => settings_deep::Audience::Everyone,
            Privacy::MyContacts => settings_deep::Audience::MyContacts,
            Privacy::Nobody => settings_deep::Audience::Nobody,
        },
        ..SettingsDeepState::default()
    }
}

fn scheme_of(theme: crate::model::Theme) -> Scheme {
    match theme {
        crate::model::Theme::Dark => Scheme::Dark,
        crate::model::Theme::Light => Scheme::Light,
    }
}

/// The nav stop id for a destination, when the rail paints
/// one. Connect stands whole-window and has no rail stop.
fn nav_id(destination: Destination) -> Option<&'static str> {
    match destination {
        Destination::Surface(Surface::Settings) => Some("nav-settings"),
        Destination::Connect => None,
        other => NAV_ITEMS
            .iter()
            .find(|item| item.destination == other)
            .map(|item| item.id),
    }
}

/// Focus stops for one frame, in registry order: rail
/// destinations, the standing panel, conversation and
/// composer, the drawer, then the open overlay. A dialog
/// stop traps traversal inside the registry itself.
#[allow(clippy::too_many_arguments)]
fn focus_entries(
    destination: Destination,
    locale: Locale,
    dialog_open: bool,
    menu_open: bool,
    modal_overlay_open: bool,
    attach_open: bool,
    account_open: bool,
    drawer_open: bool,
) -> Vec<FocusEntry> {
    let mut entries: Vec<FocusEntry> = NAV_ITEMS
        .iter()
        .enumerate()
        .map(|(index, item)| {
            FocusEntry::new(item.id, item.label(locale), FocusGroup::Rail, index as i32)
        })
        .collect();
    entries.push(FocusEntry::new(
        "nav-settings",
        i18n::try_t("nav.settings", locale).unwrap_or("Settings"),
        FocusGroup::Rail,
        NAV_ITEMS.len() as i32,
    ));
    entries.push(FocusEntry::new(
        "nav-profile",
        i18n::try_t("settings.panel_profile", locale).unwrap_or("Profile"),
        FocusGroup::Rail,
        NAV_ITEMS.len() as i32 + 1,
    ));
    let (panel_id, panel_label, panel_group) = match destination {
        Destination::Chats => ("chat-list", "Chats", FocusGroup::ChatList),
        Destination::Business => ("business-panel", "Business tools", FocusGroup::Settings),
        Destination::Surface(Surface::Settings) => {
            ("settings-panel", "Settings", FocusGroup::Settings)
        }
        Destination::Surface(Surface::Media) => ("media-gallery", "Media", FocusGroup::ChatList),
        Destination::Surface(_) => ("surface-panel", "Panel", FocusGroup::ChatList),
        Destination::Connect => ("connect-screen", "Connect", FocusGroup::ChatList),
    };
    entries.push(FocusEntry::new(panel_id, panel_label, panel_group, 0));
    entries.push(FocusEntry::new(
        "conversation",
        "Conversation",
        FocusGroup::Conversation,
        0,
    ));
    entries.push(FocusEntry::new("composer", "Message", FocusGroup::Composer, 0));
    if drawer_open {
        entries.push(FocusEntry::new("info-drawer", "Chat info", FocusGroup::Drawer, 0));
    }
    if menu_open {
        entries.push(FocusEntry::new("shell-menu", "Menu", FocusGroup::Menu, 0));
    }
    if attach_open {
        entries.push(FocusEntry::new("media-attach", "Attach", FocusGroup::Menu, 1));
    }
    if account_open {
        entries.push(FocusEntry::new(
            "account-switcher",
            "Account",
            FocusGroup::Menu,
            2,
        ));
    }
    if modal_overlay_open {
        entries.push(FocusEntry::new("media-picker", "Picker", FocusGroup::Dialog, 0));
    }
    if dialog_open {
        entries.push(FocusEntry::new("shell-dialog", "Dialog", FocusGroup::Dialog, 1));
    }
    entries
}

/// The emoji the picker offers: the shell's standing set,
/// filed under Smileys & People and marked recent so the
/// picker's first category is never empty. Sticker packs
/// and local GIFs stay empty until a device source exists.
fn emoji_entries() -> Vec<media::EmojiEntry> {
    const EMOJI: &[(&str, &str)] = &[
        ("\u{1f600}", "grinning face"),
        ("\u{1f602}", "face with tears of joy"),
        ("\u{1f923}", "rolling on the floor laughing"),
        ("\u{1f60a}", "smiling face with smiling eyes"),
        ("\u{1f60d}", "smiling face with heart eyes"),
        ("\u{1f618}", "face blowing a kiss"),
        ("\u{1f60e}", "smiling face with sunglasses"),
        ("\u{1f914}", "thinking face"),
        ("\u{1f622}", "crying face"),
        ("\u{1f62d}", "loudly crying face"),
        ("\u{1f621}", "enraged face"),
        ("\u{1f64f}", "folded hands"),
        ("\u{1f44d}", "thumbs up"),
        ("\u{1f44e}", "thumbs down"),
        ("\u{1f44f}", "clapping hands"),
        ("\u{1f525}", "fire"),
        ("\u{2764}", "red heart"),
        ("\u{1f389}", "party popper"),
        ("\u{1f440}", "eyes"),
        ("\u{1f4af}", "hundred points"),
        ("\u{2705}", "check mark button"),
        ("\u{274c}", "cross mark"),
        ("\u{2b50}", "star"),
        ("\u{1f319}", "crescent moon"),
    ];
    EMOJI
        .iter()
        .map(|(glyph, name)| media::EmojiEntry {
            glyph: (*glyph).to_owned(),
            name: (*name).to_owned(),
            category: media::EmojiCategory::SmileysPeople,
            recent: true,
        })
        .collect()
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
    fn nav_labels_resolve_through_the_catalog() {
        let chats = NAV_ITEMS[0];
        assert_eq!(chats.label(Locale::En), "Chats");
        assert_ne!(chats.label(Locale::Id), "Chats");
        // A destination without a catalog key keeps its
        // source wording instead of painting the key.
        let business = NAV_ITEMS
            .iter()
            .find(|item| item.destination == Destination::Business)
            .expect("business nav item");
        assert_eq!(business.label(Locale::Id), "Business tools");
        assert_eq!(nav_id(Destination::Business), Some("nav-business"));
        assert_eq!(nav_id(Destination::Connect), None);
    }

    #[test]
    fn focus_registry_traps_on_dialog_and_walks_the_rail() {
        let mut registry = FocusRegistry::new();
        for entry in focus_entries(
            Destination::Chats,
            Locale::En,
            false,
            false,
            false,
            false,
            false,
            false,
        ) {
            registry.register(entry).expect("valid focus entry");
        }
        assert_eq!(registry.first().map(|e| e.id.as_str()), Some("nav-chats"));
        assert_eq!(
            registry.next(Some("nav-chats")).map(|e| e.id.as_str()),
            Some("nav-status")
        );
        let mut trapped = FocusRegistry::new();
        for entry in focus_entries(
            Destination::Chats,
            Locale::En,
            true,
            false,
            false,
            false,
            false,
            false,
        ) {
            trapped.register(entry).expect("valid focus entry");
        }
        assert!(trapped.is_trapped());
        assert_eq!(trapped.ordered_ids(), ["shell-dialog"]);
    }

    #[test]
    fn bottom_bar_is_the_native_five() {
        let bottom: Vec<&str> = NAV_ITEMS
            .iter()
            .filter(|item| item.bottom_bar)
            .map(|item| item.label(Locale::En))
            .collect();
        assert_eq!(bottom, ["Chats", "Status", "Communities", "Calls"]);
    }
}

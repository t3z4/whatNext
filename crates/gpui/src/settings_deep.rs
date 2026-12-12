//! Deep settings: every page under the settings panel, sliced
//! in the WhatsApp native anatomy, with whatNext's own settings
//! kept in their own section exactly as the settled egui shell
//! rules them (owner, 9 Dec 2026).
//!
//! Two families share this module and never mix. The WhatsApp
//! family mirrors the native client: Account, Privacy (last seen
//! and online, profile photo, About, status, read receipts,
//! groups, calls, blocked contacts, locked chats, the default
//! disappearing timer), Chats (theme, chat doodle, spell
//! check, replace text with emoji, enter to send, autoplay
//! animated images), Notifications, Storage and data, and
//! Help and feedback. The Keyboard shortcuts root row opens
//! the shortcuts dialog directly, the native entry's
//! destination; no shortcuts page stands behind it, and
//! the Chats theme row opens the theme chooser dialog the
//! same way, its pick staged until OK. The
//! whatNext family touches no WhatsApp account state and
//! drills from Advanced, its one root door in the egui row
//! order: Advanced (language, the renderer
//! statement, render scale, frame rate cap, animations,
//! debug logging, media quality and cache size, each
//! persisted under its egui key and applied at its shell
//! seam), Custom theme (accent,
//! gradient, the corner radius slider, the chat wallpaper),
//! and App lock setup. Wording, row order and option sets
//! port the egui pages (`crates/app/src/settings/`) and
//! their English locale strings. Rows the egui shell ruled
//! out stay out: no font size, backup or chat history page
//! under Chats, and no keep-chats-archived switch (its home
//! is the phone); the stored values still load and apply
//! through the caller, exactly as in egui.
//!
//! Stateless, like `primitives` and `info_dock`: the caller
//! entity owns [`SettingsDeepState`] plus the loaded account
//! data in [`SettingsDeepProps`], and receives one
//! [`SettingsAction`] per tap through a plain function pointer
//! wired with `Context::listener`. [`SettingsDeepState::apply`]
//! is the pure transition for the actions this module can
//! settle itself (navigation, toggles, pickers, the radius
//! slider, PIN entry length); it returns `false` for the
//! actions only the caller can run (editing the profile,
//! deleting the account, opening a help page, exporting a
//! chat, unblocking a contact), so nothing here silently
//! swallows a tap. The PIN itself is never held: state counts
//! entered digits only, and persisting or checking a code stays
//! with the caller.
//!
//! No invented data: names, phone, blocked and locked rows,
//! storage figures and the version string arrive from the
//! caller, and an unloaded value renders the native empty or
//! pending line instead of a fabricated one. Row icons paint
//! through the vector [`crate::icons`] facade (WDS and
//! Material paths, never font glyphs). Light and dark paint through
//! the one [`Theme`] token set; the custom-theme accent values
//! port `AccentChoice::rgb` from core, green resolving to the
//! scheme's own native accent untouched.

use gpui::{
    div, img, prelude::*, px, AnyElement, Context, Div, FontWeight, KeyDownEvent, ObjectFit, Role,
    Stateful, StyledImage,
};

use crate::a11y;

use crate::app_lock::{self, LockAction};
use crate::i18n::{self, Locale};
use crate::icons::{self, Icon};
use crate::model::{format_clock, Privacy};
use crate::platform::{self, ShortcutSection};
use crate::primitives::{slider, surface, SliderState};
use crate::theme::{Color, Theme};

/// Panel width in points: the native list width the settings
/// panel replaces (`Layout::chat_list`). The caller places the
/// panel as the left column or, in single-pane mode, full
/// width; this module never positions itself.
pub const WIDTH: f32 = 440.0;
/// Root menu row height (egui `settings_panel_row`).
pub const PANEL_ROW_H: f32 = 56.0;
/// Minimum page row height; two-line rows grow past it.
pub const ROW_MIN_H: f32 = 52.0;
/// Corner radius slider floor, step and ceiling (egui custom
/// theme: 0.25 to 2.0 in 0.05 steps, 1.0 is native).
pub const RADIUS_MIN: f32 = 0.25;
/// Radius slider snap step.
pub const RADIUS_STEP: f32 = 0.05;
/// Corner radius slider ceiling.
pub const RADIUS_MAX: f32 = 2.0;
/// Shortest app lock PIN the setup accepts (egui app lock).
pub const PIN_MIN_DIGITS: usize = 4;
/// Longest PIN entry the dial counts before ignoring taps.
pub const PIN_MAX_DIGITS: usize = crate::app_lock::MAX_PIN_LEN;

/// One deep-settings string in `locale`: the i18n catalog
/// first, then the source-locale wording the paint carried
/// before the catalog grew the key, the shell's
/// `label(key, fallback)` pattern. Every user-facing literal
/// on these pages resolves through here, so a missing key
/// degrades to the exact English paint, never a raw key.
#[must_use]
pub fn label(key: &'static str, fallback: &'static str, locale: Locale) -> &'static str {
    i18n::try_t(key, locale).unwrap_or(fallback)
}

/// One keyboard focus stop a settings page paints: a
/// row, a person row, the dictionary field, or one
/// stop for a whole segmented group. The shell focus
/// registry walks these in painted order; Enter and
/// Space dispatch `action`, and a segment group's
/// arrow keys dispatch the neighbouring segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsFocusStop {
    /// Stable stop id, the element's own id key.
    pub id: String,
    /// Accessible name for the registry.
    pub label: String,
    /// What Enter and Space dispatch.
    pub action: SettingsAction,
    /// Segment group facts, when this stop is one.
    pub segment: Option<SegmentFocus>,
}

/// A segmented group's keyboard facts: every
/// segment's action in painted order and which one
/// stands selected. The group is one Tab stop; the
/// arrows move selection and the ring follows the
/// selected segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentFocus {
    /// Each segment's action, painted order.
    pub actions: Vec<SettingsAction>,
    /// The selected segment's index.
    pub selected: usize,
}

impl SettingsFocusStop {
    /// The action an arrow key dispatches from this
    /// stop, wrapping at both ends; `None` for a plain
    /// row or a non-arrow key.
    #[must_use]
    pub fn arrow_action(&self, key: &str) -> Option<SettingsAction> {
        let segment = self.segment.as_ref()?;
        let target = segment_arrow_target(key, segment.selected, segment.actions.len())?;
        segment.actions.get(target).copied()
    }
}

thread_local! {
    /// Stops the page under construction painted, in
    /// order, while the shell collects them. Rendering
    /// is single-threaded per window; the collector
    /// stands only for the one render call.
    static FOCUS_STOPS: std::cell::RefCell<Option<Vec<SettingsFocusStop>>> =
        const { std::cell::RefCell::new(None) };
}

/// Run one settings render collecting the focus stops
/// it paints, in painted order, deduplicated by id.
pub fn collect_focus_stops<R>(render: impl FnOnce() -> R) -> (R, Vec<SettingsFocusStop>) {
    FOCUS_STOPS.with(|cell| *cell.borrow_mut() = Some(Vec::new()));
    let rendered = render();
    let stops = FOCUS_STOPS.with(|cell| cell.borrow_mut().take().unwrap_or_default());
    (rendered, stops)
}

fn register_focus_stop(stop: SettingsFocusStop) {
    FOCUS_STOPS.with(|cell| {
        if let Some(stops) = cell.borrow_mut().as_mut() {
            if !stops.iter().any(|standing| standing.id == stop.id) {
                stops.push(stop);
            }
        }
    });
}

/// Register one plain button stop (header back,
/// search clear, root and profile rows): the same
/// registry walk, ring and Enter/Space dispatch the
/// row grammar carries, for the controls that paint
/// outside it.
fn register_button_stop(id: &str, label: String, action: SettingsAction) {
    register_focus_stop(SettingsFocusStop { id: id.to_owned(), label, action, segment: None });
}

/// Whether the registry's standing stop names `id`:
/// that control paints its focus ring.
fn stop_focused(props: &SettingsDeepProps<'_>, id: &str) -> bool {
    props.focused_stop == Some(id)
}

// ----------------------------------------------------------------
// Pages
// ----------------------------------------------------------------

/// Which settings page stands open. `Root` is the panel menu;
/// every other variant is a page the caller shows in the
/// content area (or, single-pane, in place of the panel), and
/// [`SettingsPage::parent`] is where its header back arrow
/// steps. The caller owns the current value inside
/// [`SettingsDeepState`]; rows only ask for a change through
/// [`SettingsAction::OpenPage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SettingsPage {
    /// The settings panel menu itself.
    #[default]
    Root,
    /// Account: profile identity, security, account actions.
    Account,
    /// Profile: the own-profile editor (photo, About,
    /// name, reserved username, phone), drilled from the
    /// root profile block and the Account rows, the egui
    /// Edit profile panel.
    Profile,
    /// Privacy list.
    Privacy,
    /// One audience picker drilled inside Privacy.
    PrivacyAudience(AudienceKind),
    /// The contact list picker behind a list audience,
    /// drilled inside its audience page.
    PrivacyContacts(AudienceKind),
    /// Blocked contacts list.
    BlockedContacts,
    /// Locked chats list.
    LockedChats,
    /// Default disappearing-messages timer picker.
    DefaultTimer,
    /// Chats list, the egui Chat settings panel.
    Chats,
    /// Chat wallpaper picker, drilled from Custom theme
    /// where the egui shell keeps the wallpaper row.
    Wallpaper,
    /// Notifications page.
    Notifications,
    /// One notification category drilled inside
    /// Notifications, the egui category page.
    NotificationCategory(NotifyCategory),
    /// Storage and data page.
    Storage,
    /// Manage storage, drilled inside Storage: the
    /// clearable folders and the per-chat media rows.
    ManageStorage,
    /// Help and feedback page: an index over the three
    /// sub-pages below, the egui Help page.
    Help,
    /// One Help sub-page drilled inside Help, the egui
    /// About, project and WhatsApp help sub-pages.
    HelpSub(HelpKind),
    /// whatNext Advanced page. Not a WhatsApp setting.
    Advanced,
    /// whatNext Custom theme page. Not a WhatsApp setting.
    CustomTheme,
    /// whatNext App lock setup. Not a WhatsApp setting.
    AppLockSetup,
}

impl SettingsPage {
    /// Header title, the native page names.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Root => "Settings",
            Self::Account => "Account",
            Self::Profile => "Profile",
            Self::Privacy => "Privacy",
            Self::PrivacyAudience(kind) | Self::PrivacyContacts(kind) => kind.title(),
            Self::BlockedContacts => "Blocked contacts",
            Self::LockedChats => "Locked chats",
            Self::DefaultTimer => "Default message timer",
            Self::Chats => "Chat",
            Self::Wallpaper => "Chat wallpaper",
            Self::Notifications => "Notifications",
            Self::NotificationCategory(kind) => kind.title(),
            Self::Storage => "Storage and data",
            Self::ManageStorage => "Manage storage",
            Self::Help => "Help and feedback",
            Self::HelpSub(kind) => kind.title(),
            Self::Advanced => "Advanced",
            Self::CustomTheme => "Custom theme",
            Self::AppLockSetup => "App lock",
        }
    }

    /// Catalog key for [`SettingsPage::title`].
    #[must_use]
    pub const fn title_key(self) -> &'static str {
        match self {
            Self::Root => "nav.settings",
            Self::Account => "nav.account",
            Self::Profile => "settings.panel_profile",
            Self::Privacy => "settings.panel_privacy",
            Self::PrivacyAudience(kind) | Self::PrivacyContacts(kind) => kind.title_key(),
            Self::BlockedContacts => "privacy.blocked",
            Self::LockedChats => "privacy.locked_chats",
            Self::DefaultTimer => "privacy.default_timer",
            Self::Chats => "chats_page.title",
            Self::Wallpaper => "chats_page.wallpaper",
            Self::Notifications => "settings.notifications",
            Self::NotificationCategory(kind) => kind.title_key(),
            Self::Storage => "settings.storage_data",
            Self::ManageStorage => "settings.manage_storage",
            Self::Help => "settings.panel_help",
            Self::HelpSub(kind) => kind.title_key(),
            Self::Advanced => "settings.panel_advanced",
            Self::CustomTheme => "custom_theme.title",
            Self::AppLockSetup => "app_lock.title",
        }
    }

    /// Where the header back arrow leads; `None` at the root,
    /// whose header carries no back control. Audience, blocked,
    /// locked and timer pages drill inside Privacy and the
    /// wallpaper picker
    /// drills inside Custom theme, the egui steps. Account
    /// drills inside Privacy and Storage inside Chats, the
    /// pages whose rows open them; Custom theme and App lock
    /// drill inside Advanced, their egui home.
    #[must_use]
    pub const fn parent(self) -> Option<Self> {
        match self {
            Self::Root => None,
            Self::PrivacyContacts(kind) => Some(Self::PrivacyAudience(kind)),
            Self::PrivacyAudience(_)
            | Self::BlockedContacts
            | Self::LockedChats
            | Self::DefaultTimer => Some(Self::Privacy),
            Self::Storage => Some(Self::Chats),
            Self::Account => Some(Self::Privacy),
            Self::CustomTheme | Self::AppLockSetup => Some(Self::Advanced),
            Self::Wallpaper => Some(Self::CustomTheme),
            Self::ManageStorage => Some(Self::Storage),
            Self::NotificationCategory(_) => Some(Self::Notifications),
            Self::HelpSub(_) => Some(Self::Help),
            _ => Some(Self::Root),
        }
    }

    /// Whether the page belongs to whatNext itself rather than
    /// to the WhatsApp account. Advanced is the one whatNext
    /// door on the root panel, in the egui row order, and
    /// Custom theme and App lock drill inside it; nothing on
    /// them may read as a WhatsApp setting.
    #[must_use]
    pub const fn is_whatnext(self) -> bool {
        matches!(self, Self::Advanced | Self::CustomTheme | Self::AppLockSetup)
    }
}

/// One Help sub-page. The egui Help page is an index
/// over exactly these three, and no sub-page mixes the
/// two owners: About and the project are this app's,
/// WhatsApp help is WhatsApp's and Meta's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HelpKind {
    /// App facts and the Updates group.
    About,
    /// The whatNext project doors.
    Project,
    /// WhatsApp's own help doors.
    WhatsApp,
}

impl HelpKind {
    /// All sub-pages in the egui index order.
    pub const ALL: [Self; 3] = [Self::About, Self::Project, Self::WhatsApp];

    /// Index row and sub-page title, the same wording.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::About => "About",
            Self::Project => "The whatNext project",
            Self::WhatsApp => "WhatsApp help",
        }
    }

    /// Catalog key for [`HelpKind::title`].
    #[must_use]
    pub const fn title_key(self) -> &'static str {
        match self {
            Self::About => "help_page.about_row",
            Self::Project => "help_page.group_project",
            Self::WhatsApp => "help_page.group_whatsapp",
        }
    }
}

// ----------------------------------------------------------------
// Notifications vocabulary
// ----------------------------------------------------------------

/// One notification category row on the Notifications
/// page. The egui page drills each category into its own
/// page carrying the one switch; there is no master
/// switch above them, so the category switches are the
/// whole gate, exactly as the egui notify settings read
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NotifyCategory {
    /// Direct messages.
    Messages,
    /// Group messages, mentions and replies included.
    Groups,
    /// Status posts.
    Status,
    /// Incoming calls.
    Calls,
}

impl NotifyCategory {
    /// All categories in the egui row order.
    pub const ALL: [Self; 4] = [Self::Messages, Self::Groups, Self::Status, Self::Calls];

    /// Row and page title.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Messages => "Messages",
            Self::Groups => "Groups",
            Self::Status => "Status",
            Self::Calls => "Calls",
        }
    }

    /// Catalog key for [`NotifyCategory::title`].
    #[must_use]
    pub const fn title_key(self) -> &'static str {
        match self {
            Self::Messages => "notifications.messages_row",
            Self::Groups => "notifications.groups_row",
            Self::Status => "notifications.status_row",
            Self::Calls => "notifications.calls_row",
        }
    }

    /// The switch caption on the category page, the egui
    /// caption for the same switch.
    #[must_use]
    pub const fn caption(self) -> &'static str {
        match self {
            Self::Messages => "Get notified about new messages",
            Self::Groups => "Including @mentions and replies",
            Self::Status => "Get notified when contacts post a status",
            Self::Calls => "Get notified about incoming calls",
        }
    }

    /// Catalog key for [`NotifyCategory::caption`].
    #[must_use]
    pub const fn caption_key(self) -> &'static str {
        match self {
            Self::Messages => "notifications.messages_caption",
            Self::Groups => "notifications.groups_caption",
            Self::Status => "notifications.status_caption",
            Self::Calls => "notifications.calls_caption",
        }
    }

    /// Row icon, the egui category marks.
    const fn icon(self) -> Icon {
        match self {
            Self::Messages => Icon::Chat,
            Self::Groups => Icon::Group,
            Self::Status => Icon::Status,
            Self::Calls => Icon::Phone,
        }
    }

    /// The switch this category page flips.
    #[must_use]
    pub const fn toggle(self) -> SettingToggle {
        match self {
            Self::Messages => SettingToggle::NotifyMessages,
            Self::Groups => SettingToggle::NotifyGroups,
            Self::Status => SettingToggle::NotifyStatus,
            Self::Calls => SettingToggle::NotifyCalls,
        }
    }

    /// Focus stop id of the category row.
    const fn row_id(self) -> &'static str {
        match self {
            Self::Messages => "settings-notifications-messages",
            Self::Groups => "settings-notifications-groups",
            Self::Status => "settings-notifications-status",
            Self::Calls => "settings-notifications-calls",
        }
    }

    /// Focus stop id of the category page switch.
    const fn switch_id(self) -> &'static str {
        match self {
            Self::Messages => "settings-notifications-messages-show",
            Self::Groups => "settings-notifications-groups-show",
            Self::Status => "settings-notifications-status-show",
            Self::Calls => "settings-notifications-calls-show",
        }
    }
}

// ----------------------------------------------------------------
// Privacy vocabulary
// ----------------------------------------------------------------

/// One personal-information audience row on the Privacy page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudienceKind {
    /// Last seen and online (two radio groups on one page).
    LastSeen,
    /// Profile photo.
    ProfilePhoto,
    /// About text.
    About,
    /// Status updates.
    Status,
    /// Who can add me to groups.
    Groups,
    /// Who can call me.
    Calls,
}

impl AudienceKind {
    /// Row and page title.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::LastSeen => "Last seen and online",
            Self::ProfilePhoto => "Profile photo",
            Self::About => "About",
            Self::Status => "Status",
            Self::Groups => "Groups",
            Self::Calls => "Calls",
        }
    }

    /// Catalog key for [`AudienceKind::title`].
    #[must_use]
    pub const fn title_key(self) -> &'static str {
        match self {
            Self::LastSeen => "privacy.last_seen",
            Self::ProfilePhoto => "privacy.profile_photo",
            Self::About => "privacy.about_row",
            Self::Status => "privacy.status_row",
            Self::Groups => "privacy.groups_row",
            Self::Calls => "privacy.calls_row",
        }
    }

    /// Row icon in the privacy list, the native mark for
    /// each audience.
    const fn icon(self) -> Icon {
        match self {
            Self::LastSeen => Icon::Schedule,
            Self::ProfilePhoto => Icon::Person,
            Self::About => Icon::Info,
            Self::Status => Icon::Status,
            Self::Groups => Icon::Group,
            Self::Calls => Icon::Phone,
        }
    }

    /// The audiences the native picker offers for this row.
    /// Status is contacts-based with list audiences and no
    /// Everyone or Nobody; groups drop Nobody; calls carry
    /// the egui calladd set (everyone, known contacts, my
    /// contacts); the rest carry the full set.
    #[must_use]
    pub const fn options(self) -> &'static [Audience] {
        match self {
            Self::Status => &[
                Audience::MyContacts,
                Audience::MyContactsExcept,
                Audience::OnlyShareWith,
                Audience::CloseFriends,
            ],
            Self::Groups => &[Audience::Everyone, Audience::MyContacts, Audience::MyContactsExcept],
            Self::Calls => &[Audience::Everyone, Audience::KnownContacts, Audience::MyContacts],
            Self::LastSeen | Self::ProfilePhoto | Self::About => &[
                Audience::Everyone,
                Audience::MyContacts,
                Audience::MyContactsExcept,
                Audience::Nobody,
            ],
        }
    }
}

/// Who an audience row admits. The list audiences
/// (`MyContactsExcept`, `OnlyShareWith`, `CloseFriends`) carry
/// their member list with the caller; this module only names
/// the choice and reports the tap that opens the picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Audience {
    /// Everyone.
    #[default]
    Everyone,
    /// My contacts.
    MyContacts,
    /// Known contacts, the calls audience between everyone
    /// and my contacts (people the user has messaged).
    KnownContacts,
    /// My contacts except a caller-held list.
    MyContactsExcept,
    /// Only share with a caller-held list (status).
    OnlyShareWith,
    /// Close friends list (status).
    CloseFriends,
    /// Nobody.
    Nobody,
}

impl Audience {
    /// Picker label, the native wording.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Everyone => "Everyone",
            Self::MyContacts => "My contacts",
            Self::KnownContacts => "Known contacts",
            Self::MyContactsExcept => "My contacts except...",
            Self::OnlyShareWith => "Only share with...",
            Self::CloseFriends => "Close friends",
            Self::Nobody => "Nobody",
        }
    }

    /// Catalog key for [`Audience::label`].
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Everyone => "profile.everyone",
            Self::MyContacts => "privacy.status_contacts",
            Self::KnownContacts => "privacy.known_contacts",
            Self::MyContactsExcept => "privacy.contacts_except",
            Self::OnlyShareWith => "privacy.only_share_with",
            Self::CloseFriends => "privacy.status_close_friends",
            Self::Nobody => "privacy.nobody",
        }
    }

    /// Whether picking this audience needs the caller's
    /// contact list picker before it can stand.
    #[must_use]
    pub const fn needs_list(self) -> bool {
        matches!(self, Self::MyContactsExcept | Self::OnlyShareWith | Self::CloseFriends)
    }

    /// The demo model's coarser privacy value, for callers
    /// still wired to `model::Settings`. List audiences read
    /// as contacts there; the list itself never folds into
    /// the model.
    #[must_use]
    pub const fn to_model(self) -> Privacy {
        match self {
            Self::Everyone => Privacy::Everyone,
            Self::Nobody => Privacy::Nobody,
            Self::MyContacts
            | Self::KnownContacts
            | Self::MyContactsExcept
            | Self::OnlyShareWith
            | Self::CloseFriends => Privacy::MyContacts,
        }
    }

    /// The wire value a plain audience writes, in the
    /// protocol spellings the egui privacy page sends.
    /// List audiences return `None`: they write through
    /// their exception or status list, never bare, the
    /// egui no-withdrawal rule.
    #[must_use]
    pub const fn wire(self) -> Option<&'static str> {
        match self {
            Self::Everyone => Some("all"),
            Self::MyContacts => Some("contacts"),
            Self::KnownContacts => Some("known"),
            Self::Nobody => Some("none"),
            Self::MyContactsExcept | Self::OnlyShareWith | Self::CloseFriends => None,
        }
    }

    /// The audience a fetched wire value names. `known`
    /// stays its own audience, never folded into my
    /// contacts; a value outside the vocabulary returns
    /// `None` so the standing row keeps its last known
    /// value instead of a guessed neighbour.
    #[must_use]
    pub fn from_wire(value: &str) -> Option<Self> {
        match value {
            "all" => Some(Self::Everyone),
            "contacts" => Some(Self::MyContacts),
            "known" => Some(Self::KnownContacts),
            "none" => Some(Self::Nobody),
            "contact_blacklist" => Some(Self::MyContactsExcept),
            _ => None,
        }
    }
}

/// The Privacy row value for the status audience, the
/// egui `status_audience_label` wording: a list audience
/// reads as its list size, the plain audience as its name.
#[must_use]
pub fn status_audience_value(audience: Audience, count: usize, locale: Locale) -> String {
    let counted = |key: &'static str, fallback: &'static str| {
        label(key, fallback, locale).replace("{count}", &count.to_string())
    };
    match audience {
        Audience::MyContactsExcept => {
            counted("privacy.status_excluded_count", "{count} contacts excluded")
        }
        Audience::OnlyShareWith => {
            counted("privacy.status_shared_count", "Only share with {count} contacts")
        }
        Audience::CloseFriends => counted("privacy.status_included_count", "{count} included"),
        _ => label("privacy.status_contacts", "My contacts", locale).to_string(),
    }
}

/// Who can see when I am online, the second radio group on
/// the last seen page. Native offers exactly these two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum OnlineAudience {
    /// Everyone.
    #[default]
    Everyone,
    /// Whoever the last seen audience admits.
    SameAsLastSeen,
}

impl OnlineAudience {
    /// Both choices in picker order.
    pub const ALL: [Self; 2] = [Self::Everyone, Self::SameAsLastSeen];

    /// Picker label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Everyone => "Everyone",
            Self::SameAsLastSeen => "Same as last seen",
        }
    }

    /// Catalog key for [`OnlineAudience::label`].
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Everyone => "profile.everyone",
            Self::SameAsLastSeen => "privacy.same_as_last_seen",
        }
    }

    /// The wire value this choice writes (`online`
    /// accepts only these two, the egui cycle).
    #[must_use]
    pub const fn wire(self) -> &'static str {
        match self {
            Self::Everyone => "all",
            Self::SameAsLastSeen => "match_last_seen",
        }
    }

    /// The choice a fetched wire value names; anything
    /// else returns `None` and the standing row keeps
    /// its last known value.
    #[must_use]
    pub fn from_wire(value: &str) -> Option<Self> {
        match value {
            "all" => Some(Self::Everyone),
            "match_last_seen" => Some(Self::SameAsLastSeen),
            _ => None,
        }
    }
}

/// Default disappearing-messages timer for new chats, the
/// native four-step set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TimerChoice {
    /// Timer off.
    #[default]
    Off,
    /// 24 hours.
    Hours24,
    /// 7 days.
    Days7,
    /// 90 days.
    Days90,
}

impl TimerChoice {
    /// All durations in native order.
    pub const ALL: [Self; 4] = [Self::Off, Self::Hours24, Self::Days7, Self::Days90];

    /// Row label, also the value under the Privacy row.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Hours24 => "24 hours",
            Self::Days7 => "7 days",
            Self::Days90 => "90 days",
        }
    }

    /// The wire duration in seconds, 0 off.
    #[must_use]
    pub const fn secs(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Hours24 => 86_400,
            Self::Days7 => 604_800,
            Self::Days90 => 7_776_000,
        }
    }

    /// The choice a wire duration names; anything
    /// outside the protocol set is off.
    #[must_use]
    pub const fn from_secs(secs: u32) -> Self {
        match secs {
            86_400 => Self::Hours24,
            604_800 => Self::Days7,
            7_776_000 => Self::Days90,
            _ => Self::Off,
        }
    }

    /// Catalog key for [`TimerChoice::label`].
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Off => "profile.off",
            Self::Hours24 => "profile.duration_24h",
            Self::Days7 => "profile.duration_7d",
            Self::Days90 => "profile.duration_90d",
        }
    }
}

// ----------------------------------------------------------------
// Chats vocabulary
// ----------------------------------------------------------------

/// Theme choice. `System` resolves through the OS preference
/// in the caller, the same contract as `Scheme`: this module
/// paints whichever scheme the caller hands it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeChoice {
    /// Follow the system appearance.
    #[default]
    System,
    /// Light.
    Light,
    /// Dark.
    Dark,
}

impl ThemeChoice {
    /// All choices in the egui dialog order.
    pub const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::System];

    /// Picker label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "System default",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

/// Chat wallpaper choice. Swatches derive from the active
/// scheme's tokens, so the picker cannot drift from the chat
/// ground it previews; a photo wallpaper is the caller's
/// file picker, reported as its own action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WallpaperChoice {
    /// The native chat ground, doodle included when on.
    #[default]
    Default,
    /// Flat panel tone.
    SolidPanel,
    /// Flat raised tone.
    SolidRaised,
    /// Accent-washed ground.
    AccentWash,
    /// Outgoing-bubble ground.
    BubbleWash,
    /// A photo the user picked. Not a swatch tile: the
    /// photo row below the grid stands for it.
    Photo,
}

impl WallpaperChoice {
    /// All choices in picker order.
    pub const ALL: [Self; 5] =
        [Self::Default, Self::SolidPanel, Self::SolidRaised, Self::AccentWash, Self::BubbleWash];

    /// Picker label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::SolidPanel => "Solid",
            Self::SolidRaised => "Solid raised",
            Self::AccentWash => "Accent tint",
            Self::BubbleWash => "Chat tint",
            Self::Photo => "Photo",
        }
    }

    /// The stable key the choice persists under in the
    /// slot settings document.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::SolidPanel => "solid_panel",
            Self::SolidRaised => "solid_raised",
            Self::AccentWash => "accent_wash",
            Self::BubbleWash => "bubble_wash",
            Self::Photo => "photo",
        }
    }

    /// The choice a persisted key names; an unknown key
    /// rests on the native ground.
    #[must_use]
    pub fn from_key(key: &str) -> Self {
        match key {
            "solid_panel" => Self::SolidPanel,
            "solid_raised" => Self::SolidRaised,
            "accent_wash" => Self::AccentWash,
            "bubble_wash" => Self::BubbleWash,
            "photo" => Self::Photo,
            _ => Self::Default,
        }
    }

    /// The ground this choice paints under `theme`.
    #[must_use]
    pub fn ground(self, theme: Theme) -> Color {
        let colors = theme.colors;
        match self {
            Self::Default => colors.bg_chat,
            Self::SolidPanel => colors.bg_panel,
            Self::SolidRaised => colors.bg_panel_alt,
            Self::AccentWash => colors.bg_chat.mix(colors.accent, 0.16),
            Self::BubbleWash => colors.bg_chat.mix(colors.bubble_out, 0.45),
            // The photo paints over this ground; until its
            // bytes land the native ground stands.
            Self::Photo => colors.bg_chat,
        }
    }
}

/// Message font size, the native three steps. The point sizes
/// scale the preview; the caller applies the same step to the
/// conversation type ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FontSizeChoice {
    /// Small.
    Small,
    /// Medium, the native default.
    #[default]
    Medium,
    /// Large.
    Large,
}

impl FontSizeChoice {
    /// All steps in picker order.
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    /// Picker label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Small => "Small",
            Self::Medium => "Medium",
            Self::Large => "Large",
        }
    }

    /// The step a stored point size names.
    #[must_use]
    pub const fn from_points(points: u32) -> Self {
        match points {
            14 => Self::Small,
            18 => Self::Large,
            _ => Self::Medium,
        }
    }

    /// Preview body size in points for this step.
    #[must_use]
    pub const fn points(self) -> f32 {
        match self {
            Self::Small => 14.0,
            Self::Medium => 16.0,
            Self::Large => 18.0,
        }
    }
}

/// Chat backup cadence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BackupFrequency {
    /// Never back up automatically.
    #[default]
    Never,
    /// Daily.
    Daily,
    /// Weekly.
    Weekly,
    /// Monthly.
    Monthly,
}

impl BackupFrequency {
    /// All cadences in picker order.
    pub const ALL: [Self; 4] = [Self::Never, Self::Daily, Self::Weekly, Self::Monthly];

    /// Picker label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Never => "Never",
            Self::Daily => "Daily",
            Self::Weekly => "Weekly",
            Self::Monthly => "Monthly",
        }
    }
}

/// When media downloads itself (Storage and data).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AutoDownload {
    /// Never download automatically.
    Never,
    /// On Wi-Fi only.
    #[default]
    Wifi,
    /// On Wi-Fi and mobile data.
    WifiAndMobile,
}

impl AutoDownload {
    /// All choices in picker order.
    pub const ALL: [Self; 3] = [Self::Never, Self::Wifi, Self::WifiAndMobile];

    /// Segment label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Never => "Never",
            Self::Wifi => "Wi-Fi",
            Self::WifiAndMobile => "Wi-Fi + mobile",
        }
    }
}

/// Which media kind an auto-download row governs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaKind {
    /// Photos.
    Photos,
    /// Audio.
    Audio,
    /// Videos.
    Videos,
    /// Documents.
    Documents,
}

impl MediaKind {
    /// Row label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Photos => "Photos",
            Self::Audio => "Audio",
            Self::Videos => "Videos",
            Self::Documents => "Documents",
        }
    }
}

// ----------------------------------------------------------------
// whatNext vocabulary
// ----------------------------------------------------------------

/// App language (Advanced). `System` follows the OS locale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LanguageChoice {
    /// System default.
    #[default]
    System,
    /// English.
    English,
    /// Bahasa Indonesia.
    Indonesian,
}

impl LanguageChoice {
    /// All choices in picker order.
    pub const ALL: [Self; 3] = [Self::System, Self::English, Self::Indonesian];

    /// Segment label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "System default",
            Self::English => "English",
            Self::Indonesian => "Bahasa Indonesia",
        }
    }
}

/// Renderer (Advanced). Applies when whatNext restarts, which
/// the page caption says; the caller owns the restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RendererChoice {
    /// OpenGL (glow).
    #[default]
    OpenGl,
    /// Wgpu: Vulkan, Metal or DirectX 12.
    Wgpu,
}

impl RendererChoice {
    /// All choices in picker order.
    pub const ALL: [Self; 2] = [Self::OpenGl, Self::Wgpu];

    /// Segment label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OpenGl => "OpenGL",
            Self::Wgpu => "Wgpu",
        }
    }
}

/// Custom theme accent, porting core `AccentChoice`. Green is
/// the native accent itself, untouched in both schemes; the
/// other four carry a dark and a light step each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AccentChoice {
    /// The native WhatsApp green.
    #[default]
    Green,
    /// Blue.
    Blue,
    /// Purple.
    Purple,
    /// Orange.
    Orange,
    /// Pink.
    Pink,
}

impl AccentChoice {
    /// All five, in settings order.
    pub const ALL: [Self; 5] = [Self::Green, Self::Blue, Self::Purple, Self::Orange, Self::Pink];

    /// Swatch label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Orange => "Orange",
            Self::Pink => "Pink",
        }
    }

    /// The accent value under `theme` (core `AccentChoice::rgb`).
    #[must_use]
    pub fn color(self, theme: Theme) -> Color {
        let dark = theme.is_dark();
        let hex = match (self, dark) {
            (Self::Green, _) => return theme.colors.accent,
            (Self::Blue, true) => 0x3d_9bf5,
            (Self::Blue, false) => 0x0b_6ec9,
            (Self::Purple, true) => 0xa8_7ef0,
            (Self::Purple, false) => 0x6d_3fc9,
            (Self::Orange, true) => 0xf5_8c3d,
            (Self::Orange, false) => 0xc9_5a0b,
            (Self::Pink, true) => 0xf0_5e9e,
            (Self::Pink, false) => 0xc2_185b,
        };
        Color::opaque(hex)
    }
}

/// Where app lock setup stands. The caller persists the code
/// itself; this stage only drives which prompt paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AppLockStage {
    /// No setup in flight: the page shows the standing state.
    #[default]
    Idle,
    /// Choosing a new code.
    Create,
    /// Re-entering the new code to confirm it.
    Confirm,
    /// Entering the standing code to turn app lock off.
    Disable,
    /// Entering the standing code before choosing its
    /// replacement (change lock code).
    VerifyCurrent,
}

/// Why the standing setup prompt refused its entry. The
/// caller verifies and sets this; the page only paints
/// the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppLockError {
    /// The standing code did not match.
    WrongCode,
    /// The confirmation did not match the new code.
    Mismatch,
    /// The new code is shorter than the minimum.
    TooShort,
    /// The verifier could not be created (the OS
    /// randomness source failed); nothing changed.
    Unavailable,
}

impl AppLockError {
    /// The inline line for the refusal.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::WrongCode => "That code does not match.",
            Self::Mismatch => "Those codes do not match. Choose the code again.",
            Self::TooShort => "Use at least 4 digits.",
            Self::Unavailable => "The code could not be saved on this device. Nothing changed.",
        }
    }
}

impl AppLockStage {
    /// Prompt title for the stage.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Idle => "App lock",
            Self::Create => "Create a lock code",
            Self::Confirm => "Enter the PIN again to confirm",
            Self::Disable => "Turn off app lock",
            Self::VerifyCurrent => "Change lock code",
        }
    }
}

/// Every switch row across the pages, named once so the
/// caller matches one enum instead of twenty action variants.
/// The label each row paints lives with its page; this is the
/// identity the toggle reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingToggle {
    /// Account: security notifications.
    SecurityNotifications,
    /// Privacy: read receipts.
    ReadReceipts,
    /// Privacy advanced: disable link previews.
    DisableLinkPreviews,
    /// Chats: chat doodle background.
    ChatDoodle,
    /// Chats: Enter to send.
    EnterToSend,
    /// Chats: replace text with emoji.
    ReplaceEmoticons,
    /// Chats: autoplay animated images.
    AnimatedAutoplay,
    /// Chats: spell check.
    SpellCheck,
    /// Chats history: keep chats archived.
    KeepChatsArchived,
    /// Backup: include videos.
    BackupIncludeVideos,
    /// Backup: end-to-end encrypted backup.
    BackupEncrypted,
    /// Notifications: messages.
    NotifyMessages,
    /// Notifications: groups.
    NotifyGroups,
    /// Notifications: status.
    NotifyStatus,
    /// Notifications: calls.
    NotifyCalls,
    /// Notifications: notification sound.
    NotificationSound,
    /// Notifications: show preview.
    NotificationPreview,
    /// Notifications: outgoing message sound.
    OutgoingSound,
    /// Advanced: animations.
    Animations,
    /// Advanced: debug logging.
    DebugLogging,
    /// Custom theme: use custom theme.
    CustomThemeEnabled,
    /// Custom theme: gradient accent.
    GradientEnabled,
    /// App lock: standing on/off switch.
    AppLockEnabled,
    /// Help: silent once-a-day update check on launch.
    UpdateAutoCheck,
    /// Help: start at login (the egui About switch).
    Autostart,
    /// Help: keep whatNext in the system tray.
    TrayResidence,
}

// ----------------------------------------------------------------
// Own profile editor
// ----------------------------------------------------------------

/// Longest About the native editor accepts, counted in
/// chars like its counter (the egui About dialog's cap).
pub const ABOUT_MAX_CHARS: usize = 50;

/// The About dialog's duration choices, in seconds with
/// their catalog key and source label; `None`
/// is "until I change it", the native last choice (the
/// egui dialog's table whole).
pub const ABOUT_DURATIONS: [(Option<u64>, &str, &str); 6] = [
    (Some(3_600), "profile.my_about_dur_1h", "1 hour"),
    (Some(14_400), "profile.my_about_dur_4h", "4 hours"),
    (Some(28_800), "profile.my_about_dur_8h", "8 hours"),
    (Some(86_400), "profile.my_about_dur_1d", "1 day"),
    (Some(604_800), "profile.my_about_dur_1w", "1 week"),
    (None, "profile.my_about_duration", "Until I change it"),
];

/// The native preset thoughts: emoji, catalog key and
/// source label, the egui
/// dialog's table whole. A pick writes both into the
/// dialog draft; nothing saves until the confirm check.
pub const ABOUT_PRESETS: [(&str, &str, &str); 5] = [
    ("\u{1f7e2}", "profile.my_about_preset_available", "Available to chat"),
    ("\u{23f0}", "profile.my_about_preset_slow", "Slow to respond"),
    ("\u{1f973}", "profile.my_about_preset_friends", "Hanging with friends"),
    ("\u{2708}\u{fe0f}", "profile.my_about_preset_traveling", "Traveling"),
    ("\u{1f525}", "profile.my_about_preset_exciting", "Exciting!"),
];

/// The duration subline under the About row and inside
/// the dialog: "Until I change it", or the until moment
/// in the native form ("Until Thursday at 12:15") from
/// the caller's snapshot minute, the egui line whole.
#[must_use]
pub fn about_duration_line(expiry_secs: Option<u64>, now_minutes: i64, locale: Locale) -> String {
    match expiry_secs {
        None => label("profile.my_about_duration", "Until I change it", locale).to_owned(),
        Some(secs) => {
            let until = now_minutes + i64::try_from(secs / 60).unwrap_or(i64::MAX);
            let weekday = u32::try_from((until.div_euclid(24 * 60) + 4).rem_euclid(7)).unwrap_or(0);
            label("profile.my_about_until", "Until {weekday} at {time}", locale)
                .replace("{weekday}", i18n::weekday_name(locale, weekday))
                .replace("{time}", &format_clock(until))
        }
    }
}

/// The About dialog's own draft while it stands open: the
/// emoji and duration picks, seeded from the standing
/// values on open and written back only on confirm. The
/// thought text itself rides the editor's About draft, so
/// the shell's text routing and the 50-character cap stay
/// the one path; cancelling reseeds it from the standing
/// value, discarding the dialog's typing whole.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AboutDialogState {
    /// Emoji pick, empty for none.
    pub emoji: String,
    /// Duration pick; `None` never expires.
    pub expiry_secs: Option<u64>,
    /// The emoji grid stands open under the field.
    pub emoji_open: bool,
    /// The duration list stands open under its field.
    pub duration_open: bool,
}

/// One editable own-profile field. The photo saves as it
/// is picked and the reserved username has no edit path
/// in the backend contract, so neither is a field here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProfileField {
    /// Display name.
    Name,
    /// About text.
    About,
}

impl ProfileField {
    /// Section label, the native wording.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::About => "About",
        }
    }
}

/// The own-profile editor's draft and save standing, owned
/// by the caller beside [`SettingsDeepState`] (strings keep
/// it out of the `Copy` settings state). The draft is the
/// user's text: a read-back landing mid-edit never
/// overwrites it, and a refused save keeps it whole for a
/// retry. `saving` stands from dispatch until the backend
/// settles the save; the page locks its rows meanwhile,
/// the egui rule.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileEditorState {
    /// Display name draft.
    pub name: String,
    /// About draft.
    pub about: String,
    /// Standing About emoji, empty for none; the dialog
    /// confirm writes its pick here before the save
    /// dispatches, so a refused save retries from the
    /// attempted pair.
    pub about_emoji: String,
    /// Standing About duration; `None` never expires.
    pub about_expiry_secs: Option<u64>,
    /// The About dialog while it stands open.
    pub about_dialog: Option<AboutDialogState>,
    /// The field whose inline editor stands open. About
    /// edits through its dialog, never inline, the egui
    /// anatomy; the variant stays for the text routing.
    pub editing: Option<ProfileField>,
    /// A save is dispatched and unsettled.
    pub saving: bool,
    /// The last save's refusal, in user words.
    pub failed: Option<String>,
}

impl ProfileEditorState {
    /// Seeds the draft from the standing profile values.
    /// The caller reseeds on open and after a settled save,
    /// never over a draft being edited or saved.
    pub fn seed(&mut self, name: &str, about: &str) {
        self.name = name.to_owned();
        self.about = about.to_owned();
    }

    /// Seeds the About emoji and duration beside
    /// [`Self::seed`], from the standing settings.
    pub fn seed_about(&mut self, emoji: &str, expiry_secs: Option<u64>) {
        self.about_emoji = emoji.to_owned();
        self.about_expiry_secs = expiry_secs;
    }

    /// Opens the About dialog seeded from the standing
    /// emoji and duration, both pickers closed.
    pub fn open_about_dialog(&mut self) {
        self.about_dialog = Some(AboutDialogState {
            emoji: self.about_emoji.clone(),
            expiry_secs: self.about_expiry_secs,
            emoji_open: false,
            duration_open: false,
        });
    }

    /// The draft text behind one field.
    #[must_use]
    pub fn draft(&self, field: ProfileField) -> &str {
        match field {
            ProfileField::Name => &self.name,
            ProfileField::About => &self.about,
        }
    }

    /// Why this field's draft cannot save yet, as a catalog
    /// key and its source wording; `None` when it can. WhatsApp requires a
    /// name, and the About caps at the native counter.
    #[must_use]
    pub fn validation_error(&self, field: ProfileField) -> Option<(&'static str, &'static str)> {
        match field {
            ProfileField::Name if self.name.trim().is_empty() => {
                Some(("profile.my_name_empty", "Your name cannot be empty."))
            }
            ProfileField::About if self.about.chars().count() > ABOUT_MAX_CHARS => {
                Some(("profile.my_about_too_long", "About is limited to 50 characters."))
            }
            _ => None,
        }
    }
}

/// The open gradient stop editor: which stop, the hex
/// draft as typed, and why the last save refused. The
/// caller owns it beside [`SettingsDeepState`], like the
/// profile editor, because the draft is text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GradientEditorState {
    /// True edits the first stop, false the second.
    pub from: bool,
    /// The hex draft as typed (`#RRGGBB`).
    pub draft: String,
    /// Why the last save refused, as a catalog key and its
    /// source wording, painted under the field.
    pub error: Option<(&'static str, &'static str)>,
}

impl GradientEditorState {
    /// Open the editor on one stop's standing value.
    #[must_use]
    pub fn open(from: bool, hex: u32) -> Self {
        Self { from, draft: format!("#{hex:06X}"), error: None }
    }

    /// The parsed stop, when the draft is a full hex color.
    #[must_use]
    pub fn parsed(&self) -> Option<u32> {
        parse_hex_stop(&self.draft)
    }
}

/// Parse one gradient stop as typed: an optional `#`
/// then exactly six hex digits, the egui custom theme
/// field's rule. Anything else is refused, never guessed.
#[must_use]
pub fn parse_hex_stop(text: &str) -> Option<u32> {
    let digits = text.trim().strip_prefix('#').unwrap_or_else(|| text.trim());
    if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

// Catalog keys for the remaining picker vocabularies, each
// paired with the `label` fallback beside its enum above.
impl ThemeChoice {
    /// Catalog key for [`ThemeChoice::label`].
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::System => "chats_page.theme_system_default",
            Self::Light => "appearance.theme_light",
            Self::Dark => "appearance.theme_dark",
        }
    }
}

impl WallpaperChoice {
    /// Catalog key for [`WallpaperChoice::label`].
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Default => "chats_page.wallpaper_default",
            Self::SolidPanel => "chats_page.wallpaper_solid",
            Self::SolidRaised => "chats_page.wallpaper_solid_raised",
            Self::AccentWash => "chats_page.wallpaper_accent_tint",
            Self::BubbleWash => "chats_page.wallpaper_chat_tint",
            Self::Photo => "message.photo",
        }
    }
}

impl FontSizeChoice {
    /// Catalog key for [`FontSizeChoice::label`].
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Small => "chats_page.font_small",
            Self::Medium => "chats_page.font_medium",
            Self::Large => "chats_page.font_large",
        }
    }
}

impl BackupFrequency {
    /// Catalog key for [`BackupFrequency::label`].
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Never => "settings.never",
            Self::Daily => "chats_page.backup_daily",
            Self::Weekly => "chats_page.backup_weekly",
            Self::Monthly => "chats_page.backup_monthly",
        }
    }
}

impl AutoDownload {
    /// Catalog key for [`AutoDownload::label`].
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Never => "settings.never",
            Self::Wifi => "settings.download_wifi",
            Self::WifiAndMobile => "settings.download_wifi_mobile",
        }
    }
}

impl MediaKind {
    /// Catalog key for [`MediaKind::label`].
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Photos => "settings.media_photos",
            Self::Audio => "attach.audio",
            Self::Videos => "settings.media_videos",
            Self::Documents => "settings.media_documents",
        }
    }
}

impl LanguageChoice {
    /// Catalog key for [`LanguageChoice::label`]. The system
    /// choice resolves through the catalog like every other
    /// label; the two named languages paint their own names
    /// in both locales, as the catalogs record them.
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::System => "chats_page.theme_system_default",
            Self::English => "advanced_page.language_en",
            Self::Indonesian => "advanced_page.language_id",
        }
    }
}

impl RendererChoice {
    /// Catalog key for [`RendererChoice::label`].
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::OpenGl => "advanced_page.renderer_glow",
            Self::Wgpu => "advanced_page.renderer_wgpu_short",
        }
    }
}

impl AccentChoice {
    /// Catalog key for [`AccentChoice::label`].
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Green => "custom_theme.accent_green",
            Self::Blue => "custom_theme.accent_blue",
            Self::Purple => "custom_theme.accent_purple",
            Self::Orange => "custom_theme.accent_orange",
            Self::Pink => "custom_theme.accent_pink",
        }
    }
}

impl AppLockError {
    /// Catalog key for [`AppLockError::message`].
    #[must_use]
    pub const fn message_key(self) -> &'static str {
        match self {
            Self::WrongCode => "locked.wrong_code",
            Self::Mismatch => "app_lock.mismatch",
            Self::TooShort => "app_lock.pin_too_short",
            Self::Unavailable => "app_lock.save_failed",
        }
    }
}

impl AppLockStage {
    /// Catalog key for [`AppLockStage::title`].
    #[must_use]
    pub const fn title_key(self) -> &'static str {
        match self {
            Self::Idle => "app_lock.title",
            Self::Create => "app_lock.create_title",
            Self::Confirm => "app_lock.confirm_pin",
            Self::Disable => "app_lock.disable_title",
            Self::VerifyCurrent => "app_lock.change_title",
        }
    }
}

impl ProfileField {
    /// Catalog key for [`ProfileField::label`].
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Name => "profile.my_name",
            Self::About => "privacy.about_row",
        }
    }
}

// ----------------------------------------------------------------
// State
// ----------------------------------------------------------------

/// Everything the deep settings pages paint that the caller
/// owns as values. Copy on purpose: the caller entity keeps
/// one, hands `&state` to [`render`] each frame, and folds
/// taps back through [`SettingsDeepState::apply`] (or its own
/// match for the actions `apply` leaves to it). Loaded account
/// data (names, lists, usage) is not state and rides in
/// [`SettingsDeepProps`] instead.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SettingsDeepState {
    /// The page standing open.
    pub page: SettingsPage,
    /// Account: security notifications switch.
    pub security_notifications: bool,
    /// Privacy: last seen audience.
    pub last_seen: Audience,
    /// Privacy: online audience (its own group on the
    /// last seen page).
    pub online: OnlineAudience,
    /// Privacy: profile photo audience.
    pub profile_photo: Audience,
    /// Privacy: About audience.
    pub about_audience: Audience,
    /// Privacy: status audience.
    pub status_audience: Audience,
    /// Privacy: groups audience.
    pub groups_audience: Audience,
    /// Privacy: calls audience.
    pub calls_audience: Audience,
    /// Privacy: read receipts switch.
    pub read_receipts: bool,
    /// Privacy advanced: disable link previews switch.
    pub disable_link_previews: bool,
    /// Privacy: default disappearing timer.
    pub default_timer: TimerChoice,
    /// Chats: theme choice.
    pub theme_choice: ThemeChoice,
    /// Chats: wallpaper choice.
    pub wallpaper: WallpaperChoice,
    /// Chats: doodle background switch.
    pub chat_doodle: bool,
    /// Chats: font size step.
    pub font_size: FontSizeChoice,
    /// Chats: Enter to send switch.
    pub enter_to_send: bool,
    /// Chats: replace text with emoji switch.
    pub replace_emoticons: bool,
    /// Chats: autoplay animated images switch.
    pub animated_autoplay: bool,
    /// Chats: spell check switch.
    pub spell_check: bool,
    /// Chats history: keep chats archived switch.
    pub keep_chats_archived: bool,
    /// Backup: cadence.
    pub backup_frequency: BackupFrequency,
    /// Backup: include videos switch.
    pub backup_include_videos: bool,
    /// Backup: end-to-end encrypted backup switch.
    pub backup_encrypted: bool,
    /// Notifications: messages switch.
    pub notify_messages: bool,
    /// Notifications: groups switch.
    pub notify_groups: bool,
    /// Notifications: status switch.
    pub notify_status: bool,
    /// Notifications: calls switch.
    pub notify_calls: bool,
    /// Notifications: sound switch.
    pub notification_sound: bool,
    /// Notifications: preview switch.
    pub notification_preview: bool,
    /// Notifications: outgoing sound switch.
    pub outgoing_sound: bool,
    /// Storage: auto-download for photos.
    pub download_photos: AutoDownload,
    /// Storage: auto-download for audio.
    pub download_audio: AutoDownload,
    /// Storage: auto-download for videos.
    pub download_videos: AutoDownload,
    /// Storage: auto-download for documents.
    pub download_documents: AutoDownload,
    /// Advanced: app language.
    pub language: LanguageChoice,
    /// Advanced: renderer.
    pub renderer: RendererChoice,
    /// Advanced: render scale percent (75..=150), the
    /// resolution the interface paints at.
    pub render_scale: u32,
    /// Advanced: frame rate cap, 0 is unlimited.
    pub frame_cap: u32,
    /// Advanced: animations switch.
    pub animations: bool,
    /// Advanced: debug logging switch.
    pub debug_logging: bool,
    /// Advanced: media quality ceiling in pixels.
    pub media_quality_px: u32,
    /// Advanced: cache size percent.
    pub cache_scale: u32,
    /// Custom theme: opt-in switch. Off paints native exactly.
    pub custom_theme_enabled: bool,
    /// Custom theme: accent choice.
    pub accent: AccentChoice,
    /// Custom theme: gradient accent switch.
    pub gradient_enabled: bool,
    /// Custom theme: gradient first stop (`0xRRGGBB`).
    pub gradient_from: u32,
    /// Custom theme: gradient second stop (`0xRRGGBB`).
    pub gradient_to: u32,
    /// Custom theme: corner radius scale slider state.
    pub radius_slider: SliderState,
    /// App lock: standing on/off state.
    pub app_lock_enabled: bool,
    /// App lock: setup stage.
    pub app_lock_stage: AppLockStage,
    /// App lock: digits entered in the standing prompt. The
    /// digits themselves are never stored here.
    pub pin_len: usize,
    /// App lock: password prompt instead of the PIN dial.
    pub pin_use_password: bool,
    /// App lock: password entry shown in plain text.
    pub pin_reveal: bool,
    /// App lock: why the standing prompt last refused.
    pub app_lock_error: Option<AppLockError>,
    /// Help: automatic update checks switch.
    pub update_auto_check: bool,
    /// Help: start at login switch, off by default.
    pub autostart: bool,
    /// Help: system tray residence switch, on by default.
    pub tray_residence: bool,
}

impl Default for SettingsDeepState {
    fn default() -> Self {
        Self {
            page: SettingsPage::Root,
            security_notifications: false,
            last_seen: Audience::Everyone,
            online: OnlineAudience::Everyone,
            profile_photo: Audience::Everyone,
            about_audience: Audience::Everyone,
            status_audience: Audience::MyContacts,
            groups_audience: Audience::Everyone,
            calls_audience: Audience::Everyone,
            read_receipts: true,
            disable_link_previews: false,
            default_timer: TimerChoice::Off,
            theme_choice: ThemeChoice::System,
            wallpaper: WallpaperChoice::Default,
            chat_doodle: true,
            font_size: FontSizeChoice::Medium,
            enter_to_send: true,
            replace_emoticons: true,
            animated_autoplay: true,
            spell_check: true,
            keep_chats_archived: true,
            backup_frequency: BackupFrequency::Never,
            backup_include_videos: false,
            backup_encrypted: false,
            notify_messages: true,
            notify_groups: true,
            notify_status: false,
            notify_calls: true,
            notification_sound: true,
            notification_preview: false,
            outgoing_sound: false,
            download_photos: AutoDownload::Wifi,
            download_audio: AutoDownload::Wifi,
            download_videos: AutoDownload::Never,
            download_documents: AutoDownload::Wifi,
            language: LanguageChoice::System,
            renderer: RendererChoice::OpenGl,
            render_scale: 100,
            frame_cap: 0,
            animations: true,
            debug_logging: false,
            media_quality_px: 1024,
            cache_scale: 100,
            custom_theme_enabled: false,
            accent: AccentChoice::Green,
            gradient_enabled: false,
            // The egui gradient defaults, seeded when the
            // gradient first turns on.
            gradient_from: 0x7c_3aed,
            gradient_to: 0xdb_2777,
            radius_slider: SliderState::new(RADIUS_MIN, RADIUS_MAX, RADIUS_STEP, 1.0),
            app_lock_enabled: false,
            app_lock_stage: AppLockStage::Idle,
            pin_len: 0,
            pin_use_password: false,
            pin_reveal: false,
            app_lock_error: None,
            update_auto_check: true,
            autostart: false,
            tray_residence: true,
        }
    }
}

impl SettingsDeepState {
    /// The standing audience for a kind, for the Privacy row
    /// value and the picker check.
    #[must_use]
    pub const fn audience(&self, kind: AudienceKind) -> Audience {
        match kind {
            AudienceKind::LastSeen => self.last_seen,
            AudienceKind::ProfilePhoto => self.profile_photo,
            AudienceKind::About => self.about_audience,
            AudienceKind::Status => self.status_audience,
            AudienceKind::Groups => self.groups_audience,
            AudienceKind::Calls => self.calls_audience,
        }
    }

    /// The same values standing on `page`. State is `Copy`, so
    /// a caller that routes straight to one page (app lock
    /// setup from a lock door) paints that page without
    /// mutating the page its
    /// own settings panel stands on; every other value, the
    /// standing theme choice and app lock stage included,
    /// carries over untouched.
    #[must_use]
    pub const fn at_page(mut self, page: SettingsPage) -> Self {
        self.page = page;
        self
    }

    /// The standing switch value for a toggle identity.
    #[must_use]
    pub const fn toggle_value(&self, toggle: SettingToggle) -> bool {
        match toggle {
            SettingToggle::SecurityNotifications => self.security_notifications,
            SettingToggle::ReadReceipts => self.read_receipts,
            SettingToggle::DisableLinkPreviews => self.disable_link_previews,
            SettingToggle::ChatDoodle => self.chat_doodle,
            SettingToggle::EnterToSend => self.enter_to_send,
            SettingToggle::ReplaceEmoticons => self.replace_emoticons,
            SettingToggle::AnimatedAutoplay => self.animated_autoplay,
            SettingToggle::SpellCheck => self.spell_check,
            SettingToggle::KeepChatsArchived => self.keep_chats_archived,
            SettingToggle::BackupIncludeVideos => self.backup_include_videos,
            SettingToggle::BackupEncrypted => self.backup_encrypted,
            SettingToggle::NotifyMessages => self.notify_messages,
            SettingToggle::NotifyGroups => self.notify_groups,
            SettingToggle::NotifyStatus => self.notify_status,
            SettingToggle::NotifyCalls => self.notify_calls,
            SettingToggle::NotificationSound => self.notification_sound,
            SettingToggle::NotificationPreview => self.notification_preview,
            SettingToggle::OutgoingSound => self.outgoing_sound,
            SettingToggle::Animations => self.animations,
            SettingToggle::DebugLogging => self.debug_logging,
            SettingToggle::CustomThemeEnabled => self.custom_theme_enabled,
            SettingToggle::GradientEnabled => self.gradient_enabled,
            SettingToggle::AppLockEnabled => self.app_lock_enabled,
            SettingToggle::UpdateAutoCheck => self.update_auto_check,
            SettingToggle::Autostart => self.autostart,
            SettingToggle::TrayResidence => self.tray_residence,
        }
    }

    fn flip(&mut self, toggle: SettingToggle) {
        let slot = match toggle {
            SettingToggle::SecurityNotifications => &mut self.security_notifications,
            SettingToggle::ReadReceipts => &mut self.read_receipts,
            SettingToggle::DisableLinkPreviews => &mut self.disable_link_previews,
            SettingToggle::ChatDoodle => &mut self.chat_doodle,
            SettingToggle::EnterToSend => &mut self.enter_to_send,
            SettingToggle::ReplaceEmoticons => &mut self.replace_emoticons,
            SettingToggle::AnimatedAutoplay => &mut self.animated_autoplay,
            SettingToggle::SpellCheck => &mut self.spell_check,
            SettingToggle::KeepChatsArchived => &mut self.keep_chats_archived,
            SettingToggle::BackupIncludeVideos => &mut self.backup_include_videos,
            SettingToggle::BackupEncrypted => &mut self.backup_encrypted,
            SettingToggle::NotifyMessages => &mut self.notify_messages,
            SettingToggle::NotifyGroups => &mut self.notify_groups,
            SettingToggle::NotifyStatus => &mut self.notify_status,
            SettingToggle::NotifyCalls => &mut self.notify_calls,
            SettingToggle::NotificationSound => &mut self.notification_sound,
            SettingToggle::NotificationPreview => &mut self.notification_preview,
            SettingToggle::OutgoingSound => &mut self.outgoing_sound,
            SettingToggle::Animations => &mut self.animations,
            SettingToggle::DebugLogging => &mut self.debug_logging,
            SettingToggle::CustomThemeEnabled => &mut self.custom_theme_enabled,
            SettingToggle::GradientEnabled => &mut self.gradient_enabled,
            SettingToggle::AppLockEnabled => &mut self.app_lock_enabled,
            SettingToggle::UpdateAutoCheck => &mut self.update_auto_check,
            SettingToggle::Autostart => &mut self.autostart,
            SettingToggle::TrayResidence => &mut self.tray_residence,
        };
        *slot = !*slot;
    }

    /// The standing auto-download choice for a media kind.
    #[must_use]
    pub const fn auto_download(&self, kind: MediaKind) -> AutoDownload {
        match kind {
            MediaKind::Photos => self.download_photos,
            MediaKind::Audio => self.download_audio,
            MediaKind::Videos => self.download_videos,
            MediaKind::Documents => self.download_documents,
        }
    }

    /// Fold one tap into the state. Returns `true` when the
    /// action settled here (navigation, a toggle, a picker, a
    /// slider step, PIN entry); `false` hands the action back
    /// to the caller, which owns the account, the filesystem
    /// and the browser. Two cases deserve care:
    ///
    /// * A list audience pick settles the choice but the
    ///   caller still opens its contact list picker; check
    ///   [`Audience::needs_list`] on the action.
    /// * The app lock switch never flips directly: turning it
    ///   on starts the create prompt and turning it off starts
    ///   the disable prompt, and only a completed prompt (the
    ///   caller having verified the code) changes the standing
    ///   state. `apply` advances the stage; the caller decides
    ///   whether a confirm or disable entry was right and may
    ///   reset the stage instead of letting it complete.
    pub fn apply(&mut self, action: SettingsAction) -> bool {
        match action {
            SettingsAction::OpenPage(page) => {
                self.page = page;
                if page != SettingsPage::AppLockSetup {
                    self.app_lock_stage = AppLockStage::Idle;
                    self.pin_len = 0;
                }
                true
            }
            SettingsAction::Back => {
                if let Some(parent) = self.page.parent() {
                    self.page = parent;
                    self.app_lock_stage = AppLockStage::Idle;
                    self.pin_len = 0;
                    true
                } else {
                    false
                }
            }
            SettingsAction::Toggle(SettingToggle::AppLockEnabled) => {
                self.app_lock_stage = if self.app_lock_enabled {
                    AppLockStage::Disable
                } else {
                    AppLockStage::Create
                };
                self.pin_len = 0;
                true
            }
            // Honest gates: these switches have no
            // backing in this build (no security-code
            // watch, no chat backup), so the pages paint
            // their reason instead of a switch and a
            // stray action settles nothing here.
            SettingsAction::Toggle(
                SettingToggle::SecurityNotifications
                | SettingToggle::BackupIncludeVideos
                | SettingToggle::BackupEncrypted,
            ) => false,
            SettingsAction::Toggle(toggle) => {
                self.flip(toggle);
                true
            }
            SettingsAction::SetAudience { kind, audience } => {
                match kind {
                    AudienceKind::LastSeen => self.last_seen = audience,
                    AudienceKind::ProfilePhoto => self.profile_photo = audience,
                    AudienceKind::About => self.about_audience = audience,
                    AudienceKind::Status => self.status_audience = audience,
                    AudienceKind::Groups => self.groups_audience = audience,
                    AudienceKind::Calls => self.calls_audience = audience,
                }
                true
            }
            SettingsAction::SetOnlineAudience(audience) => {
                self.online = audience;
                true
            }
            SettingsAction::SetDefaultTimer(timer) => {
                self.default_timer = timer;
                true
            }
            SettingsAction::SetThemeChoice(choice) => {
                self.theme_choice = choice;
                true
            }
            SettingsAction::SetWallpaper(choice) => {
                self.wallpaper = choice;
                true
            }
            SettingsAction::SetFontSize(choice) => {
                self.font_size = choice;
                true
            }
            SettingsAction::SetBackupFrequency(_) => false,
            SettingsAction::SetAutoDownload { kind, choice } => {
                match kind {
                    MediaKind::Photos => self.download_photos = choice,
                    MediaKind::Audio => self.download_audio = choice,
                    MediaKind::Videos => self.download_videos = choice,
                    MediaKind::Documents => self.download_documents = choice,
                }
                true
            }
            SettingsAction::SetLanguage(choice) => {
                self.language = choice;
                true
            }
            // The renderer row is a statement, not a
            // choice: GPUI is the renderer, so a stray
            // pick settles nothing. The other advanced
            // choices settle only inside the offered
            // sets the egui page paints, so a value the
            // page cannot show never stands.
            SettingsAction::SetRenderer(_) => false,
            SettingsAction::SetRenderScale(percent) => {
                if !matches!(percent, 75 | 90 | 100 | 110 | 125 | 150) {
                    return false;
                }
                self.render_scale = percent;
                true
            }
            SettingsAction::SetFrameCap(cap) => {
                if !matches!(cap, 0 | 30 | 60 | 120) {
                    return false;
                }
                self.frame_cap = cap;
                true
            }
            SettingsAction::SetMediaQuality(px) => {
                if !matches!(px, 512 | 1024 | 2048) {
                    return false;
                }
                self.media_quality_px = px;
                true
            }
            SettingsAction::SetCacheScale(percent) => {
                if !matches!(percent, 50 | 100 | 200 | 400) {
                    return false;
                }
                self.cache_scale = percent;
                true
            }
            SettingsAction::SetAccent(accent) => {
                self.accent = accent;
                self.gradient_enabled = false;
                true
            }
            SettingsAction::RadiusStep(steps) => {
                self.radius_slider.step_by(steps);
                true
            }
            SettingsAction::RadiusPreset(scale_x100) => {
                self.radius_slider.set_value(scale_x100 as f32 / 100.0);
                true
            }
            SettingsAction::RadiusDrag(scale_x100) => {
                self.radius_slider.set_value(scale_x100 as f32 / 100.0);
                true
            }
            SettingsAction::ResetCustomTheme => {
                self.custom_theme_enabled = false;
                self.accent = AccentChoice::Green;
                self.gradient_enabled = false;
                self.radius_slider.set_value(1.0);
                true
            }
            SettingsAction::PinDigit(_) => {
                if self.app_lock_stage != AppLockStage::Idle && self.pin_len < PIN_MAX_DIGITS {
                    self.pin_len += 1;
                }
                true
            }
            SettingsAction::PinDelete => {
                self.pin_len = self.pin_len.saturating_sub(1);
                true
            }
            SettingsAction::PinContinue => {
                if self.pin_len < PIN_MIN_DIGITS {
                    return true;
                }
                // Only Create advances here. Confirm,
                // Disable and VerifyCurrent settle with
                // the caller, who holds the entry and the
                // verifier: this module never flips the
                // standing state on an unverified entry.
                if self.app_lock_stage == AppLockStage::Create {
                    self.app_lock_stage = AppLockStage::Confirm;
                    self.pin_len = 0;
                    self.app_lock_error = None;
                }
                true
            }
            SettingsAction::CancelAppLockSetup => {
                self.app_lock_stage = AppLockStage::Idle;
                self.pin_len = 0;
                self.pin_reveal = false;
                self.app_lock_error = None;
                true
            }
            SettingsAction::PinClear => {
                self.pin_len = 0;
                true
            }
            SettingsAction::TogglePinReveal => {
                self.pin_reveal = !self.pin_reveal;
                true
            }
            SettingsAction::TogglePinPassword => {
                self.pin_use_password = !self.pin_use_password;
                self.pin_len = 0;
                self.pin_reveal = false;
                self.app_lock_error = None;
                true
            }
            // Caller-owned effects: account edits, destructive
            // confirmations, external pages, file and list
            // pickers, and anything that leaves this panel.
            SettingsAction::OpenShortcutsDialog
            | SettingsAction::OpenThemeDialog
            | SettingsAction::ClearSearch
            | SettingsAction::EditSettingsSearch
            | SettingsAction::FocusPinPassword
            | SettingsAction::EditSpellPersonal
            | SettingsAction::EditProfile
            | SettingsAction::EditAbout
            | SettingsAction::EditProfileField(_)
            | SettingsAction::SaveProfileField(_)
            | SettingsAction::CancelProfileEdit
            | SettingsAction::OpenAboutDialog
            | SettingsAction::CloseAboutDialog
            | SettingsAction::ToggleAboutEmojiPicker
            | SettingsAction::PickAboutEmoji(_)
            | SettingsAction::ToggleAboutDurationPicker
            | SettingsAction::PickAboutDuration(_)
            | SettingsAction::PickAboutPreset(_)
            | SettingsAction::OpenAboutVisibility
            | SettingsAction::ConfirmAboutDialog
            | SettingsAction::ChangeProfilePhoto
            | SettingsAction::CopyProfilePhone
            | SettingsAction::ChangeNumber
            | SettingsAction::TwoStepVerification
            | SettingsAction::RequestAccountInfo
            | SettingsAction::DeleteAccount
            | SettingsAction::BlockContact
            | SettingsAction::UnblockContact(_)
            | SettingsAction::OpenLockedChat(_)
            | SettingsAction::PickWallpaperPhoto
            | SettingsAction::BackUpNow
            | SettingsAction::ExportChat
            | SettingsAction::ArchiveAllChats
            | SettingsAction::ClearAllChats
            | SettingsAction::DeleteAllChats
            | SettingsAction::SendTestNotification
            | SettingsAction::ClearVideoCache
            | SettingsAction::ClearDownloads
            | SettingsAction::ClearChatMedia(_)
            | SettingsAction::OpenHelpCenter
            | SettingsAction::OpenPrivacyPolicy
            | SettingsAction::OpenRepository
            | SettingsAction::OpenReleases
            | SettingsAction::ReportBug
            | SettingsAction::CheckForUpdates
            | SettingsAction::EditGradientStop { .. }
            | SettingsAction::SaveGradientStop
            | SettingsAction::CancelGradientStop
            | SettingsAction::LockNow
            | SettingsAction::TogglePrivacyContact { .. }
            | SettingsAction::ToggleStatusCrossPost { .. }
            | SettingsAction::ChangeAppLockCode => false,
        }
    }
}

// ----------------------------------------------------------------
// Actions
// ----------------------------------------------------------------

/// Everything a deep settings page can ask the caller to do.
/// Confirmations for the destructive tail (delete account,
/// clear or delete all chats) are the caller's dialogs; the
/// page only reports the tap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    /// Drill into a page (root rows and sub-page rows).
    OpenPage(SettingsPage),
    /// Header back arrow: step to the page's parent.
    Back,
    /// Root Keyboard shortcuts row: the caller opens the
    /// shortcuts dialog, the native entry's destination.
    /// No page stands behind the row.
    OpenShortcutsDialog,
    /// Chats Theme row: the caller opens the theme
    /// chooser dialog, the native row's destination.
    /// No page stands behind the row, and the pick
    /// stages in the dialog until OK commits it.
    OpenThemeDialog,
    /// Root search clear control. The query text itself is
    /// caller-owned input, like the composer draft.
    ClearSearch,
    /// Root search field tapped or tabbed to: the caller
    /// routes typing into the query.
    EditSettingsSearch,
    /// App lock password field tapped or tabbed to: the
    /// setup keyboard already owns typing, so the caller
    /// only records the standing stop.
    FocusPinPassword,
    /// A switch row flipped.
    Toggle(SettingToggle),
    /// Chats: the personal dictionary field was tapped;
    /// the caller owns the text and its persistence.
    EditSpellPersonal,
    /// Account: profile row (name and photo editor).
    EditProfile,
    /// Account: About row.
    EditAbout,
    /// Profile: open one field's inline editor.
    EditProfileField(ProfileField),
    /// Profile: commit the open field's draft. The caller
    /// dispatches it and settles on the backend's answer;
    /// this module never claims the save.
    SaveProfileField(ProfileField),
    /// Profile: abandon the open field's draft.
    CancelProfileEdit,
    /// Profile: the About row, opening its dialog
    /// (emoji, thought, visibility, duration, presets).
    OpenAboutDialog,
    /// About dialog: the X, the scrim or Escape; the
    /// draft is discarded whole.
    CloseAboutDialog,
    /// About dialog: the emoji button toggles its grid.
    ToggleAboutEmojiPicker,
    /// About dialog: an emoji grid pick, by index into
    /// the caller's catalog slice.
    PickAboutEmoji(usize),
    /// About dialog: the duration field toggles its list.
    ToggleAboutDurationPicker,
    /// About dialog: a duration pick, seconds from the
    /// save; `None` never expires.
    PickAboutDuration(Option<u64>),
    /// About dialog: a preset thought pick, by index
    /// into [`ABOUT_PRESETS`].
    PickAboutPreset(usize),
    /// About dialog: the visibility row; the caller
    /// opens Privacy on the About audience page, where
    /// the audience actually lives.
    OpenAboutVisibility,
    /// About dialog: the confirm check; the caller
    /// dispatches the save and settles on the answer.
    ConfirmAboutDialog,
    /// Profile: the avatar disc, change the profile photo
    /// (the caller's file picker; the pick saves at once).
    ChangeProfilePhoto,
    /// Profile: copy the phone row's number.
    CopyProfilePhone,
    /// Account: change number.
    ChangeNumber,
    /// Account: two-step verification setup.
    TwoStepVerification,
    /// Account: request account info report.
    RequestAccountInfo,
    /// Account: delete account (danger).
    DeleteAccount,
    /// An audience was picked for a privacy row. List
    /// audiences still need the caller's contact picker.
    SetAudience {
        /// The privacy row.
        kind: AudienceKind,
        /// The picked audience.
        audience: Audience,
    },
    /// The online audience was picked (last seen page).
    SetOnlineAudience(OnlineAudience),
    /// A contact row in the privacy list picker was
    /// toggled; the index names the caller's contact
    /// slice and the caller writes the whole new list.
    TogglePrivacyContact {
        /// The audience being edited.
        kind: AudienceKind,
        /// Index into the caller's privacy contacts.
        index: usize,
    },
    /// Privacy status page: a cross-post switch flipped.
    /// The caller writes the standing status record with
    /// the one flag changed, the egui cross-post rows.
    ToggleStatusCrossPost {
        /// True for Facebook, false for Instagram.
        facebook: bool,
    },
    /// Blocked page: block a contact (picker).
    BlockContact,
    /// Blocked page: unblock the row at this index into the
    /// caller's blocked slice.
    UnblockContact(usize),
    /// Locked chats page: open the row at this index into
    /// the caller's locked slice (authentication is the
    /// caller's).
    OpenLockedChat(usize),
    /// Default disappearing timer picked.
    SetDefaultTimer(TimerChoice),
    /// Theme dialog OK: the staged choice commits.
    /// A radio pick inside the dialog never sends
    /// this; only the confirming action does.
    SetThemeChoice(ThemeChoice),
    /// Wallpaper choice picked.
    SetWallpaper(WallpaperChoice),
    /// Wallpaper page: choose a photo (file picker).
    PickWallpaperPhoto,
    /// Font size step picked.
    SetFontSize(FontSizeChoice),
    /// Backup cadence picked.
    SetBackupFrequency(BackupFrequency),
    /// Backup page: back up now.
    BackUpNow,
    /// Chat history: export a chat.
    ExportChat,
    /// Chat history: archive all chats.
    ArchiveAllChats,
    /// Chat history: clear all chats (danger).
    ClearAllChats,
    /// Chat history: delete all chats (danger).
    DeleteAllChats,
    /// Notifications: send a test notification.
    SendTestNotification,
    /// Storage: clear the cached videos folder. The
    /// caller confirms first; the files re-download on
    /// next play.
    ClearVideoCache,
    /// Storage: clear the saved downloads folder. The
    /// caller confirms first; these are the user's own
    /// saved files.
    ClearDownloads,
    /// Storage: clear one chat's saved and cached
    /// media; the index names the caller's manage-row
    /// slice and the caller confirms first.
    ClearChatMedia(usize),
    /// An auto-download choice was picked.
    SetAutoDownload {
        /// The media kind.
        kind: MediaKind,
        /// The picked choice.
        choice: AutoDownload,
    },
    /// Help: WhatsApp Help Center (external).
    OpenHelpCenter,
    /// Help: WhatsApp Privacy Policy (external).
    OpenPrivacyPolicy,
    /// Help: the whatNext repository (external).
    OpenRepository,
    /// Help: whatNext releases (external).
    OpenReleases,
    /// Help: report a bug.
    ReportBug,
    /// Help: check for updates.
    CheckForUpdates,
    /// Advanced: language picked.
    SetLanguage(LanguageChoice),
    /// Advanced: renderer picked (applies on restart).
    SetRenderer(RendererChoice),
    /// Advanced: render scale percent picked.
    SetRenderScale(u32),
    /// Advanced: frame rate cap picked, 0 is unlimited.
    SetFrameCap(u32),
    /// Advanced: media quality ceiling picked, in pixels.
    SetMediaQuality(u32),
    /// Advanced: cache size percent picked.
    SetCacheScale(u32),
    /// Custom theme: accent swatch picked. Clears the
    /// gradient, the egui rule.
    SetAccent(AccentChoice),
    /// Custom theme: edit a gradient stop hex value. The
    /// text field is the caller's; `from` picks the stop.
    EditGradientStop {
        /// True for the first stop, false for the second.
        from: bool,
    },
    /// Custom theme: commit the open gradient stop draft.
    /// The caller parses and persists it; a refused draft
    /// stays open with its error.
    SaveGradientStop,
    /// Custom theme: abandon the open gradient stop draft.
    CancelGradientStop,
    /// Custom theme: radius slider stepped (keyboard and the
    /// step controls; drag fractions enter through
    /// `SliderState::set_fraction` on the caller's state).
    RadiusStep(i32),
    /// Custom theme: radius preset picked, scale times 100
    /// (50 sharp, 100 native, 150 soft, 200 round).
    RadiusPreset(u32),
    /// Custom theme: radius slider dragged to a scale
    /// times 100, snapped by the slider state.
    RadiusDrag(u32),
    /// Custom theme: reset to native.
    ResetCustomTheme,
    /// App lock dial digit. The digit value is reported so
    /// the caller can build the code; state only counts it.
    PinDigit(u8),
    /// App lock dial delete.
    PinDelete,
    /// App lock dial clear.
    PinClear,
    /// App lock: show or hide the password entry.
    TogglePinReveal,
    /// App lock prompt continue.
    PinContinue,
    /// App lock: switch between PIN and password prompts.
    TogglePinPassword,
    /// App lock: lock whatNext now.
    LockNow,
    /// App lock: change the standing code.
    ChangeAppLockCode,
    /// App lock: abandon the standing prompt, back to the
    /// page's idle state.
    CancelAppLockSetup,
}

/// Callback into the caller entity, one action per tap. A
/// plain function pointer, like `primitives::PickHandler`, so
/// the pages stay stateless and ownership stays in one place.
pub type SettingsHandler<T> = fn(&mut T, SettingsAction, &mut Context<T>);

// ----------------------------------------------------------------
// Props
// ----------------------------------------------------------------

/// One person row the caller resolved (blocked contacts,
/// locked chats). Empty subtitle hides the second line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PersonRow<'a> {
    /// Display name.
    pub name: &'a str,
    /// About or phone line under the name.
    pub subtitle: &'a str,
}

/// One contact the privacy list picker offers. `checked`
/// is the standing list membership the caller resolved
/// (excepted, shared with, or close friend, by the
/// audience the picker edits); the toggle reports the
/// index and the caller writes the new list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrivacyContact<'a> {
    /// Display name.
    pub name: &'a str,
    /// About or phone line under the name.
    pub subtitle: &'a str,
    /// On the standing list.
    pub checked: bool,
}

/// Storage figures the caller measured. This module formats
/// and proportions them; it never invents a byte count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StorageUsage {
    /// Chat archive database bytes in this slot.
    pub chats_bytes: u64,
    /// Saved media bytes in the downloads folder.
    pub downloads_bytes: u64,
    /// Cached playback bytes in the video cache.
    pub video_cache_bytes: u64,
    /// Everything else this slot holds on disk.
    pub other_bytes: u64,
}

/// One per-chat media row on the manage page, caller
/// resolved and largest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ManageRow<'a> {
    /// Chat name, or the address part when no chat
    /// resolves.
    pub name: &'a str,
    /// Measured size and file count line.
    pub subtitle: &'a str,
}

impl StorageUsage {
    /// Total bytes across the three buckets.
    #[must_use]
    pub const fn total(self) -> u64 {
        self.chats_bytes + self.downloads_bytes + self.video_cache_bytes + self.other_bytes
    }

    /// Saved and cached media together, the usage
    /// bar's middle segment.
    #[must_use]
    pub const fn media_bytes(self) -> u64 {
        self.downloads_bytes + self.video_cache_bytes
    }

    /// Bucket shares of the total as `(chats, media, other)`
    /// fractions for the usage bar. An empty store reads as
    /// three zeroes, never a divide by zero.
    #[must_use]
    pub fn shares(self) -> (f32, f32, f32) {
        let total = self.total();
        if total == 0 {
            return (0.0, 0.0, 0.0);
        }
        let share = |bytes: u64| bytes as f32 / total as f32;
        (share(self.chats_bytes), share(self.media_bytes()), share(self.other_bytes))
    }
}

/// Format a byte count the settings way: whole bytes, then
/// one decimal through KB, MB and GB (binary steps, the
/// storage page's own arithmetic).
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Everything one frame of deep settings paints. Build with
/// [`SettingsDeepProps::new`] and set the fields the caller
/// has loaded; unloaded data stays at its empty default and
/// renders as the native empty or pending line.
#[derive(Debug, Clone, Copy)]
pub struct SettingsDeepProps<'a> {
    /// Tokens for the active scheme; light and dark paint
    /// through the same code.
    pub theme: Theme,
    /// Interface locale every label on these pages resolves
    /// in; the caller sets its standing locale, the default
    /// paints the source wording.
    pub locale: Locale,
    /// The caller-owned values.
    pub state: &'a SettingsDeepState,
    /// Own profile name. Empty prints the generic profile
    /// line, never an invented name.
    pub profile_name: &'a str,
    /// Own About text; empty hides the line.
    pub about: &'a str,
    /// The standing About emoji, empty for none. Rows
    /// paint this confirmed value, never the editor's
    /// attempted pair after a refused save.
    pub about_emoji: &'a str,
    /// The own profile photo's encoded bytes, when the
    /// backend read one back; `None` paints the native
    /// own-account disc.
    pub own_photo: Option<&'a [u8]>,
    /// The reserved @username without the `@`, when the
    /// read-back carries one. Display only: no username
    /// edit command stands in the backend contract.
    pub username: Option<&'a str>,
    /// The profile editor's draft and save standing. The
    /// Profile page paints from it; `None` paints the
    /// standing values read-only.
    pub profile_editor: Option<&'a ProfileEditorState>,
    /// The open gradient stop editor, when one stands.
    pub gradient_editor: Option<&'a GradientEditorState>,
    /// A wallpaper photo stands picked and paints the
    /// chat ground; the photo row says so instead of
    /// offering the pick as if none stood.
    pub wallpaper_photo_standing: bool,
    /// The picked wallpaper photo's encoded bytes, for
    /// the wallpaper page preview.
    pub wallpaper_photo: Option<&'a [u8]>,
    /// The About visibility audience label, when the
    /// caller holds the privacy record; `None` paints
    /// the unknown line, never a guessed audience.
    pub about_visibility: Option<&'a str>,
    /// The About duration subline, caller-formatted from
    /// the standing expiry at its clock.
    pub about_duration: &'a str,
    /// The emoji glyphs the About dialog's grid offers,
    /// the caller's standing catalog.
    pub about_emoji_catalog: &'a [&'a str],
    /// Own phone number as the account reports it; `None`
    /// prints the pending line.
    pub phone: Option<&'a str>,
    /// Blocked contacts, caller order.
    pub blocked: &'a [PersonRow<'a>],
    /// Locked chats, caller order.
    pub locked_chats: &'a [PersonRow<'a>],
    /// Contacts the privacy list picker offers, caller
    /// order, checked state resolved by the caller.
    pub privacy_contacts: &'a [PrivacyContact<'a>],
    /// Size of the standing privacy list the open page
    /// names: the status audience list on the Privacy
    /// page and its status picker, the exception list on
    /// an audience picker. The rows read it as the egui
    /// count lines; it never invents a size.
    pub audience_list_count: usize,
    /// Status cross-post flags from the standing record,
    /// painted on the Privacy status page.
    pub status_share_facebook: bool,
    /// See `status_share_facebook`.
    pub status_share_instagram: bool,
    /// Measured storage; `None` prints the pending line.
    pub storage: Option<StorageUsage>,
    /// Per-chat media rows for the manage page, caller
    /// order (largest first).
    pub manage_rows: &'a [ManageRow<'a>],
    /// Last backup line the caller formatted (for example a
    /// date); `None` prints that no backup stands yet.
    pub last_backup: Option<&'a str>,
    /// App version for the Help page; `None` hides the row
    /// value instead of printing a fabricated version.
    pub version: Option<&'a str>,
    /// Root panel search query, caller-owned input. Filters
    /// the panel rows only, the native behaviour.
    pub search_query: &'a str,
    /// A newer release waits: the update dot on the Help row.
    pub update_available: bool,
    /// The setup password entry as it paints (bullets, or
    /// plain while revealed). The caller owns the entry;
    /// empty outside the password prompt.
    pub pin_masked: &'a str,
    /// The personal dictionary editor's text, caller
    /// owned; paints under the spell check switch
    /// while it stands on.
    pub spell_personal_text: &'a str,
    /// The dictionary field holds keyboard focus.
    pub spell_personal_focused: bool,
    /// The shell focus registry's standing stop id,
    /// when it names a row, segment group, person row
    /// or field on this page: that control paints its
    /// focus ring. `None` paints none.
    pub focused_stop: Option<&'a str>,
}

impl<'a> SettingsDeepProps<'a> {
    /// Root panel for `state` with nothing else loaded yet.
    #[must_use]
    pub fn new(theme: Theme, state: &'a SettingsDeepState) -> Self {
        Self {
            theme,
            locale: Locale::default(),
            state,
            profile_name: "",
            about: "",
            about_emoji: "",
            own_photo: None,
            username: None,
            profile_editor: None,
            gradient_editor: None,
            wallpaper_photo_standing: false,
            wallpaper_photo: None,
            about_visibility: None,
            about_duration: "Until I change it",
            about_emoji_catalog: &[],
            phone: None,
            blocked: &[],
            locked_chats: &[],
            privacy_contacts: &[],
            audience_list_count: 0,
            status_share_facebook: false,
            status_share_instagram: false,
            storage: None,
            manage_rows: &[],
            last_backup: None,
            version: None,
            search_query: "",
            update_available: false,
            pin_masked: "",
            spell_personal_text: "",
            spell_personal_focused: false,
            focused_stop: None,
        }
    }
}

/// Manage storage, drilled inside Storage: the two
/// clearable shared folders with their measured sizes,
/// then the per-chat media rows largest first. The
/// archive itself never clears here; chats leave
/// through Chat history with its wire confirmations.
fn manage_storage_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let mut children: Vec<AnyElement> = Vec::new();
    match props.storage {
        Some(usage) => {
            children.push(
                section_label(
                    theme,
                    label("settings.free_up_space", "Free up space", props.locale),
                )
                .into_any_element(),
            );
            children.push(nav_row(
                props,
                "settings-storage-clear-cache",
                Icon::Database,
                label("settings.clear_cached_videos", "Clear cached videos", props.locale),
                label(
                    "settings.cached_videos_caption",
                    "{size}; videos download again when played",
                    props.locale,
                )
                .replace("{size}", &format_bytes(usage.video_cache_bytes)),
                SettingsAction::ClearVideoCache,
                cx,
                on_action,
            ));
            children.push(nav_row(
                props,
                "settings-storage-clear-downloads",
                Icon::Document,
                label("settings.clear_downloads", "Clear downloads", props.locale),
                label("settings.downloads_caption", "{size}; files you saved", props.locale)
                    .replace("{size}", &format_bytes(usage.downloads_bytes)),
                SettingsAction::ClearDownloads,
                cx,
                on_action,
            ));
            children.push(
                section_label(theme, label("settings.chats", "Chats", props.locale))
                    .into_any_element(),
            );
            if props.manage_rows.is_empty() {
                children.push(
                    empty_state(
                        theme,
                        label("settings.no_downloaded_media", "No downloaded media", props.locale),
                        label(
                            "settings.no_downloaded_media_caption",
                            "Media you save or play will appear here by chat.",
                            props.locale,
                        ),
                    )
                    .into_any_element(),
                );
            }
            for (index, row) in props.manage_rows.iter().enumerate() {
                children.push(person_row(
                    props,
                    ("settings-storage-chat", index),
                    &PersonRow { name: row.name, subtitle: row.subtitle },
                    label("app_lock.clear", "Clear", props.locale),
                    SettingsAction::ClearChatMedia(index),
                    cx,
                    on_action,
                ));
            }
            children.push(
                prose(
                    theme,
                    label("settings.clear_chat_note", "Clearing a chat here removes its saved downloads and cached videos only. The messages stay; clear or delete the chat itself from Chat history.", props.locale),
                )
                .into_any_element(),
            );
        }
        None => {
            children.push(
                empty_state(
                    theme,
                    label(
                        "settings.storage_unavailable",
                        "Storage usage unavailable",
                        props.locale,
                    ),
                    label(
                        "settings.storage_unmeasured",
                        "whatNext has not measured its storage yet.",
                        props.locale,
                    ),
                )
                .into_any_element(),
            );
        }
    }
    div().flex().flex_col().children(children)
}

// ----------------------------------------------------------------
// Keyboard shortcuts dialog
// ----------------------------------------------------------------

/// The narrowest dialog body that still carries two
/// columns, the egui dialog rule: below it a column is
/// too narrow for the longest label beside its key caps,
/// so the rows stack in one column in table order.
const SHORTCUT_TWO_COLUMN_MIN_W: f32 = 720.0;

/// How many columns the row block lays out at `width`.
fn shortcut_column_count(width: f32) -> usize {
    if width >= SHORTCUT_TWO_COLUMN_MIN_W {
        2
    } else {
        1
    }
}

/// One key cap's width for `part`, the egui chip formula.
fn shortcut_chip_width(part: &str) -> f32 {
    14.0 + part.chars().count() as f32 * 7.0
}

/// The full width of a chord's key caps, gaps included.
fn shortcut_chips_width(chord: &str) -> f32 {
    let parts: Vec<&str> = chord.split('+').collect();
    parts.iter().map(|part| shortcut_chip_width(part)).sum::<f32>()
        + 4.0 * parts.len().saturating_sub(1) as f32
}

/// Whether a row stacks its key caps under the label: the
/// label and the caps together exceed the row, so side by
/// side the caps would paint over the label's tail.
fn shortcut_row_stacks(row_w: f32, label_w: f32, chord: &str) -> bool {
    label_w + 12.0 + shortcut_chips_width(chord) > row_w
}

/// The dialog card size for a window, the egui rule: the
/// window less its margins, capped at 880 by 640.
fn shortcuts_dialog_size(window_w: f32, window_h: f32) -> (f32, f32) {
    ((window_w - 32.0).clamp(0.0, 880.0), (window_h - 48.0).clamp(0.0, 640.0))
}

/// One dialog row: the action label on the left, its
/// key-cap chips right-aligned, or under the label when
/// the row is too narrow for both, the egui row whole.
/// The 12 pt right inset keeps the caps clear of the
/// scroll bar over the content's right edge.
fn shortcut_dialog_row(
    theme: Theme,
    locale: Locale,
    shortcut: &platform::Shortcut,
    row_w: f32,
) -> AnyElement {
    let colors = theme.colors;
    let text = i18n::t(shortcut.label_key, locale);
    // The egui row measures the label at 13.5 pt; the
    // estimate here only decides the stack, never paint.
    let label_w = text.chars().count() as f32 * 6.75;
    let stacks = shortcut_row_stacks(row_w, label_w, shortcut.chord);
    let caps: Vec<AnyElement> = shortcut
        .chord
        .split('+')
        .map(|part| {
            div()
                .w(px(shortcut_chip_width(part)))
                .h(px(22.0))
                .flex_none()
                .rounded(px(5.0))
                .bg(colors.bg_panel_alt.gpui())
                .border_1()
                .border_color(colors.border.gpui())
                .flex()
                .items_center()
                .justify_center()
                .text_color(colors.text_secondary.gpui())
                .text_size(px(11.0))
                .child(part.to_string())
                .into_any_element()
        })
        .collect();
    let caps = div().flex().gap(px(4.0)).children(caps);
    let name = div()
        .min_w(px(0.0))
        .overflow_hidden()
        .truncate()
        .text_size(px(13.5))
        .text_color(colors.text_primary.gpui())
        .child(text.to_string());
    let row = a11y::A11y::new(Role::Label, format!("{text}, {}", shortcut.chord))
        .apply(div().id(shortcut.id).h(px(if stacks { 68.0 } else { 45.0 })).pr(px(12.0)).flex());
    if stacks {
        row.flex_col()
            .justify_center()
            .gap(px(theme.spacing.s2))
            .child(name)
            .child(div().flex().justify_end().child(caps))
            .into_any_element()
    } else {
        row.items_center()
            .gap(px(theme.spacing.s3))
            .child(div().flex_1().min_w(px(0.0)).child(name))
            .child(caps)
            .into_any_element()
    }
}

/// One section's rows in the reference dialog's row-major
/// order: at two columns the rows deal out across the
/// columns one row at a time, even rows down the left
/// column and odd rows down the right; one column keeps
/// the table order top to bottom.
fn shortcut_dialog_columns(
    theme: Theme,
    locale: Locale,
    section: ShortcutSection,
    body_w: f32,
) -> Div {
    let rows: Vec<&platform::Shortcut> =
        platform::SHORTCUTS.iter().filter(|shortcut| shortcut.section == section).collect();
    let columns = shortcut_column_count(body_w);
    let column_w = if columns == 2 { (body_w - theme.spacing.s2) / 2.0 } else { body_w };
    let mut block = div().flex().gap(px(theme.spacing.s2));
    for column in 0..columns {
        let cells: Vec<AnyElement> = rows
            .iter()
            .enumerate()
            .filter(|(index, _)| index % columns == column)
            .map(|(_, shortcut)| shortcut_dialog_row(theme, locale, shortcut, column_w - 12.0))
            .collect();
        block = block.child(div().flex_1().min_w(px(0.0)).flex().flex_col().children(cells));
    }
    block
}

/// The Keyboard shortcuts modal, the egui dialog whole:
/// the settings list entry opens it directly over a dim,
/// label and key-cap rows in two columns (one at narrow
/// widths) with the Calls rows under their own heading,
/// scrollable, and one green OK pill at the bottom
/// right. There is no shortcuts settings page behind
/// the entry. The rows render from the platform
/// registry the bindings answer, so the dialog cannot
/// promise a chord the app does not honor. A backdrop
/// press or the OK pill closes through `on_close`;
/// Escape stays with the caller's shortcut gate.
pub fn shortcuts_dialog<T: 'static>(
    theme: Theme,
    locale: Locale,
    window_w: f32,
    window_h: f32,
    cx: &mut Context<T>,
    on_close: fn(&mut T, &mut Context<T>),
) -> Div {
    let colors = theme.colors;
    let (width, height) = shortcuts_dialog_size(window_w, window_h);
    let body_w = (width - 48.0).max(0.0);
    let ok = label("shortcuts.ok", "OK", locale);
    div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(colors.modal_backdrop.gpui())
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |this, _event, _window, cx| {
                on_close(this, cx);
            }),
        )
        .child(
            surface(theme)
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|_this, _event, _window, cx| cx.stop_propagation()),
                )
                .w(px(width))
                .h(px(height))
                .p(px(theme.layout.dialog_padding))
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(theme.type_scale.dialog_title))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(label("shortcuts.title", "Keyboard shortcuts", locale)),
                )
                .child(
                    div()
                        .id("shortcuts-scroll")
                        .flex_1()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .pt(px(theme.spacing.s3))
                        .child(shortcut_dialog_columns(
                            theme,
                            locale,
                            ShortcutSection::Main,
                            body_w,
                        ))
                        .child(
                            div()
                                .pt(px(theme.spacing.s4))
                                .pb(px(theme.spacing.s3))
                                .text_size(px(theme.type_scale.heading))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(label("shortcuts.calls", "Calls", locale)),
                        )
                        .child(shortcut_dialog_columns(
                            theme,
                            locale,
                            ShortcutSection::Calls,
                            body_w,
                        )),
                )
                .child(
                    div().pt(px(theme.spacing.s3)).flex().justify_end().child(
                        a11y::default_button(ok.to_string())
                            .apply(div().id("shortcuts-ok"))
                            .px(px(theme.spacing.s5))
                            .py(px(theme.spacing.s2_5))
                            .rounded(px(theme.radius.button_medium))
                            .bg(colors.accent.gpui())
                            .text_color(colors.on_accent.gpui())
                            .text_size(px(theme.type_scale.body2))
                            .font_weight(FontWeight::MEDIUM)
                            .cursor_pointer()
                            .child(ok)
                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                on_close(this, cx);
                            }))
                            .on_key_down(cx.listener(
                                move |this, event: &KeyDownEvent, _window, cx| {
                                    if row_key_activates(event.keystroke.key.as_str()) {
                                        cx.stop_propagation();
                                        on_close(this, cx);
                                    }
                                },
                            )),
                    ),
                ),
        )
}

// ----------------------------------------------------------------
// Render
// ----------------------------------------------------------------

/// Render the standing page as a 440 pt panel: header, then
/// the scrolling page body. The caller places it as the left
/// panel (root) or the content column (a page); this module
/// never positions itself absolutely and never opens a popup,
/// sub-pages drill in place through [`SettingsPage::parent`].
pub fn render<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    // The header constructs before the body so its
    // back stop registers ahead of the body stops,
    // the painted order the registry walks.
    let header = header(props, cx, on_action);
    let body: AnyElement = match props.state.page {
        SettingsPage::Root => root_body(props, cx, on_action).into_any_element(),
        SettingsPage::Account => account_body(props, cx, on_action).into_any_element(),
        SettingsPage::Profile => profile_body(props, cx, on_action).into_any_element(),
        SettingsPage::Privacy => privacy_body(props, cx, on_action).into_any_element(),
        SettingsPage::PrivacyAudience(kind) => {
            audience_body(props, kind, cx, on_action).into_any_element()
        }
        SettingsPage::PrivacyContacts(kind) => {
            privacy_contacts_body(props, kind, cx, on_action).into_any_element()
        }
        SettingsPage::BlockedContacts => blocked_body(props, cx, on_action).into_any_element(),
        SettingsPage::LockedChats => locked_body(props, cx, on_action).into_any_element(),
        SettingsPage::DefaultTimer => timer_body(props, cx, on_action).into_any_element(),
        SettingsPage::Chats => chats_body(props, cx, on_action).into_any_element(),
        SettingsPage::Wallpaper => wallpaper_body(props, cx, on_action).into_any_element(),
        SettingsPage::Notifications => notifications_body(props, cx, on_action).into_any_element(),
        SettingsPage::NotificationCategory(kind) => {
            notification_category_body(props, kind, cx, on_action).into_any_element()
        }
        SettingsPage::Storage => storage_body(props, cx, on_action).into_any_element(),
        SettingsPage::ManageStorage => manage_storage_body(props, cx, on_action).into_any_element(),
        SettingsPage::Help => help_body(props, cx, on_action).into_any_element(),
        SettingsPage::HelpSub(kind) => help_sub_body(props, kind, cx, on_action),
        SettingsPage::Advanced => advanced_body(props, cx, on_action).into_any_element(),
        SettingsPage::CustomTheme => custom_theme_body(props, cx, on_action).into_any_element(),
        SettingsPage::AppLockSetup => app_lock_body(props, cx, on_action).into_any_element(),
    };
    div()
        .w(px(WIDTH))
        .h_full()
        .flex()
        .flex_col()
        .bg(theme.colors.bg_panel.gpui())
        .text_color(theme.colors.text_primary.gpui())
        .child(header)
        .child(
            div()
                .id("settings-deep-scroll")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .pb(px(theme.spacing.s6))
                .child(body),
        )
}

/// Render one named page from the caller's standing values,
/// whatever page `props.state` itself stands on. This is the
/// entry a shell door outside the settings panel calls: it
/// paints the same panel [`render`] paints (header with the
/// page's back step included), only the page is named by the
/// caller instead of read from state, and the caller's state
/// is not mutated. Actions still report through `on_action`,
/// so a tap on the back arrow arrives as
/// [`SettingsAction::Back`] and the caller decides where
/// back leads from a door that never opened the panel.
pub fn render_page<T: 'static>(
    page: SettingsPage,
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let state = props.state.at_page(page);
    let props = SettingsDeepProps { state: &state, ..*props };
    render(&props, cx, on_action)
}

/// The whatNext custom theme page from the caller's standing
/// values; [`render_page`] named for its door.
pub fn render_custom_theme<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    render_page(SettingsPage::CustomTheme, props, cx, on_action)
}

/// The whatNext app lock setup page from the caller's
/// standing values; [`render_page`] named for its door.
/// Setup only: this page arms, changes and turns off the
/// lock code. It is not the unlock screen a locked window
/// shows, and a caller routing a lock-now door here would
/// paint the setup switch where the code prompt belongs.
pub fn render_app_lock_setup<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    render_page(SettingsPage::AppLockSetup, props, cx, on_action)
}

/// Page header: back arrow left of the title on drilled
/// pages, bare title at the root, the native settings header.
fn header<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let page = props.state.page;
    if page.parent().is_some() {
        register_button_stop(
            "settings-deep-back",
            label("common.back", "Back", props.locale).to_string(),
            SettingsAction::Back,
        );
    }
    let back_focused = stop_focused(props, "settings-deep-back");
    div()
        .h(px(theme.layout.header))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .when(page.parent().is_some(), |bar| {
            bar.child(
                a11y::button(label("common.back", "Back", props.locale).to_string())
                    .apply(div().id("settings-deep-back"))
                    .size(px(40.0))
                    .flex_none()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .when(back_focused, |el| {
                        el.bg(theme.colors.bg_search.gpui())
                            .border_1()
                            .border_color(theme.colors.focus_ring.gpui())
                    })
                    .hover(|style| style.bg(theme.colors.bg_search.gpui()))
                    .child(icons::element_resting(
                        Icon::ArrowBack,
                        icons::SIZE_MENU,
                        theme.colors.text_primary,
                    ))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, SettingsAction::Back, cx);
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                        if row_key_activates(event.keystroke.key.as_str()) {
                            cx.stop_propagation();
                            on_action(this, SettingsAction::Back, cx);
                        }
                    })),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.heading))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label(page.title_key(), page.title(), props.locale)),
        )
}

/// One root menu entry before search filtering. The
/// action is the row's destination whole: Profile opens
/// the editor and Keyboard shortcuts opens the dialog,
/// the egui rows with no page behind them; every other
/// row opens its page.
struct RootEntry {
    action: SettingsAction,
    icon: Icon,
    title_key: &'static str,
    title: &'static str,
    subtitle_key: &'static str,
    subtitle: &'static str,
}

/// The root rows in the egui panel order, whole: Profile,
/// Privacy, Chats, Notifications, Keyboard shortcuts,
/// Advanced and Help and feedback, one flat list with no
/// section label. Account, Storage and data, Custom theme
/// and App lock carry no root row here, exactly as the egui
/// panel carries none: Account drills from Privacy, Storage
/// from Chats, and Custom theme and App lock from the head
/// of Advanced, so every door stays reachable at its page.
/// Profile and Keyboard shortcuts carry no page, exactly
/// as the egui panel rows carry no tab: they open the
/// profile editor and the shortcuts dialog directly.
const ROOT_ROWS: &[RootEntry] = &[
    RootEntry {
        action: SettingsAction::EditProfile,
        icon: Icon::AccountCircle,
        title_key: "settings.panel_profile",
        title: "Profile",
        subtitle_key: "settings.panel_profile_sub",
        subtitle: "Name, profile photo, username",
    },
    RootEntry {
        action: SettingsAction::OpenPage(SettingsPage::Privacy),
        icon: Icon::Lock,
        title_key: "settings.panel_privacy",
        title: "Privacy",
        subtitle_key: "settings.panel_privacy_sub",
        subtitle: "Blocked contacts, disappearing messages",
    },
    RootEntry {
        action: SettingsAction::OpenPage(SettingsPage::Chats),
        icon: Icon::ChatLines,
        title_key: "settings.chats",
        title: "Chats",
        subtitle_key: "settings.panel_chats_sub",
        subtitle: "Theme, chat settings",
    },
    RootEntry {
        action: SettingsAction::OpenPage(SettingsPage::Notifications),
        icon: Icon::Bell,
        title_key: "settings.notifications",
        title: "Notifications",
        subtitle_key: "settings.panel_notifications_sub",
        subtitle: "Messages, groups, sounds",
    },
    RootEntry {
        action: SettingsAction::OpenShortcutsDialog,
        icon: Icon::Keyboard,
        title_key: "settings.panel_shortcuts",
        title: "Keyboard shortcuts",
        subtitle_key: "settings.panel_shortcuts_sub",
        subtitle: "Quick actions",
    },
    RootEntry {
        action: SettingsAction::OpenPage(SettingsPage::Advanced),
        icon: Icon::Settings,
        title_key: "settings.panel_advanced",
        title: "Advanced",
        subtitle_key: "settings.panel_advanced_sub",
        subtitle: "Renderer, quality, performance",
    },
    RootEntry {
        action: SettingsAction::OpenPage(SettingsPage::Help),
        icon: Icon::Help,
        title_key: "settings.panel_help",
        title: "Help and feedback",
        subtitle_key: "settings.panel_help_sub",
        subtitle: "Help Center, contact us, Privacy Policy",
    },
];

/// Whether a root entry survives the panel search: every
/// whitespace token of the query appears in its title or
/// subtitle. The whole of settings search, the native rule.
fn root_entry_matches(entry: &RootEntry, query: &str, locale: Locale) -> bool {
    let haystack = format!(
        "{} {} {} {}",
        entry.title,
        entry.subtitle,
        label(entry.title_key, entry.title, locale),
        label(entry.subtitle_key, entry.subtitle, locale)
    )
    .to_lowercase();
    query.split_whitespace().all(|token| haystack.contains(&token.to_lowercase()))
}

/// Whether the root search is filtering: a query of
/// spaces alone filters nothing, the egui panel rule
/// (it trims before deciding), so the profile block
/// stands and every row shows exactly as with no query.
fn root_search_active(query: &str) -> bool {
    !query.trim().is_empty()
}

fn root_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let query = props.search_query;
    let mut children: Vec<AnyElement> = vec![search_field(props, cx, on_action).into_any_element()];
    if !root_search_active(query) {
        children.push(profile_block(props, cx, on_action).into_any_element());
        children.push(divider(theme).into_any_element());
    }
    let rows: Vec<&RootEntry> =
        ROOT_ROWS.iter().filter(|entry| root_entry_matches(entry, query, props.locale)).collect();
    for entry in &rows {
        children.push(root_row(props, entry, cx, on_action));
    }
    if rows.is_empty() {
        children.push(
            empty_state(
                theme,
                label("settings.no_match", "No settings match your search.", props.locale),
                "",
            )
            .into_any_element(),
        );
    }
    div().flex().flex_col().children(children)
}

/// The panel search field. The text is caller-owned input;
/// the field paints the query or the native placeholder and
/// reports the clear tap.
fn search_field<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let query = props.search_query;
    register_button_stop(
        "settings-deep-search",
        label("settings.panel_search", "Search", props.locale).to_string(),
        SettingsAction::EditSettingsSearch,
    );
    if !query.is_empty() {
        register_button_stop(
            "settings-deep-search-clear",
            label("settings.clear_search", "Clear search", props.locale).to_string(),
            SettingsAction::ClearSearch,
        );
    }
    let search_focused = stop_focused(props, "settings-deep-search");
    let clear_focused = stop_focused(props, "settings-deep-search-clear");
    div().px(px(theme.spacing.s4)).pb(px(theme.spacing.s3)).child(
        a11y::text_input(
            label("settings.panel_search", "Search", props.locale).to_string(),
            query.to_string(),
            label("settings.panel_search", "Search", props.locale).to_string(),
        )
        .apply(div().id("settings-deep-search"))
        .h(px(theme.layout.search_pill))
        .rounded_full()
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .bg(theme.colors.bg_search.gpui())
        .when(search_focused, |field| field.border_1().border_color(theme.colors.focus_ring.gpui()))
        .cursor_pointer()
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, SettingsAction::EditSettingsSearch, cx);
        }))
        .child(icons::element_resting(Icon::Search, icons::SIZE_MENU, theme.colors.text_faint))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .truncate()
                .text_color(
                    if query.is_empty() {
                        theme.colors.text_secondary
                    } else {
                        theme.colors.text_primary
                    }
                    .gpui(),
                )
                .text_size(px(theme.type_scale.dialog_body))
                .child(
                    if query.is_empty() {
                        label("settings.panel_search", "Search", props.locale)
                    } else {
                        query
                    }
                    .to_string(),
                ),
        )
        .when(!query.is_empty(), |field| {
            field.child(
                a11y::button(
                    label("settings.clear_search", "Clear search", props.locale).to_string(),
                )
                .apply(div().id("settings-deep-search-clear"))
                .size(px(theme.layout.hit_target_min))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(clear_focused, |el| {
                    el.border_1().border_color(theme.colors.focus_ring.gpui())
                })
                .child(icons::element_resting(
                    Icon::X,
                    icons::SIZE_ROW,
                    theme.colors.text_secondary,
                ))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    cx.stop_propagation();
                    on_action(this, SettingsAction::ClearSearch, cx);
                }))
                .on_key_down(cx.listener(
                    move |this, event: &KeyDownEvent, _window, cx| {
                        if row_key_activates(event.keystroke.key.as_str()) {
                            cx.stop_propagation();
                            on_action(this, SettingsAction::ClearSearch, cx);
                        }
                    },
                )),
            )
        }),
    )
}

/// The standing About with its emoji riding before it,
/// the egui row whole; empty while no About stands.
fn about_with_emoji(props: &SettingsDeepProps<'_>) -> String {
    let emoji = props.about_emoji.trim();
    if emoji.is_empty() || props.about.trim().is_empty() {
        props.about.to_owned()
    } else {
        format!("{emoji} {}", props.about)
    }
}

/// Own identity at the panel top: avatar disc, name, About.
/// Tapping opens the profile editor in the caller.
fn profile_block<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Stateful<Div> {
    let theme = props.theme;
    let name = if props.profile_name.is_empty() {
        label("settings.panel_profile", "Profile", props.locale)
    } else {
        props.profile_name
    }
    .to_string();
    let subtitle = if props.about.is_empty() {
        label("settings.panel_profile_sub", "Name, profile photo, username", props.locale)
            .to_string()
    } else {
        about_with_emoji(props)
    };
    register_button_stop("settings-deep-profile", name.clone(), SettingsAction::EditProfile);
    let focused = stop_focused(props, "settings-deep-profile");
    a11y::button(name.clone())
        .with_description(subtitle.clone())
        .apply(div().id("settings-deep-profile"))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s4))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s3))
        .cursor_pointer()
        .when(focused, |el| {
            el.bg(theme.colors.bg_search.gpui())
                .border_1()
                .border_color(theme.colors.focus_ring.gpui())
        })
        .hover(|style| style.bg(theme.colors.bg_search.gpui()))
        .child(crate::avatar::seeded_bytes(
            theme,
            props.profile_name,
            crate::avatar::AvatarKind::Own,
            props.own_photo,
            56.0,
            0,
        ))
        .child(text_block(theme, name, subtitle))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, SettingsAction::EditProfile, cx);
        }))
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
            if row_key_activates(event.keystroke.key.as_str()) {
                cx.stop_propagation();
                on_action(this, SettingsAction::EditProfile, cx);
            }
        }))
}

/// One 56 pt root menu row: icon, title and subtitle on the
/// native two-line rhythm, update dot on Help while a release
/// waits.
fn root_row<T: 'static>(
    props: &SettingsDeepProps<'_>,
    entry: &RootEntry,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let action = entry.action;
    let id = match action {
        SettingsAction::EditProfile => "settings-root-profile",
        SettingsAction::OpenPage(SettingsPage::Privacy) => "settings-root-privacy",
        SettingsAction::OpenPage(SettingsPage::Chats) => "settings-root-chats",
        SettingsAction::OpenPage(SettingsPage::Notifications) => "settings-root-notifications",
        SettingsAction::OpenShortcutsDialog => "settings-root-shortcuts",
        SettingsAction::OpenPage(SettingsPage::Advanced) => "settings-root-advanced",
        SettingsAction::OpenPage(SettingsPage::Help) => "settings-root-help",
        _ => "settings-root-row",
    };
    register_button_stop(id, label(entry.title_key, entry.title, props.locale).to_string(), action);
    let focused = stop_focused(props, id);
    a11y::button(label(entry.title_key, entry.title, props.locale).to_string())
        .with_description(label(entry.subtitle_key, entry.subtitle, props.locale).to_string())
        .apply(div().id(id))
        .h(px(PANEL_ROW_H))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s4))
        .rounded(px(theme.radius.small))
        .cursor_pointer()
        .when(focused, |el| {
            el.bg(theme.colors.bg_search.gpui())
                .border_1()
                .border_color(theme.colors.focus_ring.gpui())
        })
        .hover(|style| style.bg(theme.colors.bg_search.gpui()))
        .child(icon_seat(theme, entry.icon.into()))
        .child(text_block(
            theme,
            label(entry.title_key, entry.title, props.locale).to_string(),
            label(entry.subtitle_key, entry.subtitle, props.locale).to_string(),
        ))
        .when(
            action == SettingsAction::OpenPage(SettingsPage::Help) && props.update_available,
            |row| row.child(div().size(px(8.0)).rounded_full().bg(theme.colors.accent.gpui())),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action, cx);
        }))
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
            if row_key_activates(event.keystroke.key.as_str()) {
                cx.stop_propagation();
                on_action(this, action, cx);
            }
        }))
        .into_any_element()
}

// ----------------------------------------------------------------
// Account
// ----------------------------------------------------------------

fn account_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let name = if props.profile_name.is_empty() {
        label("settings.panel_profile", "Profile", props.locale)
    } else {
        props.profile_name
    }
    .to_string();
    let phone = props
        .phone
        .unwrap_or(label("profile.my_phone_unavailable", "Phone number unavailable", props.locale))
        .to_string();
    let about = if props.about.is_empty() {
        label("profile.my_about_add", "Add About", props.locale).to_string()
    } else {
        about_with_emoji(props)
    };
    let children: Vec<AnyElement> = vec![
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(theme.spacing.s2))
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s4))
            .child(crate::avatar::seeded_bytes(
                theme,
                props.profile_name,
                crate::avatar::AvatarKind::Own,
                props.own_photo,
                96.0,
                0,
            ))
            .child(
                div()
                    .pt(px(theme.spacing.s2))
                    .text_size(px(theme.type_scale.heading))
                    .child(name.clone()),
            )
            .child(
                div()
                    .text_color(theme.colors.text_secondary.gpui())
                    .text_size(px(theme.type_scale.body2))
                    .child(phone.clone()),
            )
            .into_any_element(),
        section_label(theme, label("settings.panel_profile", "Profile", props.locale))
            .into_any_element(),
        nav_row(
            props,
            "settings-account-name",
            Icon::Person,
            label("profile.my_name", "Name", props.locale),
            name,
            SettingsAction::EditProfile,
            cx,
            on_action,
        ),
        nav_row(
            props,
            "settings-account-about",
            Icon::Info,
            label("privacy.about_row", "About", props.locale),
            about,
            SettingsAction::EditAbout,
            cx,
            on_action,
        ),
        nav_row(
            props,
            "settings-account-phone",
            Icon::Phone,
            label("chats.phone_number", "Phone number", props.locale),
            phone,
            SettingsAction::ChangeNumber,
            cx,
            on_action,
        ),
        section_label(theme, label("settings.account_security", "Security", props.locale))
            .into_any_element(),
        prose(
            theme,
            label(
                "settings.security_notifications_unavailable",
                "whatNext cannot watch security code changes yet, so this notification cannot be turned on here. WhatsApp on your phone still reports them.",
                props.locale,
            ),
        )
        .into_any_element(),
        nav_row(
            props,
            "settings-account-two-step",
            Icon::Key,
            label("settings.two_step", "Two-step verification", props.locale),
            // No backend read-back carries the standing
            // state, so the row never claims On or Off.
            label("settings.two_step_caption", "Add an extra layer of security", props.locale)
                .to_string(),
            SettingsAction::TwoStepVerification,
            cx,
            on_action,
        ),
        section_label(theme, label("nav.account", "Account", props.locale)).into_any_element(),
        nav_row(
            props,
            "settings-account-change-number",
            Icon::SwapHoriz,
            label("settings.change_number", "Change number", props.locale),
            label(
                "settings.change_number_caption",
                "Move your account to a new phone number",
                props.locale,
            )
            .to_string(),
            SettingsAction::ChangeNumber,
            cx,
            on_action,
        ),
        nav_row(
            props,
            "settings-account-request-info",
            Icon::Document,
            label("settings.request_account_info", "Request account info", props.locale),
            label(
                "settings.request_account_info_caption",
                "Create a report of your account information",
                props.locale,
            )
            .to_string(),
            SettingsAction::RequestAccountInfo,
            cx,
            on_action,
        ),
        divider(theme).into_any_element(),
        danger_row(
            props,
            "settings-account-delete",
            label("settings.delete_account", "Delete my account", props.locale),
            SettingsAction::DeleteAccount,
            cx,
            on_action,
        ),
    ];
    div().flex().flex_col().children(children)
}

// ----------------------------------------------------------------
// Profile (own-profile editor)
// ----------------------------------------------------------------

/// The Edit profile page in the egui panel's anatomy: the
/// large avatar disc with its camera badge (the whole disc
/// is the change-photo button; native has no remove-photo
/// button), then About, Name, the reserved username and
/// Phone sections in that order, each a muted label over
/// its content row. There is no global save button: a
/// field's inline editor commits that field, and the photo
/// saves as it is picked. While a save is in flight the
/// rows lock and the saving line stands; a refusal speaks
/// under the form with the draft kept whole. The username
/// row is display only (no username edit command stands in
/// the backend contract) and says so instead of offering a
/// pencil that saves nowhere.
fn profile_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let editor = props.profile_editor;
    let saving = editor.is_some_and(|editor| editor.saving);
    let mut children: Vec<AnyElement> = vec![profile_avatar(props, saving, cx, on_action)];
    children.push(profile_field_section(props, ProfileField::About, cx, on_action));
    children.push(profile_field_section(props, ProfileField::Name, cx, on_action));
    if let Some(username) = props.username.filter(|name| !name.trim().is_empty()) {
        children.push(
            section_label(theme, label("profile.my_username", "Reserved username", props.locale))
                .into_any_element(),
        );
        children.push(profile_readout_row(
            props,
            Some(Icon::AtSign),
            username.trim().to_owned(),
            Icon::ChevronRight,
            None,
            cx,
            on_action,
        ));
        children.push(
            prose(
                theme,
                label(
                    "profile.my_username_unavailable",
                    "Username editing is not available in whatNext yet.",
                    props.locale,
                ),
            )
            .into_any_element(),
        );
    }
    if let Some(phone) = props.phone.filter(|phone| !phone.trim().is_empty()) {
        children.push(
            section_label(theme, label("profile.my_phone", "Phone", props.locale))
                .into_any_element(),
        );
        children.push(profile_readout_row(
            props,
            Some(Icon::Phone),
            phone.trim().to_owned(),
            Icon::Copy,
            Some(SettingsAction::CopyProfilePhone),
            cx,
            on_action,
        ));
    }
    if saving {
        children.push(
            prose(
                theme,
                label("profile.my_saving", "Saving to your account\u{2026}", props.locale),
            )
            .into_any_element(),
        );
    } else if let Some(failed) = editor.and_then(|editor| editor.failed.as_deref()) {
        children.push(
            div()
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s2))
                .text_color(theme.colors.danger.gpui())
                .text_size(px(theme.type_scale.body2))
                .child(failed.to_owned())
                .into_any_element(),
        );
    }
    div().flex().flex_col().children(children)
}

/// The centred avatar disc with the camera badge at its
/// lower right, the native change-photo affordance. A tap
/// asks the caller for its file picker; while a save is in
/// flight the disc rests.
fn profile_avatar<T: 'static>(
    props: &SettingsDeepProps<'_>,
    saving: bool,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    if !saving {
        register_button_stop(
            "settings-profile-photo",
            label("profile.my_change_photo", "Change profile photo", props.locale).to_string(),
            SettingsAction::ChangeProfilePhoto,
        );
    }
    let focused = !saving && stop_focused(props, "settings-profile-photo");
    let disc = a11y::button(
        label("profile.my_change_photo", "Change profile photo", props.locale).to_string(),
    )
    .apply(div().id("settings-profile-photo"))
    .relative()
    .size(px(128.0))
    .flex_none()
    .rounded_full()
    .when(focused, |disc| disc.border_1().border_color(theme.colors.focus_ring.gpui()))
    .child(crate::avatar::seeded_bytes(
        theme,
        props.profile_name,
        crate::avatar::AvatarKind::Own,
        props.own_photo,
        128.0,
        0,
    ))
    .child(
        div()
            .absolute()
            .right(px(2.0))
            .bottom(px(2.0))
            .size(px(36.0))
            .rounded_full()
            .bg(theme.colors.accent.gpui())
            .flex()
            .items_center()
            .justify_center()
            .child(icons::element_resting(
                Icon::PhotoCamera,
                icons::SIZE_ROW,
                theme.colors.on_accent,
            )),
    );
    let disc = if saving {
        disc
    } else {
        disc.cursor_pointer()
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, SettingsAction::ChangeProfilePhoto, cx);
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                if row_key_activates(event.keystroke.key.as_str()) {
                    cx.stop_propagation();
                    on_action(this, SettingsAction::ChangeProfilePhoto, cx);
                }
            }))
    };
    div()
        .flex()
        .justify_center()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s5))
        .child(disc)
        .into_any_element()
}

/// One editable section: the muted label, then the content
/// row with its pencil, or the inline editor while this
/// field stands open (the field box, the hint or counter
/// line, and the cancel / save pair, the egui editor).
fn profile_field_section<T: 'static>(
    props: &SettingsDeepProps<'_>,
    field: ProfileField,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let editor = props.profile_editor;
    let editing = editor.is_some_and(|editor| editor.editing == Some(field));
    let saving = editor.is_some_and(|editor| editor.saving);
    let mut section = div()
        .flex()
        .flex_col()
        .child(section_label(theme, label(field.label_key(), field.label(), props.locale)));
    if editing {
        let draft = editor.map_or("", |editor| editor.draft(field));
        let placeholder = match field {
            ProfileField::Name => label("profile.my_name_placeholder", "Your name", props.locale),
            ProfileField::About => {
                label("profile.my_about_prompt", "Share a thought", props.locale)
            }
        };
        let shown = if draft.is_empty() { placeholder.to_owned() } else { draft.to_owned() };
        let field_id = match field {
            ProfileField::Name => "settings-profile-name-field",
            ProfileField::About => "settings-profile-about-field",
        };
        register_button_stop(
            field_id,
            label(field.label_key(), field.label(), props.locale).to_string(),
            SettingsAction::EditProfileField(field),
        );
        let field_focused = stop_focused(props, field_id);
        section = section.child(
            div().px(px(theme.spacing.s4)).child(
                a11y::text_input(
                    label(field.label_key(), field.label(), props.locale).to_string(),
                    draft.to_string(),
                    placeholder.to_string(),
                )
                .apply(div().id(field_id))
                .min_h(px(theme.layout.search_pill))
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s2_5))
                .flex()
                .items_center()
                .rounded(px(theme.radius.micro))
                .border_1()
                .border_color(
                    if field_focused { theme.colors.focus_ring } else { theme.colors.accent }
                        .gpui(),
                )
                .cursor_pointer()
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, SettingsAction::EditProfileField(field), cx);
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(theme.type_scale.body))
                        .text_color(
                            if draft.is_empty() {
                                theme.colors.text_secondary
                            } else {
                                theme.colors.text_primary
                            }
                            .gpui(),
                        )
                        .child(shown),
                ),
            ),
        );
        let note = match field {
            ProfileField::Name => label(
                "profile.my_name_hint",
                "This is the name other people see for you.",
                props.locale,
            )
            .to_owned(),
            ProfileField::About => {
                format!("{}/{ABOUT_MAX_CHARS}", draft.chars().count())
            }
        };
        let error = editor.and_then(|editor| editor.validation_error(field));
        section = section.child(
            div()
                .px(px(theme.spacing.s4))
                .pt(px(theme.spacing.s2))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(theme.type_scale.caption))
                        .text_color(
                            if error.is_some() {
                                theme.colors.danger
                            } else {
                                theme.colors.text_secondary
                            }
                            .gpui(),
                        )
                        .child(error.map_or(note, |(key, fallback)| {
                            label(key, fallback, props.locale).to_owned()
                        })),
                )
                .child(profile_icon_button(
                    props,
                    match field {
                        ProfileField::Name => "settings-profile-name-cancel",
                        ProfileField::About => "settings-profile-about-cancel",
                    },
                    label("common.cancel", "Cancel", props.locale),
                    Icon::X,
                    !saving,
                    SettingsAction::CancelProfileEdit,
                    cx,
                    on_action,
                ))
                .child(profile_icon_button(
                    props,
                    match field {
                        ProfileField::Name => "settings-profile-name-save",
                        ProfileField::About => "settings-profile-about-save",
                    },
                    label("common.save", "Save", props.locale),
                    Icon::Check,
                    !saving && error.is_none(),
                    SettingsAction::SaveProfileField(field),
                    cx,
                    on_action,
                )),
        );
    } else {
        let (value, muted) = match field {
            ProfileField::Name => {
                if props.profile_name.trim().is_empty() {
                    (
                        label("profile.my_name_placeholder", "Your name", props.locale).to_owned(),
                        true,
                    )
                } else {
                    (props.profile_name.to_owned(), false)
                }
            }
            ProfileField::About => {
                if props.about.trim().is_empty() {
                    (
                        label("profile.my_about_prompt", "Share a thought", props.locale)
                            .to_owned(),
                        true,
                    )
                } else {
                    (about_with_emoji(props), false)
                }
            }
        };
        let leading = match field {
            ProfileField::Name => None,
            ProfileField::About => Some(Icon::Smile),
        };
        section = section
            .child(profile_value_row(props, field, leading, value, muted, saving, cx, on_action));
        if field == ProfileField::About {
            section = section.child(prose(theme, props.about_duration));
        }
    }
    section.into_any_element()
}

/// The content row of a closed field: leading mark, value,
/// pencil at the right edge. The whole row opens the
/// editor, the native rhythm; while a save is in flight it
/// rests.
#[allow(clippy::too_many_arguments)]
fn profile_value_row<T: 'static>(
    props: &SettingsDeepProps<'_>,
    field: ProfileField,
    leading: Option<Icon>,
    value: String,
    muted: bool,
    saving: bool,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let id = match field {
        ProfileField::Name => "settings-profile-name",
        ProfileField::About => "settings-profile-about",
    };
    let action = match field {
        ProfileField::Name => SettingsAction::EditProfileField(field),
        ProfileField::About => SettingsAction::OpenAboutDialog,
    };
    if !saving {
        register_button_stop(id, value.clone(), action);
    }
    let focused = stop_focused(props, id);
    let row = a11y::button(value.clone())
        .apply(div().id(id))
        .mx(px(theme.spacing.s2))
        .px(px(theme.spacing.s2))
        .min_h(px(46.0))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .rounded(px(theme.radius.small))
        .when(focused && !saving, |row| {
            row.bg(theme.colors.bg_search.gpui())
                .border_1()
                .border_color(theme.colors.focus_ring.gpui())
        })
        .when_some(leading, |row, icon| {
            row.child(icons::element_resting(icon, icons::SIZE_MENU, theme.colors.accent))
        })
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body))
                .text_color(
                    if muted { theme.colors.text_secondary } else { theme.colors.text_primary }
                        .gpui(),
                )
                .child(value),
        )
        .child(icons::element_resting(Icon::Edit, icons::SIZE_ROW, theme.colors.text_secondary));
    let row = if saving {
        row
    } else {
        row.cursor_pointer()
            .hover(|style| style.bg(theme.colors.bg_search.gpui()))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, action, cx);
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                if row_key_activates(event.keystroke.key.as_str()) {
                    cx.stop_propagation();
                    on_action(this, action, cx);
                }
            }))
    };
    row.into_any_element()
}

/// A display-only content row (reserved username, phone):
/// leading mark, value, trailing mark. Only a row with an
/// action (the phone copy) answers a tap.
fn profile_readout_row<T: 'static>(
    props: &SettingsDeepProps<'_>,
    leading: Option<Icon>,
    value: String,
    trailing: Icon,
    action: Option<SettingsAction>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    if let Some(action) = action {
        register_button_stop(
            "settings-profile-phone",
            format!("{}: {value}", label("common.copy", "Copy", props.locale)),
            action,
        );
    }
    let focused = action.is_some() && stop_focused(props, "settings-profile-phone");
    let base = div().id(if action.is_some() {
        "settings-profile-phone"
    } else {
        "settings-profile-username"
    });
    let row = if action.is_some() {
        a11y::button(format!("{}: {value}", label("common.copy", "Copy", props.locale))).apply(base)
    } else {
        base
    };
    let row = row
        .mx(px(theme.spacing.s2))
        .px(px(theme.spacing.s2))
        .min_h(px(46.0))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .rounded(px(theme.radius.small))
        .when(focused, |row| {
            row.bg(theme.colors.bg_search.gpui())
                .border_1()
                .border_color(theme.colors.focus_ring.gpui())
        })
        .when_some(leading, |row, icon| {
            row.child(icons::element_resting(icon, icons::SIZE_MENU, theme.colors.text_secondary))
        })
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body))
                .child(value),
        )
        .child(icons::element_resting(trailing, icons::SIZE_ROW, theme.colors.text_secondary));
    let row = match action {
        Some(action) => row
            .cursor_pointer()
            .hover(|style| style.bg(theme.colors.bg_search.gpui()))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, action, cx);
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                if row_key_activates(event.keystroke.key.as_str()) {
                    cx.stop_propagation();
                    on_action(this, action, cx);
                }
            })),
        None => row,
    };
    row.into_any_element()
}

/// One round editor control (cancel, save). A disabled
/// control paints faint and answers nothing, so a refused
/// draft cannot dispatch.
#[allow(clippy::too_many_arguments)]
fn profile_icon_button<T: 'static>(
    props: &SettingsDeepProps<'_>,
    id: &'static str,
    stop_label: &'static str,
    icon: Icon,
    enabled: bool,
    action: SettingsAction,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    if enabled {
        register_button_stop(id, stop_label.to_string(), action);
    }
    let focused = enabled && stop_focused(props, id);
    let button = a11y::button(stop_label.to_string())
        .apply(div().id(id))
        .size(px(theme.layout.hit_target_min))
        .flex_none()
        .rounded_full()
        .when(focused, |button| {
            button
                .bg(theme.colors.bg_search.gpui())
                .border_1()
                .border_color(theme.colors.focus_ring.gpui())
        })
        .flex()
        .items_center()
        .justify_center()
        .child(icons::element_resting(
            icon,
            icons::SIZE_ROW,
            if enabled { theme.colors.accent } else { theme.colors.text_faint },
        ));
    let button = if enabled {
        button
            .cursor_pointer()
            .hover(|style| style.bg(theme.colors.bg_search.gpui()))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, action, cx);
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                if row_key_activates(event.keystroke.key.as_str()) {
                    cx.stop_propagation();
                    on_action(this, action, cx);
                }
            }))
    } else {
        button
    };
    button.into_any_element()
}

/// The About dialog over the profile page, sliced to the
/// egui modal whole: scrim, X plus title, the emoji button
/// beside the rounded thought field with its 0/50 counter,
/// the visibility row, the duration outlined dropdown with
/// its until line, the preset list, and the confirm check
/// FAB. Confirming writes the picks and raises the save;
/// the emoji and duration ride that same save. `None`
/// while no dialog stands. The caller places it in the
/// overlay layer; the card stops its clicks so only the
/// scrim, the X and Escape close it.
pub fn render_about_dialog<T: 'static>(
    props: &SettingsDeepProps<'_>,
    width: f32,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Option<AnyElement> {
    let theme = props.theme;
    let colors = theme.colors;
    let editor = props.profile_editor?;
    let dialog = editor.about_dialog.as_ref()?;
    let draft = &editor.about;
    let mut children: Vec<AnyElement> = Vec::new();
    // X plus title.
    children.push(
        div()
            .flex()
            .items_center()
            .gap(px(theme.spacing.s2))
            .child(profile_icon_button(
                props,
                "settings-about-dialog-close",
                label("common.cancel", "Cancel", props.locale),
                Icon::X,
                true,
                SettingsAction::CloseAboutDialog,
                cx,
                on_action,
            ))
            .child(
                div()
                    .text_size(px(theme.type_scale.heading))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label("privacy.about_row", "About", props.locale)),
            )
            .into_any_element(),
    );
    // Emoji button beside the thought field.
    let emoji = dialog.emoji.trim();
    register_button_stop(
        "settings-about-dialog-emoji",
        label("profile.my_about_prompt", "Share a thought", props.locale).to_string(),
        SettingsAction::ToggleAboutEmojiPicker,
    );
    let emoji_focused = stop_focused(props, "settings-about-dialog-emoji");
    let emoji_button = div()
        .id("settings-about-dialog-emoji")
        .role(gpui::Role::Button)
        .aria_label(label("profile.my_about_prompt", "Share a thought", props.locale))
        .size(px(48.0))
        .flex_none()
        .rounded(px(theme.radius.small))
        .border_1()
        .border_color(if emoji_focused { colors.focus_ring } else { colors.border }.gpui())
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(if emoji.is_empty() {
            icons::element_resting(Icon::Smile, 26.0, colors.accent).into_any_element()
        } else {
            div().text_size(px(24.0)).child(emoji.to_owned()).into_any_element()
        })
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, SettingsAction::ToggleAboutEmojiPicker, cx);
        }))
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
            if row_key_activates(event.keystroke.key.as_str()) {
                cx.stop_propagation();
                on_action(this, SettingsAction::ToggleAboutEmojiPicker, cx);
            }
        }));
    let shown = if draft.is_empty() {
        label("profile.my_about_prompt", "Share a thought", props.locale).to_owned()
    } else {
        draft.clone()
    };
    register_button_stop(
        "settings-about-dialog-field",
        label("profile.my_about_prompt", "Share a thought", props.locale).to_string(),
        SettingsAction::OpenAboutDialog,
    );
    let field_focused = stop_focused(props, "settings-about-dialog-field");
    children.push(
        div()
            .flex()
            .items_center()
            .gap(px(theme.spacing.s2))
            .child(emoji_button)
            .child(
                a11y::text_input(
                    label("profile.my_about_prompt", "Share a thought", props.locale).to_string(),
                    draft.clone(),
                    label("profile.my_about_prompt", "Share a thought", props.locale).to_string(),
                )
                .apply(div().id("settings-about-dialog-field"))
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(48.0))
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s2_5))
                .flex()
                .items_center()
                .rounded(px(theme.radius.small))
                .border_1()
                .border_color(if field_focused { colors.focus_ring } else { colors.accent }.gpui())
                .cursor_pointer()
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, SettingsAction::OpenAboutDialog, cx);
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(theme.type_scale.body))
                        .text_color(
                            if draft.is_empty() {
                                colors.text_secondary
                            } else {
                                colors.text_primary
                            }
                            .gpui(),
                        )
                        .child(shown),
                ),
            )
            .into_any_element(),
    );
    children.push(
        div()
            .flex()
            .justify_end()
            .text_size(px(theme.type_scale.caption))
            .text_color(colors.text_secondary.gpui())
            .child(format!("{}/{ABOUT_MAX_CHARS}", draft.chars().count()))
            .into_any_element(),
    );
    if dialog.emoji_open {
        let cells: Vec<AnyElement> = props
            .about_emoji_catalog
            .iter()
            .enumerate()
            .map(|(index, glyph)| {
                let glyph = (*glyph).to_owned();
                let stop_id = format!("settings-about-emoji-cell-{index}");
                register_button_stop(
                    &stop_id,
                    glyph.clone(),
                    SettingsAction::PickAboutEmoji(index),
                );
                let focused = stop_focused(props, &stop_id);
                div()
                    .id(("settings-about-emoji-cell", index))
                    .role(gpui::Role::Button)
                    .aria_label(glyph.clone())
                    .size(px(40.0))
                    .flex_none()
                    .rounded(px(theme.radius.micro))
                    .when(focused, |cell| {
                        cell.bg(colors.bg_search.gpui())
                            .border_1()
                            .border_color(colors.focus_ring.gpui())
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|style| style.bg(colors.bg_search.gpui()))
                    .text_size(px(22.0))
                    .child(glyph)
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, SettingsAction::PickAboutEmoji(index), cx);
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                        if row_key_activates(event.keystroke.key.as_str()) {
                            cx.stop_propagation();
                            on_action(this, SettingsAction::PickAboutEmoji(index), cx);
                        }
                    }))
                    .into_any_element()
            })
            .collect();
        children.push(
            div()
                .id("settings-about-emoji-grid")
                .max_h(px(160.0))
                .overflow_y_scroll()
                .flex()
                .flex_wrap()
                .gap(px(theme.spacing.half))
                .children(cells)
                .into_any_element(),
        );
    }
    // Visibility row: lock, label, chevron. No read-back
    // yet means the audience is unknown, not a guessed
    // one, the egui rule.
    let visibility = match props.about_visibility {
        Some(audience) => {
            label("profile.my_about_visibility", "Visible in chats for: {audience}", props.locale)
                .replace("{audience}", audience)
        }
        None => label(
            "profile.my_about_visibility_unknown",
            "Visible in chats for: \u{2026}",
            props.locale,
        )
        .to_owned(),
    };
    register_button_stop(
        "settings-about-dialog-visibility",
        visibility.clone(),
        SettingsAction::OpenAboutVisibility,
    );
    let visibility_focused = stop_focused(props, "settings-about-dialog-visibility");
    children.push(
        div()
            .id("settings-about-dialog-visibility")
            .role(gpui::Role::Button)
            .aria_label(visibility.clone())
            .min_h(px(44.0))
            .rounded(px(theme.radius.small))
            .when(visibility_focused, |row| {
                row.bg(colors.bg_search.gpui()).border_1().border_color(colors.focus_ring.gpui())
            })
            .flex()
            .items_center()
            .gap(px(theme.spacing.s3))
            .cursor_pointer()
            .hover(|style| style.bg(colors.bg_search.gpui()))
            .child(icons::element_resting(Icon::Lock, icons::SIZE_MENU, colors.text_secondary))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .text_size(px(theme.type_scale.body2))
                    .text_color(colors.text_secondary.gpui())
                    .child(visibility),
            )
            .child(icons::element_resting(
                Icon::ChevronRight,
                icons::SIZE_ROW,
                colors.text_secondary,
            ))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, SettingsAction::OpenAboutVisibility, cx);
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                if row_key_activates(event.keystroke.key.as_str()) {
                    cx.stop_propagation();
                    on_action(this, SettingsAction::OpenAboutVisibility, cx);
                }
            }))
            .into_any_element(),
    );
    // Duration dropdown.
    let duration_label =
        ABOUT_DURATIONS.iter().find(|(secs, _, _)| *secs == dialog.expiry_secs).map_or(
            label("profile.my_about_duration", "Until I change it", props.locale),
            |(_, key, fallback)| label(key, fallback, props.locale),
        );
    register_button_stop(
        "settings-about-dialog-duration",
        duration_label.to_string(),
        SettingsAction::ToggleAboutDurationPicker,
    );
    let duration_focused = stop_focused(props, "settings-about-dialog-duration");
    children.push(
        div()
            .flex()
            .items_center()
            .gap(px(theme.spacing.s3))
            .child(icons::element_resting(Icon::Schedule, icons::SIZE_MENU, colors.text_secondary))
            .child(
                div()
                    .id("settings-about-dialog-duration")
                    .role(gpui::Role::Button)
                    .aria_label(duration_label)
                    .flex_1()
                    .min_w(px(0.0))
                    .min_h(px(48.0))
                    .px(px(theme.spacing.s3))
                    .py(px(theme.spacing.s2))
                    .rounded(px(theme.radius.small))
                    .border_1()
                    .border_color(
                        if duration_focused { colors.focus_ring } else { colors.border }.gpui(),
                    )
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s2))
                    .cursor_pointer()
                    .hover(|style| style.bg(colors.bg_search.gpui()))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(theme.type_scale.caption))
                                    .text_color(colors.text_secondary.gpui())
                                    .child(label(
                                        "profile.my_about_duration_label",
                                        "Duration",
                                        props.locale,
                                    )),
                            )
                            .child(
                                div().text_size(px(theme.type_scale.body)).child(duration_label),
                            ),
                    )
                    .child(icons::element_resting(
                        Icon::ChevronDown,
                        icons::SIZE_ROW,
                        colors.text_secondary,
                    ))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, SettingsAction::ToggleAboutDurationPicker, cx);
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                        if row_key_activates(event.keystroke.key.as_str()) {
                            cx.stop_propagation();
                            on_action(this, SettingsAction::ToggleAboutDurationPicker, cx);
                        }
                    })),
            )
            .into_any_element(),
    );
    if dialog.duration_open {
        for (index, (secs, key, fallback)) in ABOUT_DURATIONS.into_iter().enumerate() {
            let text = label(key, fallback, props.locale);
            let selected = secs == dialog.expiry_secs;
            let stop_id = format!("settings-about-duration-{index}");
            register_button_stop(
                &stop_id,
                text.to_string(),
                SettingsAction::PickAboutDuration(secs),
            );
            let focused = stop_focused(props, &stop_id);
            children.push(
                div()
                    .id(("settings-about-duration", index))
                    .role(gpui::Role::Button)
                    .aria_label(text)
                    .min_h(px(40.0))
                    .pl(px(52.0))
                    .flex()
                    .items_center()
                    .rounded(px(theme.radius.small))
                    .when(selected, |row| row.bg(colors.bg_panel_alt.gpui()))
                    .when(focused, |row| row.border_1().border_color(colors.focus_ring.gpui()))
                    .cursor_pointer()
                    .hover(|style| style.bg(colors.bg_search.gpui()))
                    .text_size(px(theme.type_scale.body))
                    .child(text)
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, SettingsAction::PickAboutDuration(secs), cx);
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                        if row_key_activates(event.keystroke.key.as_str()) {
                            cx.stop_propagation();
                            on_action(this, SettingsAction::PickAboutDuration(secs), cx);
                        }
                    }))
                    .into_any_element(),
            );
        }
    }
    children.push(
        div()
            .pl(px(52.0))
            .text_size(px(theme.type_scale.body2))
            .text_color(colors.text_secondary.gpui())
            .child(props.about_duration.to_owned())
            .into_any_element(),
    );
    children.push(divider(theme).into_any_element());
    for (index, (glyph, key, fallback)) in ABOUT_PRESETS.iter().enumerate() {
        let text = label(key, fallback, props.locale);
        let stop_id = format!("settings-about-preset-{index}");
        register_button_stop(&stop_id, text.to_string(), SettingsAction::PickAboutPreset(index));
        let focused = stop_focused(props, &stop_id);
        children.push(
            div()
                .id(("settings-about-preset", index))
                .role(gpui::Role::Button)
                .aria_label(text)
                .min_h(px(48.0))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .rounded(px(theme.radius.small))
                .when(focused, |row| {
                    row.bg(colors.bg_search.gpui())
                        .border_1()
                        .border_color(colors.focus_ring.gpui())
                })
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_search.gpui()))
                .child(
                    div()
                        .w(px(40.0))
                        .flex_none()
                        .flex()
                        .justify_center()
                        .text_size(px(20.0))
                        .child((*glyph).to_owned()),
                )
                .child(div().text_size(px(theme.type_scale.body)).child(text))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, SettingsAction::PickAboutPreset(index), cx);
                }))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                    if row_key_activates(event.keystroke.key.as_str()) {
                        cx.stop_propagation();
                        on_action(this, SettingsAction::PickAboutPreset(index), cx);
                    }
                }))
                .into_any_element(),
        );
    }
    if let Some(failed) = &editor.failed {
        children.push(
            div()
                .text_color(colors.danger.gpui())
                .text_size(px(theme.type_scale.body2))
                .child(failed.clone())
                .into_any_element(),
        );
    }
    // Confirm check FAB, bottom right.
    register_button_stop(
        "settings-about-dialog-confirm",
        label("common.save", "Save", props.locale).to_string(),
        SettingsAction::ConfirmAboutDialog,
    );
    let confirm_focused = stop_focused(props, "settings-about-dialog-confirm");
    children.push(
        div()
            .flex()
            .justify_end()
            .child(
                div()
                    .id("settings-about-dialog-confirm")
                    .role(gpui::Role::Button)
                    .aria_label(label("common.save", "Save", props.locale))
                    .size(px(52.0))
                    .rounded_full()
                    .when(confirm_focused, |button| {
                        button.border_1().border_color(colors.focus_ring.gpui())
                    })
                    .bg(colors.accent.gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(icons::element_resting(Icon::Check, 24.0, colors.on_accent))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, SettingsAction::ConfirmAboutDialog, cx);
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                        if row_key_activates(event.keystroke.key.as_str()) {
                            cx.stop_propagation();
                            on_action(this, SettingsAction::ConfirmAboutDialog, cx);
                        }
                    })),
            )
            .into_any_element(),
    );
    let card = div()
        .id("settings-about-dialog")
        .role(gpui::Role::Dialog)
        .aria_label(label("privacy.about_row", "About", props.locale))
        .w(px(width))
        .max_h(px(720.0))
        .rounded(px(theme.radius.dialog))
        .bg(colors.bg_panel.gpui())
        .text_color(colors.text_primary.gpui())
        .p(px(theme.layout.dialog_padding))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s3))
        .child(
            div()
                .id("settings-about-dialog-scroll")
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.s3))
                .children(children),
        )
        .on_click(cx.listener(|_this, _event, _window, cx| {
            cx.stop_propagation();
        }));
    Some(
        div()
            .id("settings-about-dialog-scrim")
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .bg(colors.modal_backdrop.gpui())
            .flex()
            .items_center()
            .justify_center()
            .child(card)
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, SettingsAction::CloseAboutDialog, cx);
            }))
            .into_any_element(),
    )
}

// ----------------------------------------------------------------
// Privacy
// ----------------------------------------------------------------

fn privacy_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let state = props.state;
    let audience_row =
        |kind: AudienceKind, id: &'static str, value: String, cx: &mut Context<T>| {
            nav_row(
                props,
                id,
                kind.icon(),
                label(kind.title_key(), kind.title(), props.locale),
                value,
                SettingsAction::OpenPage(SettingsPage::PrivacyAudience(kind)),
                cx,
                on_action,
            )
        };
    let blocked_value = if props.blocked.is_empty() {
        label("privacy.blocked_none_value", "None", props.locale).to_string()
    } else {
        label("privacy.blocked_count", "{count} blocked", props.locale)
            .replace("{count}", &props.blocked.len().to_string())
    };
    let locked_value = if props.locked_chats.is_empty() {
        label("privacy.blocked_none_value", "None", props.locale).to_string()
    } else {
        label("privacy.locked_count", "{count} locked", props.locale)
            .replace("{count}", &props.locked_chats.len().to_string())
    };
    div().flex().flex_col().children(vec![
        section_label(theme, label("privacy.who_can_see", "Who can see my personal information", props.locale)).into_any_element(),
        audience_row(
            AudienceKind::LastSeen,
            "settings-privacy-last-seen",
            format!("{}, {}", label(state.last_seen.label_key(), state.last_seen.label(), props.locale), label(state.online.label_key(), state.online.label(), props.locale)),
            cx,
        ),
        audience_row(
            AudienceKind::ProfilePhoto,
            "settings-privacy-profile-photo",
            label(state.profile_photo.label_key(), state.profile_photo.label(), props.locale).to_string(),
            cx,
        ),
        audience_row(
            AudienceKind::About,
            "settings-privacy-about",
            label(state.about_audience.label_key(), state.about_audience.label(), props.locale).to_string(),
            cx,
        ),
        audience_row(
            AudienceKind::Status,
            "settings-privacy-status",
            status_audience_value(state.status_audience, props.audience_list_count, props.locale),
            cx,
        ),
        switch_row(
            props,
            "settings-privacy-read-receipts",
            label("privacy.read_receipts", "Read receipts", props.locale),
            label("privacy.read_receipts_caption", "If you turn this off, you won't send or receive read receipts. Read receipts are always sent for group chats.", props.locale),
            SettingToggle::ReadReceipts,
            cx,
            on_action,
        ),
        section_label(theme, label("privacy.disappearing_group", "Disappearing messages", props.locale)).into_any_element(),
        nav_row(
            props,
            "settings-privacy-default-timer",
            Icon::Timer,
            label("privacy.default_timer", "Default message timer", props.locale),
            label(state.default_timer.label_key(), state.default_timer.label(), props.locale).to_string(),
            SettingsAction::OpenPage(SettingsPage::DefaultTimer),
            cx,
            on_action,
        ),
        divider(theme).into_any_element(),
        audience_row(
            AudienceKind::Groups,
            "settings-privacy-groups",
            label(state.groups_audience.label_key(), state.groups_audience.label(), props.locale).to_string(),
            cx,
        ),
        audience_row(
            AudienceKind::Calls,
            "settings-privacy-calls",
            label(state.calls_audience.label_key(), state.calls_audience.label(), props.locale).to_string(),
            cx,
        ),
        nav_row(
            props,
            "settings-privacy-blocked",
            Icon::Block,
            label("privacy.blocked", "Blocked contacts", props.locale),
            blocked_value,
            SettingsAction::OpenPage(SettingsPage::BlockedContacts),
            cx,
            on_action,
        ),
        nav_row(
            props,
            "settings-privacy-locked",
            Icon::Lock,
            label("privacy.locked_chats", "Locked chats", props.locale),
            locked_value,
            SettingsAction::OpenPage(SettingsPage::LockedChats),
            cx,
            on_action,
        ),
        section_label(theme, label("privacy.advanced_group", "Advanced", props.locale)).into_any_element(),
        switch_row(
            props,
            "settings-privacy-link-previews",
            label("privacy.disable_link_previews", "Disable link previews", props.locale),
            label("privacy.disable_link_previews_desc", "To help protect your IP address, previews for links you share in chats will no longer be generated.", props.locale),
            SettingToggle::DisableLinkPreviews,
            cx,
            on_action,
        ),
        // The egui row's green Learn more link, its own
        // row here so the tap opens the Help Center and
        // never toggles the switch above it.
        row(
            props,
            "settings-privacy-link-previews-learn".into(),
            None,
            label("privacy.learn_more", "Learn more", props.locale).to_string(),
            String::new(),
            Trailing::None,
            false,
            SettingsAction::OpenHelpCenter,
            cx,
            on_action,
        ),
        prose(
            theme,
            label("app_lock.privacy_pointer_deep", "App lock is a whatNext setting, separate from your WhatsApp settings. It lives under Advanced on the settings panel.", props.locale),
        )
        .into_any_element(),
        divider(theme).into_any_element(),
        // The Account door: the egui root panel carries no
        // Account row, so the page holding the security
        // notifications, two-step verification and account
        // actions drills from Privacy and security here.
        nav_row(
            props,
            "settings-privacy-account",
            Icon::Key,
            label("nav.account", "Account", props.locale),
            label("settings.panel_account_sub", "Security notifications, account info", props.locale).to_string(),
            SettingsAction::OpenPage(SettingsPage::Account),
            cx,
            on_action,
        ),
    ])
}

/// One audience picker. Last seen carries its second group
/// (who can see when I am online) and the native footnote;
/// status carries its own footnote.
fn audience_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    kind: AudienceKind,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let state = props.state;
    let mut children: Vec<AnyElement> = Vec::new();
    if kind == AudienceKind::LastSeen {
        children.push(
            section_label(
                theme,
                label("privacy.last_seen_group", "Who can see my last seen", props.locale),
            )
            .into_any_element(),
        );
    } else if kind == AudienceKind::Status {
        children.push(
            prose(
                theme,
                label(
                    "privacy.status_privacy_caption",
                    "Audience who can see my status",
                    props.locale,
                ),
            )
            .into_any_element(),
        );
    }
    for (index, audience) in kind.options().iter().enumerate() {
        let audience = *audience;
        // The status rows carry the egui sublines: the
        // list sizes under the list audiences and the
        // include line under close friends.
        let subtitle = if kind == AudienceKind::Status {
            match audience {
                Audience::MyContactsExcept => {
                    label("privacy.status_excluded_short", "{count} excluded", props.locale)
                        .replace("{count}", &props.audience_list_count.to_string())
                }
                Audience::OnlyShareWith => status_audience_value(
                    Audience::OnlyShareWith,
                    props.audience_list_count,
                    props.locale,
                ),
                Audience::CloseFriends => {
                    label("privacy.status_close_friends_include", "Include people", props.locale)
                        .to_string()
                }
                _ => String::new(),
            }
        } else {
            String::new()
        };
        children.push(radio_row(
            props,
            ("settings-audience", index),
            label(audience.label_key(), audience.label(), props.locale),
            subtitle,
            state.audience(kind) == audience,
            SettingsAction::SetAudience { kind, audience },
            cx,
            on_action,
        ));
    }
    // A standing exception audience reads its list size
    // under the radios, the egui audience page line.
    if kind != AudienceKind::Status && state.audience(kind) == Audience::MyContactsExcept {
        children.push(
            prose(
                theme,
                &label("privacy.status_excluded_count", "{count} contacts excluded", props.locale)
                    .replace("{count}", &props.audience_list_count.to_string()),
            )
            .into_any_element(),
        );
    }
    if kind == AudienceKind::LastSeen {
        children.push(
            section_label(
                theme,
                label("privacy.online_group", "Who can see when I'm online", props.locale),
            )
            .into_any_element(),
        );
        for (index, online) in OnlineAudience::ALL.iter().enumerate() {
            let online = *online;
            children.push(radio_row(
                props,
                ("settings-online", index),
                label(online.label_key(), online.label(), props.locale),
                String::new(),
                state.online == online,
                SettingsAction::SetOnlineAudience(online),
                cx,
                on_action,
            ));
        }
        children.push(
            prose(
                theme,
                label("privacy.last_seen_footnote", "If you don't share your last seen or online status, you won't be able to see other people's last seen or online status.", props.locale),
            )
            .into_any_element(),
        );
    }
    if kind == AudienceKind::Status {
        // The egui status section's cross-post rows under
        // the audience list, writing the same record.
        children.push(
            section_label(
                theme,
                label("privacy.status_cross_post_caption", "Also share my status to", props.locale),
            )
            .into_any_element(),
        );
        for (facebook, on, id, key, fallback) in [
            (
                true,
                props.status_share_facebook,
                "settings-privacy-status-facebook",
                "privacy.status_share_facebook",
                "Share to Facebook",
            ),
            (
                false,
                props.status_share_instagram,
                "settings-privacy-status-instagram",
                "privacy.status_share_instagram",
                "Share to Instagram",
            ),
        ] {
            children.push(row(
                props,
                id.into(),
                None,
                label(key, fallback, props.locale).to_string(),
                String::new(),
                Trailing::Switch(on),
                false,
                SettingsAction::ToggleStatusCrossPost { facebook },
                cx,
                on_action,
            ));
        }
        children.push(
            prose(
                theme,
                label(
                    "privacy.status_privacy_footnote",
                    "Privacy changes won't affect statuses you've already shared.",
                    props.locale,
                ),
            )
            .into_any_element(),
        );
    }
    if kind != AudienceKind::Status && kind.options().iter().any(|audience| audience.needs_list()) {
        children.push(
            prose(
                theme,
                label("privacy.exceptions_caption", "People on this list are excluded, even though they are contacts. Changes are sent to WhatsApp immediately.", props.locale),
            )
            .into_any_element(),
        );
    }
    div().flex().flex_col().children(children)
}

/// The contact list picker behind a list audience: the
/// caption for the audience being edited, then one
/// checkbox row per contact the caller offers. Opening
/// it writes nothing; a toggle reports its index and the
/// caller writes the whole new list, the egui exception
/// picker's rule.
fn privacy_contacts_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    kind: AudienceKind,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let caption = match (kind, props.state.audience(kind)) {
        (AudienceKind::Status, Audience::OnlyShareWith) => {
            label("privacy.only_share_caption", "Only the people you pick here can see your status updates.", props.locale)
        }
        (AudienceKind::Status, Audience::CloseFriends) => {
            label("privacy.close_friends_caption", "Only your close friends can see status updates you share with them.", props.locale)
        }
        (AudienceKind::Status, _) => {
            label("privacy.except_caption", "People on this list will not see your status updates.", props.locale)
        }
        _ => label("privacy.exceptions_caption", "People on this list are excluded, even though they are contacts. Changes are sent to WhatsApp immediately.", props.locale),
    };
    let mut children: Vec<AnyElement> = vec![prose(theme, caption).into_any_element()];
    if props.privacy_contacts.is_empty() {
        children.push(
            empty_state(
                theme,
                label("updates.privacy_none", "No contacts yet", props.locale),
                label(
                    "privacy.no_contacts_caption",
                    "Contacts you can pick will appear here.",
                    props.locale,
                ),
            )
            .into_any_element(),
        );
        return div().flex().flex_col().children(children);
    }
    for (index, contact) in props.privacy_contacts.iter().enumerate() {
        let action = SettingsAction::TogglePrivacyContact { kind, index };
        let stop_id = format!("settings-privacy-contact-{index}");
        register_button_stop(&stop_id, contact.name.to_string(), action);
        let focused = stop_focused(props, &stop_id);
        children.push(
            a11y::checkbox(contact.name.to_string(), a11y::TriState::from_bool(contact.checked))
                .apply(div().id(("settings-privacy-contact", index)))
                .min_h(px(ROW_MIN_H))
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s1_5))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .cursor_pointer()
                .when(focused, |row| {
                    row.bg(theme.colors.bg_search.gpui())
                        .border_1()
                        .border_color(theme.colors.focus_ring.gpui())
                })
                .hover(|style| style.bg(theme.colors.bg_search.gpui()))
                .child(crate::avatar::element(
                    theme,
                    contact.name,
                    crate::avatar::AvatarKind::Person,
                    None,
                    40.0,
                ))
                .child(text_block(theme, contact.name.to_string(), contact.subtitle.to_string()))
                .child(checkbox(theme, contact.checked))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, action, cx);
                }))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                    if row_key_activates(event.keystroke.key.as_str()) {
                        cx.stop_propagation();
                        on_action(this, action, cx);
                    }
                }))
                .into_any_element(),
        );
    }
    div().flex().flex_col().children(children)
}

fn blocked_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let mut children: Vec<AnyElement> = vec![nav_row(
        props,
        "settings-blocked-add",
        Icon::Plus,
        label("privacy.block_contact", "Block a contact", props.locale),
        String::new(),
        SettingsAction::BlockContact,
        cx,
        on_action,
    )];
    if props.blocked.is_empty() {
        children.push(
            empty_state(
                theme,
                label("privacy.blocked_none", "No blocked contacts", props.locale),
                label(
                    "privacy.blocked_none_caption",
                    "When you block someone, they will appear here.",
                    props.locale,
                ),
            )
            .into_any_element(),
        );
    } else {
        children.push(divider(theme).into_any_element());
        for (index, person) in props.blocked.iter().enumerate() {
            children.push(person_row(
                props,
                ("settings-blocked", index),
                person,
                label("common.unblock", "Unblock", props.locale),
                SettingsAction::UnblockContact(index),
                cx,
                on_action,
            ));
        }
    }
    div().flex().flex_col().children(children)
}

fn locked_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let mut children: Vec<AnyElement> = vec![prose(
        theme,
        label("privacy.locked_caption", "Locked chats stay hidden behind your lock code and move out of the chat list. Opening one asks for the code first.", props.locale),
    )
    .into_any_element()];
    if props.locked_chats.is_empty() {
        children.push(
            empty_state(
                theme,
                label("privacy.locked_none", "No locked chats", props.locale),
                label(
                    "privacy.locked_none_caption",
                    "Chats you lock will appear here.",
                    props.locale,
                ),
            )
            .into_any_element(),
        );
    } else {
        for (index, person) in props.locked_chats.iter().enumerate() {
            children.push(person_row(
                props,
                ("settings-locked", index),
                person,
                label("common.open", "Open", props.locale),
                SettingsAction::OpenLockedChat(index),
                cx,
                on_action,
            ));
        }
    }
    div().flex().flex_col().children(children)
}

fn timer_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let mut children: Vec<AnyElement> = vec![prose(
        theme,
        label("privacy.default_timer_caption", "New chats start with this disappearing-messages timer. Chats you already have keep their own setting.", props.locale),
    )
    .into_any_element()];
    for (index, timer) in TimerChoice::ALL.iter().enumerate() {
        let timer = *timer;
        children.push(radio_row(
            props,
            ("settings-timer", index),
            label(timer.label_key(), timer.label(), props.locale),
            String::new(),
            props.state.default_timer == timer,
            SettingsAction::SetDefaultTimer(timer),
            cx,
            on_action,
        ));
    }
    div().flex().flex_col().children(children)
}

// ----------------------------------------------------------------
// Chats
// ----------------------------------------------------------------

fn chats_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    // The egui Chat settings panel whole: Display holds
    // the theme row and the chat doodle switch, Chat
    // settings holds spell check (with the personal
    // dictionary under it while it is on), replace text
    // with emoji, enter to send and autoplay animated
    // images, in that order. No wallpaper, font size,
    // backup or chat history row stands here; the egui
    // shell ruled those out of this panel, and the
    // wallpaper lives under Custom theme. The Storage
    // and data door closes the page: the egui root panel
    // carries no storage row, and the chat media store
    // and its auto-download choices drill from here.
    let theme = props.theme;
    let state = props.state;
    div().flex().flex_col().children(vec![
        section_label(theme, label("chats_page.display", "Display", props.locale))
            .into_any_element(),
        nav_row(
            props,
            "settings-chats-theme",
            Icon::Contrast,
            label("chats.theme", "Theme", props.locale),
            label(state.theme_choice.label_key(), state.theme_choice.label(), props.locale)
                .to_string(),
            SettingsAction::OpenThemeDialog,
            cx,
            on_action,
        ),
        switch_row(
            props,
            "settings-chats-doodle",
            label("appearance.doodle", "Chat doodle background", props.locale),
            label(
                "appearance.doodle_caption",
                "A faint doodle pattern behind the messages in every chat.",
                props.locale,
            ),
            SettingToggle::ChatDoodle,
            cx,
            on_action,
        ),
        section_label(theme, label("chats_page.chat_settings", "Chat settings", props.locale))
            .into_any_element(),
        switch_row(
            props,
            "settings-chats-spell",
            label("chats_page.spell_check", "Spell check", props.locale),
            label("chats_page.spell_check_caption", "Check spelling as you type", props.locale),
            SettingToggle::SpellCheck,
            cx,
            on_action,
        ),
        spell_personal_editor(props, cx, on_action),
        switch_row(
            props,
            "settings-chats-emoticons",
            label("chats_page.replace_emoticons", "Replace text with emoji", props.locale),
            label(
                "chats_page.replace_emoticons_caption",
                "Emoji will replace certain text as you type",
                props.locale,
            ),
            SettingToggle::ReplaceEmoticons,
            cx,
            on_action,
        ),
        switch_row(
            props,
            "settings-chats-enter",
            label("chats_page.enter_sends", "Enter to send", props.locale),
            label(
                "chats_page.enter_sends_caption",
                "The Enter key will send your message",
                props.locale,
            ),
            SettingToggle::EnterToSend,
            cx,
            on_action,
        ),
        switch_row(
            props,
            "settings-chats-autoplay",
            label("chats_page.animated_autoplay", "Autoplay animated images", props.locale),
            label(
                "chats_page.animated_autoplay_caption",
                "Make emoji and GIFs move automatically",
                props.locale,
            ),
            SettingToggle::AnimatedAutoplay,
            cx,
            on_action,
        ),
        divider(theme).into_any_element(),
        nav_row(
            props,
            "settings-chats-storage",
            Icon::Database,
            label("settings.storage_data", "Storage and data", props.locale),
            label("settings.panel_storage_sub", "Network usage, auto-download", props.locale)
                .to_string(),
            SettingsAction::OpenPage(SettingsPage::Storage),
            cx,
            on_action,
        ),
    ])
}

/// The personal dictionary editor under the spell
/// check switch, the egui field group: sub-label,
/// wrapping caption, then the field at full width
/// with the short hint while empty. Paints nothing
/// while spell check stands off. The caller owns
/// the text; a tap asks it for keyboard focus.
fn spell_personal_editor<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    if !props.state.spell_check {
        return div().into_any_element();
    }
    let theme = props.theme;
    let colors = theme.colors;
    let text = props.spell_personal_text;
    let hint = label("chats_page.spell_personal_hint", "Separate words by commas", props.locale);
    register_focus_stop(SettingsFocusStop {
        id: "settings-chats-spell-personal".to_owned(),
        label: label("chats_page.spell_personal", "Personal dictionary", props.locale).to_string(),
        action: SettingsAction::EditSpellPersonal,
        segment: None,
    });
    let focused =
        props.spell_personal_focused || props.focused_stop == Some("settings-chats-spell-personal");
    let shown = if text.is_empty() { hint.to_string() } else { text.to_string() };
    let field = a11y::text_input(
        label("chats_page.spell_personal", "Personal dictionary", props.locale).to_string(),
        text.to_string(),
        hint.to_string(),
    )
    .with_description(
        label(
            "chats_page.spell_personal_caption",
            "Words you use that the dictionary does not know, separated by commas",
            props.locale,
        )
        .to_string(),
    )
    .apply(
        div()
            .id("settings-chats-spell-personal")
            .w_full()
            .min_h(px(40.0))
            .px(px(theme.spacing.s3))
            .py(px(theme.spacing.s2))
            .rounded(px(theme.radius.small))
            .bg(colors.bg_search.gpui())
            .when(focused, |field| field.border_1().border_color(colors.accent.gpui()))
            .text_size(px(theme.type_scale.body))
            .text_color(
                if text.is_empty() { colors.text_faint } else { colors.text_primary }.gpui(),
            )
            .cursor_pointer()
            .child(shown),
    )
    .on_click(cx.listener(move |this, _event, _window, cx| {
        on_action(this, SettingsAction::EditSpellPersonal, cx);
    }))
    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
        if row_key_activates(event.keystroke.key.as_str()) {
            cx.stop_propagation();
            on_action(this, SettingsAction::EditSpellPersonal, cx);
        }
    }));
    div()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s1))
        .child(
            div()
                .text_color(colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.body2))
                .child(label("chats_page.spell_personal", "Personal dictionary", props.locale)),
        )
        .child(
            div()
                .text_color(colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.caption))
                .child(label(
                    "chats_page.spell_personal_caption",
                    "Words you use that the dictionary does not know, separated by commas",
                    props.locale,
                )),
        )
        .child(field)
        .into_any_element()
}

/// Two-bubble preview on a ground, shared by the wallpaper
/// and custom theme pages. The accent
/// paints the outgoing bubble's check and the send disc, so a
/// custom accent previews where it will actually sit.
fn chat_preview(
    theme: Theme,
    ground: Color,
    accent: Color,
    font_points: f32,
    locale: Locale,
) -> Div {
    let colors = theme.colors;
    let bubble = |text: &'static str, outgoing: bool| {
        div().flex().w_full().when(outgoing, |row| row.justify_end()).child(
            div()
                .max_w(px(320.0))
                .px(px(theme.spacing.s2))
                .py(px(theme.spacing.s1_5))
                .rounded(px(theme.radius.bubble))
                .shadow_sm()
                .bg(if outgoing { colors.bubble_out } else { colors.bubble_in }.gpui())
                .text_color(colors.text_primary.gpui())
                .text_size(px(font_points))
                .line_height(px(font_points * 1.4))
                .child(text),
        )
    };
    div()
        .mx(px(theme.spacing.s4))
        .my(px(theme.spacing.s3))
        .rounded(px(theme.radius.panel))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s4))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s2))
        .bg(ground.gpui())
        .child(bubble(label("chats_page.preview_question", "How does this look?", locale), false))
        .child(bubble(label("chats_page.preview_answer", "Exactly like native.", locale), true))
        .child(
            div().flex().justify_end().child(
                div()
                    .size(px(theme.layout.composer))
                    .rounded_full()
                    .bg(accent.gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icons::element_resting(Icon::Send, icons::SIZE_MENU, colors.on_accent)),
            ),
        )
}

/// One answer from the theme chooser dialog: a radio
/// stages its pick, Cancel discards it whole, and OK
/// commits it. The caller owns the staged pick, the
/// egui `theme_dialog_pick` beside its open flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeDialogAction {
    /// A radio was picked; stage it, commit nothing.
    Pick(ThemeChoice),
    /// Cancel, the backdrop or Escape: discard.
    Cancel,
    /// OK: commit the staged pick.
    Confirm,
}

/// The dialog card width for a window, the egui rule:
/// 272 pt of content inside the 24 pt frame padding,
/// yielding on a narrow window so the card keeps its
/// 16 pt edge margins.
fn theme_dialog_width(window_w: f32) -> f32 {
    272.0_f32.min((window_w - 80.0).max(0.0)) + 48.0
}

/// The Theme chooser modal, the egui dialog whole: the
/// Chats theme row opens it directly over a dim, the
/// title over Light, Dark and System default radios in
/// the native order (the 52 pt radio row, ring left of
/// the label), and the action row with Cancel as the
/// quiet outline and OK as the accent filled pill. The
/// radios only stage `pick`; the standing choice moves
/// on OK alone, and Cancel, Escape and a backdrop press
/// discard the staged pick. Trap order is the radios,
/// Cancel, then OK; `focus_index` marks the trapped
/// control the caller walks.
#[allow(clippy::too_many_arguments)]
pub fn theme_dialog<T: 'static>(
    theme: Theme,
    locale: Locale,
    pick: ThemeChoice,
    focus_index: usize,
    window_w: f32,
    cx: &mut Context<T>,
    on_action: fn(&mut T, ThemeDialogAction, &mut Context<T>),
) -> Div {
    let colors = theme.colors;
    let title = label("appearance.theme", "Theme", locale);
    let cancel = label("common.cancel", "Cancel", locale);
    let ok = label("common.ok", "OK", locale);
    let radios: Vec<AnyElement> = ThemeChoice::ALL
        .iter()
        .enumerate()
        .map(|(index, choice)| {
            let choice = *choice;
            let selected = pick == choice;
            let text = label(choice.label_key(), choice.label(), locale);
            a11y::radio(text.to_string(), selected, index + 1, ThemeChoice::ALL.len())
                .apply(div().id(("theme-dialog-radio", index)))
                .h(px(52.0))
                .px(px(theme.spacing.s2))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .rounded(px(theme.radius.small))
                .border_2()
                .border_color(
                    if focus_index == index { colors.accent } else { colors.popup }.gpui(),
                )
                .cursor_pointer()
                .child(radio(theme, selected))
                .child(
                    div()
                        .text_color(colors.text_primary.gpui())
                        .text_size(px(theme.type_scale.body))
                        .child(text),
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, ThemeDialogAction::Pick(choice), cx);
                }))
                .into_any_element()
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
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |this, _event, _window, cx| {
                on_action(this, ThemeDialogAction::Cancel, cx);
            }),
        )
        .child(
            surface(theme)
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|_this, _event, _window, cx| cx.stop_propagation()),
                )
                .w(px(theme_dialog_width(window_w)))
                .p(px(theme.layout.dialog_padding))
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(theme.type_scale.dialog_title))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(div().pt(px(theme.spacing.s2)).flex().flex_col().children(radios))
                .child(
                    div()
                        .pt(px(theme.spacing.s6))
                        .flex()
                        .justify_between()
                        .gap(px(theme.spacing.s2))
                        .child(
                            a11y::button(cancel.to_string())
                                .apply(div().id("theme-dialog-cancel"))
                                .px(px(theme.spacing.s4))
                                .py(px(theme.spacing.s2))
                                .rounded(px(theme.radius.button_medium))
                                .border_2()
                                .border_color(
                                    if focus_index == 3 { colors.accent } else { colors.hairline }
                                        .gpui(),
                                )
                                .text_color(colors.text_primary.gpui())
                                .text_size(px(theme.type_scale.body2))
                                .cursor_pointer()
                                .child(cancel)
                                .on_click(cx.listener(move |this, _event, _window, cx| {
                                    on_action(this, ThemeDialogAction::Cancel, cx);
                                })),
                        )
                        .child(
                            a11y::default_button(ok.to_string())
                                .apply(div().id("theme-dialog-ok"))
                                .px(px(theme.spacing.s4))
                                .py(px(theme.spacing.s2))
                                .rounded(px(theme.radius.button_medium))
                                .border_2()
                                .border_color(
                                    if focus_index == 4 {
                                        colors.text_primary
                                    } else {
                                        colors.accent
                                    }
                                    .gpui(),
                                )
                                .bg(colors.accent.gpui())
                                .text_color(colors.on_accent.gpui())
                                .text_size(px(theme.type_scale.body2))
                                .cursor_pointer()
                                .child(ok)
                                .on_click(cx.listener(move |this, _event, _window, cx| {
                                    on_action(this, ThemeDialogAction::Confirm, cx);
                                })),
                        ),
                ),
        )
}

fn wallpaper_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let state = props.state;
    // The preview paints the standing choice: a picked
    // photo covers the ground behind the sample bubbles,
    // the same layering the conversation paints.
    let photo_source = (state.wallpaper == WallpaperChoice::Photo)
        .then(|| props.wallpaper_photo.and_then(crate::avatar::media_source))
        .flatten();
    let preview = match photo_source {
        Some(source) => div()
            .relative()
            .child(img(source).absolute().inset_0().size_full().object_fit(ObjectFit::Cover))
            .child(chat_preview(
                theme,
                Color::with_alpha(0, 0),
                theme.colors.accent,
                14.0,
                props.locale,
            ))
            .into_any_element(),
        None => chat_preview(
            theme,
            state.wallpaper.ground(theme),
            theme.colors.accent,
            14.0,
            props.locale,
        )
        .into_any_element(),
    };
    let mut children: Vec<AnyElement> = vec![preview];
    // Swatch grid: one tile per choice, check on the standing
    // one, label under each tile.
    let tiles: Vec<AnyElement> = WallpaperChoice::ALL
        .iter()
        .enumerate()
        .map(|(index, choice)| {
            let choice = *choice;
            let selected = state.wallpaper == choice;
            let stop_id = format!("settings-wallpaper-{index}");
            register_button_stop(
                &stop_id,
                label(choice.label_key(), choice.label(), props.locale).to_string(),
                SettingsAction::SetWallpaper(choice),
            );
            let focused = stop_focused(props, &stop_id);
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(theme.spacing.s1_5))
                .child(
                    a11y::radio(
                        label(choice.label_key(), choice.label(), props.locale).to_string(),
                        selected,
                        index + 1,
                        WallpaperChoice::ALL.len(),
                    )
                    .apply(div().id(("settings-wallpaper", index)))
                    .w(px(72.0))
                    .h(px(96.0))
                    .rounded(px(theme.radius.small))
                    .bg(choice.ground(theme).gpui())
                    .border_1()
                    .border_color(
                        if focused {
                            theme.colors.focus_ring
                        } else if selected {
                            theme.colors.accent
                        } else {
                            theme.colors.border
                        }
                        .gpui(),
                    )
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(theme.colors.accent.gpui())
                    .text_size(px(theme.type_scale.heading))
                    .cursor_pointer()
                    .when(selected, |tile| {
                        tile.child(icons::element_resting(
                            Icon::Check,
                            icons::SIZE_MENU,
                            theme.colors.accent,
                        ))
                    })
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, SettingsAction::SetWallpaper(choice), cx);
                    }))
                    .on_key_down(cx.listener(
                        move |this, event: &KeyDownEvent, _window, cx| {
                            if row_key_activates(event.keystroke.key.as_str()) {
                                cx.stop_propagation();
                                on_action(this, SettingsAction::SetWallpaper(choice), cx);
                            }
                        },
                    )),
                )
                .child(
                    div()
                        .text_color(theme.colors.text_secondary.gpui())
                        .text_size(px(theme.type_scale.caption))
                        .child(label(choice.label_key(), choice.label(), props.locale)),
                )
                .into_any_element()
        })
        .collect();
    children.push(
        div()
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s3))
            .flex()
            .gap(px(theme.spacing.s3))
            .children(tiles)
            .into_any_element(),
    );
    children.push(switch_row(
        props,
        "settings-wallpaper-doodle",
        label("custom_theme.doodle", "WhatsApp doodle", props.locale),
        label(
            "appearance.doodle_caption",
            "A faint doodle pattern behind the messages in every chat.",
            props.locale,
        ),
        SettingToggle::ChatDoodle,
        cx,
        on_action,
    ));
    children.push(nav_row(
        props,
        "settings-wallpaper-photo",
        Icon::AddPhoto,
        label("chats_page.wallpaper_choose_photo", "Choose a photo", props.locale),
        if props.wallpaper_photo_standing {
            label(
                "chats_page.wallpaper_photo_set",
                "A photo is set as the wallpaper for chats",
                props.locale,
            )
            .to_string()
        } else {
            label(
                "chats_page.wallpaper_photo_caption",
                "Set a photo as the wallpaper for chats",
                props.locale,
            )
            .to_string()
        },
        SettingsAction::PickWallpaperPhoto,
        cx,
        on_action,
    ));
    div().flex().flex_col().children(children)
}

// ----------------------------------------------------------------
// Notifications
// ----------------------------------------------------------------

fn notifications_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    // The egui anatomy whole: the four category rows
    // drill into their own pages with the state word
    // under the title, then preview, sound and outgoing
    // sound in that order, the test row and the
    // permission footnote. No master switch and no
    // section labels stand above them; the sound gate is
    // global, so its switch lives here once and never on
    // a category page, where it would read as a
    // per-category choice.
    let theme = props.theme;
    let mut children: Vec<AnyElement> = Vec::new();
    for kind in NotifyCategory::ALL {
        let on = props.state.toggle_value(kind.toggle());
        children.push(nav_row(
            props,
            kind.row_id(),
            kind.icon(),
            label(kind.title_key(), kind.title(), props.locale),
            label(
                if on { "notifications.on" } else { "notifications.off" },
                if on { "On" } else { "Off" },
                props.locale,
            )
            .to_string(),
            SettingsAction::OpenPage(SettingsPage::NotificationCategory(kind)),
            cx,
            on_action,
        ));
    }
    children.push(divider(theme).into_any_element());
    children.push(switch_row(
        props,
        "settings-notifications-preview",
        label("notifications.preview", "Show preview", props.locale),
        label("notifications.preview_caption", "Show message text in notifications", props.locale),
        SettingToggle::NotificationPreview,
        cx,
        on_action,
    ));
    children.push(switch_row(
        props,
        "settings-notifications-sound",
        label("notifications.sound", "Notification sound", props.locale),
        label(
            "notifications.sound_caption",
            "Play a sound for every notification category",
            props.locale,
        ),
        SettingToggle::NotificationSound,
        cx,
        on_action,
    ));
    children.push(switch_row(
        props,
        "settings-notifications-outgoing",
        label("notifications.outgoing_sound", "Play sound for outgoing messages", props.locale),
        label(
            "notifications.outgoing_sound_caption",
            "Play a short sound when your message is sent",
            props.locale,
        ),
        SettingToggle::OutgoingSound,
        cx,
        on_action,
    ));
    children.push(divider(theme).into_any_element());
    children.push(nav_row(
        props,
        "settings-notifications-test",
        Icon::Bell,
        label("notifications.test", "Send a test notification", props.locale),
        String::new(),
        SettingsAction::SendTestNotification,
        cx,
        on_action,
    ));
    children.push(
        prose(
            theme,
            label("notifications.permission_note", "If notifications do not appear, check that whatNext is allowed to send notifications in your device settings.", props.locale),
        )
        .into_any_element(),
    );
    div().flex().flex_col().children(children)
}

/// One category page: the category switch alone, titled
/// Show notifications over its caption, the egui page.
/// The switch is the same state the row state word
/// reads.
fn notification_category_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    kind: NotifyCategory,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    div().flex().flex_col().child(switch_row(
        props,
        kind.switch_id(),
        label("notifications.show", "Show notifications", props.locale),
        label(kind.caption_key(), kind.caption(), props.locale),
        kind.toggle(),
        cx,
        on_action,
    ))
}

// ----------------------------------------------------------------
// Storage and data
// ----------------------------------------------------------------

fn storage_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let state = props.state;
    let mut children: Vec<AnyElement> = Vec::new();
    match props.storage {
        Some(usage) => {
            let (chats, media, other) = usage.shares();
            let bar_width = WIDTH - theme.spacing.s4 * 2.0;
            let segment = |share: f32, color: Color| {
                div()
                    .w(px(bar_width * share))
                    .h(px(8.0))
                    .rounded(px(theme.radius.hairline))
                    .bg(color.gpui())
            };
            children.push(
                section_label(theme, label("settings.storage_used", "Storage used", props.locale))
                    .into_any_element(),
            );
            children.push(
                div()
                    .px(px(theme.spacing.s4))
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing.s3))
                    .child(
                        div()
                            .text_size(px(theme.type_scale.heading))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format_bytes(usage.total())),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(theme.spacing.half))
                            .child(segment(chats, theme.colors.accent))
                            .child(segment(media, theme.colors.tick_read))
                            .child(segment(other, theme.colors.text_faint)),
                    )
                    .into_any_element(),
            );
            for (label, bytes) in [
                (label("settings.chats", "Chats", props.locale), usage.chats_bytes),
                (
                    label("settings.storage_downloads", "Downloads", props.locale),
                    usage.downloads_bytes,
                ),
                (
                    label("settings.storage_cached_videos", "Cached videos", props.locale),
                    usage.video_cache_bytes,
                ),
                (label("settings.storage_other", "Other", props.locale), usage.other_bytes),
            ] {
                children.push(value_row(theme, label, format_bytes(bytes)));
            }
            children.push(nav_row(
                props,
                "settings-storage-manage",
                Icon::Database,
                label("settings.manage_storage", "Manage storage", props.locale),
                label(
                    "settings.manage_storage_caption",
                    "Review and delete large items",
                    props.locale,
                )
                .to_string(),
                SettingsAction::OpenPage(SettingsPage::ManageStorage),
                cx,
                on_action,
            ));
        }
        None => {
            children.push(
                empty_state(
                    theme,
                    label(
                        "settings.storage_unavailable",
                        "Storage usage unavailable",
                        props.locale,
                    ),
                    label(
                        "settings.storage_unmeasured",
                        "whatNext has not measured its storage yet.",
                        props.locale,
                    ),
                )
                .into_any_element(),
            );
        }
    }
    if props.storage.is_some() {
        children.push(
            prose(
                theme,
                label("settings.storage_note", "Chats and Other count this account on this device. Downloads and cached videos are shared folders, so they include media saved from other accounts on this device.", props.locale),
            )
            .into_any_element(),
        );
    }
    children.push(
        section_label(
            theme,
            label("settings.media_auto_download", "Media auto-download", props.locale),
        )
        .into_any_element(),
    );
    children.push(
        prose(
            theme,
            label("settings.media_auto_download_note", "Choose when photos, voice messages and video posters download themselves. Documents download when you save them. This device cannot tell Wi-Fi from mobile data, so both allowing choices download.", props.locale),
        )
        .into_any_element(),
    );
    for kind in [MediaKind::Photos, MediaKind::Audio, MediaKind::Videos] {
        let options: Vec<(&'static str, bool, SettingsAction)> = AutoDownload::ALL
            .iter()
            .map(|choice| {
                (
                    label(choice.label_key(), choice.label(), props.locale),
                    state.auto_download(kind) == *choice,
                    SettingsAction::SetAutoDownload { kind, choice: *choice },
                )
            })
            .collect();
        let id_prefix = match kind {
            MediaKind::Photos => "settings-download-photos",
            MediaKind::Audio => "settings-download-audio",
            MediaKind::Videos => "settings-download-videos",
            MediaKind::Documents => "settings-download-documents",
        };
        children.push(segmented(
            props,
            id_prefix,
            label(kind.label_key(), kind.label(), props.locale),
            &options,
            cx,
            on_action,
        ));
    }
    div().flex().flex_col().children(children)
}

// ----------------------------------------------------------------
// Help and feedback
// ----------------------------------------------------------------

/// The Help index, the egui page whole: the identity
/// block (brand disc, wordmark, tagline) over three
/// chevron rows, one per sub-page. The About row
/// carries the version as its value and drills to the
/// About sub-page; it never fires the update check the
/// flat page wired it to.
fn help_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let version = props.version.unwrap_or("").to_string();
    div().flex().flex_col().children(vec![
        div()
            .flex()
            .items_center()
            .gap(px(theme.spacing.s3))
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s4))
            .child(avatar_disc(theme, "W", 44.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing.half))
                    .child(
                        div()
                            .text_size(px(theme.type_scale.heading))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("whatNext"),
                    )
                    .child(
                        div()
                            .text_color(theme.colors.text_secondary.gpui())
                            .text_size(px(theme.type_scale.body2))
                            .child(label(
                                "help_page.tagline",
                                "An unofficial WhatsApp client for desktop, written in Rust.",
                                props.locale,
                            )),
                    ),
            )
            .into_any_element(),
        help_index_row(props, HelpKind::About, version, cx, on_action),
        help_index_row(props, HelpKind::Project, String::new(), cx, on_action),
        help_index_row(props, HelpKind::WhatsApp, String::new(), cx, on_action),
    ])
}

/// One Help index row: title and value stacked, chevron
/// on the shared right edge, no icon seat, the egui
/// nav row.
fn help_index_row<T: 'static>(
    props: &SettingsDeepProps<'_>,
    kind: HelpKind,
    value: String,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    let id = match kind {
        HelpKind::About => "settings-help-about",
        HelpKind::Project => "settings-help-project",
        HelpKind::WhatsApp => "settings-help-whatsapp",
    };
    row(
        props,
        id.into(),
        None,
        label(kind.title_key(), kind.title(), props.locale).to_string(),
        value,
        Trailing::Chevron,
        false,
        SettingsAction::OpenPage(SettingsPage::HelpSub(kind)),
        cx,
        on_action,
    )
}

/// One Help sub-page drilled inside the index.
fn help_sub_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    kind: HelpKind,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    match kind {
        HelpKind::About => help_about_body(props, cx, on_action).into_any_element(),
        HelpKind::Project => help_project_body(props, cx, on_action).into_any_element(),
        HelpKind::WhatsApp => help_whatsapp_body(props, cx, on_action).into_any_element(),
    }
}

/// A static fact whose value wraps whole under its
/// title, the egui built-with and unofficial rows.
fn help_fact_block(theme: Theme, title: &'static str, body: &'static str) -> AnyElement {
    div()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.half))
        .child(div().text_size(px(theme.type_scale.body)).child(title))
        .child(
            div()
                .text_color(theme.colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .child(body),
        )
        .into_any_element()
}

/// The About sub-page: the app facts (version,
/// license, creator, built with, the unofficial
/// note), then the Updates group, so the update dot
/// on the Help root row lands on the status and the
/// action it points at, the egui sub-page.
fn help_about_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let version = props.version.unwrap_or("").to_string();
    div().flex().flex_col().children(vec![
        value_row(
            theme,
            label("about_page.version", "Version", props.locale),
            version,
        ),
        value_row(
            theme,
            label("about_page.license", "License", props.locale),
            "MIT".to_string(),
        ),
        value_row(
            theme,
            label("about_page.created_by", "Created by", props.locale),
            "t3z4".to_string(),
        ),
        help_fact_block(
            theme,
            label("about_page.built_with", "Built with", props.locale),
            label(
                "about_page.built_with_summary",
                "egui and eframe for the interface, whatsapp-rust for the WhatsApp protocol, rusqlite and SQLCipher for the local archive.",
                props.locale,
            ),
        ),
        help_fact_block(
            theme,
            label("about_page.unofficial", "Unofficial client", props.locale),
            label(
                "about_page.unofficial_body",
                "whatNext is an unofficial client. It is not affiliated with, endorsed by, or sponsored by WhatsApp LLC or Meta Platforms, Inc. \"WhatsApp\" is a trademark of its respective owner.",
                props.locale,
            ),
        ),
        section_label(theme, label("about_page.updates", "Updates", props.locale))
            .into_any_element(),
        nav_row(
            props,
            "settings-help-updates",
            Icon::Update,
            label("about_page.check_updates", "Check for updates", props.locale),
            if props.update_available {
                label(
                    "about_page.status_available_generic",
                    "A new version is available.",
                    props.locale,
                )
                .to_string()
            } else {
                String::new()
            },
            SettingsAction::CheckForUpdates,
            cx,
            on_action,
        ),
        switch_row(
            props,
            "settings-help-auto-check",
            label("about_page.auto_check", "Automatic checks", props.locale),
            label(
                "about_page.auto_check_caption",
                "Check for a new version once a day on launch",
                props.locale,
            ),
            SettingToggle::UpdateAutoCheck,
            cx,
            on_action,
        ),
        // The two desktop-behaviour switches, in the egui
        // About page's order. They are this app's own
        // behaviour, not WhatsApp settings, and never
        // only in the tray menu: that menu exists only
        // while the tray setting is on and a host is
        // present, so the switch could never turn itself
        // back on from there. The tray caption departs
        // from the egui wording on purpose: gpui-ce 0.2.2
        // has no window hide API, so closing quits in
        // this build and the caption says so instead of
        // promising a hide to the tray.
        switch_row(
            props,
            "settings-help-autostart",
            label("about_page.autostart", "Start at login", props.locale),
            label(
                "about_page.autostart_caption",
                "Launch whatNext automatically when you log in to this computer",
                props.locale,
            ),
            SettingToggle::Autostart,
            cx,
            on_action,
        ),
        switch_row(
            props,
            "settings-help-tray",
            label("about_page.tray", "Keep whatNext in the system tray", props.locale),
            label(
                "about_page.tray_caption_deep",
                "Show the tray icon with Open and Quit while whatNext runs. Closing the window still quits in this build",
                props.locale,
            ),
            SettingToggle::TrayResidence,
            cx,
            on_action,
        ),
    ])
}

/// The project sub-page: this project's own doors, the
/// repository, its releases, and the bug report under
/// the contact title, the egui rows.
fn help_project_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let repo = core::crash::GITHUB_REPO;
    div().flex().flex_col().children(vec![
        nav_row(
            props,
            "settings-help-repository",
            Icon::Document,
            "GitHub",
            format!("github.com/{repo}"),
            SettingsAction::OpenRepository,
            cx,
            on_action,
        ),
        nav_row(
            props,
            "settings-help-releases",
            Icon::Document,
            label("help_page.releases", "Releases", props.locale),
            format!("github.com/{repo}/releases"),
            SettingsAction::OpenReleases,
            cx,
            on_action,
        ),
        nav_row(
            props,
            "settings-help-report",
            Icon::BugReport,
            label("help_page.contact_us", "Contact us", props.locale),
            label("about_page.report_bug", "Report a bug", props.locale).to_string(),
            SettingsAction::ReportBug,
            cx,
            on_action,
        ),
    ])
}

/// The WhatsApp help sub-page: WhatsApp's own doors,
/// under the note that keeps the two owners apart.
/// No terms row and no contact row stand here; the
/// egui page carries the Help Center and the Privacy
/// Policy only, each with its address as the value.
fn help_whatsapp_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    div().flex().flex_col().children(vec![
        prose(
            theme,
            label(
                "help_page.whatsapp_note",
                "WhatsApp's and Meta's own pages. They cover the WhatsApp service and your WhatsApp account, not this app.",
                props.locale,
            ),
        )
        .into_any_element(),
        nav_row(
            props,
            "settings-help-center",
            "?",
            label("help_page.help_center", "Help Center", props.locale),
            ["faq", "whatsapp", "com"].join("."),
            SettingsAction::OpenHelpCenter,
            cx,
            on_action,
        ),
        nav_row(
            props,
            "settings-help-privacy-policy",
            Icon::Shield,
            label("help_page.privacy_policy", "Privacy Policy", props.locale),
            ["whatsapp", "com/legal/privacy-policy"].join("."),
            SettingsAction::OpenPrivacyPolicy,
            cx,
            on_action,
        ),
    ])
}

// ----------------------------------------------------------------
// Advanced (whatNext)
// ----------------------------------------------------------------

/// The Advanced page in the egui order whole: the intro,
/// Custom theme and App lock at the head, then language,
/// renderer, render scale, frame rate, behavior, media
/// quality and cache size. The renderer row reads GPUI
/// here, this build's one renderer, where the egui page
/// offers its choice.
fn advanced_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let state = props.state;
    let percent = |value: u32| -> &'static str {
        match value {
            50 => "50%",
            75 => "75%",
            90 => "90%",
            100 => "100%",
            110 => "110%",
            125 => "125%",
            150 => "150%",
            200 => "200%",
            400 => "400%",
            _ => "",
        }
    };
    let language: Vec<(&'static str, bool, SettingsAction)> = LanguageChoice::ALL
        .iter()
        .map(|choice| {
            (
                label(choice.label_key(), choice.label(), props.locale),
                state.language == *choice,
                SettingsAction::SetLanguage(*choice),
            )
        })
        .collect();
    let render_scale: Vec<(&'static str, bool, SettingsAction)> = [75, 90, 100, 110, 125, 150]
        .iter()
        .map(|value| {
            (percent(*value), state.render_scale == *value, SettingsAction::SetRenderScale(*value))
        })
        .collect();
    let frame_cap: Vec<(&'static str, bool, SettingsAction)> = [
        (label("advanced_page.frame_cap_unlimited", "Unlimited", props.locale), 0),
        ("30 fps", 30),
        ("60 fps", 60),
        ("120 fps", 120),
    ]
    .iter()
    .map(|(text, value)| (*text, state.frame_cap == *value, SettingsAction::SetFrameCap(*value)))
    .collect();
    let media_quality: Vec<(&'static str, bool, SettingsAction)> = [
        (label("advanced_page.media_low", "Low (512 px)", props.locale), 512),
        (label("advanced_page.media_standard", "Standard (1024 px)", props.locale), 1024),
        (label("advanced_page.media_high", "High (2048 px)", props.locale), 2048),
    ]
    .iter()
    .map(|(text, value)| {
        (*text, state.media_quality_px == *value, SettingsAction::SetMediaQuality(*value))
    })
    .collect();
    let cache: Vec<(&'static str, bool, SettingsAction)> = [50, 100, 200, 400]
        .iter()
        .map(|value| {
            (percent(*value), state.cache_scale == *value, SettingsAction::SetCacheScale(*value))
        })
        .collect();
    div().flex().flex_col().children(vec![
        prose(
            theme,
            label(
                "advanced_page.intro",
                "These settings belong to whatNext itself, not to your WhatsApp account.",
                props.locale,
            ),
        )
        .into_any_element(),
        section_label(theme, label("custom_theme.group", "Custom theme", props.locale))
            .into_any_element(),
        nav_row(
            props,
            "settings-advanced-custom-theme",
            Icon::Contrast,
            label("custom_theme.title", "Custom theme", props.locale),
            label("custom_theme.panel_sub", "Accent, gradient, radius", props.locale).to_string(),
            SettingsAction::OpenPage(SettingsPage::CustomTheme),
            cx,
            on_action,
        ),
        section_label(theme, label("app_lock.group", "App lock", props.locale)).into_any_element(),
        nav_row(
            props,
            "settings-advanced-app-lock",
            Icon::Lock,
            label("app_lock.title", "App lock", props.locale),
            if state.app_lock_enabled {
                label("profile.on", "On", props.locale)
            } else {
                label("profile.off", "Off", props.locale)
            }
            .to_string(),
            SettingsAction::OpenPage(SettingsPage::AppLockSetup),
            cx,
            on_action,
        ),
        segmented(
            props,
            "settings-advanced-language",
            label("advanced_page.language", "App language", props.locale),
            &language,
            cx,
            on_action,
        ),
        value_row(
            theme,
            label("advanced_page.renderer", "Renderer", props.locale),
            label("advanced_page.renderer_gpui", "GPUI", props.locale).to_string(),
        ),
        prose(
            theme,
            label(
                "advanced_page.renderer_note",
                "This build paints with GPUI on the GPU. There is no renderer choice to make here.",
                props.locale,
            ),
        )
        .into_any_element(),
        segmented(
            props,
            "settings-advanced-render-scale",
            label("advanced_page.render_scale", "Render scale", props.locale),
            &render_scale,
            cx,
            on_action,
        ),
        segmented(
            props,
            "settings-advanced-frame-cap",
            label("advanced_page.frame_cap", "Frame rate cap", props.locale),
            &frame_cap,
            cx,
            on_action,
        ),
        section_label(theme, label("advanced_page.behavior", "Behavior", props.locale))
            .into_any_element(),
        switch_row(
            props,
            "settings-advanced-animations",
            label("advanced_page.animations", "Animations", props.locale),
            label(
                "advanced_page.animations_caption",
                "Interface motion and transitions",
                props.locale,
            ),
            SettingToggle::Animations,
            cx,
            on_action,
        ),
        switch_row(
            props,
            "settings-advanced-debug",
            label("advanced_page.debug", "Debug logging", props.locale),
            label(
                "advanced_page.debug_caption",
                "Verbose local logs for bug reports. Applies when whatNext restarts.",
                props.locale,
            ),
            SettingToggle::DebugLogging,
            cx,
            on_action,
        ),
        segmented(
            props,
            "settings-advanced-media-quality",
            label("advanced_page.media_quality", "Media quality", props.locale),
            &media_quality,
            cx,
            on_action,
        ),
        segmented(
            props,
            "settings-advanced-cache",
            label("advanced_page.cache_size", "Cache size", props.locale),
            &cache,
            cx,
            on_action,
        ),
    ])
}

// ----------------------------------------------------------------
// Custom theme (whatNext)
// ----------------------------------------------------------------

/// The open gradient stop's inline editor, in the
/// profile field editor's anatomy: the hex field with a
/// live swatch of the parsed draft, the hint or refusal
/// under it, and the cancel and save pair.
fn gradient_stop_editor<T: 'static>(
    props: &SettingsDeepProps<'_>,
    editor: &GradientEditorState,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let parsed = editor.parsed();
    let shown = if editor.draft.is_empty() { "#RRGGBB".to_owned() } else { editor.draft.clone() };
    let field_label = if editor.from {
        label("custom_theme.gradient_from", "From", props.locale)
    } else {
        label("custom_theme.gradient_to", "To", props.locale)
    };
    register_button_stop(
        "settings-gradient-hex-field",
        field_label.to_string(),
        SettingsAction::EditGradientStop { from: editor.from },
    );
    let field_focused = stop_focused(props, "settings-gradient-hex-field");
    div()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s2))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(
                    div()
                        .size(px(28.0))
                        .flex_none()
                        .rounded(px(theme.radius.micro))
                        .bg(parsed.map_or(theme.colors.bg_tile, Color::opaque).gpui())
                        .border_1()
                        .border_color(theme.colors.border.gpui()),
                )
                .child(
                    a11y::text_input(
                        field_label.to_string(),
                        editor.draft.clone(),
                        "#RRGGBB".to_string(),
                    )
                    .apply(div().id("settings-gradient-hex-field"))
                    .flex_1()
                    .min_w(px(0.0))
                    .px(px(theme.spacing.s3))
                    .py(px(theme.spacing.s2))
                    .rounded(px(theme.radius.micro))
                    .border_1()
                    .border_color(
                        if field_focused { theme.colors.focus_ring } else { theme.colors.accent }
                            .gpui(),
                    )
                    .cursor_pointer()
                    .on_click(cx.listener({
                        let from = editor.from;
                        move |this, _event, _window, cx| {
                            on_action(this, SettingsAction::EditGradientStop { from }, cx);
                        }
                    }))
                    .text_size(px(theme.type_scale.body))
                    .text_color(
                        if editor.draft.is_empty() {
                            theme.colors.text_secondary
                        } else {
                            theme.colors.text_primary
                        }
                        .gpui(),
                    )
                    .child(shown),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(theme.type_scale.caption))
                        .text_color(
                            if editor.error.is_some() {
                                theme.colors.danger
                            } else {
                                theme.colors.text_secondary
                            }
                            .gpui(),
                        )
                        .child(
                            editor
                                .error
                                .map_or(
                                    label(
                                        "custom_theme.hex_hint",
                                        "Type a hex color, for example #7C3AED.",
                                        props.locale,
                                    ),
                                    |(key, fallback)| label(key, fallback, props.locale),
                                )
                                .to_owned(),
                        ),
                )
                .child(profile_icon_button(
                    props,
                    "settings-gradient-cancel",
                    label("common.cancel", "Cancel", props.locale),
                    Icon::X,
                    true,
                    SettingsAction::CancelGradientStop,
                    cx,
                    on_action,
                ))
                .child(profile_icon_button(
                    props,
                    "settings-gradient-save",
                    label("common.save", "Save", props.locale),
                    Icon::Check,
                    parsed.is_some(),
                    SettingsAction::SaveGradientStop,
                    cx,
                    on_action,
                )),
        )
        .into_any_element()
}

fn custom_theme_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let state = props.state;
    let accent = if state.gradient_enabled {
        Color::opaque(state.gradient_from)
    } else {
        state.accent.color(theme)
    };
    let mut children: Vec<AnyElement> = vec![
        switch_row(
            props,
            "settings-custom-enable",
            label("custom_theme.enable", "Use custom theme", props.locale),
            label(
                "custom_theme.enable_sub",
                "Off keeps the exact WhatsApp native colors and corners",
                props.locale,
            ),
            SettingToggle::CustomThemeEnabled,
            cx,
            on_action,
        ),
        section_label(theme, label("custom_theme.preview", "Preview", props.locale))
            .into_any_element(),
        chat_preview(theme, theme.colors.bg_chat, accent, 14.0, props.locale).into_any_element(),
        section_label(theme, label("custom_theme.accent", "Accent", props.locale))
            .into_any_element(),
    ];
    // Accent swatches: five flat choices; picking one clears
    // the gradient, the egui rule.
    let swatches: Vec<AnyElement> = AccentChoice::ALL
        .iter()
        .enumerate()
        .map(|(index, choice)| {
            let choice = *choice;
            let selected = !state.gradient_enabled && state.accent == choice;
            let stop_id = format!("settings-accent-{index}");
            register_button_stop(
                &stop_id,
                label(choice.label_key(), choice.label(), props.locale).to_string(),
                SettingsAction::SetAccent(choice),
            );
            let focused = stop_focused(props, &stop_id);
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(theme.spacing.s1_5))
                .child(
                    a11y::radio(
                        label(choice.label_key(), choice.label(), props.locale).to_string(),
                        selected,
                        index + 1,
                        AccentChoice::ALL.len(),
                    )
                    .apply(div().id(("settings-accent", index)))
                    .size(px(44.0))
                    .rounded_full()
                    .bg(choice.color(theme).gpui())
                    .border_1()
                    .border_color(
                        if focused {
                            theme.colors.focus_ring
                        } else if selected {
                            theme.colors.text_primary
                        } else {
                            theme.colors.border
                        }
                        .gpui(),
                    )
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(theme.colors.on_accent.gpui())
                    .cursor_pointer()
                    .when(selected, |disc| {
                        disc.child(icons::element_resting(
                            Icon::Check,
                            icons::SIZE_ROW,
                            theme.colors.on_accent,
                        ))
                    })
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, SettingsAction::SetAccent(choice), cx);
                    }))
                    .on_key_down(cx.listener(
                        move |this, event: &KeyDownEvent, _window, cx| {
                            if row_key_activates(event.keystroke.key.as_str()) {
                                cx.stop_propagation();
                                on_action(this, SettingsAction::SetAccent(choice), cx);
                            }
                        },
                    )),
                )
                .child(
                    div()
                        .text_color(theme.colors.text_secondary.gpui())
                        .text_size(px(theme.type_scale.caption))
                        .child(label(choice.label_key(), choice.label(), props.locale)),
                )
                .into_any_element()
        })
        .collect();
    children.push(
        div()
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s2))
            .flex()
            .gap(px(theme.spacing.s4))
            .children(swatches)
            .into_any_element(),
    );
    children.push(switch_row(
        props,
        "settings-custom-gradient",
        label("custom_theme.gradient", "Gradient accent", props.locale),
        label(
            "custom_theme.gradient_caption",
            "Blend two colors across accent surfaces",
            props.locale,
        ),
        SettingToggle::GradientEnabled,
        cx,
        on_action,
    ));
    if state.gradient_enabled {
        for (from, hex) in [(true, state.gradient_from), (false, state.gradient_to)] {
            let stop_id = if from { "settings-gradient-from" } else { "settings-gradient-to" };
            let stop_label = if from {
                label("custom_theme.gradient_from", "From", props.locale)
            } else {
                label("custom_theme.gradient_to", "To", props.locale)
            };
            register_button_stop(
                stop_id,
                stop_label.to_string(),
                SettingsAction::EditGradientStop { from },
            );
            let focused = stop_focused(props, stop_id);
            children.push(
                a11y::button(stop_label.to_string())
                    .apply(div().id(stop_id))
                    .min_h(px(ROW_MIN_H))
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s1_5))
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s3))
                    .cursor_pointer()
                    .when(focused, |row| {
                        row.bg(theme.colors.bg_search.gpui())
                            .border_1()
                            .border_color(theme.colors.focus_ring.gpui())
                    })
                    .hover(|style| style.bg(theme.colors.bg_search.gpui()))
                    .child(
                        div()
                            .size(px(28.0))
                            .rounded(px(theme.radius.micro))
                            .bg(Color::opaque(hex).gpui())
                            .border_1()
                            .border_color(theme.colors.border.gpui()),
                    )
                    .child(text_block(
                        theme,
                        if from {
                            label("custom_theme.gradient_from", "From", props.locale)
                        } else {
                            label("custom_theme.gradient_to", "To", props.locale)
                        }
                        .to_string(),
                        format!("#{hex:06X}"),
                    ))
                    .child(chevron(theme))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, SettingsAction::EditGradientStop { from }, cx);
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                        if row_key_activates(event.keystroke.key.as_str()) {
                            cx.stop_propagation();
                            on_action(this, SettingsAction::EditGradientStop { from }, cx);
                        }
                    }))
                    .into_any_element(),
            );
            if let Some(editor) = props.gradient_editor.filter(|editor| editor.from == from) {
                children.push(gradient_stop_editor(props, editor, cx, on_action));
            }
        }
    }
    children.push(
        section_label(theme, label("custom_theme.radius", "Corner radius", props.locale))
            .into_any_element(),
    );
    let presets: Vec<(&'static str, bool, SettingsAction)> = [
        (label("custom_theme.radius_sharp", "Sharp", props.locale), 50),
        (label("custom_theme.radius_native", "Native", props.locale), 100),
        (label("custom_theme.radius_soft", "Soft", props.locale), 150),
        (label("custom_theme.radius_round", "Round", props.locale), 200),
    ]
    .iter()
    .map(|(label, scale_x100)| {
        let selected = (state.radius_slider.value * 100.0).round() as i32 == *scale_x100 as i32;
        (*label, selected, SettingsAction::RadiusPreset(*scale_x100))
    })
    .collect();
    children.push(segmented(
        props,
        "settings-custom-radius-preset",
        label("custom_theme.radius_scale", "Scale", props.locale),
        &presets,
        cx,
        on_action,
    ));
    // The radius slider in the native anatomy, through the
    // shared primitive: a press or drag on the track
    // reports its fraction and settles as RadiusDrag, the
    // step buttons beside it carry registry stops, so the
    // value steps by keyboard too, the egui slider's arrow
    // rule in button form.
    let radius_value = state.radius_slider.value;
    // Built before the step buttons borrow the context
    // again below.
    let radius_slider = slider(
        theme,
        &state.radius_slider,
        WIDTH - 112.0,
        "settings-radius-slider",
        label("custom_theme.radius", "Corner radius", props.locale),
        cx,
        move |this, fraction, cx| {
            let value = RADIUS_MIN + fraction * (RADIUS_MAX - RADIUS_MIN);
            on_action(this, SettingsAction::RadiusDrag((value * 100.0).round() as u32), cx);
        },
    );
    let step_button = |id: &'static str, icon: Icon, steps: i32, stop_label: &'static str| {
        // The label carries the standing value, the egui
        // slider's widget_info value in button form.
        let stop_label = format!("{stop_label}: {radius_value:.2}");
        register_button_stop(id, stop_label.clone(), SettingsAction::RadiusStep(steps));
        let focused = stop_focused(props, id);
        a11y::button(stop_label)
            .apply(div().id(id))
            .size(px(theme.layout.hit_target_min))
            .rounded_full()
            .bg(theme.colors.bg_search.gpui())
            .when(focused, |button| button.border_1().border_color(theme.colors.focus_ring.gpui()))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(icons::element_resting(icon, icons::SIZE_MENU, theme.colors.text_primary))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, SettingsAction::RadiusStep(steps), cx);
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                if row_key_activates(event.keystroke.key.as_str()) {
                    cx.stop_propagation();
                    on_action(this, SettingsAction::RadiusStep(steps), cx);
                }
            }))
            .into_any_element()
    };
    children.push(
        div()
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s2))
            .flex()
            .flex_col()
            .gap(px(theme.spacing.s1))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_size(px(theme.type_scale.body)).child(label(
                        "custom_theme.radius_scale",
                        "Scale",
                        props.locale,
                    )))
                    .child(
                        div()
                            .text_color(theme.colors.text_secondary.gpui())
                            .text_size(px(theme.type_scale.body2))
                            .child(format!("{:.2}", state.radius_slider.value)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s2))
                    .child(step_button(
                        "settings-radius-down",
                        Icon::Minus,
                        -1,
                        label(
                            "custom_theme.radius_decrease",
                            "Decrease corner radius scale",
                            props.locale,
                        ),
                    ))
                    .child(radius_slider)
                    .child(step_button(
                        "settings-radius-up",
                        Icon::Plus,
                        1,
                        label(
                            "custom_theme.radius_increase",
                            "Increase corner radius scale",
                            props.locale,
                        ),
                    )),
            )
            .into_any_element(),
    );
    children.push(divider(theme).into_any_element());
    // The wallpaper row stands here, the egui custom
    // theme home, never under the native Chat panel.
    children.push(nav_row(
        props,
        "settings-custom-wallpaper",
        Icon::Image,
        label("custom_theme.wallpaper", "Wallpaper", props.locale),
        label(state.wallpaper.label_key(), state.wallpaper.label(), props.locale).to_string(),
        SettingsAction::OpenPage(SettingsPage::Wallpaper),
        cx,
        on_action,
    ));
    children.push(nav_row(
        props,
        "settings-custom-reset",
        Icon::Update,
        label("custom_theme.reset", "Reset to native", props.locale),
        label(
            "custom_theme.reset_caption",
            "Exact WhatsApp native colors and corners",
            props.locale,
        )
        .to_string(),
        SettingsAction::ResetCustomTheme,
        cx,
        on_action,
    ));
    div().flex().flex_col().children(children)
}

// ----------------------------------------------------------------
// App lock setup (whatNext)
// ----------------------------------------------------------------

fn app_lock_body<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> Div {
    let theme = props.theme;
    let state = props.state;
    if state.app_lock_stage == AppLockStage::Idle {
        let mut children: Vec<AnyElement> = vec![
            switch_row(
                props,
                "settings-app-lock-enable",
                label("app_lock.title", "App lock", props.locale),
                label("app_lock.caption", "Ask for the local lock code when whatNext starts. The code gates this window on this device only; it does not encrypt your chats.", props.locale),
                SettingToggle::AppLockEnabled,
                cx,
                on_action,
            ),
            prose(theme, label("app_lock.forgot", "Forgot it? Log out from your phone's linked devices to remove it.", props.locale))
                .into_any_element(),
        ];
        if state.app_lock_enabled {
            children.push(divider(theme).into_any_element());
            children.push(nav_row(
                props,
                "settings-app-lock-now",
                Icon::Lock,
                label("app_lock.lock_now", "Lock whatNext", props.locale),
                label("app_lock.lock_now_sub", "Show the lock screen now", props.locale)
                    .to_string(),
                SettingsAction::LockNow,
                cx,
                on_action,
            ));
            children.push(nav_row(
                props,
                "settings-app-lock-change",
                Icon::Edit,
                label("app_lock.change_title", "Change lock code", props.locale),
                String::new(),
                SettingsAction::ChangeAppLockCode,
                cx,
                on_action,
            ));
        }
        return div().flex().flex_col().children(children);
    }
    // Setup prompt: the rotary dial (the digits
    // themselves never reach this module's state, only
    // their count) or the masked password field, the
    // reserved error line, then Continue. The caller
    // holds the entry and settles every stage.
    let stage = state.app_lock_stage;
    let prompt = if state.pin_use_password {
        match stage {
            AppLockStage::Create => {
                label("app_lock.create_password", "Choose a password", props.locale)
            }
            AppLockStage::Confirm => label(
                "app_lock.confirm_password",
                "Enter the password again to confirm",
                props.locale,
            ),
            AppLockStage::VerifyCurrent => {
                label("app_lock.current_password", "Enter your current password", props.locale)
            }
            _ => label("app_lock.enter_password_prompt", "Enter your password", props.locale),
        }
    } else {
        match stage {
            AppLockStage::Create => {
                label("app_lock.create_pin", "Choose a PIN of at least 4 digits", props.locale)
            }
            AppLockStage::Confirm => {
                label("app_lock.confirm_pin", "Enter the PIN again to confirm", props.locale)
            }
            AppLockStage::VerifyCurrent => {
                label("app_lock.current_pin", "Enter your current PIN", props.locale)
            }
            _ => label("app_lock.enter_pin_prompt", "Enter your PIN", props.locale),
        }
    };
    let error_line = state
        .app_lock_error
        .map_or("", |error| label(error.message_key(), error.message(), props.locale));
    let mut column = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s2))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s5))
        .child(div().text_size(px(theme.type_scale.dialog_title)).child(label(
            stage.title_key(),
            stage.title(),
            props.locale,
        )))
        .child(
            div()
                .text_color(theme.colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.body2))
                .child(prompt),
        )
        .child(
            div()
                .h(px(18.0))
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme.colors.danger.gpui())
                .text_size(px(theme.type_scale.caption))
                .child(error_line),
        );
    // One adapter from the dial's actions to this page's:
    // digits, delete and clear report; the rest of the
    // dial vocabulary has no setup meaning.
    let dial_action = move |this: &mut T, action: LockAction, cx: &mut Context<T>| {
        let mapped = match action {
            LockAction::Digit(digit) => Some(SettingsAction::PinDigit(digit)),
            LockAction::Delete => Some(SettingsAction::PinDelete),
            LockAction::Clear => Some(SettingsAction::PinClear),
            LockAction::ToggleReveal => Some(SettingsAction::TogglePinReveal),
            LockAction::Submit | LockAction::TogglePassword | LockAction::Cancel => None,
        };
        if let Some(mapped) = mapped {
            on_action(this, mapped, cx);
        }
    };
    if !state.pin_use_password {
        // The dial keys register in painted order, the
        // egui dial's focusable buttons; typed digits
        // keep working beside the registry walk.
        for digit in [1_u8, 2, 3, 4, 5, 6, 7, 8, 9, 0] {
            register_button_stop(
                &format!("settings-app-lock-digit-{digit}"),
                i18n::tf("app_lock.digit", props.locale, &[("digit", &digit.to_string())]),
                SettingsAction::PinDigit(digit),
            );
        }
        register_button_stop(
            "settings-app-lock-clear",
            label("app_lock.clear", "Clear", props.locale).to_string(),
            SettingsAction::PinClear,
        );
        register_button_stop(
            "settings-app-lock-delete",
            label("app_lock.delete_digit", "Delete digit", props.locale).to_string(),
            SettingsAction::PinDelete,
        );
    }
    if state.pin_use_password {
        column = column
            .child(
                div()
                    .size(px(52.0))
                    .rounded_full()
                    .bg(theme.colors.chip_active.gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icons::element_resting(
                        Icon::Lock,
                        icons::SIZE_LARGE,
                        theme.colors.accent,
                    )),
            )
            .child(password_setup_field(props, cx, on_action));
    } else {
        column = column.child(app_lock::render_dial(
            theme,
            state.pin_len,
            280.0,
            props.locale,
            props.focused_stop,
            cx,
            dial_action,
        ));
    }
    let ready = state.pin_len >= PIN_MIN_DIGITS;
    let continue_label = if stage == AppLockStage::Disable {
        label("app_lock.disable", "Turn off", props.locale)
    } else {
        label("app_lock.continue", "Continue", props.locale)
    };
    if ready {
        register_button_stop(
            "settings-app-lock-continue",
            continue_label.to_string(),
            SettingsAction::PinContinue,
        );
    }
    let continue_focused = ready && stop_focused(props, "settings-app-lock-continue");
    let mut children: Vec<AnyElement> = vec![column.into_any_element()];
    children.push(
        div()
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s3))
            .flex()
            .flex_col()
            .gap(px(theme.spacing.s2))
            .child(
                a11y::button(continue_label.to_string())
                    .apply(div().id("settings-app-lock-continue"))
                    .h(px(44.0))
                    .rounded(px(theme.radius.button_medium))
                    .when(continue_focused, |button| {
                        button.border_1().border_color(theme.colors.focus_ring.gpui())
                    })
                    .bg(if ready { theme.colors.accent } else { theme.colors.bg_search }.gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(
                        if ready { theme.colors.on_accent } else { theme.colors.text_faint }.gpui(),
                    )
                    .text_size(px(theme.type_scale.body))
                    .when(ready, |button| button.cursor_pointer())
                    .child(continue_label)
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, SettingsAction::PinContinue, cx);
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                        if row_key_activates(event.keystroke.key.as_str()) {
                            cx.stop_propagation();
                            on_action(this, SettingsAction::PinContinue, cx);
                        }
                    })),
            )
            .into_any_element(),
    );
    children.push(nav_row(
        props,
        "settings-app-lock-password-toggle",
        Icon::Keyboard,
        if state.pin_use_password {
            label("app_lock.use_pin", "Use PIN instead", props.locale)
        } else {
            label("app_lock.use_password", "Use password instead", props.locale)
        },
        String::new(),
        SettingsAction::TogglePinPassword,
        cx,
        on_action,
    ));
    children.push(nav_row(
        props,
        "settings-app-lock-cancel",
        Icon::X,
        label("common.cancel", "Cancel", props.locale),
        String::new(),
        SettingsAction::CancelAppLockSetup,
        cx,
        on_action,
    ));
    div().flex().flex_col().children(children)
}

/// The setup password field: the caller's masked entry
/// and the show/hide control. Typing reaches the shell's
/// key handler; this paints only what the props carry.
fn password_setup_field<T: 'static>(
    props: &SettingsDeepProps<'_>,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let colors = theme.colors;
    let reveal_label = if props.state.pin_reveal {
        label("updates.hide", "Hide", props.locale)
    } else {
        label("updates.show", "Show", props.locale)
    };
    register_button_stop(
        "settings-app-lock-password",
        label("app_lock.password", "Password", props.locale).to_string(),
        SettingsAction::FocusPinPassword,
    );
    register_button_stop(
        "settings-app-lock-reveal",
        reveal_label.to_string(),
        SettingsAction::TogglePinReveal,
    );
    let field_focused = stop_focused(props, "settings-app-lock-password");
    let reveal_focused = stop_focused(props, "settings-app-lock-reveal");
    a11y::text_input(
        label("app_lock.password", "Password", props.locale).to_string(),
        props.pin_masked.to_string(),
        label("app_lock.password", "Password", props.locale).to_string(),
    )
    .apply(div().id("settings-app-lock-password"))
    .w(px(312.0))
    .h(px(44.0))
    .rounded(px(theme.radius.button_medium))
    .bg(colors.bg_search.gpui())
    .border_1()
    .border_color(if field_focused { colors.focus_ring } else { colors.border }.gpui())
    .cursor_pointer()
    .on_click(cx.listener(move |this, _event, _window, cx| {
        on_action(this, SettingsAction::FocusPinPassword, cx);
    }))
    .flex()
    .items_center()
    .px(px(theme.spacing.s4))
    .gap(px(theme.spacing.s2))
    .child(
        div()
            .flex_1()
            .min_w(px(0.0))
            .overflow_hidden()
            .text_color(colors.text_primary.gpui())
            .text_size(px(theme.type_scale.body))
            .child(if props.pin_masked.is_empty() {
                label("app_lock.password", "Password", props.locale).to_owned()
            } else {
                props.pin_masked.to_owned()
            }),
    )
    .child(
        a11y::button(reveal_label.to_string())
            .apply(div().id("settings-app-lock-reveal"))
            .px(px(theme.spacing.s2))
            .py(px(theme.spacing.s1))
            .rounded(px(theme.radius.small))
            .when(reveal_focused, |button| button.border_1().border_color(colors.focus_ring.gpui()))
            .text_color(colors.accent.gpui())
            .text_size(px(theme.type_scale.body2))
            .cursor_pointer()
            .hover(|style| style.bg(colors.bg_panel_alt.gpui()))
            .child(reveal_label)
            .on_click(cx.listener(move |this, _event, _window, cx| {
                cx.stop_propagation();
                on_action(this, SettingsAction::TogglePinReveal, cx);
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                if row_key_activates(event.keystroke.key.as_str()) {
                    cx.stop_propagation();
                    on_action(this, SettingsAction::TogglePinReveal, cx);
                }
            })),
    )
    .into_any_element()
}

/// Parse the personal dictionary editor's text the
/// egui way: comma or whitespace separated, sorted
/// and deduplicated.
#[must_use]
pub fn parse_spell_personal(text: &str) -> Vec<String> {
    let mut words: Vec<String> = text
        .split(|c: char| c == ',' || c.is_whitespace())
        .map(|word| word.trim().to_owned())
        .filter(|word| !word.is_empty())
        .collect();
    words.sort();
    words.dedup();
    words
}

/// The accessibility node one settings row paints:
/// a switch row is a switch with its toggled state,
/// a radio row a radio with its checked state, any
/// other row a button; the subtitle rides as the
/// description, never spelled into the label.
fn row_a11y(title: &str, subtitle: &str, trailing: &Trailing) -> a11y::A11y {
    let node = match trailing {
        Trailing::Switch(on) => a11y::switch(title.to_owned(), *on),
        Trailing::Radio(selected) => {
            let mut node = a11y::A11y::new(Role::RadioButton, title.to_owned());
            node.toggled = Some(a11y::TriState::from_bool(*selected));
            node
        }
        Trailing::Chevron | Trailing::None => a11y::button(title.to_owned()),
    };
    if subtitle.is_empty() || subtitle == title {
        node
    } else {
        node.with_description(subtitle.to_owned())
    }
}

/// Whether a key activates a settings row or segment:
/// Enter and Space, the native control keys. Tab
/// stays the shell's focus walk.
fn row_key_activates(key: &str) -> bool {
    matches!(key, "enter" | "space")
}

/// The segment an arrow key moves to from `index` in
/// a group of `count`, wrapping at both ends; `None`
/// for any other key.
fn segment_arrow_target(key: &str, index: usize, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    match key {
        "right" | "down" => Some((index + 1) % count),
        "left" | "up" => Some((index + count - 1) % count),
        _ => None,
    }
}

// ----------------------------------------------------------------
// Row grammar
// ----------------------------------------------------------------

/// Element id for a row: singletons carry a stable name,
/// repeated rows an index suffix, so ids stay unique per page.
#[derive(Debug, Clone, Copy)]
enum RowId {
    Named(&'static str),
    Indexed(&'static str, usize),
}

impl RowId {
    /// The registry stop id for this row.
    fn key(self) -> String {
        match self {
            Self::Named(name) => name.to_owned(),
            Self::Indexed(name, index) => format!("{name}-{index}"),
        }
    }
}

impl From<&'static str> for RowId {
    fn from(id: &'static str) -> Self {
        Self::Named(id)
    }
}

impl From<(&'static str, usize)> for RowId {
    fn from((id, index): (&'static str, usize)) -> Self {
        Self::Indexed(id, index)
    }
}

/// What rides a row's right edge.
enum Trailing {
    Chevron,
    Switch(bool),
    Radio(bool),
    None,
}

/// What marks a row's icon seat: a vector icon from the
/// facade, or the one letter mark the subset cannot paint
/// (font size, module note).
#[derive(Clone, Copy)]
enum RowMark {
    Vector(Icon),
    Letter(&'static str),
}

impl From<Icon> for RowMark {
    fn from(icon: Icon) -> Self {
        Self::Vector(icon)
    }
}

impl From<&'static str> for RowMark {
    fn from(letter: &'static str) -> Self {
        Self::Letter(letter)
    }
}

/// One settings row: optional icon, title and subtitle
/// stacked, trailing control, whole row the click target with
/// the native hover wash. Flat on the page, no card fill, the
/// reference presentation the egui shell settled.
#[allow(clippy::too_many_arguments)]
fn row<T: 'static>(
    props: &SettingsDeepProps<'_>,
    id: RowId,
    mark: Option<RowMark>,
    title: String,
    subtitle: String,
    trailing: Trailing,
    danger: bool,
    action: SettingsAction,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let node = row_a11y(&title, &subtitle, &trailing);
    register_focus_stop(SettingsFocusStop {
        id: id.key(),
        label: title.clone(),
        action,
        segment: None,
    });
    let focused = props.focused_stop == Some(id.key().as_str());
    let ink = if danger { theme.colors.danger } else { theme.colors.text_primary };
    let mut el = div()
        .min_h(px(ROW_MIN_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s1_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .when(focused, |el| {
            el.bg(theme.colors.bg_search.gpui())
                .border_1()
                .border_color(theme.colors.focus_ring.gpui())
        })
        .hover(|style| style.bg(theme.colors.bg_search.gpui()));
    if let Some(mark) = mark {
        el = el.child(icon_seat(theme, mark));
    }
    el = el.child(
        div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(theme.spacing.half))
            .child(
                div()
                    .text_color(ink.gpui())
                    .text_size(px(theme.type_scale.body))
                    .line_height(px(theme.type_scale.leading_body))
                    .child(title),
            )
            .when(!subtitle.is_empty(), |block| {
                block.child(
                    div()
                        .text_color(theme.colors.text_secondary.gpui())
                        .text_size(px(theme.type_scale.body2))
                        .line_height(px(theme.type_scale.leading_body2))
                        .child(subtitle),
                )
            }),
    );
    el = match trailing {
        Trailing::Chevron => el.child(chevron(theme)),
        Trailing::Switch(on) => el.child(switch(theme, on)),
        Trailing::Radio(selected) => el.child(radio(theme, selected)),
        Trailing::None => el,
    };
    let el = match id {
        RowId::Named(name) => el.id(name),
        RowId::Indexed(name, index) => el.id((name, index)),
    };
    node.apply(el)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action, cx);
        }))
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
            if row_key_activates(event.keystroke.key.as_str()) {
                cx.stop_propagation();
                on_action(this, action, cx);
            }
        }))
        .into_any_element()
}

/// Chevron row onto a sub-page or caller surface, current
/// value stacked under the title, the native nav grammar.
#[allow(clippy::too_many_arguments)]
fn nav_row<T: 'static>(
    props: &SettingsDeepProps<'_>,
    id: &'static str,
    mark: impl Into<RowMark>,
    title: &'static str,
    value: String,
    action: SettingsAction,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    row(
        props,
        id.into(),
        Some(mark.into()),
        title.to_string(),
        value,
        Trailing::Chevron,
        false,
        action,
        cx,
        on_action,
    )
}

/// Switch row: the whole row toggles, the switch rides the
/// shared right edge.
#[allow(clippy::too_many_arguments)]
fn switch_row<T: 'static>(
    props: &SettingsDeepProps<'_>,
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    toggle: SettingToggle,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    row(
        props,
        id.into(),
        None,
        title.to_string(),
        subtitle.to_string(),
        Trailing::Switch(props.state.toggle_value(toggle)),
        false,
        SettingsAction::Toggle(toggle),
        cx,
        on_action,
    )
}

/// Radio picker row: ring at the right edge, accent-filled
/// when standing.
#[allow(clippy::too_many_arguments)]
fn radio_row<T: 'static>(
    props: &SettingsDeepProps<'_>,
    id: (&'static str, usize),
    label: &'static str,
    subtitle: String,
    selected: bool,
    action: SettingsAction,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    row(
        props,
        id.into(),
        None,
        label.to_string(),
        subtitle,
        Trailing::Radio(selected),
        false,
        action,
        cx,
        on_action,
    )
}

/// Destructive tail row in danger ink, no trailing control.
fn danger_row<T: 'static>(
    props: &SettingsDeepProps<'_>,
    id: &'static str,
    title: &'static str,
    action: SettingsAction,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    row(
        props,
        id.into(),
        None,
        title.to_string(),
        String::new(),
        Trailing::None,
        true,
        action,
        cx,
        on_action,
    )
}

/// Person row (blocked, locked, storage): avatar
/// disc, name and subtitle, one quiet action label
/// at the right edge. A button like every other
/// settings row: role, registry stop, focus ring,
/// Enter and Space activation.
#[allow(clippy::too_many_arguments)]
fn person_row<T: 'static>(
    props: &SettingsDeepProps<'_>,
    id: (&'static str, usize),
    person: &PersonRow<'_>,
    action_label: &'static str,
    action: SettingsAction,
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let key = RowId::Indexed(id.0, id.1).key();
    register_focus_stop(SettingsFocusStop {
        id: key.clone(),
        label: format!("{}: {}", person.name, action_label),
        action,
        segment: None,
    });
    let focused = props.focused_stop == Some(key.as_str());
    let mut node = a11y::button(format!("{}: {}", person.name, action_label));
    if !person.subtitle.is_empty() {
        node = node.with_description(person.subtitle.to_owned());
    }
    node.apply(
        div()
            .id(id)
            .min_h(px(ROW_MIN_H))
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s1_5))
            .flex()
            .items_center()
            .gap(px(theme.spacing.s3))
            .cursor_pointer()
            .when(focused, |el| {
                el.bg(theme.colors.bg_search.gpui())
                    .border_1()
                    .border_color(theme.colors.focus_ring.gpui())
            })
            .hover(|style| style.bg(theme.colors.bg_search.gpui()))
            .child(crate::avatar::element(
                theme,
                person.name,
                crate::avatar::AvatarKind::Person,
                None,
                40.0,
            ))
            .child(text_block(theme, person.name.to_string(), person.subtitle.to_string()))
            .child(
                div()
                    .text_color(theme.colors.accent.gpui())
                    .text_size(px(theme.type_scale.body2))
                    .child(action_label),
            ),
    )
    .on_click(cx.listener(move |this, _event, _window, cx| {
        on_action(this, action, cx);
    }))
    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
        if row_key_activates(event.keystroke.key.as_str()) {
            cx.stop_propagation();
            on_action(this, action, cx);
        }
    }))
    .into_any_element()
}

/// A choice group: label with the standing value read out at
/// its right edge, then one segmented track (recessed rail,
/// selected seat in the chip tone), the Advanced page's own
/// whatNext craft, reused for auto-download rows.
fn segmented<T: 'static>(
    props: &SettingsDeepProps<'_>,
    id_prefix: &'static str,
    label: &'static str,
    options: &[(&'static str, bool, SettingsAction)],
    cx: &mut Context<T>,
    on_action: SettingsHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let current =
        options.iter().find(|(_, selected, _)| *selected).map(|(label, _, _)| *label).unwrap_or("");
    let group_label = label;
    let actions: Vec<SettingsAction> = options.iter().map(|(_, _, action)| *action).collect();
    let count = options.len();
    let selected_index = options.iter().position(|(_, selected, _)| *selected).unwrap_or(0);
    // One registry stop for the whole radio group;
    // the arrows move selection from there.
    register_focus_stop(SettingsFocusStop {
        id: id_prefix.to_owned(),
        label: group_label.to_owned(),
        action: actions.get(selected_index).copied().unwrap_or(SettingsAction::Back),
        segment: Some(SegmentFocus { actions: actions.clone(), selected: selected_index }),
    });
    let group_focused = props.focused_stop == Some(id_prefix);
    let segments: Vec<AnyElement> = options
        .iter()
        .enumerate()
        .map(|(index, (label, selected, action))| {
            let selected = *selected;
            let action = *action;
            let actions = actions.clone();
            let node = a11y::radio(format!("{group_label}: {label}"), selected, index + 1, count);
            node.apply(
                div()
                    .id((id_prefix, index))
                    .flex_1()
                    .h(px(32.0))
                    .rounded(px(theme.radius.micro))
                    .when(selected, |segment| segment.bg(theme.colors.chip_active.gpui()))
                    .when(selected && group_focused, |segment| {
                        segment.border_1().border_color(theme.colors.focus_ring.gpui())
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(theme.spacing.s1))
                    .overflow_hidden()
                    .text_color(
                        if selected { theme.colors.accent } else { theme.colors.text_secondary }
                            .gpui(),
                    )
                    .text_size(px(theme.type_scale.caption))
                    .cursor_pointer()
                    .child(div().overflow_hidden().truncate().child(*label)),
            )
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, action, cx);
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
                let key = event.keystroke.key.as_str();
                if row_key_activates(key) {
                    cx.stop_propagation();
                    on_action(this, action, cx);
                } else if let Some(target) = segment_arrow_target(key, index, count) {
                    cx.stop_propagation();
                    on_action(this, actions[target], cx);
                }
            }))
            .into_any_element()
        })
        .collect();
    div()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s2))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_size(px(theme.type_scale.body)).child(label))
                .child(
                    div()
                        .text_color(theme.colors.text_secondary.gpui())
                        .text_size(px(theme.type_scale.body2))
                        .child(current),
                ),
        )
        .child(
            div()
                .rounded(px(theme.radius.small))
                .bg(theme.colors.bg_search.gpui())
                .p(px(theme.spacing.half))
                .flex()
                .gap(px(theme.spacing.half))
                .children(segments),
        )
        .into_any_element()
}

/// Read-only label and value line (storage buckets).
fn value_row(theme: Theme, label: &'static str, value: String) -> AnyElement {
    div()
        .min_h(px(44.0))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .justify_between()
        .child(div().text_size(px(theme.type_scale.body)).child(label))
        .child(
            div()
                .text_color(theme.colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.body2))
                .child(value),
        )
        .into_any_element()
}

/// Section header above a group: semibold at the body2 step
/// in the secondary tone, the native settings section line.
fn section_label(theme: Theme, label: &'static str) -> Div {
    div()
        .px(px(theme.spacing.s4))
        .pt(px(theme.spacing.s5))
        .pb(px(theme.spacing.s2))
        .text_color(theme.colors.text_secondary.gpui())
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
}

/// Body prose at the page inset, secondary ink.
/// The native checkbox: a 20 pt rounded square, accent
/// filled with the check glyph while standing.
fn checkbox(theme: Theme, checked: bool) -> Div {
    let colors = theme.colors;
    let mut cell =
        div().flex_none().size(px(20.0)).rounded(px(4.0)).flex().items_center().justify_center();
    if checked {
        cell = cell.bg(colors.accent.gpui()).child(icons::element(
            Icon::Check,
            icons::SIZE_BADGE,
            colors.on_accent,
            true,
        ));
    } else {
        cell = cell.border_2().border_color(colors.text_faint.gpui());
    }
    cell
}

fn prose(theme: Theme, text: &str) -> Div {
    div()
        .w_full()
        .min_w(px(0.0))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2))
        .text_color(theme.colors.text_secondary.gpui())
        .text_size(px(theme.type_scale.body2))
        .line_height(px(theme.type_scale.leading_body2))
        .child(text.to_string())
}

/// Hairline at the page inset between row groups.
fn divider(theme: Theme) -> Div {
    div()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2))
        .child(div().h(px(1.0)).w_full().bg(theme.colors.border.gpui()))
}

/// Empty state: title and caption centred, native wording
/// supplied by the page.
fn empty_state(theme: Theme, title: &'static str, caption: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s2))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s6))
        .child(
            div()
                .text_color(theme.colors.text_primary.gpui())
                .text_size(px(theme.type_scale.body))
                .child(title),
        )
        .when(!caption.is_empty(), |block| {
            block.child(
                div()
                    .text_color(theme.colors.text_secondary.gpui())
                    .text_size(px(theme.type_scale.body2))
                    .child(caption),
            )
        })
}

/// Title over subtitle, the two-line row rhythm.
fn text_block(theme: Theme, title: String, subtitle: String) -> Div {
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.half))
        .child(
            div()
                .text_size(px(theme.type_scale.body))
                .line_height(px(theme.type_scale.leading_body))
                .overflow_hidden()
                .truncate()
                .child(title),
        )
        .when(!subtitle.is_empty(), |block| {
            block.child(
                div()
                    .text_color(theme.colors.text_secondary.gpui())
                    .text_size(px(theme.type_scale.body2))
                    .line_height(px(theme.type_scale.leading_body2))
                    .overflow_hidden()
                    .truncate()
                    .child(subtitle),
            )
        })
}

/// Icon seat on the shared axis, secondary ink: the vector
/// icon at menu size, or the letter mark at body size.
fn icon_seat(theme: Theme, mark: RowMark) -> Div {
    let seat = div().w(px(24.0)).flex_none().flex().justify_center();
    match mark {
        RowMark::Vector(icon) => {
            seat.child(icons::element_resting(icon, icons::SIZE_MENU, theme.colors.text_secondary))
        }
        RowMark::Letter(letter) => seat
            .text_color(theme.colors.text_secondary.gpui())
            .text_size(px(theme.type_scale.body))
            .child(letter),
    }
}

/// Initial avatar disc on the search rung.
fn avatar_disc(theme: Theme, initial: &str, size: f32) -> Div {
    div()
        .size(px(size))
        .rounded_full()
        .bg(theme.colors.bg_search.gpui())
        .flex()
        .items_center()
        .justify_center()
        .text_color(theme.colors.text_secondary.gpui())
        .text_size(px(size * 0.4))
        .child(initial.to_string())
}

fn chevron(theme: Theme) -> Div {
    div().flex_none().child(icons::element_resting(
        Icon::ChevronRight,
        icons::SIZE_MENU,
        theme.colors.text_faint,
    ))
}

/// The native switch: a 46 by 26 capsule, accent track
/// when on and the tone-step track when off, the 20 pt
/// thumb inset 3 pt riding the active end (ui-kit
/// `switch_paint`).
fn switch(theme: Theme, on: bool) -> Div {
    div()
        .flex_none()
        .w(px(theme.layout.switch_w))
        .h(px(theme.layout.switch_h))
        .rounded_full()
        .px(px(3.0))
        .flex()
        .items_center()
        .when(on, |track| track.justify_end())
        .bg(if on { theme.colors.accent } else { theme.switch_off_track() }.gpui())
        .child(
            div().size(px(theme.layout.switch_thumb)).rounded_full().bg(if on {
                theme.colors.on_accent
            } else {
                theme.switch_off_thumb()
            }
            .gpui()),
        )
}

/// The native radio: a 20 pt ring with a 2 pt stroke and
/// a 10 pt accent centre when standing, never a filled
/// disc with a pale dot.
fn radio(theme: Theme, selected: bool) -> Div {
    div()
        .flex_none()
        .size(px(theme.layout.radio))
        .rounded_full()
        .border_2()
        .border_color(if selected { theme.colors.accent } else { theme.colors.text_faint }.gpui())
        .flex()
        .items_center()
        .justify_center()
        .when(selected, |ring| {
            ring.child(
                div()
                    .size(px(theme.layout.radio_dot))
                    .rounded_full()
                    .bg(theme.colors.accent.gpui()),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Scheme;

    #[test]
    fn pages_drill_and_whatnext_stays_separate() {
        assert_eq!(SettingsPage::Root.parent(), None);
        assert_eq!(
            SettingsPage::PrivacyAudience(AudienceKind::Status).parent(),
            Some(SettingsPage::Privacy)
        );
        assert_eq!(SettingsPage::Wallpaper.parent(), Some(SettingsPage::CustomTheme));
        assert_eq!(SettingsPage::Account.parent(), Some(SettingsPage::Privacy));
        assert_eq!(SettingsPage::Storage.parent(), Some(SettingsPage::Chats));
        assert_eq!(SettingsPage::CustomTheme.parent(), Some(SettingsPage::Advanced));
        assert_eq!(SettingsPage::AppLockSetup.parent(), Some(SettingsPage::Advanced));
        for page in [SettingsPage::Advanced, SettingsPage::CustomTheme, SettingsPage::AppLockSetup]
        {
            assert!(page.is_whatnext(), "{page:?} is a whatNext page");
        }
        for page in [SettingsPage::Account, SettingsPage::Privacy, SettingsPage::Chats] {
            assert!(!page.is_whatnext(), "{page:?} is a WhatsApp page");
        }
        // The root rows stand in the egui panel order
        // whole, one flat list: no Account, Storage,
        // Custom theme or App lock row, and Advanced
        // between Keyboard shortcuts and Help. Profile
        // and Keyboard shortcuts open their surfaces
        // directly, the egui rows with no page behind
        // them; no shortcuts page stands to drill into.
        let root_actions: Vec<SettingsAction> =
            ROOT_ROWS.iter().map(|entry| entry.action).collect();
        assert_eq!(
            root_actions,
            [
                SettingsAction::EditProfile,
                SettingsAction::OpenPage(SettingsPage::Privacy),
                SettingsAction::OpenPage(SettingsPage::Chats),
                SettingsAction::OpenPage(SettingsPage::Notifications),
                SettingsAction::OpenShortcutsDialog,
                SettingsAction::OpenPage(SettingsPage::Advanced),
                SettingsAction::OpenPage(SettingsPage::Help),
            ]
        );
        // The dialog ask settles nothing here: the
        // caller owns the modal, and the standing page
        // never moves behind it.
        let mut state = SettingsDeepState::default();
        assert!(!state.apply(SettingsAction::OpenShortcutsDialog));
        assert_eq!(state.page, SettingsPage::Root);
    }

    #[test]
    fn profile_editor_validates_name_and_about_counter() {
        assert_eq!(SettingsPage::Profile.parent(), Some(SettingsPage::Root));
        assert_eq!(SettingsPage::Profile.title(), "Profile");
        let mut editor = ProfileEditorState::default();
        editor.seed("Rifan", "Hey there");
        assert_eq!(editor.validation_error(ProfileField::Name), None);
        assert_eq!(editor.validation_error(ProfileField::About), None);
        editor.name = "   ".to_owned();
        assert_eq!(
            editor.validation_error(ProfileField::Name),
            Some(("profile.my_name_empty", "Your name cannot be empty."))
        );
        editor.about = "x".repeat(ABOUT_MAX_CHARS);
        assert_eq!(editor.validation_error(ProfileField::About), None);
        editor.about.push('x');
        assert_eq!(
            editor.validation_error(ProfileField::About),
            Some(("profile.my_about_too_long", "About is limited to 50 characters."))
        );
        // An empty About is a clear, never a refusal.
        editor.about.clear();
        assert_eq!(editor.validation_error(ProfileField::About), None);
    }

    #[test]
    fn about_dialog_seeds_and_duration_line_reads_the_native_form() {
        let mut editor = ProfileEditorState::default();
        editor.seed("Rifan", "Hey there");
        editor.seed_about("\u{1f525}", Some(3_600));
        editor.open_about_dialog();
        let dialog = editor.about_dialog.as_ref().unwrap();
        assert_eq!(dialog.emoji, "\u{1f525}");
        assert_eq!(dialog.expiry_secs, Some(3_600));
        assert!(!dialog.emoji_open && !dialog.duration_open);
        assert_eq!(ABOUT_DURATIONS.len(), 6);
        assert_eq!(ABOUT_DURATIONS[5], (None, "profile.my_about_duration", "Until I change it"));
        assert_eq!(ABOUT_PRESETS.len(), 5);
        // No expiry reads the native standing line; an
        // hour from a Thursday noon reads its until form.
        assert_eq!(about_duration_line(None, 0, Locale::En), "Until I change it");
        let thursday_noon = 12 * 60;
        assert_eq!(
            about_duration_line(Some(3_600), thursday_noon, Locale::En),
            "Until Thursday at 13:00"
        );
        assert_eq!(
            about_duration_line(Some(86_400), thursday_noon, Locale::En),
            "Until Friday at 12:00"
        );
        assert_eq!(about_duration_line(None, 0, Locale::Id), "Sampai saya ubah");
    }

    #[test]
    fn at_page_moves_only_the_page() {
        // The door entry points paint a named page from the
        // standing values: the page moves, nothing else does,
        // and the caller's own state keeps standing where it
        // was.
        let state = SettingsDeepState {
            theme_choice: ThemeChoice::Dark,
            app_lock_enabled: true,
            app_lock_stage: AppLockStage::Create,
            pin_len: 3,
            ..SettingsDeepState::default()
        };
        for page in [SettingsPage::Chats, SettingsPage::CustomTheme, SettingsPage::AppLockSetup] {
            let moved = state.at_page(page);
            assert_eq!(moved.page, page);
            assert_eq!(moved.theme_choice, ThemeChoice::Dark);
            assert!(moved.app_lock_enabled);
            assert_eq!(moved.app_lock_stage, AppLockStage::Create);
            assert_eq!(moved.pin_len, 3);
        }
        assert_eq!(state.page, SettingsPage::Root, "the standing state never moved");
    }

    #[test]
    fn audience_options_follow_the_native_pickers() {
        assert!(!AudienceKind::Status.options().contains(&Audience::Everyone));
        assert!(!AudienceKind::Status.options().contains(&Audience::Nobody));
        assert!(!AudienceKind::Groups.options().contains(&Audience::Nobody));
        assert!(AudienceKind::LastSeen.options().contains(&Audience::Nobody));
        assert!(Audience::MyContactsExcept.needs_list());
        assert!(!Audience::Everyone.needs_list());
        assert_eq!(Audience::Nobody.to_model(), Privacy::Nobody);
        assert_eq!(Audience::OnlyShareWith.to_model(), Privacy::MyContacts);
        // The egui calladd set whole, in its order: known
        // contacts stands between everyone and my contacts
        // and writes its own wire value.
        assert_eq!(
            AudienceKind::Calls.options(),
            &[Audience::Everyone, Audience::KnownContacts, Audience::MyContacts]
        );
        assert_eq!(Audience::KnownContacts.wire(), Some("known"));
        assert_eq!(Audience::from_wire("known"), Some(Audience::KnownContacts));
        assert_ne!(Audience::from_wire("known"), Some(Audience::MyContacts));
        assert_eq!(Audience::MyContactsExcept.wire(), None, "list audiences never write bare");
        assert_eq!(Audience::from_wire("some_future_value"), None);
        // The online pair round-trips through its wire
        // spellings, match_last_seen included.
        for online in OnlineAudience::ALL {
            assert_eq!(OnlineAudience::from_wire(online.wire()), Some(online));
        }
        assert_eq!(OnlineAudience::from_wire("contacts"), None);
    }

    #[test]
    fn status_audience_value_reads_the_egui_count_lines() {
        assert_eq!(status_audience_value(Audience::MyContacts, 7, Locale::En), "My contacts");
        assert_eq!(
            status_audience_value(Audience::MyContactsExcept, 7, Locale::En),
            "7 contacts excluded"
        );
        assert_eq!(
            status_audience_value(Audience::OnlyShareWith, 3, Locale::En),
            "Only share with 3 contacts"
        );
        assert_eq!(status_audience_value(Audience::CloseFriends, 2, Locale::En), "2 included");
        assert_eq!(
            status_audience_value(Audience::MyContactsExcept, 7, Locale::Id),
            "7 kontak dikecualikan"
        );
        // The cross-post tap is the caller's to write.
        let mut state = SettingsDeepState::default();
        assert!(!state.apply(SettingsAction::ToggleStatusCrossPost { facebook: true }));
    }

    #[test]
    fn apply_settles_local_actions_and_hands_back_the_rest() {
        let mut state = SettingsDeepState::default();
        assert!(state.apply(SettingsAction::OpenPage(SettingsPage::Privacy)));
        assert_eq!(state.page, SettingsPage::Privacy);
        assert!(state.apply(SettingsAction::Back));
        assert_eq!(state.page, SettingsPage::Root);
        assert!(!state.apply(SettingsAction::Back), "root has nowhere to step back to");
        assert!(state.apply(SettingsAction::Toggle(SettingToggle::ReadReceipts)));
        assert!(!state.read_receipts);
        assert!(state.apply(SettingsAction::SetAudience {
            kind: AudienceKind::Status,
            audience: Audience::OnlyShareWith,
        }));
        assert_eq!(state.status_audience, Audience::OnlyShareWith);
        assert!(!state.apply(SettingsAction::DeleteAccount));
        assert!(!state.apply(SettingsAction::UnblockContact(0)));
        assert!(!state.apply(SettingsAction::OpenHelpCenter));
    }

    #[test]
    fn spell_personal_parses_like_egui() {
        assert_eq!(
            parse_spell_personal("whatNext, folk  whatNext\nBalikpapan,"),
            vec!["Balikpapan", "folk", "whatNext"]
        );
        assert!(parse_spell_personal(" , ").is_empty());
    }

    #[test]
    fn row_and_segment_a11y_seams() {
        let switch = row_a11y("Spell check", "Check spelling as you type", &Trailing::Switch(true));
        assert_eq!(switch.role, Some(Role::Switch));
        assert_eq!(switch.toggled, Some(a11y::TriState::On));
        assert_eq!(switch.label.as_deref(), Some("Spell check"));
        assert_eq!(switch.description.as_deref(), Some("Check spelling as you type"));
        assert!(switch.validate().is_empty());
        let radio = row_a11y("Dark", "", &Trailing::Radio(false));
        assert_eq!(radio.role, Some(Role::RadioButton));
        assert_eq!(radio.toggled, Some(a11y::TriState::Off));
        let nav = row_a11y("Theme", "Dark", &Trailing::Chevron);
        assert_eq!(nav.role, Some(Role::Button));
        assert!(row_key_activates("enter"));
        assert!(row_key_activates("space"));
        assert!(!row_key_activates("tab"));
        assert_eq!(segment_arrow_target("right", 2, 3), Some(0));
        assert_eq!(segment_arrow_target("left", 0, 3), Some(2));
        assert_eq!(segment_arrow_target("down", 0, 3), Some(1));
        assert_eq!(segment_arrow_target("enter", 0, 3), None);
        // The collector dedups by id and keeps painted
        // order; a segment stop arrows from its
        // selected segment.
        let stop = |id: &str| SettingsFocusStop {
            id: id.to_owned(),
            label: id.to_owned(),
            action: SettingsAction::Back,
            segment: None,
        };
        let ((), stops) = collect_focus_stops(|| {
            register_focus_stop(stop("a"));
            register_focus_stop(stop("b"));
            register_focus_stop(stop("a"));
        });
        assert_eq!(stops.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        let group = SettingsFocusStop {
            id: "group".to_owned(),
            label: "Group".to_owned(),
            action: SettingsAction::Back,
            segment: Some(SegmentFocus {
                actions: vec![
                    SettingsAction::Back,
                    SettingsAction::ClearSearch,
                    SettingsAction::EditSpellPersonal,
                ],
                selected: 2,
            }),
        };
        assert_eq!(group.arrow_action("right"), Some(SettingsAction::Back), "wraps");
        assert_eq!(group.arrow_action("left"), Some(SettingsAction::ClearSearch));
    }

    #[test]
    fn radius_slider_steps_presets_and_reset() {
        let mut state = SettingsDeepState::default();
        assert_eq!(state.radius_slider.value, 1.0);
        assert!(state.apply(SettingsAction::RadiusStep(1)));
        assert!((state.radius_slider.value - 1.05).abs() < 0.001);
        assert!(state.apply(SettingsAction::RadiusPreset(200)));
        assert_eq!(state.radius_slider.value, RADIUS_MAX);
        assert!(state.apply(SettingsAction::RadiusStep(1)));
        assert_eq!(state.radius_slider.value, RADIUS_MAX, "clamped at the ceiling");
        state.custom_theme_enabled = true;
        state.accent = AccentChoice::Pink;
        assert!(state.apply(SettingsAction::ResetCustomTheme));
        assert!(!state.custom_theme_enabled);
        assert_eq!(state.accent, AccentChoice::Green);
        assert_eq!(state.radius_slider.value, 1.0);
    }

    #[test]
    fn gradient_stop_hex_parses_only_full_colors() {
        assert_eq!(parse_hex_stop("#7C3AED"), Some(0x7c_3aed));
        assert_eq!(parse_hex_stop("db2777"), Some(0xdb_2777));
        assert_eq!(parse_hex_stop(" #00FF00 "), Some(0x00_ff00));
        for bad in ["", "#", "#12345", "#1234567", "#GGGGGG", "red", "#12 456"] {
            assert_eq!(parse_hex_stop(bad), None, "{bad} must refuse");
        }
        let editor = GradientEditorState::open(true, 0x7c_3aed);
        assert_eq!(editor.draft, "#7C3AED");
        assert_eq!(editor.parsed(), Some(0x7c_3aed));
    }

    #[test]
    fn wallpaper_keys_round_trip_and_unknown_rests_native() {
        for choice in WallpaperChoice::ALL.into_iter().chain([WallpaperChoice::Photo]) {
            assert_eq!(WallpaperChoice::from_key(choice.key()), choice);
        }
        assert_eq!(WallpaperChoice::from_key("bogus"), WallpaperChoice::Default);
        assert_eq!(WallpaperChoice::from_key(""), WallpaperChoice::Default);
    }

    #[test]
    fn accent_pick_clears_the_gradient() {
        let mut state = SettingsDeepState { gradient_enabled: true, ..Default::default() };
        assert!(state.apply(SettingsAction::SetAccent(AccentChoice::Blue)));
        assert_eq!(state.accent, AccentChoice::Blue);
        assert!(!state.gradient_enabled);
        // Green is the scheme accent untouched, both schemes.
        for scheme in [Scheme::Dark, Scheme::Light] {
            let theme = Theme::for_scheme(scheme);
            assert_eq!(AccentChoice::Green.color(theme), theme.colors.accent);
            assert_ne!(AccentChoice::Blue.color(theme), theme.colors.accent);
        }
    }

    #[test]
    fn app_lock_setup_counts_digits_and_never_flips_directly() {
        let mut state = SettingsDeepState::default();
        assert!(state.apply(SettingsAction::Toggle(SettingToggle::AppLockEnabled)));
        assert!(!state.app_lock_enabled, "the switch starts setup, it does not flip");
        assert_eq!(state.app_lock_stage, AppLockStage::Create);
        for digit in [1, 2, 3] {
            assert!(state.apply(SettingsAction::PinDigit(digit)));
        }
        assert!(state.apply(SettingsAction::PinContinue));
        assert_eq!(state.app_lock_stage, AppLockStage::Create, "too short to continue");
        assert!(state.apply(SettingsAction::PinDigit(4)));
        assert!(state.apply(SettingsAction::PinContinue));
        assert_eq!(state.app_lock_stage, AppLockStage::Confirm);
        assert_eq!(state.pin_len, 0);
        for digit in [1, 2, 3, 4] {
            state.apply(SettingsAction::PinDigit(digit));
        }
        assert!(state.apply(SettingsAction::PinContinue));
        assert!(!state.app_lock_enabled, "confirm settles with the caller who holds the entry");
        assert_eq!(state.app_lock_stage, AppLockStage::Confirm);
        // The caller verified and flipped the standing
        // state; turning off goes through its own prompt.
        state.app_lock_enabled = true;
        state.app_lock_stage = AppLockStage::Idle;
        assert!(state.apply(SettingsAction::Toggle(SettingToggle::AppLockEnabled)));
        assert_eq!(state.app_lock_stage, AppLockStage::Disable);
        assert!(state.app_lock_enabled);
        assert!(state.apply(SettingsAction::CancelAppLockSetup));
        assert_eq!(state.app_lock_stage, AppLockStage::Idle);
        assert!(state.app_lock_enabled, "cancel keeps the standing state");
    }

    #[test]
    fn chats_page_matches_the_egui_anatomy() {
        // The egui Chat panel whole: header reads Chat,
        // Display holds theme then doodle, Chat settings
        // holds spell, replace, enter, autoplay in that
        // order, and no wallpaper, font size, backup or
        // history row stands on the page. The theme set
        // is the egui dialog order, and the wallpaper
        // drills from Custom theme, its egui home.
        assert_eq!(SettingsPage::Chats.title(), "Chat");
        assert_eq!(SettingsPage::Chats.title_key(), "chats_page.title");
        assert_eq!(ThemeChoice::ALL, [ThemeChoice::Light, ThemeChoice::Dark, ThemeChoice::System]);
        // The theme row opens the chooser dialog, the
        // egui destination; no theme page stands behind
        // it, the ask settles nothing here, and the
        // dialog card is the egui 272 pt content inside
        // its frame, yielding on a narrow window.
        let mut state = SettingsDeepState { page: SettingsPage::Chats, ..Default::default() };
        assert!(!state.apply(SettingsAction::OpenThemeDialog));
        assert_eq!(state.page, SettingsPage::Chats);
        assert_eq!(theme_dialog_width(1440.0), 320.0);
        assert_eq!(theme_dialog_width(320.0), 288.0);
        assert_eq!(SettingsPage::Wallpaper.parent(), Some(SettingsPage::CustomTheme));
        let src = include_str!(concat!("settings_deep", ".rs"));
        let start = src.find("fn chats_body").expect("chats body");
        let end = start + src[start..].find("fn spell_personal_editor").expect("spell editor");
        let body = &src[start..end];
        let order = [
            "settings-chats-theme",
            "settings-chats-doodle",
            "settings-chats-spell",
            "settings-chats-emoticons",
            "settings-chats-enter",
            "settings-chats-autoplay",
        ];
        let positions: Vec<usize> =
            order.iter().map(|id| body.find(id).expect("row stands")).collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]), "egui row order");
        assert!(body.contains("OpenThemeDialog"), "the theme row opens the dialog");
        for gone in [
            concat!("settings-chats-", "wallpaper"),
            concat!("settings-chats-", "font-size"),
            concat!("settings-chats-", "backup"),
            concat!("settings-chats-", "history"),
            concat!("chats_page.", "keep_archived"),
        ] {
            assert!(!body.contains(gone), "{gone} stays off the Chat panel");
        }
        // The root subtitle is the egui panel line, and
        // wallpaper no longer matches the Chats root row.
        let chats_root = &ROOT_ROWS[2];
        assert_eq!(chats_root.subtitle, "Theme, chat settings");
        assert!(!root_entry_matches(chats_root, "chats wallpaper", Locale::En));
    }

    #[test]
    fn notifications_page_matches_the_egui_anatomy() {
        // The egui page whole: four category rows in
        // Messages, Groups, Status, Calls order drilling
        // into one-switch pages, preview before sound
        // before outgoing sound, and no master switch or
        // section label above them. The defaults are the
        // egui defaults, status and preview resting off.
        let titles: Vec<&str> = NotifyCategory::ALL.iter().map(|kind| kind.title()).collect();
        assert_eq!(titles, ["Messages", "Groups", "Status", "Calls"]);
        let state = SettingsDeepState::default();
        assert!(state.notify_messages && state.notify_groups && state.notify_calls);
        assert!(!state.notify_status && !state.notification_preview && !state.outgoing_sound);
        assert!(state.notification_sound);
        for kind in NotifyCategory::ALL {
            let page = SettingsPage::NotificationCategory(kind);
            assert_eq!(page.parent(), Some(SettingsPage::Notifications));
            assert_eq!(page.title(), kind.title());
            assert_eq!(page.title_key(), kind.title_key());
        }
        // Drilling in and back lands on the home page,
        // and the category switch flips only its own
        // category.
        let mut state = SettingsDeepState { page: SettingsPage::Notifications, ..state };
        let status_page = SettingsPage::NotificationCategory(NotifyCategory::Status);
        assert!(state.apply(SettingsAction::OpenPage(status_page)));
        assert!(state.apply(SettingsAction::Toggle(NotifyCategory::Status.toggle())));
        assert!(state.notify_status);
        assert!(state.notify_messages && state.notify_groups && state.notify_calls);
        assert!(state.apply(SettingsAction::Back));
        assert_eq!(state.page, SettingsPage::Notifications);
        // The home body paints no invented chrome and
        // keeps the egui switch order; the sound switch
        // stands once, on the home page only.
        let src = include_str!(concat!("settings_deep", ".rs"));
        let home_start = src.find("fn notifications_body").expect("home body");
        let home_end = home_start
            + src[home_start..].find("fn notification_category_body").expect("category body");
        let home = &src[home_start..home_end];
        assert!(!home.contains(concat!("notifications", ".notify_about")));
        assert!(!home.contains(concat!("notifications", ".sound_preview")));
        assert!(!home.contains(concat!("notifications", ".show_caption")));
        let order = [
            "settings-notifications-preview",
            "settings-notifications-sound",
            "settings-notifications-outgoing",
            "settings-notifications-test",
        ];
        let positions: Vec<usize> =
            order.iter().map(|id| home.find(id).expect("row stands")).collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]), "egui row order");
        assert_eq!(src.matches(concat!("notifications", ".sound\"")).count(), 1);
        // Storage keeps its drill: manage stands under
        // Storage and data, never at the root.
        assert_eq!(SettingsPage::ManageStorage.parent(), Some(SettingsPage::Storage));
    }

    #[test]
    fn help_page_matches_the_egui_anatomy() {
        // The egui Help page whole: an index over About,
        // the project and WhatsApp help in that order,
        // each drilling inside Help and back to the
        // index. The About row carries the version and
        // opens its sub-page; the flat page wired it to
        // the update check and mixed both owners' doors
        // with a terms row and a contact row the egui
        // page does not carry.
        let titles: Vec<&str> = HelpKind::ALL.iter().map(|kind| kind.title()).collect();
        assert_eq!(titles, ["About", "The whatNext project", "WhatsApp help"]);
        for kind in HelpKind::ALL {
            let page = SettingsPage::HelpSub(kind);
            assert_eq!(page.parent(), Some(SettingsPage::Help));
            assert_eq!(page.title(), kind.title());
            assert_eq!(page.title_key(), kind.title_key());
        }
        let mut state = SettingsDeepState { page: SettingsPage::Help, ..Default::default() };
        assert!(state.apply(SettingsAction::OpenPage(SettingsPage::HelpSub(HelpKind::About))));
        assert!(state.apply(SettingsAction::Back));
        assert_eq!(state.page, SettingsPage::Help);
        let src = include_str!(concat!("settings_deep", ".rs"));
        let start = src.find("fn help_body").expect("help index");
        let end = start + src[start..].find("fn advanced_body").expect("advanced body");
        let body = &src[start..end];
        let order = [
            "settings-help-about",
            "settings-help-project",
            "settings-help-whatsapp",
            "settings-help-updates",
            "settings-help-repository",
            "settings-help-releases",
            "settings-help-report",
            "settings-help-center",
            "settings-help-privacy-policy",
        ];
        let positions: Vec<usize> =
            order.iter().map(|id| body.find(id).expect("row stands")).collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]), "egui row order");
        for gone in [
            concat!("help_page.", "terms"),
            concat!("help_page.", "unofficial_note"),
            concat!("SettingsAction::", "ContactUs"),
            concat!("SettingsAction::", "OpenTerms"),
        ] {
            assert!(!body.contains(gone), "{gone} stays off the Help page");
        }
        // The index About row drills; only the About
        // sub-page's updates row checks for updates.
        assert_eq!(body.matches("CheckForUpdates").count(), 1);
    }

    #[test]
    fn storage_math_and_byte_formatting() {
        let usage = StorageUsage {
            chats_bytes: 512,
            downloads_bytes: 1024,
            video_cache_bytes: 512,
            other_bytes: 0,
        };
        assert_eq!(usage.total(), 2048);
        let (chats, media, other) = usage.shares();
        assert!((chats - 0.25).abs() < 0.001);
        assert!((media - 0.75).abs() < 0.001);
        assert_eq!(other, 0.0);
        assert_eq!(StorageUsage::default().shares(), (0.0, 0.0, 0.0));
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
    }

    #[test]
    fn root_panel_and_advanced_match_the_egui_anatomy() {
        // The root panel whole: the egui rows in order,
        // no section label, and the four retired root
        // doors drilling from their pages instead.
        let src = include_str!(concat!("settings_deep", ".rs"));
        let root_start = src.find("fn root_body").expect("root body");
        let root_end = root_start + src[root_start..].find("fn search_field").expect("search");
        let root = &src[root_start..root_end];
        assert!(!root.contains(concat!("section_", "label")), "no root section label");
        for gone in [
            concat!("settings-root-", "account"),
            concat!("settings-root-", "storage"),
            concat!("settings-root-", "custom-theme"),
            concat!("settings-root-", "app-lock"),
        ] {
            assert!(!src.contains(gone), "{gone} stays off the root panel");
        }
        // Account drills from Privacy, Storage from
        // Chats, each closing its page.
        let privacy_start = src.find("fn privacy_body").expect("privacy body");
        let privacy_end =
            privacy_start + src[privacy_start..].find("fn audience_body").expect("audience");
        let privacy = &src[privacy_start..privacy_end];
        assert!(privacy.contains("settings-privacy-account"));
        assert!(
            privacy.find("settings-privacy-account").expect("account door")
                > privacy.find("settings-privacy-link-previews").expect("link previews"),
            "account door closes Privacy"
        );
        let chats_start = src.find("fn chats_body").expect("chats body");
        let chats_end =
            chats_start + src[chats_start..].find("fn spell_personal_editor").expect("spell");
        let chats = &src[chats_start..chats_end];
        assert!(
            chats.find("settings-chats-storage").expect("storage door")
                > chats.find("settings-chats-autoplay").expect("autoplay"),
            "storage door closes Chats"
        );
        // Advanced in the egui order: Custom theme and
        // App lock at the head, language after them,
        // behavior and media after the frame rate.
        let adv_start = src.find("fn advanced_body").expect("advanced body");
        let adv_end =
            adv_start + src[adv_start..].find("fn gradient_stop_editor").expect("gradient");
        let advanced = &src[adv_start..adv_end];
        let order = [
            "settings-advanced-custom-theme",
            "settings-advanced-app-lock",
            "settings-advanced-language",
            "settings-advanced-render-scale",
            "settings-advanced-frame-cap",
            "settings-advanced-animations",
            "settings-advanced-debug",
            "settings-advanced-media-quality",
            "settings-advanced-cache",
        ];
        let positions: Vec<usize> =
            order.iter().map(|id| advanced.find(id).expect("row stands")).collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]), "egui Advanced order");
        // Back steps land on the door pages.
        let mut state = SettingsDeepState { page: SettingsPage::Account, ..Default::default() };
        assert!(state.apply(SettingsAction::Back));
        assert_eq!(state.page, SettingsPage::Privacy);
        state.page = SettingsPage::Storage;
        assert!(state.apply(SettingsAction::Back));
        assert_eq!(state.page, SettingsPage::Chats);
        state.page = SettingsPage::CustomTheme;
        assert!(state.apply(SettingsAction::Back));
        assert_eq!(state.page, SettingsPage::Advanced);
        state.page = SettingsPage::AppLockSetup;
        assert!(state.apply(SettingsAction::Back));
        assert_eq!(state.page, SettingsPage::Advanced);
    }

    #[test]
    fn root_search_filters_panel_rows_only() {
        let privacy = &ROOT_ROWS[1];
        assert!(root_entry_matches(privacy, "", Locale::En));
        assert!(root_entry_matches(privacy, "privacy blocked", Locale::En));
        assert!(!root_entry_matches(privacy, "privacy wallpaper", Locale::En));
        assert!(!root_entry_matches(privacy, "renderer", Locale::En));
        assert!(root_entry_matches(&ROOT_ROWS[5], "renderer", Locale::En));
        assert!(root_entry_matches(privacy, "privasi diblokir", Locale::Id));
        // Spaces alone filter nothing: the profile block
        // stands, the egui trim rule.
        assert!(!root_search_active(""));
        assert!(!root_search_active("   "));
        assert!(root_search_active(" privacy "));
        assert!(root_entry_matches(privacy, "   ", Locale::En));
    }

    #[test]
    fn indonesian_deep_settings_labels_resolve_from_the_id_table() {
        // The Indonesian paint must stand on Indonesian
        // strings, never on the English fallback `label`
        // keeps for a key the catalog has not grown yet.
        // Every key the deep settings name through a typed
        // seam (page titles, root rows, privacy audiences)
        // plus the long prose each shot page paints is
        // looked up in the Indonesian table directly: a key
        // missing there fails here even though `label`
        // would quietly paint English, and the resolved
        // value must be the table's own, not the fallback.
        let id_table = Locale::Id.table();
        let mut pairs: Vec<(&'static str, &'static str)> = Vec::new();
        for page in [
            SettingsPage::Root,
            SettingsPage::Account,
            SettingsPage::Profile,
            SettingsPage::Privacy,
            SettingsPage::BlockedContacts,
            SettingsPage::LockedChats,
            SettingsPage::DefaultTimer,
            SettingsPage::Chats,
            SettingsPage::Wallpaper,
            SettingsPage::Notifications,
            SettingsPage::Storage,
            SettingsPage::ManageStorage,
            SettingsPage::Help,
            SettingsPage::HelpSub(HelpKind::About),
            SettingsPage::HelpSub(HelpKind::Project),
            SettingsPage::HelpSub(HelpKind::WhatsApp),
            SettingsPage::Advanced,
            SettingsPage::CustomTheme,
            SettingsPage::AppLockSetup,
        ] {
            pairs.push((page.title_key(), page.title()));
        }
        for kind in [
            AudienceKind::LastSeen,
            AudienceKind::ProfilePhoto,
            AudienceKind::About,
            AudienceKind::Status,
            AudienceKind::Groups,
            AudienceKind::Calls,
        ] {
            pairs.push((kind.title_key(), kind.title()));
            pairs.push((
                SettingsPage::PrivacyAudience(kind).title_key(),
                SettingsPage::PrivacyAudience(kind).title(),
            ));
        }
        for audience in [
            Audience::Everyone,
            Audience::MyContacts,
            Audience::MyContactsExcept,
            Audience::OnlyShareWith,
            Audience::CloseFriends,
            Audience::Nobody,
        ] {
            pairs.push((audience.label_key(), audience.label()));
        }
        for online in OnlineAudience::ALL {
            pairs.push((online.label_key(), online.label()));
        }
        for entry in ROOT_ROWS {
            pairs.push((entry.title_key, entry.title));
            pairs.push((entry.subtitle_key, entry.subtitle));
        }
        // The four doors that left the root panel drill
        // from their pages now; their row keys join the
        // sweep here so the Indonesian paint of those
        // rows stays proven after the move.
        pairs.extend([
            (concat!("nav.", "account"), "Account"),
            (concat!("settings.", "panel_account_sub"), "Security notifications, account info"),
            (concat!("settings.", "storage_data"), "Storage and data"),
            (concat!("settings.", "panel_storage_sub"), "Network usage, auto-download"),
            (concat!("custom_theme.", "group"), "Custom theme"),
            (concat!("custom_theme.", "panel_sub"), "Accent, gradient, radius"),
            (concat!("app_lock.", "group"), "App lock"),
        ]);
        // The long Indonesian prose the shot pages wrap at
        // the fixed 440 pt panel width, one or more per
        // painted page, named by key with the English
        // catalog value as the fallback that must not win.
        for key in [
            "settings.panel_search",
            "settings.account_security",
            "settings.security_notifications_caption",
            "privacy.read_receipts_caption",
            "privacy.last_seen_footnote",
            "chats_page.chat_settings",
            "notifications.permission_note",
            "settings.media_auto_download_note",
            "settings.storage_note",
            "settings.download_wifi_mobile",
            "about_page.unofficial_body",
            "app_lock.caption",
        ] {
            pairs.push((key, i18n::t(key, Locale::En)));
        }
        let mut checked = 0_usize;
        for (key, fallback) in pairs {
            let indonesian = id_table
                .iter()
                .find(|(candidate, _)| *candidate == key)
                .map(|(_, value)| *value)
                .unwrap_or_else(|| panic!("{key} missing from the indonesian table"));
            assert_eq!(
                label(key, fallback, Locale::Id),
                indonesian,
                "{key} resolved away from its indonesian string"
            );
            // Two cognates stand identical in both
            // catalogs by native wording, not by fallback:
            // the privacy Status row and the Chat panel
            // header. Everything else must differ from
            // the English it replaces.
            if key != "privacy.status_row" && key != "chats_page.title" {
                assert_ne!(
                    indonesian, fallback,
                    "{key} indonesian value is the english fallback standing"
                );
            }
            checked += 1;
        }
        assert!(checked >= 70, "deep settings id sweep shrank: {checked}");
        // Named anchors, so a catalog edit that swaps a
        // value for another Indonesian string still shows.
        assert_eq!(label("nav.settings", "Settings", Locale::Id), "Pengaturan");
        assert_eq!(
            label("settings.storage_data", "Storage and data", Locale::Id),
            "Penyimpanan dan data"
        );
        assert_eq!(
            label("settings.panel_shortcuts", "Keyboard shortcuts", Locale::Id),
            "Pintasan keyboard"
        );
        assert_eq!(label("app_lock.title", "App lock", Locale::Id), "Kunci aplikasi");
        assert_eq!(label("appearance.theme", "Theme", Locale::Id), "Tema");
    }

    #[test]
    fn shortcuts_dialog_geometry_matches_the_egui_dialog() {
        // The card caps at 880 by 640 inside the window
        // margins; the 320 point window minimum leaves a
        // 232 point body in one column.
        assert_eq!(shortcuts_dialog_size(1440.0, 900.0), (880.0, 640.0));
        assert_eq!(shortcuts_dialog_size(320.0, 600.0), (288.0, 552.0));
        assert_eq!(shortcut_column_count(232.0), 1);
        assert_eq!(shortcut_column_count(719.0), 1);
        assert_eq!(shortcut_column_count(720.0), 2);
        assert_eq!(shortcut_column_count(832.0), 2);
        // Four caps for the mark-as-unread chord, gaps
        // included, beside a long label in a narrow row.
        assert_eq!(shortcut_chips_width("Ctrl+Alt+Shift+U"), 42.0 + 35.0 + 49.0 + 21.0 + 12.0);
        assert!(shortcut_row_stacks(220.0, 180.0, "Ctrl+Alt+Shift+U"));
        assert!(!shortcut_row_stacks(404.0, 180.0, "Ctrl+Alt+Shift+U"));
        assert!(!shortcut_row_stacks(220.0, 60.0, "Escape"));
        // The dialog paints the platform registry whole:
        // every bound chord stands, the Calls block last.
        assert_eq!(platform::SHORTCUTS.len(), 26);
        assert_eq!(
            platform::SHORTCUTS.iter().filter(|row| row.section == ShortcutSection::Calls).count(),
            4
        );
    }

    #[test]
    fn batch28_wire_choices_round_trip() {
        for choice in
            [TimerChoice::Off, TimerChoice::Hours24, TimerChoice::Days7, TimerChoice::Days90]
        {
            assert_eq!(TimerChoice::from_secs(choice.secs()), choice);
        }
        assert_eq!(TimerChoice::from_secs(123), TimerChoice::Off);
        assert_eq!(FontSizeChoice::from_points(14), FontSizeChoice::Small);
        assert_eq!(FontSizeChoice::from_points(16), FontSizeChoice::Medium);
        assert_eq!(FontSizeChoice::from_points(18), FontSizeChoice::Large);
        assert_eq!(FontSizeChoice::from_points(99), FontSizeChoice::Medium);
    }

    #[test]
    fn batch28_unbacked_choices_settle_nothing() {
        let mut state = SettingsDeepState::default();
        for toggle in [
            SettingToggle::SecurityNotifications,
            SettingToggle::BackupIncludeVideos,
            SettingToggle::BackupEncrypted,
        ] {
            assert!(!state.apply(SettingsAction::Toggle(toggle)), "{toggle:?}");
        }
        assert!(!state.apply(SettingsAction::SetRenderer(RendererChoice::Wgpu)));
        assert!(!state.apply(SettingsAction::SetBackupFrequency(BackupFrequency::Daily)));
    }

    #[test]
    fn batch30_advanced_choices_settle_inside_the_offered_sets() {
        let mut state = SettingsDeepState::default();
        assert!(state.apply(SettingsAction::SetRenderScale(125)));
        assert_eq!(state.render_scale, 125);
        assert!(!state.apply(SettingsAction::SetRenderScale(133)), "unoffered scale");
        assert_eq!(state.render_scale, 125);
        assert!(state.apply(SettingsAction::SetFrameCap(60)));
        assert_eq!(state.frame_cap, 60);
        assert!(!state.apply(SettingsAction::SetFrameCap(45)), "unoffered cap");
        assert!(state.apply(SettingsAction::SetMediaQuality(2048)));
        assert_eq!(state.media_quality_px, 2048);
        assert!(!state.apply(SettingsAction::SetMediaQuality(4096)), "unoffered quality");
        assert!(state.apply(SettingsAction::SetCacheScale(200)));
        assert_eq!(state.cache_scale, 200);
        assert!(!state.apply(SettingsAction::SetCacheScale(150)), "unoffered cache scale");
        assert_eq!(state.cache_scale, 200, "the standing cache scale keeps painting");
        assert!(state.animations);
        assert!(state.apply(SettingsAction::Toggle(SettingToggle::Animations)));
        assert!(!state.animations);
        // A radius drag settles snapped to the step grid.
        assert!(state.apply(SettingsAction::RadiusDrag(137)));
        assert!((state.radius_slider.value - 1.35).abs() < 0.001);
    }
}

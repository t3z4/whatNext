//! New chat and the destinations that hang off it: the contact
//! picker, the new-contact form with its country list, the
//! two-page new-group flow, broadcast lists (the list of lists,
//! then the recipient picker), and the kebab destinations the
//! chat list drills into from the same panel seat: labels (list,
//! one label's chats, the label editor), starred messages and
//! blocked contacts (list, the block picker, the block and
//! unblock confirmations).
//!
//! Anatomy follows the native client the way the settled egui
//! shell slices it, never a centered dialog for a flow: every
//! page replaces the chat list in its 440 pt seat, a back
//! chevron and title header on top, the page's own search pill
//! under it where the native page searches itself, then rows.
//! The picker opens with the native action rows (New group,
//! New contact, New community, New broadcast list, then
//! Message yourself when the caller knows the own
//! identity) over the contacts in
//! alphabetical sections, the About line as the row's second
//! line whenever the caller supplies one. The source is
//! real now: the model chat carries `about` (the live
//! adapter fills it from `FetchContactAbout` answers, the
//! demo dataset carries labelled demo lines), and
//! [`Contact::from_chat`] is the one mapping a caller
//! builds picker rows with, so the About line paints from
//! backend data and presence is never relabelled as About
//! to fill it. A row whose About has not been fetched yet
//! stands name-only until the answer lands. A query that reads as a phone number or an
//! `@username` earns the native lookup row instead of a dead
//! end, and the lookup outcomes stay distinct in the state: in
//! flight, a definitive not-on-WhatsApp answer, a username key
//! demanded, and a failure are four different lines, never one
//! blurred "not found". The group flow is the egui
//! `group_create` construction: participant picker first
//! (search, removable chips of the picks, alphabetical rows, an
//! accent check disc on a picked row and nothing on an unpicked
//! one, the accent next disc at the bottom right once someone
//! is picked), then the group-info page (the 120 pt photo
//! circle as the picker, the frameless subject field over its
//! baseline rule with the remaining-character counter, the
//! accent create disc). Broadcast mirrors the participant
//! picker because that is what WhatsApp paints: the same chips
//! and check discs under a recipient count, capped at the
//! native 256. Labels, starred and blocked paint the same rows
//! `search` paints for those destinations (the data types are
//! shared, so the two panels cannot drift); they live here too
//! because the kebab entries that open them sit beside New
//! group, and a caller wiring the kebab should not need two
//! state machines for one menu. Wording resolves through
//! [`Strings`]: fields that name a catalog key look it up
//! in the central `i18n` catalog (the two `chats.*` lookup
//! lines through the `calls` module table, where those
//! keys live), so no copy here can drift from the
//! catalogs. Strings with no catalog key yet (the
//! broadcast family, the picker section titles) are marked
//! as such in [`Strings`] and follow WhatsApp's own
//! wording in both locales.
//!
//! Stateless, like `search` and `business`: the caller entity
//! owns [`NewChatState`] plus the resolved data in
//! [`NewChatProps`] and receives one [`NewChatAction`] per tap
//! through a plain function pointer wired with
//! `Context::listener`. [`NewChatState::apply`] settles what
//! this module can settle itself (page moves and the draft
//! bookkeeping behind them, picks and unpicks under their caps,
//! query clears, opening and cancelling a confirmation, the
//! label editor's color picks) and returns `false` for what
//! only the caller can run (opening a chat, resolving a number
//! or username, saving a contact, creating the group or the
//! broadcast list, picking a photo, blocking and unblocking,
//! saving or deleting a label, unstarring, focusing a text
//! field, retrying a failed load), so no tap is silently
//! swallowed. Text entry belongs to the caller's text field:
//! every pill and field paints the text the state holds and
//! asks for focus, it never edits. The caller feeds typed text
//! back through the `set_*` methods, which enforce the native
//! caps (the 100-character group subject) at the boundary, and
//! reports lookup and create outcomes back through the
//! `settle_*` methods, each keyed to the exact input it answers
//! so a late outcome for an abandoned draft cannot move the
//! panel.
//!
//! No fake final data anywhere: every list is caller-supplied,
//! a load in flight renders loading rows and never the empty
//! text, a failure says so with its retry, and each empty state
//! is the native one for its page, distinct from the no-match
//! state a query with no hits earns. A blocked contact never
//! appears in the picker or the participant lists (WhatsApp
//! does not offer a chat with someone you blocked), and the
//! block picker never offers someone already blocked. Icons
//! are the real `icons` assets (WDS SVG where WhatsApp ships
//! one, Material glyph otherwise), selected state paints the
//! filled asset, and every control carries its `a11y` node:
//! search and text inputs by role with value and placeholder,
//! pick rows as checked list items with position, the
//! recipient and subject counters as polite statuses,
//! confirmations as alert dialogs. Light and dark paint
//! through the one [`Theme`] token set; the only derived fill
//! is the row hover wash, the `chat_list` derivation
//! (UNVERIFIED against a native capture, like the wash there).

use std::rc::Rc;

use gpui::{div, prelude::*, px, uniform_list, AnyElement, Context, Div, FontWeight, Stateful};

use crate::a11y;
use crate::business::{label_color, Label, LabelDraft};
use crate::i18n::{self, Locale};
use crate::icons::{self, Icon};
use crate::model::{ChatId, MessageId};
use crate::primitives::NavKey;
use crate::search::{BlockedItem, LabelChat, LoadState, StarredItem};
use crate::theme::{Color, Theme};

// ----------------------------------------------------------------
// Geometry
// ----------------------------------------------------------------

/// Panel width in points: the native list width these pages
/// replace (`Layout::chat_list`). The caller places the
/// panel; this module never positions itself.
pub const WIDTH: f32 = 440.0;
/// Contact and destination row height: the chat-list row, so
/// a picker row sits on the same rhythm as the list it
/// replaces (`chat_list::ROW_H`).
pub const ROW_H: f32 = 72.0;
/// Action row height (New group and friends): the same row,
/// the disc carries the glyph where an avatar would sit.
pub const ACTION_ROW_H: f32 = 64.0;
/// Header action disc diameter (back, new label, kebab).
pub const HEADER_DISC: f32 = 40.0;
/// The accent next/create disc: the native 48 pt FAB the
/// egui group flow paints at the panel's bottom right.
pub const FAB: f32 = 48.0;
/// The group-info photo circle's diameter; the whole circle
/// is the picture picker.
pub const GROUP_PHOTO: f32 = 120.0;
/// The picked-row check disc diameter (the egui picker's
/// 11 pt radius).
pub const CHECK_DISC: f32 = 22.0;
/// A picked participant chip's avatar diameter.
pub const CHIP_AVATAR: f32 = 24.0;
/// The label editor's color swatch diameter.
pub const SWATCH: f32 = 40.0;
/// Unread badge height and minimum width (ui-kit
/// `BADGE_HEIGHT`), for the label chats rows.
pub const BADGE_H: f32 = 20.0;

// ----------------------------------------------------------------
// Native caps
// ----------------------------------------------------------------

/// WhatsApp's group subject limit, in characters: the
/// subject field stops taking input there, and its counter
/// counts down from it (the egui `GROUP_SUBJECT_MAX`).
pub const GROUP_SUBJECT_MAX: usize = 100;
/// WhatsApp's group participant limit. The picker refuses
/// the pick that would cross it and says why, instead of
/// letting the create fail at the server.
pub const GROUP_PARTICIPANTS_MAX: usize = 1024;
/// WhatsApp's broadcast-list recipient limit, the number
/// the recipient page counts against.
pub const BROADCAST_RECIPIENTS_MAX: usize = 256;
/// The label editor's palette size: `business::label_color`
/// wraps over twenty rungs, and the editor paints all of
/// them.
pub const LABEL_COLORS: i32 = 20;
/// Shortest national number the contact form accepts, in
/// digits. Below this the composed number cannot be a real
/// subscriber number anywhere; the server still has the
/// final word through the lookup.
pub const PHONE_NATIONAL_MIN: usize = 4;
/// Longest composed number, in digits: the E.164 ceiling.
pub const PHONE_DIGITS_MAX: usize = 15;

// ----------------------------------------------------------------
// Pages
// ----------------------------------------------------------------

/// Which new-chat-family page stands open. `Picker` is the
/// new-chat panel itself; the rest are the flows and
/// destinations its rows and the chat-list kebab drill into,
/// each with its own back step (see [`NewChatPage::parent`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum NewChatPage {
    /// The contact picker: search, action rows, contacts.
    #[default]
    Picker,
    /// The new-contact form.
    ContactForm,
    /// The contact form's country list.
    CountryPicker,
    /// New group, page one: pick the participants.
    GroupParticipants,
    /// New group, page two: photo and subject, then create.
    GroupInfo,
    /// The broadcast lists the account already has.
    BroadcastLists,
    /// New (or edited) broadcast list: pick the recipients.
    BroadcastRecipients,
    /// The labels list.
    Labels,
    /// The chats carrying one label, by label id.
    LabelChats(String),
    /// The label editor; `Some(id)` edits, `None` creates.
    LabelEditor(Option<String>),
    /// Starred messages across every chat.
    Starred,
    /// Blocked contacts.
    Blocked,
    /// Pick a contact to block.
    BlockPicker,
}

impl NewChatPage {
    /// The page `Back` lands on inside this module, when one
    /// does. `None` means the caller owns the exit (close
    /// the panel, return to the list or to settings). The
    /// group-info page returns to the participant picker
    /// with the draft intact; leaving the participant picker
    /// or the recipient picker abandons the draft (the
    /// `apply` transition owns that bookkeeping).
    #[must_use]
    pub fn parent(&self) -> Option<NewChatPage> {
        match self {
            NewChatPage::Picker => None,
            NewChatPage::ContactForm
            | NewChatPage::GroupParticipants
            | NewChatPage::BroadcastLists
            | NewChatPage::Labels
            | NewChatPage::Starred
            | NewChatPage::Blocked => Some(NewChatPage::Picker),
            NewChatPage::CountryPicker => Some(NewChatPage::ContactForm),
            NewChatPage::GroupInfo => Some(NewChatPage::GroupParticipants),
            NewChatPage::BroadcastRecipients => Some(NewChatPage::BroadcastLists),
            NewChatPage::LabelChats(_) | NewChatPage::LabelEditor(_) => Some(NewChatPage::Labels),
            NewChatPage::BlockPicker => Some(NewChatPage::Blocked),
        }
    }

    /// Whether this page searches itself with its own pill.
    /// The form, group-info and label-editor pages carry
    /// fields instead; every list page filters in place.
    #[must_use]
    pub const fn has_search_pill(&self) -> bool {
        !matches!(
            self,
            NewChatPage::ContactForm | NewChatPage::GroupInfo | NewChatPage::LabelEditor(_)
        )
    }

    /// Whether leaving this page with a standing draft asks
    /// first. Only the two multi-pick flows hold work worth
    /// losing; the contact form's fields are cheap to
    /// retype and WhatsApp drops them silently.
    #[must_use]
    pub const fn guards_draft(&self) -> bool {
        matches!(
            self,
            NewChatPage::GroupParticipants
                | NewChatPage::GroupInfo
                | NewChatPage::BroadcastRecipients
        )
    }
}

// ----------------------------------------------------------------
// Caller-supplied data
// ----------------------------------------------------------------

/// One person the picker can offer, merged by the caller
/// from the saved contacts and the roster's direct chats
/// (the egui `NewChatContact` contract). `id` is the stable
/// identity every pick keys on: the person's JID or LID
/// address, never the (name, phone) pair alone, which two
/// distinct contacts can share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contact {
    /// Stable identity: the JID/LID address key.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Phone number digits when known; empty for a roster
    /// chat whose address the session has not reported. The
    /// search's number match reads it; the row shows the
    /// About line, not the number.
    pub phone: String,
    /// The `@username` without the `@`, when a fetched
    /// identity has named one; empty until then. The search
    /// matches it whenever it is known.
    pub username: String,
    /// The About text, the row's second line, folded to one
    /// line by the caller; empty when none is cached.
    pub about: String,
    /// The roster chat to open on pick, when one exists;
    /// `None` routes the pick through the number lookup.
    pub chat_id: Option<ChatId>,
    /// The contact is saved in the address book (as opposed
    /// to a roster-only chat). Painted nowhere; the caller
    /// sorts and sections by it if it wants to.
    pub saved: bool,
    /// The contact is blocked. Blocked contacts are never
    /// offered by the picker or the participant lists, and
    /// the block picker never offers them again.
    pub blocked: bool,
}

impl Contact {
    /// A saved, unblocked contact with no roster chat yet;
    /// the caller fills the rest as identity resolves.
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            phone: String::new(),
            username: String::new(),
            about: String::new(),
            chat_id: None,
            saved: true,
            blocked: false,
        }
    }

    /// The picker row for one roster direct chat: name and
    /// About from the model chat (the About the backend
    /// answered, empty until fetched), keyed by the chat
    /// id until the caller stamps the wire identity. This
    /// is the mapping the shell builds its contacts with;
    /// hand-built literals that blank the About are the
    /// batch 10 debt this replaces.
    #[must_use]
    pub fn from_chat(chat: &crate::model::Chat) -> Self {
        Self {
            id: chat.id.0.to_string(),
            name: chat.name.clone(),
            phone: String::new(),
            username: String::new(),
            about: chat.about.clone().unwrap_or_default(),
            chat_id: Some(chat.id),
            saved: false,
            blocked: false,
        }
    }

    /// The address a create sends for this participant: the
    /// phone number when known (the backend normalises
    /// numbers and JIDs alike), else the identity itself. A
    /// display name is not an address the backend can parse,
    /// so it goes out only for a contact with neither (a
    /// demo roster entry), the egui rule.
    #[must_use]
    pub fn address(&self) -> &str {
        if !self.phone.trim().is_empty() {
            &self.phone
        } else if !self.id.trim().is_empty() {
            &self.id
        } else {
            &self.name
        }
    }

    /// Whether the picker's search matches this contact:
    /// name, About and username case-folded, the phone by
    /// its digits so a formatted query still finds it.
    #[must_use]
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim();
        if query.is_empty() {
            return true;
        }
        let folded = query.to_lowercase();
        if self.name.to_lowercase().contains(&folded)
            || self.about.to_lowercase().contains(&folded)
            || (!self.username.is_empty()
                && self.username.to_lowercase().contains(folded.trim_start_matches('@')))
        {
            return true;
        }
        let digits: String = query.chars().filter(char::is_ascii_digit).collect();
        !digits.is_empty() && self.phone.contains(&digits)
    }
}

/// One country row of the contact form's country list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Country {
    /// ISO 3166 alpha-2 code, the form's stored selection.
    pub iso: String,
    /// Display name in the caller's locale.
    pub name: String,
    /// Dial code without the `+` (`62`, `1`, `44`).
    pub dial: String,
}

impl Country {
    /// Whether the country search matches: name case-folded,
    /// the ISO code, or the dial code with or without `+`.
    #[must_use]
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().trim_start_matches('+');
        if query.is_empty() {
            return true;
        }
        let folded = query.to_lowercase();
        self.name.to_lowercase().contains(&folded)
            || self.iso.to_lowercase() == folded
            || self.dial.starts_with(query)
    }
}

/// One broadcast list as the lists page paints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BroadcastList {
    /// List id (an opaque key, the broadcast JID).
    pub id: String,
    /// Display name; WhatsApp names a fresh list after its
    /// recipients until the user renames it, so the caller
    /// supplies whatever name stands.
    pub name: String,
    /// Recipients on the list when the caller knows
    /// them; `None` for a live roster list, whose
    /// recipient roster a linked device never receives,
    /// so the row paints no count rather than a zero.
    pub recipient_count: Option<usize>,
    /// Last-activity label for the row's trailing slot;
    /// empty when the list has never sent.
    pub last_label: String,
    /// Unread replies waiting in the list's chat.
    pub unread_count: u32,
}

/// Everything the open page paints from, resolved by the
/// caller. Lists arrive in the caller's order; the picker
/// sections contacts alphabetically itself (see
/// [`sectioned_contacts`]) so two callers cannot section
/// differently.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewChatProps {
    /// Every contact the picker may offer, blocked ones
    /// included (the module filters them out of the pages
    /// that must not offer them).
    pub contacts: Vec<Contact>,
    /// The own identity for the Message yourself row:
    /// `(name, phone)`. `None` hides the row; the module
    /// never invents a self.
    pub self_contact: Option<(String, String)>,
    /// Whether the account is a business account. Labels
    /// are a business surface in the native menu; the page
    /// itself paints the same either way, the caller gates
    /// the entry.
    pub is_business: bool,
    /// The country list for the contact form.
    pub countries: Vec<Country>,
    /// Broadcast lists, most recently used first.
    pub broadcast_lists: Vec<BroadcastList>,
    /// Labels by name; `business::sort_labels_by_name` is
    /// the caller's ordering helper.
    pub labels: Vec<Label>,
    /// Chats under the open label, when a label page stands.
    pub label_chats: Vec<LabelChat>,
    /// Starred messages, newest first.
    pub starred: Vec<StarredItem>,
    /// Blocked contacts.
    pub blocked: Vec<BlockedItem>,
    /// Where the open page's data stands.
    pub load: LoadState,
    /// Starred covers this session only, with no archive
    /// behind it: the page labels the narrower scope
    /// instead of claiming the whole history.
    pub session_only: bool,
}

impl NewChatProps {
    /// The contact behind an identity, when supplied.
    #[must_use]
    pub fn contact(&self, id: &str) -> Option<&Contact> {
        self.contacts.iter().find(|contact| contact.id == id)
    }

    /// The label the open label page stands on, resolved
    /// from the labels list; `None` when the caller has not
    /// supplied it (the page then paints its empty state
    /// rather than inventing a name).
    #[must_use]
    pub fn open_label<'a>(&'a self, page: &NewChatPage) -> Option<&'a Label> {
        let NewChatPage::LabelChats(id) = page else { return None };
        self.labels.iter().find(|label| &label.id == id)
    }

    /// The broadcast list behind an id, when supplied.
    #[must_use]
    pub fn broadcast_list(&self, id: &str) -> Option<&BroadcastList> {
        self.broadcast_lists.iter().find(|list| list.id == id)
    }
}

// ----------------------------------------------------------------
// Strings
// ----------------------------------------------------------------

/// Page wording in one locale. Catalog-backed fields name
/// their key and resolve through it in
/// [`Strings::for_locale`]; the rest are marked "No
/// catalog key yet" and follow WhatsApp's own wording, so
/// the eventual catalog copy is a move, not a
/// re-translation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Strings {
    /// `groups.add_participants`.
    pub add_participants: &'static str,
    /// `groups.name_label`.
    pub group_subject: &'static str,
    /// `groups.add_photo`.
    pub group_add_photo: &'static str,
    /// `groups.name_required`.
    pub group_name_required: &'static str,
    /// `chats.first_name`.
    pub first_name: &'static str,
    /// `chats.last_name`.
    pub last_name: &'static str,
    /// `chats.country`.
    pub country: &'static str,
    /// `chats.phone`.
    pub phone: &'static str,
    /// `chats.select_country`.
    pub select_country: &'static str,
    /// `connect.search_country`.
    pub search_country: &'static str,
    /// `chats.sync_contact_to_phone`.
    pub sync_contact: &'static str,
    /// `chats.saving_contact`.
    pub saving_contact: &'static str,
    /// `chats.save_name_required`.
    pub save_name_required: &'static str,
    /// `chats.enter_phone_start`.
    pub enter_phone_start: &'static str,
    /// `chats.checking_number`.
    pub checking_number: &'static str,
    /// `chats.checking_username`.
    pub checking_username: &'static str,
    /// `chats.username_not_found`.
    pub username_not_found: &'static str,
    /// `chats.username_key_required`.
    pub username_key_required: &'static str,
    /// `starred.empty`.
    pub starred_empty: &'static str,
    /// `starred.empty_caption`.
    pub starred_empty_caption: &'static str,
    /// `labels.empty`.
    pub labels_empty: &'static str,
    /// `labels.empty_caption`.
    pub labels_empty_caption: &'static str,
    /// `labels.edit`.
    pub labels_edit: &'static str,
    /// `labels.name`.
    pub labels_name: &'static str,
    /// `labels.color`.
    pub labels_color: &'static str,
    /// `labels.delete_title`.
    pub labels_delete_title: &'static str,
    /// `labels.color_number`.
    pub labels_color_number: &'static str,
    /// `privacy.blocked_none_caption`.
    pub blocked_empty_caption: &'static str,
    /// `privacy.block_picker_none`.
    pub block_picker_none: &'static str,
    /// `profile.block_named`.
    pub block_named: &'static str,
    /// No catalog key yet: the broadcast entry row and the
    /// lists page title, WhatsApp's wording.
    pub new_broadcast: &'static str,
    /// No catalog key yet: the broadcast lists page title.
    pub broadcast_lists: &'static str,
    /// No catalog key yet: the recipient picker's title.
    pub broadcast_recipients: &'static str,
    /// No catalog key yet: the recipient counter,
    /// `{count}` of `{max}`.
    pub broadcast_count: &'static str,
    /// No catalog key yet: the broadcast empty state.
    pub broadcast_empty: &'static str,
    /// No catalog key yet: the broadcast empty caption.
    pub broadcast_empty_caption: &'static str,
    /// No catalog key yet: editing a list's recipients.
    pub broadcast_edit: &'static str,
    /// No catalog key yet: deleting a broadcast list.
    pub broadcast_delete_title: &'static str,
    /// No catalog key yet: one recipient in a count line.
    pub recipient_one: &'static str,
    /// No catalog key yet: counted recipients.
    pub recipient_many: &'static str,
    /// No catalog key yet: the picker contacts section.
    pub contacts_section: &'static str,
    /// No catalog key yet: the participant counter,
    /// `{count}` of `{max}`.
    pub participants_count: &'static str,
    /// No catalog key yet: the group cap refusal.
    pub group_full: &'static str,
    /// No catalog key yet: the broadcast cap refusal.
    pub broadcast_full: &'static str,
    /// No catalog key yet: discard a standing draft.
    pub discard_title: &'static str,
    /// No catalog key yet: the discard confirmation body.
    pub discard_body: &'static str,
    /// No catalog key yet: report alongside a block.
    pub report_contact: &'static str,
    /// No catalog key yet: what blocking does, the native
    /// confirmation body.
    pub block_body: &'static str,
    /// No catalog key yet: what unblocking does.
    pub unblock_body: &'static str,
    /// No catalog key yet: unstar a starred message.
    pub unstar: &'static str,
    /// No catalog key yet: remove a chat from its label.
    pub remove_from_label: &'static str,
    /// No catalog key yet: a label page with no chats.
    pub label_no_chats: &'static str,
    /// No catalog key yet: the phone the form cannot use.
    pub phone_invalid: &'static str,
    /// No catalog key yet: the next disc's accessible name.
    pub next: &'static str,
    /// No catalog key yet: the create disc's accessible
    /// name on the group-info page.
    pub create_group: &'static str,
    /// No catalog key yet: loading rows' status line.
    pub loading: &'static str,
    /// No catalog key yet: the failed load's retry verb.
    pub retry: &'static str,
    /// No catalog key yet: the session-only scope caption
    /// over the starred page.
    pub session_only_starred: &'static str,
}

impl Strings {
    /// The table for a locale: catalog fields resolve
    /// through their keys, the rest pick between the
    /// two wordings below.
    #[must_use]
    pub fn for_locale(locale: Locale) -> Self {
        Self {
            add_participants: i18n::t("groups.add_participants", locale),
            group_subject: i18n::t("groups.name_label", locale),
            group_add_photo: i18n::t("groups.add_photo", locale),
            group_name_required: i18n::t("groups.name_required", locale),
            first_name: i18n::t("chats.first_name", locale),
            last_name: i18n::t("chats.last_name", locale),
            country: i18n::t("chats.country", locale),
            phone: i18n::t("chats.phone", locale),
            select_country: i18n::t("chats.select_country", locale),
            search_country: i18n::t("connect.search_country", locale),
            sync_contact: i18n::t("chats.sync_contact_to_phone", locale),
            saving_contact: i18n::t("chats.saving_contact", locale),
            save_name_required: i18n::t("chats.save_name_required", locale),
            enter_phone_start: crate::calls::s("chats.enter_phone_start", locale),
            checking_number: crate::calls::s("chats.checking_number", locale),
            checking_username: i18n::t("chats.checking_username", locale),
            username_not_found: i18n::t("chats.username_not_found", locale),
            username_key_required: i18n::t("chats.username_key_required", locale),
            starred_empty: i18n::t("starred.empty", locale),
            starred_empty_caption: i18n::t("starred.empty_caption", locale),
            labels_empty: i18n::t("labels.empty", locale),
            labels_empty_caption: i18n::t("labels.empty_caption", locale),
            labels_edit: i18n::t("labels.edit", locale),
            labels_name: i18n::t("labels.name", locale),
            labels_color: i18n::t("labels.color", locale),
            labels_delete_title: i18n::t("labels.delete_title", locale),
            labels_color_number: i18n::t("labels.color_number", locale),
            blocked_empty_caption: i18n::t("privacy.blocked_none_caption", locale),
            block_picker_none: i18n::t("privacy.block_picker_none", locale),
            block_named: i18n::t("profile.block_named", locale),
            new_broadcast: pick(locale, "New broadcast list", "Daftar siaran baru"),
            broadcast_lists: pick(locale, "Broadcast lists", "Daftar siaran"),
            broadcast_recipients: pick(locale, "Add recipients", "Tambah penerima"),
            broadcast_count: pick(
                locale,
                "{count} of {max} recipients",
                "{count} dari {max} penerima",
            ),
            broadcast_empty: pick(locale, "No broadcast lists yet", "Belum ada daftar siaran"),
            broadcast_empty_caption: pick(
                locale,
                "Send a message to many people at once. Only people who have saved your number will receive it.",
                "Kirim pesan ke banyak orang sekaligus. Hanya orang yang menyimpan nomor Anda yang akan menerimanya.",
            ),
            broadcast_edit: pick(locale, "Edit broadcast list", "Edit daftar siaran"),
            broadcast_delete_title: pick(locale, "Delete broadcast list?", "Hapus daftar siaran?"),
            recipient_one: pick(locale, "1 recipient", "1 penerima"),
            recipient_many: pick(locale, "{count} recipients", "{count} penerima"),
            contacts_section: pick(locale, "Contacts on WhatsApp", "Kontak di WhatsApp"),
            participants_count: pick(
                locale,
                "{count} of {max} participants",
                "{count} dari {max} peserta",
            ),
            group_full: pick(
                locale,
                "A group can have up to {max} participants.",
                "Grup dapat memiliki hingga {max} peserta.",
            ),
            broadcast_full: pick(
                locale,
                "A broadcast list can have up to {max} recipients.",
                "Daftar siaran dapat memiliki hingga {max} penerima.",
            ),
            discard_title: pick(locale, "Discard changes?", "Buang perubahan?"),
            discard_body: pick(
                locale,
                "Your picks on this page will be lost.",
                "Pilihan Anda di halaman ini akan hilang.",
            ),
            report_contact: pick(locale, "Report contact", "Laporkan kontak"),
            block_body: pick(
                locale,
                "Blocked contacts will no longer be able to call you or send you messages. This contact will not be notified.",
                "Kontak yang diblokir tidak akan bisa lagi menelepon atau mengirim pesan kepada Anda. Kontak ini tidak akan diberi tahu.",
            ),
            unblock_body: pick(
                locale,
                "This contact will be able to call you and send you messages again.",
                "Kontak ini akan bisa menelepon dan mengirim pesan kepada Anda lagi.",
            ),
            unstar: pick(locale, "Unstar", "Hapus bintang"),
            remove_from_label: pick(locale, "Remove from label", "Hapus dari label"),
            label_no_chats: pick(
                locale,
                "No chats with this label",
                "Tidak ada chat dengan label ini",
            ),
            phone_invalid: pick(
                locale,
                "Enter a valid phone number.",
                "Masukkan nomor telepon yang valid.",
            ),
            next: pick(locale, "Next", "Berikutnya"),
            create_group: pick(locale, "Create group", "Buat grup"),
            loading: pick(locale, "Loading...", "Memuat..."),
            retry: pick(locale, "Retry", "Coba lagi"),
            session_only_starred: pick(
                locale,
                "Showing this session only. Older starred messages are not included.",
                "Hanya menampilkan sesi ini. Pesan berbintang lama tidak termasuk.",
            ),
        }
    }
}

/// One line with no catalog key yet, in the locale
/// asked for: WhatsApp's own wording in both, kept
/// side by side so the pair cannot drift apart.
fn pick(locale: Locale, en: &'static str, id: &'static str) -> &'static str {
    match locale {
        Locale::En => en,
        Locale::Id => id,
    }
}

/// Fills `{name}`-style placeholders in a [`Strings`] line,
/// the same one-pass rule as `i18n::tf`.
fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else { break };
        let name = &rest[open + 1..open + close];
        match values.iter().find(|(candidate, _)| *candidate == name) {
            Some((_, value)) => {
                out.push_str(&rest[..open]);
                out.push_str(value);
                rest = &rest[open + close + 1..];
            }
            None => {
                out.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

// ----------------------------------------------------------------
// Pure helpers: sections, lookup classification, caps
// ----------------------------------------------------------------

/// The alphabetical section a contact files under: the
/// first letter of the name, uppercased, or `#` for a name
/// that starts with a digit or a symbol (the egui
/// `new_chat_section_key`).
#[must_use]
pub fn section_key(name: &str) -> char {
    match name.trim().chars().next() {
        Some(first) if first.is_alphabetic() => first.to_uppercase().next().unwrap_or('#'),
        _ => '#',
    }
}

/// Contacts in picker order under a query: unblocked only,
/// matching only, alphabetical case-folded with the raw
/// name breaking fold ties, grouped into letter sections in
/// section order (`#` last, where WhatsApp files it). The
/// one ordering every picker-shaped page shares, so the
/// group and broadcast lists cannot drift from the picker.
#[must_use]
pub fn sectioned_contacts<'a>(
    contacts: &'a [Contact],
    query: &str,
) -> Vec<(char, Vec<&'a Contact>)> {
    let mut hits: Vec<&Contact> =
        contacts.iter().filter(|contact| !contact.blocked && contact.matches(query)).collect();
    hits.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.id.cmp(&b.id))
    });
    let mut sections: Vec<(char, Vec<&Contact>)> = Vec::new();
    for contact in hits {
        let key = section_key(&contact.name);
        match sections.iter_mut().find(|(section, _)| *section == key) {
            Some((_, rows)) => rows.push(contact),
            None => sections.push((key, vec![contact])),
        }
    }
    sections.sort_by_key(|(key, _)| (*key == '#', *key));
    sections
}

/// The flat picker order under a query, sections dissolved:
/// the keyboard highlight walks this list.
#[must_use]
pub fn visible_contacts<'a>(contacts: &'a [Contact], query: &str) -> Vec<&'a Contact> {
    sectioned_contacts(contacts, query).into_iter().flat_map(|(_, rows)| rows).collect()
}

/// What a picker query asks to look up when it is not (only)
/// a contact search: a phone number to resolve, or an
/// `@username` to resolve. `None` is a plain search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookupQuery {
    /// Digits as typed, formatting stripped, a leading `00`
    /// folded to the international form.
    Phone(String),
    /// The handle without its `@`, lowercased.
    Username(String),
}

/// Classifies a picker query. A leading `@` with a
/// handle-shaped rest is a username lookup; a query of
/// nothing but phone punctuation with at least
/// [`PHONE_NATIONAL_MIN`] digits is a number lookup;
/// anything else is a contact search and earns no lookup
/// row. The native picker resolves both inline, so the row
/// stands under the search pill, never in a dialog.
#[must_use]
pub fn classify_query(query: &str) -> Option<LookupQuery> {
    let query = query.trim();
    if let Some(handle) = query.strip_prefix('@') {
        let handle = handle.trim().to_lowercase();
        let shaped = (3..=30).contains(&handle.chars().count())
            && handle.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_'));
        return shaped.then_some(LookupQuery::Username(handle));
    }
    let phone_shaped = !query.is_empty()
        && query
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '(' | ')' | '.'));
    if !phone_shaped {
        return None;
    }
    let digits: String = query.chars().filter(char::is_ascii_digit).collect();
    if digits.len() < PHONE_NATIONAL_MIN || digits.len() > PHONE_DIGITS_MAX + 2 {
        return None;
    }
    let digits = digits.strip_prefix("00").map_or(digits.clone(), str::to_owned);
    (digits.len() <= PHONE_DIGITS_MAX).then_some(LookupQuery::Phone(digits))
}

/// Truncates a group subject to [`GROUP_SUBJECT_MAX`]
/// characters, on a character boundary (the egui rule).
pub fn truncate_subject(value: &mut String) {
    if value.chars().count() > GROUP_SUBJECT_MAX {
        *value = value.chars().take(GROUP_SUBJECT_MAX).collect();
    }
}

/// The characters a group subject may still take; floors
/// at zero on an over-limit draft the field has not
/// truncated yet.
#[must_use]
pub fn subject_remaining(value: &str) -> usize {
    GROUP_SUBJECT_MAX.saturating_sub(value.chars().count())
}

/// The composed international number for the contact form:
/// the selected country's dial code plus the national
/// digits, a national trunk `0` dropped where the dial code
/// is not `1` (the NANP keeps its area code whole). `None`
/// when the national part is too short or the composed
/// number crosses the E.164 ceiling.
#[must_use]
pub fn composed_phone(dial: &str, national: &str) -> Option<String> {
    let dial: String = dial.chars().filter(char::is_ascii_digit).collect();
    let mut digits: String = national.chars().filter(char::is_ascii_digit).collect();
    if dial.is_empty() || digits.len() < PHONE_NATIONAL_MIN {
        return None;
    }
    if dial != "1" {
        if let Some(stripped) = digits.strip_prefix('0') {
            digits = stripped.to_owned();
        }
    }
    let composed = format!("{dial}{digits}");
    (composed.len() <= PHONE_DIGITS_MAX).then_some(composed)
}

// ----------------------------------------------------------------
// Drafts and standing outcomes
// ----------------------------------------------------------------

/// Where a picker lookup stands. The outcomes stay distinct
/// in the state itself: a check in flight, a definitive
/// not-on-WhatsApp answer, a username key demanded, and a
/// failed lookup (an error, never reported as not found),
/// the egui contract. Each variant carries the exact input
/// it answers, so a late outcome for an abandoned query
/// cannot move the panel.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Lookup {
    /// No lookup standing.
    #[default]
    Idle,
    /// A number check in flight, digits as classified.
    CheckingPhone(String),
    /// A username check in flight, handle without `@`.
    CheckingUsername(String),
    /// The server answered: this number is not on WhatsApp.
    PhoneNotFound(String),
    /// The server answered: no account uses this username.
    UsernameNotFound(String),
    /// The account exists but demands its username key.
    UsernameKeyRequired(String),
    /// The lookup failed, in user words, shown inline.
    Failed(String),
}

impl Lookup {
    /// Whether a check is in flight; the lookup row paints
    /// its checking line and refuses a second dispatch.
    #[must_use]
    pub const fn is_checking(&self) -> bool {
        matches!(self, Lookup::CheckingPhone(_) | Lookup::CheckingUsername(_))
    }
}

/// The new-contact form's draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactDraft {
    /// First name; the display name derives from it.
    pub first_name: String,
    /// Last name, optional in the native form.
    pub last_name: String,
    /// ISO code of the selected country; empty until the
    /// caller seeds it (the locale's country) or the user
    /// picks one.
    pub country_iso: String,
    /// The national number as typed, after the dial code.
    pub phone_national: String,
    /// Sync the contact to the phone's address book too
    /// (the form's switch, on by default natively).
    pub sync_to_phone: bool,
    /// A save is in flight; the form paints its saving line
    /// and refuses a second dispatch.
    pub saving: bool,
    /// The save failed, in user words, shown inline.
    pub save_error: Option<String>,
}

impl Default for ContactDraft {
    fn default() -> Self {
        Self {
            first_name: String::new(),
            last_name: String::new(),
            country_iso: String::new(),
            phone_national: String::new(),
            sync_to_phone: true,
            saving: false,
            save_error: None,
        }
    }
}

impl ContactDraft {
    /// The display name the save carries: first and last,
    /// trimmed, one space between.
    #[must_use]
    pub fn display_name(&self) -> String {
        let first = self.first_name.trim();
        let last = self.last_name.trim();
        if last.is_empty() {
            first.to_owned()
        } else if first.is_empty() {
            last.to_owned()
        } else {
            format!("{first} {last}")
        }
    }

    /// Why the form cannot save yet, against the selected
    /// country's dial code; `None` when it can. The name
    /// rule is the catalog's own line; the phone rule is
    /// the module's.
    #[must_use]
    pub fn validation_error(&self, dial: Option<&str>) -> Option<ContactError> {
        if self.first_name.trim().is_empty() {
            return Some(ContactError::NameRequired);
        }
        match dial {
            Some(dial) if composed_phone(dial, &self.phone_national).is_some() => None,
            _ => Some(ContactError::PhoneInvalid),
        }
    }
}

/// Splits an international number into the country its
/// dial code names and the national remainder, for the
/// contact form's Country row and national field: the
/// egui `split_international` whole. The match is the
/// longest dial code in the shared country table that
/// prefixes the number's digits; a shared zone code
/// names the locale's own country when it is among
/// them, then the zone's main country, then the
/// table's first. A number no dial code prefixes (or
/// no digits at all) splits as the locale's country
/// with every digit national.
#[must_use]
pub fn split_international(number: &str) -> (&'static core::countries::Country, String) {
    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
    let mut best: Option<&'static core::countries::Country> = None;
    for country in core::countries::COUNTRIES {
        if digits.starts_with(country.dial)
            && best.is_none_or(|b| country.dial.len() > b.dial.len())
        {
            best = Some(country);
        }
    }
    let Some(head) = best else {
        return (core::countries::default_country(), digits);
    };
    let zone: Vec<&'static core::countries::Country> =
        core::countries::COUNTRIES.iter().filter(|c| c.dial == head.dial).collect();
    let chosen = if zone.len() == 1 {
        head
    } else {
        const ZONE_MAIN: &[(&str, &str)] = &[
            ("1", "US"),
            ("7", "RU"),
            ("39", "IT"),
            ("44", "GB"),
            ("47", "NO"),
            ("61", "AU"),
            ("358", "FI"),
        ];
        let local = core::countries::default_country();
        zone.iter()
            .copied()
            .find(|c| c.iso == local.iso)
            .or_else(|| {
                ZONE_MAIN
                    .iter()
                    .find(|(dial, _)| *dial == head.dial)
                    .and_then(|(_, iso)| zone.iter().copied().find(|c| c.iso == *iso))
            })
            .unwrap_or(head)
    };
    (chosen, digits[chosen.dial.len()..].to_owned())
}

/// Why the contact form cannot save yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContactError {
    /// No first name (`chats.save_name_required`).
    NameRequired,
    /// No usable number under the selected country.
    PhoneInvalid,
}

/// The new-group draft: picks in pick order, the subject,
/// and the create's standing outcome.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GroupDraft {
    /// Picked participant identities, in pick order. The
    /// create addresses each through `Contact::address`.
    pub participants: Vec<String>,
    /// The group subject as typed, capped at
    /// [`GROUP_SUBJECT_MAX`] characters by the setter.
    pub subject: String,
    /// A picture was picked for the group; the bytes live
    /// with the caller, the circle paints the picked state.
    pub picture_picked: bool,
    /// A create is in flight; the create disc refuses a
    /// second dispatch.
    pub creating: bool,
    /// The create failed, in user words, shown inline on
    /// the info page (a failed create keeps the page open).
    pub error: Option<String>,
}

impl GroupDraft {
    /// Whether the participant page may advance: at least
    /// one pick, the native rule.
    #[must_use]
    pub fn can_advance(&self) -> bool {
        !self.participants.is_empty()
    }

    /// Whether the info page may create: picks standing, a
    /// subject typed, no create already in flight.
    #[must_use]
    pub fn can_create(&self) -> bool {
        self.can_advance() && !self.subject.trim().is_empty() && !self.creating
    }

    /// Whether the draft holds work worth guarding on exit.
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        !self.participants.is_empty() || !self.subject.trim().is_empty() || self.picture_picked
    }
}

/// The broadcast recipient draft. `list_id` is `None` for a
/// fresh list and `Some` when editing an existing list's
/// recipients; the save verb differs, the picker does not.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BroadcastDraft {
    /// The list being edited; `None` creates.
    pub list_id: Option<String>,
    /// Picked recipient identities, in pick order.
    pub recipients: Vec<String>,
    /// A save is in flight.
    pub saving: bool,
    /// The save failed, in user words, shown inline.
    pub error: Option<String>,
}

impl BroadcastDraft {
    /// Whether the recipient page may save: at least one
    /// recipient, no save already in flight.
    #[must_use]
    pub fn can_save(&self) -> bool {
        !self.recipients.is_empty() && !self.saving
    }

    /// Whether the draft holds work worth guarding on exit.
    /// An edit that changed nothing still guards: the module
    /// does not diff against the caller's list.
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        !self.recipients.is_empty() || self.list_id.is_some()
    }
}

/// A confirmation standing over the panel. Confirming
/// closes the dialog while the caller runs the step the
/// variant names (the `search` contract); cancelling only
/// closes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirm {
    /// Block one contact; `report` is the dialog's report
    /// checkbox, toggled in place.
    Block {
        /// Contact identity to block.
        id: String,
        /// Display name for the title.
        name: String,
        /// Also report the contact.
        report: bool,
    },
    /// Unblock one contact.
    Unblock {
        /// Contact identity to unblock.
        id: String,
        /// Display name for the title.
        name: String,
    },
    /// Delete one label. The chats keep existing; only the
    /// tag goes.
    DeleteLabel {
        /// Label id.
        id: String,
        /// Label name for the title.
        name: String,
    },
    /// Delete one broadcast list.
    DeleteBroadcast {
        /// List id.
        id: String,
        /// List name for the title.
        name: String,
    },
    /// Leave a guarded draft page, dropping the picks.
    /// Carries the page `Back` was heading to, so confirming
    /// lands where the user asked to go.
    DiscardDraft {
        /// Where confirming lands.
        to: NewChatPage,
    },
}

// ----------------------------------------------------------------
// Actions
// ----------------------------------------------------------------

/// One tap on the panel. [`NewChatState::apply`] settles
/// the internal ones; the rest are the caller's to run, and
/// `apply` returns `false` for exactly those.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewChatAction {
    /// Back chevron. Settles inside the module to the
    /// page's parent (asking first over a dirty guarded
    /// draft); from the picker the caller owns the exit.
    Back,
    /// Open a page directly (kebab entries, the picker's
    /// action rows). Entering a flow page starts its draft
    /// fresh, the native entry rule.
    OpenPage(NewChatPage),
    /// A search pill or text field was pressed; focus the
    /// caller's editor for the open page. `field` names
    /// which one on multi-field pages.
    FocusField(Field),
    /// The pill's clear disc.
    ClearSearch,
    /// The retry on a failed load.
    Retry,
    /// Open the roster chat behind a contact pick.
    OpenChat(ChatId),
    /// Message yourself.
    OpenSelfChat,
    /// Resolve a picked contact with no roster chat yet,
    /// by identity; the caller runs the number lookup and
    /// reports through the `settle_lookup_*` methods.
    ResolveContact(String),
    /// Run the lookup row's number or username check.
    RunLookup(LookupQuery),
    /// Save the contact form. The caller reads the draft
    /// off the state and reports through `settle_save_*`.
    SaveContact,
    /// Pick a country in the country list; settles back to
    /// the form with the selection stored.
    PickCountry(String),
    /// Flip the form's sync-to-phone switch.
    ToggleSyncToPhone,
    /// Tick or untick one group participant. Refused at
    /// the cap with the refusal line standing.
    ToggleParticipant(String),
    /// Remove one picked participant from its chip.
    RemoveParticipant(String),
    /// Advance the group flow to the info page.
    GroupNext,
    /// Pick the group picture (the photo circle).
    PickGroupPicture,
    /// Create the group. The caller reads the draft off
    /// the state and reports through `settle_group_*`.
    CreateGroup,
    /// Open the New community page. The create flow lives
    /// on the Communities surface, so the caller routes
    /// there with its create page standing, the egui
    /// picker's New community door.
    NewCommunity,
    /// Open one broadcast list's chat.
    OpenBroadcast(String),
    /// Start a fresh broadcast list (the lists page's row
    /// and the picker's action row land here alike).
    NewBroadcast,
    /// Edit one list's recipients. The caller seeds the
    /// draft's current recipients through
    /// `begin_edit_broadcast` before the page paints.
    EditBroadcast(String),
    /// Ask to delete one broadcast list (confirmation).
    AskDeleteBroadcast { id: String, name: String },
    /// Tick or untick one broadcast recipient. Refused at
    /// the cap with the refusal line standing.
    ToggleRecipient(String),
    /// Remove one picked recipient from its chip.
    RemoveRecipient(String),
    /// Save the broadcast draft (create or edit). The
    /// caller reads it off the state and reports through
    /// `settle_broadcast_*`.
    SaveBroadcast,
    /// Create a label (the labels page's row and disc).
    NewLabel,
    /// Edit one label; the caller seeds the editor draft
    /// through `begin_edit_label`.
    EditLabel(String),
    /// Open one label's chats.
    OpenLabel(String),
    /// Ask to delete one label (confirmation).
    AskDeleteLabel { id: String, name: String },
    /// Remove one chat from the open label.
    RemoveFromLabel { label_id: String, chat_id: ChatId },
    /// Pick a color swatch in the label editor.
    PickLabelColor(i32),
    /// Save the label editor's draft.
    SaveLabel,
    /// Jump to a starred message.
    OpenMessage { chat_id: ChatId, message_id: MessageId },
    /// Unstar one starred message.
    Unstar { chat_id: ChatId, message_id: MessageId },
    /// Block a contact (the blocked page's add row drills
    /// into the block picker).
    BlockContact,
    /// Ask to block one contact (confirmation, with the
    /// report checkbox).
    AskBlock { id: String, name: String },
    /// Flip the block dialog's report checkbox.
    ToggleReport,
    /// Ask to unblock one contact (confirmation).
    AskUnblock { id: String, name: String },
    /// Confirm the standing dialog; the caller runs the
    /// step the [`Confirm`] variant names.
    Confirm,
    /// Cancel the standing dialog.
    CancelConfirm,
}

/// Which text field a focus request names, on the pages
/// that carry more than the search pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    /// The open page's search pill.
    Search,
    /// Contact form: first name.
    FirstName,
    /// Contact form: last name.
    LastName,
    /// Contact form: national number.
    Phone,
    /// Group info: the subject.
    GroupSubject,
    /// Label editor: the name.
    LabelName,
}

/// The handler the caller wires through `Context::listener`.
pub type NewChatHandler<T> = fn(&mut T, NewChatAction, &mut Context<T>);

// ----------------------------------------------------------------
// State
// ----------------------------------------------------------------

/// The panel's whole standing state. One query buffer per
/// searching page, so two pages never fight over one
/// buffer (the egui rule); drafts live beside them and are
/// reset by the entry transitions, never by closing alone.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NewChatState {
    /// The open page.
    pub page: NewChatPage,
    /// Picker search text.
    pub picker_query: String,
    /// Participant picker search text.
    pub group_query: String,
    /// Recipient picker search text.
    pub broadcast_query: String,
    /// Country list search text.
    pub country_query: String,
    /// Labels page search text.
    pub labels_query: String,
    /// Starred page search text.
    pub starred_query: String,
    /// Blocked and block-picker search text, shared: the
    /// picker is the blocked page's drill-in, and WhatsApp
    /// keeps the term across the step.
    pub blocked_query: String,
    /// Keyboard highlight over the open page's rows.
    pub highlight: usize,
    /// The picker lookup's standing outcome.
    pub lookup: Lookup,
    /// The contact form draft.
    pub contact: ContactDraft,
    /// The group draft.
    pub group: GroupDraft,
    /// The broadcast draft.
    pub broadcast: BroadcastDraft,
    /// The label editor draft.
    pub label_draft: LabelDraft,
    /// A cap refusal or page notice standing inline (the
    /// group/broadcast full lines); cleared by the next
    /// successful pick or page move.
    pub notice: Option<String>,
    /// The confirmation standing over the panel, if any.
    pub confirm: Option<Confirm>,
    /// Scroll positions of the virtualized flat lists
    /// (labels, one label's chats, blocked), kept across
    /// frames for `uniform_list`.
    pub labels_scroll: crate::r#virtual::ListScroll,
    /// One label's chats list scroll position.
    pub label_chats_scroll: crate::r#virtual::ListScroll,
    /// Blocked list scroll position.
    pub blocked_scroll: crate::r#virtual::ListScroll,
}

impl NewChatState {
    /// A fresh panel on the picker.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The open page's query buffer, when it searches.
    #[must_use]
    pub fn query(&self) -> &str {
        match self.page {
            NewChatPage::Picker => &self.picker_query,
            NewChatPage::GroupParticipants => &self.group_query,
            NewChatPage::BroadcastRecipients => &self.broadcast_query,
            NewChatPage::CountryPicker => &self.country_query,
            NewChatPage::Labels | NewChatPage::LabelChats(_) => &self.labels_query,
            NewChatPage::Starred => &self.starred_query,
            NewChatPage::Blocked | NewChatPage::BlockPicker => &self.blocked_query,
            NewChatPage::ContactForm
            | NewChatPage::GroupInfo
            | NewChatPage::BroadcastLists
            | NewChatPage::LabelEditor(_) => "",
        }
    }

    fn query_mut(&mut self) -> Option<&mut String> {
        match self.page {
            NewChatPage::Picker => Some(&mut self.picker_query),
            NewChatPage::GroupParticipants => Some(&mut self.group_query),
            NewChatPage::BroadcastRecipients => Some(&mut self.broadcast_query),
            NewChatPage::CountryPicker => Some(&mut self.country_query),
            NewChatPage::Labels | NewChatPage::LabelChats(_) => Some(&mut self.labels_query),
            NewChatPage::Starred => Some(&mut self.starred_query),
            NewChatPage::Blocked | NewChatPage::BlockPicker => Some(&mut self.blocked_query),
            NewChatPage::ContactForm
            | NewChatPage::GroupInfo
            | NewChatPage::BroadcastLists
            | NewChatPage::LabelEditor(_) => None,
        }
    }

    /// Feeds typed search text for the open page. Editing
    /// the picker query abandons any standing lookup
    /// outcome: the answer belonged to the old input.
    pub fn set_query(&mut self, query: impl Into<String>) {
        if self.page == NewChatPage::Picker {
            self.lookup = Lookup::Idle;
        }
        if let Some(buffer) = self.query_mut() {
            *buffer = query.into();
        }
        self.highlight = 0;
    }

    /// Feeds the contact form's fields as typed.
    pub fn set_first_name(&mut self, value: impl Into<String>) {
        self.contact.first_name = value.into();
        self.contact.save_error = None;
    }

    /// Feeds the contact form's last name as typed.
    pub fn set_last_name(&mut self, value: impl Into<String>) {
        self.contact.last_name = value.into();
    }

    /// Feeds the contact form's national number as typed.
    pub fn set_phone_national(&mut self, value: impl Into<String>) {
        self.contact.phone_national = value.into();
        self.contact.save_error = None;
    }

    /// Feeds the group subject as typed, capped at the
    /// native limit on a character boundary.
    pub fn set_group_subject(&mut self, value: impl Into<String>) {
        self.group.subject = value.into();
        truncate_subject(&mut self.group.subject);
        self.group.error = None;
    }

    /// Feeds the label editor's name as typed.
    pub fn set_label_name(&mut self, value: impl Into<String>) {
        self.label_draft.name = value.into();
        crate::business::cap_label_name(&mut self.label_draft.name);
    }

    /// Seeds the contact form from a number the picker
    /// handed over (the lookup row's number, a profile
    /// panel): the national part stands in the form and
    /// the caller seeds the country. Opens the form.
    pub fn begin_contact_form(&mut self, national: impl Into<String>) {
        self.contact = ContactDraft {
            phone_national: national.into(),
            country_iso: self.contact.country_iso.clone(),
            ..ContactDraft::default()
        };
        self.page = NewChatPage::ContactForm;
        self.highlight = 0;
        self.notice = None;
    }

    /// Seeds the contact form from a shared contact
    /// card: the card's name stands as the first name
    /// and its number splits into the country its dial
    /// code names and the national remainder, the egui
    /// `ContactAdd` landing. Nothing saves until the
    /// form's own Save runs. Opens the form.
    pub fn begin_contact_card(&mut self, name: &str, phone: &str) {
        let (country, national) = split_international(phone);
        self.contact = ContactDraft {
            first_name: name.trim().to_owned(),
            country_iso: country.iso.to_owned(),
            phone_national: national,
            ..ContactDraft::default()
        };
        self.page = NewChatPage::ContactForm;
        self.highlight = 0;
        self.notice = None;
    }

    /// Seeds the broadcast draft for editing one list: the
    /// caller supplies the standing recipients, the page
    /// opens on the recipient picker.
    pub fn begin_edit_broadcast(&mut self, list_id: impl Into<String>, recipients: Vec<String>) {
        self.broadcast = BroadcastDraft {
            list_id: Some(list_id.into()),
            recipients,
            saving: false,
            error: None,
        };
        self.broadcast_query.clear();
        self.page = NewChatPage::BroadcastRecipients;
        self.highlight = 0;
        self.notice = None;
    }

    /// Seeds the label editor for one label and opens it.
    pub fn begin_edit_label(&mut self, label: &Label) {
        self.label_draft =
            LabelDraft { id: Some(label.id.clone()), name: label.name.clone(), color: label.color };
        self.page = NewChatPage::LabelEditor(Some(label.id.clone()));
        self.highlight = 0;
    }

    /// Whether a participant identity stands picked.
    #[must_use]
    pub fn is_participant(&self, id: &str) -> bool {
        self.group.participants.iter().any(|picked| picked == id)
    }

    /// Whether a recipient identity stands picked.
    #[must_use]
    pub fn is_recipient(&self, id: &str) -> bool {
        self.broadcast.recipients.iter().any(|picked| picked == id)
    }

    /// Toggles one pick under a cap. Returns whether the
    /// toggle landed; a refused pick at the cap leaves the
    /// selection untouched and stands the refusal notice.
    fn toggle_pick(
        picks: &mut Vec<String>,
        id: &str,
        cap: usize,
        refusal: String,
        notice: &mut Option<String>,
    ) -> bool {
        if let Some(pos) = picks.iter().position(|picked| picked == id) {
            picks.remove(pos);
            *notice = None;
            true
        } else if picks.len() >= cap {
            *notice = Some(refusal);
            false
        } else {
            picks.push(id.to_owned());
            *notice = None;
            true
        }
    }

    /// Moves to a page, running the entry bookkeeping:
    /// flow entries start their draft fresh, the highlight
    /// resets, a standing notice falls. The group-info
    /// page is the one entry that keeps its draft, because
    /// it is the same flow's second page.
    fn enter(&mut self, page: NewChatPage) {
        match &page {
            NewChatPage::GroupParticipants => {
                if self.page != NewChatPage::GroupInfo {
                    self.group = GroupDraft::default();
                    self.group_query.clear();
                }
            }
            NewChatPage::ContactForm => {
                if self.page != NewChatPage::CountryPicker {
                    let country_iso = self.contact.country_iso.clone();
                    self.contact = ContactDraft { country_iso, ..ContactDraft::default() };
                }
            }
            NewChatPage::CountryPicker => self.country_query.clear(),
            NewChatPage::BroadcastRecipients => {
                if self.broadcast.list_id.is_none() {
                    self.broadcast = BroadcastDraft::default();
                }
                self.broadcast_query.clear();
            }
            NewChatPage::LabelEditor(None) => {
                self.label_draft = LabelDraft::default();
            }
            _ => {}
        }
        self.page = page;
        self.highlight = 0;
        self.notice = None;
    }

    /// Leaves a guarded page, dropping its draft: the
    /// confirmed discard and the clean exit share this.
    fn abandon_draft(&mut self) {
        match self.page {
            NewChatPage::GroupParticipants | NewChatPage::GroupInfo => {
                self.group = GroupDraft::default();
                self.group_query.clear();
            }
            NewChatPage::BroadcastRecipients => {
                self.broadcast = BroadcastDraft::default();
                self.broadcast_query.clear();
            }
            _ => {}
        }
    }

    fn draft_dirty(&self) -> bool {
        match self.page {
            NewChatPage::GroupParticipants | NewChatPage::GroupInfo => self.group.is_dirty(),
            NewChatPage::BroadcastRecipients => self.broadcast.is_dirty(),
            _ => false,
        }
    }
}

impl NewChatState {
    /// The pure transition for one action. Returns `true`
    /// when this module settled it and the caller only has
    /// to notify; `false` when the caller must run it
    /// (backend steps, focus, exits). State is never
    /// half-moved on a refused action, except the
    /// documented pairs: confirming closes the dialog while
    /// the caller runs the step, and a cap refusal stands
    /// its notice while the selection stays put. `strings`
    /// feeds the refusal notices, which stand in the
    /// panel's locale.
    pub fn apply(&mut self, action: &NewChatAction, strings: &Strings) -> bool {
        match action {
            NewChatAction::Back => {
                if self.confirm.is_some() {
                    self.confirm = None;
                    return true;
                }
                match self.page.parent() {
                    None => false,
                    Some(parent) => {
                        // The info page steps back into its
                        // own flow, draft intact, never a
                        // discard.
                        let guarded = self.page.guards_draft()
                            && self.page != NewChatPage::GroupInfo
                            && self.draft_dirty();
                        if guarded {
                            self.confirm = Some(Confirm::DiscardDraft { to: parent });
                        } else {
                            if self.page.guards_draft() && self.page != NewChatPage::GroupInfo {
                                self.abandon_draft();
                            }
                            if self.page == NewChatPage::ContactForm {
                                self.contact.save_error = None;
                            }
                            self.enter(parent);
                        }
                        true
                    }
                }
            }
            NewChatAction::OpenPage(page) => {
                self.enter(page.clone());
                true
            }
            NewChatAction::ClearSearch => {
                self.set_query(String::new());
                true
            }
            NewChatAction::PickCountry(iso) => {
                self.contact.country_iso.clone_from(iso);
                self.enter(NewChatPage::ContactForm);
                true
            }
            NewChatAction::ToggleSyncToPhone => {
                self.contact.sync_to_phone = !self.contact.sync_to_phone;
                true
            }
            NewChatAction::ToggleParticipant(id) => {
                let refusal =
                    fill(strings.group_full, &[("max", &GROUP_PARTICIPANTS_MAX.to_string())]);
                Self::toggle_pick(
                    &mut self.group.participants,
                    id,
                    GROUP_PARTICIPANTS_MAX,
                    refusal,
                    &mut self.notice,
                );
                true
            }
            NewChatAction::RemoveParticipant(id) => {
                self.group.participants.retain(|picked| picked != id);
                self.notice = None;
                true
            }
            NewChatAction::GroupNext => {
                if self.group.can_advance() {
                    self.enter(NewChatPage::GroupInfo);
                }
                true
            }
            NewChatAction::NewBroadcast => {
                self.broadcast = BroadcastDraft::default();
                self.enter(NewChatPage::BroadcastRecipients);
                true
            }
            NewChatAction::ToggleRecipient(id) => {
                let refusal =
                    fill(strings.broadcast_full, &[("max", &BROADCAST_RECIPIENTS_MAX.to_string())]);
                Self::toggle_pick(
                    &mut self.broadcast.recipients,
                    id,
                    BROADCAST_RECIPIENTS_MAX,
                    refusal,
                    &mut self.notice,
                );
                true
            }
            NewChatAction::RemoveRecipient(id) => {
                self.broadcast.recipients.retain(|picked| picked != id);
                self.notice = None;
                true
            }
            NewChatAction::NewLabel => {
                self.enter(NewChatPage::LabelEditor(None));
                true
            }
            NewChatAction::OpenLabel(id) => {
                self.enter(NewChatPage::LabelChats(id.clone()));
                true
            }
            NewChatAction::PickLabelColor(color) => {
                self.label_draft.color = color.rem_euclid(LABEL_COLORS);
                true
            }
            NewChatAction::BlockContact => {
                self.enter(NewChatPage::BlockPicker);
                true
            }
            NewChatAction::AskBlock { id, name } => {
                self.confirm =
                    Some(Confirm::Block { id: id.clone(), name: name.clone(), report: false });
                true
            }
            NewChatAction::ToggleReport => {
                if let Some(Confirm::Block { report, .. }) = &mut self.confirm {
                    *report = !*report;
                }
                true
            }
            NewChatAction::AskUnblock { id, name } => {
                self.confirm = Some(Confirm::Unblock { id: id.clone(), name: name.clone() });
                true
            }
            NewChatAction::AskDeleteLabel { id, name } => {
                self.confirm = Some(Confirm::DeleteLabel { id: id.clone(), name: name.clone() });
                true
            }
            NewChatAction::AskDeleteBroadcast { id, name } => {
                self.confirm =
                    Some(Confirm::DeleteBroadcast { id: id.clone(), name: name.clone() });
                true
            }
            NewChatAction::CancelConfirm => {
                self.confirm = None;
                true
            }
            NewChatAction::Confirm => match self.confirm.take() {
                // The discard is this module's own step.
                Some(Confirm::DiscardDraft { to }) => {
                    self.abandon_draft();
                    self.enter(to);
                    true
                }
                // Everything else is the caller's to run; the
                // dialog is already closed.
                Some(_) => false,
                None => true,
            },
            // The caller's steps: exits, focus, backend work.
            NewChatAction::FocusField(_)
            | NewChatAction::Retry
            | NewChatAction::OpenChat(_)
            | NewChatAction::OpenSelfChat
            | NewChatAction::ResolveContact(_)
            | NewChatAction::RunLookup(_)
            | NewChatAction::SaveContact
            | NewChatAction::PickGroupPicture
            | NewChatAction::CreateGroup
            | NewChatAction::NewCommunity
            | NewChatAction::OpenBroadcast(_)
            | NewChatAction::EditBroadcast(_)
            | NewChatAction::SaveBroadcast
            | NewChatAction::EditLabel(_)
            | NewChatAction::RemoveFromLabel { .. }
            | NewChatAction::SaveLabel
            | NewChatAction::OpenMessage { .. }
            | NewChatAction::Unstar { .. } => false,
        }
    }

    // ----------------------------------------------------
    // Outcome settling: the caller reports backend answers
    // back, each keyed to the input it answers.
    // ----------------------------------------------------

    /// A lookup dispatch starts: the checking line stands
    /// for exactly this input, replacing any older outcome.
    pub fn begin_lookup(&mut self, query: &LookupQuery) {
        self.lookup = match query {
            LookupQuery::Phone(digits) => Lookup::CheckingPhone(digits.clone()),
            LookupQuery::Username(handle) => Lookup::CheckingUsername(handle.clone()),
        };
    }

    /// The number lookup answered not-on-WhatsApp. A late
    /// answer for a number no longer standing is dropped.
    pub fn settle_phone_not_found(&mut self, digits: &str) {
        if self.lookup == Lookup::CheckingPhone(digits.to_owned()) {
            self.lookup = Lookup::PhoneNotFound(digits.to_owned());
        }
    }

    /// The username lookup answered no-such-account.
    pub fn settle_username_not_found(&mut self, handle: &str) {
        if self.lookup == Lookup::CheckingUsername(handle.to_owned()) {
            self.lookup = Lookup::UsernameNotFound(handle.to_owned());
        }
    }

    /// The username exists but demands its key.
    pub fn settle_username_key_required(&mut self, handle: &str) {
        if self.lookup == Lookup::CheckingUsername(handle.to_owned()) {
            self.lookup = Lookup::UsernameKeyRequired(handle.to_owned());
        }
    }

    /// A lookup failed, in user words. Only a standing
    /// check can fail; an idle panel ignores the report.
    pub fn settle_lookup_failed(&mut self, message: impl Into<String>) {
        if self.lookup.is_checking() {
            self.lookup = Lookup::Failed(message.into());
        }
    }

    /// A lookup resolved and the caller opened the chat:
    /// the outcome clears.
    pub fn settle_lookup_resolved(&mut self) {
        self.lookup = Lookup::Idle;
    }

    /// A contact save dispatch starts.
    pub fn begin_save_contact(&mut self) {
        self.contact.saving = true;
        self.contact.save_error = None;
    }

    /// The contact save failed; the form stays open with
    /// the error inline.
    pub fn settle_save_failed(&mut self, message: impl Into<String>) {
        self.contact.saving = false;
        self.contact.save_error = Some(message.into());
    }

    /// The contact saved; the caller closes or navigates,
    /// the draft resets for the next entry.
    pub fn settle_save_done(&mut self) {
        let country_iso = self.contact.country_iso.clone();
        self.contact = ContactDraft { country_iso, ..ContactDraft::default() };
    }

    /// A group create dispatch starts.
    pub fn begin_create_group(&mut self) {
        self.group.creating = true;
        self.group.error = None;
    }

    /// The group create failed; the info page stays open
    /// with the error inline and the draft intact.
    pub fn settle_group_failed(&mut self, message: impl Into<String>) {
        self.group.creating = false;
        self.group.error = Some(message.into());
    }

    /// The group was created; the draft resets.
    pub fn settle_group_created(&mut self) {
        self.group = GroupDraft::default();
        self.group_query.clear();
    }

    /// A broadcast save dispatch starts.
    pub fn begin_save_broadcast(&mut self) {
        self.broadcast.saving = true;
        self.broadcast.error = None;
    }

    /// The broadcast save failed; the picker stays open
    /// with the error inline and the picks intact.
    pub fn settle_broadcast_failed(&mut self, message: impl Into<String>) {
        self.broadcast.saving = false;
        self.broadcast.error = Some(message.into());
    }

    /// The broadcast list saved; the draft resets and the
    /// page returns to the lists.
    pub fn settle_broadcast_saved(&mut self) {
        self.broadcast = BroadcastDraft::default();
        self.broadcast_query.clear();
        self.page = NewChatPage::BroadcastLists;
        self.highlight = 0;
    }

    /// The label saved; the editor returns to the list.
    pub fn settle_label_saved(&mut self) {
        self.label_draft = LabelDraft::default();
        self.page = NewChatPage::Labels;
        self.highlight = 0;
    }

    // ----------------------------------------------------
    // Keyboard
    // ----------------------------------------------------

    /// The rows the keyboard highlight walks on the open
    /// page, as the actions activating them would fire.
    /// Action rows lead the picker exactly as painted; the
    /// lookup row follows them when the query classifies.
    #[must_use]
    pub fn keyboard_rows(&self, props: &NewChatProps) -> Vec<NewChatAction> {
        match &self.page {
            NewChatPage::Picker => {
                // The action rows paint only over an empty
                // query; the keyboard order mirrors the paint.
                let mut rows = Vec::new();
                if self.picker_query.trim().is_empty() {
                    rows.extend([
                        NewChatAction::OpenPage(NewChatPage::GroupParticipants),
                        NewChatAction::OpenPage(NewChatPage::ContactForm),
                        NewChatAction::NewCommunity,
                        NewChatAction::NewBroadcast,
                    ]);
                    if props.self_contact.is_some() {
                        rows.push(NewChatAction::OpenSelfChat);
                    }
                }
                if let Some(query) = classify_query(&self.picker_query) {
                    rows.push(NewChatAction::RunLookup(query));
                }
                rows.extend(visible_contacts(&props.contacts, &self.picker_query).into_iter().map(
                    |contact| match contact.chat_id {
                        Some(chat_id) => NewChatAction::OpenChat(chat_id),
                        None => NewChatAction::ResolveContact(contact.id.clone()),
                    },
                ));
                rows
            }
            NewChatPage::GroupParticipants => visible_contacts(&props.contacts, &self.group_query)
                .into_iter()
                .map(|contact| NewChatAction::ToggleParticipant(contact.id.clone()))
                .collect(),
            NewChatPage::BroadcastRecipients => {
                visible_contacts(&props.contacts, &self.broadcast_query)
                    .into_iter()
                    .map(|contact| NewChatAction::ToggleRecipient(contact.id.clone()))
                    .collect()
            }
            NewChatPage::CountryPicker => props
                .countries
                .iter()
                .filter(|country| country.matches(&self.country_query))
                .map(|country| NewChatAction::PickCountry(country.iso.clone()))
                .collect(),
            NewChatPage::BroadcastLists => props
                .broadcast_lists
                .iter()
                .map(|list| NewChatAction::OpenBroadcast(list.id.clone()))
                .collect(),
            NewChatPage::Labels => props
                .labels
                .iter()
                .filter(|label| {
                    label.name.to_lowercase().contains(&self.labels_query.trim().to_lowercase())
                })
                .map(|label| NewChatAction::OpenLabel(label.id.clone()))
                .collect(),
            NewChatPage::LabelChats(_) => {
                props.label_chats.iter().map(|chat| NewChatAction::OpenChat(chat.chat_id)).collect()
            }
            NewChatPage::Starred => props
                .starred
                .iter()
                .filter(|item| starred_matches(item, &self.starred_query))
                .map(|item| NewChatAction::OpenMessage {
                    chat_id: item.chat_id,
                    message_id: item.message_id,
                })
                .collect(),
            NewChatPage::Blocked => props
                .blocked
                .iter()
                .filter(|item| {
                    item.name.to_lowercase().contains(&self.blocked_query.trim().to_lowercase())
                })
                .map(|item| NewChatAction::AskUnblock {
                    id: item.id.clone(),
                    name: item.name.clone(),
                })
                .collect(),
            NewChatPage::BlockPicker => visible_contacts(&props.contacts, &self.blocked_query)
                .into_iter()
                .map(|contact| NewChatAction::AskBlock {
                    id: contact.id.clone(),
                    name: contact.name.clone(),
                })
                .collect(),
            NewChatPage::ContactForm | NewChatPage::GroupInfo | NewChatPage::LabelEditor(_) => {
                Vec::new()
            }
        }
    }

    /// One key on the open page. Up and Down walk the
    /// highlight with wraparound, Home and End jump, Enter
    /// or Space returns the highlighted row's action for
    /// the caller to apply or run, Escape steps back (or
    /// closes a standing confirmation). Returns the action
    /// to fire, when the key fires one; highlight moves
    /// settle inside and return `None`.
    pub fn handle_key(&mut self, key: NavKey, props: &NewChatProps) -> Option<NewChatAction> {
        let rows = self.keyboard_rows(props);
        match key {
            NavKey::Down | NavKey::PageDown => {
                if !rows.is_empty() {
                    let step = if key == NavKey::PageDown { 10 } else { 1 };
                    self.highlight = (self.highlight + step) % rows.len();
                }
                None
            }
            NavKey::Up | NavKey::PageUp => {
                if !rows.is_empty() {
                    let step = if key == NavKey::PageUp { 10 } else { 1 };
                    self.highlight = (self.highlight + rows.len() - step % rows.len()) % rows.len();
                }
                None
            }
            NavKey::Home => {
                self.highlight = 0;
                None
            }
            NavKey::End => {
                self.highlight = rows.len().saturating_sub(1);
                None
            }
            NavKey::Activate => rows.get(self.highlight).cloned(),
            NavKey::Escape => Some(NewChatAction::Back),
            NavKey::Left | NavKey::Right | NavKey::Tab | NavKey::BackTab | NavKey::Char(_) => None,
        }
    }
}

/// Whether a starred row matches the page search: body,
/// chat name and sender, case-folded.
#[must_use]
pub fn starred_matches(item: &StarredItem, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || item.body.to_lowercase().contains(&query)
        || item.chat_name.to_lowercase().contains(&query)
        || item.sender_label.as_deref().is_some_and(|sender| sender.to_lowercase().contains(&query))
}

// ----------------------------------------------------------------
// Render helpers
// ----------------------------------------------------------------

/// Row hover wash: the panel mixed toward the search rung,
/// the `chat_list` derivation (the theme table carries no
/// dedicated row-wash token, UNVERIFIED against a capture).
fn row_hover(theme: Theme) -> Color {
    theme.colors.bg_panel.mix(theme.colors.bg_search, 0.55)
}

/// A pressable row or control: id, a11y node, hover wash,
/// one action. The caller adds geometry and children.
fn pressable<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    node: a11y::A11y,
    action: NewChatAction,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Stateful<Div> {
    let hover = row_hover(theme);
    node.apply(div().id(id).cursor_pointer().hover(move |style| style.bg(hover.gpui()))).on_click(
        cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }),
    )
}

/// A round icon control: hit target, hover wash, one
/// action, the real icon asset inside. `selected` paints
/// the filled asset, for toggles that stand on.
#[allow(clippy::too_many_arguments)]
fn icon_button<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    icon: Icon,
    label: String,
    ink: Color,
    selected: bool,
    action: NewChatAction,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Stateful<Div> {
    // Icon controls nest inside pressable rows (unstar in
    // the starred card, edit and delete in a label row):
    // the tap stops here so the row under it never also
    // opens.
    a11y::button(label)
        .apply(div().id(id).cursor_pointer().hover(move |style| style.bg(row_hover(theme).gpui())))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            cx.stop_propagation();
            on_action(this, action.clone(), cx);
        }))
        .size(px(theme.layout.hit_target_min))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .child(icons::element(icon, icons::SIZE_CONTROL, ink, selected))
}

/// Avatar seat through the shared facade: the native
/// default form until this surface's model carries photos.
fn avatar(theme: Theme, name: &str, group: bool) -> AnyElement {
    let kind =
        if group { crate::avatar::AvatarKind::Group } else { crate::avatar::AvatarKind::Person };
    crate::avatar::element(theme, name, kind, None, theme.layout.avatar_list)
}

/// The accent disc an action row carries where an avatar
/// would sit: New group, New contact, New community,
/// New broadcast.
fn action_disc(theme: Theme, icon: Icon) -> Div {
    let colors = theme.colors;
    div()
        .size(px(theme.layout.avatar_list))
        .flex_none()
        .rounded_full()
        .bg(colors.accent.gpui())
        .flex()
        .items_center()
        .justify_center()
        .child(icons::element(icon, icons::SIZE_LARGE, colors.on_accent, true))
}

/// The picked check disc at a picker row's right edge. An
/// unpicked row paints nothing there, as WhatsApp does;
/// the seat is reserved either way so rows do not shift.
fn check_seat(theme: Theme, picked: bool) -> Div {
    let colors = theme.colors;
    let seat = div()
        .size(px(CHECK_DISC))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center();
    if picked {
        seat.bg(colors.accent.gpui()).child(icons::element(
            Icon::Check,
            icons::SIZE_ROW,
            colors.on_accent,
            true,
        ))
    } else {
        seat
    }
}

/// Title and subtitle lines for a row, truncating inside
/// the row instead of pushing trailing controls out.
fn row_text(theme: Theme, title: String, subtitle: Option<String>) -> Div {
    let colors = theme.colors;
    let mut text = div().flex_1().min_w(px(0.0)).flex().flex_col().child(
        div()
            .truncate()
            .text_size(px(theme.type_scale.body))
            .line_height(px(theme.type_scale.leading_body))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.text_primary.gpui())
            .child(title),
    );
    if let Some(subtitle) = subtitle.filter(|line| !line.is_empty()) {
        text = text.child(
            div()
                .truncate()
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .text_color(colors.text_secondary.gpui())
                .child(subtitle),
        );
    }
    text
}

/// The page header: back chevron, title, trailing controls
/// the page supplies. The picker itself carries no back
/// chevron inside the module; the caller owns the exit and
/// the header still paints the title seat.
#[allow(clippy::too_many_arguments)]
fn header<T: 'static>(
    theme: Theme,
    locale: Locale,
    title: String,
    subtitle: Option<String>,
    trailing: Vec<AnyElement>,
    show_back: bool,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    let colors = theme.colors;
    let mut bar = div()
        .h(px(theme.layout.header))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(theme.spacing.s2))
        .px(px(theme.spacing.s3));
    if show_back {
        bar = bar.child(icon_button(
            theme,
            "new-chat-back",
            Icon::ArrowBack,
            i18n::t("common.back", locale).to_owned(),
            colors.text_secondary,
            false,
            NewChatAction::Back,
            cx,
            on_action,
        ));
    }
    bar.child(
        a11y::heading(title.clone(), 1).apply(
            div()
                .id("new-chat-title")
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .text_size(px(theme.type_scale.title))
                        .line_height(px(theme.type_scale.leading_title))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_primary.gpui())
                        .child(title),
                )
                .when_some(subtitle, |col, line| {
                    col.child(
                        div()
                            .truncate()
                            .text_size(px(theme.type_scale.caption))
                            .line_height(px(theme.type_scale.leading_caption))
                            .text_color(colors.text_secondary.gpui())
                            .child(line),
                    )
                }),
        ),
    )
    .children(trailing)
}

/// The search pill: search glyph, the query or its
/// placeholder, the clear disc while a query stands. The
/// pill asks for focus; the caller's editor owns typing.
fn search_pill<T: 'static>(
    theme: Theme,
    locale: Locale,
    query: &str,
    placeholder: &str,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    let colors = theme.colors;
    let shown = if query.is_empty() { placeholder.to_owned() } else { query.to_owned() };
    let ink = if query.is_empty() { colors.text_faint } else { colors.text_primary };
    let mut pill = pressable(
        theme,
        "new-chat-search",
        a11y::search_input(placeholder.to_owned(), query.to_owned(), placeholder.to_owned()),
        NewChatAction::FocusField(Field::Search),
        cx,
        on_action,
    )
    .mx(px(theme.spacing.s3))
    .mb(px(theme.spacing.s2))
    .h(px(theme.layout.search_pill))
    .flex_none()
    .rounded_full()
    .bg(colors.bg_search.gpui())
    .flex()
    .items_center()
    .gap(px(theme.spacing.s2))
    .px(px(theme.spacing.s3))
    .child(icons::element_resting(Icon::Search, icons::SIZE_CONTROL, colors.text_secondary))
    .child(
        div()
            .flex_1()
            .min_w(px(0.0))
            .truncate()
            .text_size(px(theme.type_scale.body2))
            .text_color(ink.gpui())
            .child(shown),
    );
    if !query.is_empty() {
        pill = pill.child(icon_button(
            theme,
            "new-chat-search-clear",
            Icon::X,
            i18n::t("search.clear", locale).to_owned(),
            colors.text_secondary,
            false,
            NewChatAction::ClearSearch,
            cx,
            on_action,
        ));
    }
    div().flex_none().child(pill)
}

/// Stable element id seed for a section label. The fold
/// wraps on purpose: a plain `acc * 31 + b` overflows
/// `usize` for labels past about thirteen characters and
/// panics debug builds, which the contacts section header
/// proved in the batch 8 capture.
fn section_id(label: &str) -> usize {
    label.bytes().fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize))
}

/// An alphabetical or named section header.
fn section_header(theme: Theme, label: String) -> Stateful<Div> {
    a11y::heading(label.clone(), 2).apply(
        div()
            .id(("new-chat-section", section_id(&label)))
            .px(px(theme.spacing.s4))
            .pt(px(theme.spacing.s3))
            .pb(px(theme.spacing.s1))
            .text_size(px(theme.type_scale.body2))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.colors.text_secondary.gpui())
            .child(label),
    )
}

/// The inline notice line (cap refusals, lookup outcomes,
/// form errors): danger ink for failures, secondary for
/// standing information.
fn notice_line(theme: Theme, text: String, danger: bool) -> Stateful<Div> {
    let ink = if danger { theme.colors.danger } else { theme.colors.text_secondary };
    a11y::status(text.clone()).apply(
        div()
            .id("new-chat-notice")
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s2))
            .text_size(px(theme.type_scale.caption))
            .line_height(px(theme.type_scale.leading_caption))
            .text_color(ink.gpui())
            .child(text),
    )
}

/// The true empty state for a page: glyph, title, caption.
/// Distinct from the no-match line a query earns, which
/// reuses this with the search wording.
fn empty_state(theme: Theme, icon: Icon, title: String, caption: Option<String>) -> Div {
    let colors = theme.colors;
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s2))
        .px(px(theme.spacing.s6))
        .child(icons::element_resting(icon, icons::SIZE_DISPLAY, colors.text_faint))
        .child(
            div()
                .text_size(px(theme.type_scale.heading))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary.gpui())
                .child(title),
        )
        .when_some(caption, |col, line| {
            col.child(
                div()
                    .text_size(px(theme.type_scale.body2))
                    .line_height(px(theme.type_scale.leading_body2))
                    .text_color(colors.text_secondary.gpui())
                    .child(line),
            )
        })
}

/// Loading rows: blank seats on the row rhythm, never the
/// empty text (native has no skeleton).
fn loading_rows(theme: Theme, strings: &Strings) -> Div {
    let mut col = div().flex_1().flex().flex_col().child(
        a11y::status(strings.loading.to_owned()).apply(
            div()
                .id("new-chat-loading")
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s2))
                .text_size(px(theme.type_scale.caption))
                .text_color(theme.colors.text_secondary.gpui())
                .child(strings.loading.to_owned()),
        ),
    );
    for _ in 0..6 {
        col = col.child(
            div()
                .h(px(ROW_H))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .px(px(theme.spacing.s3))
                .child(
                    div()
                        .size(px(theme.layout.avatar_list))
                        .flex_none()
                        .rounded_full()
                        .bg(theme.colors.bg_search.gpui()),
                )
                .child(
                    div()
                        .h(px(theme.spacing.s3))
                        .w(px(160.0))
                        .rounded(px(theme.radius.tiny))
                        .bg(theme.colors.bg_search.gpui()),
                ),
        );
    }
    col
}

/// The failed-load state: the reason and its retry.
fn failed_state<T: 'static>(
    theme: Theme,
    strings: &Strings,
    reason: &str,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    let colors = theme.colors;
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s3))
        .px(px(theme.spacing.s6))
        .child(
            a11y::alert(reason.to_owned()).apply(
                div()
                    .id("new-chat-failed")
                    .text_size(px(theme.type_scale.body2))
                    .line_height(px(theme.type_scale.leading_body2))
                    .text_color(colors.text_secondary.gpui())
                    .child(reason.to_owned()),
            ),
        )
        .child(
            pressable(
                theme,
                "new-chat-retry",
                a11y::button(strings.retry.to_owned()),
                NewChatAction::Retry,
                cx,
                on_action,
            )
            .h(px(theme.layout.hit_target_min))
            .px(px(theme.spacing.s4))
            .rounded_full()
            .bg(colors.chip_active.gpui())
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(theme.type_scale.body2))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.accent.gpui())
            .child(strings.retry.to_owned()),
        )
}

/// The accent FAB at the panel's bottom right: next on the
/// participant page, create on the info page, save on the
/// recipient page. Painted only while the step can run.
fn fab<T: 'static>(
    theme: Theme,
    icon: Icon,
    label: String,
    action: NewChatAction,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    let colors = theme.colors;
    div().absolute().bottom(px(theme.spacing.s4)).right(px(theme.spacing.s4)).child(
        pressable(theme, "new-chat-fab", a11y::button(label), action, cx, on_action)
            .size(px(FAB))
            .rounded_full()
            .bg(colors.accent.gpui())
            .shadow_lg()
            .flex()
            .items_center()
            .justify_center()
            .child(icons::element(icon, icons::SIZE_LARGE - 8.0, colors.on_accent, true)),
    )
}

/// One picked chip: avatar, name, the remove disc. The
/// whole chip is not the target; the disc is, with its own
/// accessible name (the egui construction).
fn pick_chip<T: 'static>(
    theme: Theme,
    locale: Locale,
    index: usize,
    contact: &Contact,
    remove: NewChatAction,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    let colors = theme.colors;
    div()
        .flex()
        .items_center()
        .gap(px(theme.spacing.s1_5))
        .pl(px(theme.spacing.s1))
        .pr(px(theme.spacing.s1))
        .py(px(theme.spacing.s1))
        .rounded_full()
        .bg(colors.bg_panel_alt.gpui())
        .child(crate::avatar::element(
            theme,
            &contact.name,
            crate::avatar::AvatarKind::Person,
            None,
            CHIP_AVATAR,
        ))
        .child(
            div()
                .max_w(px(180.0))
                .truncate()
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_primary.gpui())
                .child(contact.name.clone()),
        )
        .child(icon_button(
            theme,
            ("new-chat-chip-remove", index),
            Icon::X,
            i18n::tf("common.remove_named", locale, &[("name", &contact.name)]),
            colors.text_secondary,
            false,
            remove,
            cx,
            on_action,
        ))
}

/// The picked chips wrap, standing only while picks stand.
fn chips_wrap<T: 'static>(
    theme: Theme,
    locale: Locale,
    props: &NewChatProps,
    picks: &[String],
    remove: fn(String) -> NewChatAction,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Option<Div> {
    if picks.is_empty() {
        return None;
    }
    let mut wrap = div()
        .flex()
        .flex_wrap()
        .gap(px(theme.spacing.s2))
        .px(px(theme.spacing.s3))
        .pb(px(theme.spacing.s2));
    for (index, id) in picks.iter().enumerate() {
        if let Some(contact) = props.contact(id) {
            wrap = wrap.child(pick_chip(
                theme,
                locale,
                index,
                contact,
                remove(id.clone()),
                cx,
                on_action,
            ));
        }
    }
    Some(wrap)
}

// ----------------------------------------------------------------
// Contact rows and the picker
// ----------------------------------------------------------------

/// How a contact row behaves on the page painting it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowMode {
    /// The picker: a tap opens or resolves the chat.
    Open,
    /// A multi-pick page: a tap toggles the pick, the
    /// check disc stands on picked rows.
    Pick,
    /// The block picker: a tap asks to block.
    Block,
}

/// One contact row: avatar, name, the About line under it,
/// and the mode's trailing seat. `position` and `size`
/// carry the list place for assistive technology;
/// `highlighted` is the keyboard's standing row.
#[allow(clippy::too_many_arguments)]
fn contact_row<T: 'static>(
    theme: Theme,
    contact: &Contact,
    mode: RowMode,
    picked: bool,
    highlighted: bool,
    position: usize,
    size: usize,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Stateful<Div> {
    let action = match mode {
        RowMode::Open => match contact.chat_id {
            Some(chat_id) => NewChatAction::OpenChat(chat_id),
            None => NewChatAction::ResolveContact(contact.id.clone()),
        },
        // The pick pages pass their own toggle through
        // `pick_contact_row`; this arm is the group default.
        RowMode::Pick => NewChatAction::ToggleParticipant(contact.id.clone()),
        RowMode::Block => {
            NewChatAction::AskBlock { id: contact.id.clone(), name: contact.name.clone() }
        }
    };
    contact_row_with(
        theme,
        contact,
        action,
        picked,
        highlighted,
        position,
        size,
        mode,
        cx,
        on_action,
    )
}

/// A multi-pick contact row with the page's toggle action.
#[allow(clippy::too_many_arguments)]
fn pick_contact_row<T: 'static>(
    theme: Theme,
    contact: &Contact,
    action: NewChatAction,
    picked: bool,
    highlighted: bool,
    position: usize,
    size: usize,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Stateful<Div> {
    contact_row_with(
        theme,
        contact,
        action,
        picked,
        highlighted,
        position,
        size,
        RowMode::Pick,
        cx,
        on_action,
    )
}

#[allow(clippy::too_many_arguments)]
fn contact_row_with<T: 'static>(
    theme: Theme,
    contact: &Contact,
    action: NewChatAction,
    picked: bool,
    highlighted: bool,
    position: usize,
    size: usize,
    mode: RowMode,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Stateful<Div> {
    let label = if contact.about.is_empty() {
        contact.name.clone()
    } else {
        format!("{}, {}", contact.name, contact.about)
    };
    let node = match mode {
        RowMode::Pick => {
            a11y::checkbox(label, a11y::TriState::from_bool(picked)).with_position(position, size)
        }
        RowMode::Open | RowMode::Block => a11y::list_item(label, highlighted, position, size),
    };
    let mut row = pressable(theme, ("new-chat-contact", position), node, action, cx, on_action)
        .h(px(ROW_H))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .px(px(theme.spacing.s3))
        .child(avatar(theme, &contact.name, false))
        .child(row_text(theme, contact.name.clone(), Some(contact.about.clone())));
    if mode == RowMode::Pick {
        row = row.child(check_seat(theme, picked));
    }
    if highlighted {
        row = row.bg(row_hover(theme).gpui());
    }
    row
}

/// One action row of the picker: accent disc, label, the
/// native entry construction.
fn action_row<T: 'static>(
    theme: Theme,
    id: &'static str,
    icon: Icon,
    label: String,
    action: NewChatAction,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Stateful<Div> {
    pressable(theme, id, a11y::button(label.clone()), action, cx, on_action)
        .h(px(ACTION_ROW_H))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .px(px(theme.spacing.s3))
        .child(action_disc(theme, icon))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(theme.type_scale.body))
                .line_height(px(theme.type_scale.leading_body))
                .text_color(theme.colors.text_primary.gpui())
                .child(label),
        )
}

/// The lookup row under the search pill, and the standing
/// outcome line beneath it. The row paints only while the
/// query classifies; a checking lookup paints its progress
/// line instead of offering a second dispatch.
fn lookup_block<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &NewChatState,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Option<Div> {
    let mut col = div().flex_none().flex().flex_col();
    let mut painted = false;
    if let Some(query) = classify_query(&state.picker_query) {
        if !state.lookup.is_checking() {
            let label = match &query {
                LookupQuery::Phone(digits) => {
                    format!("{} +{digits}", strings.enter_phone_start)
                }
                LookupQuery::Username(handle) => i18n::tf(
                    "chats.message_username",
                    locale,
                    &[("username", &format!("@{handle}"))],
                ),
            };
            col = col.child(action_row(
                theme,
                "new-chat-lookup",
                Icon::ChatPlus,
                label,
                NewChatAction::RunLookup(query),
                cx,
                on_action,
            ));
            painted = true;
        }
    }
    let outcome = match &state.lookup {
        Lookup::Idle => None,
        Lookup::CheckingPhone(_) => Some((strings.checking_number.to_owned(), false)),
        Lookup::CheckingUsername(_) => Some((strings.checking_username.to_owned(), false)),
        Lookup::PhoneNotFound(digits) => Some((
            i18n::tf("chats.not_on_whatsapp", locale, &[("phone", &format!("+{digits}"))]),
            true,
        )),
        Lookup::UsernameNotFound(handle) => {
            Some((fill(strings.username_not_found, &[("username", &format!("@{handle}"))]), true))
        }
        Lookup::UsernameKeyRequired(handle) => Some((
            fill(strings.username_key_required, &[("username", &format!("@{handle}"))]),
            true,
        )),
        Lookup::Failed(message) => Some((message.clone(), true)),
    };
    if let Some((line, danger)) = outcome {
        col = col.child(notice_line(theme, line, danger));
        painted = true;
    }
    painted.then_some(col)
}

/// The sectioned contact list shared by the picker and the
/// pick pages. `row` builds one row from the contact, its
/// flat position and the flat size; the keyboard highlight
/// index counts the same flat order.
fn contact_list<T: 'static>(
    theme: Theme,
    contacts: &[Contact],
    query: &str,
    highlight_offset: usize,
    highlight: usize,
    mut row: impl FnMut(&Contact, bool, usize, usize, &mut Context<T>) -> AnyElement,
    cx: &mut Context<T>,
) -> Div {
    let sections = sectioned_contacts(contacts, query);
    let size: usize = sections.iter().map(|(_, rows)| rows.len()).sum();
    let mut list = div().id("new-chat-contact-list").flex_1().overflow_y_scroll().flex().flex_col();
    let mut position = 0usize;
    for (key, rows) in sections {
        list = list.child(section_header(theme, key.to_string()));
        for contact in rows {
            let flat = highlight_offset + position;
            list = list.child(row(contact, flat == highlight, position + 1, size, cx));
            position += 1;
        }
    }
    div().flex_1().flex().flex_col().child(list)
}

/// The picker body: action rows, the lookup block, then
/// the contacts under their section, or the page's empty,
/// no-match, loading or failed state.
fn picker_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &NewChatState,
    props: &NewChatProps,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    match &props.load {
        LoadState::Loading => return loading_rows(theme, strings),
        LoadState::Failed(reason) => return failed_state(theme, strings, reason, cx, on_action),
        LoadState::Ready => {}
    }
    let query = &state.picker_query;
    let hits = visible_contacts(&props.contacts, query);
    let mut col = div().flex_1().flex().flex_col();
    if query.trim().is_empty() {
        col = col
            .child(action_row(
                theme,
                "new-chat-new-group",
                Icon::GroupAdd,
                i18n::t("chats.new_group", locale).to_owned(),
                NewChatAction::OpenPage(NewChatPage::GroupParticipants),
                cx,
                on_action,
            ))
            .child(action_row(
                theme,
                "new-chat-new-contact",
                Icon::PersonAdd,
                i18n::t("chats.new_contact_row", locale).to_owned(),
                NewChatAction::OpenPage(NewChatPage::ContactForm),
                cx,
                on_action,
            ))
            .child(action_row(
                theme,
                "new-chat-new-community",
                Icon::Communities,
                i18n::t("community.new", locale).to_owned(),
                NewChatAction::NewCommunity,
                cx,
                on_action,
            ))
            .child(action_row(
                theme,
                "new-chat-new-broadcast",
                Icon::Megaphone,
                strings.new_broadcast.to_owned(),
                NewChatAction::NewBroadcast,
                cx,
                on_action,
            ));
        if let Some((name, _phone)) = &props.self_contact {
            col = col.child(
                pressable(
                    theme,
                    "new-chat-self",
                    a11y::button(i18n::t("chats.message_yourself", locale).to_owned()),
                    NewChatAction::OpenSelfChat,
                    cx,
                    on_action,
                )
                .h(px(ROW_H))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .px(px(theme.spacing.s3))
                .child(avatar(theme, name, false))
                .child(row_text(
                    theme,
                    format!("{name} {}", i18n::t("chat.you_suffix", locale)),
                    Some(i18n::t("chats.message_yourself", locale).to_owned()),
                )),
            );
        }
    }
    if let Some(block) = lookup_block(theme, locale, strings, state, cx, on_action) {
        col = col.child(block);
    }
    if hits.is_empty() {
        if classify_query(query).is_some() || state.lookup != Lookup::Idle {
            return col;
        }
        return col.child(empty_state(
            theme,
            Icon::Person,
            i18n::t("chats.no_contacts", locale).to_owned(),
            (!query.trim().is_empty())
                .then(|| i18n::t("chats.no_match_caption", locale).to_owned()),
        ));
    }
    if query.trim().is_empty() {
        col = col.child(section_header(theme, strings.contacts_section.to_owned()));
    }
    let offset = state.keyboard_rows(props).len() - hits.len();
    col.child(contact_list(
        theme,
        &props.contacts,
        query,
        offset,
        state.highlight,
        |contact, highlighted, position, size, cx| {
            contact_row(
                theme,
                contact,
                RowMode::Open,
                false,
                highlighted,
                position,
                size,
                cx,
                on_action,
            )
            .into_any_element()
        },
        cx,
    ))
}

// ----------------------------------------------------------------
// Multi-pick pages: group participants, broadcast recipients
// ----------------------------------------------------------------

/// Which draft a multi-pick page toggles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PickKind {
    Group,
    Broadcast,
}

/// The shared multi-pick body: the counter line, the chips
/// of the standing picks, the refusal or error notice, and
/// the sectioned contact list with check discs. The FAB is
/// the caller's, because its verb differs per page.
#[allow(clippy::too_many_arguments)]
fn pick_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &NewChatState,
    props: &NewChatProps,
    kind: PickKind,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    match &props.load {
        LoadState::Loading => return loading_rows(theme, strings),
        LoadState::Failed(reason) => return failed_state(theme, strings, reason, cx, on_action),
        LoadState::Ready => {}
    }
    let (query, picks, counter) = match kind {
        PickKind::Group => (
            &state.group_query,
            &state.group.participants,
            fill(
                strings.participants_count,
                &[
                    ("count", &state.group.participants.len().to_string()),
                    ("max", &GROUP_PARTICIPANTS_MAX.to_string()),
                ],
            ),
        ),
        PickKind::Broadcast => (
            &state.broadcast_query,
            &state.broadcast.recipients,
            fill(
                strings.broadcast_count,
                &[
                    ("count", &state.broadcast.recipients.len().to_string()),
                    ("max", &BROADCAST_RECIPIENTS_MAX.to_string()),
                ],
            ),
        ),
    };
    let mut col = div().flex_1().flex().flex_col().child(
        a11y::status(counter.clone()).apply(
            div()
                .id("new-chat-pick-counter")
                .px(px(theme.spacing.s4))
                .pb(px(theme.spacing.s2))
                .text_size(px(theme.type_scale.caption))
                .text_color(theme.colors.text_secondary.gpui())
                .child(counter),
        ),
    );
    let remove: fn(String) -> NewChatAction = match kind {
        PickKind::Group => NewChatAction::RemoveParticipant,
        PickKind::Broadcast => NewChatAction::RemoveRecipient,
    };
    if let Some(chips) = chips_wrap(theme, locale, props, picks, remove, cx, on_action) {
        col = col.child(chips);
    }
    if let Some(notice) = &state.notice {
        col = col.child(notice_line(theme, notice.clone(), true));
    }
    let error = match kind {
        PickKind::Group => &state.group.error,
        PickKind::Broadcast => &state.broadcast.error,
    };
    if let Some(error) = error {
        col = col.child(notice_line(theme, error.clone(), true));
    }
    if visible_contacts(&props.contacts, query).is_empty() {
        return col.child(empty_state(
            theme,
            Icon::Person,
            i18n::t("chats.no_contacts", locale).to_owned(),
            (!query.trim().is_empty())
                .then(|| i18n::t("chats.no_match_caption", locale).to_owned()),
        ));
    }
    col.child(contact_list(
        theme,
        &props.contacts,
        query,
        0,
        state.highlight,
        |contact, highlighted, position, size, cx| {
            let picked = picks.iter().any(|id| id == &contact.id);
            let action = match kind {
                PickKind::Group => NewChatAction::ToggleParticipant(contact.id.clone()),
                PickKind::Broadcast => NewChatAction::ToggleRecipient(contact.id.clone()),
            };
            pick_contact_row(
                theme,
                contact,
                action,
                picked,
                highlighted,
                position,
                size,
                cx,
                on_action,
            )
            .into_any_element()
        },
        cx,
    ))
}

/// The group-info body: the photo circle, the subject
/// field over its baseline rule with the remaining count,
/// and the standing create error. Nothing else: the picks
/// are reviewed on the participants page, and Back returns
/// there with the draft intact.
fn group_info_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &NewChatState,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    let colors = theme.colors;
    let subject = &state.group.subject;
    let shown = if subject.is_empty() { strings.group_subject.to_owned() } else { subject.clone() };
    let ink = if subject.is_empty() { colors.text_faint } else { colors.text_primary };
    let mut col = div()
        .id("new-chat-group-info-scroll")
        .flex_1()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .items_center()
        .pt(px(theme.spacing.s6))
        .px(px(theme.spacing.s6))
        .child(
            pressable(
                theme,
                "new-chat-group-photo",
                a11y::button(strings.group_add_photo.to_owned()),
                NewChatAction::PickGroupPicture,
                cx,
                on_action,
            )
            .size(px(GROUP_PHOTO))
            .rounded_full()
            .bg(colors.bg_panel_alt.gpui())
            .flex()
            .items_center()
            .justify_center()
            .child(if state.group.picture_picked {
                icons::element(Icon::Check, icons::SIZE_DISPLAY, colors.accent, true)
            } else {
                icons::element_resting(Icon::PhotoCamera, icons::SIZE_LARGE, colors.text_secondary)
            }),
        )
        .child(
            pressable(
                theme,
                "new-chat-group-subject",
                a11y::text_input(
                    strings.group_subject.to_owned(),
                    subject.clone(),
                    strings.group_subject.to_owned(),
                ),
                NewChatAction::FocusField(Field::GroupSubject),
                cx,
                on_action,
            )
            .mt(px(theme.spacing.s6))
            .w_full()
            .flex()
            .items_center()
            .gap(px(theme.spacing.s2))
            .pb(px(theme.spacing.s2))
            .border_b_1()
            .border_color(colors.accent.gpui())
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .text_size(px(theme.type_scale.body))
                    .text_color(ink.gpui())
                    .child(shown),
            )
            .child(
                a11y::status(subject_remaining(subject).to_string()).apply(
                    div()
                        .id("new-chat-subject-remaining")
                        .flex_none()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_secondary.gpui())
                        .child(subject_remaining(subject).to_string()),
                ),
            ),
        );
    if let Some(error) = &state.group.error {
        col = col.child(notice_line(theme, error.clone(), true));
    } else if subject.trim().is_empty() {
        col = col.child(notice_line(theme, strings.group_name_required.to_owned(), false));
    }
    let _ = locale;
    div().flex_1().flex().flex_col().child(col)
}

// ----------------------------------------------------------------
// Contact form and country picker
// ----------------------------------------------------------------

/// One labeled field row of a form page: the label over
/// the value or its placeholder, the whole row asking for
/// focus. The caller's editor owns typing.
#[allow(clippy::too_many_arguments)]
fn field_row<T: 'static>(
    theme: Theme,
    id: &'static str,
    label: &str,
    value: &str,
    field: Field,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let shown = if value.is_empty() { label.to_owned() } else { value.to_owned() };
    let ink = if value.is_empty() { colors.text_faint } else { colors.text_primary };
    pressable(
        theme,
        id,
        a11y::text_input(label.to_owned(), value.to_owned(), label.to_owned()),
        NewChatAction::FocusField(field),
        cx,
        on_action,
    )
    .mx(px(theme.spacing.s4))
    .py(px(theme.spacing.s2))
    .flex()
    .flex_col()
    .gap(px(theme.spacing.half))
    .border_b_1()
    .border_color(colors.border.gpui())
    .child(
        div()
            .text_size(px(theme.type_scale.caption))
            .text_color(colors.accent.gpui())
            .child(label.to_owned()),
    )
    .child(
        div()
            .truncate()
            .text_size(px(theme.type_scale.body))
            .line_height(px(theme.type_scale.leading_body))
            .text_color(ink.gpui())
            .child(shown),
    )
}

/// The contact form body: first and last name, the country
/// row drilling into the country list, the national
/// number with the dial code standing beside it, the
/// sync-to-phone switch, and the save outcome line. The
/// header's save verb is the caller's trailing control.
fn contact_form_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &NewChatState,
    props: &NewChatProps,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    let colors = theme.colors;
    let draft = &state.contact;
    let country = props.countries.iter().find(|country| country.iso == draft.country_iso);
    let country_label = country.map_or_else(
        || strings.select_country.to_owned(),
        |country| format!("{} (+{})", country.name, country.dial),
    );
    let dial_label = country.map_or_else(String::new, |c| format!("+{}", c.dial));
    let mut col = div()
        .id("new-chat-contact-form-scroll")
        .flex_1()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pt(px(theme.spacing.s2))
        .child(field_row(
            theme,
            "new-chat-first-name",
            strings.first_name,
            &draft.first_name,
            Field::FirstName,
            cx,
            on_action,
        ))
        .child(field_row(
            theme,
            "new-chat-last-name",
            strings.last_name,
            &draft.last_name,
            Field::LastName,
            cx,
            on_action,
        ))
        .child(
            pressable(
                theme,
                "new-chat-country",
                a11y::button(format!("{}, {country_label}", strings.country)),
                NewChatAction::OpenPage(NewChatPage::CountryPicker),
                cx,
                on_action,
            )
            .mx(px(theme.spacing.s4))
            .py(px(theme.spacing.s2))
            .flex()
            .items_center()
            .gap(px(theme.spacing.s2))
            .border_b_1()
            .border_color(colors.border.gpui())
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing.half))
                    .child(
                        div()
                            .text_size(px(theme.type_scale.caption))
                            .text_color(colors.accent.gpui())
                            .child(strings.country.to_owned()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(theme.type_scale.body))
                            .text_color(colors.text_primary.gpui())
                            .child(country_label),
                    ),
            )
            .child(icons::element_resting(
                Icon::ChevronRight,
                icons::SIZE_CONTROL,
                colors.text_secondary,
            )),
        )
        .child(
            div()
                .mx(px(theme.spacing.s4))
                .py(px(theme.spacing.s2))
                .flex()
                .items_end()
                .gap(px(theme.spacing.s3))
                .border_b_1()
                .border_color(colors.border.gpui())
                .child(
                    div()
                        .flex_none()
                        .text_size(px(theme.type_scale.body))
                        .text_color(colors.text_secondary.gpui())
                        .child(dial_label),
                )
                .child(
                    pressable(
                        theme,
                        "new-chat-phone",
                        a11y::text_input(
                            strings.phone.to_owned(),
                            draft.phone_national.clone(),
                            strings.phone.to_owned(),
                        ),
                        NewChatAction::FocusField(Field::Phone),
                        cx,
                        on_action,
                    )
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing.half))
                    .child(
                        div()
                            .text_size(px(theme.type_scale.caption))
                            .text_color(colors.accent.gpui())
                            .child(strings.phone.to_owned()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(theme.type_scale.body))
                            .text_color(
                                if draft.phone_national.is_empty() {
                                    colors.text_faint
                                } else {
                                    colors.text_primary
                                }
                                .gpui(),
                            )
                            .child(if draft.phone_national.is_empty() {
                                strings.phone.to_owned()
                            } else {
                                draft.phone_national.clone()
                            }),
                    ),
                ),
        )
        .child(
            pressable(
                theme,
                "new-chat-sync",
                a11y::switch(strings.sync_contact.to_owned(), draft.sync_to_phone),
                NewChatAction::ToggleSyncToPhone,
                cx,
                on_action,
            )
            .mx(px(theme.spacing.s4))
            .py(px(theme.spacing.s3))
            .flex()
            .items_center()
            .gap(px(theme.spacing.s3))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .text_size(px(theme.type_scale.body))
                    .text_color(colors.text_primary.gpui())
                    .child(strings.sync_contact.to_owned()),
            )
            .child(switch_track(theme, draft.sync_to_phone)),
        );
    if draft.saving {
        col = col.child(notice_line(theme, strings.saving_contact.to_owned(), false));
    } else if let Some(error) = &draft.save_error {
        col = col.child(notice_line(theme, error.clone(), true));
    } else {
        match draft.validation_error(country.map(|c| c.dial.as_str())) {
            Some(ContactError::NameRequired) => {
                col = col.child(notice_line(theme, strings.save_name_required.to_owned(), false));
            }
            Some(ContactError::PhoneInvalid) if !draft.phone_national.trim().is_empty() => {
                col = col.child(notice_line(theme, strings.phone_invalid.to_owned(), true));
            }
            _ => {}
        }
    }
    let _ = locale;
    div().flex_1().flex().flex_col().child(col)
}

/// The switch track and thumb, the native geometry: a
/// pill track, accent while on, the thumb at the end it
/// names.
fn switch_track(theme: Theme, on: bool) -> Div {
    let colors = theme.colors;
    div()
        .w(px(44.0))
        .h(px(24.0))
        .flex_none()
        .rounded_full()
        .bg(if on { colors.accent } else { colors.bg_search }.gpui())
        .flex()
        .items_center()
        .px(px(theme.spacing.half))
        .when(on, |track| track.justify_end())
        .child(div().size(px(20.0)).rounded_full().bg(colors.text_primary.gpui()))
}

/// The country list body: rows of name and dial code, the
/// selected country carrying the check disc.
fn country_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &NewChatState,
    props: &NewChatProps,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    match &props.load {
        LoadState::Loading => return loading_rows(theme, strings),
        LoadState::Failed(reason) => return failed_state(theme, strings, reason, cx, on_action),
        LoadState::Ready => {}
    }
    let hits: Vec<&Country> =
        props.countries.iter().filter(|country| country.matches(&state.country_query)).collect();
    if hits.is_empty() {
        return empty_state(
            theme,
            Icon::Search,
            i18n::t("search.no_results", locale).to_owned(),
            None,
        );
    }
    let size = hits.len();
    let mut list = div().id("new-chat-country-list").flex_1().overflow_y_scroll().flex().flex_col();
    for (index, country) in hits.into_iter().enumerate() {
        let selected = country.iso == state.contact.country_iso;
        list = list.child(
            pressable(
                theme,
                ("new-chat-country", index),
                a11y::list_item(
                    format!("{}, +{}", country.name, country.dial),
                    selected,
                    index + 1,
                    size,
                ),
                NewChatAction::PickCountry(country.iso.clone()),
                cx,
                on_action,
            )
            .h(px(ACTION_ROW_H))
            .flex()
            .items_center()
            .gap(px(theme.spacing.s3))
            .px(px(theme.spacing.s4))
            .when(index == state.highlight, |row| row.bg(row_hover(theme).gpui()))
            .child(row_text(theme, country.name.clone(), Some(format!("+{}", country.dial))))
            .child(check_seat(theme, selected)),
        );
    }
    div().flex_1().flex().flex_col().child(list)
}

// ----------------------------------------------------------------
// Broadcast lists
// ----------------------------------------------------------------

/// Unread badge: the native green disc, capped the way
/// the chat list caps it.
fn unread_badge(theme: Theme, unread: u32) -> Div {
    let colors = theme.colors;
    div()
        .min_w(px(BADGE_H))
        .h(px(BADGE_H))
        .px(px(theme.spacing.s1_5))
        .rounded_full()
        .bg(colors.badge_bg.gpui())
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(theme.type_scale.caption))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors.badge_text.gpui())
        .child(if unread > 99 { "99+".to_owned() } else { unread.to_string() })
}

/// The broadcast lists body: the new-list row first, then
/// each list with its recipient count, last activity and
/// unread badge, and the edit and delete controls at the
/// edge. An account with no lists paints the native empty
/// state under the new-list row, never instead of it.
fn broadcast_lists_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &NewChatState,
    props: &NewChatProps,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    match &props.load {
        LoadState::Loading => return loading_rows(theme, strings),
        LoadState::Failed(reason) => return failed_state(theme, strings, reason, cx, on_action),
        LoadState::Ready => {}
    }
    let col = div().flex_1().flex().flex_col().child(action_row(
        theme,
        "new-chat-broadcast-new",
        Icon::Megaphone,
        strings.new_broadcast.to_owned(),
        NewChatAction::NewBroadcast,
        cx,
        on_action,
    ));
    if props.broadcast_lists.is_empty() {
        return col.child(empty_state(
            theme,
            Icon::Megaphone,
            strings.broadcast_empty.to_owned(),
            Some(strings.broadcast_empty_caption.to_owned()),
        ));
    }
    let size = props.broadcast_lists.len();
    let mut list =
        div().id("new-chat-broadcast-list").flex_1().overflow_y_scroll().flex().flex_col();
    for (index, item) in props.broadcast_lists.iter().enumerate() {
        let count = match item.recipient_count {
            Some(1) => strings.recipient_one.to_owned(),
            Some(count) => fill(strings.recipient_many, &[("count", &count.to_string())]),
            None => String::new(),
        };
        let mut row = pressable(
            theme,
            ("new-chat-broadcast", index),
            a11y::list_item(
                if count.is_empty() {
                    item.name.clone()
                } else {
                    format!("{}, {count}", item.name)
                },
                index == state.highlight,
                index + 1,
                size,
            ),
            NewChatAction::OpenBroadcast(item.id.clone()),
            cx,
            on_action,
        )
        .h(px(ROW_H))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .px(px(theme.spacing.s3))
        .when(index == state.highlight, |row| row.bg(row_hover(theme).gpui()))
        .child(avatar(theme, &item.name, true))
        .child(row_text(theme, item.name.clone(), (!count.is_empty()).then_some(count)));
        if !item.last_label.is_empty() {
            row = row.child(
                div()
                    .flex_none()
                    .text_size(px(theme.type_scale.caption))
                    .text_color(theme.colors.text_secondary.gpui())
                    .child(item.last_label.clone()),
            );
        }
        if item.unread_count > 0 {
            row = row.child(unread_badge(theme, item.unread_count));
        }
        row = row
            .child(icon_button(
                theme,
                ("new-chat-broadcast-edit", index),
                Icon::Edit,
                format!("{}: {}", strings.broadcast_edit, item.name),
                theme.colors.text_secondary,
                false,
                NewChatAction::EditBroadcast(item.id.clone()),
                cx,
                on_action,
            ))
            .child(icon_button(
                theme,
                ("new-chat-broadcast-delete", index),
                Icon::Delete,
                format!("{}: {}", strings.broadcast_delete_title, item.name),
                theme.colors.text_secondary,
                false,
                NewChatAction::AskDeleteBroadcast { id: item.id.clone(), name: item.name.clone() },
                cx,
                on_action,
            ));
        list = list.child(row);
    }
    let _ = locale;
    col.child(list)
}

// ----------------------------------------------------------------
// Labels
// ----------------------------------------------------------------

/// The label color disc a label row carries.
fn label_disc(theme: Theme, color: i32) -> Div {
    div()
        .size(px(theme.layout.avatar_list))
        .flex_none()
        .rounded_full()
        .bg(label_color(color).mix(theme.colors.bg_panel, 0.78).gpui())
        .flex()
        .items_center()
        .justify_center()
        .child(icons::element(Icon::Label, icons::SIZE_LARGE, label_color(color), true))
}

/// The labels body: the new-label row first, then each
/// label with its color disc and counted chats, the edit
/// and delete controls at the edge.
fn labels_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &NewChatState,
    props: &NewChatProps,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    match &props.load {
        LoadState::Loading => return loading_rows(theme, strings),
        LoadState::Failed(reason) => return failed_state(theme, strings, reason, cx, on_action),
        LoadState::Ready => {}
    }
    let query = state.labels_query.trim().to_lowercase();
    let hits: Vec<&Label> =
        props.labels.iter().filter(|label| label.name.to_lowercase().contains(&query)).collect();
    let col = div().flex_1().flex().flex_col().child(action_row(
        theme,
        "new-chat-label-new",
        Icon::Plus,
        i18n::t("labels.new", locale).to_owned(),
        NewChatAction::NewLabel,
        cx,
        on_action,
    ));
    if hits.is_empty() {
        return col.child(empty_state(
            theme,
            Icon::Label,
            if query.is_empty() {
                strings.labels_empty.to_owned()
            } else {
                i18n::t("search.no_results", locale).to_owned()
            },
            query.is_empty().then(|| strings.labels_empty_caption.to_owned()),
        ));
    }
    let size = hits.len();
    state.labels_scroll.reveal_highlight(state.highlight, size);
    let snapshot: Rc<[Label]> = hits.into_iter().cloned().collect::<Vec<_>>().into();
    let (strings, highlight) = (*strings, state.highlight);
    col.child(
        div().flex_1().min_h(px(0.0)).child(
            uniform_list(
                "new-chat-label-list",
                size,
                cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                    range
                        .map(|index| {
                            label_row(
                                theme,
                                locale,
                                &strings,
                                &snapshot[index],
                                index,
                                size,
                                highlight,
                                cx,
                                on_action,
                            )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(state.labels_scroll.handle())
            .size_full(),
        ),
    )
}

/// One label row on the labels page.
#[allow(clippy::too_many_arguments)]
fn label_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    label: &Label,
    index: usize,
    size: usize,
    highlight: usize,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Stateful<Div> {
    let count = i18n::plural(
        "labels.chat_count_one",
        "labels.chat_count_many",
        label.chat_count as u64,
        locale,
    );
    pressable(
        theme,
        ("new-chat-label", index),
        a11y::list_item(format!("{}, {count}", label.name), index == highlight, index + 1, size),
        NewChatAction::OpenLabel(label.id.clone()),
        cx,
        on_action,
    )
    .h(px(ROW_H))
    .flex()
    .items_center()
    .gap(px(theme.spacing.s3))
    .px(px(theme.spacing.s3))
    .when(index == highlight, |row| row.bg(row_hover(theme).gpui()))
    .child(label_disc(theme, label.color))
    .child(row_text(theme, label.name.clone(), Some(count)))
    .child(icon_button(
        theme,
        ("new-chat-label-edit", index),
        Icon::Edit,
        format!("{}: {}", strings.labels_edit, label.name),
        theme.colors.text_secondary,
        false,
        NewChatAction::EditLabel(label.id.clone()),
        cx,
        on_action,
    ))
    .child(icon_button(
        theme,
        ("new-chat-label-delete", index),
        Icon::Delete,
        format!("{}: {}", strings.labels_delete_title, label.name),
        theme.colors.text_secondary,
        false,
        NewChatAction::AskDeleteLabel { id: label.id.clone(), name: label.name.clone() },
        cx,
        on_action,
    ))
}

/// One label's chats: chat rows with the remove-from-label
/// control at the edge.
#[allow(clippy::too_many_arguments)]
fn label_chats_body<T: 'static>(
    theme: Theme,
    _locale: Locale,
    strings: &Strings,
    state: &NewChatState,
    props: &NewChatProps,
    label_id: &str,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    // Keyed per label: another label's chats open at
    // the top, recorded even while loading or empty so
    // the first painted rows never inherit the offset.
    state.label_chats_scroll.reset_for(label_id);
    match &props.load {
        LoadState::Loading => return loading_rows(theme, strings),
        LoadState::Failed(reason) => return failed_state(theme, strings, reason, cx, on_action),
        LoadState::Ready => {}
    }
    if props.label_chats.is_empty() {
        return empty_state(theme, Icon::Label, strings.label_no_chats.to_owned(), None);
    }
    let size = props.label_chats.len();
    state.label_chats_scroll.reveal_highlight(state.highlight, size);
    let snapshot: Rc<[LabelChat]> = props.label_chats.clone().into();
    let (strings, highlight, label_id) = (*strings, state.highlight, label_id.to_owned());
    div().flex_1().min_h(px(0.0)).flex().flex_col().child(
        div().flex_1().min_h(px(0.0)).child(
            uniform_list(
                "new-chat-label-chats",
                size,
                cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                    range
                        .map(|index| {
                            label_chat_row(
                                theme,
                                &strings,
                                &label_id,
                                &snapshot[index],
                                index,
                                size,
                                highlight,
                                cx,
                                on_action,
                            )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(state.label_chats_scroll.handle())
            .size_full(),
        ),
    )
}

/// One chat row on a label's page, remove control at the
/// edge.
#[allow(clippy::too_many_arguments)]
fn label_chat_row<T: 'static>(
    theme: Theme,
    strings: &Strings,
    label_id: &str,
    chat: &LabelChat,
    index: usize,
    size: usize,
    highlight: usize,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Stateful<Div> {
    let mut row = pressable(
        theme,
        ("new-chat-label-chat", index),
        a11y::list_item(chat.name.clone(), index == highlight, index + 1, size),
        NewChatAction::OpenChat(chat.chat_id),
        cx,
        on_action,
    )
    .h(px(ROW_H))
    .flex()
    .items_center()
    .gap(px(theme.spacing.s3))
    .px(px(theme.spacing.s3))
    .when(index == highlight, |row| row.bg(row_hover(theme).gpui()))
    .child(avatar(theme, &chat.name, chat.group))
    .child(row_text(theme, chat.name.clone(), Some(chat.preview.clone())));
    if chat.pinned {
        row = row.child(icons::element_resting(
            Icon::Pin,
            icons::SIZE_ROW,
            theme.colors.text_secondary,
        ));
    }
    if chat.muted {
        row = row.child(icons::element_resting(
            Icon::BellOff,
            icons::SIZE_ROW,
            theme.colors.text_secondary,
        ));
    }
    if !chat.time_label.is_empty() {
        row = row.child(
            div()
                .flex_none()
                .text_size(px(theme.type_scale.caption))
                .text_color(theme.colors.text_secondary.gpui())
                .child(chat.time_label.clone()),
        );
    }
    if chat.unread_count > 0 {
        row = row.child(unread_badge(theme, chat.unread_count));
    }
    row.child(icon_button(
        theme,
        ("new-chat-label-remove", index),
        Icon::X,
        format!("{}: {}", strings.remove_from_label, chat.name),
        theme.colors.text_secondary,
        false,
        NewChatAction::RemoveFromLabel { label_id: label_id.to_owned(), chat_id: chat.chat_id },
        cx,
        on_action,
    ))
}

/// The label editor body: the name field with the standing
/// validation line, then the color swatches, the picked
/// one carrying its check. The header's save verb is the
/// caller's trailing control.
fn label_editor_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &NewChatState,
    props: &NewChatProps,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    let colors = theme.colors;
    let draft = &state.label_draft;
    let mut col = div()
        .id("new-chat-label-editor-scroll")
        .flex_1()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pt(px(theme.spacing.s2))
        .child(field_row(
            theme,
            "new-chat-label-name",
            strings.labels_name,
            &draft.name,
            Field::LabelName,
            cx,
            on_action,
        ));
    if let Some(error) = draft.validation_error(&props.labels) {
        col = col.child(notice_line(
            theme,
            crate::business::label_error_text(error, locale).to_owned(),
            false,
        ));
    }
    col = col.child(section_header(theme, strings.labels_color.to_owned()));
    let mut swatches = div()
        .flex()
        .flex_wrap()
        .gap(px(theme.spacing.s3))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2));
    for color in 0..LABEL_COLORS {
        let picked = draft.color.rem_euclid(LABEL_COLORS) == color;
        swatches = swatches.child(
            pressable(
                theme,
                ("new-chat-label-color", color as usize),
                a11y::radio(
                    fill(strings.labels_color_number, &[("number", &(color + 1).to_string())]),
                    picked,
                    (color + 1) as usize,
                    LABEL_COLORS as usize,
                ),
                NewChatAction::PickLabelColor(color),
                cx,
                on_action,
            )
            .size(px(SWATCH))
            .rounded_full()
            .bg(label_color(color).gpui())
            .flex()
            .items_center()
            .justify_center()
            .when(picked, |swatch| {
                swatch.child(icons::element(
                    Icon::Check,
                    icons::SIZE_CONTROL,
                    colors.on_accent,
                    true,
                ))
            }),
        );
    }
    div().flex_1().flex().flex_col().child(col.child(swatches))
}

// ----------------------------------------------------------------
// Starred and blocked
// ----------------------------------------------------------------

/// The starred body: each message as its native card row,
/// chat name and date on the title line, the sender and
/// body under it, the kind glyph and unstar control at
/// the edge.
fn starred_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &NewChatState,
    props: &NewChatProps,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    match &props.load {
        LoadState::Loading => return loading_rows(theme, strings),
        LoadState::Failed(reason) => return failed_state(theme, strings, reason, cx, on_action),
        LoadState::Ready => {}
    }
    if props.session_only {
        let body = starred_rows_body(theme, locale, strings, state, props, cx, on_action);
        return div()
            .flex_1()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s2))
                    .text_size(px(theme.type_scale.caption))
                    .text_color(theme.colors.text_secondary.gpui())
                    .child(strings.session_only_starred.to_owned()),
            )
            .child(body);
    }
    starred_rows_body(theme, locale, strings, state, props, cx, on_action)
}

/// Starred rows under the scope caption, or whole when an
/// archive stands behind them.
#[allow(clippy::too_many_arguments)]
fn starred_rows_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &NewChatState,
    props: &NewChatProps,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    let hits: Vec<&StarredItem> =
        props.starred.iter().filter(|item| starred_matches(item, &state.starred_query)).collect();
    if hits.is_empty() {
        return empty_state(
            theme,
            Icon::Star,
            if state.starred_query.trim().is_empty() {
                strings.starred_empty.to_owned()
            } else {
                i18n::t("search.no_results", locale).to_owned()
            },
            state.starred_query.trim().is_empty().then(|| strings.starred_empty_caption.to_owned()),
        );
    }
    let size = hits.len();
    let mut list = div().id("new-chat-starred-list").flex_1().overflow_y_scroll().flex().flex_col();
    for (index, item) in hits.into_iter().enumerate() {
        let subtitle = match &item.sender_label {
            Some(sender) => format!("{sender}: {}", item.body),
            None => item.body.clone(),
        };
        let mut row = pressable(
            theme,
            ("new-chat-starred", index),
            a11y::list_item(
                format!("{}, {subtitle}", item.chat_name),
                index == state.highlight,
                index + 1,
                size,
            ),
            NewChatAction::OpenMessage { chat_id: item.chat_id, message_id: item.message_id },
            cx,
            on_action,
        )
        .min_h(px(ROW_H))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .px(px(theme.spacing.s3))
        .py(px(theme.spacing.s2))
        .when(index == state.highlight, |row| row.bg(row_hover(theme).gpui()))
        .when(item.outgoing, |row| {
            row.bg(theme.colors.bubble_out.mix(theme.colors.bg_panel, 0.72).gpui())
        })
        .child(avatar(theme, &item.chat_name, false))
        .child(row_text(theme, item.chat_name.clone(), Some(subtitle)));
        if let Some(icon) = item.kind.icon() {
            row = row.child(icons::element_resting(
                icon,
                icons::SIZE_CONTROL,
                theme.colors.text_secondary,
            ));
        }
        if !item.date_label.is_empty() {
            row = row.child(
                div()
                    .flex_none()
                    .text_size(px(theme.type_scale.caption))
                    .text_color(theme.colors.text_secondary.gpui())
                    .child(item.date_label.clone()),
            );
        }
        row = row.child(icon_button(
            theme,
            ("new-chat-unstar", index),
            Icon::Star,
            format!("{}: {}", strings.unstar, item.chat_name),
            theme.colors.warning,
            true,
            NewChatAction::Unstar { chat_id: item.chat_id, message_id: item.message_id },
            cx,
            on_action,
        ));
        list = list.child(row);
    }
    div().flex_1().flex().flex_col().child(list)
}

/// The blocked body: the block-a-contact row first, then
/// each blocked contact with its unblock control.
fn blocked_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &NewChatState,
    props: &NewChatProps,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    match &props.load {
        LoadState::Loading => return loading_rows(theme, strings),
        LoadState::Failed(reason) => return failed_state(theme, strings, reason, cx, on_action),
        LoadState::Ready => {}
    }
    let query = state.blocked_query.trim().to_lowercase();
    let hits: Vec<&BlockedItem> =
        props.blocked.iter().filter(|item| item.name.to_lowercase().contains(&query)).collect();
    let col = div().flex_1().flex().flex_col().child(action_row(
        theme,
        "new-chat-block-add",
        Icon::Block,
        i18n::t("privacy.block_contact", locale).to_owned(),
        NewChatAction::BlockContact,
        cx,
        on_action,
    ));
    if hits.is_empty() {
        return col.child(empty_state(
            theme,
            Icon::Block,
            if query.is_empty() {
                i18n::t("privacy.blocked_none", locale).to_owned()
            } else {
                i18n::t("search.no_results", locale).to_owned()
            },
            query.is_empty().then(|| strings.blocked_empty_caption.to_owned()),
        ));
    }
    let size = hits.len();
    state.blocked_scroll.reveal_highlight(state.highlight, size);
    let snapshot: Rc<[BlockedItem]> = hits.into_iter().cloned().collect::<Vec<_>>().into();
    let highlight = state.highlight;
    col.child(
        div().flex_1().min_h(px(0.0)).child(
            uniform_list(
                "new-chat-blocked-list",
                size,
                cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                    range
                        .map(|index| {
                            blocked_row(
                                theme,
                                locale,
                                &snapshot[index],
                                index,
                                size,
                                highlight,
                                cx,
                                on_action,
                            )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(state.blocked_scroll.handle())
            .size_full(),
        ),
    )
}

/// One blocked-contact row with its unblock control.
#[allow(clippy::too_many_arguments)]
fn blocked_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    item: &BlockedItem,
    index: usize,
    size: usize,
    highlight: usize,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Stateful<Div> {
    let label = match &item.detail {
        Some(detail) => format!("{}, {detail}, {}", item.name, i18n::t("common.unblock", locale)),
        None => format!("{}, {}", item.name, i18n::t("common.unblock", locale)),
    };
    pressable(
        theme,
        ("new-chat-blocked", index),
        a11y::list_item(label, index == highlight, index + 1, size),
        NewChatAction::AskUnblock { id: item.id.clone(), name: item.name.clone() },
        cx,
        on_action,
    )
    .h(px(ROW_H))
    .flex()
    .items_center()
    .gap(px(theme.spacing.s3))
    .px(px(theme.spacing.s3))
    .when(index == highlight, |row| row.bg(row_hover(theme).gpui()))
    .child(avatar(theme, &item.name, false))
    .child(row_text(theme, item.name.clone(), item.detail.clone()))
    .child(
        div()
            .flex_none()
            .text_size(px(theme.type_scale.body2))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.colors.accent.gpui())
            .child(i18n::t("common.unblock", locale).to_owned()),
    )
}

/// The block picker body: the sectioned contacts a tap
/// asks to block. Already-blocked contacts never appear.
fn block_picker_body<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    state: &NewChatState,
    props: &NewChatProps,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    match &props.load {
        LoadState::Loading => return loading_rows(theme, strings),
        LoadState::Failed(reason) => return failed_state(theme, strings, reason, cx, on_action),
        LoadState::Ready => {}
    }
    if visible_contacts(&props.contacts, &state.blocked_query).is_empty() {
        return empty_state(
            theme,
            Icon::Block,
            if state.blocked_query.trim().is_empty() {
                strings.block_picker_none.to_owned()
            } else {
                i18n::t("chats.no_contacts", locale).to_owned()
            },
            None,
        );
    }
    contact_list(
        theme,
        &props.contacts,
        &state.blocked_query,
        0,
        state.highlight,
        |contact, highlighted, position, size, cx| {
            contact_row(
                theme,
                contact,
                RowMode::Block,
                false,
                highlighted,
                position,
                size,
                cx,
                on_action,
            )
            .into_any_element()
        },
        cx,
    )
}

// ----------------------------------------------------------------
// Confirmation dialog
// ----------------------------------------------------------------

/// The standing confirmation over the panel: backdrop,
/// the dialog card, title, body, the report checkbox on
/// the block dialog, and the cancel and confirm verbs.
/// Destructive confirms wear the danger ink; the discard
/// and unblock confirms wear the accent.
fn confirm_dialog<T: 'static>(
    theme: Theme,
    locale: Locale,
    strings: &Strings,
    confirm: &Confirm,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    let colors = theme.colors;
    let (title, body, verb, destructive) = match confirm {
        Confirm::Block { name, .. } => (
            fill(strings.block_named, &[("name", name)]),
            strings.block_body.to_owned(),
            i18n::t("conversation.safety_block", locale).to_owned(),
            true,
        ),
        Confirm::Unblock { name, .. } => (
            format!("{} {name}?", i18n::t("common.unblock", locale)),
            strings.unblock_body.to_owned(),
            i18n::t("common.unblock", locale).to_owned(),
            false,
        ),
        Confirm::DeleteLabel { name, .. } => (
            strings.labels_delete_title.to_owned(),
            name.clone(),
            i18n::t("common.delete", locale).to_owned(),
            true,
        ),
        Confirm::DeleteBroadcast { name, .. } => (
            strings.broadcast_delete_title.to_owned(),
            name.clone(),
            i18n::t("common.delete", locale).to_owned(),
            true,
        ),
        Confirm::DiscardDraft { .. } => (
            strings.discard_title.to_owned(),
            strings.discard_body.to_owned(),
            i18n::t("common.delete", locale).to_owned(),
            true,
        ),
    };
    let mut card = a11y::alert_dialog(title.clone()).apply(
        div()
            .id("new-chat-confirm")
            .w(px(340.0))
            .rounded(px(theme.radius.dialog))
            .bg(colors.popup.gpui())
            .shadow_lg()
            .p(px(theme.layout.dialog_padding))
            .flex()
            .flex_col()
            .gap(px(theme.spacing.s3))
            .child(
                div()
                    .text_size(px(theme.type_scale.dialog_title))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text_primary.gpui())
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(theme.type_scale.dialog_body))
                    .line_height(px(theme.type_scale.leading_body))
                    .text_color(colors.text_secondary.gpui())
                    .child(body),
            ),
    );
    if let Confirm::Block { report, .. } = confirm {
        card = card.child(
            pressable(
                theme,
                "new-chat-report",
                a11y::checkbox(
                    strings.report_contact.to_owned(),
                    a11y::TriState::from_bool(*report),
                ),
                NewChatAction::ToggleReport,
                cx,
                on_action,
            )
            .flex()
            .items_center()
            .gap(px(theme.spacing.s3))
            .py(px(theme.spacing.s2))
            .child(check_seat(theme, *report))
            .child(
                div()
                    .flex_1()
                    .text_size(px(theme.type_scale.body2))
                    .text_color(colors.text_primary.gpui())
                    .child(strings.report_contact.to_owned()),
            ),
        );
    }
    card = card.child(
        div()
            .flex()
            .justify_end()
            .gap(px(theme.spacing.s2))
            .child(
                pressable(
                    theme,
                    "new-chat-confirm-cancel",
                    a11y::button(i18n::t("common.cancel", locale).to_owned()),
                    NewChatAction::CancelConfirm,
                    cx,
                    on_action,
                )
                .h(px(theme.layout.hit_target_min))
                .px(px(theme.spacing.s4))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(theme.type_scale.body2))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.accent.gpui())
                .child(i18n::t("common.cancel", locale).to_owned()),
            )
            .child(
                pressable(
                    theme,
                    "new-chat-confirm-ok",
                    a11y::default_button(verb.clone()),
                    NewChatAction::Confirm,
                    cx,
                    on_action,
                )
                .h(px(theme.layout.hit_target_min))
                .px(px(theme.spacing.s4))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(theme.type_scale.body2))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if destructive { colors.danger } else { colors.accent }.gpui())
                .child(verb),
            ),
    );
    div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .bg(colors.modal_backdrop.gpui())
        .flex()
        .items_center()
        .justify_center()
        .child(card)
}

// ----------------------------------------------------------------
// The panel
// ----------------------------------------------------------------

/// The open page's title and subtitle.
fn page_title(
    locale: Locale,
    strings: &Strings,
    state: &NewChatState,
    props: &NewChatProps,
) -> (String, Option<String>) {
    match &state.page {
        NewChatPage::Picker => (i18n::t("chats.new_chat", locale).to_owned(), None),
        NewChatPage::ContactForm => (i18n::t("chats.new_contact_row", locale).to_owned(), None),
        NewChatPage::CountryPicker => (strings.select_country.to_owned(), None),
        NewChatPage::GroupParticipants => (
            i18n::t("chats.new_group", locale).to_owned(),
            Some(strings.add_participants.to_owned()),
        ),
        NewChatPage::GroupInfo => (i18n::t("chats.new_group", locale).to_owned(), None),
        NewChatPage::BroadcastLists => (strings.broadcast_lists.to_owned(), None),
        NewChatPage::BroadcastRecipients => {
            if state.broadcast.list_id.is_some() {
                (strings.broadcast_edit.to_owned(), None)
            } else {
                (strings.new_broadcast.to_owned(), Some(strings.broadcast_recipients.to_owned()))
            }
        }
        NewChatPage::Labels => (i18n::t("labels.title", locale).to_owned(), None),
        NewChatPage::LabelChats(_) => (
            props.open_label(&state.page).map_or_else(
                || i18n::t("labels.title", locale).to_owned(),
                |label| label.name.clone(),
            ),
            None,
        ),
        NewChatPage::LabelEditor(Some(_)) => (strings.labels_edit.to_owned(), None),
        NewChatPage::LabelEditor(None) => (i18n::t("labels.new", locale).to_owned(), None),
        NewChatPage::Starred => (i18n::t("profile.starred_messages", locale).to_owned(), None),
        NewChatPage::Blocked => (
            i18n::t("privacy.blocked", locale).to_owned(),
            Some(i18n::tf(
                "privacy.blocked_count",
                locale,
                &[("count", &props.blocked.len().to_string())],
            )),
        ),
        NewChatPage::BlockPicker => (i18n::t("privacy.block_contact", locale).to_owned(), None),
    }
}

/// The search pill's placeholder for the open page.
fn pill_placeholder(locale: Locale, strings: &Strings, page: &NewChatPage) -> String {
    match page {
        NewChatPage::Picker
        | NewChatPage::GroupParticipants
        | NewChatPage::BroadcastRecipients
        | NewChatPage::BlockPicker => {
            i18n::t("chats.search_name_number_username", locale).to_owned()
        }
        NewChatPage::CountryPicker => strings.search_country.to_owned(),
        _ => i18n::t("profile.search", locale).to_owned(),
    }
}

/// A header verb button (Save, Done): text, accent ink,
/// disabled in faint ink with no click while the step
/// cannot run.
fn header_verb<T: 'static>(
    theme: Theme,
    id: &'static str,
    label: String,
    enabled: bool,
    action: NewChatAction,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> AnyElement {
    if enabled {
        pressable(theme, id, a11y::button(label.clone()), action, cx, on_action)
            .h(px(theme.layout.hit_target_min))
            .px(px(theme.spacing.s3))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(theme.type_scale.body2))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.colors.accent.gpui())
            .child(label)
            .into_any_element()
    } else {
        a11y::button(label.clone())
            .with_disabled(true)
            .apply(div().id(id))
            .h(px(theme.layout.hit_target_min))
            .px(px(theme.spacing.s3))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(theme.type_scale.body2))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.colors.text_faint.gpui())
            .child(label)
            .into_any_element()
    }
}

/// Renders the open page in the chat-list seat. The caller
/// places the panel, owns the state and props, and wires
/// `on_action` through `Context::listener`, applying each
/// action to the state and running the ones `apply`
/// returns `false` for.
pub fn render<T: 'static>(
    theme: Theme,
    locale: Locale,
    state: &NewChatState,
    props: &NewChatProps,
    cx: &mut Context<T>,
    on_action: NewChatHandler<T>,
) -> Div {
    let strings = Strings::for_locale(locale);
    let colors = theme.colors;
    let (title, subtitle) = page_title(locale, &strings, state, props);
    let show_back = state.page != NewChatPage::Picker;
    let trailing: Vec<AnyElement> = match &state.page {
        NewChatPage::ContactForm => {
            let dial = props
                .countries
                .iter()
                .find(|country| country.iso == state.contact.country_iso)
                .map(|country| country.dial.as_str());
            let enabled = !state.contact.saving && state.contact.validation_error(dial).is_none();
            vec![header_verb(
                theme,
                "new-chat-save-contact",
                i18n::t("common.save", locale).to_owned(),
                enabled,
                NewChatAction::SaveContact,
                cx,
                on_action,
            )]
        }
        NewChatPage::Labels => vec![icon_button(
            theme,
            "new-chat-labels-new",
            Icon::Plus,
            i18n::t("labels.new", locale).to_owned(),
            colors.text_secondary,
            false,
            NewChatAction::NewLabel,
            cx,
            on_action,
        )
        .into_any_element()],
        NewChatPage::LabelEditor(_) => vec![header_verb(
            theme,
            "new-chat-save-label",
            i18n::t("common.save", locale).to_owned(),
            state.label_draft.validation_error(&props.labels).is_none(),
            NewChatAction::SaveLabel,
            cx,
            on_action,
        )],
        _ => Vec::new(),
    };
    let mut panel = div()
        .relative()
        .w(px(theme.layout.chat_list))
        .h_full()
        .flex()
        .flex_col()
        .bg(colors.bg_panel.gpui())
        .border_r_1()
        .border_color(colors.border.gpui())
        .text_color(colors.text_primary.gpui())
        .child(header(theme, locale, title, subtitle, trailing, show_back, cx, on_action));
    if state.page.has_search_pill() {
        panel = panel.child(search_pill(
            theme,
            locale,
            state.query(),
            &pill_placeholder(locale, &strings, &state.page),
            cx,
            on_action,
        ));
    }
    panel = panel.child(match &state.page {
        NewChatPage::Picker => picker_body(theme, locale, &strings, state, props, cx, on_action),
        NewChatPage::ContactForm => {
            contact_form_body(theme, locale, &strings, state, props, cx, on_action)
        }
        NewChatPage::CountryPicker => {
            country_body(theme, locale, &strings, state, props, cx, on_action)
        }
        NewChatPage::GroupParticipants => {
            pick_body(theme, locale, &strings, state, props, PickKind::Group, cx, on_action)
        }
        NewChatPage::GroupInfo => group_info_body(theme, locale, &strings, state, cx, on_action),
        NewChatPage::BroadcastLists => {
            broadcast_lists_body(theme, locale, &strings, state, props, cx, on_action)
        }
        NewChatPage::BroadcastRecipients => {
            pick_body(theme, locale, &strings, state, props, PickKind::Broadcast, cx, on_action)
        }
        NewChatPage::Labels => labels_body(theme, locale, &strings, state, props, cx, on_action),
        NewChatPage::LabelChats(id) => {
            label_chats_body(theme, locale, &strings, state, props, id, cx, on_action)
        }
        NewChatPage::LabelEditor(_) => {
            label_editor_body(theme, locale, &strings, state, props, cx, on_action)
        }
        NewChatPage::Starred => starred_body(theme, locale, &strings, state, props, cx, on_action),
        NewChatPage::Blocked => blocked_body(theme, locale, &strings, state, props, cx, on_action),
        NewChatPage::BlockPicker => {
            block_picker_body(theme, locale, &strings, state, props, cx, on_action)
        }
    });
    // The step FABs: next once a participant stands picked,
    // create once the subject stands, save once a recipient
    // stands picked. Absent, not disabled, while the step
    // cannot run: the native construction.
    panel = match &state.page {
        NewChatPage::GroupParticipants if state.group.can_advance() => panel.child(fab(
            theme,
            Icon::ArrowForward,
            strings.next.to_owned(),
            NewChatAction::GroupNext,
            cx,
            on_action,
        )),
        NewChatPage::GroupInfo if state.group.can_create() => panel.child(fab(
            theme,
            Icon::Check,
            strings.create_group.to_owned(),
            NewChatAction::CreateGroup,
            cx,
            on_action,
        )),
        NewChatPage::BroadcastRecipients if state.broadcast.can_save() => panel.child(fab(
            theme,
            Icon::Check,
            i18n::t("common.done", locale).to_owned(),
            NewChatAction::SaveBroadcast,
            cx,
            on_action,
        )),
        _ => panel,
    };
    if let Some(confirm) = &state.confirm {
        panel = panel.child(confirm_dialog(theme, locale, &strings, confirm, cx, on_action));
    }
    panel
}

// ----------------------------------------------------------------
// Tests
// ----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::HitKind;

    fn contact(id: &str, name: &str) -> Contact {
        Contact::new(id, name)
    }

    fn props_with(contacts: Vec<Contact>) -> NewChatProps {
        NewChatProps { contacts, ..NewChatProps::default() }
    }

    /// Sections file alphabetically case-folded, `#` last,
    /// and a blocked contact is never offered.
    #[test]
    fn from_chat_carries_the_backend_about_line() {
        let model = crate::model::DemoModel::demo();
        let alya = model.chat(crate::model::ChatId(1)).unwrap();
        let contact = Contact::from_chat(alya);
        assert_eq!(contact.name, "Alya Prameswari");
        assert_eq!(contact.about, "Slicing interfaces, one panel at a time.");
        assert_eq!(contact.chat_id, Some(crate::model::ChatId(1)));
        // A chat with no About answer stands name-only.
        let dimas = model.chat(crate::model::ChatId(6)).unwrap();
        assert_eq!(Contact::from_chat(dimas).about, "");
    }

    #[test]
    fn sections_order_and_hide_blocked() {
        let mut blocked = contact("3", "Bella");
        blocked.blocked = true;
        let contacts = vec![
            contact("1", "zaki"),
            contact("2", "9mobile"),
            blocked,
            contact("4", "Andi"),
            contact("5", "andi"),
        ];
        let sections = sectioned_contacts(&contacts, "");
        let keys: Vec<char> = sections.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys, vec!['A', 'Z', '#']);
        let names: Vec<&str> = sections[0].1.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["Andi", "andi"]);
        assert!(visible_contacts(&contacts, "bella").is_empty());
    }

    #[test]
    fn label_chats_scroll_resets_per_label() {
        // The label chats body keys its scroll on the
        // label id: another label opens at the top, the
        // standing label keeps its position.
        let state = NewChatState::default();
        assert!(!state.label_chats_scroll.reset_for("label-a"));
        assert!(!state.label_chats_scroll.reset_for("label-a"));
        assert!(state.label_chats_scroll.reset_for("label-b"));
        assert!(!state.label_chats_scroll.reset_for("label-b"));
        assert!(state.label_chats_scroll.reset_for("label-a"));
    }

    /// Section ids stay stable and panic-free in debug
    /// builds for labels far past the old overflow point.
    #[test]
    fn section_id_wraps_for_long_labels() {
        let long = "Contacts on WhatsApp, a label well past thirteen characters";
        assert_eq!(section_id(long), section_id(long));
        assert_ne!(section_id(long), section_id("Contacts"));
        assert_ne!(section_id(&"A".repeat(200)), section_id(&"B".repeat(200)));
        assert_eq!(section_id(""), 0);
    }

    /// Search matches name, About, username and phone
    /// digits through formatting.
    #[test]
    fn contact_search_matches_every_field() {
        let mut c = contact("1", "Rifan");
        c.about = "Halo dunia".to_owned();
        c.username = "rifan.dev".to_owned();
        c.phone = "6285196519731".to_owned();
        assert!(c.matches("rif"));
        assert!(c.matches("DUNIA"));
        assert!(c.matches("@rifan"));
        assert!(c.matches("+62 851-9651"));
        assert!(!c.matches("zaki"));
        assert!(c.matches("  "));
    }

    /// Query classification: handles, numbers with
    /// formatting and the `00` prefix, and plain searches
    /// that earn no lookup row.
    #[test]
    fn classify_query_splits_lookups_from_search() {
        assert_eq!(
            classify_query("@Rifan.Dev"),
            Some(LookupQuery::Username("rifan.dev".to_owned()))
        );
        assert_eq!(
            classify_query("+62 851-9651-9731"),
            Some(LookupQuery::Phone("6285196519731".to_owned()))
        );
        assert_eq!(
            classify_query("0062 851 9651"),
            Some(LookupQuery::Phone("628519651".to_owned()))
        );
        assert_eq!(classify_query("rifan"), None);
        assert_eq!(classify_query("@ab"), None);
        assert_eq!(classify_query("123"), None);
        assert_eq!(classify_query(""), None);
    }

    /// The subject cap truncates on a character boundary
    /// and the counter floors at zero.
    #[test]
    fn subject_cap_and_counter() {
        let mut state = NewChatState::new();
        state.set_group_subject("é".repeat(GROUP_SUBJECT_MAX + 5));
        assert_eq!(state.group.subject.chars().count(), GROUP_SUBJECT_MAX);
        assert_eq!(subject_remaining(&state.group.subject), 0);
        assert_eq!(subject_remaining("Halo"), GROUP_SUBJECT_MAX - 4);
    }

    /// Composed numbers drop the trunk zero outside the
    /// NANP, keep it inside, and refuse the unusable.
    #[test]
    fn composed_phone_rules() {
        assert_eq!(composed_phone("62", "0851-9651-9731").as_deref(), Some("6285196519731"));
        assert_eq!(composed_phone("1", "415-555-0132").as_deref(), Some("14155550132"));
        assert_eq!(composed_phone("62", "123"), None);
        assert_eq!(composed_phone("", "85196519731"), None);
        assert_eq!(composed_phone("62", "851965197312345"), None);
    }

    /// The contact form validates name before phone and
    /// derives the display name.
    #[test]
    fn contact_draft_validation() {
        let mut draft = ContactDraft::default();
        assert_eq!(draft.validation_error(Some("62")), Some(ContactError::NameRequired));
        draft.first_name = "Rifan".to_owned();
        assert_eq!(draft.validation_error(Some("62")), Some(ContactError::PhoneInvalid));
        draft.phone_national = "85196519731".to_owned();
        assert_eq!(draft.validation_error(Some("62")), None);
        assert_eq!(draft.validation_error(None), Some(ContactError::PhoneInvalid));
        draft.last_name = "R".to_owned();
        assert_eq!(draft.display_name(), "Rifan R");
    }

    /// Page parents form the native back chain, and only
    /// the picker exits the module.
    #[test]
    fn page_parents() {
        assert_eq!(NewChatPage::Picker.parent(), None);
        assert_eq!(NewChatPage::GroupInfo.parent(), Some(NewChatPage::GroupParticipants));
        assert_eq!(NewChatPage::CountryPicker.parent(), Some(NewChatPage::ContactForm));
        assert_eq!(NewChatPage::LabelChats("l1".to_owned()).parent(), Some(NewChatPage::Labels));
        assert_eq!(NewChatPage::BlockPicker.parent(), Some(NewChatPage::Blocked));
        assert!(!NewChatPage::GroupInfo.has_search_pill());
        assert!(NewChatPage::BroadcastRecipients.has_search_pill());
    }

    /// Entering the group flow starts a fresh draft; the
    /// info page keeps it; Back from info returns with the
    /// draft intact, and Back from participants over picks
    /// asks before discarding.
    #[test]
    fn group_flow_draft_lifecycle() {
        let strings = Strings::for_locale(Locale::En);
        let mut state = NewChatState::new();
        assert!(state.apply(&NewChatAction::OpenPage(NewChatPage::GroupParticipants), &strings));
        assert!(state.apply(&NewChatAction::ToggleParticipant("a".to_owned()), &strings));
        assert!(state.group.can_advance());
        assert!(state.apply(&NewChatAction::GroupNext, &strings));
        assert_eq!(state.page, NewChatPage::GroupInfo);
        state.set_group_subject("Keluarga");
        assert!(state.group.can_create());
        assert!(state.apply(&NewChatAction::Back, &strings));
        assert_eq!(state.page, NewChatPage::GroupParticipants);
        assert_eq!(state.group.participants, vec!["a".to_owned()]);
        assert_eq!(state.group.subject, "Keluarga");
        // Back over a dirty draft asks first.
        assert!(state.apply(&NewChatAction::Back, &strings));
        assert!(matches!(state.confirm, Some(Confirm::DiscardDraft { .. })));
        assert!(state.apply(&NewChatAction::CancelConfirm, &strings));
        assert_eq!(state.page, NewChatPage::GroupParticipants);
        assert!(state.apply(&NewChatAction::Back, &strings));
        assert!(state.apply(&NewChatAction::Confirm, &strings));
        assert_eq!(state.page, NewChatPage::Picker);
        assert!(state.group.participants.is_empty());
        // Re-entering starts fresh.
        state.group.subject = "stale".to_owned();
        assert!(state.apply(&NewChatAction::OpenPage(NewChatPage::GroupParticipants), &strings));
        assert!(state.group.subject.is_empty());
    }

    /// GroupNext refuses with no picks, and the create
    /// gate needs picks, a subject and no flight.
    #[test]
    fn group_gates() {
        let strings = Strings::for_locale(Locale::En);
        let mut state = NewChatState::new();
        state.page = NewChatPage::GroupParticipants;
        assert!(state.apply(&NewChatAction::GroupNext, &strings));
        assert_eq!(state.page, NewChatPage::GroupParticipants);
        assert!(!state.group.can_create());
        state.group.participants.push("a".to_owned());
        assert!(!state.group.can_create());
        state.set_group_subject("  ");
        assert!(!state.group.can_create());
        state.set_group_subject("Grup");
        assert!(state.group.can_create());
        state.begin_create_group();
        assert!(!state.group.can_create());
        state.settle_group_failed("nope");
        assert!(state.group.can_create());
        assert_eq!(state.group.error.as_deref(), Some("nope"));
    }

    /// The broadcast cap refuses the pick that crosses it,
    /// stands the notice, and unpicking clears it.
    #[test]
    fn broadcast_cap_refuses_and_notices() {
        let strings = Strings::for_locale(Locale::En);
        let mut state = NewChatState::new();
        assert!(state.apply(&NewChatAction::NewBroadcast, &strings));
        for i in 0..BROADCAST_RECIPIENTS_MAX {
            assert!(state.apply(&NewChatAction::ToggleRecipient(format!("c{i}")), &strings));
        }
        assert_eq!(state.broadcast.recipients.len(), BROADCAST_RECIPIENTS_MAX);
        assert!(state.apply(&NewChatAction::ToggleRecipient("overflow".to_owned()), &strings));
        assert_eq!(state.broadcast.recipients.len(), BROADCAST_RECIPIENTS_MAX);
        assert!(state.notice.is_some());
        assert!(state.apply(&NewChatAction::ToggleRecipient("c0".to_owned()), &strings));
        assert!(state.notice.is_none());
        assert!(state.broadcast.can_save());
    }

    /// Editing a broadcast list seeds the draft and saving
    /// returns to the lists page.
    #[test]
    fn broadcast_edit_round_trip() {
        let mut state = NewChatState::new();
        state.begin_edit_broadcast("list1", vec!["a".to_owned(), "b".to_owned()]);
        assert_eq!(state.page, NewChatPage::BroadcastRecipients);
        assert!(state.is_recipient("b"));
        assert!(state.broadcast.is_dirty());
        state.begin_save_broadcast();
        assert!(!state.broadcast.can_save());
        state.settle_broadcast_failed("nope");
        assert!(state.broadcast.can_save());
        state.settle_broadcast_saved();
        assert_eq!(state.page, NewChatPage::BroadcastLists);
        assert!(state.broadcast.recipients.is_empty());
    }

    /// Lookup outcomes settle only for the standing input,
    /// and editing the query abandons them.
    #[test]
    fn lookup_outcomes_key_to_input() {
        let mut state = NewChatState::new();
        state.begin_lookup(&LookupQuery::Phone("62851".to_owned()));
        assert!(state.lookup.is_checking());
        state.settle_phone_not_found("999");
        assert!(state.lookup.is_checking(), "stale answer dropped");
        state.settle_phone_not_found("62851");
        assert_eq!(state.lookup, Lookup::PhoneNotFound("62851".to_owned()));
        state.set_query("other");
        assert_eq!(state.lookup, Lookup::Idle);
        state.begin_lookup(&LookupQuery::Username("rifan".to_owned()));
        state.settle_username_key_required("rifan");
        assert_eq!(state.lookup, Lookup::UsernameKeyRequired("rifan".to_owned()));
        state.settle_lookup_failed("late");
        assert_eq!(
            state.lookup,
            Lookup::UsernameKeyRequired("rifan".to_owned()),
            "only a standing check can fail"
        );
    }

    /// Confirmations open, toggle, cancel and confirm;
    /// confirming a caller step returns false with the
    /// dialog already closed.
    #[test]
    fn confirm_lifecycle() {
        let strings = Strings::for_locale(Locale::En);
        let mut state = NewChatState::new();
        assert!(state.apply(
            &NewChatAction::AskBlock { id: "a".to_owned(), name: "Andi".to_owned() },
            &strings
        ));
        assert!(state.apply(&NewChatAction::ToggleReport, &strings));
        assert!(matches!(state.confirm, Some(Confirm::Block { report: true, .. })));
        assert!(!state.apply(&NewChatAction::Confirm, &strings));
        assert!(state.confirm.is_none());
        assert!(state.apply(
            &NewChatAction::AskUnblock { id: "a".to_owned(), name: "Andi".to_owned() },
            &strings
        ));
        assert!(state.apply(&NewChatAction::Back, &strings));
        assert!(state.confirm.is_none(), "Escape closes the dialog first");
    }

    /// Caller steps return false and move nothing.
    #[test]
    fn caller_steps_return_false() {
        let strings = Strings::for_locale(Locale::En);
        let mut state = NewChatState::new();
        for action in [
            NewChatAction::Back,
            NewChatAction::OpenChat(ChatId(1)),
            NewChatAction::OpenSelfChat,
            NewChatAction::SaveContact,
            NewChatAction::CreateGroup,
            NewChatAction::NewCommunity,
            NewChatAction::SaveBroadcast,
            NewChatAction::SaveLabel,
            NewChatAction::Retry,
            NewChatAction::FocusField(Field::Search),
        ] {
            assert!(!state.apply(&action, &strings), "{action:?}");
            assert_eq!(state.page, NewChatPage::Picker);
        }
    }

    /// The country pick stores the selection and returns
    /// to the form with its fields intact.
    #[test]
    fn country_pick_returns_to_form() {
        let strings = Strings::for_locale(Locale::En);
        let mut state = NewChatState::new();
        state.begin_contact_form("85196519731");
        state.set_first_name("Rifan");
        assert!(state.apply(&NewChatAction::OpenPage(NewChatPage::CountryPicker), &strings));
        assert!(state.apply(&NewChatAction::PickCountry("ID".to_owned()), &strings));
        assert_eq!(state.page, NewChatPage::ContactForm);
        assert_eq!(state.contact.country_iso, "ID");
        assert_eq!(state.contact.first_name, "Rifan");
        assert_eq!(state.contact.phone_national, "85196519731");
    }

    /// A shared card seeds the form split: name whole,
    /// country from the dial code, national remainder,
    /// so Save composes the card's number back exactly
    /// instead of doubling the dial code.
    #[test]
    fn contact_card_seeds_the_form_split() {
        let mut state = NewChatState::new();
        state.begin_contact_card("Alya", "+62 812-3456-789");
        assert_eq!(state.page, NewChatPage::ContactForm);
        assert_eq!(state.contact.first_name, "Alya");
        assert_eq!(state.contact.country_iso, "ID");
        assert_eq!(state.contact.phone_national, "8123456789");
        assert_eq!(split_international("15550101010").0.iso, "US");
        assert_eq!(split_international("15550101010").1, "5550101010");
    }

    /// Parity with the egui picker: its action rows stand
    /// New group, New contact, New community in that
    /// order, ahead of the broadcast row and the contacts,
    /// and the community door is the caller's to route.
    #[test]
    fn picker_action_rows_match_egui_order() {
        let props = props_with(vec![contact("a", "Andi")]);
        let state = NewChatState::new();
        let rows = state.keyboard_rows(&props);
        assert_eq!(
            &rows[..4],
            [
                NewChatAction::OpenPage(NewChatPage::GroupParticipants),
                NewChatAction::OpenPage(NewChatPage::ContactForm),
                NewChatAction::NewCommunity,
                NewChatAction::NewBroadcast,
            ]
        );
        let strings = Strings::for_locale(Locale::En);
        let mut state = NewChatState::new();
        assert!(!state.apply(&NewChatAction::NewCommunity, &strings));
        assert_eq!(state.page, NewChatPage::Picker);
    }

    /// Keyboard walks the picker rows with wraparound and
    /// Activate returns the standing row's action.
    #[test]
    fn keyboard_walks_picker_rows() {
        let mut with_chat = contact("a", "Andi");
        with_chat.chat_id = Some(ChatId(7));
        let props = props_with(vec![with_chat, contact("b", "Bella")]);
        let mut state = NewChatState::new();
        let rows = state.keyboard_rows(&props);
        // Four action rows, then the two contacts.
        assert_eq!(rows.len(), 6);
        assert_eq!(
            state.handle_key(NavKey::Activate, &props),
            Some(NewChatAction::OpenPage(NewChatPage::GroupParticipants))
        );
        state.handle_key(NavKey::End, &props);
        assert_eq!(
            state.handle_key(NavKey::Activate, &props),
            Some(NewChatAction::ResolveContact("b".to_owned()))
        );
        state.handle_key(NavKey::Down, &props);
        assert_eq!(state.highlight, 0, "wraps past the end");
        state.handle_key(NavKey::Up, &props);
        assert_eq!(state.highlight, 5, "wraps past the start");
        assert_eq!(state.handle_key(NavKey::Escape, &props), Some(NewChatAction::Back));
    }

    /// A classified query adds its lookup row to the
    /// keyboard order, after the action rows.
    #[test]
    fn keyboard_includes_lookup_row() {
        let props = props_with(vec![contact("a", "Andi")]);
        let mut state = NewChatState::new();
        state.set_query("@rifan");
        let rows = state.keyboard_rows(&props);
        assert!(rows.contains(&NewChatAction::RunLookup(LookupQuery::Username("rifan".to_owned()))));
    }

    /// Label editor seeds, color picks wrap, and saving
    /// returns to the list.
    #[test]
    fn label_editor_round_trip() {
        let strings = Strings::for_locale(Locale::En);
        let label =
            Label { id: "l1".to_owned(), name: "Keluarga".to_owned(), color: 3, chat_count: 2 };
        let mut state = NewChatState::new();
        state.begin_edit_label(&label);
        assert_eq!(state.page, NewChatPage::LabelEditor(Some("l1".to_owned())));
        assert_eq!(state.label_draft.name, "Keluarga");
        assert!(state.apply(&NewChatAction::PickLabelColor(25), &strings));
        assert_eq!(state.label_draft.color, 5);
        assert!(state.apply(&NewChatAction::PickLabelColor(-1), &strings));
        assert_eq!(state.label_draft.color, LABEL_COLORS - 1);
        state.settle_label_saved();
        assert_eq!(state.page, NewChatPage::Labels);
    }

    /// Starred search matches body, chat and sender.
    #[test]
    fn starred_search() {
        let item = StarredItem {
            chat_id: ChatId(1),
            message_id: MessageId(2),
            chat_name: "Keluarga".to_owned(),
            sender_label: Some("Ibu".to_owned()),
            body: "Jangan lupa pulang".to_owned(),
            date_label: "Yesterday".to_owned(),
            kind: HitKind::Text,
            outgoing: false,
        };
        assert!(starred_matches(&item, ""));
        assert!(starred_matches(&item, "pulang"));
        assert!(starred_matches(&item, "KELUARGA"));
        assert!(starred_matches(&item, "ibu"));
        assert!(!starred_matches(&item, "zaki"));
    }

    /// The participant address prefers phone, then the
    /// identity, then the name.
    #[test]
    fn participant_address_order() {
        let mut c = contact("123@lid", "Andi");
        assert_eq!(c.address(), "123@lid");
        c.phone = "62851".to_owned();
        assert_eq!(c.address(), "62851");
        c.phone.clear();
        c.id.clear();
        assert_eq!(c.address(), "Andi");
    }

    /// The placeholder fill is one-pass, and the two
    /// locales carry different wording.
    #[test]
    fn strings_fill_placeholders() {
        let en = Strings::for_locale(Locale::En);
        let id = Strings::for_locale(Locale::Id);
        assert_eq!(
            fill(en.broadcast_count, &[("count", "3"), ("max", "256")]),
            "3 of 256 recipients"
        );
        assert_eq!(
            fill("{name}", &[("name", "{count}")]),
            "{count}",
            "a value is never re-substituted"
        );
        assert_ne!(en.new_broadcast, id.new_broadcast);
    }

    /// Every field that names a catalog key is wired to
    /// that key in both locales, so a swapped mapping
    /// paints the wrong line here instead of passing
    /// silently; the pinned lines below hold the
    /// catalog wording itself for this surface.
    #[test]
    fn catalog_fields_resolve_through_their_keys() {
        for locale in Locale::ALL {
            let strings = Strings::for_locale(locale);
            for (value, key) in [
                (strings.add_participants, "groups.add_participants"),
                (strings.group_subject, "groups.name_label"),
                (strings.group_add_photo, "groups.add_photo"),
                (strings.group_name_required, "groups.name_required"),
                (strings.first_name, "chats.first_name"),
                (strings.last_name, "chats.last_name"),
                (strings.country, "chats.country"),
                (strings.phone, "chats.phone"),
                (strings.select_country, "chats.select_country"),
                (strings.search_country, "connect.search_country"),
                (strings.sync_contact, "chats.sync_contact_to_phone"),
                (strings.saving_contact, "chats.saving_contact"),
                (strings.save_name_required, "chats.save_name_required"),
                (strings.checking_username, "chats.checking_username"),
                (strings.username_not_found, "chats.username_not_found"),
                (strings.username_key_required, "chats.username_key_required"),
                (strings.starred_empty, "starred.empty"),
                (strings.starred_empty_caption, "starred.empty_caption"),
                (strings.labels_empty, "labels.empty"),
                (strings.labels_empty_caption, "labels.empty_caption"),
                (strings.labels_edit, "labels.edit"),
                (strings.labels_name, "labels.name"),
                (strings.labels_color, "labels.color"),
                (strings.labels_delete_title, "labels.delete_title"),
                (strings.labels_color_number, "labels.color_number"),
                (strings.blocked_empty_caption, "privacy.blocked_none_caption"),
                (strings.block_picker_none, "privacy.block_picker_none"),
                (strings.block_named, "profile.block_named"),
            ] {
                assert_eq!(value, i18n::t(key, locale), "{key}");
                assert_ne!(value, key, "{key} resolves to itself");
            }
            for (value, key) in [
                (strings.enter_phone_start, "chats.enter_phone_start"),
                (strings.checking_number, "chats.checking_number"),
            ] {
                assert_eq!(value, crate::calls::s(key, locale), "{key}");
                assert_ne!(value, key, "{key} resolves to itself");
            }
        }
        assert_eq!(
            Strings::for_locale(Locale::En).username_not_found,
            "No WhatsApp account uses {username}."
        );
        assert_eq!(
            Strings::for_locale(Locale::Id).username_not_found,
            "Tidak ada akun WhatsApp yang menggunakan {username}."
        );
        assert_eq!(
            Strings::for_locale(Locale::En).labels_empty_caption,
            "Labels keep chats and messages organized, synced across your devices."
        );
        assert_eq!(
            Strings::for_locale(Locale::Id).labels_empty_caption,
            "Label menjaga chat dan pesan tetap teratur, tersinkron di semua perangkat Anda."
        );
        assert_eq!(Strings::for_locale(Locale::En).block_named, "Block {name}");
        assert_eq!(Strings::for_locale(Locale::Id).block_named, "Blokir {name}");
        assert_eq!(
            Strings::for_locale(Locale::En).enter_phone_start,
            "Enter a phone number to start a chat"
        );
        assert_eq!(
            Strings::for_locale(Locale::Id).enter_phone_start,
            "Masukkan nomor telepon untuk memulai chat"
        );
    }
}

//! The right info drawer: contact info and group info, sliced
//! 1:1 from the settled egui dock (`crates/app/src/profile/`)
//! in the WhatsApp native anatomy.
//!
//! Placement contract: this renders a fixed-width column, never
//! an overlay and never a modal. The caller puts it in the
//! shell's flex row as the third column, so opening it pushes
//! the conversation narrower (wrap), exactly the native drawer
//! behaviour; only a genuinely narrow window may overlay it,
//! and that decision stays with the shell. Sub-pages drill
//! inside the dock: the caller swaps [`InfoSubpage`] and the
//! header's left control becomes a back arrow, the native
//! placement for media, starred, notifications, disappearing
//! messages, encryption and chat lock. Nothing here opens a
//! popup.
//!
//! Stateless, like `primitives`: the caller entity owns the
//! chat, the current sub-page and every toggle, and receives
//! one [`InfoAction`] per click through a plain function
//! pointer wired with `Context::listener`. Rows whose data the
//! caller has not loaded render as empty states, never
//! invented members, media or security codes. Glyphs stand in
//! for the WDS SVG icons until the asset pipeline lands, the
//! same stand-in `surfaces` uses.
//!
//! Anatomy ported from the egui dock, not reinvented: 408 pt
//! column (`DOCK_WIDTH`), 64 pt header with the close control
//! left of the title, 96 pt centred avatar, action circles,
//! 42 pt rows with the label on the 38 pt grid line, hairlines
//! inset to the label, and the native row order per kind.
//! Contact: media entry, starred, mute, disappearing, chat
//! lock, encryption, favorite, clear, block, report, delete.
//! Group: description, media entry, starred, notification
//! settings, encryption, disappearing, chat lock, members
//! (the Add member row leading, per-member admin and
//! remove controls for own admins), favorite, clear,
//! exit, then the management rows (group settings,
//! invite link, reported messages for admins and
//! member requests under approval) drilling inside
//! the dock, the egui order. The member list carries
//! its search toggle, the 200-row cap with the See
//! all tail, and the self row's member-tag editor;
//! the invite page paints the link's QR over its text,
//! the egui page whole.
//! There is no group report row:
//! reports in this client are per message, matching the egui
//! dock's ruling.

use gpui::{div, img, prelude::*, px, AnyElement, Context, Div, ObjectFit, StyledImage};

use crate::business::{self, ProfileLoad};
use crate::icons::{self, Icon};
use crate::model::{Chat, ChatKind, Message, MessageKind};
use crate::theme::Theme;

/// Drawer width in points, divider included. The widest panel
/// the three-column layout gives the info surface (egui
/// `DOCK_WIDTH`, widened from 360 by owner ruling).
pub const WIDTH: f32 = 408.0;
/// Simple row height (egui `DOCK_ROW_H`).
pub const ROW_H: f32 = 42.0;
/// Identity avatar diameter (egui profile header).
pub const AVATAR: f32 = 96.0;

/// One media grid tile's side: three square tiles across
/// the drawer between its insets, gaps included. Fixed,
/// never flexed, so a lone photo stands as one grid cell
/// at the left instead of stretching into a caption card.
fn gallery_tile_size(theme: Theme) -> f32 {
    (WIDTH - 2.0 * theme.layout.drawer_inset_x - 2.0 * theme.spacing.s1) / 3.0
}

// ----------------------------------------------------------------
// Vocabulary
// ----------------------------------------------------------------

/// Which page the dock body shows. `Root` is the info body;
/// every other variant drills inside the dock and returns to
/// `Root` through the header back arrow. The caller owns the
/// current value; rows only ask for a change via
/// [`InfoAction::OpenSubpage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum InfoSubpage {
    /// Contact info / group info body.
    #[default]
    Root,
    /// Media, links and docs gallery, on one tab.
    Media(MediaTab),
    /// This chat's starred messages.
    Starred,
    /// Notification settings (the mute toggle lives here for
    /// groups, the native placement).
    Notifications,
    /// Disappearing-messages duration picker.
    Disappearing,
    /// Encryption verification page.
    Encryption,
    /// Chat lock page.
    ChatLock,
    /// Group settings page: photo, name and description,
    /// add participant, invite link, approval, mode and
    /// permission choices, the egui card.
    GroupSettings,
    /// Group invite link page.
    GroupInvite,
    /// Add participant picker: roster contacts who are
    /// not members yet, a tap adds.
    AddParticipants,
    /// Member requests review, under approval.
    GroupRequests,
    /// Reported messages, admins only.
    GroupReported,
}

impl InfoSubpage {
    /// Header title. The root title follows the chat kind, the
    /// native "Contact info" / "Group info" pair.
    #[must_use]
    pub const fn title(self, kind: ChatKind) -> &'static str {
        match self {
            Self::Root => match kind {
                ChatKind::Direct => "Contact info",
                ChatKind::Group => "Group info",
                ChatKind::Channel => "Channel info",
                ChatKind::Broadcast => "Broadcast list info",
            },
            Self::Media(_) => "Media, links and docs",
            Self::Starred => "Starred messages",
            Self::Notifications => "Notification settings",
            Self::Disappearing => "Disappearing messages",
            Self::Encryption => "Encryption",
            Self::ChatLock => "Chat lock",
            Self::GroupSettings => "Group settings",
            Self::GroupInvite => "Invite link",
            Self::AddParticipants => "Add participant",
            Self::GroupRequests => "Member requests",
            Self::GroupReported => "Reported messages",
        }
    }

    /// Where the header's left control leads: `None` at the
    /// root, where that control is the close X instead.
    #[must_use]
    pub const fn parent(self) -> Option<Self> {
        match self {
            Self::Root => None,
            _ => Some(Self::Root),
        }
    }
}

/// One tab of the media gallery sub-page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MediaTab {
    /// Photos and videos grid.
    #[default]
    Media,
    /// Shared links list.
    Links,
    /// Shared documents list.
    Docs,
}

impl MediaTab {
    /// All tabs in native order.
    pub const ALL: [Self; 3] = [Self::Media, Self::Links, Self::Docs];

    /// Tab label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Media => "Media",
            Self::Links => "Links",
            Self::Docs => "Docs",
        }
    }

    /// Empty-state pair (title, caption) for a tab with no
    /// loaded items, in the native wording.
    #[must_use]
    pub const fn empty(self) -> (&'static str, &'static str) {
        match self {
            Self::Media => ("No media", "Media shared in this chat will appear here."),
            Self::Links => ("No links", "Links shared in this chat will appear here."),
            Self::Docs => ("No documents", "Documents shared in this chat will appear here."),
        }
    }
}

impl MediaTab {
    /// Whether a message belongs on this tab: photos are
    /// image messages, docs are document messages, and
    /// links are text messages carrying a URL (a caption
    /// URL on a photo stays a photo). The one rule the
    /// counts, the gallery items, and the gallery bytes
    /// all share, so they can never disagree.
    #[must_use]
    pub fn includes(self, message: &Message) -> bool {
        match self {
            Self::Media => matches!(message.kind, MessageKind::Image | MessageKind::Video),
            Self::Links => message.kind == MessageKind::Text && message.body.contains("http"),
            Self::Docs => message.kind == MessageKind::Document,
        }
    }
}

/// The messages behind one gallery tab, in conversation
/// order: the slice the caller builds its gallery items
/// from, filtered by the same rule the counts use.
#[must_use]
pub fn gallery_messages<'a>(messages: &[&'a Message], tab: MediaTab) -> Vec<&'a Message> {
    messages.iter().copied().filter(|message| tab.includes(message)).collect()
}

/// The model bytes for a gallery slice, index-aligned
/// with it: entry `i` is message `i`'s paintable media
/// bytes (the wire thumbnail, or the full pixels once
/// the fetch upgraded them), or `None` while unresolved
/// and always for view-once media. Feed the result to
/// [`InfoDockProps::gallery_photos`] beside items built
/// from the same slice, and the drawer tiles paint the
/// same bytes the conversation tile paints.
#[must_use]
pub fn gallery_photos<'a>(messages: &[&'a Message]) -> Vec<Option<&'a [u8]>> {
    messages.iter().map(|message| message.paintable_media_bytes().map(|bytes| &bytes[..])).collect()
}

/// Disappearing-messages duration, the native four-step set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Disappearing {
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

impl Disappearing {
    /// All durations in native order.
    pub const ALL: [Self; 4] = [Self::Off, Self::Hours24, Self::Days7, Self::Days90];

    /// The wire timer in seconds this pick sends.
    #[must_use]
    pub const fn secs(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Hours24 => 86_400,
            Self::Days7 => 604_800,
            Self::Days90 => 7_776_000,
        }
    }

    /// The pick a wire timer reads as; a value outside
    /// the native four-step set reads as the nearest
    /// standing step the server reported, never a guess
    /// between steps.
    #[must_use]
    pub const fn from_secs(secs: u32) -> Self {
        match secs {
            0 => Self::Off,
            1..=86_400 => Self::Hours24,
            86_401..=604_800 => Self::Days7,
            _ => Self::Days90,
        }
    }

    /// Row label, also the value under the root row.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Hours24 => "24 hours",
            Self::Days7 => "7 days",
            Self::Days90 => "90 days",
        }
    }
}

/// Media / links / docs counts for the entry row's total,
/// computed by the caller from the loaded conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MediaCounts {
    /// Photos and videos.
    pub media: usize,
    /// Shared links.
    pub links: usize,
    /// Shared documents.
    pub docs: usize,
}

impl MediaCounts {
    /// Count one chat's loaded messages by gallery tab. The
    /// single rule every caller shares, so the entry row, the
    /// tab chips and the gallery items behind them can never
    /// disagree: photos are image messages, docs are document
    /// messages, and links are text messages carrying a URL
    /// (a caption URL on a photo stays a photo, the same rule
    /// the shell gallery mapping uses).
    #[must_use]
    pub fn from_messages<'a>(messages: impl IntoIterator<Item = &'a Message>) -> Self {
        let mut counts = Self::default();
        for message in messages {
            for tab in MediaTab::ALL {
                if tab.includes(message) {
                    match tab {
                        MediaTab::Media => counts.media += 1,
                        MediaTab::Links => counts.links += 1,
                        MediaTab::Docs => counts.docs += 1,
                    }
                }
            }
        }
        counts
    }

    /// The total the entry row prints.
    #[must_use]
    pub const fn total(self) -> usize {
        self.media + self.links + self.docs
    }

    /// The count behind one gallery tab.
    #[must_use]
    pub const fn of(self, tab: MediaTab) -> usize {
        match tab {
            MediaTab::Media => self.media,
            MediaTab::Links => self.links,
            MediaTab::Docs => self.docs,
        }
    }
}

/// One group member row, caller-resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Member<'a> {
    /// Index into the caller's full member slice, so a
    /// filtered or capped row still names its member.
    pub index: usize,
    /// Display name.
    pub name: &'a str,
    /// About / phone line under the name; empty hides it.
    pub subtitle: &'a str,
    /// Carries the admin badge.
    pub admin: bool,
    /// This account's own row: no admin or remove
    /// controls stand on it.
    pub is_self: bool,
}

/// A group's permission standings as the settings page
/// paints them; `None` is unreported and paints no
/// standing choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GroupPermissions {
    pub approval: Option<bool>,
    pub announce: Option<bool>,
    pub locked: Option<bool>,
    pub member_add_admins_only: Option<bool>,
    pub member_link_admins_only: Option<bool>,
    pub no_frequently_forwarded: Option<bool>,
    pub allow_admin_reports: Option<bool>,
    pub limit_sharing: Option<bool>,
}

/// Which boolean permission a settings switch writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupPermission {
    MemberAddAdminsOnly,
    MemberLinkAdminsOnly,
    NoFrequentlyForwarded,
    AllowAdminReports,
    LimitSharing,
}

/// The group settings page's painted fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupField {
    Subject,
    Description,
    MemberSearch,
    MemberLabel,
}

/// One pending membership request row, caller-resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JoinRequest<'a> {
    pub name: &'a str,
}

/// One reported-message row, caller-resolved: the
/// archived sender and body when this device holds
/// the message, and the reporters joined for the
/// by-line (empty hides it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReportedEntry<'a> {
    pub snippet: Option<(&'a str, &'a str)>,
    pub reporters: &'a str,
}

/// The group management data behind the dock: own role,
/// invite link, permissions, the info drafts and the
/// add-participant candidates. `None` on the props
/// hides every management row (broadcast lists).
#[derive(Debug, Clone, Copy)]
pub struct GroupDock<'a> {
    pub own_admin: bool,
    pub members_loaded: bool,
    pub member_count: usize,
    pub invite_link: Option<&'a str>,
    pub permissions: GroupPermissions,
    pub subject: &'a str,
    pub description_draft: &'a str,
    pub focused_field: Option<GroupField>,
    pub add_candidates: &'a [Member<'a>],
    /// A photo stands on the group, so Remove photo
    /// offers.
    pub has_photo: bool,
    /// Member search field standing and its query.
    pub member_search_open: bool,
    pub member_search: &'a str,
    /// Rows hidden past the painted cap; the See all
    /// tail names the count, `None` hides the tail.
    pub see_all_more: Option<usize>,
    /// The add-participant share-history switch.
    pub share_history: bool,
    /// A retryable history share stands, so the
    /// settings page offers its retry.
    pub history_retry: bool,
    /// Own member label draft and standing value; the
    /// editor saves only a changed draft, the egui
    /// gate, and stands open under the member list
    /// when the self row's tag action opened it.
    pub member_label_draft: &'a str,
    pub own_label: Option<&'a str>,
    pub member_label_open: bool,
    pub member_label_pending: bool,
    /// Pending requests; `None` until a fetch answered.
    pub join_requests: Option<&'a [JoinRequest<'a>]>,
    /// Reported messages; `None` until the fetch
    /// answered, with its failure line apart.
    pub reported: Option<&'a [ReportedEntry<'a>]>,
    pub reported_error: Option<&'a str>,
}

/// One starred-message row on the starred sub-page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StarredEntry<'a> {
    /// Sender line ("You" for own messages, caller-resolved).
    pub sender: &'a str,
    /// Date label beside the sender.
    pub meta: &'a str,
    /// Message snippet, already redacted by the caller where
    /// the message kind demands it.
    pub snippet: &'a str,
}

/// One gallery item on the media sub-page: a tile caption for
/// media, a title/subtitle row for links and docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GalleryItem<'a> {
    /// Caption or title.
    pub title: &'a str,
    /// Subtitle; empty hides it.
    pub subtitle: &'a str,
}

/// Everything the dock can ask the caller to do. Confirmations
/// for the destructive tail (clear, block, report, delete,
/// exit) are the caller's dialogs; the dock only reports the
/// tap, in the native order those rows stand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InfoAction {
    /// Header X at the root: close the drawer.
    Close,
    /// Header back arrow on a sub-page: return to the root.
    Back,
    /// Drill into a sub-page inside the dock.
    OpenSubpage(InfoSubpage),
    /// Audio call action circle.
    AudioCall,
    /// Video call action circle.
    VideoCall,
    /// Search action circle: search inside this chat.
    SearchInChat,
    /// Mute toggle flipped (root row for contacts, the
    /// notifications page for groups).
    ToggleMute,
    /// Chat lock toggle flipped on its page.
    ToggleChatLock,
    /// A disappearing duration was picked.
    SetDisappearing(Disappearing),
    /// A starred entry was tapped: locate it in the
    /// conversation. Index into the caller's starred slice.
    OpenStarred(usize),
    /// A gallery item was tapped. Index into the caller's
    /// gallery slice for the open tab.
    OpenGalleryItem(usize),
    /// A member row was tapped. Index into the caller's
    /// member slice.
    OpenMember(usize),
    /// Favourite row: add or remove, caller reads the chat.
    ToggleFavorite,
    /// Clear chat row (danger).
    ClearChat,
    /// Block / unblock row, contacts only (danger).
    ToggleBlock,
    /// Report row, contacts only (danger).
    Report,
    /// Delete chat row, contacts only (danger tail).
    DeleteChat,
    /// Exit group row, groups only (danger tail).
    ExitGroup,
    /// A group settings field was tapped for editing.
    FocusGroupField(GroupField),
    /// Save group info button.
    SaveGroupInfo,
    /// Change photo button on the settings page.
    ChangeGroupPhoto,
    /// Remove photo button on the settings page.
    RemoveGroupPhoto,
    /// An add-participant candidate was tapped. Index
    /// into the caller's candidate slice.
    AddParticipant(usize),
    /// Make or remove admin on a member row. Index into
    /// the caller's member slice.
    ToggleMemberAdmin(usize),
    /// Remove a member row. Index into the caller's
    /// member slice; the caller confirms.
    RemoveMember(usize),
    /// Show link button on the invite page.
    FetchInviteLink,
    /// Copy link button on the invite page.
    CopyInviteLink,
    /// Reset link button on the invite page.
    ResetInviteLink,
    /// Approve new members switch.
    ToggleApproval,
    /// Who can send messages radio.
    SetAnnounce(bool),
    /// Who can edit group info radio.
    SetLocked(bool),
    /// A permission radio or switch.
    SetGroupPermission(GroupPermission, bool),
    /// Member header search toggle.
    ToggleMemberSearch,
    /// See all tail: lift the member cap.
    SeeAllMembers,
    /// Self row member-tag action: open the editor.
    OpenMemberLabelEditor,
    /// Save the member label draft.
    SaveMemberLabel,
    /// Share recent messages switch.
    ToggleShareHistory,
    /// Retry sharing button.
    RetryHistoryShare,
    /// Review button: fetch the pending requests.
    FetchJoinRequests,
    /// Approve or reject one request. Index into the
    /// caller's request slice.
    ReviewJoinRequest(usize, bool),
    /// Retry the reported fetch from its failure line.
    RetryReported,
    /// View catalog row in the business section: the caller
    /// opens this chat's catalog browsing.
    OpenBusinessCatalog,
    /// A business link line (website or mailto), already
    /// validated as an OS target by the business module.
    OpenBusinessLink(String),
    /// The business hours status row: expand or collapse
    /// the week's hours under it.
    ToggleBusinessHours,
    /// Retry the business profile fetch from its failed
    /// line in the dock.
    RetryBusinessProfile,
}

/// The trailing danger row each kind closes with.
#[must_use]
pub const fn trailing_danger(kind: ChatKind) -> InfoAction {
    match kind {
        ChatKind::Direct | ChatKind::Channel | ChatKind::Broadcast => InfoAction::DeleteChat,
        ChatKind::Group => InfoAction::ExitGroup,
    }
}

/// Callback into the caller entity, one action per tap. A
/// plain function pointer, like `primitives::PickHandler`, so
/// the dock stays stateless and ownership stays in one place.
pub type InfoHandler<T> = fn(&mut T, InfoAction, &mut Context<T>);

// ----------------------------------------------------------------
// Props
// ----------------------------------------------------------------

/// Everything one frame of the dock paints. Build with
/// [`InfoDockProps::new`] and set the fields the caller has
/// loaded; unloaded data stays at its empty default and
/// renders as the native empty state.
#[derive(Debug, Clone, Copy)]
pub struct InfoDockProps<'a> {
    /// Tokens for the active scheme; light and dark paint
    /// through the same code.
    pub theme: Theme,
    /// The chat whose info stands open. Name, subtitle, kind,
    /// mute and favorite read from here.
    pub chat: &'a Chat,
    /// Current page inside the dock.
    pub subpage: InfoSubpage,
    /// Contact About text, when the contact carries one.
    pub about: Option<&'a str>,
    /// Group description; `None` prints the native
    /// "No description yet." line.
    pub description: Option<&'a str>,
    /// Entry-row counts.
    pub counts: MediaCounts,
    /// Gallery items for the open media tab.
    pub gallery_items: &'a [GalleryItem<'a>],
    /// Encoded photo bytes for the media tab's tiles,
    /// index-aligned with `gallery_items`: entry `i` is
    /// item `i`'s model media bytes, or `None` while
    /// they are unresolved. Build it with
    /// [`gallery_photos`] over the same slice the items
    /// came from. The slice may be shorter than
    /// `gallery_items` (missing entries paint the labelled
    /// placeholder tile); links and docs rows ignore it.
    pub gallery_photos: &'a [Option<&'a [u8]>],
    /// This chat's starred entries, newest first.
    pub starred: &'a [StarredEntry<'a>],
    /// Group members in display order; the caller truncates
    /// long lists the way native pages them.
    pub members: &'a [Member<'a>],
    /// Current disappearing duration.
    pub disappearing: Disappearing,
    /// Chat lock state.
    pub locked: bool,
    /// Block state, contacts only; flips the row to Unblock.
    pub blocked: bool,
    /// Security code text for the encryption page, when the
    /// session has one. `None` prints the pending line and
    /// never a fabricated code.
    pub security_code: Option<&'a str>,
    /// Group management data; `None` hides the
    /// management rows and pages.
    pub group: Option<GroupDock<'a>>,
    /// The chat's business section, direct chats only;
    /// `None` (not asked, or not a direct chat) paints no
    /// section, and a fetched non-business paints none
    /// either, the egui dock rule.
    pub business: Option<BusinessSection<'a>>,
}

/// The business section's caller-resolved data: where the
/// profile fetch stands, the local weekday and minute for
/// the open/closed row (`None` paints no status rather than
/// a guessed one), and whether the week's hours stand
/// expanded under it.
#[derive(Debug, Clone, Copy)]
pub struct BusinessSection<'a> {
    /// Where the business profile fetch stands.
    pub profile: &'a ProfileLoad,
    /// Local weekday and minute, for the status row.
    pub now: Option<(business::Weekday, u32)>,
    /// Whether the week's hours stand expanded.
    pub hours_expanded: bool,
}

impl<'a> InfoDockProps<'a> {
    /// Root page for `chat` with nothing else loaded yet.
    #[must_use]
    pub fn new(theme: Theme, chat: &'a Chat) -> Self {
        Self {
            theme,
            chat,
            subpage: InfoSubpage::Root,
            about: None,
            description: None,
            counts: MediaCounts::default(),
            gallery_items: &[],
            gallery_photos: &[],
            starred: &[],
            members: &[],
            disappearing: Disappearing::Off,
            locked: false,
            blocked: false,
            security_code: None,
            group: None,
            business: None,
        }
    }
}

// ----------------------------------------------------------------
// Render
// ----------------------------------------------------------------

/// Render the drawer as a push column: hairline divider on
/// its left edge, header, then the scrolling page body. The
/// caller places it as a flex sibling of the conversation so
/// the conversation wraps narrower; this module never
/// positions itself absolutely.
pub fn render<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    let body: AnyElement = match props.subpage {
        InfoSubpage::Root => root_body(props, cx, on_action).into_any_element(),
        InfoSubpage::Media(tab) => media_body(props, tab, cx, on_action).into_any_element(),
        InfoSubpage::Starred => starred_body(props, cx, on_action).into_any_element(),
        InfoSubpage::Notifications => notifications_body(props, cx, on_action).into_any_element(),
        InfoSubpage::Disappearing => disappearing_body(props, cx, on_action).into_any_element(),
        InfoSubpage::Encryption => encryption_body(props).into_any_element(),
        InfoSubpage::ChatLock => chat_lock_body(props, cx, on_action).into_any_element(),
        InfoSubpage::GroupSettings => group_settings_body(props, cx, on_action).into_any_element(),
        InfoSubpage::GroupInvite => group_invite_body(props, cx, on_action).into_any_element(),
        InfoSubpage::AddParticipants => {
            add_participants_body(props, cx, on_action).into_any_element()
        }
        InfoSubpage::GroupRequests => group_requests_body(props, cx, on_action).into_any_element(),
        InfoSubpage::GroupReported => group_reported_body(props, cx, on_action).into_any_element(),
    };
    div()
        .w(px(WIDTH))
        .h_full()
        .flex()
        .bg(theme.colors.bg_panel.gpui())
        .text_color(theme.colors.text_primary.gpui())
        .child(div().w(px(1.0)).h_full().bg(theme.colors.border.gpui()))
        .child(
            div().flex_1().h_full().flex().flex_col().child(header(props, cx, on_action)).child(
                div()
                    .id("info-dock-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .pb(px(theme.spacing.s6))
                    .child(body),
            ),
        )
}

/// Header: close X (root) or back arrow (sub-page) left of
/// the title, the native drawer header. No trailing control:
/// native keeps this header bare.
fn header<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    let (icon, action) = match props.subpage.parent() {
        None => (Icon::X, InfoAction::Close),
        Some(_) => (Icon::ArrowBack, InfoAction::Back),
    };
    div()
        .h(px(theme.layout.header))
        .px(px(theme.layout.drawer_inset_x))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .child(
            div()
                .id("info-dock-header-control")
                .size(px(theme.layout.hit_target_min))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(theme.colors.bg_search.gpui()))
                .child(icons::element_resting(icon, icons::SIZE_MENU, theme.colors.text_primary))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, action.clone(), cx);
                })),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.heading))
                .child(props.subpage.title(props.chat.kind)),
        )
}

// ----------------------------------------------------------------
// Root body
// ----------------------------------------------------------------

fn root_body<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let mut sections: Vec<AnyElement> = vec![identity(props, cx, on_action).into_any_element()];
    match props.chat.kind {
        // Channel and broadcast docks are not sliced yet;
        // they stand on the nearest existing anatomy
        // until their surface lane lands.
        ChatKind::Direct | ChatKind::Channel => {
            contact_sections(props, cx, on_action, &mut sections)
        }
        ChatKind::Group | ChatKind::Broadcast => {
            group_sections(props, cx, on_action, &mut sections)
        }
    }
    div().flex().flex_col().children(sections)
}

/// Centred identity block: avatar, name, subtitle, then the
/// Audio / Video / Search action circles.
fn identity<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    let group = props.chat.is_group();
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s2))
        .px(px(theme.layout.drawer_inset_x))
        .pt(px(theme.spacing.s4))
        .child(crate::avatar::seeded_bytes(
            theme,
            &props.chat.name,
            if group {
                crate::avatar::AvatarKind::Group
            } else {
                crate::avatar::AvatarKind::Person
            },
            props.chat.photo.as_deref(),
            AVATAR,
            props.chat.avatar_seed,
        ))
        .child(
            div()
                .pt(px(theme.spacing.s2))
                .text_size(px(theme.type_scale.heading))
                .child(props.chat.name.clone()),
        )
        .when(!props.chat.subtitle.is_empty(), |block| {
            block.child(
                div()
                    .text_color(theme.colors.text_secondary.gpui())
                    .text_size(px(theme.type_scale.body2))
                    .child(props.chat.subtitle.clone()),
            )
        })
        .child(
            div()
                .flex()
                .gap(px(theme.spacing.s6))
                .pt(px(theme.spacing.s4))
                .pb(px(theme.spacing.s2))
                .child(action_circle(
                    props,
                    "info-action-audio",
                    Icon::Phone,
                    "Audio",
                    InfoAction::AudioCall,
                    cx,
                    on_action,
                ))
                .child(action_circle(
                    props,
                    "info-action-video",
                    Icon::Videocam,
                    "Video",
                    InfoAction::VideoCall,
                    cx,
                    on_action,
                ))
                .child(action_circle(
                    props,
                    "info-action-search",
                    Icon::Search,
                    "Search",
                    InfoAction::SearchInChat,
                    cx,
                    on_action,
                )),
        )
}

/// One action circle: accent icon on the chip rung, label
/// under it, the native identity-row anatomy.
#[allow(clippy::too_many_arguments)]
fn action_circle<T: 'static>(
    props: &InfoDockProps<'_>,
    id: &'static str,
    icon: Icon,
    label: &'static str,
    action: InfoAction,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s1_5))
        .child(
            div()
                .id(id)
                .size(px(48.0))
                .rounded_full()
                .bg(theme.colors.chip_active.gpui())
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(theme.colors.bg_search.gpui()))
                .child(icons::element_resting(icon, 24.0, theme.colors.accent))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, action.clone(), cx);
                })),
        )
        .child(div().text_size(px(theme.type_scale.body2)).child(label))
}

fn contact_sections<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
    sections: &mut Vec<AnyElement>,
) {
    let theme = props.theme;
    // The business section leads the contact body, before
    // About and the media row, the native order the egui
    // dock paints; a non-business contact gets none of it.
    if props.chat.kind == ChatKind::Direct {
        if let Some(section) = props.business {
            business_section(props, section, cx, on_action, sections);
        }
    }
    if let Some(about) = props.about {
        sections.push(section_label(theme, "About").into_any_element());
        sections.push(prose(theme, about).into_any_element());
    }
    sections.push(media_entry_row(props, cx, on_action).into_any_element());
    sections.push(separator(theme).into_any_element());
    // Native contact order: starred, mute toggle,
    // disappearing, chat lock, encryption.
    sections.push(
        row(
            props,
            RowSpec::nav("info-starred", Icon::Star, "Starred messages", InfoSubpage::Starred),
            cx,
            on_action,
        )
        .into_any_element(),
    );
    sections.push(
        row(
            props,
            RowSpec::toggle(
                "info-mute",
                Icon::BellOff,
                "Mute notifications",
                props.chat.muted,
                InfoAction::ToggleMute,
            ),
            cx,
            on_action,
        )
        .into_any_element(),
    );
    sections.push(disappearing_row(props, cx, on_action).into_any_element());
    sections.push(chat_lock_row(props, cx, on_action).into_any_element());
    sections.push(encryption_row(props, cx, on_action).into_any_element());
    sections.push(separator(theme).into_any_element());
    sections.push(favorite_row(props, cx, on_action).into_any_element());
    sections.push(
        row(
            props,
            RowSpec::danger("info-clear", Icon::Cancel, "Clear chat", InfoAction::ClearChat),
            cx,
            on_action,
        )
        .into_any_element(),
    );
    let block_label = if props.blocked {
        format!("Unblock {}", props.chat.name)
    } else {
        format!("Block {}", props.chat.name)
    };
    sections.push(
        row(
            props,
            RowSpec::danger("info-block", Icon::Block, block_label, InfoAction::ToggleBlock),
            cx,
            on_action,
        )
        .into_any_element(),
    );
    sections.push(
        row(
            props,
            RowSpec::danger(
                "info-report",
                Icon::BackHand,
                format!("Report {}", props.chat.name),
                InfoAction::Report,
            ),
            cx,
            on_action,
        )
        .into_any_element(),
    );
    sections.push(
        row(
            props,
            RowSpec::danger("info-delete", Icon::Delete, "Delete chat", InfoAction::DeleteChat),
            cx,
            on_action,
        )
        .into_any_element(),
    );
}

/// The business section: the marker line, the open/closed
/// status row expanding to the week's hours, description,
/// email and website link lines, address, and the row that
/// opens the catalog, in the egui dock's order. A fetch in
/// flight paints loading prose and a failure its retry, so
/// neither reads as a plain non-business contact.
fn business_section<T: 'static>(
    props: &InfoDockProps<'_>,
    section: BusinessSection<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
    sections: &mut Vec<AnyElement>,
) {
    let theme = props.theme;
    let profile = match section.profile {
        ProfileLoad::Loading => {
            sections.push(prose(theme, "Loading business profile").into_any_element());
            sections.push(separator(theme).into_any_element());
            return;
        }
        ProfileLoad::Failed(message) => {
            sections.push(prose(theme, message).into_any_element());
            sections.push(row(
                props,
                RowSpec::action(
                    "info-business-retry",
                    Icon::Storefront,
                    "Retry",
                    InfoAction::RetryBusinessProfile,
                ),
                cx,
                on_action,
            ));
            sections.push(separator(theme).into_any_element());
            return;
        }
        ProfileLoad::NotBusiness => return,
        ProfileLoad::Loaded(profile) => profile,
    };
    if let Some(categories) = profile.category_line() {
        sections.push(prose(theme, &categories).into_any_element());
    }
    sections.push(prose(theme, "This is a business account.").into_any_element());
    if let Some((open, summary)) =
        section.now.and_then(|(day, minute)| profile.open_status(day, minute))
    {
        let mut spec = RowSpec::action(
            "info-business-hours",
            Icon::Schedule,
            if open { "Open now" } else { "Closed" },
            InfoAction::ToggleBusinessHours,
        );
        spec.subtitle = Some(summary);
        spec.trailing = Trailing::Chevron;
        sections.push(row(props, spec, cx, on_action));
        if section.hours_expanded {
            let mut days: Vec<&business::DayHours> = profile.hours.iter().collect();
            days.sort_by_key(|day| day.day.order());
            for day in days {
                sections.push(
                    prose(theme, &format!("{}  {}", day.day.name(), day.mode.text()))
                        .into_any_element(),
                );
            }
        }
    }
    sections.push(separator(theme).into_any_element());
    if !profile.description.trim().is_empty() {
        sections.push(prose(theme, profile.description.trim()).into_any_element());
    }
    let mut link_index = 0usize;
    let mut link_row =
        |sections: &mut Vec<AnyElement>, icon: Icon, text: &str, target: Option<String>| {
            match target {
                Some(target) => {
                    let mut spec = RowSpec::action(
                        "info-business-link",
                        icon,
                        text.to_owned(),
                        InfoAction::OpenBusinessLink(target),
                    );
                    spec.id_index = Some(link_index);
                    link_index += 1;
                    sections.push(row(props, spec, cx, on_action));
                }
                None => sections.push(prose(theme, text).into_any_element()),
            }
        };
    if let Some(email) = profile.email.as_deref().map(str::trim).filter(|e| !e.is_empty()) {
        link_row(sections, Icon::Mail, email, business::email_target(email));
    }
    for site in profile.websites.iter().map(|site| site.trim()).filter(|s| !s.is_empty()) {
        link_row(sections, Icon::Link, site, business::website_target(site));
    }
    if let Some(address) = profile.address.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
        sections.push(prose(theme, address).into_any_element());
    }
    sections.push(separator(theme).into_any_element());
    let mut spec = RowSpec::action(
        "info-business-catalog",
        Icon::Storefront,
        "View catalog",
        InfoAction::OpenBusinessCatalog,
    );
    spec.trailing = Trailing::Chevron;
    sections.push(row(props, spec, cx, on_action));
    sections.push(separator(theme).into_any_element());
}

fn group_sections<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
    sections: &mut Vec<AnyElement>,
) {
    let theme = props.theme;
    sections.push(section_label(theme, "Description").into_any_element());
    sections
        .push(prose(theme, props.description.unwrap_or("No description yet.")).into_any_element());
    sections.push(media_entry_row(props, cx, on_action).into_any_element());
    sections.push(separator(theme).into_any_element());
    // Native group order: starred, notification settings,
    // encryption, disappearing, chat lock.
    sections.push(
        row(
            props,
            RowSpec::nav("info-starred", Icon::Star, "Starred messages", InfoSubpage::Starred),
            cx,
            on_action,
        )
        .into_any_element(),
    );
    sections.push(
        row(
            props,
            RowSpec::nav(
                "info-notifications",
                Icon::Bell,
                "Notification settings",
                InfoSubpage::Notifications,
            ),
            cx,
            on_action,
        )
        .into_any_element(),
    );
    sections.push(encryption_row(props, cx, on_action).into_any_element());
    sections.push(disappearing_row(props, cx, on_action).into_any_element());
    sections.push(chat_lock_row(props, cx, on_action).into_any_element());
    sections.push(separator(theme).into_any_element());
    sections.push(members_section(props, cx, on_action).into_any_element());
    sections.push(separator(theme).into_any_element());
    sections.push(favorite_row(props, cx, on_action).into_any_element());
    sections.push(
        row(
            props,
            RowSpec::danger("info-clear", Icon::Cancel, "Clear chat", InfoAction::ClearChat),
            cx,
            on_action,
        )
        .into_any_element(),
    );
    sections.push(
        row(
            props,
            RowSpec::danger("info-exit", Icon::LogOut, "Exit group", InfoAction::ExitGroup),
            cx,
            on_action,
        )
        .into_any_element(),
    );
    // Management rows drill inside the dock, the egui
    // placement after the bottom action group.
    if props.group.is_some() {
        sections.push(separator(theme).into_any_element());
        sections.push(
            row(
                props,
                RowSpec::nav(
                    "info-group-settings",
                    Icon::Settings,
                    "Group settings",
                    InfoSubpage::GroupSettings,
                ),
                cx,
                on_action,
            )
            .into_any_element(),
        );
        sections.push(
            row(
                props,
                RowSpec::nav(
                    "info-group-invite",
                    Icon::Link,
                    "Invite link",
                    InfoSubpage::GroupInvite,
                ),
                cx,
                on_action,
            )
            .into_any_element(),
        );
        // Reported stands for admins and requests
        // under approval, the egui gates; a standing
        // the backend never reported offers neither.
        if let Some(group) = props.group {
            if group.own_admin {
                sections.push(
                    row(
                        props,
                        RowSpec::nav(
                            "info-group-reported",
                            Icon::Shield,
                            "Reported messages",
                            InfoSubpage::GroupReported,
                        ),
                        cx,
                        on_action,
                    )
                    .into_any_element(),
                );
            }
            if group.permissions.approval == Some(true) {
                sections.push(
                    row(
                        props,
                        RowSpec::nav(
                            "info-group-requests",
                            Icon::PersonAdd,
                            "Member requests",
                            InfoSubpage::GroupRequests,
                        ),
                        cx,
                        on_action,
                    )
                    .into_any_element(),
                );
            }
        }
    }
}

/// The "Media, links and docs" entry: total count trailing,
/// drills into the gallery sub-page inside the dock.
fn media_entry_row<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> AnyElement {
    let mut spec = RowSpec::nav(
        "info-media",
        Icon::Image,
        "Media, links and docs",
        InfoSubpage::Media(MediaTab::Media),
    );
    spec.trailing = Trailing::ValueChevron(props.counts.total().to_string());
    row(props, spec, cx, on_action)
}

fn disappearing_row<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> AnyElement {
    let mut spec = RowSpec::nav(
        "info-disappearing",
        Icon::Timer,
        "Disappearing messages",
        InfoSubpage::Disappearing,
    );
    spec.subtitle = Some(props.disappearing.label().to_string());
    row(props, spec, cx, on_action)
}

fn chat_lock_row<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> AnyElement {
    let mut spec = RowSpec::nav("info-chat-lock", Icon::Lock, "Chat lock", InfoSubpage::ChatLock);
    spec.subtitle = Some(if props.locked { "On" } else { "Off" }.to_string());
    row(props, spec, cx, on_action)
}

fn encryption_row<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> AnyElement {
    let mut spec =
        RowSpec::nav("info-encryption", Icon::Key, "Encryption", InfoSubpage::Encryption);
    spec.subtitle = Some("Messages are end-to-end encrypted".to_string());
    row(props, spec, cx, on_action)
}

fn favorite_row<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> AnyElement {
    let label = if props.chat.favorite { "Remove from favorites" } else { "Add to favorites" };
    row(
        props,
        RowSpec::action("info-favorite", Icon::Heart, label, InfoAction::ToggleFavorite),
        cx,
        on_action,
    )
}

/// Members block: section label with the loaded count, then
/// member rows on the same grid (avatar on the icon axis,
/// name on the label line, admin badge trailing).
fn members_section<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    let label = match props.group {
        Some(group) if group.members_loaded => format!("{} members", group.member_count),
        _ => "Members".to_owned(),
    };
    // Header with the search toggle at its trailing
    // edge, the egui member header.
    let mut header = div()
        .px(px(theme.layout.drawer_inset_x))
        .pt(px(theme.spacing.s4))
        .pb(px(theme.spacing.s2))
        .flex()
        .items_center()
        .child(
            div()
                .flex_1()
                .text_color(theme.colors.accent.gpui())
                .text_size(px(theme.type_scale.body2))
                .child(label),
        );
    if props.group.is_some() {
        header = header.child(member_control(
            theme,
            ("info-member-search-toggle", 0),
            Icon::Search,
            props.group.is_some_and(|group| group.member_search_open),
            InfoAction::ToggleMemberSearch,
            cx,
            on_action,
        ));
    }
    let mut block = div().flex().flex_col().child(header);
    if let Some(group) = props.group {
        if group.member_search_open {
            block = block.child(search_field(
                props,
                "info-member-search",
                "Search members",
                group.member_search,
                GroupField::MemberSearch,
                cx,
                on_action,
            ));
        }
    }
    // The native Add member row leads the list.
    if props.group.is_some() {
        block = block.child(row(
            props,
            RowSpec::nav(
                "info-add-member",
                Icon::PersonAdd,
                "Add member",
                InfoSubpage::AddParticipants,
            ),
            cx,
            on_action,
        ));
    }
    if props.members.is_empty() {
        block = block.child(empty_state(theme, "Members will appear here", ""));
    }
    for member in props.members {
        block = block.child(member_row(props, member, cx, on_action));
    }
    if let Some(more) = props.group.and_then(|group| group.see_all_more) {
        // The native "See all (N more)": a real action
        // that expands the full list in place.
        block = block.child(
            div()
                .id("info-members-see-all")
                .px(px(theme.layout.drawer_inset_x))
                .py(px(theme.spacing.s2))
                .cursor_pointer()
                .text_color(theme.colors.accent.gpui())
                .text_size(px(theme.type_scale.caption))
                .child(format!("See all ({more} more)"))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, InfoAction::SeeAllMembers, cx);
                })),
        );
    }
    // The self row's member-label editor, opened by
    // its tag action: the same draft and save path
    // the group settings page uses.
    if props.group.is_some_and(|group| group.member_label_open) {
        block = block.child(member_label_editor(props, cx, on_action));
    }
    block
}

/// A captionless painted field (the member search):
/// the placeholder names it while empty, a tap asks
/// the caller for focus.
fn search_field<T: 'static>(
    props: &InfoDockProps<'_>,
    id: &'static str,
    placeholder: &'static str,
    value: &str,
    field: GroupField,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    let focused = props.group.is_some_and(|group| group.focused_field == Some(field));
    let empty = value.is_empty();
    div().px(px(theme.layout.drawer_inset_x)).pb(px(theme.spacing.s2)).child(
        div()
            .id(id)
            .min_h(px(theme.layout.search_pill))
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s2_5))
            .flex()
            .items_center()
            .rounded(px(theme.radius.small))
            .bg(theme.colors.bg_search.gpui())
            .border_1()
            .border_color(if focused { theme.colors.accent } else { theme.colors.bg_search }.gpui())
            .cursor_pointer()
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .text_size(px(theme.type_scale.body2))
                    .text_color(
                        if empty { theme.colors.text_secondary } else { theme.colors.text_primary }
                            .gpui(),
                    )
                    .child(if empty { placeholder.to_owned() } else { value.to_owned() }),
            )
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, InfoAction::FocusGroupField(field), cx);
            })),
    )
}

/// The own member label editor: field plus Save,
/// Save standing muted while the draft is unchanged
/// or a save is in flight, the egui gate.
fn member_label_editor<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    let Some(group) = props.group else {
        return div();
    };
    let unchanged = group.member_label_draft.trim() == group.own_label.unwrap_or("");
    let save = if unchanged || group.member_label_pending {
        div().px(px(theme.layout.drawer_inset_x)).pt(px(theme.spacing.s3)).child(
            div()
                .h(px(theme.layout.search_pill))
                .px(px(theme.spacing.s4))
                .rounded_full()
                .bg(theme.colors.bg_search.gpui())
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme.colors.text_faint.gpui())
                .text_size(px(theme.type_scale.body2))
                .child("Save"),
        )
    } else {
        group_button(
            props,
            "info-member-label-save",
            "Save",
            InfoAction::SaveMemberLabel,
            cx,
            on_action,
        )
    };
    div()
        .flex()
        .flex_col()
        .child(group_field(
            props,
            "info-member-label",
            "Your label in this group",
            group.member_label_draft,
            GroupField::MemberLabel,
            cx,
            on_action,
        ))
        .child(save)
}

fn member_row<T: 'static>(
    props: &InfoDockProps<'_>,
    member: &Member<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let index = member.index;
    div()
        .min_h(px(56.0))
        .px(px(theme.layout.drawer_inset_x))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.bg_search.gpui()))
        .child(crate::avatar::element(
            theme,
            member.name,
            crate::avatar::AvatarKind::Person,
            None,
            theme.layout.avatar_header,
        ))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.half))
                .child(div().text_size(px(theme.type_scale.body)).child(member.name.to_string()))
                .when(!member.subtitle.is_empty(), |block| {
                    block.child(
                        div()
                            .text_color(theme.colors.text_secondary.gpui())
                            .text_size(px(theme.type_scale.body2))
                            .child(member.subtitle.to_string()),
                    )
                }),
        )
        .when(member.is_self && member.subtitle.is_empty(), |row_el| {
            // The native member-tag action while no
            // label is set; its tap opens the editor
            // under the list, never the row's open.
            row_el.child(
                div()
                    .id(("info-member-tag", index))
                    .px(px(theme.spacing.s2))
                    .py(px(theme.spacing.half))
                    .rounded(px(theme.radius.tiny))
                    .bg(theme.colors.chip_active.gpui())
                    .text_color(theme.colors.accent.gpui())
                    .text_size(px(theme.type_scale.caption))
                    .cursor_pointer()
                    .child("Add member tag")
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        cx.stop_propagation();
                        on_action(this, InfoAction::OpenMemberLabelEditor, cx);
                    })),
            )
        })
        .when(member.admin, |row_el| {
            row_el.child(
                div()
                    .px(px(theme.spacing.s2))
                    .py(px(theme.spacing.half))
                    .rounded(px(theme.radius.tiny))
                    .bg(theme.colors.chip_active.gpui())
                    .text_color(theme.colors.accent.gpui())
                    .text_size(px(theme.type_scale.caption))
                    .child("Admin"),
            )
        })
        .when(props.group.is_some_and(|group| group.own_admin) && !member.is_self, |row_el| {
            row_el
                .child(member_control(
                    theme,
                    ("info-member-admin", index),
                    Icon::Shield,
                    member.admin,
                    InfoAction::ToggleMemberAdmin(index),
                    cx,
                    on_action,
                ))
                .child(member_control(
                    theme,
                    ("info-member-remove", index),
                    Icon::Delete,
                    false,
                    InfoAction::RemoveMember(index),
                    cx,
                    on_action,
                ))
        })
        .id(("info-member", index))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, InfoAction::OpenMember(index), cx);
        }))
        .into_any_element()
}

// ----------------------------------------------------------------
// Sub-page bodies
// ----------------------------------------------------------------

/// The model photo bytes for gallery tile `index`, when
/// the caller resolved them: index-aligned with the items,
/// and a short or missing slice reads as unresolved.
fn gallery_photo_bytes<'a>(photos: &[Option<&'a [u8]>], index: usize) -> Option<&'a [u8]> {
    photos.get(index).copied().flatten()
}

/// One media tile's content at the fixed grid measure:
/// resolved bytes cover-cropped into the square (loading
/// and failed decode stand on the tile rung, so the grid
/// never shifts), else the vector image mark centred on
/// the tile rung. Bytes no known format claims paint the
/// mark, never a broken image.
fn gallery_tile_content(theme: Theme, photo: Option<&[u8]>) -> AnyElement {
    let size = gallery_tile_size(theme);
    match photo.and_then(crate::avatar::media_source) {
        Some(source) => {
            let loading = theme;
            let fallback = theme;
            img(source)
                .w(px(size))
                .h(px(size))
                .object_fit(ObjectFit::Cover)
                .with_loading(move || {
                    div().size(px(size)).bg(loading.colors.bg_tile.gpui()).into_any_element()
                })
                .with_fallback(move || gallery_tile_placeholder(fallback).into_any_element())
                .into_any_element()
        }
        None => gallery_tile_placeholder(theme).into_any_element(),
    }
}

/// The labelled placeholder a drawer tile stands on until
/// pixels resolve.
fn gallery_tile_placeholder(theme: Theme) -> Div {
    div()
        .size(px(gallery_tile_size(theme)))
        .bg(theme.colors.bg_tile.gpui())
        .flex()
        .items_center()
        .justify_center()
        .child(icons::element_resting(Icon::Image, icons::SIZE_LARGE, theme.colors.text_faint))
}

/// Gallery: tab chips over a media grid or a links/docs
/// list. Items come from the caller; an unloaded tab shows
/// the native empty state, never placeholder tiles.
fn media_body<T: 'static>(
    props: &InfoDockProps<'_>,
    tab: MediaTab,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    let chips: Vec<AnyElement> = MediaTab::ALL
        .into_iter()
        .map(|candidate| {
            let active = candidate == tab;
            div()
                .id(match candidate {
                    MediaTab::Media => "info-tab-media",
                    MediaTab::Links => "info-tab-links",
                    MediaTab::Docs => "info-tab-docs",
                })
                .px(px(theme.spacing.s3))
                .py(px(theme.spacing.s1_5))
                .rounded_full()
                .bg(if active { theme.colors.chip_active } else { theme.colors.bg_search }.gpui())
                .text_color(
                    if active { theme.colors.accent } else { theme.colors.text_secondary }.gpui(),
                )
                .text_size(px(theme.type_scale.body2))
                .cursor_pointer()
                .child(format!("{} {}", candidate.label(), props.counts.of(candidate)))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, InfoAction::OpenSubpage(InfoSubpage::Media(candidate)), cx);
                }))
                .into_any_element()
        })
        .collect();
    let mut body = div().flex().flex_col().child(
        div()
            .flex()
            .gap(px(theme.spacing.s2))
            .px(px(theme.layout.drawer_inset_x))
            .py(px(theme.spacing.s3))
            .children(chips),
    );
    if props.gallery_items.is_empty() {
        let (title, caption) = tab.empty();
        return body.child(empty_state(theme, title, caption));
    }
    match tab {
        MediaTab::Media => {
            // Three tiles per row, the native gallery grid.
            for (row_index, chunk) in props.gallery_items.chunks(3).enumerate() {
                let tiles: Vec<AnyElement> = chunk
                    .iter()
                    .enumerate()
                    .map(|(offset, item)| {
                        let index = row_index * 3 + offset;
                        // A grid thumbnail cell: square, fixed
                        // measure, no caption text inside.
                        // Resolved model bytes paint
                        // cover-cropped into the cell; until
                        // they resolve the cell is the honest
                        // tile rung with the vector image
                        // mark. The caption rides only in the
                        // accessible label either way.
                        div()
                            .id(("info-gallery-tile", index))
                            .size(px(gallery_tile_size(theme)))
                            .flex_none()
                            .rounded(px(theme.radius.micro))
                            .overflow_hidden()
                            .bg(theme.colors.bg_tile.gpui())
                            .cursor_pointer()
                            .role(gpui::Role::Button)
                            .aria_label(if item.title.is_empty() {
                                "Photo".to_string()
                            } else {
                                item.title.to_string()
                            })
                            .child(gallery_tile_content(
                                theme,
                                gallery_photo_bytes(props.gallery_photos, index),
                            ))
                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                on_action(this, InfoAction::OpenGalleryItem(index), cx);
                            }))
                            .into_any_element()
                    })
                    .collect();
                body = body.child(
                    div()
                        .flex()
                        .gap(px(theme.spacing.s1))
                        .px(px(theme.layout.drawer_inset_x))
                        .pb(px(theme.spacing.s1))
                        .children(tiles),
                );
            }
            body
        }
        MediaTab::Links | MediaTab::Docs => {
            for (index, item) in props.gallery_items.iter().enumerate() {
                let mut spec = RowSpec::action(
                    "info-gallery-row",
                    if tab == MediaTab::Links { Icon::Link } else { Icon::Document },
                    item.title.to_string(),
                    InfoAction::OpenGalleryItem(index),
                );
                spec.id_index = Some(index);
                if !item.subtitle.is_empty() {
                    spec.subtitle = Some(item.subtitle.to_string());
                }
                body = body.child(row(props, spec, cx, on_action));
            }
            body
        }
    }
}

/// Starred entries of this chat only, newest first.
fn starred_body<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    if props.starred.is_empty() {
        return div().flex().flex_col().child(empty_state(
            theme,
            "No starred messages",
            "Starred messages in this chat will appear here.",
        ));
    }
    let mut body = div().flex().flex_col().pt(px(theme.spacing.s2));
    for (index, entry) in props.starred.iter().enumerate() {
        if index > 0 {
            body = body.child(separator(theme));
        }
        body = body.child(
            div()
                .id(("info-starred-entry", index))
                .min_h(px(58.0))
                .px(px(theme.layout.drawer_inset_x))
                .py(px(theme.spacing.s2))
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(theme.spacing.half))
                .cursor_pointer()
                .hover(|style| style.bg(theme.colors.bg_search.gpui()))
                .child(
                    div()
                        .text_color(theme.colors.text_secondary.gpui())
                        .text_size(px(theme.type_scale.caption))
                        .child(format!("{}  \u{b7}  {}", entry.sender, entry.meta)),
                )
                .child(div().text_size(px(theme.type_scale.body2)).child(entry.snippet.to_string()))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, InfoAction::OpenStarred(index), cx);
                })),
        );
    }
    body
}

/// Notification settings page: the mute toggle, the group
/// placement. Contacts carry the same toggle on the root.
fn notifications_body<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    div().flex().flex_col().pt(px(props.theme.spacing.s2)).child(row(
        props,
        RowSpec::toggle(
            "info-mute",
            Icon::BellOff,
            "Mute notifications",
            props.chat.muted,
            InfoAction::ToggleMute,
        ),
        cx,
        on_action,
    ))
}

/// Disappearing picker: native heading and body prose, then
/// the four radio durations.
fn disappearing_body<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    let mut body = div()
        .flex()
        .flex_col()
        .child(section_label(theme, "Make messages in this chat disappear"))
        .child(prose(
            theme,
            "For more privacy and storage, new messages will disappear from this chat \
             after the duration you choose, unless they are kept. You can change this \
             setting at any time.",
        ))
        .child(div().h(px(theme.spacing.s3)));
    for (index, duration) in Disappearing::ALL.into_iter().enumerate() {
        let selected = duration == props.disappearing;
        body = body.child(
            div()
                .id(("info-disappearing-option", index))
                .min_h(px(ROW_H))
                .px(px(theme.layout.drawer_inset_x))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .cursor_pointer()
                .hover(|style| style.bg(theme.colors.bg_search.gpui()))
                .child(radio(theme, selected))
                .child(div().text_size(px(theme.type_scale.body)).child(duration.label()))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, InfoAction::SetDisappearing(duration), cx);
                })),
        );
    }
    body
}

/// Encryption page: what end-to-end means here, and the
/// security code when the session actually has one.
fn encryption_body(props: &InfoDockProps<'_>) -> Div {
    let theme = props.theme;
    let mut body = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s3))
        .px(px(theme.layout.drawer_inset_x))
        .pt(px(theme.spacing.s6))
        .child(
            div()
                .size(px(72.0))
                .rounded_full()
                .bg(theme.colors.chip_active.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(Icon::Key, icons::SIZE_DISPLAY, theme.colors.accent)),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.heading))
                .child("Messages are end-to-end encrypted"),
        );
    body = match props.security_code {
        Some(code) => body
            .child(prose(
                theme,
                "Scan the code or compare the numbers with the other person to verify \
                 that this chat is end-to-end encrypted.",
            ))
            .child(
                div()
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s3))
                    .rounded(px(theme.radius.small))
                    .bg(theme.colors.bg_search.gpui())
                    .text_size(px(theme.type_scale.body))
                    .child(code.to_string()),
            ),
        None => body.child(prose(
            theme,
            "The security code for this chat is not available yet. It will appear \
             here once the session provides it.",
        )),
    };
    body
}

/// Chat lock page: explanation, then the switch row.
fn chat_lock_body<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    div()
        .flex()
        .flex_col()
        .child(div().h(px(theme.spacing.s3)))
        .child(prose(
            theme,
            "Lock this chat to keep it behind your app lock. Locked chats stay \
             hidden from the chat list until you unlock them.",
        ))
        .child(div().h(px(theme.spacing.s3)))
        .child(row(
            props,
            RowSpec::toggle(
                "info-chat-lock-toggle",
                Icon::Lock,
                "Chat lock",
                props.locked,
                InfoAction::ToggleChatLock,
            ),
            cx,
            on_action,
        ))
}

/// One per-member trailing control (make/remove admin,
/// remove): a small disc that stops its tap reaching
/// the row's open action.
fn member_control<T: 'static>(
    theme: Theme,
    id: (&'static str, usize),
    icon: Icon,
    active: bool,
    action: InfoAction,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> AnyElement {
    div()
        .id(id)
        .size(px(theme.layout.hit_target_min))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.bg_search.gpui()))
        .child(icons::element_resting(
            icon,
            icons::SIZE_ROW,
            if active { theme.colors.accent } else { theme.colors.text_secondary },
        ))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            cx.stop_propagation();
            on_action(this, action.clone(), cx);
        }))
        .into_any_element()
}

/// A labeled painted field on the group settings page:
/// caption, then the value or placeholder in the search
/// rung; a tap asks the caller for focus, the
/// communities field anatomy.
fn group_field<T: 'static>(
    props: &InfoDockProps<'_>,
    id: &'static str,
    label: &'static str,
    value: &str,
    field: GroupField,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    let focused = props.group.is_some_and(|group| group.focused_field == Some(field));
    let empty = value.is_empty();
    div()
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s1_5))
        .px(px(theme.layout.drawer_inset_x))
        .pt(px(theme.spacing.s3))
        .child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(theme.colors.text_secondary.gpui())
                .child(label),
        )
        .child(
            div()
                .id(id)
                .min_h(px(theme.layout.search_pill))
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s2_5))
                .flex()
                .items_center()
                .rounded(px(theme.radius.small))
                .bg(theme.colors.bg_search.gpui())
                .border_1()
                .border_color(
                    if focused { theme.colors.accent } else { theme.colors.bg_search }.gpui(),
                )
                .cursor_pointer()
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .text_size(px(theme.type_scale.body2))
                        .text_color(
                            if empty {
                                theme.colors.text_secondary
                            } else {
                                theme.colors.text_primary
                            }
                            .gpui(),
                        )
                        .child(if empty { label.to_owned() } else { value.to_owned() }),
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, InfoAction::FocusGroupField(field), cx);
                })),
        )
}

/// A secondary button row on the group pages.
fn group_button<T: 'static>(
    props: &InfoDockProps<'_>,
    id: &'static str,
    label: &'static str,
    action: InfoAction,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    div().px(px(theme.layout.drawer_inset_x)).pt(px(theme.spacing.s3)).child(
        div()
            .id(id)
            .h(px(theme.layout.search_pill))
            .px(px(theme.spacing.s4))
            .rounded_full()
            .bg(theme.colors.bg_search.gpui())
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|style| style.bg(theme.colors.bg_tile.gpui()))
            .text_size(px(theme.type_scale.body2))
            .child(label)
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, action.clone(), cx);
            })),
    )
}

/// One Everyone / Only admins radio pair under its
/// title, the egui permission anatomy. An unreported
/// standing selects neither.
fn admins_only_radios<T: 'static>(
    props: &InfoDockProps<'_>,
    id: &'static str,
    title: &'static str,
    current: Option<bool>,
    action: fn(bool) -> InfoAction,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    let mut block = div().flex().flex_col().child(section_label(theme, title));
    for (index, (label, admins_only)) in
        [("Everyone", false), ("Only admins", true)].into_iter().enumerate()
    {
        let selected = current == Some(admins_only);
        block = block.child(
            div()
                .id((id, index))
                .min_h(px(ROW_H))
                .px(px(theme.layout.drawer_inset_x))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .cursor_pointer()
                .hover(|style| style.bg(theme.colors.bg_search.gpui()))
                .child(radio(theme, selected))
                .child(div().text_size(px(theme.type_scale.body)).child(label))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, action(admins_only), cx);
                })),
        );
    }
    block
}

/// Group settings page, the egui card order: photo,
/// name and description, add participant, invite link,
/// approval, mode radios, and the admin-only
/// permission choices.
fn group_settings_body<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    let Some(group) = props.group else {
        return empty_state(theme, "Group settings will appear here", "");
    };
    let permissions = group.permissions;
    let mut body =
        div().flex().flex_col().child(section_label(theme, "Photo")).child(group_button(
            props,
            "info-group-change-photo",
            "Change photo",
            InfoAction::ChangeGroupPhoto,
            cx,
            on_action,
        ));
    if group.has_photo {
        body = body.child(group_button(
            props,
            "info-group-remove-photo",
            "Remove photo",
            InfoAction::RemoveGroupPhoto,
            cx,
            on_action,
        ));
    }
    body = body
        .child(group_field(
            props,
            "info-group-subject",
            "Name",
            group.subject,
            GroupField::Subject,
            cx,
            on_action,
        ))
        .child(group_field(
            props,
            "info-group-description",
            "Description",
            group.description_draft,
            GroupField::Description,
            cx,
            on_action,
        ))
        .child(prose(theme, "Leave the description empty to keep the current one."))
        .child(group_button(
            props,
            "info-group-save",
            "Save group info",
            InfoAction::SaveGroupInfo,
            cx,
            on_action,
        ))
        .child(separator(theme))
        .child(row(
            props,
            RowSpec::nav(
                "info-group-add",
                Icon::PersonAdd,
                "Add participant",
                InfoSubpage::AddParticipants,
            ),
            cx,
            on_action,
        ))
        // Share recent messages arms the add above;
        // the records ride the add command itself.
        .child(row(
            props,
            RowSpec::toggle(
                "info-group-share-history",
                Icon::History,
                "Share recent messages",
                group.share_history,
                InfoAction::ToggleShareHistory,
            ),
            cx,
            on_action,
        ))
        .child(prose(
            theme,
            "New members receive up to 100 recent text messages from this device when they are added.",
        ))
        .when(group.history_retry, |body| {
            body.child(prose(theme, "Sharing the recent messages failed.")).child(group_button(
                props,
                "info-group-history-retry",
                "Retry sharing",
                InfoAction::RetryHistoryShare,
                cx,
                on_action,
            ))
        })
        .child(row(
            props,
            RowSpec::nav(
                "info-group-invite-row",
                Icon::Link,
                "Invite link",
                InfoSubpage::GroupInvite,
            ),
            cx,
            on_action,
        ))
        .child(separator(theme))
        .child(row(
            props,
            RowSpec::toggle(
                "info-group-approval",
                Icon::PersonAdd,
                "Approve new members",
                permissions.approval.unwrap_or(false),
                InfoAction::ToggleApproval,
            ),
            cx,
            on_action,
        ))
        .child(admins_only_radios(
            props,
            "info-group-announce",
            "Who can send messages",
            permissions.announce,
            InfoAction::SetAnnounce,
            cx,
            on_action,
        ))
        .child(admins_only_radios(
            props,
            "info-group-locked",
            "Who can edit group info",
            permissions.locked,
            InfoAction::SetLocked,
            cx,
            on_action,
        ));
    // Permission choices stand for admins only, the egui
    // gate; a non-admin is never offered a choice the
    // server would reject.
    if group.own_admin {
        body = body
            .child(admins_only_radios(
                props,
                "info-group-add-mode",
                "Who can add members",
                permissions.member_add_admins_only,
                |admins_only| {
                    InfoAction::SetGroupPermission(
                        GroupPermission::MemberAddAdminsOnly,
                        admins_only,
                    )
                },
                cx,
                on_action,
            ))
            .child(admins_only_radios(
                props,
                "info-group-link-mode",
                "Who can share the invite link",
                permissions.member_link_admins_only,
                |admins_only| {
                    InfoAction::SetGroupPermission(
                        GroupPermission::MemberLinkAdminsOnly,
                        admins_only,
                    )
                },
                cx,
                on_action,
            ));
        for (id, label, value, permission) in [
            (
                "info-group-no-forwarded",
                "Block frequently forwarded messages",
                permissions.no_frequently_forwarded,
                GroupPermission::NoFrequentlyForwarded,
            ),
            (
                "info-group-admin-reports",
                "Send for admin review",
                permissions.allow_admin_reports,
                GroupPermission::AllowAdminReports,
            ),
            (
                "info-group-limit-sharing",
                "Limit sharing outside this group",
                permissions.limit_sharing,
                GroupPermission::LimitSharing,
            ),
        ] {
            body = body.child(row(
                props,
                RowSpec::toggle(
                    id,
                    Icon::Shield,
                    label,
                    value.unwrap_or(false),
                    InfoAction::SetGroupPermission(permission, !value.unwrap_or(false)),
                ),
                cx,
                on_action,
            ));
        }
    }
    // Your label in this group closes the card, the
    // egui order; saving an empty field clears it.
    body.child(separator(theme)).child(member_label_editor(props, cx, on_action))
}

/// Invite link page: the link as a QR code and as
/// text with copy and reset, or the Show link fetch
/// while none stands, the egui page whole. The QR
/// encodes locally from the fetched link through the
/// connect encoder; a link that cannot encode paints
/// its text alone, never a broken code.
fn group_invite_body<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    let link = props.group.and_then(|group| group.invite_link);
    match link {
        Some(link) => {
            let mut body = div().flex().flex_col().child(section_label(theme, "Invite link"));
            if let Some(matrix) = crate::connect::qr_matrix_for_payload(link) {
                body = body
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .py(px(theme.spacing.s3))
                            .child(invite_qr(theme, &matrix)),
                    )
                    .child(div().h(px(theme.spacing.s2)));
            }
            body.child(prose(theme, link))
                .child(group_button(
                    props,
                    "info-group-copy-link",
                    "Copy link",
                    InfoAction::CopyInviteLink,
                    cx,
                    on_action,
                ))
                .child(group_button(
                    props,
                    "info-group-reset-link",
                    "Reset link",
                    InfoAction::ResetInviteLink,
                    cx,
                    on_action,
                ))
                .child(div().h(px(theme.spacing.s3)))
                .child(prose(
                    theme,
                    "Anyone with this link can join this group. Reset the link to stop the \
                     old one from working.",
                ))
        }
        None => {
            div().flex().flex_col().child(section_label(theme, "Invite link")).child(group_button(
                props,
                "info-group-show-link",
                "Show link",
                InfoAction::FetchInviteLink,
                cx,
                on_action,
            ))
        }
    }
}

/// The invite QR at the egui 208 pt measure: white
/// ground in both schemes, the four-module quiet
/// zone, runs merged per row, and the centre disc
/// the native code carries.
fn invite_qr(theme: Theme, matrix: &crate::connect::QrMatrix) -> Div {
    const SIDE: f32 = 208.0;
    let modules = matrix.width + 8;
    let cell = SIDE / modules as f32;
    let ink = crate::theme::Color::opaque(0x19_3234);
    let mut rows = div().flex().flex_col().size(px(SIDE)).pt(px(cell * 4.0));
    for row in 0..matrix.width {
        let mut line = div().flex().h(px(cell)).w(px(SIDE)).pl(px(cell * 4.0));
        let mut cursor = 0usize;
        for (start, length) in matrix.row_runs(row) {
            if start > cursor {
                line = line.child(div().w(px(cell * (start - cursor) as f32)).h(px(cell)));
            }
            line = line.child(div().w(px(cell * length as f32)).h(px(cell)).bg(ink.gpui()));
            cursor = start + length;
        }
        rows = rows.child(line);
    }
    div()
        .size(px(SIDE))
        .relative()
        .overflow_hidden()
        .rounded(px(theme.radius.small))
        .bg(crate::theme::Color::opaque(0xffffff).gpui())
        .child(rows)
        .child(
            div()
                .absolute()
                .left(px(SIDE / 2.0 - 22.0))
                .top(px(SIDE / 2.0 - 22.0))
                .size(px(44.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(crate::theme::Color::opaque(0xffffff).gpui())
                .child(icons::element_resting(
                    Icon::ChatLines,
                    icons::SIZE_MENU,
                    theme.colors.accent,
                )),
        )
}

/// Member requests page: the Review fetch, then each
/// pending request with its Approve and Reject, the
/// egui page. An unasked page paints the fetch alone,
/// never an empty queue it has not loaded.
fn group_requests_body<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    let mut body =
        div().flex().flex_col().child(section_label(theme, "Member requests")).child(group_button(
            props,
            "info-group-review-requests",
            "Review",
            InfoAction::FetchJoinRequests,
            cx,
            on_action,
        ));
    if let Some(requests) = props.group.and_then(|group| group.join_requests) {
        if requests.is_empty() {
            body = body.child(empty_state(theme, "No pending requests.", ""));
        }
        for (index, request) in requests.iter().enumerate() {
            body = body.child(
                div()
                    .min_h(px(56.0))
                    .px(px(theme.layout.drawer_inset_x))
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s3))
                    .child(crate::avatar::element(
                        theme,
                        request.name,
                        crate::avatar::AvatarKind::Person,
                        None,
                        theme.layout.avatar_header,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .text_size(px(theme.type_scale.body))
                            .child(request.name.to_string()),
                    )
                    .child(request_button(
                        theme,
                        ("info-request-approve", index),
                        "Approve",
                        true,
                        InfoAction::ReviewJoinRequest(index, true),
                        cx,
                        on_action,
                    ))
                    .child(request_button(
                        theme,
                        ("info-request-reject", index),
                        "Reject",
                        false,
                        InfoAction::ReviewJoinRequest(index, false),
                        cx,
                        on_action,
                    )),
            );
        }
    }
    body
}

/// One request review button: Approve filled accent,
/// Reject on the search rung, the egui pair.
fn request_button<T: 'static>(
    theme: Theme,
    id: (&'static str, usize),
    label: &'static str,
    primary: bool,
    action: InfoAction,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> AnyElement {
    div()
        .id(id)
        .px(px(theme.spacing.s3))
        .py(px(theme.spacing.s1_5))
        .rounded_full()
        .bg(if primary { theme.colors.accent } else { theme.colors.bg_search }.gpui())
        .text_color(if primary { theme.colors.on_accent } else { theme.colors.text_primary }.gpui())
        .text_size(px(theme.type_scale.body2))
        .cursor_pointer()
        .child(label)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }))
        .into_any_element()
}

/// Reported messages page, admins only: the failure
/// line with its retry, the empty state, or each
/// report's archived snippet and by-line, the egui
/// card. An unloaded page paints its loading line.
fn group_reported_body<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    let group = props.group;
    let mut body = div().flex().flex_col().child(section_label(theme, "Reported messages"));
    if let Some(message) = group.and_then(|group| group.reported_error) {
        return body.child(prose(theme, message)).child(group_button(
            props,
            "info-group-reported-retry",
            "Retry",
            InfoAction::RetryReported,
            cx,
            on_action,
        ));
    }
    match group.and_then(|group| group.reported) {
        None => body.child(prose(theme, "Loading reported messages")),
        Some([]) => {
            body.child(empty_state(theme, "No messages have been reported in this group.", ""))
        }
        Some(rows) => {
            for row in rows {
                body = match row.snippet {
                    Some((sender, text)) => body.child(prose(theme, &format!("{sender}: {text}"))),
                    None => {
                        body.child(prose(theme, "A reported message that is not on this device."))
                    }
                };
                if !row.reporters.is_empty() {
                    body = body
                        .child(prose(theme, &format!("Reported by {}", row.reporters)))
                        .child(div().h(px(theme.spacing.s2)));
                }
            }
            body
        }
    }
}

/// Add participant page: roster contacts who are not
/// members yet; a tap adds that contact.
fn add_participants_body<T: 'static>(
    props: &InfoDockProps<'_>,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> Div {
    let theme = props.theme;
    let candidates = props.group.map_or(&[][..], |group| group.add_candidates);
    let mut body = div().flex().flex_col().child(section_label(theme, "Add participant"));
    if candidates.is_empty() {
        body = body.child(empty_state(theme, "No contacts to add", ""));
    }
    for (index, candidate) in candidates.iter().enumerate() {
        body = body.child(
            div()
                .id(("info-add-candidate", index))
                .min_h(px(56.0))
                .px(px(theme.layout.drawer_inset_x))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .cursor_pointer()
                .hover(|style| style.bg(theme.colors.bg_search.gpui()))
                .child(crate::avatar::element(
                    theme,
                    candidate.name,
                    crate::avatar::AvatarKind::Person,
                    None,
                    theme.layout.avatar_header,
                ))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(theme.type_scale.body))
                        .child(candidate.name.to_string()),
                )
                .child(icons::element_resting(
                    Icon::PersonAdd,
                    icons::SIZE_MENU,
                    theme.colors.accent,
                ))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, InfoAction::AddParticipant(index), cx);
                })),
        );
    }
    body
}

// ----------------------------------------------------------------
// Row primitives
// ----------------------------------------------------------------

/// What stands at a row's trailing edge.
enum Trailing {
    /// Nothing.
    None,
    /// Drill chevron.
    Chevron,
    /// Value text, then chevron.
    ValueChevron(String),
    /// Switch in this state.
    Toggle(bool),
}

/// One dock row's content. Build through the named
/// constructors so call sites read as the native anatomy.
struct RowSpec {
    id: &'static str,
    /// Suffix for repeated rows (gallery list), keeping ids
    /// unique without leaking a string per row.
    id_index: Option<usize>,
    icon: Icon,
    label: String,
    subtitle: Option<String>,
    trailing: Trailing,
    danger: bool,
    action: InfoAction,
}

impl RowSpec {
    fn action(id: &'static str, icon: Icon, label: impl Into<String>, action: InfoAction) -> Self {
        Self {
            id,
            id_index: None,
            icon,
            label: label.into(),
            subtitle: None,
            trailing: Trailing::None,
            danger: false,
            action,
        }
    }

    fn nav(id: &'static str, icon: Icon, label: impl Into<String>, page: InfoSubpage) -> Self {
        Self {
            trailing: Trailing::Chevron,
            ..Self::action(id, icon, label, InfoAction::OpenSubpage(page))
        }
    }

    fn toggle(
        id: &'static str,
        icon: Icon,
        label: impl Into<String>,
        on: bool,
        action: InfoAction,
    ) -> Self {
        Self { trailing: Trailing::Toggle(on), ..Self::action(id, icon, label, action) }
    }

    fn danger(id: &'static str, icon: Icon, label: impl Into<String>, action: InfoAction) -> Self {
        Self { danger: true, ..Self::action(id, icon, label, action) }
    }
}

/// One 42 pt row on the dock grid: icon axis at the inset,
/// label on the 38 pt line, subtitle under the label, hover
/// wash stepping from the panel fill the row rests on.
fn row<T: 'static>(
    props: &InfoDockProps<'_>,
    spec: RowSpec,
    cx: &mut Context<T>,
    on_action: InfoHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let ink = if spec.danger { theme.colors.danger } else { theme.colors.text_primary };
    let icon_ink = if spec.danger { theme.colors.danger } else { theme.colors.text_secondary };
    let action = spec.action;
    let mut el = div()
        .min_h(px(ROW_H))
        .px(px(theme.layout.drawer_inset_x))
        .py(px(theme.spacing.s1_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s4))
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.bg_search.gpui()))
        .child(div().w(px(22.0)).flex().justify_center().child(icons::element_resting(
            spec.icon,
            icons::SIZE_MENU,
            icon_ink,
        )))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.half))
                .child(
                    div()
                        .text_color(ink.gpui())
                        .text_size(px(theme.type_scale.body))
                        .child(spec.label),
                )
                .when_some(spec.subtitle, |block, subtitle| {
                    block.child(
                        div()
                            .text_color(theme.colors.text_secondary.gpui())
                            .text_size(px(theme.type_scale.body2))
                            .child(subtitle),
                    )
                }),
        );
    el = match spec.trailing {
        Trailing::None => el,
        Trailing::Chevron => el.child(chevron(theme)),
        Trailing::ValueChevron(value) => el
            .child(
                div()
                    .text_color(theme.colors.text_secondary.gpui())
                    .text_size(px(theme.type_scale.body2))
                    .child(value),
            )
            .child(chevron(theme)),
        Trailing::Toggle(on) => el.child(switch(theme, on)),
    };
    // Ids must be unique per element; repeated rows carry an
    // index suffix, singletons their stable name.
    match spec.id_index {
        Some(index) => el
            .id((spec.id, index))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, action.clone(), cx);
            }))
            .into_any_element(),
        None => el
            .id(spec.id)
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, action.clone(), cx);
            }))
            .into_any_element(),
    }
}

fn chevron(theme: Theme) -> Div {
    div().child(icons::element_resting(
        Icon::ChevronRight,
        icons::SIZE_ROW,
        theme.colors.text_faint,
    ))
}

/// The native switch: accent track when on, search-rung
/// track when off, panel knob riding the active end.
fn switch(theme: Theme, on: bool) -> Div {
    div()
        .w(px(40.0))
        .h(px(22.0))
        .rounded_full()
        .px(px(theme.spacing.half))
        .flex()
        .items_center()
        .when(on, |track| track.justify_end())
        .bg(if on { theme.colors.accent } else { theme.colors.bg_search }.gpui())
        .child(
            div().size(px(18.0)).rounded_full().bg(if on {
                theme.colors.on_accent
            } else {
                theme.colors.text_secondary
            }
            .gpui()),
        )
}

/// Radio ring for the disappearing picker, accent-filled
/// with a panel dot when selected.
fn radio(theme: Theme, selected: bool) -> Div {
    div()
        .size(px(20.0))
        .rounded_full()
        .border_1()
        .border_color(if selected { theme.colors.accent } else { theme.colors.text_faint }.gpui())
        .bg(if selected { theme.colors.accent } else { theme.colors.bg_panel }.gpui())
        .flex()
        .items_center()
        .justify_center()
        .when(selected, |ring| {
            ring.child(div().size(px(8.0)).rounded_full().bg(theme.colors.on_accent.gpui()))
        })
}

/// Accent section label, the settings-page voice.
fn section_label(theme: Theme, label: &str) -> Div {
    div()
        .px(px(theme.layout.drawer_inset_x))
        .pt(px(theme.spacing.s4))
        .pb(px(theme.spacing.s2))
        .text_color(theme.colors.accent.gpui())
        .text_size(px(theme.type_scale.body2))
        .child(label.to_string())
}

/// Body prose at the drawer inset, secondary ink.
fn prose(theme: Theme, text: &str) -> Div {
    div()
        .px(px(theme.layout.drawer_inset_x))
        .text_color(theme.colors.text_secondary.gpui())
        .text_size(px(theme.type_scale.body2))
        .child(text.to_string())
}

/// Hairline inset to the label line, so it runs under the
/// row text and never at full border contrast.
fn separator(theme: Theme) -> Div {
    div()
        .pl(px(theme.layout.drawer_inset_x + 38.0))
        .py(px(theme.spacing.s2))
        .child(div().h(px(1.0)).w_full().bg(theme.colors.border.gpui()))
}

/// Centred empty state: title, then caption when present.
fn empty_state(theme: Theme, title: &str, caption: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s1))
        .px(px(theme.layout.drawer_inset_x))
        .py(px(theme.spacing.s6))
        .child(
            div()
                .text_color(theme.colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.body))
                .child(title.to_string()),
        )
        .when(!caption.is_empty(), |block| {
            block.child(
                div()
                    .text_color(theme.colors.text_faint.gpui())
                    .text_size(px(theme.type_scale.body2))
                    .child(caption.to_string()),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_title_follows_kind_and_subpages_drill_home() {
        assert_eq!(InfoSubpage::Root.title(ChatKind::Direct), "Contact info");
        assert_eq!(InfoSubpage::Root.title(ChatKind::Group), "Group info");
        assert_eq!(InfoSubpage::Root.parent(), None);
        assert_eq!(InfoSubpage::GroupSettings.title(ChatKind::Group), "Group settings");
        assert_eq!(InfoSubpage::GroupInvite.title(ChatKind::Group), "Invite link");
        assert_eq!(InfoSubpage::AddParticipants.title(ChatKind::Group), "Add participant");
        assert_eq!(InfoSubpage::GroupRequests.title(ChatKind::Group), "Member requests");
        assert_eq!(InfoSubpage::GroupReported.title(ChatKind::Group), "Reported messages");
        for page in [
            InfoSubpage::Media(MediaTab::Links),
            InfoSubpage::Starred,
            InfoSubpage::Notifications,
            InfoSubpage::Disappearing,
            InfoSubpage::Encryption,
            InfoSubpage::ChatLock,
            InfoSubpage::GroupSettings,
            InfoSubpage::GroupInvite,
            InfoSubpage::AddParticipants,
            InfoSubpage::GroupRequests,
            InfoSubpage::GroupReported,
        ] {
            assert_eq!(page.parent(), Some(InfoSubpage::Root));
        }
    }

    #[test]
    fn danger_tail_is_delete_for_contacts_and_exit_for_groups() {
        assert_eq!(trailing_danger(ChatKind::Direct), InfoAction::DeleteChat);
        assert_eq!(trailing_danger(ChatKind::Group), InfoAction::ExitGroup);
    }

    #[test]
    fn counts_come_from_the_same_messages_as_the_gallery() {
        let model = crate::model::DemoModel::demo();
        let chat = model
            .chats()
            .iter()
            .find(|chat| {
                model.messages_for(chat.id).iter().any(|message| message.kind == MessageKind::Image)
            })
            .expect("demo model carries a photo chat");
        let messages = model.messages_for(chat.id);
        let counts = MediaCounts::from_messages(messages.iter().copied());
        let media = messages
            .iter()
            .filter(|message| matches!(message.kind, MessageKind::Image | MessageKind::Video))
            .count();
        assert_eq!(counts.media, media);
        assert!(counts.total() >= 1, "root count matches the media sub-page");
    }

    #[test]
    fn counts_total_and_tab_views_agree() {
        let counts = MediaCounts { media: 3, links: 2, docs: 1 };
        assert_eq!(counts.total(), 6);
        assert_eq!(counts.of(MediaTab::Media), 3);
        assert_eq!(counts.of(MediaTab::Links), 2);
        assert_eq!(counts.of(MediaTab::Docs), 1);
    }

    #[test]
    fn gallery_tiles_are_fixed_grid_cells() {
        // 408 drawer, 16 insets, 4 gaps: three square cells
        // fill the row exactly, and one cell alone keeps the
        // same measure instead of stretching full width.
        let tile = gallery_tile_size(Theme::dark());
        assert!((tile - 122.666_67).abs() < 0.01);
        assert!((3.0 * tile + 2.0 * 4.0 + 2.0 * 16.0 - WIDTH).abs() < 0.01);
        assert_eq!(tile, gallery_tile_size(Theme::light()));
    }

    #[test]
    fn gallery_photo_bytes_are_index_aligned_and_optional() {
        let png = crate::model::DEMO_PHOTO_PNG;
        let photos: [Option<&[u8]>; 2] = [Some(png), None];
        // Tile 0 paints the resolved bytes; the sniffer
        // claims them, so the tile is pixels, not the mark.
        let resolved = gallery_photo_bytes(&photos, 0).expect("tile 0 resolved");
        assert!(crate::avatar::photo_source(resolved).is_some());
        // An unresolved entry and an index past a short
        // slice both read as the placeholder tile.
        assert!(gallery_photo_bytes(&photos, 1).is_none());
        assert!(gallery_photo_bytes(&photos, 7).is_none());
        assert!(gallery_photo_bytes(&[], 0).is_none());
    }

    #[test]
    fn gallery_slice_and_photos_stay_aligned_with_the_counts() {
        let model = crate::model::DemoModel::demo();
        let messages = model.messages_for(crate::model::ChatId(1));
        let counts = MediaCounts::from_messages(messages.iter().copied());
        for tab in MediaTab::ALL {
            let slice = gallery_messages(&messages, tab);
            assert_eq!(slice.len(), counts.of(tab), "{tab:?} slice matches its count");
            assert_eq!(gallery_photos(&slice).len(), slice.len());
        }
        // The demo photo's labelled model bytes are the
        // media tile's bytes, the same field the
        // conversation tile paints.
        let slice = gallery_messages(&messages, MediaTab::Media);
        assert_eq!(
            gallery_photos(&slice),
            vec![Some(crate::model::DEMO_PHOTO_PNG), Some(crate::model::DEMO_PHOTO_PNG)]
        );
        // View-once never hands bytes to a drawer tile,
        // even with bytes on the message by mistake.
        let mut once = slice[0].clone();
        once.view_once = true;
        assert_eq!(gallery_photos(&[&once]), vec![None]);
    }

    #[test]
    fn disappearing_labels_are_the_native_set() {
        let labels: Vec<&str> = Disappearing::ALL.iter().map(|d| d.label()).collect();
        assert_eq!(labels, ["Off", "24 hours", "7 days", "90 days"]);
        assert_eq!(Disappearing::default(), Disappearing::Off);
    }
}

//! Communities surfaces for the GPUI rewrite, sliced in the
//! WhatsApp native anatomy the settled egui shell already
//! carries (`crates/app/src/panels/communities.rs` for the
//! overview and the community home,
//! `community_create.rs` for the create page,
//! `crates/app/src/rich_ui/group_join.rs` for joining by
//! link, and `crates/app/src/profile/community.rs` for the
//! community info anatomy): the 440pt Communities panel
//! (title, the outline plus while any community stands, the
//! accent New community row, then each community as a
//! header row over its announcement row and its first two
//! group rows indented on a connector hairline, truncated
//! under a See all link), the community home (back, the
//! rounded-square tile, name, the "Community, N groups"
//! line, the description with its Read more toggle, Groups
//! you're in opening with the announcement group, archived
//! groups behind See archive, the member list, Groups you
//! can join, and for admins the invite link, group
//! management and the deactivate action, with the Add
//! group bar pinned under the page), the New community
//! page (photo step, name, description, the two native
//! notes, Cancel and Create community), and the Join
//! group dialog (one invite link field, the two-step
//! preview-then-join primary button, the preview card).
//!
//! Discipline, following `calls`, `media`, `business` and
//! `settings_deep`: pure state the caller entity owns
//! ([`CommunitiesState`]), caller-resolved data in
//! [`CommunitiesProps`], stateless render helpers that
//! build a fresh element tree each frame, and one
//! [`CommunitiesAction`] per tap through a plain function
//! pointer wired with `Context::listener`.
//! [`CommunitiesState::apply`] settles what this module
//! can settle itself (navigation, the description and
//! archive expanders, the Add group section and link
//! picker, menus and confirmation sheets, the create and
//! join guards) and returns `false` for what only the
//! caller can run (opening a chat, joining a group,
//! creating, linking, unlinking, member operations,
//! invite fetch, copy and reset, deactivation, leaving,
//! the examples help page, photo picking), so no tap is
//! silently swallowed. A guarded submit (create with no
//! name, join with no link, a second press while a
//! preview, join or create is already in flight) returns
//! `true` when the guard itself ate the tap, so a double
//! tap never double-sends; the caller settles or fails an
//! in-flight operation through the `note_*` methods.
//! Text entry belongs to the caller's text field: form
//! rows paint the caller's value and ask for focus with
//! [`CommunitiesAction::FocusField`], they never edit.
//!
//! Wording ports the settled locale catalogs
//! (`crates/app/locales/panels.toml` and its Indonesian
//! twin, plus the handful of shared keys these pages
//! read). Keys the central i18n catalog already carries
//! resolve through [`crate::i18n`]; the rest are copied
//! verbatim into the local tables below until the catalog
//! grows, never re-translated here. Row order and rules
//! port the egui surfaces rule for rule: the announcement
//! group opens Groups you're in rather than standing in a
//! section of its own, the overview preview is fixed
//! (announcement plus two groups, See all is the door
//! in), a joinable row is itself the way in with no Join
//! pill, managed group rows carry unlink behind a kebab
//! and never as a button in the row, the member list caps
//! at two hundred rows over an and-more line, the self
//! row reads You and carries no menu against itself, and
//! the empty overview shows no create row (creation lives
//! in the New chat page there, and in the header plus and
//! the New community row once any community stands).
//!
//! No fake final data anywhere: communities, groups,
//! members, link candidates and the invite preview are
//! caller-supplied, an empty list renders its native
//! empty state, a fetch in flight renders loading rows
//! and never the empty text, and a failure says so with
//! its retry. A community with no photo keeps the
//! rounded-square tile with the communities glyph; a
//! group or member with no photo keeps the native
//! default form, never a fake photo. The invite link paints only once the
//! caller fetched it, and a dispatched reset drops it at
//! once so a revoked link never stays copyable.
//!
//! Theme, icons, i18n and a11y ride the shared facades:
//! every color is a [`Theme`] token, every glyph is an
//! [`Icon`] through `icons::element` (selected means
//! filled, resting means outline), every string resolves
//! through the locale, and every control carries an
//! [`crate::a11y`] node (expanders announce their
//! expanded state, rows their position in the set, menus
//! and dialogs their role). Hit targets keep the 40pt
//! floor even where the painted glyph is smaller.
//!
//! Wiring: `lib.rs` declares the module and the shell
//! holds the state beside the model, feeds it backend
//! events, renders it in place of the old generic Communities
//! panel, and runs its actions against the backend.
//!
//! UNVERIFIED, stated plainly: pixel parity on a real
//! GPU window, the Material glyph family resolution the
//! icons module already flags, and pixel parity of the
//! connector hairline and the community tile against
//! native. The empty state's native illustration is a
//! raster pictogram in the egui shell; until the asset
//! pipeline lands this module paints the communities
//! glyph on the tile rung in its place, which is a
//! stand-in, not parity.

use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight, ImageSource, Stateful};

use crate::a11y;
use crate::i18n::{self, Locale};
use crate::icons::{self, Icon};
use crate::theme::{Color, Theme};

// ----------------------------------------------------------------
// Geometry
// ----------------------------------------------------------------

/// Panel width in points: the native list width
/// (`Layout::chat_list`), the panel these pages replace.
/// The caller places the panel; this module never
/// positions itself.
pub const WIDTH: f32 = 440.0;
/// Community header row height in the overview (egui 62).
pub const HEADER_ROW_H: f32 = 62.0;
/// Group and member row height (the egui list row).
pub const ROW_H: f32 = 64.0;
/// Community tile edge in the overview and the home
/// header (egui 48).
pub const TILE: f32 = 48.0;
/// Group and member avatar diameter in rows
/// (`Layout::avatar_list`, 49).
pub const AVATAR: f32 = 49.0;
/// Indent of a community's children under its header in
/// the overview (egui 36).
pub const CHILD_INDENT: f32 = 36.0;
/// Groups shown per community in the overview before See
/// all (egui `INLINE_GROUP_PREVIEW`).
pub const INLINE_GROUP_PREVIEW: usize = 2;
/// Characters of description shown while collapsed (egui
/// `DESC_COLLAPSED_CHARS`, about two lines).
pub const DESC_COLLAPSED_CHARS: usize = 140;
/// Member rows painted before the and-more line (egui
/// `MEMBER_LIST_CAP`).
pub const MEMBER_LIST_CAP: usize = 200;
/// Create page photo disc diameter (egui 72).
pub const CREATE_PHOTO: f32 = 72.0;
/// The help page the empty state's examples link opens,
/// the native target the egui panel opens.
pub const EXAMPLES_URL: &str = "https://faq.whatsapp.com/495856382464992";

// ----------------------------------------------------------------
// Strings
// ----------------------------------------------------------------

/// One interface string in `locale`: the central i18n catalog
/// first, then this module's verbatim catalog copies,
/// then the key itself (visible in development, never a
/// panic), the same contract as [`i18n::t`].
#[must_use]
pub fn s(key: &str, locale: Locale) -> &str {
    if let Some(value) = i18n::try_t(key, locale) {
        return value;
    }
    let table = match locale {
        Locale::En => EN,
        Locale::Id => ID,
    };
    lookup(table, key).or_else(|| lookup(EN, key)).unwrap_or(key)
}

fn lookup(table: &[(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.binary_search_by(|(candidate, _)| (*candidate).cmp(key)).ok().map(|i| table[i].1)
}

/// [`s`] with one named placeholder filled, the
/// catalogs' `{name}` form. A placeholder with no value
/// supplied is left standing, visible rather than
/// silently dropped.
#[must_use]
pub fn sf(key: &str, locale: Locale, name: &str, value: &str) -> String {
    s(key, locale).replace(&format!("{{{name}}}"), value)
}

/// English copies from `crates/app/locales/`, for the
/// keys the central catalog has not copied yet. Sorted by
/// key. When the central catalog grows a key, delete the copy
/// here; the parity test below fails while a key lives
/// in both places.
pub const EN: &[(&str, &str)] = &[
    ("communities.see_examples", "See example communities"),
    ("community.add_group", "Add group"),
    ("community.add_photo", "Add photo"),
    ("community.back", "Back to community"),
    (
        "community.create_note_announcements",
        "Your community gets an announcement group, so you can reach every member at once.",
    ),
    (
        "community.create_note_groups",
        "You can add groups to the community, or create new ones, after it is created.",
    ),
    ("community.creating", "Creating community {name}"),
    ("community.creating_subgroup", "Creating subgroup"),
    ("community.deactivate", "Deactivate community"),
    (
        "community.deactivate_body",
        "If you deactivate this community:\n\u{2022} The community and its announcement group will be removed for everyone.\n\u{2022} Its groups will become standalone groups.\n\u{2022} This cannot be undone.",
    ),
    ("community.deactivate_confirm", "Deactivate"),
    ("community.deactivate_title", "Deactivate {name}?"),
    ("community.deactivating", "Deactivating community"),
    ("community.description_label", "Community description"),
    ("community.invite", "Invite link"),
    (
        "community.join_approval",
        "Your request to join {name} is pending approval.",
    ),
    ("community.joining", "Joining {name}"),
    ("community.link", "Link"),
    (
        "community.link_failed",
        "The server refused {count} of the group links.",
    ),
    ("community.link_group", "Link a group"),
    ("community.linking", "Linking group"),
    ("community.manage_groups", "Manage groups"),
    ("community.name_label", "Community name"),
    ("community.name_required", "Give the community a name first."),
    ("community.new_subgroup", "New subgroup name"),
    (
        "community.no_link_candidates",
        "No groups available to link. Groups you admin that have no community appear here.",
    ),
    ("community.other_groups", "Groups you can join"),
    ("community.read_more", "Read more"),
    ("community.remove_from_community", "Remove from community"),
    ("community.remove_member_title", "Remove {name} from {group}?"),
    ("community.see_all", "See all"),
    ("community.see_archive", "See archive"),
    ("community.show_less", "Show less"),
    ("community.shown_in_chat_list", "Shown together in the chat list"),
    ("community.subtitle", "Community \u{b7} {count} groups"),
    ("community.unlink_confirm", "Unlink"),
    (
        "community.unlink_failed",
        "The server refused {count} of the group unlinks.",
    ),
    ("community.unlink_group", "Unlink from community"),
    ("community.unlink_title", "Unlink {name} from this community?"),
    ("community.unlinking", "Unlinking group"),
    ("community.your_groups", "Groups you're in"),
    ("groups.join", "Join group"),
    ("groups.join_empty", "Paste an invite link first."),
    ("groups.join_label", "Invite link"),
    ("groups.join_live_only", "Joining by link needs a live session."),
    ("groups.join_preview_action", "Preview group"),
    ("groups.join_preview_checking", "Checking the invite link\u{2026}"),
    ("groups.join_preview_creator", "Created by {name}"),
    ("groups.join_preview_members", "{count} members"),
    ("groups.join_title", "Join group"),
    ("profile.and_more", "\u{2026} and {count} more"),
    ("profile.community_info", "Community info"),
    ("profile.exit_community", "Exit community"),
    ("profile.group_admin", "Group admin"),
];

/// Indonesian copies from `crates/app/locales/id/`, the
/// same keys in the same order.
pub const ID: &[(&str, &str)] = &[
    ("communities.see_examples", "Lihat contoh komunitas"),
    ("community.add_group", "Tambah grup"),
    ("community.add_photo", "Tambah foto"),
    ("community.back", "Kembali ke komunitas"),
    (
        "community.create_note_announcements",
        "Komunitas Anda akan mendapat grup pengumuman, jadi Anda dapat menjangkau semua anggota sekaligus.",
    ),
    (
        "community.create_note_groups",
        "Anda dapat menambahkan grup ke komunitas, atau membuat grup baru, setelah komunitas dibuat.",
    ),
    ("community.creating", "Membuat komunitas {name}"),
    ("community.creating_subgroup", "Membuat subgrup"),
    ("community.deactivate", "Nonaktifkan komunitas"),
    (
        "community.deactivate_body",
        "Jika Anda menonaktifkan komunitas ini:\n\u{2022} Komunitas dan grup pengumumannya akan dihapus untuk semua orang.\n\u{2022} Grup-grupnya akan menjadi grup mandiri.\n\u{2022} Tindakan ini tidak dapat dibatalkan.",
    ),
    ("community.deactivate_confirm", "Nonaktifkan"),
    ("community.deactivate_title", "Nonaktifkan {name}?"),
    ("community.deactivating", "Menonaktifkan komunitas"),
    ("community.description_label", "Deskripsi komunitas"),
    ("community.invite", "Tautan undangan"),
    (
        "community.join_approval",
        "Permintaan Anda untuk bergabung dengan {name} sedang menunggu persetujuan.",
    ),
    ("community.joining", "Bergabung dengan {name}"),
    ("community.link", "Tautkan"),
    (
        "community.link_failed",
        "Server menolak {count} tautan grup.",
    ),
    ("community.link_group", "Tautkan grup"),
    ("community.linking", "Menautkan grup"),
    ("community.manage_groups", "Kelola grup"),
    ("community.name_label", "Nama komunitas"),
    ("community.name_required", "Beri nama komunitas terlebih dahulu."),
    ("community.new_subgroup", "Nama subgrup baru"),
    (
        "community.no_link_candidates",
        "Tidak ada grup yang tersedia untuk ditautkan. Grup yang Anda kelola sebagai admin dan tidak memiliki komunitas akan muncul di sini.",
    ),
    ("community.other_groups", "Grup yang dapat Anda ikuti"),
    ("community.read_more", "Baca selengkapnya"),
    ("community.remove_from_community", "Hapus dari komunitas"),
    (
        "community.remove_member_title",
        "Keluarkan {name} dari {group}?",
    ),
    ("community.see_all", "Lihat semua"),
    ("community.see_archive", "Lihat arsip"),
    ("community.show_less", "Tampilkan lebih sedikit"),
    (
        "community.shown_in_chat_list",
        "Ditampilkan bersama di daftar chat",
    ),
    ("community.subtitle", "Komunitas \u{b7} {count} grup"),
    ("community.unlink_confirm", "Putuskan tautan"),
    (
        "community.unlink_failed",
        "Server menolak {count} pemutusan tautan grup.",
    ),
    ("community.unlink_group", "Putuskan tautan dari komunitas"),
    (
        "community.unlink_title",
        "Putuskan tautan {name} dari komunitas ini?",
    ),
    ("community.unlinking", "Memutuskan tautan grup"),
    ("community.your_groups", "Grup yang Anda ikuti"),
    ("groups.join", "Gabung grup"),
    ("groups.join_empty", "Tempel tautan undangan terlebih dahulu."),
    ("groups.join_label", "Tautan undangan"),
    (
        "groups.join_live_only",
        "Bergabung melalui tautan memerlukan sesi live.",
    ),
    ("groups.join_preview_action", "Pratinjau grup"),
    ("groups.join_preview_checking", "Memeriksa tautan undangan\u{2026}"),
    ("groups.join_preview_creator", "Dibuat oleh {name}"),
    ("groups.join_preview_members", "{count} anggota"),
    ("groups.join_title", "Gabung grup"),
    ("profile.and_more", "\u{2026} dan {count} lainnya"),
    ("profile.community_info", "Info komunitas"),
    ("profile.exit_community", "Keluar dari komunitas"),
    ("profile.group_admin", "Admin grup"),
];

// ----------------------------------------------------------------
// Data
// ----------------------------------------------------------------

/// Where a list load stands. Content already on screen
/// wins over every later failure; a fetch in flight reads
/// as loading and never as the empty text; a failure with
/// nothing to show says so with its retry. The catalog
/// honesty rule, applied to communities.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LoadState {
    /// Loaded; the list in props is the truth, empty or
    /// not.
    #[default]
    Ready,
    /// A fetch is in flight.
    Loading,
    /// The fetch failed, in user words.
    Failed(String),
}

/// One group row inside a community: the announcement
/// group, a joined group, a joinable group or a link
/// candidate. Caller-resolved from the chat store or the
/// subgroup report; the announcement group never joins
/// the chat list as a regular row, it only paints here.
#[derive(Clone)]
pub struct GroupRow {
    /// Stable chat id.
    pub id: String,
    /// Group subject.
    pub title: String,
    /// Preview or member-summary line, when the caller
    /// has one; the row paints the title alone without
    /// it.
    pub preview: Option<String>,
    /// Last-activity time label, caller-formatted; empty
    /// paints nothing.
    pub time: String,
    /// Unread count; zero paints no badge.
    pub unread: u32,
    /// Mentions inside the unread; paints the mention
    /// mark beside the badge.
    pub mentions: u32,
    /// Muted: the badge rests in the faint rung and the
    /// bell-off mark stands.
    pub muted: bool,
    /// Pinned in the chat list: the pin mark stands.
    pub pinned: bool,
    /// Archived: on the home it files behind See
    /// archive, never in the active run.
    pub archived: bool,
    /// Member count when the server reported one; the
    /// joinable row's member line reads it, and never
    /// guesses a count from free text.
    pub member_count: Option<u64>,
    /// Group photo once the caller fetched its bytes;
    /// `None` keeps the group glyph form, never a fake photo.
    pub photo: Option<ImageSource>,
}

impl std::fmt::Debug for GroupRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupRow")
            .field("id", &self.id)
            .field("title", &self.title)
            .field("unread", &self.unread)
            .field("archived", &self.archived)
            .finish_non_exhaustive()
    }
}

/// One member of the community's parent group, caller
/// resolved from the linked-participants report.
#[derive(Clone)]
pub struct MemberRow {
    /// Stable address (JID or LID); identity comparisons
    /// fold the device and domain parts away, the egui
    /// rule.
    pub address: String,
    /// Display name, or the phone number when no name is
    /// known.
    pub label: String,
    /// About or phone line under the name, when known.
    pub detail: Option<String>,
    /// Community admin: the Group admin tag stands.
    pub admin: bool,
    /// The member's own label in this community, when
    /// they set one.
    pub member_label: Option<String>,
    /// Profile photo once fetched; `None` keeps the
    /// native default form.
    pub photo: Option<ImageSource>,
}

impl std::fmt::Debug for MemberRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemberRow")
            .field("address", &self.address)
            .field("label", &self.label)
            .field("admin", &self.admin)
            .finish_non_exhaustive()
    }
}

/// One community with everything its surfaces paint.
/// The caller derives it from the participating set once
/// fetched (the server's set is the truth then), else
/// from the group chats carrying the community tag.
#[derive(Clone)]
pub struct Community {
    /// Stable community id (the parent chat id).
    pub id: String,
    /// Community name.
    pub name: String,
    /// Description, when the server reported one; blank
    /// paints nothing.
    pub description: Option<String>,
    /// Community picture once fetched; `None` keeps the
    /// rounded-square tile with the communities glyph.
    pub photo: Option<ImageSource>,
    /// The announcement group; `None` while it cannot be
    /// resolved, and the sections paint without it rather
    /// than inventing one.
    pub announcement: Option<GroupRow>,
    /// Groups the user is in, archived ones included
    /// (the home partitions them), in the caller's
    /// order.
    pub groups: Vec<GroupRow>,
    /// Groups of this community the user can still join.
    pub other_groups: Vec<GroupRow>,
    /// The parent group's members; empty in demo mode,
    /// where the section does not paint at all.
    pub members: Vec<MemberRow>,
    /// Whether my account admins this community. Gates
    /// every management control; the member list itself
    /// is visible to members, with no menus, when false.
    pub own_admin: bool,
    /// The community invite link, once fetched. The
    /// caller clears it the moment a reset dispatches,
    /// so a revoked link never stays copyable.
    pub invite_link: Option<String>,
    /// Groups that could be linked in: my admin groups
    /// carrying no community of their own.
    pub link_candidates: Vec<GroupRow>,
}

impl std::fmt::Debug for Community {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Community")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("groups", &self.groups.len())
            .field("other_groups", &self.other_groups.len())
            .field("members", &self.members.len())
            .field("own_admin", &self.own_admin)
            .finish_non_exhaustive()
    }
}

impl Community {
    /// Every group the subtitle counts: joined plus
    /// joinable, the egui total.
    #[must_use]
    pub fn total_groups(&self) -> usize {
        self.groups.len() + self.other_groups.len()
    }

    /// Joined groups outside the archive, in order.
    #[must_use]
    pub fn active_groups(&self) -> Vec<&GroupRow> {
        self.groups.iter().filter(|g| !g.archived).collect()
    }

    /// Joined groups filed in the archive, in order.
    #[must_use]
    pub fn archived_groups(&self) -> Vec<&GroupRow> {
        self.groups.iter().filter(|g| g.archived).collect()
    }

    /// The overview preview run: the first
    /// [`INLINE_GROUP_PREVIEW`] active groups. Archived
    /// groups never preview; they live behind See
    /// archive on the home.
    #[must_use]
    pub fn preview_groups(&self) -> Vec<&GroupRow> {
        self.active_groups().into_iter().take(INLINE_GROUP_PREVIEW).collect()
    }

    /// Whether See all stands under the preview: more
    /// active groups than the preview shows.
    #[must_use]
    pub fn has_more_groups(&self) -> bool {
        self.active_groups().len() > INLINE_GROUP_PREVIEW
    }

    /// The header subtitle, "Community, N groups".
    #[must_use]
    pub fn subtitle(&self, locale: Locale) -> String {
        sf("community.subtitle", locale, "count", &self.total_groups().to_string())
    }
}

/// What an invite link points at, once the caller
/// fetched the preview: the card the join dialog paints
/// before the join, the native order.
#[derive(Clone)]
pub struct InvitePreview {
    /// The exact link this preview answers; a preview
    /// for any other link never paints and never joins.
    pub link: String,
    /// Group or community name the link opens.
    pub title: String,
    /// Member count the server reported.
    pub member_count: u64,
    /// Description, when the server reported one.
    pub description: Option<String>,
    /// Who created it, when the server reported a
    /// creator.
    pub creator_label: Option<String>,
    /// The target's photo once fetched; `None` keeps
    /// the native default form.
    pub photo: Option<ImageSource>,
    /// The target is a community rather than a plain
    /// group: the tile wears the rounded square.
    pub community: bool,
}

impl std::fmt::Debug for InvitePreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InvitePreview")
            .field("title", &self.title)
            .field("member_count", &self.member_count)
            .field("community", &self.community)
            .finish_non_exhaustive()
    }
}

/// A member operation the caller runs against the
/// backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemberOp {
    /// Make the member a community admin.
    Promote,
    /// Remove the member's admin role.
    Demote,
    /// Remove the member from the whole community
    /// (confirmed in the sheet first).
    Remove,
}

/// Which text field a focus request names. Editing is
/// the caller's text field; these rows only paint the
/// value and ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    /// Create page community name.
    CreateName,
    /// Create page community description.
    CreateDescription,
    /// Join dialog invite link.
    JoinLink,
    /// Add group section subgroup name.
    SubgroupName,
}

/// The description as collapsed: cut on a word boundary
/// at [`DESC_COLLAPSED_CHARS`] with an ellipsis. Shorter
/// descriptions stand whole. Ported from the egui
/// `collapsed_description`.
#[must_use]
pub fn collapsed_description(description: &str) -> String {
    if description.chars().count() <= DESC_COLLAPSED_CHARS {
        return description.to_owned();
    }
    let cut: String = description.chars().take(DESC_COLLAPSED_CHARS).collect();
    let trimmed = match cut.rfind(char::is_whitespace) {
        Some(at) if at > 0 => &cut[..at],
        _ => cut.trim_end(),
    };
    format!("{}…", trimmed.trim_end())
}

/// Whether a description needs the Read more toggle.
#[must_use]
pub fn description_needs_toggle(description: &str) -> bool {
    description.chars().count() > DESC_COLLAPSED_CHARS
}

/// Whether two addresses name the same account: the
/// device and domain parts fold away, so `123:4@lid` and
/// `123@s.whatsapp.net` are one person, the egui
/// self-row rule.
#[must_use]
pub fn same_account(a: &str, b: &str) -> bool {
    fn local(address: &str) -> &str {
        address.split(['@', ':']).next().unwrap_or(address)
    }
    !local(a).is_empty() && local(a) == local(b)
}

/// The detail line under a community member's name: the
/// phone number, only under a resolved name and only for
/// a number-addressed participant, the egui
/// `member_detail` rule. A phone-shaped or masked label
/// is not a name, so it never gains the full number
/// beneath it, and a LID-addressed row shows no number.
#[must_use]
pub fn member_detail(address: &str, label: &str) -> Option<String> {
    let label = label.trim();
    let user = address.strip_suffix("@s.whatsapp.net")?;
    let plausible = (7..=15).contains(&user.len()) && user.bytes().all(|b| b.is_ascii_digit());
    let digits = label.chars().filter(char::is_ascii_digit).count();
    let phone_shaped = digits >= 7
        && label.chars().all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '(' | ')'));
    if label.is_empty() || label.starts_with('\u{2026}') || phone_shaped || !plausible {
        return None;
    }
    Some(format!("+{user}"))
}

/// One member row's painted lines: the name (You for the
/// self row), the member's own label beside it, and the
/// detail line under it. The label and the detail are
/// separate facts and both paint, the egui member row;
/// neither replaces the other.
fn member_lines(
    member: &MemberRow,
    is_self: bool,
    locale: Locale,
) -> (String, Option<String>, Option<String>) {
    let name = if is_self { s("profile.you", locale).to_owned() } else { member.label.clone() };
    let clean = |text: &Option<String>| {
        text.as_deref().map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned)
    };
    (name, clean(&member.member_label), clean(&member.detail))
}

/// The member row's accessible name: everything it
/// paints, in paint order.
fn member_a11y_label(member: &MemberRow, is_self: bool, locale: Locale) -> String {
    let (name, label, detail) = member_lines(member, is_self, locale);
    let mut parts = vec![name];
    if let Some(label) = label {
        parts.push(label);
    }
    if let Some(detail) = detail {
        parts.push(detail);
    }
    if member.admin {
        parts.push(s("profile.group_admin", locale).to_owned());
    }
    parts.join(", ")
}

/// The managed group row's kebab identity. It keys off
/// the row identity, never the a11y position: archived
/// rows restart their positions at one, so a
/// position-keyed kebab collides with an active row's.
fn group_kebab_id(id: (&'static str, usize)) -> (&'static str, usize) {
    ("communities-group-kebab", id.1)
}

/// The joinable row's member line: the reported count,
/// or nothing. Never guessed from free text.
#[must_use]
pub fn member_line(group: &GroupRow, locale: Locale) -> Option<String> {
    group
        .member_count
        .map(|count| sf("community.members_count", locale, "count", &count.to_string()))
}

// ----------------------------------------------------------------
// Pages, sheets, actions
// ----------------------------------------------------------------

/// Which page stands open in the panel.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Page {
    /// The Communities overview.
    #[default]
    Overview,
    /// One community's home.
    Home {
        /// The open community's id.
        community_id: String,
    },
    /// The New community page.
    Create,
}

impl Page {
    /// Header title key for pages with a plain title;
    /// the home header carries the community itself.
    #[must_use]
    pub const fn title_key(&self) -> Option<&'static str> {
        match self {
            Self::Overview => Some("communities.title"),
            Self::Create => Some("community.new"),
            Self::Home { .. } => None,
        }
    }
}

/// The dialog or menu above the panel, if any.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Sheet {
    /// Nothing above the panel.
    #[default]
    None,
    /// The Join group dialog.
    JoinLink,
    /// A managed group row's kebab menu.
    GroupMenu {
        /// The group the menu acts on.
        group_id: String,
    },
    /// A member row's kebab menu.
    MemberMenu {
        /// The member the menu acts on.
        address: String,
    },
    /// Confirm unlinking a group.
    ConfirmUnlink {
        /// The group to unlink.
        group_id: String,
        /// Its title, for the confirm title.
        name: String,
    },
    /// Confirm removing a member from the community.
    ConfirmRemoveMember {
        /// The member to remove.
        address: String,
        /// Their display name, for the confirm title.
        name: String,
    },
    /// Confirm deactivating the open community.
    ConfirmDeactivate,
    /// Confirm leaving the open community.
    ConfirmExit,
}

impl Sheet {
    /// The (title, body, confirm label) one parked
    /// confirmation paints, the egui confirm modal's
    /// community family; `None` for every sheet that is
    /// not a confirmation. `community_name` names the
    /// open community for the sheets that carry no name
    /// of their own. Leaving rides the leave-group
    /// confirmation whole, the egui rule: leaving the
    /// announcement group is leaving the community, so
    /// the title names the community, the body states
    /// the message consequence and the pill reads Exit,
    /// never the exit row's label twice over the bare
    /// name. Removing a member confirms with the plain
    /// Remove pill; the longer wording is the member
    /// menu row's, not the confirmation's.
    #[must_use]
    pub fn confirm_text(
        &self,
        locale: Locale,
        community_name: &str,
    ) -> Option<(String, Option<String>, String)> {
        match self {
            Self::ConfirmUnlink { name, .. } => Some((
                sf("community.unlink_title", locale, "name", name),
                None,
                s("community.unlink_confirm", locale).to_owned(),
            )),
            Self::ConfirmRemoveMember { name, .. } => Some((
                s("community.remove_member_title", locale)
                    .replace("{name}", name)
                    .replace("{group}", community_name),
                None,
                s("common.remove", locale).to_owned(),
            )),
            Self::ConfirmDeactivate => Some((
                sf("community.deactivate_title", locale, "name", community_name),
                Some(s("community.deactivate_body", locale).to_owned()),
                s("community.deactivate_confirm", locale).to_owned(),
            )),
            Self::ConfirmExit => Some((
                sf("profile.leave_group_title", locale, "name", community_name),
                Some(s("profile.leave_group_body", locale).to_owned()),
                s("profile.exit_confirm", locale).to_owned(),
            )),
            _ => None,
        }
    }
}

/// Everything these surfaces can ask the caller to do.
/// State mutations [`CommunitiesState::apply`] can settle
/// are reported the same way as the ones only the caller
/// can run, so render stays stateless and ownership
/// stays in one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommunitiesAction {
    /// Header back arrow (home or create page).
    Back,
    /// Open one community's home (header row or See
    /// all).
    OpenHome(String),
    /// Open a chat: the announcement group or one of the
    /// community's groups. The caller remembers the
    /// community origin so back returns here.
    OpenChat(String),
    /// Join a not-yet-joined group from the home. The
    /// row itself is the tap; there is no Join pill.
    JoinGroup(String),
    /// Retry the communities fetch (the failed view).
    RetryLoad,
    /// The empty state's examples link.
    OpenExamples,
    /// Header plus or the New community row.
    OpenCreate,
    /// Create page photo disc.
    PickCreatePhoto,
    /// Create page primary button.
    SubmitCreate,
    /// Open the Join group dialog.
    OpenJoinLink,
    /// Join dialog primary button: preview first, join
    /// second, the label names the step.
    SubmitJoinLink,
    /// Close whatever sheet stands (X, Escape,
    /// backdrop, Cancel).
    CloseSheet,
    /// A text field asks for focus and editing.
    FocusField(Field),
    /// Clear the join link field.
    ClearJoinLink,
    /// Description Read more / Show less.
    ToggleDescription,
    /// See archive expander.
    ToggleArchive,
    /// The pinned Add group bar.
    ToggleAddGroup,
    /// Link a group picker toggle.
    ToggleLinkPicker,
    /// Link this candidate group into the community.
    LinkGroup(String),
    /// Create subgroup button.
    SubmitSubgroup,
    /// A managed group row's kebab.
    OpenGroupMenu(String),
    /// A member row's kebab.
    OpenMemberMenu(String),
    /// Menu: unlink this group (asks first).
    AskUnlink {
        /// The group to unlink.
        group_id: String,
        /// Its title, for the confirm title.
        name: String,
    },
    /// Confirmed: unlink this group.
    UnlinkGroup(String),
    /// Menu: promote or demote this member.
    MemberOp {
        /// The member's address.
        address: String,
        /// Promote or demote.
        op: MemberOp,
    },
    /// Menu: remove this member (asks first).
    AskRemoveMember {
        /// The member's address.
        address: String,
        /// Their display name, for the confirm title.
        name: String,
    },
    /// Confirmed: remove this member.
    RemoveMember(String),
    /// Invite link: fetch and show it.
    FetchInvite,
    /// Invite link: copy the standing link.
    CopyInvite(String),
    /// Invite link: reset it, revoking the old one.
    ResetInvite,
    /// Ask to deactivate the open community.
    AskDeactivate,
    /// Confirmed: deactivate it.
    Deactivate,
    /// Ask to leave the open community.
    AskExit,
    /// Confirmed: leave it.
    ExitCommunity,
}

/// Callback into the caller entity, one action per tap.
/// A plain function pointer, like `calls::CallsHandler`.
pub type CommunitiesHandler<T> = fn(&mut T, CommunitiesAction, &mut Context<T>);

// ----------------------------------------------------------------
// State
// ----------------------------------------------------------------

/// Communities state the caller entity owns: the open
/// page and sheet, the expanders, the create and join
/// drafts, and the in-flight guards. Communities, groups
/// and members stay with the caller and arrive per frame
/// in [`CommunitiesProps`], so they can be rebuilt
/// without stale copies.
#[derive(Debug, Clone, Default)]
pub struct CommunitiesState {
    /// The open page.
    pub page: Page,
    /// The dialog or menu above the panel, if any.
    pub sheet: Sheet,
    /// Home description expanded, keyed by community so
    /// opening another home starts collapsed.
    pub desc_expanded_for: Option<String>,
    /// Home archive expander open, keyed the same way.
    pub archive_open_for: Option<String>,
    /// Add group section open, keyed the same way.
    pub add_group_open_for: Option<String>,
    /// Link a group picker expanded inside Add group.
    pub link_picker_open: bool,
    /// Create page name draft, as typed.
    pub create_name: String,
    /// Create page description draft, as typed.
    pub create_description: String,
    /// A create photo stands picked (the bytes are the
    /// caller's; the disc paints the picked state).
    pub create_photo_picked: bool,
    /// Create page inline error: a locale key or a
    /// backend message, painted verbatim unless it is a
    /// key this module knows.
    pub create_error: Option<String>,
    /// A create is in flight; a second press waits.
    pub create_pending: bool,
    /// Join dialog link draft, as typed.
    pub join_link: String,
    /// The fetched invite preview, when one stands. It
    /// paints and joins only for its exact link.
    pub join_preview: Option<InvitePreview>,
    /// The link whose preview fetch is in flight.
    pub join_preview_pending: Option<String>,
    /// A join send is in flight; a second press waits.
    pub join_pending: bool,
    /// Join dialog inline error, same contract as
    /// [`Self::create_error`].
    pub join_error: Option<String>,
    /// Subgroup name draft in the Add group section.
    pub subgroup_name: String,
    /// A subgroup create is in flight.
    pub subgroup_pending: bool,
    /// Groups with a join send in flight, by id; their
    /// rows rest and answer no second tap.
    pub joining_groups: Vec<String>,
    /// The field the caller should focus, set by
    /// [`CommunitiesAction::FocusField`] and cleared by
    /// the caller once focus lands.
    pub focused: Option<Field>,
    /// Overview scroll state kept across frames for the
    /// variable height list past the virtualization line.
    pub overview_scroll: crate::r#virtual::VariableScroll,
    /// Home scroll state, the same contract.
    pub home_scroll: crate::r#virtual::VariableScroll,
    /// Standing scroll below the virtualization line,
    /// keyed by page identity so another community home
    /// opens at the top at any count.
    pub standing_scroll: crate::r#virtual::StandingScroll,
}

impl CommunitiesState {
    /// The open community's id, on the home page.
    #[must_use]
    pub fn open_community_id(&self) -> Option<&str> {
        match &self.page {
            Page::Home { community_id } => Some(community_id),
            _ => None,
        }
    }

    /// Whether the home description stands expanded for
    /// this community.
    #[must_use]
    pub fn desc_expanded(&self, community_id: &str) -> bool {
        self.desc_expanded_for.as_deref() == Some(community_id)
    }

    /// Whether the archive expander stands open for this
    /// community.
    #[must_use]
    pub fn archive_open(&self, community_id: &str) -> bool {
        self.archive_open_for.as_deref() == Some(community_id)
    }

    /// Whether the Add group section stands open for
    /// this community.
    #[must_use]
    pub fn add_group_open(&self, community_id: &str) -> bool {
        self.add_group_open_for.as_deref() == Some(community_id)
    }

    /// Whether a group join is already in flight.
    #[must_use]
    pub fn is_joining(&self, group_id: &str) -> bool {
        self.joining_groups.iter().any(|id| id == group_id)
    }

    /// The create draft as it would send: trimmed name,
    /// trimmed description or none. `None` while the
    /// name is blank, the guard the page paints.
    #[must_use]
    pub fn create_draft(&self) -> Option<(String, Option<String>)> {
        let name = self.create_name.trim().to_owned();
        if name.is_empty() {
            return None;
        }
        let description = self.create_description.trim().to_owned();
        Some((name, (!description.is_empty()).then_some(description)))
    }

    /// Whether the standing preview answers the link
    /// currently typed: the dialog's primary button
    /// names the step it will take, so the two steps
    /// never hide behind one label.
    #[must_use]
    pub fn join_preview_showing(&self) -> bool {
        self.join_preview.as_ref().is_some_and(|preview| preview.link == self.join_link.trim())
    }

    /// Whether the typed link's preview fetch is in
    /// flight.
    #[must_use]
    pub fn join_preview_pending(&self) -> bool {
        self.join_preview_pending.as_deref() == Some(self.join_link.trim())
    }

    /// The join dialog primary button's label key:
    /// preview first, join second.
    #[must_use]
    pub fn join_primary_key(&self) -> &'static str {
        if self.join_preview_showing() {
            "groups.join"
        } else {
            "groups.join_preview_action"
        }
    }

    /// The caller fetched an invite preview. A stale
    /// answer for a link no longer typed is dropped, so
    /// it can never paint or join under a new link.
    pub fn note_join_preview(&mut self, preview: InvitePreview) {
        if self.join_preview_pending.as_deref() == Some(preview.link.as_str()) {
            self.join_preview_pending = None;
        }
        if preview.link == self.join_link.trim() {
            self.join_preview = Some(preview);
            self.join_error = None;
        }
    }

    /// The preview fetch failed, in user words.
    pub fn note_join_preview_failed(&mut self, link: &str, message: String) {
        if self.join_preview_pending.as_deref() == Some(link) {
            self.join_preview_pending = None;
            if link == self.join_link.trim() {
                self.join_error = Some(message);
            }
        }
    }

    /// The join send settled: the dialog closes and the
    /// draft clears, the egui order. The joined group
    /// arrives as a chat upsert from the caller.
    pub fn note_join_settled(&mut self) {
        self.join_pending = false;
        self.join_link.clear();
        self.join_preview = None;
        self.join_preview_pending = None;
        self.join_error = None;
        self.sheet = Sheet::None;
    }

    /// The join send failed; the preview stands so the
    /// user can retry the same step.
    pub fn note_join_failed(&mut self, message: String) {
        self.join_pending = false;
        self.join_error = Some(message);
    }

    /// The create settled: back to the overview with a
    /// clean draft.
    pub fn note_create_settled(&mut self) {
        self.create_pending = false;
        self.create_name.clear();
        self.create_description.clear();
        self.create_photo_picked = false;
        self.create_error = None;
        self.page = Page::Overview;
    }

    /// The create failed; the draft stands for a retry.
    pub fn note_create_failed(&mut self, message: String) {
        self.create_pending = false;
        self.create_error = Some(message);
    }

    /// A subgroup create settled or failed; either way
    /// the guard lifts, and success clears the draft.
    pub fn note_subgroup_settled(&mut self, success: bool) {
        self.subgroup_pending = false;
        if success {
            self.subgroup_name.clear();
        }
    }

    /// A group join from the home settled or failed;
    /// the row answers taps again.
    pub fn note_group_join_settled(&mut self, group_id: &str) {
        self.joining_groups.retain(|id| id != group_id);
    }

    /// The open community vanished under the home (live
    /// data changed): close to the overview rather than
    /// painting a ghost, the egui rule. Returns whether
    /// it closed.
    pub fn note_community_vanished(&mut self, community_id: &str) -> bool {
        if self.open_community_id() == Some(community_id) {
            self.page = Page::Overview;
            self.sheet = Sheet::None;
            true
        } else {
            false
        }
    }

    fn toggle_keyed(slot: &mut Option<String>, community_id: &str) {
        *slot = if slot.as_deref() == Some(community_id) {
            None
        } else {
            Some(community_id.to_owned())
        };
    }

    /// Settles one action. Returns `true` when this
    /// module settled it (including a guard eating the
    /// tap) and `false` when only the caller can run it;
    /// either way the caller sees every action through
    /// the handler first, so nothing is swallowed.
    pub fn apply(&mut self, action: CommunitiesAction) -> bool {
        use CommunitiesAction as A;
        match action {
            A::Back => {
                self.page = Page::Overview;
                self.sheet = Sheet::None;
                self.create_error = None;
                true
            }
            A::OpenHome(id) => {
                self.page = Page::Home { community_id: id };
                self.sheet = Sheet::None;
                self.link_picker_open = false;
                true
            }
            A::OpenCreate => {
                self.page = Page::Create;
                self.sheet = Sheet::None;
                true
            }
            A::OpenJoinLink => {
                self.sheet = Sheet::JoinLink;
                true
            }
            A::CloseSheet => {
                self.sheet = Sheet::None;
                true
            }
            A::FocusField(field) => {
                self.focused = Some(field);
                true
            }
            A::ClearJoinLink => {
                self.join_link.clear();
                self.join_preview = None;
                self.join_error = None;
                true
            }
            A::ToggleDescription => {
                if let Some(id) = self.open_community_id().map(str::to_owned) {
                    Self::toggle_keyed(&mut self.desc_expanded_for, &id);
                }
                true
            }
            A::ToggleArchive => {
                if let Some(id) = self.open_community_id().map(str::to_owned) {
                    Self::toggle_keyed(&mut self.archive_open_for, &id);
                }
                true
            }
            A::ToggleAddGroup => {
                if let Some(id) = self.open_community_id().map(str::to_owned) {
                    Self::toggle_keyed(&mut self.add_group_open_for, &id);
                    if !self.add_group_open(&id) {
                        self.link_picker_open = false;
                    }
                }
                true
            }
            A::ToggleLinkPicker => {
                self.link_picker_open = !self.link_picker_open;
                true
            }
            A::OpenGroupMenu(group_id) => {
                self.sheet = Sheet::GroupMenu { group_id };
                true
            }
            A::OpenMemberMenu(address) => {
                self.sheet = Sheet::MemberMenu { address };
                true
            }
            A::AskUnlink { group_id, name } => {
                self.sheet = Sheet::ConfirmUnlink { group_id, name };
                true
            }
            A::AskRemoveMember { address, name } => {
                self.sheet = Sheet::ConfirmRemoveMember { address, name };
                true
            }
            A::AskDeactivate => {
                self.sheet = Sheet::ConfirmDeactivate;
                true
            }
            A::AskExit => {
                self.sheet = Sheet::ConfirmExit;
                true
            }
            A::SubmitCreate => {
                if self.create_pending {
                    return true;
                }
                if self.create_draft().is_none() {
                    self.create_error = Some("community.name_required".to_owned());
                    return true;
                }
                self.create_error = None;
                self.create_pending = true;
                false
            }
            A::SubmitJoinLink => {
                let link = self.join_link.trim().to_owned();
                if link.is_empty() {
                    self.join_error = Some("groups.join_empty".to_owned());
                    return true;
                }
                if self.join_pending {
                    return true;
                }
                if !self.join_preview_showing() {
                    if self.join_preview_pending.as_deref() == Some(link.as_str()) {
                        // This link's preview is already in
                        // flight: wait, never dispatch a
                        // duplicate fetch.
                        return true;
                    }
                    self.join_preview_pending = Some(link);
                    self.join_preview = None;
                    self.join_error = None;
                    return false;
                }
                self.join_pending = true;
                self.join_error = None;
                false
            }
            A::SubmitSubgroup => {
                if self.subgroup_pending {
                    return true;
                }
                if self.subgroup_name.trim().is_empty() {
                    return true;
                }
                self.subgroup_pending = true;
                false
            }
            A::JoinGroup(group_id) => {
                if self.is_joining(&group_id) {
                    return true;
                }
                self.joining_groups.push(group_id);
                false
            }
            A::LinkGroup(_) => {
                self.link_picker_open = false;
                false
            }
            A::UnlinkGroup(_)
            | A::RemoveMember(_)
            | A::MemberOp { .. }
            | A::Deactivate
            | A::ExitCommunity => {
                self.sheet = Sheet::None;
                false
            }
            A::OpenChat(_)
            | A::RetryLoad
            | A::OpenExamples
            | A::PickCreatePhoto
            | A::FetchInvite
            | A::CopyInvite(_)
            | A::ResetInvite => false,
        }
    }
}

// ----------------------------------------------------------------
// Props
// ----------------------------------------------------------------

/// Everything one frame of the Communities surfaces
/// paints. Every list is the caller's; an empty list
/// renders its empty state, never invented communities.
#[derive(Clone, Copy)]
pub struct CommunitiesProps<'a> {
    /// Tokens for the active scheme.
    pub theme: Theme,
    /// Interface locale.
    pub locale: Locale,
    /// Caller-owned communities state.
    pub state: &'a CommunitiesState,
    /// The communities, in the caller's order.
    pub communities: &'a [Community],
    /// Where the communities load stands.
    pub load: &'a LoadState,
    /// The account's own addresses, so the self member
    /// row reads You and carries no menu against itself.
    pub own_addresses: &'a [String],
    /// Live mode: management, invite and join-by-link
    /// can run. In the offline demo those doors paint
    /// the same and the caller refuses with the
    /// live-only notice, the egui rule.
    pub live_mode: bool,
    /// The create page's picked photo, once the caller
    /// decoded it; `None` keeps the camera disc.
    pub create_photo: Option<&'a ImageSource>,
}

impl std::fmt::Debug for CommunitiesProps<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommunitiesProps")
            .field("theme", &self.theme)
            .field("locale", &self.locale)
            .field("state", &self.state)
            .field("communities", &self.communities)
            .field("load", &self.load)
            .field("own_addresses", &self.own_addresses)
            .field("live_mode", &self.live_mode)
            .field("create_photo", &self.create_photo.map(|_| "<image>"))
            .finish()
    }
}

impl<'a> CommunitiesProps<'a> {
    /// The community behind an id, when it stands.
    #[must_use]
    pub fn community(&self, id: &str) -> Option<&'a Community> {
        self.communities.iter().find(|c| c.id == id)
    }

    /// The open community, on the home page.
    #[must_use]
    pub fn open_community(&self) -> Option<&'a Community> {
        self.state.open_community_id().and_then(|id| self.community(id))
    }

    /// Whether an address is my own account.
    #[must_use]
    pub fn is_self(&self, address: &str) -> bool {
        self.own_addresses.iter().any(|own| same_account(own, address))
    }
}

// ----------------------------------------------------------------
// Render helpers
// ----------------------------------------------------------------

/// A round icon control: 40pt hit target, hover wash,
/// one action, an a11y button node naming the action.
#[allow(clippy::too_many_arguments)]
fn icon_button<T: 'static>(
    theme: Theme,
    id: (&'static str, usize),
    icon: Icon,
    label: String,
    color: Color,
    action: CommunitiesAction,
    weak: &gpui::WeakEntity<T>,
    on_action: CommunitiesHandler<T>,
) -> Stateful<Div> {
    let node = a11y::button(label);
    let button = div()
        .id(id)
        .size(px(40.0))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.bg_search.gpui()))
        .child(icons::element(icon, icons::SIZE_MENU, color, false))
        .on_click(crate::r#virtual::dispatch(weak, on_action, action, true));
    node.apply(button)
}

/// A pill action button; disabled rests in the search
/// rung and answers no click, so a blocked submit looks
/// blocked.
#[allow(clippy::too_many_arguments)]
fn pill_button<T: 'static>(
    theme: Theme,
    id: &'static str,
    label: String,
    enabled: bool,
    primary: bool,
    danger: bool,
    action: CommunitiesAction,
    weak: &gpui::WeakEntity<T>,
    on_action: CommunitiesHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let node = a11y::button(label.clone()).with_disabled(!enabled);
    let button = div()
        .id(id)
        .min_h(px(40.0))
        .px(px(theme.spacing.s5))
        .py(px(theme.spacing.s2_5))
        .rounded(px(theme.radius.button_medium))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s2))
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .child(label);
    let button = if !enabled {
        button.bg(colors.bg_search.gpui()).text_color(colors.text_faint.gpui())
    } else if primary && danger {
        button
            .bg(colors.danger.gpui())
            .text_color(colors.on_danger.gpui())
            .cursor_pointer()
            .on_click(crate::r#virtual::dispatch(weak, on_action, action.clone(), false))
    } else if primary {
        button
            .bg(colors.accent.gpui())
            .text_color(colors.on_accent.gpui())
            .cursor_pointer()
            .on_click(crate::r#virtual::dispatch(weak, on_action, action.clone(), false))
    } else {
        button
            .text_color(if danger { colors.danger } else { colors.accent }.gpui())
            .cursor_pointer()
            .hover(|style| style.bg(colors.bg_search.gpui()))
            .on_click(crate::r#virtual::dispatch(weak, on_action, action.clone(), false))
    };
    node.apply(button)
}

/// Avatar through the shared facade: the caller's photo
/// when fetched, else the native default form. Never a
/// fake photo, and the mark is decorative to assistive
/// tech (the row names the person or group).
fn avatar(theme: Theme, name: &str, photo: Option<&ImageSource>, size: f32) -> AnyElement {
    crate::avatar::element(theme, name, crate::avatar::AvatarKind::Person, photo, size)
}

fn avatar_kind(
    theme: Theme,
    name: &str,
    kind: crate::avatar::AvatarKind,
    photo: Option<&ImageSource>,
    size: f32,
) -> AnyElement {
    crate::avatar::element(theme, name, kind, photo, size)
}

/// The community tile: the picture on the rounded
/// square when fetched, else the communities glyph in
/// the identity tint pair. Communities wear the square, groups
/// and people wear the circle, the native distinction.
fn community_tile(theme: Theme, name: &str, photo: Option<&ImageSource>, size: f32) -> AnyElement {
    crate::avatar::element(theme, name, crate::avatar::AvatarKind::Community, photo, size)
}

/// Section header: semibold label at the panel inset.
fn section_label(theme: Theme, label: String) -> Div {
    div()
        .px(px(theme.spacing.s4))
        .pt(px(theme.spacing.s4))
        .pb(px(theme.spacing.s1))
        .text_size(px(15.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.colors.text_primary.gpui())
        .child(label)
}

/// The inline error line under a form field, danger ink
/// at caption size. A stored locale key resolves here
/// so a locale switch rewords it; a backend message
/// paints verbatim.
fn error_line(theme: Theme, locale: Locale, error: &str) -> Div {
    let text = if error.starts_with("community.")
        || error.starts_with("groups.")
        || error.starts_with("communities.")
    {
        s(error, locale).to_owned()
    } else {
        error.to_owned()
    };
    div()
        .pt(px(theme.spacing.s2))
        .text_size(px(theme.type_scale.caption))
        .line_height(px(theme.type_scale.leading_caption))
        .text_color(theme.colors.danger.gpui())
        .child(text)
}

/// Loading rows: neutral bars at row rhythm, never the
/// empty text while a fetch stands.
fn loading_rows(theme: Theme, count: usize) -> Div {
    let colors = theme.colors;
    div().flex().flex_col().children((0..count).map(|i| {
        div()
            .id(("communities-loading", i))
            .h(px(ROW_H))
            .px(px(theme.spacing.s4))
            .flex()
            .items_center()
            .gap(px(theme.spacing.s3))
            .child(
                div()
                    .size(px(TILE))
                    .flex_none()
                    .rounded(px(theme.radius.small))
                    .bg(colors.bg_tile.gpui()),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing.s2))
                    .child(
                        div().h(px(12.0)).w(px(140.0)).rounded(px(6.0)).bg(colors.bg_tile.gpui()),
                    )
                    .child(
                        div().h(px(10.0)).w(px(90.0)).rounded(px(5.0)).bg(colors.bg_tile.gpui()),
                    ),
            )
    }))
}

/// A labeled text field row: caption label, the caller's
/// value or placeholder in the search rung. Editing is
/// the caller's text field; the row asks for focus.
#[allow(clippy::too_many_arguments)]
fn text_field<T: 'static>(
    theme: Theme,
    locale: Locale,
    id: &'static str,
    label: String,
    value: &str,
    multiline: bool,
    field: Field,
    focused: Option<Field>,
    weak: &gpui::WeakEntity<T>,
    on_action: CommunitiesHandler<T>,
) -> Div {
    let colors = theme.colors;
    let empty = value.is_empty();
    let node = if multiline {
        a11y::multiline_input(label.clone(), value.to_owned(), label.clone())
    } else {
        a11y::text_input(label.clone(), value.to_owned(), label.clone())
    };
    let mut row = div()
        .id(id)
        .min_h(px(if multiline { 76.0 } else { theme.layout.search_pill }))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .rounded(px(theme.radius.small))
        .bg(colors.bg_search.gpui())
        .border_1()
        .border_color(if focused == Some(field) { colors.accent } else { colors.bg_search }.gpui())
        .cursor_pointer()
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .text_color(if empty { colors.text_secondary } else { colors.text_primary }.gpui())
                .child(if empty { label.clone() } else { value.to_owned() }),
        )
        .on_click(crate::r#virtual::dispatch(
            weak,
            on_action,
            CommunitiesAction::FocusField(field),
            false,
        ));
    if field == Field::JoinLink && !empty {
        let clear_node = a11y::button(s("search.clear", locale).to_owned());
        let clear = div()
            .id((id, 1usize))
            .size(px(40.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|style| style.bg(colors.bg_tile.gpui()))
            .child(icons::element(Icon::X, icons::SIZE_ROW, colors.text_secondary, false))
            .on_click(crate::r#virtual::dispatch(
                weak,
                on_action,
                CommunitiesAction::ClearJoinLink,
                true,
            ));
        row = row.child(clear_node.apply(clear));
    }
    div()
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s1_5))
        .child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(label),
        )
        .child(node.apply(row))
}

/// What a group row's trailing slot carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GroupTrailing {
    /// Time and unread badge, the chat row anatomy.
    Chat,
    /// The Link pill (link candidates).
    LinkPill,
    /// The admin kebab (managed groups).
    Kebab,
    /// Nothing: a joinable row is itself the way in.
    None,
}

/// One group row: avatar or announcement tile, title,
/// preview or member line, and the trailing slot. The
/// whole row takes the tap except where a kebab stands;
/// there the open target stops short of it so the two
/// never compete, the egui construction.
#[allow(clippy::too_many_arguments)]
fn group_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    id: (&'static str, usize),
    group: &GroupRow,
    announcement: bool,
    subtitle: Option<String>,
    trailing: GroupTrailing,
    action: CommunitiesAction,
    position: usize,
    total: usize,
    weak: &gpui::WeakEntity<T>,
    on_action: CommunitiesHandler<T>,
) -> Div {
    let colors = theme.colors;
    let label = a11y::chat_row_label(
        &group.title,
        group.unread,
        group.mentions > 0,
        group.muted,
        group.pinned,
        locale,
    );
    let node = a11y::list_item(label, false, position, total);
    let leading: AnyElement = if announcement {
        // The announcement group wears the community's
        // rounded-square tile with the megaphone, as in
        // WhatsApp; its own photo never paints here.
        div()
            .size(px(AVATAR))
            .flex_none()
            .rounded(px(theme.radius.small))
            .bg(colors.bg_tile.gpui())
            .flex()
            .items_center()
            .justify_center()
            .child(icons::element(Icon::Megaphone, icons::SIZE_LARGE, colors.text_secondary, false))
            .into_any_element()
    } else {
        avatar_kind(
            theme,
            &group.title,
            crate::avatar::AvatarKind::Group,
            group.photo.as_ref(),
            AVATAR,
        )
    };
    let mut text = div()
        .flex_1()
        .min_w(px(0.0))
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(px(theme.spacing.half))
        .child(
            div()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary.gpui())
                .child(group.title.clone()),
        );
    if let Some(line) = subtitle.filter(|line| !line.is_empty()) {
        text = text.child(
            div()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(line),
        );
    }
    let mut row = div()
        .id(id)
        .min_h(px(ROW_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(leading)
        .child(text);
    match trailing {
        GroupTrailing::Chat => {
            let mut side =
                div().flex_none().flex().flex_col().items_end().gap(px(theme.spacing.s1));
            if !group.time.is_empty() {
                side = side.child(
                    div()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(
                            if group.unread > 0 && !group.muted {
                                colors.accent
                            } else {
                                colors.text_faint
                            }
                            .gpui(),
                        )
                        .child(group.time.clone()),
                );
            }
            let mut marks = div().flex().items_center().gap(px(theme.spacing.s1));
            if group.pinned {
                marks = marks.child(icons::element(
                    Icon::Pin,
                    icons::SIZE_ROW,
                    colors.text_faint,
                    false,
                ));
            }
            if group.muted {
                marks = marks.child(icons::element(
                    Icon::BellOff,
                    icons::SIZE_ROW,
                    colors.text_faint,
                    false,
                ));
            }
            if group.mentions > 0 {
                marks = marks.child(
                    div()
                        .text_size(px(theme.type_scale.body2))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.accent.gpui())
                        .child("@"),
                );
            }
            if group.unread > 0 {
                marks = marks.child(
                    div()
                        .min_w(px(20.0))
                        .h(px(20.0))
                        .px(px(theme.spacing.s1_5))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(if group.muted { colors.bg_tile_alt } else { colors.badge_bg }.gpui())
                        .text_size(px(theme.type_scale.caption))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(
                            if group.muted { colors.text_secondary } else { colors.badge_text }
                                .gpui(),
                        )
                        .child(group.unread.to_string()),
                );
            }
            side = side.child(marks);
            row = row.child(side);
        }
        GroupTrailing::LinkPill => {
            // A quiet tinted outline pill, never a filled
            // button sitting inside a list row. The pill
            // is the only way to link, the egui row: the
            // row itself takes no tap, so a stray click
            // on the candidate never links it.
            let pill_label = format!("{}: {}", s("community.link", locale), group.title);
            let node = a11y::button(pill_label);
            let pill = div()
                .id(("communities-link-pill", id.1))
                .flex_none()
                .min_h(px(40.0))
                .px(px(theme.spacing.s3))
                .rounded_full()
                .border_1()
                .border_color(colors.accent.gpui())
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(colors.chip_active.gpui()))
                .text_size(px(theme.type_scale.body2))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.accent.gpui())
                .child(s("community.link", locale).to_owned())
                .on_click(crate::r#virtual::dispatch(weak, on_action, action.clone(), true));
            row = row.child(node.apply(pill));
        }
        GroupTrailing::Kebab => {
            row = row.child(icon_button(
                theme,
                group_kebab_id(id),
                Icon::MoreVert,
                format!("{}: {}", s("conversation.more_options", locale), group.title),
                colors.text_secondary,
                CommunitiesAction::OpenGroupMenu(group.id.clone()),
                weak,
                on_action,
            ));
        }
        GroupTrailing::None => {}
    }
    // Link candidates answer only on their pill (above);
    // every other row is itself the tap target.
    let row = if trailing == GroupTrailing::LinkPill {
        row
    } else {
        row.cursor_pointer().on_click(crate::r#virtual::dispatch(weak, on_action, action, false))
    };
    div().child(node.apply(row))
}

/// One member row: avatar, name (You for the self row)
/// with the member's own label beside it, the detail
/// line under the name, the Group admin tag trailing,
/// and for admins the kebab menu against everyone but
/// themselves. Label and detail both paint, the egui
/// member row.
#[allow(clippy::too_many_arguments)]
fn member_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    member: &MemberRow,
    own_admin: bool,
    is_self: bool,
    position: usize,
    total: usize,
    weak: &gpui::WeakEntity<T>,
    on_action: CommunitiesHandler<T>,
) -> Div {
    let colors = theme.colors;
    let (name, member_label, detail) = member_lines(member, is_self, locale);
    let node = a11y::list_item(member_a11y_label(member, is_self, locale), false, position, total);
    let mut name_line = div().flex().items_center().gap(px(theme.spacing.s2)).child(
        div()
            .flex_1()
            .min_w(px(0.0))
            .overflow_hidden()
            .truncate()
            .text_size(px(theme.type_scale.body))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.text_primary.gpui())
            .child(name),
    );
    if let Some(label) = member_label {
        // The member's own words beside the name, capped
        // so a long label truncates instead of driving
        // the name out of the row, the egui budget rule.
        name_line = name_line.child(
            div()
                .flex_none()
                .max_w(px(140.0))
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.accent.gpui())
                .child(label),
        );
    }
    let mut text = div()
        .flex_1()
        .min_w(px(0.0))
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(px(theme.spacing.half))
        .child(name_line);
    if let Some(line) = detail {
        text = text.child(
            div()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body2))
                .text_color(colors.text_secondary.gpui())
                .child(line),
        );
    }
    let mut row = div()
        .id(("communities-member", position))
        .min_h(px(ROW_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .child(avatar(theme, &member.label, member.photo.as_ref(), AVATAR))
        .child(text);
    if member.admin {
        row = row.child(
            div()
                .flex_none()
                .px(px(theme.spacing.s1_5))
                .py(px(theme.spacing.half))
                .rounded(px(theme.radius.tiny))
                .bg(colors.chip_active.gpui())
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.accent.gpui())
                .child(s("profile.group_admin", locale).to_owned()),
        );
    }
    if own_admin && !is_self {
        row = row.child(icon_button(
            theme,
            ("communities-member-kebab", position),
            Icon::MoreVert,
            format!("{}: {}", s("conversation.more_options", locale), member.label),
            colors.text_secondary,
            CommunitiesAction::OpenMemberMenu(member.address.clone()),
            weak,
            on_action,
        ));
    }
    div().child(node.apply(row))
}

// ----------------------------------------------------------------
// Overview
// ----------------------------------------------------------------

/// The lead row: New community, an accent squircle
/// carrying the communities glyph where the cover thumbs
/// sit, no trailing chevron. It opens the create page;
/// the backend exposes a real creation command, so the
/// row is a working entry, not a placeholder.
fn new_community_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    weak: &gpui::WeakEntity<T>,
    on_action: CommunitiesHandler<T>,
) -> Div {
    let colors = theme.colors;
    let label = s("community.new", locale).to_owned();
    let node = a11y::button(label.clone());
    let row = div()
        .id("communities-new-row")
        .min_h(px(ROW_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(
            div()
                .size(px(TILE))
                .flex_none()
                .rounded(px(theme.radius.small))
                .bg(colors.accent.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element(Icon::Communities, TILE * 0.57, colors.on_accent, true)),
        )
        .child(
            div()
                .flex_1()
                .text_size(px(theme.type_scale.body))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary.gpui())
                .child(label),
        )
        .on_click(crate::r#virtual::dispatch(
            weak,
            on_action,
            CommunitiesAction::OpenCreate,
            false,
        ));
    div().child(node.apply(row))
}

/// Width left for a community's indented children: the
/// panel minus the connector indent and its inset, so a
/// child row's trailing time and badge always land inside
/// the panel edge.
fn overview_child_width(panel: f32, inset: f32) -> f32 {
    (panel - CHILD_INDENT - inset).max(0.0)
}

/// One community in the overview: the header row, then
/// its announcement row and preview groups indented on
/// the connector hairline, then See all while more
/// groups stand behind it.
fn overview_community<T: 'static>(
    theme: Theme,
    locale: Locale,
    community: &Community,
    index: usize,
    total: usize,
    weak: &gpui::WeakEntity<T>,
    on_action: CommunitiesHandler<T>,
) -> Div {
    let colors = theme.colors;
    let node = a11y::list_item(community.name.clone(), false, index + 1, total);
    let header = div()
        .id(("communities-header", index))
        .min_h(px(HEADER_ROW_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(community_tile(theme, &community.name, community.photo.as_ref(), TILE))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary.gpui())
                .child(community.name.clone()),
        )
        .on_click(crate::r#virtual::dispatch(
            weak,
            on_action,
            CommunitiesAction::OpenHome(community.id.clone()),
            false,
        ));
    let preview = community.preview_groups();
    let child_total = usize::from(community.announcement.is_some()) + preview.len();
    let mut children = div().flex().flex_col();
    let mut position = 0usize;
    if let Some(announcement) = &community.announcement {
        position += 1;
        children = children.child(group_row(
            theme,
            locale,
            ("communities-child", index * 100 + position),
            announcement,
            true,
            announcement.preview.clone(),
            GroupTrailing::Chat,
            CommunitiesAction::OpenChat(announcement.id.clone()),
            position,
            child_total,
            weak,
            on_action,
        ));
    }
    for group in &preview {
        position += 1;
        children = children.child(group_row(
            theme,
            locale,
            ("communities-child", index * 100 + position),
            group,
            false,
            group.preview.clone(),
            GroupTrailing::Chat,
            CommunitiesAction::OpenChat(group.id.clone()),
            position,
            child_total,
            weak,
            on_action,
        ));
    }
    if community.has_more_groups() {
        let label = s("community.see_all", locale).to_owned();
        let see_all_node = a11y::button(label.clone());
        let see_all = div()
            .id(("communities-see-all", index))
            .min_h(px(40.0))
            .px(px(theme.spacing.s4))
            .flex()
            .items_center()
            .cursor_pointer()
            .hover(|style| style.bg(colors.bg_search.gpui()))
            .text_size(px(theme.type_scale.body2))
            .text_color(colors.accent.gpui())
            .child(label)
            .on_click(crate::r#virtual::dispatch(
                weak,
                on_action,
                CommunitiesAction::OpenHome(community.id.clone()),
                false,
            ));
        children = children.child(see_all_node.apply(see_all));
    }
    // The connector: one hairline on the header tile's
    // axis running through the children, so they read as
    // belonging to the header instead of sitting as its
    // peers.
    let connector = div()
        .flex()
        .child(
            div()
                .w(px(CHILD_INDENT + theme.spacing.s4))
                .flex_none()
                .flex()
                .justify_center()
                .child(div().w(px(1.0)).bg(colors.border.gpui())),
        )
        // The children column takes exactly the panel
        // width left of the connector indent. A plain
        // flex_1 let the row text min-content widen the
        // column past the panel, clipping the announcement
        // time and unread badge at the right edge (batch 8
        // critic); min_w(0) on the text column lets the
        // preview truncate instead.
        .child(
            div()
                .w(px(overview_child_width(WIDTH, theme.spacing.s4)))
                .flex_none()
                .min_w(px(0.0))
                .child(children),
        );
    div().flex().flex_col().child(node.apply(header)).child(connector)
}

/// The overview empty state: glyph tile, heading,
/// paragraph and the examples link, centered. Native
/// shows no create row in this state; creation lives in
/// the New chat page, as it does here.
fn overview_empty<T: 'static>(
    props: &CommunitiesProps<'_>,
    cx: &mut Context<T>,
    on_action: CommunitiesHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let link_label = s("communities.see_examples", locale).to_owned();
    let link_node = a11y::link(link_label.clone());
    let link = div()
        .id("communities-see-examples")
        .min_h(px(40.0))
        .px(px(theme.spacing.s3))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors.accent.gpui())
        .child(link_label)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, CommunitiesAction::OpenExamples, cx);
        }));
    div()
        .px(px(theme.spacing.s6))
        .py(px(theme.spacing.s6))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s3))
        .child(community_tile(theme, "", None, 96.0))
        .child(
            div()
                .text_size(px(theme.type_scale.heading))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary.gpui())
                .child(s("communities.empty_title", locale).to_owned()),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .text_color(colors.text_secondary.gpui())
                .child(s("communities.empty_body", locale).to_owned()),
        )
        .child(link_node.apply(link))
}

/// The overview body under the header. The bool says the
/// body owns its scroller (the variable height window
/// past the virtualization line, the New community row
/// pinned above it); below the line the standing paint
/// walks every community block in the panel scroll.
fn overview_body<T: 'static>(
    props: &CommunitiesProps<'_>,
    cx: &mut Context<T>,
    on_action: CommunitiesHandler<T>,
) -> (Div, bool) {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let weak = cx.entity().downgrade();
    if props.communities.is_empty() {
        let body = match props.load {
            LoadState::Loading => loading_rows(theme, 5),
            LoadState::Failed(message) => div()
                .px(px(theme.spacing.s6))
                .py(px(theme.spacing.s6))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(
                    div()
                        .text_size(px(theme.type_scale.body2))
                        .line_height(px(theme.type_scale.leading_body2))
                        .text_color(colors.text_secondary.gpui())
                        .child(message.clone()),
                )
                .child(pill_button(
                    theme,
                    "communities-retry",
                    s("notice.retry", locale).to_owned(),
                    true,
                    false,
                    false,
                    CommunitiesAction::RetryLoad,
                    &weak,
                    on_action,
                )),
            LoadState::Ready => overview_empty(props, cx, on_action),
        };
        return (body, false);
    }
    let total = props.communities.len();
    if crate::r#virtual::virtualizes(total) {
        // Each block snapshot keeps only what the overview
        // paints (header, announcement, preview run, the
        // See all gate), so cloning the window's source
        // never copies member rosters it never shows.
        let snapshot: std::rc::Rc<[Community]> =
            props.communities.iter().map(overview_snapshot).collect::<Vec<_>>().into();
        // One overview identity; the revision remeasures
        // when a block changes at the same community
        // count (preview run, announcement, unread).
        let revision: Vec<_> = props
            .communities
            .iter()
            .map(|community| {
                (
                    community.id.as_str(),
                    community.name.as_str(),
                    community.announcement.as_ref().map(|group| {
                        (group.title.as_str(), group.preview.as_deref(), group.unread)
                    }),
                    community
                        .preview_groups()
                        .iter()
                        .map(|group| (group.id.as_str(), group.preview.as_deref(), group.unread))
                        .collect::<Vec<_>>(),
                    community.active_groups().len(),
                )
            })
            .collect();
        props.state.overview_scroll.sync_keyed(total, "communities-overview", revision);
        let body = div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .child(new_community_row(theme, locale, &weak, on_action))
            .child(
                div().flex_1().min_h(px(0.0)).child(
                    gpui::list(props.state.overview_scroll.state(), move |index, _window, _app| {
                        overview_community(
                            theme,
                            locale,
                            &snapshot[index],
                            index,
                            total,
                            &weak,
                            on_action,
                        )
                        .into_any_element()
                    })
                    .size_full(),
                ),
            );
        return (body, true);
    }
    let mut body = div().flex().flex_col();
    body = body.child(new_community_row(theme, locale, &weak, on_action));
    for (index, community) in props.communities.iter().enumerate() {
        body = body
            .child(overview_community(theme, locale, community, index, total, &weak, on_action));
    }
    (body, false)
}

/// The overview's paint inputs for one community, slimmed
/// for the virtual snapshot: the first three active
/// groups keep the preview run and the See all gate
/// exact, everything the overview never paints drops.
fn overview_snapshot(community: &Community) -> Community {
    let mut slim = community.clone();
    let mut active = 0usize;
    slim.groups.retain(|group| {
        if group.archived {
            return false;
        }
        active += 1;
        active <= INLINE_GROUP_PREVIEW + 1
    });
    slim.other_groups.clear();
    slim.members.clear();
    slim.link_candidates.clear();
    slim.description = None;
    slim.invite_link = None;
    slim
}

// ----------------------------------------------------------------
// Community home
// ----------------------------------------------------------------

/// One flattened home item: description, section chrome,
/// a group or member row carrying its a11y position, or a
/// bounded management chunk. The standing paint and the
/// virtual window walk the same sequence, so section
/// order, positions and totals cannot drift between them.
enum HomeItem {
    Description {
        shown: String,
        expanded: bool,
        needs_toggle: bool,
    },
    Section(String),
    Caption(String),
    Group {
        id: (&'static str, usize),
        group: GroupRow,
        announcement: bool,
        subtitle: Option<String>,
        trailing: GroupTrailing,
        action: CommunitiesAction,
        position: usize,
        total: usize,
    },
    ArchiveToggle {
        open: bool,
    },
    Member {
        member: MemberRow,
        own_admin: bool,
        is_self: bool,
        position: usize,
        total: usize,
    },
    AndMore(String),
    Exit,
    Invite {
        link: Option<String>,
    },
    ManageHead,
    NoCandidates,
    SubgroupForm {
        name: String,
        pending: bool,
        focused: Option<Field>,
    },
    Danger,
}

fn home_items(props: &CommunitiesProps<'_>, community: &Community) -> Vec<HomeItem> {
    let locale = props.locale;
    let state = props.state;
    let admin_view = community.own_admin;
    let mut items = Vec::new();
    if let Some(description) =
        community.description.as_deref().map(str::trim).filter(|text| !text.is_empty())
    {
        let expanded = state.desc_expanded(&community.id);
        items.push(HomeItem::Description {
            shown: if expanded {
                description.to_owned()
            } else {
                collapsed_description(description)
            },
            expanded,
            needs_toggle: description_needs_toggle(description),
        });
    }
    // Groups you're in: the announcement group opens the
    // section (native files it here, not in a section of
    // its own), captioned with the chat-list note, then
    // the joined groups.
    items.push(HomeItem::Section(s("community.your_groups", locale).to_owned()));
    items.push(HomeItem::Caption(s("community.shown_in_chat_list", locale).to_owned()));
    let active = community.active_groups();
    if let Some(announcement) = &community.announcement {
        items.push(HomeItem::Group {
            id: ("communities-announcement", 0),
            group: announcement.clone(),
            announcement: true,
            subtitle: announcement.preview.clone(),
            trailing: GroupTrailing::Chat,
            action: CommunitiesAction::OpenChat(announcement.id.clone()),
            position: 1,
            total: 1 + active.len(),
        });
    }
    // The announcement row opens this set, so the joined
    // rows continue its numbering instead of restarting
    // at one with a smaller set size.
    let announcement_offset = usize::from(community.announcement.is_some());
    push_group_run(
        &mut items,
        &active,
        admin_view,
        0,
        announcement_offset,
        announcement_offset + active.len(),
    );
    // Archived subgroups sit behind the See archive
    // expander, the native partition: still the user's
    // groups, just filed away.
    let archived = community.archived_groups();
    if !archived.is_empty() {
        let open = state.archive_open(&community.id);
        items.push(HomeItem::ArchiveToggle { open });
        if open {
            push_group_run(&mut items, &archived, admin_view, 1000, 0, archived.len());
        }
    }
    // The member and management sections.
    if !community.members.is_empty() {
        items.push(HomeItem::Section(format!(
            "{} ({})",
            s("profile.members", locale),
            community.members.len()
        )));
        let shown = community.members.len().min(MEMBER_LIST_CAP);
        for (index, member) in community.members.iter().take(shown).enumerate() {
            items.push(HomeItem::Member {
                member: member.clone(),
                own_admin: community.own_admin,
                is_self: props.is_self(&member.address),
                position: index + 1,
                total: shown,
            });
        }
        if community.members.len() > shown {
            items.push(HomeItem::AndMore(sf(
                "profile.and_more",
                locale,
                "count",
                &(community.members.len() - shown).to_string(),
            )));
        }
    }
    if !community.own_admin {
        // Members can still leave; deactivation and the
        // rest of management are admin-only.
        items.push(HomeItem::Exit);
    } else {
        // Invite link: fetched on demand, like the group
        // dock's; copy and reset act on the last reported
        // link.
        items.push(HomeItem::Invite { link: community.invite_link.clone() });
        // Group management behind the pinned Add group
        // bar: native reaches group adding from that
        // action, not from a section always on the page.
        if state.add_group_open(&community.id) {
            items.push(HomeItem::ManageHead);
            if state.link_picker_open {
                if community.link_candidates.is_empty() {
                    items.push(HomeItem::NoCandidates);
                }
                for (index, candidate) in community.link_candidates.iter().enumerate() {
                    items.push(HomeItem::Group {
                        id: ("communities-candidate", index),
                        group: candidate.clone(),
                        announcement: false,
                        subtitle: candidate.preview.clone(),
                        trailing: GroupTrailing::LinkPill,
                        action: CommunitiesAction::LinkGroup(candidate.id.clone()),
                        position: index + 1,
                        total: community.link_candidates.len(),
                    });
                }
            }
            items.push(HomeItem::SubgroupForm {
                name: state.subgroup_name.clone(),
                pending: state.subgroup_pending,
                focused: state.focused,
            });
        }
        // Danger zone: deactivation and leaving are
        // confirmed in their sheets first.
        items.push(HomeItem::Danger);
    }
    // Groups of this community the user has not joined
    // yet: the row itself joins, no pill.
    if !community.other_groups.is_empty() {
        items.push(HomeItem::Section(s("community.other_groups", locale).to_owned()));
        for (index, group) in community.other_groups.iter().enumerate() {
            let joining = state.is_joining(&group.id);
            let subtitle = if joining {
                Some(sf("community.joining", locale, "name", &group.title))
            } else {
                member_line(group, locale).or_else(|| group.preview.clone())
            };
            items.push(HomeItem::Group {
                id: ("communities-joinable", index),
                group: group.clone(),
                announcement: false,
                subtitle,
                trailing: GroupTrailing::None,
                action: CommunitiesAction::JoinGroup(group.id.clone()),
                position: index + 1,
                total: community.other_groups.len(),
            });
        }
    }
    items
}

/// One run of joined-group rows: admins get the managed
/// row (a kebab carrying unlink), everyone else the
/// plain chat row. Shared by the active list and the
/// archive expander's list.
fn push_group_run(
    items: &mut Vec<HomeItem>,
    groups: &[&GroupRow],
    admin_view: bool,
    id_base: usize,
    position_offset: usize,
    total: usize,
) {
    for (index, group) in groups.iter().enumerate() {
        items.push(HomeItem::Group {
            id: ("communities-joined", id_base + index),
            group: (*group).clone(),
            announcement: false,
            subtitle: group.preview.clone(),
            trailing: if admin_view { GroupTrailing::Kebab } else { GroupTrailing::Chat },
            action: CommunitiesAction::OpenChat(group.id.clone()),
            position: position_offset + index + 1,
            total,
        });
    }
}

fn home_item<T: 'static>(
    theme: Theme,
    locale: Locale,
    item: &HomeItem,
    weak: &gpui::WeakEntity<T>,
    on_action: CommunitiesHandler<T>,
) -> AnyElement {
    let colors = theme.colors;
    match item {
        HomeItem::Description { shown, expanded, needs_toggle } => {
            let mut block = div()
                .px(px(theme.spacing.s4))
                .pt(px(theme.spacing.s3))
                .flex()
                .flex_col()
                .gap(px(theme.spacing.s1))
                .child(
                    div()
                        .text_size(px(theme.type_scale.body2))
                        .line_height(px(theme.type_scale.leading_body2))
                        .text_color(colors.text_secondary.gpui())
                        .child(shown.clone()),
                );
            if *needs_toggle {
                let label = s(
                    if *expanded { "community.show_less" } else { "community.read_more" },
                    locale,
                )
                .to_owned();
                let node = a11y::disclosure_button(label.clone(), *expanded);
                let toggle = div()
                    .id("communities-desc-toggle")
                    .min_h(px(40.0))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .text_size(px(theme.type_scale.body2))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.accent.gpui())
                    .child(label)
                    .on_click(crate::r#virtual::dispatch(
                        weak,
                        on_action,
                        CommunitiesAction::ToggleDescription,
                        false,
                    ));
                block = block.child(node.apply(toggle));
            }
            block.into_any_element()
        }
        HomeItem::Section(label) => section_label(theme, label.clone()).into_any_element(),
        HomeItem::Caption(text) => div()
            .px(px(theme.spacing.s4))
            .pb(px(theme.spacing.s1))
            .text_size(px(theme.type_scale.caption))
            .text_color(colors.text_faint.gpui())
            .child(text.clone())
            .into_any_element(),
        HomeItem::Group {
            id,
            group,
            announcement,
            subtitle,
            trailing,
            action,
            position,
            total,
        } => group_row(
            theme,
            locale,
            *id,
            group,
            *announcement,
            subtitle.clone(),
            *trailing,
            action.clone(),
            *position,
            *total,
            weak,
            on_action,
        )
        .into_any_element(),
        HomeItem::ArchiveToggle { open } => {
            let label = s("community.see_archive", locale).to_owned();
            let node = a11y::disclosure_button(label.clone(), *open);
            let expander = div()
                .id("communities-see-archive")
                .min_h(px(40.0))
                .px(px(theme.spacing.s4))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_search.gpui()))
                .child(icons::element(
                    if *open { Icon::ChevronUp } else { Icon::ChevronDown },
                    icons::SIZE_MENU,
                    colors.text_secondary,
                    false,
                ))
                .child(
                    div()
                        .text_size(px(theme.type_scale.body2))
                        .text_color(colors.text_secondary.gpui())
                        .child(label),
                )
                .on_click(crate::r#virtual::dispatch(
                    weak,
                    on_action,
                    CommunitiesAction::ToggleArchive,
                    false,
                ));
            node.apply(expander).into_any_element()
        }
        HomeItem::Member { member, own_admin, is_self, position, total } => member_row(
            theme, locale, member, *own_admin, *is_self, *position, *total, weak, on_action,
        )
        .into_any_element(),
        HomeItem::AndMore(text) => div()
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s2))
            .text_size(px(theme.type_scale.caption))
            .text_color(colors.text_faint.gpui())
            .child(text.clone())
            .into_any_element(),
        HomeItem::Exit => div()
            .px(px(theme.spacing.s4))
            .pt(px(theme.spacing.s4))
            .flex()
            .child(pill_button(
                theme,
                "communities-exit",
                s("profile.exit_community", locale).to_owned(),
                true,
                false,
                true,
                CommunitiesAction::AskExit,
                weak,
                on_action,
            ))
            .into_any_element(),
        HomeItem::Invite { link } => {
            let mut body = div()
                .flex()
                .flex_col()
                .child(section_label(theme, s("community.invite", locale).to_owned()));
            body = match link {
                Some(link) => body
                    .child(
                        div()
                            .px(px(theme.spacing.s4))
                            .pb(px(theme.spacing.s2))
                            .text_size(px(theme.type_scale.caption))
                            .text_color(colors.text_faint.gpui())
                            .child(link.clone()),
                    )
                    .child(
                        div()
                            .px(px(theme.spacing.s4))
                            .flex()
                            .gap(px(theme.spacing.s2))
                            .child(pill_button(
                                theme,
                                "communities-copy-invite",
                                s("profile.copy_link", locale).to_owned(),
                                true,
                                false,
                                false,
                                CommunitiesAction::CopyInvite(link.clone()),
                                weak,
                                on_action,
                            ))
                            .child(pill_button(
                                theme,
                                "communities-reset-invite",
                                s("profile.reset_link", locale).to_owned(),
                                true,
                                false,
                                false,
                                CommunitiesAction::ResetInvite,
                                weak,
                                on_action,
                            )),
                    ),
                None => body.child(div().px(px(theme.spacing.s4)).flex().child(pill_button(
                    theme,
                    "communities-show-invite",
                    s("profile.show_link", locale).to_owned(),
                    true,
                    false,
                    false,
                    CommunitiesAction::FetchInvite,
                    weak,
                    on_action,
                ))),
            };
            body.into_any_element()
        }
        HomeItem::ManageHead => div()
            .flex()
            .flex_col()
            .child(section_label(theme, s("community.manage_groups", locale).to_owned()))
            .child(div().px(px(theme.spacing.s4)).flex().child(pill_button(
                theme,
                "communities-link-group",
                s("community.link_group", locale).to_owned(),
                true,
                false,
                false,
                CommunitiesAction::ToggleLinkPicker,
                weak,
                on_action,
            )))
            .into_any_element(),
        HomeItem::NoCandidates => div()
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s3))
            .flex()
            .items_center()
            .gap(px(theme.spacing.s3))
            .child(icons::element(Icon::Group, icons::SIZE_LARGE, colors.text_faint, false))
            .child(
                div()
                    .flex_1()
                    .text_size(px(theme.type_scale.body2))
                    .line_height(px(theme.type_scale.leading_body2))
                    .text_color(colors.text_secondary.gpui())
                    .child(s("community.no_link_candidates", locale).to_owned()),
            )
            .into_any_element(),
        HomeItem::SubgroupForm { name, pending, focused } => div()
            .px(px(theme.spacing.s4))
            .pt(px(theme.spacing.s3))
            .flex()
            .flex_col()
            .gap(px(theme.spacing.s2))
            .child(text_field(
                theme,
                locale,
                "communities-subgroup-name",
                s("community.new_subgroup", locale).to_owned(),
                name,
                false,
                Field::SubgroupName,
                *focused,
                weak,
                on_action,
            ))
            .child(div().flex().child(pill_button(
                theme,
                "communities-create-subgroup",
                s("community.create_subgroup", locale).to_owned(),
                !pending && !name.trim().is_empty(),
                false,
                false,
                CommunitiesAction::SubmitSubgroup,
                weak,
                on_action,
            )))
            .into_any_element(),
        HomeItem::Danger => div()
            .px(px(theme.spacing.s4))
            .pt(px(theme.spacing.s5))
            .flex()
            .gap(px(theme.spacing.s2))
            .child(pill_button(
                theme,
                "communities-deactivate",
                s("community.deactivate", locale).to_owned(),
                true,
                false,
                true,
                CommunitiesAction::AskDeactivate,
                weak,
                on_action,
            ))
            .child(pill_button(
                theme,
                "communities-exit-admin",
                s("profile.exit_community", locale).to_owned(),
                true,
                false,
                true,
                CommunitiesAction::AskExit,
                weak,
                on_action,
            ))
            .into_any_element(),
    }
}

/// The community home body under its header. The bool
/// carries the same scroller contract as the overview:
/// past the virtualization line the flattened items ride
/// the variable height window, below it the standing
/// paint walks them in the panel scroll.
fn home_body<T: 'static>(
    props: &CommunitiesProps<'_>,
    community: &Community,
    cx: &mut Context<T>,
    on_action: CommunitiesHandler<T>,
) -> (Div, bool) {
    let theme = props.theme;
    let locale = props.locale;
    let weak = cx.entity().downgrade();
    let items = home_items(props, community);
    if crate::r#virtual::virtualizes(items.len()) {
        let items: std::rc::Rc<[HomeItem]> = items.into();
        // Keyed by community: another home opens at the
        // top; the revision remeasures the same-length
        // changes (description expanded above all).
        let revision = (
            props.state.desc_expanded(&community.id),
            props.state.archive_open(&community.id),
            props.state.add_group_open(&community.id),
            props.state.link_picker_open,
            community.description.as_deref(),
            community.invite_link.is_some(),
            community
                .groups
                .iter()
                .chain(community.other_groups.iter())
                .map(|group| group.id.as_str())
                .collect::<Vec<_>>(),
            community.members.iter().map(|member| member.address.as_str()).collect::<Vec<_>>(),
            props.state.joining_groups.clone(),
        );
        props.state.home_scroll.sync_keyed(items.len(), community.id.as_str(), revision);
        let body = div().flex_1().min_h(px(0.0)).child(
            gpui::list(props.state.home_scroll.state(), move |index, _window, _app| {
                home_item(theme, locale, &items[index], &weak, on_action)
            })
            .size_full(),
        );
        return (body, true);
    }
    let mut body = div().flex().flex_col();
    for item in &items {
        body = body.child(home_item(theme, locale, item, &weak, on_action));
    }
    (body, false)
}

// ----------------------------------------------------------------
// Create page
// ----------------------------------------------------------------

/// The New community page: photo step, name,
/// description, the two native notes, Cancel and Create
/// community. The photo step paints only with a backend
/// behind it, the egui rule; in the demo the form stands
/// without it.
fn create_body<T: 'static>(
    props: &CommunitiesProps<'_>,
    cx: &mut Context<T>,
    on_action: CommunitiesHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let state = props.state;
    let mut body = div()
        .px(px(theme.spacing.s4))
        .pt(px(theme.spacing.s3))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s3));
    if props.live_mode {
        let label = s("community.add_photo", locale).to_owned();
        let node = a11y::button(label.clone());
        let disc: AnyElement = match props.create_photo {
            Some(source) => avatar(theme, "", Some(source), CREATE_PHOTO),
            None => div()
                .size(px(CREATE_PHOTO))
                .flex_none()
                .rounded_full()
                .bg(colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element(
                    Icon::PhotoCamera,
                    icons::SIZE_LARGE,
                    colors.text_secondary,
                    false,
                ))
                .into_any_element(),
        };
        let step = div()
            .id("communities-create-photo")
            .flex()
            .flex_col()
            .items_center()
            .gap(px(theme.spacing.s1))
            .cursor_pointer()
            .child(disc)
            .child(
                div()
                    .text_size(px(theme.type_scale.caption))
                    .text_color(colors.accent.gpui())
                    .child(label),
            )
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, CommunitiesAction::PickCreatePhoto, cx);
            }));
        body = body.child(node.apply(step));
    }
    body = body
        .child(text_field(
            theme,
            locale,
            "communities-create-name",
            s("community.name_label", locale).to_owned(),
            &state.create_name,
            false,
            Field::CreateName,
            state.focused,
            &cx.entity().downgrade(),
            on_action,
        ))
        .child(text_field(
            theme,
            locale,
            "communities-create-description",
            s("community.description_label", locale).to_owned(),
            &state.create_description,
            true,
            Field::CreateDescription,
            state.focused,
            &cx.entity().downgrade(),
            on_action,
        ));
    for (icon, key) in [
        (Icon::Megaphone, "community.create_note_announcements"),
        (Icon::Group, "community.create_note_groups"),
    ] {
        body = body.child(
            div()
                .flex()
                .items_start()
                .gap(px(theme.spacing.s2))
                .child(icons::element(icon, icons::SIZE_ROW, colors.text_faint, false))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(theme.type_scale.caption))
                        .line_height(px(theme.type_scale.leading_caption))
                        .text_color(colors.text_secondary.gpui())
                        .child(s(key, locale).to_owned()),
                ),
        );
    }
    if let Some(error) = &state.create_error {
        body = body.child(error_line(theme, locale, error));
    }
    body.child(
        div()
            .pt(px(theme.spacing.s5))
            .flex()
            .items_center()
            .justify_between()
            .child(pill_button(
                theme,
                "communities-create-cancel",
                s("common.cancel", locale).to_owned(),
                !state.create_pending,
                false,
                false,
                CommunitiesAction::Back,
                &cx.entity().downgrade(),
                on_action,
            ))
            .child(pill_button(
                theme,
                "communities-create-submit",
                s("community.create", locale).to_owned(),
                !state.create_pending,
                true,
                false,
                CommunitiesAction::SubmitCreate,
                &cx.entity().downgrade(),
                on_action,
            )),
    )
}

// ----------------------------------------------------------------
// Sheets
// ----------------------------------------------------------------

/// A dialog sheet over the panel: scrim, centered card
/// at the dialog radius, title row with the close
/// control. The X closes; Escape and backdrop dismissal
/// are the shell's, through the same CloseSheet action.
fn sheet<T: 'static>(
    props: &CommunitiesProps<'_>,
    title: String,
    alert: bool,
    body: AnyElement,
    cx: &mut Context<T>,
    on_action: CommunitiesHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let node = if alert { a11y::alert_dialog(title.clone()) } else { a11y::dialog(title.clone()) };
    let card = div()
        .id("communities-sheet-card")
        .w(px(392.0))
        .max_h(px(640.0))
        .flex()
        .flex_col()
        .rounded(px(theme.radius.dialog))
        .bg(colors.popup.gpui())
        .shadow_lg()
        .child(
            div()
                .px(px(theme.spacing.s6))
                .pt(px(theme.spacing.s6))
                .pb(px(theme.spacing.s2))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(theme.spacing.s3))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.dialog_title))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_primary.gpui())
                        .child(title),
                )
                .child(icon_button(
                    theme,
                    ("communities-sheet-close", 0),
                    Icon::X,
                    s("common.close", props.locale).to_owned(),
                    colors.text_secondary,
                    CommunitiesAction::CloseSheet,
                    &cx.entity().downgrade(),
                    on_action,
                )),
        )
        .child(
            div()
                .id("communities-sheet-scroll")
                .overflow_y_scroll()
                .px(px(theme.spacing.s6))
                .pb(px(theme.spacing.s6))
                .flex()
                .flex_col()
                .child(body),
        );
    div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(colors.modal_backdrop.gpui())
        .child(node.apply(card))
}

/// One menu row: glyph, label, whole row tappable.
#[allow(clippy::too_many_arguments)]
fn menu_row<T: 'static>(
    props: &CommunitiesProps<'_>,
    id: (&'static str, usize),
    icon: Icon,
    label: String,
    danger: bool,
    action: CommunitiesAction,
    cx: &mut Context<T>,
    on_action: CommunitiesHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let node = a11y::menu_item(label.clone(), false);
    let ink = if danger { colors.danger } else { colors.text_primary };
    let row = div()
        .id(id)
        .min_h(px(48.0))
        .px(px(theme.spacing.s3))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .rounded(px(theme.radius.micro))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(icons::element(icon, icons::SIZE_MENU, ink, false))
        .child(
            div().flex_1().text_size(px(theme.type_scale.body)).text_color(ink.gpui()).child(label),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }));
    div().child(node.apply(row))
}

/// The invite preview card: photo or tile, name, member
/// count, description and creator, in that order. It
/// paints only for the exact link typed.
fn join_preview_card(props: &CommunitiesProps<'_>, preview: &InvitePreview) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let leading: AnyElement = if preview.community {
        community_tile(theme, &preview.title, preview.photo.as_ref(), 44.0)
    } else {
        avatar_kind(
            theme,
            &preview.title,
            crate::avatar::AvatarKind::Group,
            preview.photo.as_ref(),
            44.0,
        )
    };
    let mut card = div()
        .p(px(theme.spacing.s3))
        .rounded(px(theme.radius.panel))
        .bg(colors.bg_panel_alt.gpui())
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s2))
        .child(
            div().flex().items_center().gap(px(theme.spacing.s3)).child(leading).child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing.half))
                    .child(
                        div()
                            .overflow_hidden()
                            .truncate()
                            .text_size(px(theme.type_scale.body2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text_primary.gpui())
                            .child(preview.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(theme.type_scale.caption))
                            .text_color(colors.text_secondary.gpui())
                            .child(sf(
                                "groups.join_preview_members",
                                locale,
                                "count",
                                &preview.member_count.to_string(),
                            )),
                    ),
            ),
        );
    if let Some(description) =
        preview.description.as_deref().map(str::trim).filter(|text| !text.is_empty())
    {
        card = card.child(
            div()
                .text_size(px(theme.type_scale.caption))
                .line_height(px(theme.type_scale.leading_caption))
                .text_color(colors.text_secondary.gpui())
                .child(description.to_owned()),
        );
    }
    if let Some(creator) = &preview.creator_label {
        card = card.child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_faint.gpui())
                .child(sf("groups.join_preview_creator", locale, "name", creator)),
        );
    }
    card
}

/// The Join group dialog: one invite link field, the
/// checking line, the preview card and the inline error
/// in that order, then Cancel and the two-step primary.
fn join_sheet<T: 'static>(
    props: &CommunitiesProps<'_>,
    cx: &mut Context<T>,
    on_action: CommunitiesHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let state = props.state;
    let mut body = div().flex().flex_col().gap(px(theme.spacing.s3));
    if !props.live_mode {
        body = body.child(
            div()
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .text_color(colors.text_secondary.gpui())
                .child(s("groups.join_live_only", locale).to_owned()),
        );
    }
    body = body.child(text_field(
        theme,
        locale,
        "communities-join-link",
        s("groups.join_label", locale).to_owned(),
        &state.join_link,
        false,
        Field::JoinLink,
        state.focused,
        &cx.entity().downgrade(),
        on_action,
    ));
    if state.join_preview_pending() {
        let node = a11y::status(s("groups.join_preview_checking", locale).to_owned());
        body = body.child(
            node.apply(
                div()
                    .id("communities-join-checking")
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s2))
                    .child(icons::element(
                        Icon::Update,
                        icons::SIZE_ROW,
                        colors.text_secondary,
                        false,
                    ))
                    .child(
                        div()
                            .text_size(px(theme.type_scale.body2))
                            .text_color(colors.text_secondary.gpui())
                            .child(s("groups.join_preview_checking", locale).to_owned()),
                    ),
            ),
        );
    }
    if state.join_preview_showing() {
        if let Some(preview) = &state.join_preview {
            body = body.child(join_preview_card(props, preview));
        }
    }
    if let Some(error) = &state.join_error {
        body = body.child(error_line(theme, locale, error));
    }
    body = body.child(
        div()
            .pt(px(theme.spacing.s2))
            .flex()
            .items_center()
            .justify_between()
            .child(pill_button(
                theme,
                "communities-join-cancel",
                s("common.cancel", locale).to_owned(),
                !state.join_pending,
                false,
                false,
                CommunitiesAction::CloseSheet,
                &cx.entity().downgrade(),
                on_action,
            ))
            .child(pill_button(
                theme,
                "communities-join-submit",
                s(state.join_primary_key(), locale).to_owned(),
                props.live_mode && !state.join_pending,
                true,
                false,
                CommunitiesAction::SubmitJoinLink,
                &cx.entity().downgrade(),
                on_action,
            )),
    );
    sheet(
        props,
        s("groups.join_title", locale).to_owned(),
        false,
        body.into_any_element(),
        cx,
        on_action,
    )
}

/// A confirmation sheet: body line, Cancel and the
/// confirming pill.
#[allow(clippy::too_many_arguments)]
fn confirm_sheet<T: 'static>(
    props: &CommunitiesProps<'_>,
    title: String,
    body_text: Option<String>,
    confirm_label: String,
    action: CommunitiesAction,
    cx: &mut Context<T>,
    on_action: CommunitiesHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let mut body = div().flex().flex_col().gap(px(theme.spacing.s3));
    if let Some(text) = body_text {
        body = body.child(
            div()
                .text_size(px(theme.type_scale.dialog_body))
                .line_height(px(theme.type_scale.leading_body))
                .text_color(colors.text_secondary.gpui())
                .child(text),
        );
    }
    body = body.child(
        div()
            .pt(px(theme.spacing.s2))
            .flex()
            .items_center()
            .justify_between()
            .child(pill_button(
                theme,
                "communities-confirm-cancel",
                s("common.cancel", locale).to_owned(),
                true,
                false,
                false,
                CommunitiesAction::CloseSheet,
                &cx.entity().downgrade(),
                on_action,
            ))
            .child(pill_button(
                theme,
                "communities-confirm-submit",
                confirm_label,
                true,
                true,
                true,
                action,
                &cx.entity().downgrade(),
                on_action,
            )),
    );
    sheet(props, title, true, body.into_any_element(), cx, on_action)
}

fn render_sheet<T: 'static>(
    props: &CommunitiesProps<'_>,
    cx: &mut Context<T>,
    on_action: CommunitiesHandler<T>,
) -> Option<Div> {
    let locale = props.locale;
    match &props.state.sheet {
        Sheet::None => None,
        Sheet::JoinLink => Some(join_sheet(props, cx, on_action)),
        Sheet::GroupMenu { group_id } => {
            let community = props.open_community()?;
            let group = community.groups.iter().find(|g| &g.id == group_id)?;
            let body = div().flex().flex_col().child(menu_row(
                props,
                ("communities-group-menu", 0),
                Icon::Delete,
                s("community.unlink_group", locale).to_owned(),
                true,
                CommunitiesAction::AskUnlink {
                    group_id: group.id.clone(),
                    name: group.title.clone(),
                },
                cx,
                on_action,
            ));
            Some(sheet(props, group.title.clone(), false, body.into_any_element(), cx, on_action))
        }
        Sheet::MemberMenu { address } => {
            let community = props.open_community()?;
            let member = community.members.iter().find(|m| &m.address == address)?;
            let (label_key, op) = if member.admin {
                ("profile.remove_admin", MemberOp::Demote)
            } else {
                ("profile.make_admin", MemberOp::Promote)
            };
            let body = div()
                .flex()
                .flex_col()
                .child(menu_row(
                    props,
                    ("communities-member-menu", 0),
                    Icon::Shield,
                    s(label_key, locale).to_owned(),
                    false,
                    CommunitiesAction::MemberOp { address: member.address.clone(), op },
                    cx,
                    on_action,
                ))
                .child(menu_row(
                    props,
                    ("communities-member-menu", 1),
                    Icon::Delete,
                    s("community.remove_from_community", locale).to_owned(),
                    true,
                    CommunitiesAction::AskRemoveMember {
                        address: member.address.clone(),
                        name: member.label.clone(),
                    },
                    cx,
                    on_action,
                ));
            Some(sheet(props, member.label.clone(), false, body.into_any_element(), cx, on_action))
        }
        Sheet::ConfirmUnlink { .. }
        | Sheet::ConfirmRemoveMember { .. }
        | Sheet::ConfirmDeactivate
        | Sheet::ConfirmExit => {
            let community_name =
                props.open_community().map_or_else(String::new, |c| c.name.clone());
            let (title, body, confirm_label) =
                props.state.sheet.confirm_text(locale, &community_name)?;
            let action = match &props.state.sheet {
                Sheet::ConfirmUnlink { group_id, .. } => {
                    CommunitiesAction::UnlinkGroup(group_id.clone())
                }
                Sheet::ConfirmRemoveMember { address, .. } => {
                    CommunitiesAction::RemoveMember(address.clone())
                }
                Sheet::ConfirmDeactivate => CommunitiesAction::Deactivate,
                _ => CommunitiesAction::ExitCommunity,
            };
            Some(confirm_sheet(props, title, body, confirm_label, action, cx, on_action))
        }
    }
}

// ----------------------------------------------------------------
// Panel render
// ----------------------------------------------------------------

/// Panel header. Overview: title and, while any
/// community stands, the outline plus at the right edge
/// (the empty state carries no create door). Home: back,
/// the tile, name and group-count line. Create: back
/// and the page title.
fn panel_header<T: 'static>(
    props: &CommunitiesProps<'_>,
    cx: &mut Context<T>,
    on_action: CommunitiesHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    match &props.state.page {
        Page::Home { .. } => {
            let Some(community) = props.open_community() else {
                // The community vanished under the home:
                // paint the plain title and let the caller
                // close it through
                // `note_community_vanished`.
                return div()
                    .px(px(theme.spacing.s4))
                    .pt(px(theme.spacing.s4))
                    .pb(px(theme.spacing.s2))
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s2))
                    .child(icon_button(
                        theme,
                        ("communities-back", 0),
                        Icon::ChevronLeft,
                        s("common.back", locale).to_owned(),
                        colors.text_primary,
                        CommunitiesAction::Back,
                        &cx.entity().downgrade(),
                        on_action,
                    ))
                    .child(
                        div()
                            .text_size(px(theme.type_scale.heading))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text_primary.gpui())
                            .child(s("communities.title", locale).to_owned()),
                    );
            };
            div()
                .px(px(theme.spacing.s4))
                .pt(px(theme.spacing.s3))
                .pb(px(theme.spacing.s2))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s2))
                .child(icon_button(
                    theme,
                    ("communities-back", 0),
                    Icon::ChevronLeft,
                    s("common.back", locale).to_owned(),
                    colors.text_primary,
                    CommunitiesAction::Back,
                    &cx.entity().downgrade(),
                    on_action,
                ))
                .child(community_tile(theme, &community.name, community.photo.as_ref(), TILE))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .gap(px(theme.spacing.half))
                        .child(
                            div()
                                .overflow_hidden()
                                .truncate()
                                .text_size(px(theme.type_scale.heading))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.text_primary.gpui())
                                .child(community.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(theme.type_scale.caption))
                                .text_color(colors.text_faint.gpui())
                                .child(community.subtitle(locale)),
                        ),
                )
                .child(icon_button(
                    theme,
                    ("communities-join-link", 0),
                    Icon::Link,
                    s("groups.join_title", locale).to_owned(),
                    colors.text_secondary,
                    CommunitiesAction::OpenJoinLink,
                    &cx.entity().downgrade(),
                    on_action,
                ))
        }
        Page::Overview | Page::Create => {
            let title_key = props.state.page.title_key().unwrap_or("communities.title");
            let mut row = div()
                .px(px(theme.spacing.s4))
                .pt(px(theme.spacing.s4))
                .pb(px(theme.spacing.s2))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s2));
            if matches!(props.state.page, Page::Create) {
                row = row.child(icon_button(
                    theme,
                    ("communities-back", 0),
                    Icon::ChevronLeft,
                    s("common.back", locale).to_owned(),
                    colors.text_primary,
                    CommunitiesAction::Back,
                    &cx.entity().downgrade(),
                    on_action,
                ));
            }
            row = row.child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .truncate()
                    .text_size(px(theme.type_scale.heading))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text_primary.gpui())
                    .child(s(title_key, locale).to_owned()),
            );
            if matches!(props.state.page, Page::Overview) && !props.communities.is_empty() {
                // The outline plus circle, the native
                // create door beside the title.
                let label = s("community.new", locale).to_owned();
                let node = a11y::button(label);
                let plus = div()
                    .id("communities-header-plus")
                    .size(px(40.0))
                    .flex_none()
                    .rounded_full()
                    .border_1()
                    .border_color(colors.border.gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|style| style.bg(colors.bg_search.gpui()))
                    .child(icons::element(Icon::Plus, icons::SIZE_MENU, colors.text_primary, false))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, CommunitiesAction::OpenCreate, cx);
                    }));
                row = row
                    .child(icon_button(
                        theme,
                        ("communities-join-link", 0),
                        Icon::Link,
                        s("groups.join_title", locale).to_owned(),
                        colors.text_secondary,
                        CommunitiesAction::OpenJoinLink,
                        &cx.entity().downgrade(),
                        on_action,
                    ))
                    .child(node.apply(plus));
            }
            row
        }
    }
}

/// The pinned Add group bar under the home, admins only:
/// the native placement, outside the scroll.
fn add_group_bar<T: 'static>(
    props: &CommunitiesProps<'_>,
    cx: &mut Context<T>,
    on_action: CommunitiesHandler<T>,
) -> Option<Div> {
    let community = props.open_community()?;
    if !community.own_admin {
        return None;
    }
    let theme = props.theme;
    Some(
        div()
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s2_5))
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.colors.bg_panel.gpui())
            .border_t_1()
            .border_color(theme.colors.border.gpui())
            .child(pill_button(
                theme,
                "communities-add-group",
                format!("+ {}", s("community.add_group", props.locale)),
                true,
                true,
                false,
                CommunitiesAction::ToggleAddGroup,
                &cx.entity().downgrade(),
                on_action,
            )),
    )
}

/// The Communities panel: header, the open page, the
/// pinned Add group bar on an admin home, and whichever
/// sheet stands above. The caller places it as the left
/// panel (440pt) or the portrait pane.
pub fn render<T: 'static>(
    props: &CommunitiesProps<'_>,
    cx: &mut Context<T>,
    on_action: CommunitiesHandler<T>,
) -> Div {
    let theme = props.theme;
    let (body, virtualized): (AnyElement, bool) = match &props.state.page {
        Page::Overview => {
            let (body, virtualized) = overview_body(props, cx, on_action);
            (body.into_any_element(), virtualized)
        }
        Page::Create => (create_body(props, cx, on_action).into_any_element(), false),
        Page::Home { .. } => match props.open_community() {
            Some(community) => {
                let (body, virtualized) = home_body(props, community, cx, on_action);
                (body.into_any_element(), virtualized)
            }
            None => (loading_rows(theme, 5).into_any_element(), false),
        },
    };
    let mut panel = div()
        .relative()
        .w(px(WIDTH))
        .h_full()
        .flex()
        .flex_col()
        .bg(theme.colors.bg_panel.gpui())
        .text_color(theme.colors.text_primary.gpui())
        .child(panel_header(props, cx, on_action));
    // Record the page identity at any count, so a home
    // that virtualized still breaks the standing key:
    // coming back below the line to another community
    // opens at the top, never at a stale offset.
    props.state.standing_scroll.reset_for(match &props.state.page {
        Page::Overview => ("communities-overview", ""),
        Page::Create => ("communities-create", ""),
        Page::Home { community_id } => ("communities-home", community_id.as_str()),
    });
    // A virtualized body owns its scroller; wrapping it
    // in the panel scroll would nest two scrollers and
    // paint the window at content height.
    panel = if virtualized {
        panel.child(body)
    } else {
        // Below the line the standing paint scrolls here
        // on the keyed handle above.
        panel.child(
            div()
                .id("communities-scroll")
                .flex_1()
                .overflow_y_scroll()
                .track_scroll(props.state.standing_scroll.handle())
                .flex()
                .flex_col()
                .pb(px(theme.spacing.s6))
                .child(body),
        )
    };
    if matches!(props.state.page, Page::Home { .. }) {
        if let Some(bar) = add_group_bar(props, cx, on_action) {
            panel = panel.child(bar);
        }
    }
    if let Some(sheet) = render_sheet(props, cx, on_action) {
        panel = panel.child(sheet);
    }
    panel
}

// ----------------------------------------------------------------
// Tests
// ----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn group(id: &str, archived: bool) -> GroupRow {
        GroupRow {
            id: id.to_owned(),
            title: format!("Group {id}"),
            preview: Some("preview".to_owned()),
            time: "18:42".to_owned(),
            unread: 0,
            mentions: 0,
            muted: false,
            pinned: false,
            archived,
            member_count: Some(12),
            photo: None,
        }
    }

    fn community() -> Community {
        Community {
            id: "c1".to_owned(),
            name: "Weekend".to_owned(),
            description: None,
            photo: None,
            announcement: Some(group("ann", false)),
            groups: vec![
                group("g1", false),
                group("g2", false),
                group("g3", false),
                group("g4", true),
            ],
            other_groups: vec![group("g5", false)],
            members: Vec::new(),
            own_admin: false,
            invite_link: None,
            link_candidates: Vec::new(),
        }
    }

    #[test]
    fn overview_snapshot_keeps_preview_and_see_all_gate() {
        let mut full = community();
        full.groups = (0..50).map(|i| group(&format!("g{i}"), i % 7 == 6)).collect();
        full.members = vec![MemberRow {
            address: "a".to_owned(),
            label: "A".to_owned(),
            detail: None,
            admin: false,
            member_label: None,
            photo: None,
        }];
        let slim = overview_snapshot(&full);
        let preview: Vec<&str> = slim.preview_groups().iter().map(|g| g.id.as_str()).collect();
        let full_preview: Vec<&str> = full.preview_groups().iter().map(|g| g.id.as_str()).collect();
        assert_eq!(preview, full_preview);
        assert_eq!(slim.has_more_groups(), full.has_more_groups());
        assert!(slim.members.is_empty());
        assert!(slim.groups.len() <= INLINE_GROUP_PREVIEW + 1);
    }

    #[test]
    fn overview_children_fit_inside_the_panel() {
        // 440 panel, 36 indent, 16 inset: children get 388
        // and the indent plus children exactly fill the
        // panel, so no trailing slot can clip.
        assert_eq!(overview_child_width(WIDTH, 16.0), 388.0);
        assert_eq!(CHILD_INDENT + 16.0 + overview_child_width(WIDTH, 16.0), WIDTH);
        assert_eq!(overview_child_width(40.0, 16.0), 0.0);
    }

    #[test]
    fn strings_resolve_core_first_and_local_tables_stay_sorted() {
        for table in [EN, ID] {
            assert!(
                table.windows(2).all(|pair| pair[0].0 < pair[1].0),
                "local tables stay sorted for binary search"
            );
        }
        assert_eq!(EN.len(), ID.len(), "both locales carry the same keys");
        for ((en_key, _), (id_key, _)) in EN.iter().zip(ID.iter()) {
            assert_eq!(en_key, id_key, "key order matches across locales");
            assert!(
                i18n::try_t(en_key, Locale::En).is_none(),
                "{en_key} must not live in both the central catalog and here"
            );
            assert_ne!(s(en_key, Locale::En), *en_key);
            assert_ne!(s(en_key, Locale::Id), *en_key);
        }
        assert_eq!(s("communities.title", Locale::Id), "Komunitas");
        assert_eq!(s("community.your_groups", Locale::En), "Groups you're in");
        assert_eq!(s("community.your_groups", Locale::Id), "Grup yang Anda ikuti");
        assert_eq!(s("no.such.key", Locale::En), "no.such.key");
        assert_eq!(sf("community.subtitle", Locale::En, "count", "4"), "Community \u{b7} 4 groups");
    }

    #[test]
    fn preview_partitions_active_archived_and_joinable() {
        let community = community();
        assert_eq!(community.total_groups(), 5);
        assert_eq!(community.active_groups().len(), 3);
        assert_eq!(community.archived_groups().len(), 1);
        assert_eq!(community.preview_groups().len(), INLINE_GROUP_PREVIEW);
        assert!(community.has_more_groups());
        let mut small = community.clone();
        small.groups.truncate(2);
        assert!(!small.has_more_groups());
        assert_eq!(community.subtitle(Locale::Id), "Komunitas \u{b7} 5 grup");
    }

    #[test]
    fn description_collapses_on_a_word_boundary() {
        assert_eq!(collapsed_description("short"), "short");
        assert!(!description_needs_toggle("short"));
        let long = "word ".repeat(60);
        assert!(description_needs_toggle(&long));
        let collapsed = collapsed_description(&long);
        assert!(collapsed.ends_with('…'));
        assert!(collapsed.chars().count() <= DESC_COLLAPSED_CHARS + 1);
        assert!(!collapsed.contains("  "));
    }

    #[test]
    fn same_account_folds_device_and_domain() {
        assert!(same_account("123:4@lid", "123@s.whatsapp.net"));
        assert!(same_account("123@lid", "123@lid"));
        assert!(!same_account("123@lid", "124@lid"));
        assert!(!same_account("", ""));
    }

    #[test]
    fn member_line_never_guesses_a_count() {
        let mut row = group("g", false);
        assert_eq!(member_line(&row, Locale::En).as_deref(), Some("12 members"));
        row.member_count = None;
        assert_eq!(member_line(&row, Locale::En), None);
    }

    #[test]
    fn navigation_and_expanders_settle_locally() {
        let mut state = CommunitiesState::default();
        assert!(state.apply(CommunitiesAction::OpenHome("c1".to_owned())));
        assert_eq!(state.open_community_id(), Some("c1"));
        assert!(state.apply(CommunitiesAction::ToggleDescription));
        assert!(state.desc_expanded("c1"));
        assert!(state.apply(CommunitiesAction::ToggleDescription));
        assert!(!state.desc_expanded("c1"));
        assert!(state.apply(CommunitiesAction::ToggleArchive));
        assert!(state.archive_open("c1"));
        assert!(!state.archive_open("other"));
        assert!(state.apply(CommunitiesAction::ToggleAddGroup));
        assert!(state.add_group_open("c1"));
        assert!(state.apply(CommunitiesAction::ToggleLinkPicker));
        assert!(state.link_picker_open);
        assert!(state.apply(CommunitiesAction::ToggleAddGroup));
        assert!(!state.add_group_open("c1"));
        assert!(!state.link_picker_open, "closing Add group closes the picker");
        assert!(state.apply(CommunitiesAction::Back));
        assert_eq!(state.page, Page::Overview);
    }

    #[test]
    fn create_guard_eats_blank_and_double_presses() {
        let mut state = CommunitiesState::default();
        assert!(state.apply(CommunitiesAction::OpenCreate));
        assert!(state.apply(CommunitiesAction::SubmitCreate));
        assert_eq!(state.create_error.as_deref(), Some("community.name_required"));
        state.create_name = "  Weekend  ".to_owned();
        state.create_description = "  plans  ".to_owned();
        assert_eq!(state.create_draft(), Some(("Weekend".to_owned(), Some("plans".to_owned()))));
        assert!(!state.apply(CommunitiesAction::SubmitCreate));
        assert!(state.create_pending);
        assert!(state.apply(CommunitiesAction::SubmitCreate), "double press waits");
        state.note_create_failed("server said no".to_owned());
        assert!(!state.create_pending);
        assert_eq!(state.create_name, "  Weekend  ", "draft stands for retry");
        assert!(!state.apply(CommunitiesAction::SubmitCreate));
        state.note_create_settled();
        assert_eq!(state.page, Page::Overview);
        assert!(state.create_name.is_empty());
    }

    #[test]
    fn join_link_is_two_step_and_dedupes() {
        let mut state = CommunitiesState::default();
        assert!(state.apply(CommunitiesAction::OpenJoinLink));
        assert_eq!(state.join_primary_key(), "groups.join_preview_action");
        assert!(state.apply(CommunitiesAction::SubmitJoinLink));
        assert_eq!(state.join_error.as_deref(), Some("groups.join_empty"));
        state.join_link = "https://chat.whatsapp.com/abc".to_owned();
        assert!(!state.apply(CommunitiesAction::SubmitJoinLink));
        assert!(state.join_preview_pending());
        assert!(
            state.apply(CommunitiesAction::SubmitJoinLink),
            "preview in flight eats the second press"
        );
        state.note_join_preview(InvitePreview {
            link: "https://chat.whatsapp.com/abc".to_owned(),
            title: "Weekend".to_owned(),
            member_count: 42,
            description: None,
            creator_label: None,
            photo: None,
            community: true,
        });
        assert!(state.join_preview_showing());
        assert_eq!(state.join_primary_key(), "groups.join");
        assert!(!state.apply(CommunitiesAction::SubmitJoinLink));
        assert!(state.join_pending);
        assert!(state.apply(CommunitiesAction::SubmitJoinLink));
        state.note_join_settled();
        assert_eq!(state.sheet, Sheet::None);
        assert!(state.join_link.is_empty());
        assert!(state.join_preview.is_none());
    }

    #[test]
    fn stale_preview_never_paints_or_joins() {
        let mut state = CommunitiesState {
            join_link: "https://chat.whatsapp.com/new".to_owned(),
            join_preview_pending: Some("https://chat.whatsapp.com/old".to_owned()),
            ..CommunitiesState::default()
        };
        state.note_join_preview(InvitePreview {
            link: "https://chat.whatsapp.com/old".to_owned(),
            title: "Old".to_owned(),
            member_count: 1,
            description: None,
            creator_label: None,
            photo: None,
            community: false,
        });
        assert!(!state.join_preview_showing());
        assert!(state.join_preview.is_none());
        assert!(state.join_preview_pending.is_none());
        // Editing the link after a preview drops back to
        // the preview step for the new link.
        state.join_preview = Some(InvitePreview {
            link: "https://chat.whatsapp.com/new".to_owned(),
            title: "New".to_owned(),
            member_count: 2,
            description: None,
            creator_label: None,
            photo: None,
            community: false,
        });
        assert!(state.join_preview_showing());
        state.join_link = "https://chat.whatsapp.com/other".to_owned();
        assert!(!state.join_preview_showing());
        assert_eq!(state.join_primary_key(), "groups.join_preview_action");
    }

    #[test]
    fn group_join_guard_and_settle() {
        let mut state = CommunitiesState::default();
        assert!(!state.apply(CommunitiesAction::JoinGroup("g5".to_owned())));
        assert!(state.is_joining("g5"));
        assert!(state.apply(CommunitiesAction::JoinGroup("g5".to_owned())));
        state.note_group_join_settled("g5");
        assert!(!state.is_joining("g5"));
    }

    #[test]
    fn destructive_taps_ask_first_then_hand_back() {
        let mut state = CommunitiesState::default();
        assert!(state.apply(CommunitiesAction::OpenHome("c1".to_owned())));
        assert!(state.apply(CommunitiesAction::OpenGroupMenu("g1".to_owned())));
        assert!(state.apply(CommunitiesAction::AskUnlink {
            group_id: "g1".to_owned(),
            name: "Group g1".to_owned(),
        }));
        assert!(matches!(state.sheet, Sheet::ConfirmUnlink { .. }));
        assert!(!state.apply(CommunitiesAction::UnlinkGroup("g1".to_owned())));
        assert_eq!(state.sheet, Sheet::None);
        assert!(state.apply(CommunitiesAction::AskDeactivate));
        assert!(!state.apply(CommunitiesAction::Deactivate));
        assert!(state.apply(CommunitiesAction::AskExit));
        assert!(!state.apply(CommunitiesAction::ExitCommunity));
        assert!(state.apply(CommunitiesAction::OpenMemberMenu("123@lid".to_owned())));
        assert!(!state.apply(CommunitiesAction::MemberOp {
            address: "123@lid".to_owned(),
            op: MemberOp::Promote,
        }));
        assert_eq!(state.sheet, Sheet::None);
    }

    #[test]
    fn confirmation_texts_name_their_target_in_both_locales() {
        // Leaving rides the leave-group confirmation
        // whole and removing a member confirms with the
        // plain Remove pill, the egui confirm modal's
        // words; unlink and deactivate stand beside them
        // so the whole family stays locked.
        let exit = Sheet::ConfirmExit;
        let (title, body, label) = exit.confirm_text(Locale::En, "City Club").unwrap();
        assert_eq!(title, "Exit City Club?");
        assert_eq!(
            body.as_deref(),
            Some("You will no longer be able to send or receive messages in this group.")
        );
        assert_eq!(label, "Exit");
        let (title, body, label) = exit.confirm_text(Locale::Id, "City Club").unwrap();
        assert_eq!(title, "Keluar dari City Club?");
        assert_eq!(
            body.as_deref(),
            Some("Anda tidak akan dapat lagi mengirim atau menerima pesan di grup ini.")
        );
        assert_eq!(label, "Keluar");
        let remove =
            Sheet::ConfirmRemoveMember { address: "123@lid".to_owned(), name: "Ava".to_owned() };
        let (title, body, label) = remove.confirm_text(Locale::En, "City Club").unwrap();
        assert_eq!(title, "Remove Ava from City Club?");
        assert_eq!(body, None);
        assert_eq!(label, "Remove");
        let (title, _, label) = remove.confirm_text(Locale::Id, "City Club").unwrap();
        assert_eq!(title, "Keluarkan Ava dari City Club?");
        assert_eq!(label, "Hapus");
        let unlink = Sheet::ConfirmUnlink { group_id: "g1".to_owned(), name: "Plans".to_owned() };
        let (title, _, label) = unlink.confirm_text(Locale::En, "City Club").unwrap();
        assert_eq!(title, "Unlink Plans from this community?");
        assert_eq!(label, "Unlink");
        let (title, body, label) =
            Sheet::ConfirmDeactivate.confirm_text(Locale::En, "City Club").unwrap();
        assert_eq!(title, "Deactivate City Club?");
        assert!(body.is_some_and(|body| body.starts_with("If you deactivate")));
        assert_eq!(label, "Deactivate");
        assert_eq!(Sheet::None.confirm_text(Locale::En, "City Club"), None);
    }

    #[test]
    fn caller_actions_hand_back_and_link_closes_picker() {
        let mut state = CommunitiesState { link_picker_open: true, ..CommunitiesState::default() };
        assert!(!state.apply(CommunitiesAction::LinkGroup("g9".to_owned())));
        assert!(!state.link_picker_open);
        for action in [
            CommunitiesAction::OpenChat("g1".to_owned()),
            CommunitiesAction::RetryLoad,
            CommunitiesAction::OpenExamples,
            CommunitiesAction::PickCreatePhoto,
            CommunitiesAction::FetchInvite,
            CommunitiesAction::CopyInvite("https://chat.whatsapp.com/x".to_owned()),
            CommunitiesAction::ResetInvite,
        ] {
            assert!(!state.apply(action));
        }
    }

    #[test]
    fn subgroup_guard_and_vanished_community() {
        let mut state = CommunitiesState::default();
        assert!(state.apply(CommunitiesAction::OpenHome("c1".to_owned())));
        assert!(state.apply(CommunitiesAction::SubmitSubgroup), "blank name waits");
        state.subgroup_name = "Plans".to_owned();
        assert!(!state.apply(CommunitiesAction::SubmitSubgroup));
        assert!(state.apply(CommunitiesAction::SubmitSubgroup));
        state.note_subgroup_settled(true);
        assert!(state.subgroup_name.is_empty());
        assert!(!state.note_community_vanished("other"));
        assert!(state.note_community_vanished("c1"));
        assert_eq!(state.page, Page::Overview);
    }

    #[test]
    fn home_group_positions_continue_past_the_announcement_row() {
        let community = community();
        let state = CommunitiesState {
            archive_open_for: Some(community.id.clone()),
            ..CommunitiesState::default()
        };
        let load = LoadState::Ready;
        let props = CommunitiesProps {
            theme: Theme::dark(),
            locale: Locale::En,
            state: &state,
            communities: std::slice::from_ref(&community),
            load: &load,
            own_addresses: &[],
            live_mode: true,
            create_photo: None,
        };
        let items = home_items(&props, &community);
        let positions: Vec<(&str, usize, usize)> = items
            .iter()
            .filter_map(|item| match item {
                HomeItem::Group { group, position, total, .. } => {
                    Some((group.id.as_str(), *position, *total))
                }
                _ => None,
            })
            .collect();
        // Announcement plus three active groups form one
        // set of four; the archived group is its own set
        // behind the expander; the joinable group is its
        // own section.
        assert_eq!(
            positions,
            [("ann", 1, 4), ("g1", 2, 4), ("g2", 3, 4), ("g3", 4, 4), ("g4", 1, 1), ("g5", 1, 1),]
        );
    }

    #[test]
    fn member_detail_only_under_a_resolved_name() {
        // Named, number-addressed: the number line.
        assert_eq!(
            member_detail("628123456789@s.whatsapp.net", "Alya").as_deref(),
            Some("+628123456789")
        );
        // A phone-shaped or masked label is not a name:
        // no full number beneath it.
        assert_eq!(member_detail("628123456789@s.whatsapp.net", "+628123456789"), None);
        assert_eq!(member_detail("628123456789@s.whatsapp.net", "\u{2026}6789"), None);
        assert_eq!(member_detail("628123456789@s.whatsapp.net", ""), None);
        // LID rows and implausible system addresses show
        // no number.
        assert_eq!(member_detail("123456789@lid", "Alya"), None);
        assert_eq!(member_detail("0@s.whatsapp.net", "WhatsApp"), None);
    }

    #[test]
    fn member_label_and_detail_both_paint() {
        let member = MemberRow {
            address: "628123456789@s.whatsapp.net".to_owned(),
            label: "Alya".to_owned(),
            detail: Some("+628123456789".to_owned()),
            admin: true,
            member_label: Some("Ketua".to_owned()),
            photo: None,
        };
        // The label rides beside the name and the detail
        // under it; neither replaces the other.
        assert_eq!(
            member_lines(&member, false, Locale::En),
            ("Alya".to_owned(), Some("Ketua".to_owned()), Some("+628123456789".to_owned()))
        );
        assert_eq!(
            member_a11y_label(&member, false, Locale::En),
            "Alya, Ketua, +628123456789, Group admin"
        );
        assert_eq!(member_lines(&member, true, Locale::En).0, "You");
    }

    #[test]
    fn admin_home_items_gate_management_and_kebab_identity() {
        let mut admin = community();
        admin.own_admin = true;
        admin.invite_link = Some("https://chat.whatsapp.com/x".to_owned());
        admin.members = vec![MemberRow {
            address: "628123456789@s.whatsapp.net".to_owned(),
            label: "Alya".to_owned(),
            detail: None,
            admin: false,
            member_label: None,
            photo: None,
        }];
        admin.link_candidates = vec![group("cand", false)];
        let state = CommunitiesState {
            archive_open_for: Some(admin.id.clone()),
            add_group_open_for: Some(admin.id.clone()),
            link_picker_open: true,
            ..CommunitiesState::default()
        };
        let load = LoadState::Ready;
        let props = CommunitiesProps {
            theme: Theme::dark(),
            locale: Locale::En,
            state: &state,
            communities: std::slice::from_ref(&admin),
            load: &load,
            own_addresses: &[],
            live_mode: true,
            create_photo: None,
        };
        let items = home_items(&props, &admin);
        let kinds: Vec<&str> = items
            .iter()
            .map(|item| match item {
                HomeItem::Description { .. } => "description",
                HomeItem::Section(_) => "section",
                HomeItem::Caption(_) => "caption",
                HomeItem::Group { trailing, .. } => match trailing {
                    GroupTrailing::Chat => "group-chat",
                    GroupTrailing::LinkPill => "group-link-pill",
                    GroupTrailing::Kebab => "group-kebab",
                    GroupTrailing::None => "group-joinable",
                },
                HomeItem::ArchiveToggle { .. } => "archive",
                HomeItem::Member { own_admin, .. } => {
                    if *own_admin {
                        "member-admin-view"
                    } else {
                        "member"
                    }
                }
                HomeItem::AndMore(_) => "and-more",
                HomeItem::Exit => "exit",
                HomeItem::Invite { .. } => "invite",
                HomeItem::ManageHead => "manage",
                HomeItem::NoCandidates => "no-candidates",
                HomeItem::SubgroupForm { .. } => "subgroup-form",
                HomeItem::Danger => "danger",
            })
            .collect();
        // Admin order, the egui home: joined groups with
        // kebabs (archived included), members, invite,
        // manage with the link candidate, subgroup form,
        // danger, then the joinable groups. No exit-only
        // row stands in for management.
        assert_eq!(
            kinds,
            [
                "section",
                "caption",
                "group-chat",
                "group-kebab",
                "group-kebab",
                "group-kebab",
                "archive",
                "group-kebab",
                "section",
                "member-admin-view",
                "invite",
                "manage",
                "group-link-pill",
                "subgroup-form",
                "danger",
                "section",
                "group-joinable",
            ]
        );
        // Archived kebabs never collide with active ones,
        // even though their a11y positions restart.
        let kebab_ids: Vec<usize> = items
            .iter()
            .filter_map(|item| match item {
                HomeItem::Group { id, trailing: GroupTrailing::Kebab, .. } => {
                    Some(group_kebab_id(*id).1)
                }
                _ => None,
            })
            .collect();
        let mut unique = kebab_ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(kebab_ids.len(), unique.len());

        // A plain member gets no invite, manage or danger
        // section; the exit row stands instead.
        let member = community();
        let props = CommunitiesProps { communities: std::slice::from_ref(&member), ..props };
        let kinds: Vec<&str> = home_items(&props, &member)
            .iter()
            .filter_map(|item| match item {
                HomeItem::Invite { .. } => Some("invite"),
                HomeItem::ManageHead => Some("manage"),
                HomeItem::Danger => Some("danger"),
                HomeItem::Exit => Some("exit"),
                _ => None,
            })
            .collect();
        assert_eq!(kinds, ["exit"]);
    }

    #[test]
    fn a11y_nodes_carry_role_and_state() {
        let nodes = [
            a11y::button("New community"),
            a11y::disclosure_button("See archive", true),
            a11y::list_item("Weekend", false, 1, 3),
            a11y::menu_item("Unlink from community", false),
            a11y::dialog("Join group"),
            a11y::alert_dialog("Deactivate Weekend?"),
            a11y::text_input("Invite link", "", "Invite link"),
            a11y::link("See example communities"),
        ];
        for node in &nodes {
            assert!(node.validate().is_empty(), "{node:?}");
        }
        assert_eq!(nodes[1].expanded, Some(true));
        assert_eq!(nodes[2].position_in_set, Some(1));
        assert_eq!(nodes[2].size_of_set, Some(3));
    }
}

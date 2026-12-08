//! Community home screen: the landing page for one WhatsApp
//! Community. A native header row (back, the community tile,
//! name, group count), the description, a "Your groups"
//! section that opens with the announcement group and carries
//! the groups the user is in (archived ones under a See
//! archive expander), and the groups of the community they
//! can still join.
//!
//! Integration: the Communities overview panel (the rail's
//! Communities entry) renders every community as a header row
//! followed by its announcement chat row and its subgroup
//! rows, indented under the header on a connector line so the
//! ownership reads at a glance; the rows truncate under a See
//! all link that opens the community's home. The header row opens
//! the community's home as a page of this left panel (the
//! native placement; the same surface the `--community` QA
//! hook opens directly); the announcement
//! and group rows open their chats. Resolution is shared:
//! demo mode uses `core::model::demo_communities()`, live mode
//! groups the group chats carrying a `community` name tag.
//! Communities never appear as rows in the chat list.
//!
//! The announcement group is NOT a chat-list entry. In demo mode
//! it lives outside `demo_chats()` for good: opening it loads it
//! into `App::detached_chat`, a slot the chat list never renders,
//! so it can be read like any conversation without ever joining
//! the list as a regular row. In live mode the announcement is a
//! stand-in chosen from the community's real groups (already
//! listed as themselves); nothing is added to the list either.
//!
//! Not-yet-joined groups behave the same way: they live outside
//! `demo_chats()` (see `core::model::demo_community_other_groups`)
//! and only join the chat list when the user joins one, through
//! `App::join_community_group`.

use crate::state::{App, Notice};
use crate::theme::{rgb, SP_1, SP_1_5, SP_2, SP_3, SP_SECTION};
use crate::tokens;
use crate::widgets::icon_button;
use core::model::{
    demo_announcement_chat, demo_announcement_messages, demo_communities,
    demo_community_other_groups, Chat, ChatKind, Community,
};
use core::theme::Tokens;
use eframe::egui::{self, CornerRadius, FontId, Pos2, RichText, Sense, Vec2};

#[path = "community_query.rs"]
pub(crate) mod community_query;

#[path = "community_create.rs"]
pub(crate) mod community_create;

/// What the user asked the community home to do.
#[derive(Debug, Default)]
pub struct CommunityIntents {
    /// Open this chat (the announcement chat or one of the
    /// community's groups).
    pub open_chat: Option<u64>,
    /// Go back to the chat list.
    pub back: bool,
    /// Join this not-yet-joined group.
    pub join_group: Option<u64>,
    /// Toggle the description between collapsed and expanded.
    pub toggle_desc: bool,
    /// Toggle the archived subgroups expander.
    pub toggle_archive: bool,
    /// Toggle the Add group section (admin link picker and
    /// create-subgroup form) from the bottom bar.
    pub toggle_add_group: bool,
    /// Fetch the community invite link.
    pub fetch_invite: bool,
    /// Reset the community invite link (invalidates the old one).
    pub reset_invite: bool,
    /// Copy the community invite link to the clipboard.
    pub copy_invite: bool,
    /// Toggle the link-a-group picker.
    pub toggle_link_picker: bool,
    /// Link this group into the community.
    pub link_group: Option<u64>,
    /// Unlink this group from the community (the caller
    /// confirms first).
    pub unlink_group: Option<u64>,
    /// Create a subgroup with the drafted name.
    pub create_subgroup: bool,
    /// Promote or demote this member of the parent group:
    /// (address, operation).
    pub member_op: Option<(String, backend::ParticipantOp)>,
    /// Remove this member from the whole community (the caller
    /// confirms first): (address, display name).
    pub remove_member: Option<(String, String)>,
    /// Deactivate the community (the caller confirms first).
    pub deactivate: bool,
}

/// How many of a community's groups the Communities panel
/// shows before the See all link: the native list shows the
/// announcement chat and the first two groups, with the rest
/// one click away in the community home.
const INLINE_GROUP_PREVIEW: usize = 2;

/// One community's inline rows in the Communities panel: the
/// resolved announcement chat (absent when it cannot be
/// resolved) and the groups the user is in, with the group
/// rows' photos keyed by chat id.
struct InlineRows {
    announcement: Option<Chat>,
    groups: Vec<Chat>,
    photos: std::collections::HashMap<u64, egui::TextureId>,
}

/// The live data behind the community home's member and
/// management sections, resolved by the caller from the live
/// stores. Absent in demo mode: the sections render only
/// against a live (or fake) backend, where the parent group's
/// member list, the account's own role and the invite link are
/// real reported state rather than layout inventions.
pub struct CommunityAdmin<'a> {
    /// The parent (announcement) group's member rows.
    pub members: &'a [crate::state::MemberRow],
    /// Avatar photos aligned with `members`.
    pub member_photos: Vec<Option<egui::TextureId>>,
    /// Whether my account admins the community. Gates every
    /// management control; the member list itself is visible to
    /// members, with no menus, when this is false.
    pub own_admin: bool,
    /// The community invite link, once fetched.
    pub invite_link: Option<&'a str>,
    /// Groups that could be linked into this community: my
    /// admin groups carrying no community of their own.
    pub link_candidates: Vec<&'a Chat>,
    /// Whether the link-a-group picker is expanded.
    pub link_picker_open: bool,
    /// Whether the Add group section (link picker and
    /// create-subgroup form) is open: the bottom bar's toggle.
    pub add_group_open: bool,
    /// The create-subgroup form's name draft.
    pub subgroup_name: &'a mut String,
}

/// Characters of description shown while collapsed (about two
/// lines at the identity block's width). Longer descriptions are
/// cut on a word boundary with an ellipsis and a Read more toggle.
const DESC_COLLAPSED_CHARS: usize = 140;

/// One not-yet-joined group row: the shared chat row's metrics
/// and avatar/title/snippet anatomy (chat_list.rs owns the
/// constants and the preview-line helper), plus a right-aligned
/// Join pill. The pill is its own interactive target and the
/// ONLY way to join: returns true when the pill was clicked;
/// clicking the row itself does nothing.
fn other_group_row(
    ui: &mut egui::Ui,
    chat: &Chat,
    t: Tokens,
    pill_key: &str,
    photo: Option<egui::TextureId>,
) -> bool {
    // A shared list row in its hover-only form: the row is not
    // a click target (only the Join pill is), so it carries no
    // press wash, exactly the component's hover-sense shape.
    let row =
        crate::widgets::list_row_std(ui, t, ("other_group_row", chat.id), false, Sense::hover());
    let rect = row.rect;
    let painter = ui.painter();
    let center = row.avatar_center();
    crate::widgets::paint_chat_avatar_photo(
        painter,
        center,
        crate::chat_list::AVATAR_R,
        chat,
        photo,
    );
    // The Join pill occupies a right slot; the title and snippet
    // are ellipsized to the width left of it.
    let join_label = crate::i18n::t(pill_key);
    let join_font = crate::theme::medium(tokens::TEXT_BODY2);
    let join_w = ui.ctx().fonts_mut(|f| {
        f.layout_no_wrap(join_label.clone(), join_font.clone(), rgb(t.badge_text)).size().x
    }) + 24.0;
    let pill = egui::Rect::from_center_size(
        Pos2::new(rect.right() - 8.0 - join_w / 2.0, rect.center().y),
        Vec2::new(join_w, 28.0),
    );
    let text_left = rect.left() + crate::chat_list::TEXT_X;
    let budget = (pill.left() - 10.0 - text_left).max(0.0);
    let title_font = crate::theme::medium(tokens::community::TITLE_SIZE);
    let title = crate::widgets::ellipsize(ui, &chat.title, title_font.clone(), budget);
    painter.text(
        Pos2::new(text_left, rect.top() + crate::chat_list::TITLE_DY),
        egui::Align2::LEFT_CENTER,
        title,
        title_font,
        rgb(t.text_primary),
    );
    let preview = crate::chat_list::chat_preview_line(chat);
    let snippet_font = FontId::proportional(tokens::TEXT_BODY2);
    let preview = crate::widgets::ellipsize(ui, &preview, snippet_font.clone(), budget);
    if !preview.is_empty() {
        painter.text(
            Pos2::new(text_left, rect.top() + crate::chat_list::SNIPPET_DY),
            egui::Align2::LEFT_CENTER,
            preview,
            snippet_font,
            rgb(t.text_secondary),
        );
    }
    // The pill as its own button: a quiet tinted outline, never
    // a filled button sitting inside a list row. Hover and press
    // only deepen the tint, with the pointing hand. The tint now
    // crossfades through the shared factors between the same
    // three endpoints (32 rest, 64 hovered, 96 held) instead of
    // snapping between them. The row itself stays hover-only:
    // it is not a click target, so a press wash on it would
    // promise a click it does not take.
    let pill_resp = ui
        .interact(pill, egui::Id::unique(("join_pill", chat.id)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let pill_hov = crate::anim::hover_factor(ui, ("join_pill", chat.id), pill_resp.hovered());
    let pill_press = crate::anim::press_factor(
        ui,
        ("join_pill", chat.id),
        pill_resp.is_pointer_button_down_on(),
    );
    let pill_alpha = (32.0 + 32.0 * pill_hov + 32.0 * pill_press).round() as u8;
    painter.rect_filled(
        pill,
        CornerRadius::same((pill.height() / 2.0).round() as u8),
        crate::theme::glass_wash(t, t.accent, pill_alpha),
    );
    painter.rect_stroke(
        pill,
        CornerRadius::same((pill.height() / 2.0).round() as u8),
        egui::Stroke::new(1.0, rgb(t.accent)),
        egui::StrokeKind::Inside,
    );
    painter.text(pill.center(), egui::Align2::CENTER_CENTER, join_label, join_font, rgb(t.accent));
    pill_resp.clicked()
}

/// The member line for a not-yet-joined group row: the native
/// "Groups you can join" row carries "{count} members", never
/// a chat preview. Live subgroups arrive with the
/// server-reported count in the preview slot (their subtitle
/// is empty and they carry no preview sender); demo groups
/// carry their member list in the subtitle ("Members, Sarah,
/// Mike, +84"). A group whose count cannot be derived from
/// either shape paints no second line rather than an invented
/// number. The native "Newly added · " prefix marks recently
/// added groups; no recency signal exists in the model, so it
/// is not rendered.
fn joinable_member_line(chat: &Chat) -> String {
    if chat.subtitle.is_empty() && chat.preview_sender.is_none() && !chat.preview.is_empty() {
        return chat.preview.clone();
    }
    member_count_from_subtitle(&chat.subtitle).map_or_else(String::new, |count| {
        crate::i18n::tf("community.members_count", "count", &count.to_string())
    })
}

/// Counts the members named by a group subtitle of the demo
/// shape "Members, Sarah, Mike, +84": each named member counts
/// once, a trailing "+N" adds N more. Any other shape returns
/// None: the count is never guessed from free text.
fn member_count_from_subtitle(subtitle: &str) -> Option<usize> {
    let rest = subtitle.strip_prefix("Members, ")?;
    let mut count = 0usize;
    for part in rest.split(", ") {
        if part.is_empty() {
            return None;
        }
        if let Some(more) = part.strip_prefix('+') {
            count += more.parse::<usize>().ok()?;
        } else {
            count += 1;
        }
    }
    Some(count)
}

/// One not-yet-joined group row on the community home: the
/// shared chat row's metrics and avatar/title/member-line
/// anatomy, with the whole row as the entry point. Clicking
/// anywhere joins the group, so the row is a click target
/// with the shared press wash and the pointing hand. There is
/// no Join pill: the native row has none, the row itself is
/// the way in. Returns true when the row was clicked.
fn joinable_group_row(
    ui: &mut egui::Ui,
    chat: &Chat,
    t: Tokens,
    photo: Option<egui::TextureId>,
) -> bool {
    let row =
        crate::widgets::list_row_std(ui, t, ("joinable_group_row", chat.id), false, Sense::click());
    let rect = row.rect;
    let painter = ui.painter();
    let center = row.avatar_center();
    crate::widgets::paint_chat_avatar_photo(
        painter,
        center,
        crate::chat_list::AVATAR_R,
        chat,
        photo,
    );
    let text_left = rect.left() + crate::chat_list::TEXT_X;
    let budget = (rect.right() - 8.0 - text_left).max(0.0);
    let title_font = crate::theme::medium(tokens::community::TITLE_SIZE);
    let title = crate::widgets::ellipsize(ui, &chat.title, title_font.clone(), budget);
    painter.text(
        Pos2::new(text_left, rect.top() + crate::chat_list::TITLE_DY),
        egui::Align2::LEFT_CENTER,
        title,
        title_font,
        rgb(t.text_primary),
    );
    let members = joinable_member_line(chat);
    let snippet_font = FontId::proportional(tokens::TEXT_BODY2);
    let members = crate::widgets::ellipsize(ui, &members, snippet_font.clone(), budget);
    if !members.is_empty() {
        painter.text(
            Pos2::new(text_left, rect.top() + crate::chat_list::SNIPPET_DY),
            egui::Align2::LEFT_CENTER,
            members,
            snippet_font,
            rgb(t.text_secondary),
        );
    }
    row.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// What a managed group row asked for.
enum ManagedGroupAction {
    None,
    Open,
    Unlink,
}

/// One linked-group row for community admins: the shared row
/// metrics and avatar/title/snippet anatomy of
/// `other_group_row`, plus a kebab at the right edge whose menu
/// carries the unlink action (per-row actions live behind
/// kebabs, never as buttons in the row). The row's own click
/// target stops short of the kebab, so the two never compete.
fn managed_group_row(
    ui: &mut egui::Ui,
    t: Tokens,
    chat: &Chat,
    photo: Option<egui::TextureId>,
) -> ManagedGroupAction {
    let mut action = ManagedGroupAction::None;
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), crate::chat_list::ROW_H),
        Sense::hover(),
    );
    // The shared list-row wash, with the press read from the
    // pointer over the row's open rect (the row itself is
    // hover-sense, so its response cannot report a press; the
    // press zone stops short of the kebab's slot).
    let pressed = ui.input(|i| {
        i.pointer.button_down(egui::PointerButton::Primary)
            && i.pointer
                .interact_pos()
                .is_some_and(|p| rect.contains(p) && p.x < rect.right() - 37.0)
    });
    crate::widgets::paint_list_row_wash_with_press(
        ui,
        t,
        rect,
        ("managed_group_row", chat.id),
        false,
        response.hovered(),
        pressed,
    );
    let painter = ui.painter();
    let center = Pos2::new(rect.left() + crate::chat_list::AVATAR_CX, rect.center().y);
    crate::widgets::paint_chat_avatar_photo(
        painter,
        center,
        crate::chat_list::AVATAR_R,
        chat,
        photo,
    );
    let kebab_rect = egui::Rect::from_center_size(
        Pos2::new(rect.right() - 22.0, rect.center().y),
        Vec2::splat(30.0),
    );
    let text_left = rect.left() + crate::chat_list::TEXT_X;
    let budget = (kebab_rect.left() - 10.0 - text_left).max(0.0);
    let title_font = crate::theme::medium(tokens::community::TITLE_SIZE);
    let title = crate::widgets::ellipsize(ui, &chat.title, title_font.clone(), budget);
    painter.text(
        Pos2::new(text_left, rect.top() + crate::chat_list::TITLE_DY),
        egui::Align2::LEFT_CENTER,
        title,
        title_font,
        rgb(t.text_primary),
    );
    let preview = crate::chat_list::chat_preview_line(chat);
    let snippet_font = FontId::proportional(tokens::TEXT_BODY2);
    let preview = crate::widgets::ellipsize(ui, &preview, snippet_font.clone(), budget);
    if !preview.is_empty() {
        painter.text(
            Pos2::new(text_left, rect.top() + crate::chat_list::SNIPPET_DY),
            egui::Align2::LEFT_CENTER,
            preview,
            snippet_font,
            rgb(t.text_secondary),
        );
    }
    let open_rect = egui::Rect::from_min_max(rect.min, Pos2::new(kebab_rect.left(), rect.bottom()));
    if ui
        .interact(open_rect, egui::Id::unique(("managed_group_open", chat.id)), Sense::click())
        .clicked()
    {
        action = ManagedGroupAction::Open;
    }
    let kebab = ui
        .interact(kebab_rect, egui::Id::unique(("managed_group_kebab", chat.id)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::icons::draw(
        painter,
        crate::icons::Icon::MoreVert,
        kebab_rect.center(),
        18.0,
        rgb(t.text_secondary),
        rgb(t.bg_panel),
    );
    egui::Popup::menu(&kebab)
        .frame(crate::theme::glass_panel_frame(t, crate::theme::RADIUS_PANEL))
        .width(208.0)
        .show(|ui| {
            if crate::widgets::menu_item_danger(
                ui,
                t,
                crate::icons::Icon::Delete,
                &crate::i18n::t("community.unlink_group"),
            )
            .clicked()
            {
                action = ManagedGroupAction::Unlink;
                ui.close();
            }
        });
    crate::anim::stock_popup_enter(
        ui.ctx(),
        egui::Popup::default_response_id(&kebab),
        kebab.rect.center(),
    );
    action
}

/// The community home's member and management sections:
/// the member list for every member, and for
/// admins the invite link, the group management (link picker
/// and create-subgroup form) and the deactivate action. Pure
/// rendering: every action leaves as a `CommunityIntents`
/// field, and the destructive ones are confirmed by the caller.
fn draw_community_admin_sections(
    ui: &mut egui::Ui,
    t: Tokens,
    admin: &mut CommunityAdmin<'_>,
    intents: &mut CommunityIntents,
    group_photos: &std::collections::HashMap<u64, egui::TextureId>,
) {
    if !admin.members.is_empty() {
        ui.add_space(SP_SECTION);
        community_query::section_label(
            ui,
            t,
            &format!("{} ({})", crate::i18n::t("profile.members"), admin.members.len()),
        );
        const MEMBER_LIST_CAP: usize = 200;
        let shown = admin.members.len().min(MEMBER_LIST_CAP);
        for (row, photo) in admin.members.iter().take(shown).zip(admin.member_photos.iter()) {
            let (kebab, _) = crate::profile::dock::dock_member_row_labeled(
                ui,
                t,
                &row.label,
                row.detail.as_deref(),
                row.admin,
                admin.own_admin,
                *photo,
                row.member_label.as_deref(),
                false,
            );
            if let Some(kebab) = kebab {
                egui::Popup::menu(&kebab)
                    .frame(crate::theme::glass_panel_frame(t, crate::theme::RADIUS_PANEL))
                    .width(208.0)
                    .show(|ui| {
                        let (label_key, op) = if row.admin {
                            ("profile.remove_admin", backend::ParticipantOp::Demote)
                        } else {
                            ("profile.make_admin", backend::ParticipantOp::Promote)
                        };
                        if crate::widgets::menu_item_icon(
                            ui,
                            t,
                            Some(crate::icons::Icon::Shield),
                            &crate::i18n::t(label_key),
                            None,
                        )
                        .clicked()
                        {
                            intents.member_op = Some((row.address.clone(), op));
                            ui.close();
                        }
                        community_query::menu_hairline(ui, t);
                        if crate::widgets::menu_item_danger(
                            ui,
                            t,
                            crate::icons::Icon::Delete,
                            &crate::i18n::t("community.remove_from_community"),
                        )
                        .clicked()
                        {
                            intents.remove_member = Some((row.address.clone(), row.label.clone()));
                            ui.close();
                        }
                    });
                crate::anim::stock_popup_enter(
                    ui.ctx(),
                    egui::Popup::default_response_id(&kebab),
                    kebab.rect.center(),
                );
            }
            ui.add_space(SP_1);
        }
        if admin.members.len() > shown {
            ui.label(
                RichText::new(format!("... and {} more", admin.members.len() - shown))
                    .size(tokens::TEXT_LABEL)
                    .color(rgb(t.text_faint)),
            );
        }
    }
    if !admin.own_admin {
        return;
    }
    // Invite link: fetched on demand, like the group dock's;
    // copy and reset act on the last reported link.
    ui.add_space(SP_SECTION);
    community_query::section_label(ui, t, &crate::i18n::t("community.invite"));
    match admin.invite_link {
        Some(link) => {
            ui.label(RichText::new(link).size(tokens::TEXT_MICRO).color(rgb(t.text_faint)));
            ui.horizontal(|ui| {
                if crate::widgets::button(
                    ui,
                    t,
                    &crate::i18n::t("profile.copy_link"),
                    crate::widgets::Btn::Secondary,
                )
                .clicked()
                {
                    intents.copy_invite = true;
                }
                if crate::widgets::button(
                    ui,
                    t,
                    &crate::i18n::t("profile.reset_link"),
                    crate::widgets::Btn::Secondary,
                )
                .clicked()
                {
                    intents.reset_invite = true;
                }
            });
        }
        None => {
            if crate::widgets::button(
                ui,
                t,
                &crate::i18n::t("profile.show_link"),
                crate::widgets::Btn::Secondary,
            )
            .clicked()
            {
                intents.fetch_invite = true;
            }
        }
    }
    // Group management: the link picker and the
    // create-subgroup form, behind the bottom bar's Add group
    // toggle (native reaches group adding from that action,
    // not from a section that is always on the page).
    if admin.add_group_open {
        ui.add_space(SP_SECTION);
        community_query::section_label(ui, t, &crate::i18n::t("community.manage_groups"));
        if crate::widgets::button(
            ui,
            t,
            &crate::i18n::t("community.link_group"),
            crate::widgets::Btn::Secondary,
        )
        .clicked()
        {
            intents.toggle_link_picker = true;
        }
        if admin.link_picker_open {
            ui.add_space(SP_2);
            if admin.link_candidates.is_empty() {
                ui.label(
                    RichText::new(crate::i18n::t("community.no_link_candidates"))
                        .size(tokens::TEXT_LABEL)
                        .color(rgb(t.text_faint)),
                );
            }
            for cand in &admin.link_candidates {
                if other_group_row(
                    ui,
                    cand,
                    t,
                    "community.link",
                    group_photos.get(&cand.id).copied(),
                ) {
                    intents.link_group = Some(cand.id);
                }
            }
        }
        ui.add_space(SP_3);
        ui.label(
            RichText::new(crate::i18n::t("community.new_subgroup"))
                .size(tokens::TEXT_LABEL)
                .color(rgb(t.text_secondary)),
        );
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 148.0).max(120.0);
            crate::widgets::text_field(ui, t, admin.subgroup_name, "", w);
            if crate::widgets::button(
                ui,
                t,
                &crate::i18n::t("community.create_subgroup"),
                crate::widgets::Btn::Secondary,
            )
            .clicked()
            {
                intents.create_subgroup = true;
            }
        });
    }
    // Danger zone: deactivation is confirmed by the caller.
    ui.add_space(SP_SECTION);
    if crate::widgets::button(
        ui,
        t,
        &crate::i18n::t("community.deactivate"),
        crate::widgets::Btn::Danger,
    )
    .clicked()
    {
        intents.deactivate = true;
    }
}

/// One run of joined-group rows on the community home:
/// admins get the managed row (a kebab carrying the unlink
/// action), everyone else the plain shared row. Shared by the
/// active list and the archive expander's list.
fn joined_group_rows(
    ui: &mut egui::Ui,
    t: Tokens,
    groups: &[&Chat],
    admin_view: bool,
    group_photos: &std::collections::HashMap<u64, egui::TextureId>,
    intents: &mut CommunityIntents,
) {
    for group in groups {
        if admin_view {
            match managed_group_row(ui, t, group, group_photos.get(&group.id).copied()) {
                ManagedGroupAction::Open => intents.open_chat = Some(group.id),
                ManagedGroupAction::Unlink => intents.unlink_group = Some(group.id),
                ManagedGroupAction::None => {}
            }
        } else if crate::chat_list::chat_row(
            ui,
            group,
            &group.title,
            false,
            t,
            None,
            None,
            group_photos.get(&group.id).copied(),
            false,
            &[],
            false,
            None,
        )
        .clicked()
        {
            intents.open_chat = Some(group.id);
        }
    }
}

/// Draws the community home into `ui` (the shell gives it the
/// left panel, the native placement). `announcement` is the
/// community's announcement chat, `groups` the groups the user
/// is in, `archived_groups` the joined groups they archived
/// (behind the See archive expander) and `other_groups` the
/// ones they can still join, all resolved by the caller.
#[allow(clippy::too_many_arguments)]
pub fn community_home(
    ui: &mut egui::Ui,
    t: Tokens,
    community: &Community,
    announcement: &Chat,
    groups: &[&Chat],
    archived_groups: &[&Chat],
    archive_open: bool,
    other_groups: &[&Chat],
    desc_expanded: bool,
    scroll_offset: f32,
    community_photo: Option<egui::TextureId>,
    group_photos: &std::collections::HashMap<u64, egui::TextureId>,
    admin: Option<CommunityAdmin<'_>>,
) -> CommunityIntents {
    let mut intents = CommunityIntents::default();
    let total_groups = community.group_chat_ids.len() + community.other_group_ids.len();
    let admin_view = admin.as_ref().is_some_and(|a| a.own_admin);
    // The admin's Add group bar rides pinned at the bottom of
    // the page, outside the scroll, the native placement.
    if admin_view {
        egui::Panel::bottom("community_add_group_bar")
            .frame(
                egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(egui::Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 10)),
            )
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    if crate::widgets::button(
                        ui,
                        t,
                        &format!("+ {}", crate::i18n::t("community.add_group")),
                        crate::widgets::Btn::Primary,
                    )
                    .clicked()
                    {
                        intents.toggle_add_group = true;
                    }
                });
            });
    }
    crate::widgets::show_scroll_area_at_panel_edge(
        ui,
        "community_home",
        egui::ScrollArea::vertical().vertical_scroll_offset(scroll_offset),
        |ui| {
            ui.add_space(SP_2);
            // Header row, the native construction: back, the
            // community tile, then the name with the
            // "Community · N groups" line under it.
            ui.horizontal(|ui| {
                if icon_button(
                    ui,
                    t,
                    crate::icons::Icon::ChevronLeft,
                    34.0,
                    &crate::i18n::t("common.back"),
                    None,
                )
                .clicked()
                {
                    intents.back = true;
                }
                ui.add_space(SP_1);
                let (tile_rect, _) =
                    ui.allocate_exact_size(Vec2::splat(48.0), egui::Sense::hover());
                crate::widgets::paint_community_tile(
                    ui,
                    tile_rect,
                    community.avatar_seed,
                    community_photo,
                );
                ui.add_space(SP_2);
                ui.vertical(|ui| {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(&community.name)
                            .font(crate::theme::semibold(tokens::community::HEADING_SIZE))
                            .color(rgb(t.text_primary)),
                    );
                    ui.label(
                        RichText::new(crate::i18n::tf(
                            "community.subtitle",
                            "count",
                            &total_groups.to_string(),
                        ))
                        .size(tokens::community::META_SIZE)
                        .color(rgb(t.text_faint)),
                    );
                });
            });
            ui.add_space(SP_SECTION);
            // The sections share one inset axis with the chat list:
            // the frame's inner margin is the shared list panel
            // inset, so section labels start where chat row text
            // starts and row timestamps and badges end the same
            // distance from the pane edge as they do in the list,
            // instead of running to the edge of the panel.
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 8))
                .show(ui, |ui| {
                    // The description, left-aligned under the
                    // header, with its Read more toggle riding
                    // inline at the end of the text.
                    if let Some(desc) = &community.description {
                        let needs_toggle = desc.chars().count() > DESC_COLLAPSED_CHARS;
                        let shown = if desc_expanded {
                            desc.clone()
                        } else {
                            community_query::collapsed_description(desc)
                        };
                        let mut job = egui::text::LayoutJob::default();
                        job.append(
                            &shown,
                            0.0,
                            egui::TextFormat {
                                font_id: FontId::proportional(tokens::TEXT_BODY2),
                                color: rgb(t.text_secondary),
                                ..Default::default()
                            },
                        );
                        if needs_toggle {
                            let label = if desc_expanded {
                                crate::i18n::t("community.show_less")
                            } else {
                                crate::i18n::t("community.read_more")
                            };
                            job.append(
                                &format!(" {label}"),
                                0.0,
                                egui::TextFormat {
                                    font_id: FontId::proportional(tokens::TEXT_BODY2),
                                    color: rgb(t.accent),
                                    ..Default::default()
                                },
                            );
                        }
                        let label = egui::Label::new(job);
                        let resp = if needs_toggle {
                            ui.add(label.sense(Sense::click()))
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                        } else {
                            ui.add(label)
                        };
                        if needs_toggle && resp.clicked() {
                            intents.toggle_desc = true;
                        }
                        ui.add_space(SP_SECTION);
                    }
                    // Your groups: the announcement group opens
                    // the section (native files it here, not in
                    // a section of its own), captioned with the
                    // chat-list note, then the joined groups.
                    community_query::section_label(ui, t, &crate::i18n::t("community.your_groups"));
                    ui.label(
                        RichText::new(crate::i18n::t("community.shown_in_chat_list"))
                            .size(tokens::community::CAPTION_SIZE)
                            .color(rgb(t.text_faint)),
                    );
                    ui.add_space(SP_1);
                    if crate::chat_list::chat_row(
                        ui,
                        announcement,
                        &announcement.title,
                        false,
                        t,
                        None,
                        Some(crate::icons::Icon::Megaphone),
                        None,
                        false,
                        &[],
                        false,
                        None,
                    )
                    .clicked()
                    {
                        intents.open_chat = Some(announcement.id);
                    }
                    joined_group_rows(ui, t, groups, admin_view, group_photos, &mut intents);
                    // Archived subgroups sit behind the See
                    // archive expander, the native partition:
                    // they are still the user's groups, just
                    // filed away.
                    if !archived_groups.is_empty() {
                        ui.add_space(SP_2);
                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 36.0),
                            Sense::click(),
                        );
                        crate::icons::draw(
                            ui.painter(),
                            if archive_open {
                                crate::icons::Icon::ChevronUp
                            } else {
                                crate::icons::Icon::ChevronDown
                            },
                            Pos2::new(rect.left() + 12.0, rect.center().y),
                            18.0,
                            rgb(t.text_secondary),
                            rgb(t.bg_panel),
                        );
                        ui.painter().text(
                            Pos2::new(rect.left() + 36.0, rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            crate::i18n::t("community.see_archive"),
                            FontId::proportional(tokens::community::BODY_SIZE),
                            rgb(t.text_secondary),
                        );
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            intents.toggle_archive = true;
                        }
                        if archive_open {
                            joined_group_rows(
                                ui,
                                t,
                                archived_groups,
                                admin_view,
                                group_photos,
                                &mut intents,
                            );
                        }
                    }
                    if let Some(mut admin) = admin {
                        draw_community_admin_sections(
                            ui,
                            t,
                            &mut admin,
                            &mut intents,
                            group_photos,
                        );
                    }
                    // Groups of this community the user has not joined yet.
                    if !other_groups.is_empty() {
                        ui.add_space(SP_SECTION);
                        community_query::section_label(
                            ui,
                            t,
                            &crate::i18n::t("community.other_groups"),
                        );
                        for group in other_groups {
                            if joinable_group_row(
                                ui,
                                group,
                                t,
                                group_photos.get(&group.id).copied(),
                            ) {
                                intents.join_group = Some(group.id);
                            }
                        }
                    }
                });
        },
    );
    intents
}

/// What one community's children block in the overview panel
/// asked for.
#[derive(Debug, Default)]
struct PanelChildrenIntents {
    open_chat: Option<u64>,
    open_home: Option<u64>,
}

/// One community's children in the overview panel: the
/// announcement chat row first (the shared chat row with the
/// megaphone avatar override, the community home's own
/// construction), then the community's groups as shared chat
/// rows, truncated to the first few under a See all link that
/// opens the community's home. The block is indented under the
/// community's header and a connector hairline runs down the
/// (`thumb_cx`) through it, so the announcement and the groups
/// read as belonging to the header above them instead of
/// sitting as peers of it (the owner's "biar gk pusing"
/// complaint). The rows open their chats.
fn panel_children(
    ui: &mut egui::Ui,
    t: Tokens,
    community_id: u64,
    rows: &InlineRows,
    thumb_cx: f32,
) -> PanelChildrenIntents {
    let mut intents = PanelChildrenIntents::default();
    let mut child_rects: Vec<egui::Rect> = Vec::new();
    egui::Frame::new().inner_margin(egui::Margin { left: 36, ..Default::default() }).show(
        ui,
        |ui| {
            if let Some(announcement) = &rows.announcement {
                let resp = crate::chat_list::chat_row(
                    ui,
                    announcement,
                    &announcement.title,
                    false,
                    t,
                    None,
                    Some(crate::icons::Icon::Megaphone),
                    None,
                    false,
                    &[],
                    false,
                    None,
                );
                child_rects.push(resp.rect);
                if resp.clicked() {
                    intents.open_chat = Some(announcement.id);
                }
            }
            let visible = rows.groups.len().min(INLINE_GROUP_PREVIEW);
            for group in rows.groups.iter().take(visible) {
                let resp = crate::chat_list::chat_row(
                    ui,
                    group,
                    &group.title,
                    false,
                    t,
                    None,
                    None,
                    rows.photos.get(&group.id).copied(),
                    false,
                    &[],
                    false,
                    None,
                );
                child_rects.push(resp.rect);
                if resp.clicked() {
                    intents.open_chat = Some(group.id);
                }
            }
            if rows.groups.len() > INLINE_GROUP_PREVIEW {
                // See all: accent text on the rows'
                // name column, opening the community's
                // home. There is no in-place expand: the
                // native preview is fixed (announcement +
                // first groups) and See all is the door in.
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
                child_rects.push(rect);
                ui.painter().text(
                    Pos2::new(rect.left() + crate::chat_list::TEXT_X, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    crate::i18n::t("community.see_all"),
                    FontId::proportional(tokens::community::BODY_SIZE),
                    rgb(t.accent),
                );
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    intents.open_home = Some(community_id);
                }
            }
        },
    );
    // The connector: one hairline per child row on the header
    // thumb's axis, the last row's segment stopping at its
    // avatar centre, the thread convention.
    if let Some((last, rest)) = child_rects.split_last() {
        let bc = rgb(t.border);
        let stroke = egui::Stroke::new(
            1.0,
            egui::Color32::from_rgba_unmultiplied(bc.r(), bc.g(), bc.b(), 100),
        );
        let painter = ui.painter();
        for rect in rest {
            painter.line_segment(
                [Pos2::new(thumb_cx, rect.top()), Pos2::new(thumb_cx, rect.bottom())],
                stroke,
            );
        }
        painter.line_segment(
            [Pos2::new(thumb_cx, last.top()), Pos2::new(thumb_cx, last.center().y)],
            stroke,
        );
    }
    intents
}

impl App {
    /// The communities the chat list can offer right now. Demo
    /// mode: the deterministic demo set. Live mode: derived from
    /// group chats carrying a `community` name tag, grouped by
    /// name; live data has no dedicated announcement group, so
    /// the first tagged group (by id) stands in as the
    /// announcement chat and the rest are its groups. Empty when
    /// nothing is tagged, which hides the chat-list entry.
    pub(crate) fn communities(&self) -> Vec<Community> {
        if self.session.qa_empty_communities {
            return Vec::new();
        }
        self.communities_real()
    }

    /// The communities as they actually are, without the QA
    /// empty override above. Identity-bearing readers go
    /// through here, so a screenshot session cannot corrupt
    /// them: the create flow's ID allocation (a max over the
    /// overridden empty list mints the same ID for every
    /// creation in the session) and avatar classification (a
    /// community JID read as a group, whose miss then caches
    /// as a day-long negative, past the session).
    pub(crate) fn communities_real(&self) -> Vec<Community> {
        if !self.session.live_mode {
            let mut all = demo_communities();
            all.extend(self.session.session_communities.iter().cloned());
            return all;
        }
        if self.session.participating_loaded {
            // The server's participating set is the source of
            // truth once fetched: a community the fetch did not
            // report is not offered, however the roster tags
            // read.
            return community_query::participating_derived(self);
        }
        let mut names: Vec<&str> = Vec::new();
        for chat in &self.chatlist.chats {
            if chat.kind == ChatKind::Group {
                if let Some(name) = chat.community.as_deref() {
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
        }
        names.sort_unstable();
        let mut derived: Vec<Community> = names
            .into_iter()
            .enumerate()
            .map(|(i, name)| {
                let mut tagged: Vec<&Chat> = self
                    .chatlist
                    .chats
                    .iter()
                    .filter(|c| c.kind == ChatKind::Group && c.community.as_deref() == Some(name))
                    .collect();
                tagged.sort_by_key(|c| c.id);
                // The announcement chat is the community parent
                // itself when the real hierarchy is known (it
                // maps to itself in chat_parents); the first
                // tagged group is only the fallback for rosters
                // whose metadata has not landed yet.
                let announcement_chat_id = tagged
                    .iter()
                    .find(|c| self.session.chat_parents.get(&c.id) == Some(&c.id))
                    .map_or_else(|| tagged.first().map_or(0, |c| c.id), |c| c.id);
                let avatar_seed = name.bytes().fold(0u8, u8::wrapping_add);
                Community {
                    id: i as u64 + 1,
                    name: name.to_owned(),
                    description: None,
                    avatar_seed,
                    announcement_chat_id,
                    group_chat_ids: tagged
                        .iter()
                        .map(|c| c.id)
                        .filter(|id| *id != announcement_chat_id)
                        .collect(),
                    other_group_ids: Vec::new(),
                }
            })
            .collect();
        // Session-created communities merge in unless the tagged
        // chats already derive one under the same name.
        for created in &self.session.session_communities {
            if !derived.iter().any(|c| c.name == created.name) {
                derived.push(created.clone());
            }
        }
        derived
    }

    /// The resolved photos for the community home's group
    /// rows (the groups the user is in, the ones they can
    /// still join, and the link picker's candidates), keyed
    /// by chat id and resolved through the same funnel the
    /// chat list paints from ([`App::chat_avatar_photo`]):
    /// a group that wears its photo in the list wears it on
    /// the home too, and a group with no photo resolves to
    /// no entry, so its row keeps the painted fallback.
    pub(crate) fn community_group_photos(
        &mut self,
        ctx: &egui::Context,
        chats: &[&Chat],
    ) -> std::collections::HashMap<u64, egui::TextureId> {
        let mut photos = std::collections::HashMap::new();
        for chat in chats {
            if let Some(tex) = self.chat_avatar_photo(ctx, chat) {
                photos.insert(chat.id, tex);
            }
        }
        photos
    }

    /// Draws the open community's home into the left panel
    /// (the shell calls this instead of the screen's own panel
    /// while `open_community` is set; the content area keeps
    /// the conversation) and applies its intents.
    pub(crate) fn draw_community_home(&mut self, root: &mut egui::Ui) {
        let Some(open_id) = self.panels.open_community else {
            return;
        };
        let t = self.tokens();
        // Seed the shared demo photo slot in demo mode, the
        // way the other screens that read it do.
        if !self.session.live_mode && self.media.photo_texture.is_none() {
            self.media.photo_texture = Some(crate::media::demo_photo(root.ctx()));
        }
        let communities = self.communities();
        let Some(community) = communities.iter().find(|c| c.id == open_id).cloned() else {
            // The community vanished (live data changed under the
            // open screen): close it; the shell's panel dispatch
            // draws the screen's own panel again next frame.
            self.panels.open_community = None;
            self.panels.community_home_from_overview = false;
            self.list_panel(root)
                .frame(egui::Frame::new().fill(rgb(t.bg_panel)))
                .show(root, |_| {});
            return;
        };
        // Resolve the announcement chat: the chat store first
        // (live mode's stand-in is a real listed group), then the
        // detached slot (the demo announcement once it has been
        // opened), then the session store (a created community's
        // announcement), then the demo data itself. It never
        // resolves by joining the chat list.
        let announcement: Chat = {
            let resolved = self
                .chatlist
                .chats
                .iter()
                .find(|c| c.id == community.announcement_chat_id)
                .cloned()
                .or_else(|| {
                    self.conversation
                        .detached_chat
                        .as_ref()
                        .filter(|c| c.id == community.announcement_chat_id)
                        .cloned()
                })
                .or_else(|| {
                    self.session
                        .session_announcements
                        .iter()
                        .find(|c| c.id == community.announcement_chat_id)
                        .cloned()
                })
                .or_else(|| {
                    (!self.session.live_mode
                        && community.announcement_chat_id == demo_announcement_chat().id)
                        .then(demo_announcement_chat)
                });
            match resolved {
                Some(c) => c,
                None => {
                    self.panels.open_community = None;
                    self.panels.community_home_from_overview = false;
                    self.list_panel(root)
                        .frame(egui::Frame::new().fill(rgb(t.bg_panel)))
                        .show(root, |_| {});
                    return;
                }
            }
        };
        // Groups you're in: the community's listed groups plus
        // any other groups joined this session, all resolved
        // from the chat store.
        let mut your_ids: Vec<u64> = community.group_chat_ids.clone();
        for id in &community.other_group_ids {
            if self.panels.joined_community_groups.contains(id) && !your_ids.contains(id) {
                your_ids.push(*id);
            }
        }
        let groups_owned: Vec<Chat> = your_ids
            .iter()
            .filter_map(|id| self.chatlist.chats.iter().find(|c| c.id == *id).cloned())
            .collect();
        let groups: Vec<&Chat> = groups_owned.iter().filter(|c| !c.archived).collect();
        let archived_groups: Vec<&Chat> = groups_owned.iter().filter(|c| c.archived).collect();
        let archive_open = self.panels.community_archive_open == Some(community.id);
        // Other groups: not joined yet. Live mode resolves
        // them from the query side's subgroup reports (held
        // outside the chat list until joined); demo mode from
        // the demo data.
        let other_owned: Vec<Chat> = if self.session.live_mode {
            community_query::live_other_groups(self, &community)
        } else {
            let all = demo_community_other_groups(community.id);
            community
                .other_group_ids
                .iter()
                .filter(|id| !self.panels.joined_community_groups.contains(id))
                .filter_map(|id| all.iter().find(|c| c.id == *id).cloned())
                .collect()
        };
        let other_groups: Vec<&Chat> = other_owned.iter().collect();
        let desc_expanded = self.panels.community_desc_expanded == Some(community.id);
        // Live member and management data: the
        // parent group's member list is fetched once per home
        // session, the way the profile dock fetches it per
        // opening. While the link picker is open, the own-admin
        // role of every unlinked group is learned the same way:
        // the picker can only list groups this account admins,
        // and the role exists only once a group's members were
        // fetched.
        let announcement_id = community.announcement_chat_id;
        community_query::send_community_query_fetches(self, announcement_id);
        community_query::send_parent_members_fetch(self, announcement_id);
        if self.session.live_mode && self.panels.community_link_picker_open {
            let unknown: Vec<u64> = self
                .chatlist
                .chats
                .iter()
                .filter(|c| {
                    c.kind == ChatKind::Group
                        && c.community.is_none()
                        && !self.panels.groups.members_requested.contains(&c.id)
                })
                .map(|c| c.id)
                .collect();
            for id in unknown {
                if let Some(jid) = self.live_jid(id) {
                    // The fetch-once mark stands only when the
                    // fetch actually left.
                    if self.send_backend_outcome(backend::BackendCommand::FetchGroupMembers {
                        chat_jid: jid,
                    }) {
                        self.panels.groups.members_requested.insert(id);
                    }
                }
            }
        }
        let ctx = root.ctx().clone();
        let members_owned: Vec<crate::state::MemberRow> = if self.session.live_mode {
            community_query::linked_members_or_fallback(self, announcement_id)
        } else {
            Vec::new()
        };
        let member_photos: Vec<Option<egui::TextureId>> = members_owned
            .iter()
            .map(|row| self.member_avatar_photo(&ctx, &row.address, &row.label))
            .collect();
        let own_admin =
            self.panels.groups.own_admin.get(&announcement_id).copied().unwrap_or(false);
        let invite_owned: Option<String> = self
            .panels
            .groups
            .invite_link
            .as_ref()
            .filter(|(id, _)| *id == announcement_id)
            .map(|(_, link)| link.clone());
        let candidates_owned: Vec<Chat> = if self.session.live_mode {
            self.chatlist
                .chats
                .iter()
                .filter(|c| {
                    c.kind == ChatKind::Group
                        && c.community.is_none()
                        && c.id != announcement_id
                        && self.panels.groups.own_admin.get(&c.id).copied().unwrap_or(false)
                })
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        // The community's own picture: the announcement
        // chat IS the parent group, so its JID drives the shared
        // avatar pipeline; the decoded texture (when one exists)
        // goes to the home's identity block. In demo mode the
        // picture is the demo cover the overview paints.
        let community_photo = if self.session.live_mode {
            let jid =
                self.session.live.as_ref().and_then(|s| s.jids.get(&announcement.id).cloned());
            match jid {
                Some(jid) => {
                    self.ensure_avatar(root.ctx(), &jid);
                    self.live_avatar(&jid).map(|h| h.id())
                }
                None => None,
            }
        } else {
            community_query::ensure_demo_cover(self, root.ctx());
            self.media.photo_texture.as_ref().map(|h| h.id())
        };
        // The group rows' photos, resolved through the
        // shared funnel before the home paints (the paint
        // pass borrows the row data while the resolver needs
        // the app mutably). Link candidates resolve only
        // while the picker is open: their rows paint nowhere
        // else, so resolving them earlier would enqueue
        // avatar fetches for rows nobody can see.
        let visible_candidates: &[Chat] =
            if self.panels.community_link_picker_open { &candidates_owned } else { &[] };
        let row_chats: Vec<&Chat> = groups_owned
            .iter()
            .chain(other_owned.iter())
            .chain(visible_candidates.iter())
            .collect();
        let group_photos = self.community_group_photos(&ctx, &row_chats);
        let mut intents = CommunityIntents::default();
        let panel = self.list_panel(root).frame(egui::Frame::new().fill(rgb(t.bg_panel))).show(
            root,
            |ui| {
                intents = community_home(
                    ui,
                    t,
                    &community,
                    &announcement,
                    &groups,
                    &archived_groups,
                    archive_open,
                    &other_groups,
                    desc_expanded,
                    self.panels.qa_community_scroll,
                    community_photo,
                    &group_photos,
                    if self.session.live_mode {
                        Some(CommunityAdmin {
                            members: &members_owned,
                            member_photos: member_photos.clone(),
                            own_admin,
                            invite_link: invite_owned.as_deref(),
                            link_candidates: candidates_owned.iter().collect(),
                            link_picker_open: self.panels.community_link_picker_open,
                            add_group_open: self.panels.community_add_group_open
                                == Some(community.id),
                            subgroup_name: &mut self.panels.community_subgroup_name,
                        })
                    } else {
                        None
                    },
                );
            },
        );
        crate::widgets::soft_right_edge(root, panel.response.rect, t);
        if intents.back {
            self.close_home_from_back();
        }
        self.apply_home_toggles(community.id, desc_expanded, archive_open, &intents);
        if let Some(id) = intents.join_group {
            if self.session.live_mode {
                community_query::handle_live_join(self, announcement_id, id, &other_owned);
            } else {
                self.join_community_group(id);
            }
        }
        if let Some(id) = intents.open_chat {
            self.open_community_chat(id);
        }
        // Management intents. Destructive ones park
        // a confirmation; the rest send their command at once.
        if intents.fetch_invite || intents.reset_invite {
            if let Some(jid) = self.live_jid(announcement_id) {
                self.send_backend(backend::BackendCommand::FetchGroupInviteLink {
                    chat_jid: jid,
                    reset: intents.reset_invite,
                });
            }
        }
        if intents.copy_invite {
            if let Some(link) = &invite_owned {
                root.ctx().copy_text(link.clone());
                self.shell.notice = Some(Notice::info(crate::i18n::t("profile.link_copied")));
            }
        }
        if intents.toggle_link_picker {
            self.panels.community_link_picker_open = !self.panels.community_link_picker_open;
        }
        if let Some(id) = intents.link_group {
            self.link_community_group(announcement_id, id);
        }
        if let Some(id) = intents.unlink_group {
            let name = groups_owned
                .iter()
                .find(|c| c.id == id)
                .map(|c| c.title.clone())
                .unwrap_or_default();
            self.shell.ui_confirm = Some(crate::state::UiConfirm::UnlinkCommunityGroup {
                parent_id: announcement_id,
                group_id: id,
                name,
            });
        }
        if intents.create_subgroup {
            self.create_community_subgroup(announcement_id);
        }
        if let Some((address, op)) = intents.member_op {
            self.group_participant_op(announcement_id, Some(address), op);
        }
        if let Some((address, name)) = intents.remove_member {
            self.shell.ui_confirm = Some(crate::state::UiConfirm::RemoveCommunityMember {
                parent_id: announcement_id,
                address,
                name,
                group: community.name.clone(),
            });
        }
        if intents.deactivate {
            self.shell.ui_confirm = Some(crate::state::UiConfirm::DeactivateCommunity {
                parent_id: announcement_id,
                name: community.name.clone(),
            });
        }
    }

    /// Resolves a community's announcement chat the way the
    /// community home does: the chat store first (live mode's
    /// stand-in is a real listed group), then the detached
    /// slot (the demo announcement once it has been opened),
    /// then the session store (a created community's
    /// announcement), then the demo data itself. It never
    /// resolves by joining the chat list.
    pub(crate) fn community_announcement(&self, community: &Community) -> Option<Chat> {
        self.chatlist
            .chats
            .iter()
            .find(|c| c.id == community.announcement_chat_id)
            .cloned()
            .or_else(|| {
                self.conversation
                    .detached_chat
                    .as_ref()
                    .filter(|c| c.id == community.announcement_chat_id)
                    .cloned()
            })
            .or_else(|| {
                self.session
                    .session_announcements
                    .iter()
                    .find(|c| c.id == community.announcement_chat_id)
                    .cloned()
            })
            .or_else(|| {
                (!self.session.live_mode
                    && community.announcement_chat_id == demo_announcement_chat().id)
                    .then(demo_announcement_chat)
            })
    }

    /// The community's groups the user is in, resolved from
    /// the chat store in the community's own order: the listed
    /// groups plus any other groups joined this session.
    pub(crate) fn community_your_groups(&self, community: &Community) -> Vec<Chat> {
        let mut your_ids: Vec<u64> = community.group_chat_ids.clone();
        for id in &community.other_group_ids {
            if self.panels.joined_community_groups.contains(id) && !your_ids.contains(id) {
                your_ids.push(*id);
            }
        }
        your_ids
            .iter()
            .filter_map(|id| self.chatlist.chats.iter().find(|c| c.id == *id).cloned())
            .collect()
    }

    /// The Communities panel's empty state (no communities
    /// joined): the native illustration, heading and paragraph,
    /// centered in the panel, with the accent link under them.
    /// The link is the native one: WA Web points "See example
    /// communities" at the About communities help page, so the
    /// click opens that page in the browser. Native shows no
    /// create row in this state; creation lives in the New chat
    /// page, as it does here.
    fn draw_communities_empty(ui: &mut egui::Ui, t: Tokens) {
        let size = crate::empty_states::Pictogram::CommunitiesIntro.display_size();
        let wrap_w = (ui.available_width() - 56.0).max(120.0);
        let painter = ui.painter().clone();
        // The native paragraph is centered, line by line.
        // Wrap it by hand with measured word widths: the
        // centered LayoutJob galley does not report the
        // wrapped width reliably in this egui version.
        let body_font = egui::FontId::proportional(tokens::community::BODY_SIZE);
        let mut body_lines: Vec<std::sync::Arc<egui::Galley>> = Vec::new();
        let mut current = String::new();
        for word in crate::i18n::t("communities.empty_body").split(' ') {
            let trial =
                if current.is_empty() { word.to_owned() } else { format!("{current} {word}") };
            let fits = painter
                .layout_no_wrap(trial.clone(), body_font.clone(), rgb(t.text_secondary))
                .size()
                .x
                <= wrap_w;
            if fits || current.is_empty() {
                current = trial;
            } else {
                body_lines.push(painter.layout_no_wrap(
                    current,
                    body_font.clone(),
                    rgb(t.text_secondary),
                ));
                current = word.to_owned();
            }
        }
        if !current.is_empty() {
            body_lines.push(painter.layout_no_wrap(current, body_font, rgb(t.text_secondary)));
        }
        let body_line_h = body_lines.first().map_or(19.0, |g| g.size().y);
        let body_h = body_line_h * body_lines.len() as f32;
        let link_galley = painter.layout_no_wrap(
            crate::i18n::t("communities.see_examples"),
            crate::theme::medium(tokens::community::BODY_SIZE),
            rgb(t.accent),
        );
        // Illustration, heading, paragraph, link, with the gaps
        // the native block keeps between them.
        let block_h = size.y + 24.0 + 26.0 + 8.0 + body_h + 16.0 + link_galley.size().y;
        // Paint from the allocated rect, never from the
        // viewport: anchored to the clip rect, the block
        // re-centres on the visible region every frame, so
        // when the viewport is shorter than the block its
        // lower half paints below the fold and scrolling
        // (which moves the viewport, and the paint with it)
        // never reveals it. When the block fits, a spacer
        // above the allocation keeps the native centring.
        let viewport = ui.clip_rect();
        let centre_pad = (viewport.height() - block_h) / 2.0;
        if centre_pad > 0.0 {
            ui.add_space(centre_pad);
        }
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), block_h), Sense::hover());
        let cx = rect.center().x;
        let mut y = rect.top();
        let img_rect = egui::Rect::from_min_size(Pos2::new(cx - size.x / 2.0, y), size);
        crate::empty_states::paint_pictogram(
            ui,
            crate::empty_states::Pictogram::CommunitiesIntro,
            img_rect,
        );
        y += size.y + 24.0;
        painter.text(
            Pos2::new(cx, y + 13.0),
            egui::Align2::CENTER_CENTER,
            crate::i18n::t("communities.empty_title"),
            crate::theme::semibold(tokens::community::EMPTY_TITLE_SIZE),
            rgb(t.text_primary),
        );
        y += 26.0 + 8.0;
        for line in &body_lines {
            painter.galley(
                Pos2::new(cx - line.size().x / 2.0, y),
                line.clone(),
                rgb(t.text_secondary),
            );
            y += body_line_h;
        }
        y += 16.0;
        let link_rect = egui::Rect::from_min_size(
            Pos2::new(cx - link_galley.size().x / 2.0, y),
            link_galley.size(),
        );
        let resp =
            ui.interact(link_rect, egui::Id::unique("communities_see_examples"), Sense::click());
        painter.galley(link_rect.min, link_galley, rgb(t.accent));
        if resp.hovered() {
            painter.line_segment(
                [link_rect.left_bottom(), link_rect.right_bottom()],
                egui::Stroke::new(1.0, rgb(t.accent)),
            );
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            let _ = open::that("https://faq.whatsapp.com/495856382464992");
        }
    }

    /// The Communities overview. A LEFT panel (the owner's
    /// left-panel rule: secondary lists never take the full
    /// screen). Each community is a header row followed by its
    /// announcement chat row and its group rows, the children
    /// indented under the header on a connector line so their
    /// ownership reads at a glance; the groups truncate to the
    /// first few under a See all link that opens the community's
    /// home. The header row opens the community's home in
    /// this panel; the child rows open their chats.
    pub(crate) fn draw_communities_panel(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        // The create flow is a full in-panel page, like
        // native: while it is open it replaces the overview
        // in this panel instead of floating as a dialog.
        if self.panels.community_create_open {
            let panel = self
                .list_panel(root)
                .frame(
                    egui::Frame::new()
                        .fill(rgb(t.bg_panel))
                        .inner_margin(egui::Margin::symmetric(
                            crate::theme::LIST_PANEL_INSET_X,
                            8,
                        )),
                )
                .show(root, |ui| {
                    community_create::draw_create_community_page(self, ui);
                });
            crate::widgets::soft_right_edge(root, panel.response.rect, t);
            return;
        }
        // The demo photo is demo-only; live rows resolve each
        // community's own picture below.
        community_query::ensure_demo_cover(self, root.ctx());
        community_query::refresh_participating_once(self);
        let communities = self.communities();
        let cover = if self.session.live_mode { None } else { self.media.photo_texture.clone() };
        // Live mode: each community's own picture through the
        // shared avatar pipeline, keyed by its announcement
        // chat: the rows used to paint the
        // seed color unconditionally in live mode because no
        // photo was ever requested for them. The seed color
        // remains only as the fallback while no photo exists.
        let mut row_photos: Vec<(u64, Option<egui::TextureHandle>)> = Vec::new();
        if self.session.live_mode {
            let ctx = root.ctx().clone();
            for community in &communities {
                let jid = self
                    .session
                    .live
                    .as_ref()
                    .and_then(|s| s.jids.get(&community.announcement_chat_id))
                    .cloned();
                let tex = match jid {
                    Some(jid) => {
                        self.ensure_avatar(&ctx, &jid);
                        self.live_avatar(&jid).cloned()
                    }
                    None => None,
                };
                row_photos.push((community.id, tex));
            }
        }
        // The inline rows' data, resolved before the panel
        // paints (the paint pass borrows the rows while the
        // resolvers need the app): each community's
        // announcement chat and its joined groups, plus the
        // group rows' photos through the shared funnel.
        let photo_ctx = root.ctx().clone();
        let mut inline: Vec<InlineRows> = Vec::new();
        for community in &communities {
            let announcement = self.community_announcement(community);
            let groups = self.community_your_groups(community);
            let row_chats: Vec<&Chat> = groups.iter().collect();
            let photos = self.community_group_photos(&photo_ctx, &row_chats);
            inline.push(InlineRows { announcement, groups, photos });
        }
        let mut open_chat: Option<u64> = None;
        let mut open_home: Option<u64> = None;
        let mut create_new = false;
        let panel = self
            .list_panel(root)
            .frame(
                egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(egui::Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 8)),
            )
            .show(root, |ui| {
                // Header: the shared panel treatment, the
                // destination's title at semibold 22 and the
                // outline plus circle that opens the create
                // flow (the same flow the New community lead row
                // opens), the reference panel's construction.
                // Navigation between destinations is the rail's
                // (or the bottom bar's) job, so no back chevron
                // rides here.
                ui.horizontal(|ui| {
                    crate::widgets::panel_title(ui, t, &crate::i18n::t("communities.title"));
                    // The header plus rides only once a community
                    // exists: the native empty panel carries the
                    // title alone (creation there lives in the
                    // New chat page, as in native).
                    if !communities.is_empty() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::widgets::outline_plus_circle(
                                ui,
                                t,
                                "communities_header_plus",
                                &crate::i18n::t("community.new"),
                            ) {
                                create_new = true;
                            }
                        });
                    }
                });
                ui.add_space(SP_3);
                crate::widgets::show_scroll_area_at_panel_edge(
                    ui,
                    "communities_list",
                    egui::ScrollArea::vertical().auto_shrink([false, false]).content_margin(
                        egui::Margin {
                            bottom: self.nav_scroll_inset() as i8,
                            ..Default::default()
                        },
                    ),
                    |ui| {
                        // The lead row: New community, in the same row
                        // language as the community rows below it (a
                        // squircle where their cover thumbs sit, the
                        // same label position). The native row's
                        // squircle is solid accent carrying the white
                        // community-trio glyph, and the row carries no
                        // trailing chevron (owner's native frame,
                        // image-0d96c6ac.png: 48 pt accent squircle,
                        // trio ink 0.57 of the squircle). It opens the
                        // create form; the backend exposes a real
                        // creation command, so the row is a working
                        // entry, not a placeholder.
                        if communities.is_empty() {
                            Self::draw_communities_empty(ui, t);
                        } else {
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), crate::chat_list::ROW_H),
                                Sense::click(),
                            );
                            // The shared opaque step wash (this
                            // row's cover-thumb geometry is its own;
                            // its state wash is not).
                            crate::widgets::paint_list_row_wash(
                                ui,
                                t,
                                rect,
                                &resp,
                                "community_new_row",
                                false,
                            );
                            let thumb = egui::Rect::from_min_size(
                                Pos2::new(rect.left() + 8.0, rect.center().y - 24.0),
                                Vec2::splat(48.0),
                            );
                            ui.painter().rect_filled(
                                thumb,
                                CornerRadius::same(tokens::RADIUS_SMALL),
                                rgb(t.accent),
                            );
                            // The trio's ink spans 0.87 of its draw
                            // size; 31 puts the ink at 0.56 of the
                            // squircle, the native frame's 0.57.
                            crate::icons::draw(
                                ui.painter(),
                                crate::icons::Icon::Communities,
                                thumb.center(),
                                31.0,
                                rgb(t.on_accent()),
                                rgb(t.accent),
                            );
                            ui.painter().text(
                                Pos2::new(thumb.right() + 12.0, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                crate::i18n::t("community.new"),
                                crate::theme::medium(tokens::community::TITLE_SIZE),
                                rgb(t.text_primary),
                            );
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                create_new = true;
                            }
                        }
                        for (community, rows) in communities.iter().zip(inline.iter()) {
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 62.0),
                                Sense::click(),
                            );
                            // The shared opaque step wash (the
                            // cover-thumb geometry stays its own;
                            // the state wash does not).
                            crate::widgets::paint_list_row_wash(
                                ui,
                                t,
                                rect,
                                &resp,
                                ("community_overview_row", community.id),
                                false,
                            );
                            // Cover thumb: the community tile
                            // (its photo center-cropped in demo
                            // mode, its own picture in live mode),
                            // or the seed pair with the trio glyph
                            // while no photo exists.
                            let thumb = egui::Rect::from_min_size(
                                Pos2::new(rect.left() + 8.0, rect.center().y - 24.0),
                                Vec2::splat(48.0),
                            );
                            let row_cover = if self.session.live_mode {
                                row_photos
                                    .iter()
                                    .find(|(id, _)| *id == community.id)
                                    .and_then(|(_, tex)| tex.clone())
                            } else {
                                cover.clone()
                            };
                            crate::widgets::paint_community_tile(
                                ui,
                                thumb,
                                community.avatar_seed,
                                row_cover.as_ref().map(|tex| tex.id()),
                            );
                            let text_left = thumb.right() + 12.0;
                            let name_budget = (rect.right() - 16.0 - text_left).max(0.0);
                            let name_text = crate::widgets::ellipsize(
                                ui,
                                &community.name,
                                crate::theme::semibold(tokens::community::ROW_NAME_SIZE),
                                name_budget,
                            );
                            ui.painter().text(
                                Pos2::new(text_left, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                name_text,
                                crate::theme::semibold(tokens::community::ROW_NAME_SIZE),
                                rgb(t.text_primary),
                            );
                            // The header row opens the
                            // community's home in the content
                            // area: a community is its own
                            // surface, not a plain group, and
                            // the home is where its groups,
                            // archive and management live.
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                open_home = Some(community.id);
                            }
                            let children =
                                panel_children(ui, t, community.id, rows, thumb.center().x);
                            if children.open_chat.is_some() {
                                open_chat = children.open_chat;
                            }
                            if children.open_home.is_some() {
                                open_home = children.open_home;
                            }
                        }
                    },
                );
            });
        crate::widgets::soft_right_edge(root, panel.response.rect, t);
        if create_new {
            self.panels.community_create_open = true;
        }
        if let Some(id) = open_home {
            self.panels.open_community = Some(id);
            self.panels.community_home_from_overview = true;
        }
        if let Some(id) = open_chat {
            // The panel stays; the chat opens in the content
            // area like any chat picked from a list.
            self.open_community_chat(id);
        }
    }

    /// The community home's back affordance: entered from the
    /// Communities overview panel, back returns the panel to
    /// the overview (the screen is already Communities, the
    /// assignment just makes that explicit); entered any other
    /// way, it just closes the home and the panel returns to
    /// the current screen's own panel.
    fn close_home_from_back(&mut self) {
        if self.panels.community_home_from_overview {
            self.panels.community_home_from_overview = false;
            self.panels.open_community = None;
            self.shell.screen = crate::state::Screen::Communities;
        } else {
            self.panels.open_community = None;
        }
    }

    /// Applies the community home's toggle intents: the
    /// description expander, the archive expander and the Add
    /// group section, each keyed to the open community.
    fn apply_home_toggles(
        &mut self,
        community_id: u64,
        desc_expanded: bool,
        archive_open: bool,
        intents: &CommunityIntents,
    ) {
        if intents.toggle_desc {
            self.panels.community_desc_expanded =
                if desc_expanded { None } else { Some(community_id) };
        }
        if intents.toggle_archive {
            self.panels.community_archive_open =
                if archive_open { None } else { Some(community_id) };
        }
        if intents.toggle_add_group {
            self.panels.community_add_group_open =
                if self.panels.community_add_group_open == Some(community_id) {
                    None
                } else {
                    Some(community_id)
                };
        }
    }

    /// Opens a chat picked on the community home: closes the
    /// home, remembers it as the place the back affordance in
    /// the conversation header returns to, and selects the chat.
    /// The demo announcement chat is not part of demo_chats()
    /// and never joins it: it loads into the detached slot with
    /// its announcement messages, and the normal selection path
    /// reads it from there. An already-loaded detached copy is
    /// kept, so messages sent in the announcement view survive
    /// leaving and returning. In live mode every community chat
    /// is a real listed group already, so nothing is loaded.
    pub(crate) fn open_community_chat(&mut self, id: u64) {
        self.panels.community_origin = self.panels.open_community;
        self.panels.open_community = None;
        self.panels.community_home_from_overview = false;
        if !self.chatlist.chats.iter().any(|c| c.id == id)
            && self.conversation.detached_chat.as_ref().is_none_or(|c| c.id != id)
        {
            if !self.session.live_mode && id == demo_announcement_chat().id {
                let mut announcement = demo_announcement_chat();
                announcement.messages = demo_announcement_messages();
                self.conversation.detached_chat = Some(announcement);
            } else if let Some(chat) =
                self.session.session_announcements.iter().find(|c| c.id == id).cloned()
            {
                // A session-created community's announcement chat
                // loads into the detached slot the same way, so it
                // can be read and posted to without ever joining
                // the chat list.
                self.conversation.detached_chat = Some(chat);
            }
        }
        self.select_chat_now(id);
    }

    /// Links one group into a community (the home's link
    /// picker). The backend's per-group ChatCommunity answer
    /// files the group under the community; a refusal lands as
    /// the CommunityGroupsLinked failure notice.
    pub(crate) fn link_community_group(&mut self, parent_id: u64, group_id: u64) {
        let (Some(parent_jid), Some(group_jid)) =
            (self.live_jid(parent_id), self.live_jid(group_id))
        else {
            return;
        };
        if self.send_backend_outcome(backend::BackendCommand::LinkCommunityGroups {
            community_jid: parent_jid,
            group_jids: vec![group_jid],
        }) {
            self.panels.community_link_picker_open = false;
            self.shell.notice = Some(Notice::busy(crate::i18n::t("community.linking")));
        }
    }

    /// Unlinks one group from its community, after the
    /// confirmation modal. The group survives as a standalone
    /// group; the backend's ChatCommunity answer clears its
    /// parent locally.
    pub(crate) fn unlink_community_group(&mut self, parent_id: u64, group_id: u64) {
        let (Some(parent_jid), Some(group_jid)) =
            (self.live_jid(parent_id), self.live_jid(group_id))
        else {
            return;
        };
        if self.send_backend_outcome(backend::BackendCommand::UnlinkCommunityGroups {
            community_jid: parent_jid,
            group_jids: vec![group_jid],
        }) {
            self.shell.notice = Some(Notice::busy(crate::i18n::t("community.unlinking")));
        }
    }

    /// Creates a subgroup in the community from the home's
    /// name draft. An empty name is spoken as a validation
    /// notice, never a silent no-op.
    pub(crate) fn create_community_subgroup(&mut self, parent_id: u64) {
        let name = self.panels.community_subgroup_name.trim().to_owned();
        if name.is_empty() {
            self.shell.notice = Some(Notice::info(crate::i18n::t("community.name_required")));
            return;
        }
        let Some(parent_jid) = self.live_jid(parent_id) else {
            return;
        };
        if self.send_backend_outcome(backend::BackendCommand::CreateCommunitySubgroup {
            community_jid: parent_jid,
            name,
        }) {
            self.panels.community_subgroup_name.clear();
            self.shell.notice = Some(Notice::busy(crate::i18n::t("community.creating_subgroup")));
        }
    }

    /// Removes one member from the whole community, after the
    /// confirmation modal: the parent group and every linked
    /// subgroup lose them at once. The refreshed parent member
    /// list is the backend's answer.
    pub(crate) fn remove_community_member(&mut self, parent_id: u64, address: String) {
        let Some(parent_jid) = self.live_jid(parent_id) else {
            return;
        };
        if self.send_backend_outcome(backend::BackendCommand::RemoveCommunityParticipants {
            community_jid: parent_jid,
            participants: vec![address],
        }) {
            self.shell.notice = Some(Notice::busy(crate::i18n::t("notice.updating_members")));
        }
    }

    /// Deactivates the community, after the confirmation
    /// modal. The local removal waits for the backend's
    /// CommunityDeactivated answer.
    pub(crate) fn deactivate_community(&mut self, parent_id: u64) {
        let Some(parent_jid) = self.live_jid(parent_id) else {
            return;
        };
        if self.send_backend_outcome(backend::BackendCommand::DeactivateCommunity {
            community_jid: parent_jid,
        }) {
            self.shell.notice = Some(Notice::busy(crate::i18n::t("community.deactivating")));
        }
    }

    /// Applies the backend's CommunityDeactivated answer: the
    /// subgroups keep their chats and lose the parent tag, a
    /// session-created registration under the same name goes,
    /// and the parent chat is deleted like any deleted chat.
    /// An open home for the community closes.
    pub(crate) fn apply_community_deactivated(&mut self, community_jid: &str) {
        let parent_id = crate::live::jid_id(community_jid);
        let children: Vec<u64> = self
            .session
            .chat_parents
            .iter()
            .filter(|(_, p)| **p == parent_id)
            .map(|(c, _)| *c)
            .filter(|c| *c != parent_id)
            .collect();
        for child in children {
            self.session.chat_parents.remove(&child);
            if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == child) {
                chat.community = None;
            }
        }
        self.session.chat_parents.remove(&parent_id);
        if let Some(parent) = self.chatlist.chats.iter().find(|c| c.id == parent_id) {
            let name = parent.title.clone();
            self.session.session_communities.retain(|c| c.name != name);
        }
        self.apply_chat_deleted(parent_id, community_jid);
        self.panels.open_community = None;
        self.panels.community_home_from_overview = false;
        self.clear_busy_notice();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        community_query::collapsed_description, joinable_member_line, member_count_from_subtitle,
        DESC_COLLAPSED_CHARS,
    };

    #[test]
    fn short_description_is_unchanged() {
        assert_eq!(collapsed_description("A small community."), "A small community.");
        assert_eq!(collapsed_description(""), "");
    }

    #[test]
    fn member_count_from_subtitle_counts_named_plus_extra() {
        assert_eq!(member_count_from_subtitle("Members, Sarah, Mike, +84"), Some(86));
        assert_eq!(member_count_from_subtitle("Members, David, Emma, +42"), Some(44));
        assert_eq!(member_count_from_subtitle("Members, Solo"), Some(1));
    }

    #[test]
    fn member_count_from_subtitle_rejects_other_shapes() {
        assert_eq!(member_count_from_subtitle(""), None);
        assert_eq!(member_count_from_subtitle("Members"), None);
        assert_eq!(member_count_from_subtitle("Members, A, +x"), None);
        assert_eq!(member_count_from_subtitle("Members, A, "), None);
        assert_eq!(member_count_from_subtitle("Sarah, Mike, +84"), None);
    }

    #[test]
    fn joinable_member_line_uses_the_demo_member_list() {
        let groups = core::model::demo_community_other_groups(1);
        assert_eq!(joinable_member_line(&groups[0]), "86 members");
        assert_eq!(joinable_member_line(&groups[1]), "44 members");
    }

    #[test]
    fn joinable_member_line_uses_the_live_server_count() {
        // A live subgroup chat carries no subtitle and no
        // preview sender; the server count sits in the preview
        // slot. The demo fixture stands in for that shape with
        // its own fields cleared.
        let mut chat = core::model::demo_community_other_groups(1).remove(0);
        chat.subtitle = String::new();
        chat.preview = "267 members".to_owned();
        chat.preview_sender = None;
        assert_eq!(joinable_member_line(&chat), "267 members");
    }

    #[test]
    fn joinable_member_line_is_empty_when_the_count_is_unknown() {
        let mut chat = core::model::demo_community_other_groups(1).remove(0);
        chat.subtitle = String::new();
        chat.preview = String::new();
        chat.preview_sender = None;
        assert_eq!(joinable_member_line(&chat), "");
    }

    #[test]
    fn exactly_at_limit_description_is_unchanged() {
        let desc = "a".repeat(DESC_COLLAPSED_CHARS);
        assert_eq!(collapsed_description(&desc), desc);
    }

    #[test]
    fn long_description_is_truncated_with_ellipsis() {
        let desc = "a".repeat(DESC_COLLAPSED_CHARS + 40);
        let out = collapsed_description(&desc);
        assert_eq!(out, format!("{}...", "a".repeat(DESC_COLLAPSED_CHARS)));
    }

    #[test]
    fn truncation_never_splits_a_cluster() {
        // A ZWJ family emoji straddling the cut goes whole or
        // not at all; the raw char take left a dangling joiner.
        let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
        let desc = format!("{}{family}{}", "a".repeat(136), "b".repeat(50));
        assert_eq!(collapsed_description(&desc), format!("{}...", "a".repeat(136)));
        // A flag is a regional-indicator pair: half a flag is
        // not a flag.
        let flag = "\u{1f1ee}\u{1f1e9}";
        let desc = format!("{}{flag}{}", "a".repeat(139), "b".repeat(50));
        assert_eq!(collapsed_description(&desc), format!("{}...", "a".repeat(139)));
    }

    #[test]
    fn truncation_cuts_on_a_char_boundary() {
        // Multi-byte characters: the cut must land on a char
        // boundary, never inside a character.
        let desc = "é".repeat(DESC_COLLAPSED_CHARS + 10);
        let out = collapsed_description(&desc);
        assert_eq!(out, format!("{}...", "é".repeat(DESC_COLLAPSED_CHARS)));
    }

    #[test]
    fn truncation_lands_on_a_word_boundary() {
        // Ten-letter words separated by spaces: the raw char cut
        // would land inside the thirteenth word, so the collapsed
        // text backs up to the end of the twelfth word instead.
        let desc = ["abcdefghij"; 20].join(" ");
        let out = collapsed_description(&desc);
        let words = ["abcdefghij"; 12].join(" ");
        assert_eq!(out, format!("{words}..."));
    }

    #[test]
    fn truncation_trims_trailing_space_before_the_ellipsis() {
        let mut desc = "a".repeat(DESC_COLLAPSED_CHARS - 1);
        desc.push(' ');
        desc.push_str(&"b".repeat(20));
        let out = collapsed_description(&desc);
        assert_eq!(out, format!("{}...", "a".repeat(DESC_COLLAPSED_CHARS - 1)));
    }
}

#[cfg(test)]
mod avatar_photo_tests {
    //! The community home's group rows must wear the same
    //! resolved photo the chat list paints for the same chat:
    //! in a live session a group's real picture comes through
    //! the shared funnel (`App::chat_avatar_photo`), and a row
    //! that paints the fallback disc instead drops it. These
    //! tests stage a fake live session whose avatar pipeline
    //! has already decoded a distinct texture per group, then
    //! paint the real home and inspect the frame's meshes.

    use crate::live::{LinkStatus, LiveSession};
    use crate::state::{App, Args};
    use core::model::{Chat, ChatKind};
    use std::collections::{HashMap, HashSet};

    const ANN_ID: u64 = 101;
    const GROUP_ID: u64 = 102;
    const CANDIDATE_ID: u64 = 103;
    const NO_PHOTO_ID: u64 = 104;
    const ANN_JID: &str = "111111111111111111@g.us";
    const GROUP_JID: &str = "222222222222222222@g.us";
    const CANDIDATE_JID: &str = "333333333333333333@g.us";
    const NO_PHOTO_JID: &str = "444444444444444444@g.us";
    const COMMUNITY_NAME: &str = "Proof Community";

    fn session() -> LiveSession {
        let (cmd_tx, _cmd_rx) = std::sync::mpsc::channel::<backend::BackendCommand>();
        let (_evt_tx, evt_rx) = std::sync::mpsc::channel::<backend::BackendEvent>();
        LiveSession {
            saved_contacts: HashMap::new(),
            saved_contact_forms: HashMap::new(),
            retired_contact_forms: HashMap::new(),
            saved_contacts_report_step: 0,
            orphaned_contact_forms: HashSet::new(),
            chat_positions: HashMap::new(),
            pending_archive: None,
            channels: backend::BackendChannels { commands: cmd_tx, events: evt_rx },
            status: LinkStatus::Linked,
            qr: None,
            qr_expires_at: None,
            pair_code: None,
            pair_code_at: None,
            passkey: None,
            passkey_ceremony: Default::default(),
            account: String::new(),
            meta_ai_jid: None,
            connected_at: None,
            syncing: false,
            sync_paused: false,
            sync_last_activity: None,
            synced_once: false,
            sync_percent: None,
            sync_completed_at: None,
            sync_finishing: false,
            roster_generation: 0,
            archive_starred_generation: 0,
            seeded_unread: HashSet::new(),
            msg_index: HashMap::new(),
            msg_index_complete: HashSet::new(),
            ephemeral_index: std::collections::BTreeMap::new(),
            store: None,
            jids: HashMap::new(),
            messages: HashMap::new(),
            times: HashMap::new(),
            fake: false,
            logout_requested: false,
            flags: HashMap::new(),
            engaged_chats: HashSet::new(),
            photo_refs: HashMap::new(),
            voice_refs: HashMap::new(),
            video_refs: HashMap::new(),
            video_thumbs: HashMap::new(),
            poster_refs: HashMap::new(),
            video_dims: HashMap::new(),
            document_refs: HashMap::new(),
            gif_videos: HashSet::new(),
            sticker_anim: HashMap::new(),
            sticker_thumbs: HashMap::new(),
            document_thumbs: HashMap::new(),
            location_thumbs: HashMap::new(),
            preview_thumbs: HashMap::new(),
            view_once_ids: HashSet::new(),
            verified_names: HashMap::new(),
            verified_levels: HashMap::new(),
            verified_checked: HashSet::new(),
            sticker_refs: HashMap::new(),
            photo_thumbs: HashMap::new(),
            message_mentions: HashMap::new(),
            names: HashMap::new(),
            avatar_bytes: HashMap::new(),
            media_thumb_budget: crate::live::ByteBudget::default(),
            avatar_byte_budget: crate::live::ByteBudget::default(),
            avatar_missing: HashMap::new(),
            avatar_requested: HashSet::new(),
            history: HashMap::new(),
            channel_meta: HashMap::new(),
            channel_infos: HashMap::new(),
            server_ids: HashMap::new(),
            channel_history: HashMap::new(),
            pending_channel_votes: HashMap::new(),
            channels_list_requested: false,
            channel_directory: Vec::new(),
            channel_directory_requested: false,
            channel_info_requested: HashSet::new(),
            history_armed: HashSet::new(),
            paged_chats: HashSet::new(),
            paged_to_start: HashSet::new(),
            history_boundary: HashSet::new(),
            poll_ballots: HashMap::new(),
            event_ballots: HashMap::new(),
        }
    }

    fn group_chat(id: u64, title: &str, community: Option<&str>, seed: u8) -> Chat {
        Chat {
            id,
            kind: ChatKind::Group,
            title: title.to_owned(),
            subtitle: String::new(),
            preview: String::new(),
            preview_sender: None,
            preview_mine: false,
            preview_delivery: None,
            preview_media: None,
            time: String::new(),
            unread: 0,
            mentions: 0,
            pinned: false,
            muted: false,
            mute_until: 0,
            favorite: false,
            avatar_seed: seed,
            verified: false,
            meta_ai: false,
            community: community.map(str::to_owned),
            archived: false,
            locked: false,
            ephemeral_secs: 0,
            messages: Vec::new(),
        }
    }

    struct Proof {
        app: App,
        ctx: egui::Context,
        ann_tex: egui::TextureId,
        group_tex: egui::TextureId,
        candidate_tex: egui::TextureId,
    }

    /// A live session holding one community (announcement
    /// group 101, member group 102, photo-less member group
    /// 104) plus an unlinked admin group 103, with a decoded
    /// avatar texture staged per JID, exactly the state the
    /// avatar pipeline reaches once the pictures have landed.
    fn proof_app() -> Proof {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = App::new(Args::for_test(), &ctx);
        app.session.live = None;
        app.session.live_mode = false;
        let mut session = session();
        session.jids.insert(ANN_ID, ANN_JID.to_owned());
        session.jids.insert(GROUP_ID, GROUP_JID.to_owned());
        session.jids.insert(CANDIDATE_ID, CANDIDATE_JID.to_owned());
        session.jids.insert(NO_PHOTO_ID, NO_PHOTO_JID.to_owned());
        app.session.live = Some(session);
        app.session.live_mode = true;
        let solid = |name: &'static str, color: egui::Color32| {
            ctx.load_texture(
                name,
                egui::ColorImage::new([8, 8], vec![color; 8 * 8]),
                egui::TextureOptions::default(),
            )
        };
        let ann = solid("proof-ann", egui::Color32::from_rgb(200, 30, 30));
        let grp = solid("proof-group", egui::Color32::from_rgb(30, 200, 30));
        let cand = solid("proof-candidate", egui::Color32::from_rgb(30, 30, 200));
        app.media.live_avatar_textures.insert(ANN_JID.to_owned(), ann.clone());
        app.media.live_avatar_textures.insert(GROUP_JID.to_owned(), grp.clone());
        app.media.live_avatar_textures.insert(CANDIDATE_JID.to_owned(), cand.clone());
        app.chatlist.chats = vec![
            group_chat(ANN_ID, "Proof Announcements", Some(COMMUNITY_NAME), 7),
            group_chat(GROUP_ID, "Proof Group", Some(COMMUNITY_NAME), 8),
            group_chat(CANDIDATE_ID, "Proof Candidate", None, 9),
            group_chat(NO_PHOTO_ID, "Proof No Photo", Some(COMMUNITY_NAME), 10),
        ];
        app.session.chat_parents.insert(ANN_ID, ANN_ID);
        app.panels.groups.own_admin.insert(ANN_ID, true);
        app.panels.groups.own_admin.insert(CANDIDATE_ID, true);
        app.panels.groups.members_requested.insert(ANN_ID);
        app.panels.community_link_picker_open = true;
        app.panels.community_add_group_open = Some(1);
        app.panels.open_community = Some(1);
        Proof { app, ctx, ann_tex: ann.id(), group_tex: grp.id(), candidate_tex: cand.id() }
    }

    fn paint_home(app: &mut App, ctx: &egui::Context, time: f64) -> egui::FullOutput {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1180.0, 760.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            events: Vec::new(),
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("community-proof-root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            app.draw_community_home(&mut root);
        });
        out.textures_delta.clear();
        out
    }

    fn mesh_texture_ids(out: &egui::FullOutput) -> HashSet<egui::TextureId> {
        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Mesh(mesh) => Some(mesh.texture_id),
                // The community tile paints its photo as a
                // rounded Rect with a texture brush, not a mesh.
                egui::Shape::Rect(rect) => rect.brush.as_ref().map(|brush| brush.fill_texture_id),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_funnel_resolves_the_group_photos_the_rows_display() {
        // Control: the shared funnel resolves a real photo
        // for the member group and the link candidate (the
        // chat list paints both for the very same chats), and
        // resolves nothing for the group whose picture never
        // landed.
        let mut proof = proof_app();
        let (group, candidate, no_photo) = {
            let find =
                |id: u64| proof.app.chatlist.chats.iter().find(|c| c.id == id).unwrap().clone();
            (find(GROUP_ID), find(CANDIDATE_ID), find(NO_PHOTO_ID))
        };
        assert_eq!(proof.app.chat_avatar_photo(&proof.ctx, &group), Some(proof.group_tex));
        assert_eq!(proof.app.chat_avatar_photo(&proof.ctx, &candidate), Some(proof.candidate_tex));
        assert_eq!(proof.app.chat_avatar_photo(&proof.ctx, &no_photo), None);
    }

    #[test]
    fn admin_home_rows_paint_the_resolved_group_photos() {
        // The admin view paints member groups through the
        // managed row and link candidates through the join
        // row: both must wear the resolved photo, not the
        // fallback glyph.
        let mut proof = proof_app();
        let mut out = paint_home(&mut proof.app, &proof.ctx, 0.05);
        for frame in 1..3 {
            out = paint_home(&mut proof.app, &proof.ctx, 0.05 * f64::from(frame + 1));
        }
        let ids = mesh_texture_ids(&out);
        assert!(
            ids.contains(&proof.ann_tex),
            "control: the cover and identity block paint the community photo"
        );
        assert!(
            ids.contains(&proof.group_tex),
            "the managed group row must paint the group's resolved photo"
        );
        assert!(
            ids.contains(&proof.candidate_tex),
            "the link candidate row must paint the candidate's resolved photo"
        );
    }

    #[test]
    fn member_home_rows_paint_the_resolved_group_photo() {
        // The non-admin view paints member groups through
        // the shared chat row: it must wear the resolved
        // photo too.
        let mut proof = proof_app();
        proof.app.panels.groups.own_admin.insert(ANN_ID, false);
        proof.app.panels.community_link_picker_open = false;
        let mut out = paint_home(&mut proof.app, &proof.ctx, 0.05);
        for frame in 1..3 {
            out = paint_home(&mut proof.app, &proof.ctx, 0.05 * f64::from(frame + 1));
        }
        let ids = mesh_texture_ids(&out);
        assert!(
            ids.contains(&proof.group_tex),
            "the member group row must paint the group's resolved photo"
        );
    }
}

#[cfg(test)]
#[path = "community_view_tests.rs"]
mod community_view_tests;

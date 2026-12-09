//! Profile-dock setup: the context the dock draws from, and the
//! preamble computations that fill it. All helpers here are pure
//! moves of `draw_profile_dock`'s preamble; the orchestrator in
//! panel.rs only assembles the context and calls the draw steps.

use super::super::dock::{dock_row, profile_header, profile_user_body};
use super::super::{ProfileIntents, ProfileKind};
use crate::icons::Icon;
use crate::state::App;
use crate::theme::{rgb, SP_2, SP_3};
use crate::tokens;
use core::model::{Chat, ChatKind, Community};
use eframe::egui::{self, RichText};

/// Everything `draw_profile_dock` computes before it paints, plus the
/// flags the draw collects. Owned values only, so the draw helpers
/// take `&mut ProfileDockCtx` next to `&mut App` with no borrow fight.
pub(crate) struct ProfileDockCtx {
    pub t: core::theme::Tokens,
    pub egui_ctx: egui::Context,
    pub chat: Chat,
    pub kind: ProfileKind,
    pub community: Option<Community>,
    pub exiting: bool,
    pub header_photo: crate::widgets::AvatarPhoto,
    pub live_members: Option<Vec<crate::state::MemberRow>>,
    pub close: bool,
    pub edit_pencil: bool,
    pub toggle_mute: bool,
    pub open_sibling: Option<u64>,
    pub group_photo_pick: bool,
    pub intents: ProfileIntents,
    pub gallery_actions: super::super::gallery::GalleryActions,
    pub disappearing_actions: super::super::disappearing::DisappearingActions,
    pub subpage_actions: super::super::subpages::DockSubpageActions,
    pub dock_commands: Vec<backend::BackendCommand>,
    pub demo_allowed: bool,
    pub business_share: bool,
    pub add_contact: bool,
    pub members: Vec<String>,
    pub extra_members: usize,
    pub media_count: usize,
    pub link_count: usize,
    pub doc_count: usize,
    pub strip_tiles: Vec<Option<(egui::TextureId, f32)>>,
    pub siblings: Vec<(u64, String)>,
    pub user_id_line: Option<String>,
    pub subtitle: String,
    pub user_about: Option<String>,
    pub user_username: Option<String>,
    pub common_groups: Vec<super::super::contact::CommonGroup>,
    pub contact_rows: super::super::dock::ContactRows,
    pub ai_description: String,
    pub ai_suggestions: Vec<String>,
    pub header_title: String,
    pub info_title: String,
    pub takeover: bool,
}

pub(crate) fn profile_dock_fetch_business(app: &mut App, chat: &Chat, kind: ProfileKind) {
    if kind == ProfileKind::User {
        if let Some(jid) = app.live_jid(chat.id) {
            app.ensure_business_profile(&jid);
            // QA hook (--catalog): stage the catalog open
            // for this chat and kick its fetches, exactly
            // as the section's catalog row does on click.
            if app.panels.business.catalog_qa_open && app.panels.business.catalog_open_for.is_none()
            {
                app.panels.business.catalog_open_for = Some(jid.clone());
                let plan = app.panels.business.catalogs.get(&jid).map(|state| state.fetch_plan());
                let (fetch_catalog, fetch_collections) = match plan {
                    None => (true, true),
                    Some((catalog, collections)) => (catalog, collections),
                };
                let collections_sent = fetch_collections
                    && app.send_backend_outcome(backend::BackendCommand::FetchCollections {
                        chat_jid: jid.clone(),
                    });
                if fetch_catalog
                    && app.send_backend_outcome(backend::BackendCommand::FetchCatalog {
                        chat_jid: jid.clone(),
                        after: None,
                    })
                {
                    app.panels.business.catalogs.entry(jid.clone()).or_insert_with(|| {
                        crate::state::CatalogState {
                            products: Vec::new(),
                            after: None,
                            loading: true,
                            failed: None,
                            collections: None,
                            collections_failed: None,
                            collections_loading: false,
                            landed: false,
                        }
                    });
                }
                if collections_sent {
                    if let Some(state) = app.panels.business.catalogs.get_mut(&jid) {
                        state.collections_loading = true;
                    }
                }
            }
        }
    }
}

pub(crate) fn profile_dock_reset_form(app: &mut App, chat: &Chat) {
    if app.panels.profile_form_for != Some(chat.id) {
        // The gallery belongs to the chat it was opened
        // from; switching chats starts back at the profile.
        // The first open of a chat (no previous form) keeps
        // a section seeded for it, which is how the QA
        // flags stage the gallery.
        if matches!(app.panels.profile_form_for, Some(prev) if prev != chat.id) {
            app.panels.gallery_section = None;
            app.shell.disappearing_open = false;
            app.panels.profile_starred = false;
            app.panels.profile_chat_lock = false;
            app.panels.groups.profile_group_page = None;
            app.panels.profile_notifications = false;
        }
        app.panels.profile_form_for = Some(chat.id);
        app.panels.group_subject_edit = chat.title.clone();
        app.panels.group_desc_edit = String::new();
        app.panels.add_participant_input = String::new();
        app.panels.add_member_open = false;
        app.panels.groups.member_search.clear();
        app.panels.groups.member_search_open = false;
        app.panels.groups.members_expanded = false;
        app.panels.groups.member_label_open = false;
        // The member-label draft reseeds for the new chat.
        app.panels.groups.member_label_draft_chat = None;
    }
}

pub(crate) fn profile_dock_members(app: &App, chat: &Chat) -> (Vec<String>, usize) {
    let members: Vec<String> = if chat.kind == ChatKind::Group {
        if chat.subtitle.contains(',') && !chat.subtitle.contains("live") {
            chat.subtitle
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.starts_with('+'))
                .map(str::to_owned)
                .collect()
        } else {
            let mut seen: Vec<String> = Vec::new();
            for m in &app.conversation.conversation {
                if let Some(s) = &m.sender {
                    if !seen.contains(s) {
                        seen.push(s.clone());
                    }
                }
            }
            seen
        }
    } else {
        Vec::new()
    };
    let extra_members = chat
        .subtitle
        .split(',')
        .find_map(|part| {
            let part = part.trim();
            part.strip_prefix('+').and_then(|n| n.trim().parse::<usize>().ok())
        })
        .unwrap_or(0);
    (members, extra_members)
}

/// The profile dock media counts and strip tiles.
pub(crate) struct ProfileDockMedia {
    pub(crate) media_count: usize,
    pub(crate) link_count: usize,
    pub(crate) doc_count: usize,
    pub(crate) strip_tiles: Vec<Option<(egui::TextureId, f32)>>,
}

pub(crate) fn profile_dock_media(
    app: &mut App,
    chat: &Chat,
    demo_allowed: bool,
    ctx: &egui::Context,
) -> ProfileDockMedia {
    let count_source = app.profile_count_source(chat);
    let counts = core::model::conversation_counts(count_source);
    let (media_count, link_count, doc_count) = (counts.media, counts.links, counts.docs);
    // Cloned first: resolving textures borrows the
    // media state mutably, which the borrowed count
    // source would forbid.
    let strip_msgs: Vec<core::model::Message> = core::model::gallery_media(count_source)
        .into_iter()
        .rev()
        .filter(|m| !m.is_view_once())
        .take(4)
        .cloned()
        .collect();
    let strip_tiles =
        super::super::members_panel::group_strip_tiles(app, chat, &strip_msgs, demo_allowed, ctx);
    ProfileDockMedia { media_count, link_count, doc_count, strip_tiles }
}

pub(crate) fn profile_dock_siblings(app: &App, chat: &Chat) -> Vec<(u64, String)> {
    let siblings: Vec<(u64, String)> = chat
        .community
        .as_ref()
        .map(|name| {
            app.chatlist
                .chats
                .iter()
                .filter(|c| c.id != chat.id && c.community.as_deref() == Some(name.as_str()))
                .map(|c| (c.id, c.title.clone()))
                .collect()
        })
        .unwrap_or_default();
    siblings
}

pub(crate) fn profile_dock_subtitle(
    app: &mut App,
    chat: &Chat,
    kind: ProfileKind,
    members: &[String],
    extra_members: usize,
    user_id_line: &Option<String>,
    community: &Option<Community>,
) -> String {
    match kind {
        ProfileKind::Community => super::super::community::community_subtitle(community.as_ref()),
        ProfileKind::Group => {
            let n = members.len() + extra_members;
            if n > 0 {
                crate::i18n::tf("profile.member_count", "count", &n.to_string())
            } else {
                "Group".to_string()
            }
        }
        ProfileKind::Channel => {
            // The header line is the real follower count
            // from the channel metadata when it is on hand
            // (the directory and info paths carry it, the
            // MEX parser reads subscribers_count). Without
            // metadata the line falls back to the chat's
            // own subtitle, then the bare kind word rather
            // than a dangling separator after nothing.
            if let Some(m) = &app.channel_meta_for(chat.id) {
                crate::channels::followers_text(m.followers)
            } else if chat.subtitle.is_empty() {
                crate::i18n::t("profile.channel_plain")
            } else {
                crate::i18n::tf("profile.channel_line", "subtitle", &chat.subtitle)
            }
        }
        ProfileKind::Ai => crate::i18n::t("profile.meta_ai_line"),
        // Native prints the contact's number centered
        // under the name: the real number, resolved via
        // the LID-to-phone mapping for LID chats; a raw
        // LID never prints as a number.
        ProfileKind::User => match &user_id_line {
            Some(jid) => super::super::identity::contact_number_line(app, jid)
                .unwrap_or_else(|| app.header_subtitle(chat)),
            None => app.header_subtitle(chat),
        },
    }
}

pub(crate) fn profile_dock_user_about(
    app: &App,
    chat: &Chat,
    kind: ProfileKind,
    user_id_line: &Option<String>,
) -> Option<String> {
    let user_about: Option<String> = if kind == ProfileKind::User {
        if app.session.live_mode {
            user_id_line
                .as_ref()
                .and_then(|jid| app.session.contact_about.get(jid))
                .filter(|about| !about.trim().is_empty())
                .cloned()
        } else {
            let s = chat.subtitle.trim();
            let presence = s == "online"
                || s.starts_with("last seen")
                || s.starts_with("typing")
                || s.is_empty();
            if presence {
                None
            } else {
                Some(chat.subtitle.clone())
            }
        }
    } else {
        None
    };
    user_about
}

pub(crate) fn profile_dock_common_groups(
    app: &mut App,
    chat: &Chat,
    kind: ProfileKind,
    user_id_line: &Option<String>,
    ctx: &egui::Context,
) -> Vec<super::super::contact::CommonGroup> {
    let common_groups: Vec<super::super::contact::CommonGroup> = if kind == ProfileKind::User {
        let shared: Vec<(u64, String, Option<String>, String)> = if let Some(jid) = &user_id_line {
            app.chatlist
                .chats
                .iter()
                .filter(|c| c.kind == core::model::ChatKind::Group && !c.locked)
                .filter_map(|c| {
                    let rows = app.panels.groups.live_members.get(&c.id)?;
                    let names: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
                    rows.iter()
                        .any(|r| app.member_row_is_contact(&r.address, jid))
                        .then(|| (c.id, c.title.clone(), c.community.clone(), names.join(", ")))
                })
                .collect()
        } else {
            let first = chat.title.split_whitespace().next().unwrap_or("");
            super::super::contact::demo_common_groups(&app.chatlist.chats, first)
        };
        shared
            .into_iter()
            .filter_map(|(id, _, _, members_line)| {
                let group = app.chatlist.chats.iter().find(|c| c.id == id).cloned()?;
                let photo = app.chat_avatar_state(ctx, &group);
                Some(super::super::contact::CommonGroup {
                    caption: group.community.clone(),
                    chat: group,
                    members_line,
                    photo,
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    common_groups
}

pub(crate) fn profile_dock_ai_texts(app: &App) -> (String, Vec<String>) {
    let ai_description: String = if app.session.live_mode {
        crate::i18n::t("profile.meta_ai_desc")
    } else {
        crate::i18n::t("profile.meta_ai_desc_demo")
    };
    let ai_suggestions: Vec<String> = [
        "profile.meta_suggest_1",
        "profile.meta_suggest_2",
        "profile.meta_suggest_3",
        "profile.meta_suggest_4",
    ]
    .iter()
    .map(|k| crate::i18n::t(k))
    .collect();
    (ai_description, ai_suggestions)
}

pub(crate) fn profile_dock_info_title(kind: ProfileKind) -> String {
    match kind {
        ProfileKind::Group => crate::i18n::t("profile.group_info"),
        ProfileKind::Community => crate::i18n::t("profile.community_info"),
        ProfileKind::Channel => crate::i18n::t("profile.channel_info"),
        ProfileKind::User | ProfileKind::Ai => crate::i18n::t("profile.contact_info"),
    }
}

/// A takeover body (the catalog, the disappearing panel, the
/// gallery) carries its own header: a back arrow and its own
/// title. While one is active the info header above it must not
/// stack, so the dock shows only the takeover's header, like the
/// native standalone panels.
pub(crate) fn profile_dock_takeover(
    app: &App,
    kind: ProfileKind,
    user_id_line: &Option<String>,
) -> bool {
    let catalog_takeover = kind == ProfileKind::User
        && user_id_line
            .as_deref()
            .is_some_and(|jid| app.panels.business.catalog_open_for.as_deref() == Some(jid));
    catalog_takeover || app.shell.disappearing_open || app.panels.gallery_section.is_some()
}

/// A failed-fetch latch belongs to the chat the dock
/// shows: painting the dock for another chat ends the
/// latched chat's visit, so its latch releases here,
/// the way the close leg releases the shown chat's.
/// The shown chat's own latch stands, so
/// staying on it does not redispatch.
pub(crate) fn profile_dock_release_latch(app: &mut App, chat: &Chat) {
    if app.session.live.is_some() {
        let shown_jid = app.live_jid(chat.id);
        app.panels.business.profiles_failed.retain(|jid, _| Some(jid) == shown_jid.as_ref());
    }
}

/// The header paints the shared display title; the
/// community header names the community instead.
pub(crate) fn profile_dock_header_title(
    app: &mut App,
    chat: &Chat,
    kind: ProfileKind,
    community: &Option<Community>,
) -> String {
    match community {
        Some(c) if kind == ProfileKind::Community => c.name.clone(),
        _ => app.display_chat_title(chat).into_owned(),
    }
}

impl ProfileDockCtx {
    pub(crate) fn new(
        app: &mut App,
        egui_ctx: egui::Context,
        chat: Chat,
        kind: ProfileKind,
        community: Option<Community>,
        exiting: bool,
    ) -> Self {
        let t = app.tokens();
        profile_dock_release_latch(app, &chat);
        let header_photo = app.chat_avatar_state(&egui_ctx, &chat);
        app.fetch_group_members_once(&chat, kind);
        profile_dock_fetch_business(app, &chat, kind);
        profile_dock_reset_form(app, &chat);
        let live_members = app.panels.groups.live_members.get(&chat.id).cloned();
        let mut dock_commands: Vec<backend::BackendCommand> = Vec::new();
        let demo_allowed = app.demo_fixtures_allowed();
        let (members, extra_members) = profile_dock_members(app, &chat);
        let ProfileDockMedia { media_count, link_count, doc_count, strip_tiles } =
            profile_dock_media(app, &chat, demo_allowed, &egui_ctx);
        let siblings = profile_dock_siblings(app, &chat);
        let user_id_line: Option<String> =
            if kind == ProfileKind::User { app.live_jid(chat.id) } else { None };
        let subtitle = profile_dock_subtitle(
            app,
            &chat,
            kind,
            &members,
            extra_members,
            &user_id_line,
            &community,
        );
        let user_about = profile_dock_user_about(app, &chat, kind, &user_id_line);
        let user_username = super::super::identity::contact_username_fetch(
            app,
            kind,
            &user_id_line,
            &mut dock_commands,
        );
        let common_groups = profile_dock_common_groups(app, &chat, kind, &user_id_line, &egui_ctx);
        let contact_rows = super::super::dock::ContactRows {
            name: chat.title.clone(),
            blocked: app.session.blocked_chats.contains(&chat.id),
        };
        let (ai_description, ai_suggestions) = profile_dock_ai_texts(app);
        let header_title = profile_dock_header_title(app, &chat, kind, &community);
        let info_title = profile_dock_info_title(kind);
        let takeover = profile_dock_takeover(app, kind, &user_id_line);
        Self {
            t,
            egui_ctx,
            chat,
            kind,
            community,
            exiting,
            header_photo,
            live_members,
            close: false,
            edit_pencil: false,
            toggle_mute: false,
            open_sibling: None,
            group_photo_pick: false,
            intents: ProfileIntents::default(),
            gallery_actions: super::super::gallery::GalleryActions::default(),
            disappearing_actions: super::super::disappearing::DisappearingActions::default(),
            subpage_actions: super::super::subpages::DockSubpageActions::default(),
            dock_commands,
            demo_allowed,
            business_share: false,
            add_contact: false,
            members,
            extra_members,
            media_count,
            link_count,
            doc_count,
            strip_tiles,
            siblings,
            user_id_line,
            subtitle,
            user_about,
            user_username,
            common_groups,
            contact_rows,
            ai_description,
            ai_suggestions,
            header_title,
            info_title,
            takeover,
        }
    }
}

/// The dock header row: close/back button plus title (and the edit
/// pencil on the overlay placement). The subpage flags arrive from
/// the wrapper, which also owns the takeover guard and the spacing.
pub(crate) fn draw_profile_dock_header_row(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
    verify: bool,
    starred_page: bool,
    lock_page: bool,
    subpage: bool,
) {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), if verify { 40.0 } else { 28.0 }),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let (btn_icon, btn_tip) = if subpage {
                (Icon::ArrowBack, crate::i18n::t("common.back"))
            } else {
                (Icon::X, crate::i18n::t("common.close"))
            };
            if crate::widgets::icon_button(ui, dock.t, btn_icon, 28.0, &btn_tip, None).clicked()
                && !dock.exiting
            {
                if verify {
                    app.panels.profile_verify = false;
                } else if starred_page {
                    app.panels.profile_starred = false;
                } else if app.panels.profile_notifications {
                    app.panels.profile_notifications = false;
                } else if lock_page {
                    app.panels.profile_chat_lock = false;
                } else if app.panels.groups.profile_group_page.is_some() {
                    app.panels.groups.profile_group_page = None;
                } else {
                    dock.close = true;
                }
            }
            ui.add_space(SP_2);
            if verify {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(crate::i18n::t("profile.verify_title"))
                            .font(crate::theme::semibold(tokens::profile::ROW_SIZE))
                            .color(rgb(dock.t.text_primary)),
                    );
                    ui.label(
                        RichText::new(app.display_chat_title(&dock.chat))
                            .size(tokens::TEXT_CAPTION)
                            .color(rgb(dock.t.text_secondary)),
                    );
                });
            } else if starred_page
                || lock_page
                || app.panels.groups.profile_group_page.is_some()
                || app.panels.profile_notifications
            {
                let page_title = crate::i18n::t(if starred_page {
                    "profile.starred_messages"
                } else if lock_page {
                    "profile.chat_lock"
                } else if app.panels.profile_notifications {
                    "profile.notification_settings"
                } else {
                    match app.panels.groups.profile_group_page {
                        Some("invite") => "profile.invite_link",
                        Some("reported") => "profile.reported_messages",
                        Some("requests") => "profile.member_requests",
                        _ => "profile.group_settings",
                    }
                });
                ui.label(
                    RichText::new(page_title)
                        .font(crate::theme::semibold(tokens::profile::ROW_SIZE))
                        .color(rgb(dock.t.text_primary)),
                );
            } else {
                ui.label(
                    RichText::new(dock.info_title.as_str())
                        .font(crate::theme::semibold(tokens::profile::ROW_SIZE))
                        .color(rgb(dock.t.text_primary)),
                );
                // The docked (overlay) placement's header
                // carries the edit pencil at its far right,
                // the native narrow-window anatomy. The
                // pencil exists only where the panel has a
                // real edit entry: a live group's
                // description editor (the same action the
                // description row's own pencil performs)
                // or the own dock.chat's profile editor. A plain
                // contact has no edit surface in this
                // client, so it gets no pencil rather than
                // a dead one.
                let can_edit = (dock.kind == ProfileKind::Group && app.session.live.is_some())
                    || app.is_own_chat(&dock.chat);
                if app.panels.profile_dock_overlay && can_edit {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::widgets::icon_button(
                            ui,
                            dock.t,
                            Icon::Edit,
                            28.0,
                            &crate::i18n::t("common.edit"),
                            None,
                        )
                        .clicked()
                            && !dock.exiting
                        {
                            dock.edit_pencil = true;
                        }
                    });
                }
            }
        },
    );
}

pub(crate) fn draw_profile_dock_header(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
) {
    if dock.takeover {
        return;
    }
    // Native header anatomy: the close (or, on a drilled
    // sub-page, back) button sits at the left edge and
    // the title follows it. The verify panel's header is
    // two lines: its title and the chat's display name
    // under it; the starred and chat lock pages carry
    // their own one-line titles the same way.
    let verify = app.panels.profile_verify;
    let starred_page = app.panels.profile_starred;
    let lock_page = app.panels.profile_chat_lock;
    let subpage = verify
        || starred_page
        || lock_page
        || app.panels.groups.profile_group_page.is_some()
        || app.panels.profile_notifications;
    draw_profile_dock_header_row(app, ui, dock, verify, starred_page, lock_page, subpage);
    ui.add_space(crate::theme::SP_2);
}

pub(crate) fn profile_dock_escape(app: &mut App, dock: &mut ProfileDockCtx) {
    if !dock.exiting
        && app.shell.ui_confirm.is_none()
        && dock.egui_ctx.input(|i| i.key_pressed(egui::Key::Escape))
    {
        // With the gallery open, Escape steps back to the
        // profile first; only the profile's Escape closes
        // the dock.
        if app.panels.business.product_detail.is_some() {
            app.panels.business.product_detail = None;
        } else if app.panels.business.catalog_open_for.is_some() {
            app.panels.business.catalog_open_for = None;
        } else if app.shell.disappearing_open {
            app.shell.disappearing_open = false;
        } else if app.panels.gallery_section.is_some() {
            app.panels.gallery_section = None;
        } else if app.panels.profile_starred {
            app.panels.profile_starred = false;
        } else if app.panels.profile_notifications {
            app.panels.profile_notifications = false;
        } else if app.panels.profile_chat_lock {
            app.panels.profile_chat_lock = false;
        } else if app.panels.groups.profile_group_page.is_some() {
            app.panels.groups.profile_group_page = None;
        } else if app.panels.profile_verify {
            app.panels.profile_verify = false;
        } else {
            dock.close = true;
        }
    }
}

/// The takeover pages: catalog, disappearing, starred, chat lock,
/// verify, gallery. Returns true when one painted, so the caller
/// returns from the scroll body the same way the inline legs did.
pub(crate) fn draw_profile_dock_takeovers(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
) -> bool {
    // The detail shows the display name as its retailer
    // line, resolved before the scroll closure borrows.
    let business_name = app.display_chat_title(&dock.chat).into_owned();
    if super::super::business::draw_catalog_when_open(
        ui,
        dock.t,
        &mut app.panels.business,
        dock.kind,
        &dock.user_id_line,
        &business_name,
        &mut dock.dock_commands,
    ) {
        return true;
    }
    if app.shell.disappearing_open {
        // The disappearing-messages panel takes the
        // dock body over, like the gallery; its back
        // row returns to the profile.
        super::super::disappearing::disappearing_panel_body(
            ui,
            dock.t,
            dock.chat.ephemeral_secs,
            &mut dock.disappearing_actions,
        );
        return true;
    }
    if app.panels.profile_starred {
        // The starred page takes the dock body over
        // from the Starred messages row: this dock.chat's
        // starred entries only, read from the same
        // message source the info body's counts use
        // (the open conversation's working copy),
        // borrowed, not cloned per repaint.
        let source = app.profile_count_source(&dock.chat);
        super::super::subpages::starred_dock_body(ui, dock.t, source, &mut dock.subpage_actions);
        return true;
    }
    if app.panels.profile_notifications {
        // The notifications page takes the dock body
        // over from the Notification settings row:
        // the explanation and the mute switch.
        super::super::subpages::notifications_body(ui, dock.t, dock.chat.muted, &mut dock.intents);
        return true;
    }
    if app.panels.profile_chat_lock {
        // The dock.chat lock page takes the dock body
        // over from the Chat lock row: the
        // explanation and the switch.
        super::super::subpages::chat_lock_body(ui, dock.t, dock.chat.locked, &mut dock.intents);
        return true;
    }
    if let Some(page) = app.panels.groups.profile_group_page {
        // The group management pages take the dock body
        // over from their rows in the group info body: the
        // settings form, the invite link page, reported
        // messages and member requests each drill inside
        // the dock instead of stacking in its body.
        super::dock_group::draw_profile_group_page(app, ui, dock, page);
        return true;
    }
    if app.panels.profile_verify {
        // The verify panel takes the dock body over
        // from the Encryption row that opened it. No
        // safety-number material exists in the
        // backend today, so it renders its honest
        // empty state (see verify_body).
        let title = app.display_chat_title(&dock.chat);
        super::super::dock::verify_body(ui, dock.t, &title, app.is_own_chat(&dock.chat), None);
        return true;
    }
    if let Some(section) = app.panels.gallery_section {
        // The gallery (section 25) takes the dock body
        // over from the counts rows that opened it; the
        // back row inside it returns to the profile.
        let source = app.profile_count_source(&dock.chat).to_vec();
        super::super::gallery::profile_gallery_body(
            ui,
            dock.t,
            &mut app.media,
            app.session.live.as_ref(),
            dock.demo_allowed,
            &source,
            section,
            dock.chat.kind == ChatKind::Channel,
            &mut dock.gallery_actions,
        );
        return true;
    }
    false
}

pub(crate) fn draw_profile_dock_body_header(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
) {
    let seed = match &dock.community {
        Some(c) if dock.kind == ProfileKind::Community => Some(c.avatar_seed),
        _ => None,
    };
    let own = app.is_own_chat(&dock.chat);
    match seed {
        Some(seed) => super::super::community::profile_community_header(
            ui,
            dock.t,
            &dock.chat,
            seed,
            &dock.header_title,
            &dock.subtitle,
            dock.header_photo,
        ),
        None => profile_header(
            ui,
            dock.t,
            &dock.chat,
            &dock.header_title,
            &dock.subtitle,
            dock.header_photo,
            own,
        ),
    }
}

pub(crate) fn draw_profile_dock_ai_mute(ui: &mut egui::Ui, dock: &mut ProfileDockCtx) {
    if matches!(dock.kind, ProfileKind::Ai) {
        ui.add_space(SP_3);
        let (mute_icon, mute_key) = if dock.chat.muted {
            (Icon::Bell, "conversation.unmute_notifications")
        } else {
            (Icon::BellOff, "conversation.mute_notifications")
        };
        if dock_row(
            ui,
            dock.t,
            Some((mute_icon, dock.t.text_secondary)),
            &crate::i18n::t(mute_key),
            dock.t.text_primary,
            false,
        )
        .clicked()
            && !dock.exiting
        {
            dock.toggle_mute = true;
        }
    }
}

/// The scroll body: takeover pages first, then the profile header,
/// the AI mute row, and the per-kind body.
pub(crate) fn draw_profile_dock_body(app: &mut App, ui: &mut egui::Ui, dock: &mut ProfileDockCtx) {
    if draw_profile_dock_takeovers(app, ui, dock) {
        return;
    }
    draw_profile_dock_body_header(app, ui, dock);
    draw_profile_dock_ai_mute(ui, dock);
    match dock.kind {
        ProfileKind::Ai => {
            super::super::dock::profile_ai_body(
                ui,
                dock.t,
                &dock.ai_description,
                &dock.ai_suggestions,
                &mut dock.intents,
            );
        }
        ProfileKind::Community => {
            super::super::community::profile_community_body(
                ui,
                dock.t,
                &dock.chat,
                dock.community.as_ref(),
                &dock.siblings,
                &dock.strip_tiles,
                (dock.media_count, dock.link_count, dock.doc_count),
                dock.exiting,
                &mut dock.intents,
            );
        }
        ProfileKind::User => {
            draw_profile_dock_user_body(app, ui, dock);
        }
        ProfileKind::Group => {
            super::dock_group::draw_profile_dock_group_body(app, ui, dock);
        }
        ProfileKind::Channel => {
            let out = super::super::channel_dock::draw_channel_dock_body(
                app,
                ui,
                dock.t,
                &dock.chat,
                dock.media_count,
                dock.link_count,
                dock.doc_count,
                &dock.strip_tiles,
                &mut dock.intents,
                dock.exiting,
            );
            super::super::channel_dock::apply_channel_dock_out(
                app,
                &dock.egui_ctx,
                &dock.chat,
                out,
            );
        }
    }
}

/// The user-variant body: business surfaces first, then the contact
/// body (about, media counts, settings and danger rows).
pub(crate) fn draw_profile_dock_user_body(
    app: &mut App,
    ui: &mut egui::Ui,
    dock: &mut ProfileDockCtx,
) {
    // The business surfaces lead the panel,
    // as native orders them: the category
    // and open lines and the Add / Share
    // circles under the name, then the
    // business section in the upper half,
    // before the Media row. A contact with
    // no business profile gets none of it.
    let biz_profile = dock
        .user_id_line
        .as_deref()
        .and_then(|jid| super::super::business::business_profile(&app.panels.business, jid));
    if let Some(jid) = &dock.user_id_line {
        let jid = jid.clone();
        let number = jid.split(['@', ':']).next().unwrap_or(&jid);
        let share_text = format!("{}\n+{number}", dock.header_title);
        if let Some(profile) = &biz_profile {
            let actions =
                super::super::business::business_identity_lines(ui, dock.t, profile, &share_text);
            if actions.share {
                dock.business_share = true;
            }
            if actions.add {
                dock.add_contact = true;
            }
        }
        super::super::business::business_section(
            ui,
            dock.t,
            &mut app.panels.business,
            &jid,
            &mut dock.dock_commands,
        );
    }
    profile_user_body(
        ui,
        dock.t,
        dock.user_username.as_deref(),
        dock.user_about.as_deref(),
        (dock.media_count, dock.link_count, dock.doc_count),
        dock.chat.favorite,
        dock.chat.locked,
        super::super::remove_contact::is_saved_contact(app, dock.chat.id),
        dock.chat.ephemeral_secs,
        dock.chat.muted,
        biz_profile.is_some(),
        &dock.common_groups,
        &dock.contact_rows,
        &mut dock.intents,
    );
}

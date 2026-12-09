//! The community create flow: the "New community" form and
//! what it dispatches, as free functions over the app (the
//! community_query pattern; impl App blocks are manifest-
//! frozen). Split out of `communities.rs` (module-fence
//! size rule); the module is wired in there.
//!
//! The form is structured like the native create flow: the
//! community's photo first (a picker disc, only against a
//! backend session, since creation carries no picture and
//! the pick is applied as the new community's picture once
//! creation lands), then the name and description fields,
//! then the notes native shows about what a community comes
//! with. Creation itself is the backend's CreateCommunity
//! command (name plus description, both validated by
//! whatsapp-rust); demo mode creates locally.

use crate::state::{App, Notice};
use crate::theme::{rgb, SP_1, SP_1_5, SP_2, SP_6};
use crate::tokens;
use core::model::{Chat, ChatKind, Community};
use core::theme::Tokens;
use eframe::egui::{self, RichText, Sense, Vec2};

/// Registers a community created this session: the community
/// joins the session list (so the overview shows it and its
/// home resolves) together with its announcement chat, which
/// is stored outside the chat list under the announcement
/// rule. `announcement_chat_id` is the chat's numeric id: in
/// live mode the JID hash of the community JID (the
/// announcement group shares that JID), in demo mode a fresh
/// local id.
fn add_session_community(
    app: &mut App,
    name: String,
    announcement_chat_id: u64,
    description: Option<String>,
) {
    let avatar_seed = name.bytes().fold(0u8, u8::wrapping_add);
    let id = app.communities_real().iter().map(|c| c.id).max().unwrap_or(0) + 1;
    app.session.session_announcements.push(Chat {
        id: announcement_chat_id,
        kind: ChatKind::Group,
        title: crate::i18n::t("community.announcements"),
        subtitle: "Community announcements".to_owned(),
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
        avatar_seed,
        verified: false,
        meta_ai: false,
        community: Some(name.clone()),
        archived: false,
        locked: false,
        ephemeral_secs: 0,
        messages: Vec::new(),
    });
    app.session.session_communities.push(Community {
        id,
        name,
        description,
        avatar_seed,
        announcement_chat_id,
        group_chat_ids: Vec::new(),
        other_group_ids: Vec::new(),
    });
}

/// Applies the backend's CommunityCreated event: the new
/// community is registered under the JID hash the live layer
/// uses for chat ids, and the JID is recorded so opening its
/// announcement chat resolves and sends against the real
/// community JID.
pub(crate) fn register_created_community(app: &mut App, jid: &str, name: &str) {
    let chat_id = crate::live::jid_id(jid);
    if let Some(session) = &mut app.session.live {
        session.jids.insert(chat_id, jid.to_owned());
    }
    // The create form's payload lands with the community:
    // the description is filed on it, and a picked picture
    // is set through the group picture command (creation
    // itself carries no picture in whatsapp-rust).
    // The pending payload belongs to the create that
    // dispatched it, named in the payload: an event for a
    // different community (an earlier create landing after
    // a second was dispatched) registers without claiming
    // the second create's description or picture.
    let pending = match &app.panels.pending_community_create {
        Some(pending) if pending.name.is_empty() || pending.name == name => {
            app.panels.pending_community_create.take().unwrap_or_default()
        }
        _ => Default::default(),
    };
    // Identity is the community JID, never the name: two
    // communities may share a name, and the second one's
    // creation must still register with its description
    // and picture. Only the same community reported twice
    // (its announcement chat already registered) is a
    // duplicate, and even then the Busy card clears.
    let already = app
        .session
        .session_communities
        .iter()
        .any(|c| c.announcement_chat_id == chat_id);
    if !already {
        add_session_community(app, name.to_owned(), chat_id, pending.description);
        if let Some(picture) = pending.picture {
            app.set_group_picture(chat_id, Some(picture));
        }
    }
    // No success toast: the new community is itself the
    // visible result in the panel. The Busy card the create
    // posted just clears.
    app.clear_busy_notice();
}

/// The create form's photo step: the picked picture
/// previewed in the disc, or the camera placeholder; the
/// whole disc is the picker target. Returns true when the
/// disc was clicked. Only painted against a backend
/// session (see the dialog).
fn create_community_photo_step(app: &mut App, ui: &mut egui::Ui, t: Tokens) -> bool {
    let mut pick = false;
    ui.vertical_centered(|ui| {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(72.0), Sense::click());
        match &app.panels.community_create_picture {
            Some((_, tex)) => {
                crate::widgets::paint_photo_avatar(ui.painter(), rect.center(), 36.0, tex.id());
            }
            None => {
                let pair = crate::widgets::own_avatar_pair();
                ui.painter().circle_filled(rect.center(), 36.0, pair.disc);
                crate::icons::draw(
                    ui.painter(),
                    crate::icons::Icon::PhotoCamera,
                    rect.center(),
                    30.0,
                    pair.glyph,
                    pair.disc,
                );
            }
        }
        ui.add_space(SP_1);
        ui.label(
            RichText::new(crate::i18n::t("community.add_photo"))
                .size(tokens::community::CAPTION_SIZE)
                .color(rgb(t.accent)),
        );
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                true,
                crate::i18n::t("community.add_photo"),
            )
        });
        if resp.has_focus() {
            ui.painter().circle_stroke(rect.center(), 35.25, egui::Stroke::new(1.5, rgb(t.accent)));
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            pick = true;
        }
    });
    pick
}

/// The create form's explanatory notes, each with the icon
/// of the thing it describes: what a community comes with,
/// in the native form's own order.
fn create_community_notes(ui: &mut egui::Ui, t: Tokens) {
    for (icon, key) in [
        (crate::icons::Icon::Megaphone, "community.create_note_announcements"),
        (crate::icons::Icon::Group, "community.create_note_groups"),
    ] {
        ui.horizontal_top(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
            crate::icons::draw(
                ui.painter(),
                icon,
                rect.center(),
                15.0,
                rgb(t.text_faint),
                rgb(t.bg_panel),
            );
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    RichText::new(crate::i18n::t(key))
                        .size(tokens::TEXT_CAPTION)
                        .color(rgb(t.text_secondary)),
                )
                .wrap(),
            );
        });
        ui.add_space(SP_1);
    }
}

/// Executes the "New community" form. Returns false when
/// validation fails; the dialog then stays open with the error
/// shown inline. Live mode sends the backend command and the
/// community lands when its CommunityCreated event arrives;
/// demo mode creates the community locally, right away.
pub(crate) fn do_create_community(app: &mut App) -> bool {
    let name = app.panels.community_create_name.trim().to_owned();
    if name.is_empty() {
        app.panels.community_create_error = Some(crate::i18n::t("community.name_required").clone());
        return false;
    }
    app.panels.community_create_error = None;
    let description = {
        let text = app.panels.community_create_description.trim().to_owned();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    };
    if app.session.live.is_some() {
        if !app.send_backend_outcome(backend::BackendCommand::CreateCommunity {
            name: name.clone(),
            description: description.clone(),
        }) {
            return false;
        }
        // The description and the picked picture land when
        // the CommunityCreated event registers the community
        // (register_created_community consumes this).
        app.panels.pending_community_create = Some(crate::state::PendingCommunityCreate {
            name: name.clone(),
            description,
            picture: app.panels.community_create_picture.take().map(|(bytes, _)| bytes),
        });
        app.panels.community_create_name.clear();
        app.panels.community_create_description.clear();
        app.shell.notice = Some(Notice::busy(crate::i18n::tf("community.creating", "name", &name)));
        return true;
    }
    app.panels.community_create_name.clear();
    app.panels.community_create_description.clear();
    app.panels.community_create_picture = None;
    // Demo: a local community at the end of the overview list.
    let announcement_chat_id = app
        .chatlist
        .chats
        .iter()
        .map(|c| c.id)
        .chain(app.session.session_announcements.iter().map(|c| c.id))
        .max()
        .unwrap_or(0)
        + 1;
    add_session_community(app, name.clone(), announcement_chat_id, description);
    true
}

/// Picks the new community's picture: a blocking OS file
/// dialog, then the own-profile preparation (square 640
/// JPEG). A file that cannot be read or is not an image is
/// an honest error before anything is stored, in the
/// preparation's own words. The bytes ride the pending
/// create and are sent as the community's picture once the
/// creation lands; the dialog previews the decoded pick.
fn pick_community_create_picture(app: &mut App, ctx: &egui::Context) {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp"])
        .set_title(crate::i18n::t("community.add_photo"))
        .pick_file()
    else {
        return;
    };
    let prepared = std::fs::read(&path)
        .map_err(|e| crate::i18n::tf("channels.photo_read_error", "error", &e.to_string()))
        .and_then(|bytes| crate::profile::prepare_profile_jpeg(&bytes));
    match prepared {
        Ok(jpeg) => match image::load_from_memory(&jpeg) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let tex = ctx.load_texture(
                    "community_create_photo",
                    egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()),
                    egui::TextureOptions::default(),
                );
                app.panels.community_create_picture = Some((jpeg, tex));
            }
            Err(e) => {
                app.shell.notice = Some(Notice::error(crate::i18n::tf(
                    "channels.photo_unusable",
                    "error",
                    &e.to_string(),
                )));
            }
        },
        Err(e) => {
            app.shell.notice = Some(Notice::error(e));
        }
    }
}

/// The create form's body: the photo step (backend sessions
/// only), the name and description fields, the explanatory
/// notes, and the Cancel / Create buttons. Returns
/// (create, close, pick_photo).
fn create_community_form(
    app: &mut App,
    ui: &mut egui::Ui,
    t: Tokens,
    with_backend: bool,
) -> (bool, bool, bool) {
    let mut create = false;
    let mut closed = false;
    let mut pick = false;
    if with_backend {
        if create_community_photo_step(app, ui, t) {
            pick = true;
        }
        ui.add_space(SP_2);
    }
    ui.label(
        RichText::new(crate::i18n::t("community.name_label"))
            .size(tokens::TEXT_CAPTION)
            .color(rgb(t.text_secondary)),
    );
    crate::widgets::text_field(
        ui,
        t,
        &mut app.panels.community_create_name,
        "",
        ui.available_width(),
    );
    ui.add_space(SP_1_5);
    ui.label(
        RichText::new(crate::i18n::t("community.description_label"))
            .size(tokens::TEXT_CAPTION)
            .color(rgb(t.text_secondary)),
    );
    crate::widgets::text_field_multiline(
        ui,
        t,
        &mut app.panels.community_create_description,
        "",
        ui.available_width(),
        3,
    );
    ui.add_space(SP_2);
    create_community_notes(ui, t);
    if let Some(error) = app.panels.community_create_error.clone() {
        ui.add_space(SP_1);
        ui.label(RichText::new(error.clone()).size(tokens::TEXT_CAPTION).color(rgb(t.danger)));
    }
    ui.add_space(SP_6);
    ui.horizontal(|ui| {
        if crate::widgets::button(
            ui,
            t,
            &crate::i18n::t("common.cancel"),
            crate::widgets::Btn::Quiet,
        )
        .clicked()
        {
            closed = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::widgets::button(
                ui,
                t,
                &crate::i18n::t("community.create"),
                crate::widgets::Btn::Primary,
            )
            .clicked()
            {
                create = true;
            }
        });
    });
    (create, closed, pick)
}

/// The "New community" page, structured like the native
/// create flow: a full in-panel page (back chevron and title
/// over the form), not a centered dialog. The community's
/// photo first (a picker disc, only against a backend
/// session, since creation carries no picture and the pick
/// is applied as the new community's picture once creation
/// lands), then the name and description fields, then the
/// notes native shows about what a community comes with.
/// Demo mode offers no photo step: there is no backend to
/// set a picture on.
pub(crate) fn draw_create_community_page(app: &mut App, ui: &mut egui::Ui) {
    let t = app.tokens();
    let with_backend = app.session.live.is_some();
    let mut back = false;
    ui.horizontal(|ui| {
        if crate::widgets::icon_button(
            ui,
            t,
            crate::icons::Icon::ChevronLeft,
            28.0,
            &crate::i18n::t("common.back"),
            None,
        )
        .clicked()
        {
            back = true;
        }
        crate::widgets::panel_title(ui, t, &crate::i18n::t("community.new"));
    });
    ui.add_space(SP_2);
    let (create, closed, pick_photo) = create_community_form(app, ui, t, with_backend);
    if pick_photo {
        pick_community_create_picture(app, ui.ctx());
    }
    let mut close = back || closed;
    if create && do_create_community(app) {
        close = true;
    }
    if close {
        app.panels.community_create_open = false;
        app.panels.community_create_error = None;
    }
}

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
//! whatsapp-rust); demo mode creates locally and honestly.

use crate::state::{App, Notice};
use crate::theme::{rgb, SP_1, SP_1_5, SP_2, SP_6};
use core::model::{Chat, ChatKind, Community};
use core::theme::Tokens;
use eframe::egui::{self, Pos2, RichText, Sense, Vec2};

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
    let pending = app.panels.pending_community_create.take().unwrap_or_default();
    if app.session.session_communities.iter().any(|c| c.name == name) {
        return;
    }
    add_session_community(app, name.to_owned(), chat_id, pending.description);
    if let Some(picture) = pending.picture {
        app.set_group_picture(chat_id, Some(picture));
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
            RichText::new(crate::i18n::t("community.add_photo")).size(12.5).color(rgb(t.accent)),
        );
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
                    RichText::new(crate::i18n::t(key)).size(12.0).color(rgb(t.text_secondary)),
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
        .map_err(|e| format!("Could not read that file: {e}"))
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
                app.shell.notice = Some(Notice::error(format!("That image cannot be used: {e}")));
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
    crate::widgets::dialog_title(ui, &crate::i18n::t("community.new"));
    ui.add_space(SP_2);
    if with_backend {
        if create_community_photo_step(app, ui, t) {
            pick = true;
        }
        ui.add_space(SP_2);
    }
    ui.label(
        RichText::new(crate::i18n::t("community.name_label"))
            .size(12.0)
            .color(rgb(t.text_secondary)),
    );
    crate::widgets::text_field(
        ui,
        t,
        &mut app.panels.community_create_name,
        "",
        crate::widgets::dialog_content_width(ui.ctx()),
    );
    ui.add_space(SP_1_5);
    ui.label(
        RichText::new(crate::i18n::t("community.description_label"))
            .size(12.0)
            .color(rgb(t.text_secondary)),
    );
    crate::widgets::text_field_multiline(
        ui,
        t,
        &mut app.panels.community_create_description,
        "",
        crate::widgets::dialog_content_width(ui.ctx()),
        3,
    );
    ui.add_space(SP_2);
    create_community_notes(ui, t);
    if !app.session.live_mode {
        ui.label(
            RichText::new(crate::i18n::t("community.demo_note"))
                .size(10.0)
                .color(rgb(t.text_faint)),
        );
    }
    if let Some(error) = app.panels.community_create_error.clone() {
        ui.add_space(SP_1);
        ui.label(RichText::new(error.clone()).size(12.0).color(rgb(t.danger)));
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

/// The "New community" form, structured like the native
/// create flow: the community's photo first (a picker disc,
/// only against a backend session, since creation carries
/// no picture and the pick is applied as the new
/// community's picture once creation lands), then the name
/// and description fields, then the notes native shows
/// about what a community comes with. Demo mode labels the
/// local creation honestly, like the group form does, and
/// offers no photo step: there is no backend to set a
/// picture on.
pub(crate) fn draw_create_community_dialog(app: &mut App, ctx: &egui::Context) {
    let Some(p) =
        crate::anim::popup_phase(ctx, "create_community", app.panels.community_create_open)
    else {
        return;
    };
    let exiting = !app.panels.community_create_open;
    let t = app.tokens();
    let with_backend = app.session.live.is_some();
    let mut create = false;
    let mut close = false;
    let mut pick_photo = false;
    if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    if crate::widgets::dialog_backdrop(ctx, "create_community", t, p) && !exiting {
        close = true;
    }
    egui::Area::new(egui::Id::unique("create_community"))
        .pivot(egui::Align2::CENTER_CENTER)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            if p < 0.999 {
                ui.set_opacity(p);
            }
            let frame = crate::widgets::dialog_frame(t);
            let _inner = frame.show(ui, |ui| {
                ui.set_width(crate::widgets::dialog_content_width(ctx));
                ui.add_enabled_ui(!exiting, |ui| {
                    let (c, cl, pp) = create_community_form(app, ui, t, with_backend);
                    create = c;
                    close |= cl;
                    pick_photo = pp;
                });
            });
        });
    crate::anim::popup_transform(
        ctx,
        egui::Id::unique("create_community"),
        ctx.content_rect().center(),
        p,
    );
    if pick_photo {
        pick_community_create_picture(app, ctx);
    }
    if create && do_create_community(app) {
        close = true;
    }
    if close {
        app.panels.community_create_open = false;
        app.panels.community_create_error = None;
    }
}

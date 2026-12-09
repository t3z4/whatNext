//! The join-by-link dialog's behavior: the two-step join
//! action (fetch the invite preview first, join second)
//! and the preview card the dialog paints for the typed
//! link.

use crate::tokens;
use eframe::egui::{self, RichText};

use crate::theme::{rgb, SP_1, SP_2};

/// Whether the preview currently showing is for the link
/// currently typed: the dialog's primary button names the
/// step it will take (preview first, join second), so the
/// two steps never hide behind one label.
pub(crate) fn join_preview_showing(app: &crate::state::App) -> bool {
    app.panels
        .groups
        .join_preview
        .as_ref()
        .is_some_and(|preview| preview.link == app.panels.groups.join_link_input.trim())
}

/// The join dialog's action. The first press fetches the
/// invite preview (what the link points at, like the
/// official client shows before a join) and keeps the
/// dialog open; pressing again with the preview for this
/// exact link showing sends the join. Returns true when
/// the dialog can close (the joined group arrives as a
/// chat upsert; failures surface as backend error
/// notices).
pub(crate) fn do_join_group(app: &mut crate::state::App) -> bool {
    let link = app.panels.groups.join_link_input.trim().to_owned();
    if link.is_empty() {
        app.panels.groups.join_link_error = Some(crate::i18n::t("groups.join_empty"));
        return false;
    }
    if !join_preview_showing(app) {
        if app.panels.groups.join_preview_pending.as_deref() == Some(link.as_str()) {
            // This link's preview is already in flight: a
            // second press waits for its outcome instead of
            // dispatching a duplicate fetch.
            return false;
        }
        if !app.send_backend_outcome(backend::BackendCommand::FetchGroupInviteInfo {
            link: link.clone(),
        }) {
            return false;
        }
        app.panels.groups.join_preview_pending = Some(link);
        app.panels.groups.join_link_error = None;
        return false;
    }
    if !app.send_backend_outcome(backend::BackendCommand::JoinGroupByLink { link }) {
        return false;
    }
    app.panels.groups.join_link_error = None;
    app.panels.groups.join_link_input.clear();
    app.panels.groups.join_preview = None;
    app.panels.groups.join_preview_pending = None;
    true
}

/// Fetches a group's invite link, or resets it when
/// `reset` holds. A dispatched reset drops the link on
/// screen at once: the old link is being revoked, so it
/// must not stay copyable while the fresh one is in
/// flight (or after a failure, when Show link refetches
/// whatever the server still honors). A reset that never
/// left the app changes nothing.
pub(crate) fn fetch_invite_link(app: &mut crate::state::App, chat_id: u64, reset: bool) -> bool {
    let Some(jid) = app.live_jid(chat_id) else {
        return false;
    };
    if !app.send_backend_outcome(backend::BackendCommand::FetchGroupInviteLink {
        chat_jid: jid,
        reset,
    }) {
        return false;
    }
    if reset && app.panels.groups.invite_link.as_ref().is_some_and(|(id, _)| *id == chat_id) {
        app.panels.groups.invite_link = None;
    }
    true
}

/// Whether the typed link's preview fetch is in flight.
pub(crate) fn join_preview_pending(app: &crate::state::App) -> bool {
    app.panels.groups.join_preview_pending.as_deref()
        == Some(app.panels.groups.join_link_input.trim())
}

/// The join dialog's checking line while the typed link's
/// preview fetch is in flight.
pub(crate) fn draw_join_pending(
    app: &crate::state::App,
    t: core::theme::Tokens,
    ui: &mut egui::Ui,
) {
    if join_preview_pending(app) {
        ui.add_space(SP_1);
        crate::widgets::loading_row(
            ui,
            &crate::i18n::t("groups.join_preview_checking"),
            14.0,
            t.text_secondary,
        );
    }
}

/// The join dialog's status block: the checking line, the
/// preview card, and the inline error, in that order.
pub(crate) fn draw_join_status(
    app: &mut crate::state::App,
    t: core::theme::Tokens,
    ui: &mut egui::Ui,
) {
    draw_join_pending(app, t, ui);
    draw_join_preview(app, t, ui);
    if let Some(error) = &app.panels.groups.join_link_error {
        ui.add_space(SP_1);
        ui.label(RichText::new(error.clone()).size(tokens::TEXT_CAPTION).color(rgb(t.danger)));
    }
}

/// Paints the invite preview card for the link currently
/// typed into the join dialog, when the backend has
/// reported one for exactly that link: the group's photo
/// (resolved by group JID through the avatar pipeline,
/// the group default disc until it lands or when the
/// group has none), its name and member count, its
/// description when it has one, and who created it when
/// the server reported a creator.
pub(crate) fn draw_join_preview(
    app: &mut crate::state::App,
    t: core::theme::Tokens,
    ui: &mut egui::Ui,
) {
    let Some(preview) = app.panels.groups.join_preview.clone() else {
        return;
    };
    if preview.link != app.panels.groups.join_link_input.trim() {
        return;
    }
    app.ensure_avatar(ui.ctx(), &preview.group_jid);
    let photo = app.avatar_state(&preview.group_jid);
    ui.add_space(SP_2);
    egui::Frame::new()
        .fill(rgb(t.bg_panel_alt))
        .corner_radius(egui::CornerRadius::same(t.radius.panel))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(44.0), egui::Sense::hover());
                let seed = preview.title.bytes().fold(0u8, |acc, b| acc.wrapping_add(b));
                crate::widgets::paint_avatar_state(
                    ui.painter(),
                    rect.center(),
                    22.0,
                    &preview.title,
                    true,
                    seed,
                    photo,
                );
                ui.add_space(SP_1);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(preview.title.clone())
                            .size(tokens::TEXT_BODY2)
                            .strong()
                            .color(rgb(t.text_primary)),
                    );
                    ui.label(
                        RichText::new(crate::i18n::tf(
                            "groups.join_preview_members",
                            "count",
                            &preview.member_count.to_string(),
                        ))
                        .size(tokens::rich::META_SIZE)
                        .color(rgb(t.text_secondary)),
                    );
                });
            });
            if let Some(description) = &preview.description {
                ui.add_space(SP_1);
                ui.label(
                    RichText::new(description.clone())
                        .size(tokens::TEXT_CAPTION)
                        .color(rgb(t.text_secondary)),
                );
            }
            if let Some(creator) = &preview.creator_label {
                ui.add_space(SP_1);
                ui.label(
                    RichText::new(crate::i18n::tf("groups.join_preview_creator", "name", creator))
                        .size(tokens::rich::META_SIZE)
                        .color(rgb(t.text_faint)),
                );
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The preview card wears the group's own photo once the
    /// avatar pipeline holds one for the preview's group JID,
    /// instead of the default group disc it painted before
    /// the JID reached the card.
    #[test]
    fn join_preview_paints_the_group_photo() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = crate::state::App::new(crate::state::Args::for_test(), &ctx);
        app.session.live = None;
        app.session.live_mode = false;
        let group_jid = "120363000000000007@g.us";
        let tex = ctx.load_texture(
            "join-preview-group",
            egui::ColorImage::new([4, 4], vec![egui::Color32::from_rgb(40, 160, 90); 16]),
            egui::TextureOptions::default(),
        );
        let photo = tex.id();
        app.media.live_avatar_textures.insert(group_jid.to_owned(), tex);
        app.panels.groups.join_link_input = "https://chat.whatsapp.com/example".to_owned();
        app.panels.groups.join_preview = Some(crate::state::JoinPreview {
            link: "https://chat.whatsapp.com/example".to_owned(),
            group_jid: group_jid.to_owned(),
            title: "Weekend hikers".to_owned(),
            member_count: 12,
            description: None,
            creator_label: None,
        });
        let t = app.tokens();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                draw_join_preview(&mut app, t, ui);
            });
        });
        out.textures_delta.clear();
        assert!(
            out.shapes.iter().any(|clipped| match &clipped.shape {
                egui::Shape::Mesh(mesh) => mesh.texture_id == photo,
                _ => false,
            }),
            "the preview disc paints the group photo texture"
        );
    }
}

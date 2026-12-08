//! The join-by-link dialog's behavior: the two-step join
//! action (fetch the invite preview first, join second)
//! and the preview card the dialog paints for the typed
//! link.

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
        if !app.send_backend_outcome(backend::BackendCommand::FetchGroupInviteInfo { link }) {
            return false;
        }
        app.panels.groups.join_link_error = None;
        return false;
    }
    if !app.send_backend_outcome(backend::BackendCommand::JoinGroupByLink { link }) {
        return false;
    }
    app.panels.groups.join_link_error = None;
    app.panels.groups.join_link_input.clear();
    app.panels.groups.join_preview = None;
    true
}

/// Paints the invite preview card for the link currently
/// typed into the join dialog, when the backend has
/// reported one for exactly that link: the group avatar
/// disc, the group's name and member count, its
/// description when it has one, and who created it when
/// the server reported a creator. The disc is the group
/// default avatar; the preview carries no group photo.
pub(crate) fn draw_join_preview(
    app: &crate::state::App,
    t: core::theme::Tokens,
    ui: &mut egui::Ui,
) {
    let Some(preview) = &app.panels.groups.join_preview else {
        return;
    };
    if preview.link != app.panels.groups.join_link_input.trim() {
        return;
    }
    ui.add_space(SP_2);
    egui::Frame::new()
        .fill(rgb(t.bg_panel_alt))
        .corner_radius(egui::CornerRadius::same(crate::theme::RADIUS_PANEL))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(44.0), egui::Sense::hover());
                let seed = preview.title.bytes().fold(0u8, |acc, b| acc.wrapping_add(b));
                crate::widgets::paint_avatar(
                    ui.painter(),
                    rect.center(),
                    22.0,
                    &preview.title,
                    true,
                    seed,
                );
                ui.add_space(SP_1);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(preview.title.clone())
                            .size(14.0)
                            .strong()
                            .color(rgb(t.text_primary)),
                    );
                    ui.label(
                        RichText::new(crate::i18n::tf(
                            "groups.join_preview_members",
                            "count",
                            &preview.member_count.to_string(),
                        ))
                        .size(11.0)
                        .color(rgb(t.text_secondary)),
                    );
                });
            });
            if let Some(description) = &preview.description {
                ui.add_space(SP_1);
                ui.label(
                    RichText::new(description.clone()).size(12.0).color(rgb(t.text_secondary)),
                );
            }
            if let Some(creator) = &preview.creator_label {
                ui.add_space(SP_1);
                ui.label(
                    RichText::new(crate::i18n::tf("groups.join_preview_creator", "name", creator))
                        .size(11.0)
                        .color(rgb(t.text_faint)),
                );
            }
        });
}

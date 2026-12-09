//! The Send link picker: the destination chat for a created
//! call link, searched like the new-call picker. Split out of
//! the parent Calls module so that file stays within its size
//! fence; the parent keeps only the dialog's entry point.
//!
//! Picking a chat sends the link as a normal text message
//! through the existing send path, then opens that chat and
//! closes both dialogs. Closing it without sending returns to
//! the link it came from: the created link, or the join
//! dialog's preview.

use crate::theme::{rgb, SP_1_5};
use core::model::Chat;
use eframe::egui::{self, CornerRadius, Pos2, Sense, Vec2};

/// The Send link picker's entry point: the centered dialog
/// shell over the destination rows.
pub(super) fn draw_link_send_picker(app: &mut crate::state::App, ctx: &egui::Context) {
    if !app.calls.link_send_open {
        return;
    }
    let t = app.shell.tokens;
    let mut close = false;
    let mut send_to: Option<u64> = None;
    close |= crate::widgets::dialog_dismissed(ctx, "call_link_send", t);
    let targets = super::picker_targets(&app.chatlist.chats, &app.calls.link_send_search);
    let no_targets = targets.is_empty();
    let window = super::calls_favorites::photo_window_range(ctx, "call_link_send", targets.len());
    let target_ids: Vec<u64> = targets[window].iter().map(|c| c.id).collect();
    let photos = app.call_photos(ctx, &target_ids);
    let mut query = std::mem::take(&mut app.calls.link_send_search);
    egui::Window::new(crate::i18n::t("call.send_link_via_whatsapp"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(
            crate::widgets::dialog_content_width(ctx) + 48.0,
            crate::widgets::dialog_height_for(ctx.content_rect().height(), 428.0),
        ))
        .frame(crate::widgets::dialog_frame(t))
        .show(ctx, |ui| {
            ui.set_width(crate::widgets::dialog_content_width(ctx));
            // Title row: the dialog title step, shared
            // icon close at the right edge.
            ui.horizontal(|ui| {
                crate::widgets::dialog_title(ui, &crate::i18n::t("call.send_link_via_whatsapp"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::widgets::icon_button(
                        ui,
                        t,
                        crate::icons::Icon::X,
                        28.0,
                        &crate::i18n::t("common.close"),
                        None,
                    )
                    .clicked()
                    {
                        close = true;
                    }
                });
            });
            ui.add_space(SP_1_5);
            crate::widgets::search_pill(
                ui,
                t,
                egui::Id::unique("call_link_send_search"),
                &crate::i18n::t("calls.search_hint"),
                &crate::i18n::t("search.clear"),
                &mut query,
            );
            ui.add_space(SP_1_5);
            if no_targets {
                crate::empty_states::inline(
                    ui,
                    t,
                    crate::empty_states::Pictogram::Call,
                    &crate::i18n::t(if query.trim().is_empty() {
                        "calls.picker_empty"
                    } else {
                        "search.no_results"
                    }),
                );
            } else {
                send_to = link_send_rows(ui, t, &targets, &photos);
            }
        });
    finish_link_send(app, query, send_to, close);
}

/// Applies the Send link picker's outcome: send to the
/// picked chat, or close back to the dialog it came from.
fn finish_link_send(app: &mut crate::state::App, query: String, send_to: Option<u64>, close: bool) {
    app.calls.link_send_search = query;
    if let Some(id) = send_to {
        let url = app.calls.link_send_url.clone();
        let from_join = app.calls.link_send_from_join;
        app.open_call_target(id);
        app.send_live_text(&url, None, &[]);
        app.calls.link_send_open = false;
        app.calls.link_send_url.clear();
        app.calls.link_send_from_join = false;
        if from_join {
            // A shared join link is consumed like a shared
            // created one: the join dialog stays closed and a
            // reopened dialog starts from its entry state.
            app.calls.link_join_open = false;
            app.calls.link_preview = None;
            app.calls.link_error = None;
            app.calls.link_attempt.clear();
            app.calls.link_input.clear();
        } else {
            app.calls.link_create_open = false;
            app.calls.link_created = None;
            app.calls.link_create_approval = false;
        }
    }
    if close {
        app.calls.link_send_open = false;
        if app.calls.link_send_from_join {
            app.calls.link_join_open = true;
        } else {
            app.calls.link_create_open = true;
        }
        app.calls.link_send_from_join = false;
    }
}

/// The picker's destination rows: one per contact, avatar
/// and name, hover-only fill. Returns the picked chat's id.
fn link_send_rows(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    targets: &[Chat],
    photos: &std::collections::HashMap<u64, crate::widgets::AvatarPhoto>,
) -> Option<u64> {
    let mut send_to = None;
    crate::widgets::show_scroll_rows(
        ui,
        "call_link_send",
        egui::ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]),
        44.0,
        targets.len(),
        |ui, range| {
            super::calls_favorites::store_painted_range(ui.ctx(), "call_link_send", &range);
            for chat in &targets[range] {
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
                let painter = ui.painter();
                if resp.hovered() {
                    painter.rect_filled(
                        rect,
                        CornerRadius::same(t.radius.micro),
                        crate::theme::panel_step_fill(t),
                    );
                }
                let avatar_center = Pos2::new(rect.left() + 20.0, rect.center().y);
                crate::widgets::paint_chat_avatar_state(
                    painter,
                    avatar_center,
                    13.0,
                    chat,
                    photos.get(&chat.id).copied().unwrap_or_default(),
                );
                let name_text = crate::widgets::ellipsize(
                    ui,
                    &chat.title,
                    crate::theme::medium(12.0),
                    (rect.right() - (rect.left() + 44.0)).max(0.0),
                );
                painter.text(
                    Pos2::new(rect.left() + 44.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    name_text,
                    crate::theme::medium(12.0),
                    rgb(t.text_primary),
                );
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    send_to = Some(chat.id);
                }
            }
        },
    );
    send_to
}

//! Conversation chrome strips: the blocked-chat strip and
//! drag and drop files into the open chat, the WA Web
//! surface: while files from the OS hover the window, the
//! conversation paints the drop overlay (a translucent wash
//! with an accent border and the drop hint, the
//! `--attach-media-drop-overlay` / `--attach-media-drop-border`
//! anatomy); dropping stages the files through the same
//! attach flow the picker uses, so kind classification, the
//! size refusal and the document preview all behave exactly
//! as a pick. Folders are ignored, the way WA Web ignores
//! them.

use crate::state::App;
use crate::theme::{rgb, SP_2_5};
use core::theme::Tokens;
use eframe::egui::{
    self, Align, Align2, CornerRadius, FontId, Layout, Margin, RichText, Sense, Stroke, Vec2,
};

/// Stages this frame's dropped files through the attach
/// flow, unless the chat cannot take attachments (a channel
/// the user cannot post to, the follower bar's rule).
/// Returns whether drops are blocked, for the overlay.
pub(crate) fn handle_drop(app: &mut App, ctx: &egui::Context, chat: &core::model::Chat) -> bool {
    if app.channel_composer_blocked(chat).is_some() {
        return true;
    }
    let dropped = take_dropped_paths(ctx);
    if !dropped.is_empty() {
        app.stage_files(ctx, dropped);
    }
    false
}

/// Whether files from the OS are hovering the window this
/// frame: the overlay's trigger.
pub(crate) fn files_hovering(ctx: &egui::Context) -> bool {
    ctx.input(|i| !i.raw.hovered_files.is_empty())
}

/// The file paths dropped this frame, folders filtered out.
/// Empty on every frame without a drop.
pub(crate) fn take_dropped_paths(ctx: &egui::Context) -> Vec<std::path::PathBuf> {
    let dropped = ctx.input(|i| i.raw.dropped_files.clone());
    dropped
        .into_iter()
        .map(|file| file.path().to_path_buf())
        .filter(|path| !path.as_os_str().is_empty() && !path.is_dir())
        .collect()
}

/// Paints the drop overlay while files hover and the chat
/// can take them, over the conversation rect (the zone
/// minus the dock column when it takes layout space).
pub(crate) fn paint_drop_overlay_if_hovering(
    ui: &egui::Ui,
    zone_rect: egui::Rect,
    dock_w: f32,
    dock_overlay: bool,
    drop_blocked: bool,
    t: Tokens,
) {
    if drop_blocked || !files_hovering(ui.ctx()) {
        return;
    }
    let mut rect = zone_rect;
    if !dock_overlay {
        rect.max.x -= dock_w;
    }
    paint_drop_overlay(ui, rect, t);
}

/// Paints the drop overlay over the conversation rect: the
/// translucent wash, the accent border inset from the edge,
/// and the centred hint. Paint only; the drop itself is
/// read from the frame input by the conversation draw.
pub(crate) fn paint_drop_overlay(ui: &egui::Ui, rect: egui::Rect, t: Tokens) {
    let painter = ui.painter();
    let accent = rgb(t.accent);
    painter.rect_filled(
        rect,
        CornerRadius::ZERO,
        egui::Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 36),
    );
    let inset = rect.shrink(12.0);
    painter.rect_stroke(
        inset,
        CornerRadius::same(t.radius.small),
        Stroke::new(2.0_f32, accent),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        crate::i18n::t("attach.drop_hint"),
        FontId::proportional(20.0),
        rgb(t.text_primary),
    );
}

/// A blocked direct chat's strip under the header, with the
/// way back right there. The conversation stays readable
/// and the history stays put (WhatsApp keeps blocked chats
/// in the list and openable); the strip just stops it
/// presenting as a normal conversation.
pub(crate) fn draw_blocked_strip(
    app: &mut App,
    ui: &mut egui::Ui,
    t: Tokens,
    chat: &core::model::Chat,
) {
    if chat.kind == core::model::ChatKind::Dm && app.session.blocked_chats.contains(&chat.id) {
        let mut unblock = false;
        egui::Frame::new().fill(rgb(t.bg_panel_alt)).inner_margin(Margin::symmetric(12, 6)).show(
            ui,
            |ui| {
                ui.with_layout(
                    Layout::left_to_right(Align::Center).with_main_align(Align::Center),
                    |ui| {
                        ui.label(
                            RichText::new(crate::i18n::t("conversation.blocked_note"))
                                .size(12.0)
                                .color(rgb(t.text_secondary)),
                        );
                        ui.add_space(SP_2_5);
                        if crate::widgets::button(
                            ui,
                            t,
                            &crate::i18n::t("common.unblock"),
                            crate::widgets::Btn::Secondary,
                        )
                        .clicked()
                        {
                            unblock = true;
                        }
                    },
                );
            },
        );
        if unblock {
            app.toggle_block_contact(chat.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct TestFile(std::path::PathBuf);

    impl egui::DroppedFile for TestFile {
        fn path(&self) -> &std::path::Path {
            &self.0
        }

        fn bytes(&self) -> Result<Vec<u8>, String> {
            std::fs::read(&self.0).map_err(|e| e.to_string())
        }
    }

    fn dropped(path: std::path::PathBuf) -> egui::DroppedFileHandle {
        std::sync::Arc::new(TestFile(path))
    }

    #[test]
    fn dropped_folders_are_ignored_files_are_kept() {
        let ctx = egui::Context::default();
        let dir = std::env::temp_dir();
        let file = dir.join("whatnext-drop-test.txt");
        std::fs::write(&file, b"x").unwrap();
        let raw = egui::RawInput {
            dropped_files: vec![
                dropped(dir.clone()),
                dropped(file.clone()),
                dropped(std::path::PathBuf::new()),
            ],
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |_| {});
        out.textures_delta.clear();
        // run_ui consumed the frame input; read through a
        // second frame carrying the same drop, the way the
        // conversation draw reads it mid-frame.
        let raw = egui::RawInput {
            dropped_files: vec![dropped(dir), dropped(file.clone())],
            ..Default::default()
        };
        let mut paths = Vec::new();
        let mut out = ctx.run_ui(raw, |ui| {
            paths = take_dropped_paths(ui.ctx());
        });
        out.textures_delta.clear();
        assert_eq!(paths.as_slice(), std::slice::from_ref(&file));
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn hovering_files_trigger_the_overlay() {
        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            hovered_files: vec![egui::HoveredFile::default()],
            ..Default::default()
        };
        let mut hovering = false;
        let mut out = ctx.run_ui(raw, |ui| {
            hovering = files_hovering(ui.ctx());
        });
        out.textures_delta.clear();
        assert!(hovering);
        let mut hovering = true;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            hovering = files_hovering(ui.ctx());
        });
        out.textures_delta.clear();
        assert!(!hovering, "no hover, no overlay");
    }
}

/// The conversation header avatar. Returns true when clicked (opens the profile panel).
pub(super) fn header_avatar(
    ui: &mut egui::Ui,
    t: Tokens,
    chat: &core::model::Chat,
    photo: crate::widgets::AvatarPhoto,
    own_account: bool,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
    if own_account {
        crate::widgets::paint_chat_avatar_state_own(ui.painter(), rect.center(), 20.0, chat, photo);
    } else {
        crate::widgets::paint_chat_avatar_state(ui.painter(), rect.center(), 20.0, chat, photo);
    }
    let label = format!("{}, {}", crate::i18n::t("conversation.view_profile"), chat.title);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
    if response.has_focus() {
        ui.painter().circle_stroke(rect.center(), 19.25, egui::Stroke::new(1.5_f32, rgb(t.accent)));
    }
    response.on_hover_text(crate::i18n::t("conversation.view_profile")).clicked()
}

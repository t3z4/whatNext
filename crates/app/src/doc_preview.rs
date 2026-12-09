//! The staged-media stage screen: WhatsApp's full-screen
//! answer to every pick, drawn over the
//! conversation panel. The picked file stands in the middle
//! of the chat backdrop (a document as its card, a photo or
//! video as its image at stage size), the staged set rides
//! as a thumbnail strip with an add tile, an editable photo
//! carries the HD toggle and the editor entry, and the caption pill, the
//! view-once toggle for a single photo or video and the
//! round accent send button close the bottom. Closing the
//! screen (the X, or Escape) unstages everything; sending
//! goes through the same `send_staged` the composer strip
//! sends through, with the caption riding the first file.

use super::*;
use crate::theme::rgb;
use crate::tokens;
use core::theme::Tokens;
use eframe::egui::{Align, CornerRadius, Layout, Pos2, Sense, Stroke, Vec2};
use state::{StagedKind, StagedMedia};

/// The index of the first file a `stage_files` call added
/// at or after `base` (the stage length when the call
/// began), or `None` when the call staged nothing: the
/// stage screen opens on exactly this index, whatever kind
/// the file is.
pub(crate) fn first_staged_item(staged: &[StagedMedia], base: usize) -> Option<usize> {
    if base < staged.len() {
        Some(base)
    } else {
        None
    }
}

/// A byte count the way the document preview's meta line
/// states it, mirroring the document bubble's own format:
/// bytes under 1 KiB, whole KiB below 1 MiB, then MiB and
/// GiB with one decimal.
fn doc_size_label(size_bytes: u64) -> String {
    if size_bytes < 1024 {
        format!("{size_bytes} B")
    } else if size_bytes < 1024 * 1024 {
        format!("{} KB", size_bytes / 1024)
    } else if size_bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", size_bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} GB", size_bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

/// Trims `text` with a trailing ellipsis until its laid-out
/// width fits `max_w`: the preview's file name states the
/// whole name when it fits and never paints past its stage.
fn fit_text(painter: &egui::Painter, text: &str, font: egui::FontId, max_w: f32) -> String {
    let fits = |s: &str| {
        painter.layout_no_wrap(s.to_owned(), font.clone(), egui::Color32::WHITE).size().x <= max_w
    };
    if fits(text) {
        return text.to_owned();
    }
    let mut out = text.to_owned();
    while !out.is_empty() && !fits(&format!("{out}…")) {
        out.pop();
    }
    format!("{out}…")
}

/// Where the thumbnail strip starts: centred while it
/// fits the panel, and once it outgrows the panel (many
/// files, or a narrow window) shifted like a carousel so
/// the selected tile stays in view with its neighbours,
/// clamped so neither end overshoots the panel edge.
/// Without the shift the outer tiles painted off-panel
/// and could never be selected or removed.
fn strip_start_x(panel: egui::Rect, total: f32, selected_center: f32) -> f32 {
    let margin = 12.0;
    if total + margin * 2.0 <= panel.width() {
        return panel.center().x - total / 2.0;
    }
    let centred = panel.center().x - selected_center;
    centred.clamp(panel.right() - margin - total, panel.left() + margin)
}

/// The texture the stage paints for the selected file: a
/// photo decodes at stage size (the 160 px strip thumbnail
/// would smear across the screen), cached by path in the
/// context so switching tiles back and forth decodes once
/// per file. A video keeps its thumbnail; a failed decode
/// falls back to the thumbnail too, never to a placeholder.
fn stage_texture(
    ui: &egui::Ui,
    kind: StagedKind,
    path: &std::path::Path,
    thumb: Option<(egui::TextureId, Vec2)>,
) -> Option<(egui::TextureId, Vec2)> {
    // A photo stages at stage size from a real decode
    // (the 160 px strip thumbnail would smear across the
    // screen), cached by path in the context so switching
    // tiles back and forth decodes once per file. A video
    // keeps its thumbnail; a failed decode falls back to
    // the thumbnail too, never to a placeholder.
    if kind == StagedKind::Photo {
        let key = egui::Id::unique("stage_photo_texture");
        let cached =
            ui.ctx().data(|d| d.get_temp::<(std::path::PathBuf, egui::TextureHandle)>(key));
        match cached {
            Some((cached_path, tex)) if cached_path == *path => Some((tex.id(), tex.size_vec2())),
            _ => image::ImageReader::open(path)
                .ok()
                .and_then(|r| r.with_guessed_format().ok())
                .and_then(|r| r.decode().ok())
                .map(|img| {
                    let preview = img.thumbnail(1400, 1400);
                    let rgba = preview.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                    let tex =
                        ui.ctx().load_texture("stage_photo", color, egui::TextureOptions::LINEAR);
                    let out = (tex.id(), tex.size_vec2());
                    ui.ctx().data_mut(|d| d.insert_temp(key, (path.to_path_buf(), tex)));
                    out
                })
                .or(thumb),
        }
    } else {
        thumb
    }
}

/// The stage's round chrome (close, edit, view-once): a
/// spring hover wash that grows in instead of snapping, a
/// deeper press wash, and the accent focus ring, the same
/// answers the call discs give. `rest` paints the resting
/// disc when the control carries one (the armed view-once
/// toggle); the plain chrome rests transparent on the stage.
fn stage_disc_wash(
    ui: &egui::Ui,
    key: &'static str,
    rect: egui::Rect,
    resp: &egui::Response,
    t: Tokens,
    rest: Option<egui::Color32>,
) {
    let hov = crate::anim::hover_factor(ui, ("doc_stage_disc", key), resp.hovered());
    let press =
        crate::anim::press_factor(ui, ("doc_stage_disc", key), resp.is_pointer_button_down_on());
    if let Some(fill) = rest {
        ui.painter().circle_filled(rect.center(), 20.0, fill);
    } else if hov > 0.001 || press > 0.001 {
        let alpha = (hov * 150.0 + press * 105.0).min(255.0) as u8;
        ui.painter().circle_filled(
            rect.center(),
            20.0,
            crate::theme::glass_wash(t, t.bg_panel_alt, alpha),
        );
    }
    if resp.has_focus() {
        ui.painter().circle_stroke(rect.center(), 23.0, Stroke::new(1.5, rgb(t.accent)));
    }
}

impl App {
    /// Drops the whole stage without sending: the preview
    /// screen's close (its X, or Escape). Pasted temp files
    /// backing the stage are deleted with it, the caption
    /// goes too, and the preview closes.
    pub(crate) fn discard_staged(&mut self) {
        let dropped = std::mem::take(&mut self.conversation.composer.staged);
        for item in &dropped {
            crate::attach::discard_pasted_temp(&item.path);
        }
        self.conversation.composer.staged_caption.clear();
        self.conversation.composer.staged_chat = None;
        self.conversation.composer.doc_preview = None;
    }

    /// Draws the preview screen over the conversation panel
    /// while it is open (see the module docs). `engaged` is
    /// the conversation draw's read-by-action flag, forwarded
    /// to the send.
    pub(crate) fn draw_doc_preview(
        &mut self,
        ui: &mut egui::Ui,
        panel: egui::Rect,
        engaged: &mut bool,
    ) {
        let Some(index) = self.conversation.composer.doc_preview else {
            return;
        };
        if self.conversation.composer.staged.is_empty() {
            self.conversation.composer.doc_preview = None;
            return;
        }
        let t = self.tokens();
        let ctx = ui.ctx().clone();
        let index = index.min(self.conversation.composer.staged.len() - 1);
        self.conversation.composer.doc_preview = Some(index);

        // The screen is drawn in a foreground area over the
        // whole conversation panel: the composer (with its
        // own staged strip) is itself a foreground surface
        // inside the panel, so a preview painted in the
        // panel's own pass would land UNDER the composer.
        // The area's first allocation is the scrim: the chat
        // backdrop token, opaque, swallowing every click
        // that lands on it, so nothing under the screen can
        // be reached.
        let mut close = false;
        let mut add_more: Option<StagedKind> = None;
        let mut edit = false;
        let mut send = false;
        egui::Area::new(egui::Id::unique("doc_preview"))
            .order(egui::Order::Foreground)
            .fixed_pos(panel.min)
            .show(&ctx, |ui| {
                let (scrim, _) = ui.allocate_exact_size(panel.size(), Sense::click());
                ui.painter().rect_filled(scrim, CornerRadius::ZERO, rgb(t.bg_chat));
                close = self.draw_doc_close(ui, panel, t);
                self.draw_stage_hd(ui, panel, t);
                edit = self.draw_stage_edit(ui, panel, t);
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    close = true;
                }
                self.draw_doc_stage(ui, panel, t);
                add_more = self.draw_doc_strip(ui, panel, t);
                send = self.draw_doc_caption_row(ui, panel, t);
            });

        // While the editor screen rides above the stage, the
        // stage's own keys and clicks are inert: Escape there
        // closes the editor only, never the stage under it,
        // and Enter in the caption cannot send mid-edit.
        if self.conversation.photo_editor.is_some() {
            close = false;
            send = false;
            edit = false;
            add_more = None;
        }
        let focus_key = egui::Id::unique("doc_preview_caption_focused");
        if edit {
            let index = self.conversation.composer.doc_preview.unwrap_or(0);
            self.open_photo_editor(index);
        }
        match add_more {
            Some(StagedKind::Document) => self.pick_document(&ctx),
            Some(_) => self.pick_photos(&ctx),
            None => {}
        }
        if close {
            self.discard_staged();
            ctx.data_mut(|d| d.insert_temp(focus_key, false));
        } else if send {
            self.send_staged(engaged);
            ctx.data_mut(|d| d.insert_temp(focus_key, false));
        }
    }

    /// The close control at the screen's top left, its only
    /// chrome: true when clicked.
    fn draw_doc_close(&mut self, ui: &mut egui::Ui, panel: egui::Rect, t: Tokens) -> bool {
        let rect = egui::Rect::from_min_size(panel.min + Vec2::new(12.0, 12.0), Vec2::splat(40.0));
        let resp = ui
            .interact(rect, egui::Id::unique("doc_preview_close"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(crate::i18n::t("common.close"));
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t("common.close"))
        });
        stage_disc_wash(ui, "close", rect, &resp, t, None);
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::X,
            rect.center(),
            22.0,
            rgb(t.text_primary),
            rgb(t.bg_chat),
        );
        resp.clicked()
    }

    /// The editor entry at the screen's top right, shown
    /// only when the selected file is an editable photo:
    /// true when clicked. The native stage carries its edit
    /// tools in this corner; crop and rotate live in the
    /// editor screen it opens.
    fn draw_stage_edit(&mut self, ui: &mut egui::Ui, panel: egui::Rect, t: Tokens) -> bool {
        let index = self.conversation.composer.doc_preview.unwrap_or(0);
        let Some(item) = self.conversation.composer.staged.get(index) else {
            return false;
        };
        if !crate::attach::staged_photo_editable(item) {
            return false;
        }
        let rect = egui::Rect::from_min_size(
            egui::pos2(panel.right() - 52.0, panel.top() + 12.0),
            Vec2::splat(40.0),
        );
        let resp = ui
            .interact(rect, egui::Id::unique("stage_edit"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(crate::i18n::t("composer.edit_photo"));
        stage_disc_wash(ui, "edit", rect, &resp, t, None);
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Edit,
            rect.center(),
            22.0,
            rgb(t.text_primary),
            rgb(t.bg_chat),
        );
        resp.clicked()
    }

    /// The HD toggle at the screen's top right, left of the
    /// editor entry, shown only for an editable photo
    /// off is native standard quality, on sends
    /// the original bytes. The pill states the choice the
    /// send will honour.
    fn draw_stage_hd(&mut self, ui: &mut egui::Ui, panel: egui::Rect, t: Tokens) {
        let index = self.conversation.composer.doc_preview.unwrap_or(0);
        let Some(item) = self.conversation.composer.staged.get(index) else {
            return;
        };
        if !crate::attach::staged_photo_editable(item) {
            return;
        }
        let on = item.hd;
        let rect = egui::Rect::from_min_size(
            egui::pos2(panel.right() - 108.0, panel.top() + 16.0),
            Vec2::new(48.0, 32.0),
        );
        let resp = ui
            .interact(rect, egui::Id::unique("stage_hd"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(crate::i18n::t("editor.hd_hint"));
        let hov = crate::anim::hover_factor(ui, ("doc_stage_hd",), resp.hovered());
        if on {
            let stepped = core::theme::mix(t.accent, core::theme::hover_step(t.accent), hov);
            ui.painter().rect_filled(rect, CornerRadius::same(t.radius.panel), rgb(stepped));
        } else if hov > 0.001 {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(t.radius.panel),
                crate::theme::glass_wash(t, t.bg_panel_alt, (hov * 255.0) as u8),
            );
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(
                rect.expand(3.0),
                CornerRadius::same(t.radius.panel),
                Stroke::new(1.5, rgb(t.accent)),
                egui::StrokeKind::Outside,
            );
        }
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            crate::i18n::t("editor.hd"),
            crate::theme::semibold(tokens::rich::BODY_SIZE),
            if on { rgb(t.on_accent()) } else { rgb(t.text_secondary) },
        );
        if resp.clicked() {
            if let Some(item) = self.conversation.composer.staged.get_mut(index) {
                item.hd = !on;
            }
        }
    }

    /// The stage: the selected file, centered between the
    /// close row and the strip and caption rows. A file with
    /// a decoded thumbnail shows the image itself; anything
    /// else (a document, or media whose thumbnail never
    /// decoded) shows the document card: glyph and extension
    /// on a panel card, the name under it, and the size read
    /// from disk under the name.
    /// The staged item the stage shows: its kind, name, path,
    /// and thumbnail handle when one decoded.
    fn doc_stage_item(
        &self,
    ) -> (StagedKind, String, std::path::PathBuf, Option<(egui::TextureId, Vec2)>) {
        let index = self.conversation.composer.doc_preview.unwrap_or(0);
        let staged_item = &self.conversation.composer.staged[index];
        (
            staged_item.kind,
            staged_item.name.clone(),
            staged_item.path.clone(),
            staged_item.thumb.as_ref().map(|tex| (tex.id(), tex.size_vec2())),
        )
    }

    fn draw_doc_stage(&mut self, ui: &mut egui::Ui, panel: egui::Rect, t: Tokens) {
        let (kind, name, path, thumb) = self.doc_stage_item();
        let stage = egui::Rect::from_min_max(
            egui::pos2(panel.left(), panel.top() + 64.0),
            egui::pos2(panel.right(), panel.bottom() - 168.0),
        );
        let stage_tex = stage_texture(ui, kind, &path, thumb);
        if let (true, Some((tex_id, tex_size))) = (kind != StagedKind::Document, stage_tex) {
            let avail = Vec2::new((stage.width() - 96.0).max(0.0), stage.height().max(0.0));
            let scale = (avail.x / tex_size.x).min(avail.y / tex_size.y).max(0.0);
            let rect = egui::Rect::from_center_size(stage.center(), tex_size * scale);
            // The photo floats on the stage ground: the modal
            // shadow under its frame grounds it instead of
            // pasting it flat on the chat backdrop.
            ui.painter().add(
                crate::theme::modal_shadow(t).as_shape(rect, CornerRadius::same(t.radius.panel)),
            );
            crate::widgets::paint_rounded_image(
                ui.painter(),
                tex_id,
                rect,
                egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                CornerRadius::same(t.radius.panel),
                egui::Color32::WHITE,
            );
            return;
        }
        // The card shrinks inside a narrow or short stage
        // instead of clipping at both edges; its inner
        // offsets scale with it below.
        let card_size = Vec2::new(
            232.0_f32.min((stage.width() - 32.0).max(0.0)),
            248.0_f32.min((stage.height() - 72.0).max(0.0)),
        );
        let card = egui::Rect::from_center_size(stage.center(), card_size);
        let card_scale = if card_size.y > 0.0 { card_size.y / 248.0 } else { 0.0 };
        // The document card is the stage's one floating
        // surface: the panel radius and the modal shadow, so
        // it reads as a sheet held over the backdrop in both
        // schemes (white on cream needs the shadow most).
        ui.painter()
            .add(crate::theme::modal_shadow(t).as_shape(card, CornerRadius::same(t.radius.panel)));
        ui.painter().rect_filled(card, CornerRadius::same(t.radius.panel), rgb(t.bg_panel_alt));
        let ext = name
            .rsplit_once('.')
            .map(|(_, e)| e)
            .filter(|e| !e.is_empty() && e.len() <= 5)
            .map(str::to_uppercase);
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Document,
            egui::pos2(card.center().x, card.top() + 92.0 * card_scale),
            84.0 * card_scale,
            rgb(t.text_secondary),
            rgb(t.bg_panel_alt),
        );
        if let Some(ext) = ext.filter(|_| card_scale >= 0.35) {
            // The extension as a small accent pill under the
            // glyph: the file type is the card's one fact, so
            // it carries the accent instead of sitting as
            // plain grey text.
            let galley = ui.painter().layout_no_wrap(
                ext,
                crate::theme::semibold(tokens::TEXT_CAPTION * card_scale),
                rgb(t.on_accent()),
            );
            let pill = egui::Rect::from_center_size(
                egui::pos2(card.center().x, card.top() + 168.0 * card_scale),
                galley.size() + Vec2::new(20.0, 10.0) * card_scale,
            );
            ui.painter().rect_filled(pill, CornerRadius::same(t.radius.panel), rgb(t.accent));
            ui.painter().galley(
                pill.min + Vec2::new(10.0, 5.0) * card_scale,
                galley,
                rgb(t.on_accent()),
            );
        }
        let name_w = (stage.width() - 96.0).clamp(0.0, 460.0);
        let name =
            fit_text(ui.painter(), &name, crate::theme::medium(tokens::rich::ROW_SIZE), name_w);
        ui.painter().text(
            egui::pos2(stage.center().x, card.bottom() + 22.0),
            egui::Align2::CENTER_CENTER,
            name,
            crate::theme::medium(tokens::rich::ROW_SIZE),
            rgb(t.text_primary),
        );
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        ui.painter().text(
            egui::pos2(stage.center().x, card.bottom() + 44.0),
            egui::Align2::CENTER_CENTER,
            doc_size_label(size),
            egui::FontId::proportional(tokens::rich::BODY_SIZE),
            rgb(t.text_secondary),
        );
    }

    /// The thumbnail strip: one tile per file, the selected
    /// tile ringed in the accent, a remove badge per tile
    /// (removing the last file closes the screen), and an add
    /// tile at the end. The add tile returns the selected
    /// file's kind, so adding to a photo stage picks photos
    /// and adding to a document stage picks a document.
    fn draw_doc_strip(
        &mut self,
        ui: &mut egui::Ui,
        panel: egui::Rect,
        t: Tokens,
    ) -> Option<StagedKind> {
        let len = self.conversation.composer.staged.len();
        let selected = self.conversation.composer.doc_preview.unwrap_or(0);
        let tile = 54.0;
        let gap = 8.0;
        let total = (len as f32 + 1.0) * tile + (len as f32) * gap;
        let selected_center = selected as f32 * (tile + gap) + tile / 2.0;
        let mut x = strip_start_x(panel, total, selected_center);
        let y = panel.bottom() - 148.0;
        // Tiles shifted off either edge clip at the panel
        // instead of painting over the conversation beside
        // the stage.
        let clip = egui::Rect::from_min_max(
            egui::pos2(panel.left(), y - 6.0),
            egui::pos2(panel.right(), y + tile + 6.0),
        );
        let saved_clip = ui.clip_rect();
        ui.set_clip_rect(saved_clip.intersect(clip));
        let mut select: Option<usize> = None;
        let mut remove: Option<usize> = None;
        let mut add_more: Option<StagedKind> = None;
        for (i, staged_item) in self.conversation.composer.staged.iter().enumerate() {
            let rect = egui::Rect::from_min_size(egui::pos2(x, y), Vec2::splat(tile));
            let resp = ui
                .interact(rect, egui::Id::unique(("doc_preview_tile", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(&staged_item.name);
            resp.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::Button,
                    true,
                    i == selected,
                    staged_item.name.clone(),
                )
            });
            let tile_hov = crate::anim::hover_factor(ui, ("doc_stage_tile", i), resp.hovered());
            if let Some(tex) = &staged_item.thumb {
                crate::widgets::paint_rounded_image(
                    ui.painter(),
                    tex.id(),
                    rect,
                    egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    CornerRadius::same(t.radius.micro),
                    egui::Color32::WHITE,
                );
            } else {
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(t.radius.micro),
                    rgb(t.bg_panel_alt),
                );
                crate::icons::draw(
                    ui.painter(),
                    crate::icons::Icon::Document,
                    rect.center(),
                    22.0,
                    rgb(t.text_secondary),
                    rgb(t.bg_panel_alt),
                );
            }
            if tile_hov > 0.001 && i != selected {
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(t.radius.micro),
                    crate::theme::glass_wash(t, t.bg_panel_alt, (tile_hov * 110.0) as u8),
                );
            }
            if i == selected {
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(t.radius.micro),
                    Stroke::new(2.0, rgb(t.accent)),
                    egui::StrokeKind::Outside,
                );
            } else {
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(t.radius.micro),
                    Stroke::new(1.0, rgb(t.border)),
                    egui::StrokeKind::Inside,
                );
            }
            if resp.has_focus() {
                ui.painter().rect_stroke(
                    rect.expand(3.0),
                    CornerRadius::same(t.radius.micro),
                    Stroke::new(1.5, rgb(t.accent)),
                    egui::StrokeKind::Outside,
                );
            }
            if resp.clicked() {
                select = Some(i);
            }
            let badge_c = egui::pos2(rect.right() - 2.0, rect.top() + 2.0);
            // The badge paints at 16 across but takes a
            // 24-wide hit zone: removing one file from a
            // strip is a precision tap the painted disc
            // alone makes needlessly hard.
            let badge = ui
                .interact(
                    egui::Rect::from_center_size(badge_c, Vec2::splat(24.0)),
                    egui::Id::unique(("doc_preview_remove", i)),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(crate::i18n::t("common.remove"));
            badge.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t("common.remove"))
            });
            if badge.has_focus() {
                ui.painter().circle_stroke(badge_c, 11.0, Stroke::new(1.5, rgb(t.accent)));
            }
            ui.painter().circle_filled(badge_c, 8.0, rgb(t.bg_panel));
            crate::icons::draw(
                ui.painter(),
                crate::icons::Icon::X,
                badge_c,
                10.0,
                rgb(t.text_primary),
                rgb(t.bg_panel),
            );
            if badge.clicked() {
                remove = Some(i);
            }
            x += tile + gap;
        }
        let add_rect = egui::Rect::from_min_size(egui::pos2(x, y), Vec2::splat(tile));
        let add_resp = ui
            .interact(add_rect, egui::Id::unique("doc_preview_add"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(crate::i18n::t("common.add"));
        add_resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t("common.add"))
        });
        let add_hov = crate::anim::hover_factor(ui, ("doc_stage_add",), add_resp.hovered());
        if add_hov > 0.001 {
            ui.painter().rect_filled(
                add_rect,
                CornerRadius::same(t.radius.micro),
                crate::theme::glass_wash(t, t.bg_panel_alt, (add_hov * 200.0) as u8),
            );
        }
        ui.painter().rect_stroke(
            add_rect,
            CornerRadius::same(t.radius.micro),
            Stroke::new(1.0, rgb(t.border)),
            egui::StrokeKind::Inside,
        );
        if add_resp.has_focus() {
            ui.painter().rect_stroke(
                add_rect.expand(3.0),
                CornerRadius::same(t.radius.micro),
                Stroke::new(1.5, rgb(t.accent)),
                egui::StrokeKind::Outside,
            );
        }
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Plus,
            add_rect.center(),
            22.0,
            rgb(t.text_secondary),
            rgb(t.bg_chat),
        );
        if add_resp.clicked() {
            add_more = self.conversation.composer.staged.get(selected).map(|item| item.kind);
        }
        if let Some(i) = select {
            self.conversation.composer.doc_preview = Some(i);
        }
        if let Some(i) = remove {
            let removed = self.conversation.composer.staged.remove(i);
            crate::attach::discard_pasted_temp(&removed.path);
            if self.conversation.composer.staged.is_empty() {
                self.conversation.composer.staged_caption.clear();
                self.conversation.composer.staged_chat = None;
                self.conversation.composer.doc_preview = None;
            } else if selected >= self.conversation.composer.staged.len() {
                self.conversation.composer.doc_preview =
                    Some(self.conversation.composer.staged.len() - 1);
            }
        }
        ui.set_clip_rect(saved_clip);
        add_more
    }

    /// The caption pill and the send disc, one row at the
    /// screen's bottom. The pill edits the stage's existing
    /// caption state, so what is typed here is exactly what
    /// the send carries; the disc is badged with the file
    /// count when more than one file is staged. True when
    /// the message should send (disc clicked, or Enter in
    /// the caption).
    fn draw_doc_caption_row(&mut self, ui: &mut egui::Ui, panel: egui::Rect, t: Tokens) -> bool {
        let ctx = ui.ctx().clone();
        let len = self.conversation.composer.staged.len();
        let row_w = (panel.width() - 48.0).clamp(0.0, 680.0);
        let row_x = panel.center().x - row_w / 2.0;
        // View once rides the caption row for a single photo
        // or video, the native seat; an album or a document
        // has no view-once form and shows no toggle.
        let view_once =
            len == 1 && self.conversation.composer.staged[0].kind != StagedKind::Document;
        let pill_w = (if view_once { row_w - 112.0 } else { row_w - 60.0 }).max(0.0);
        let pill = egui::Rect::from_min_size(
            egui::pos2(row_x, panel.bottom() - 76.0),
            Vec2::new(pill_w, 48.0),
        );
        ui.painter().add(
            crate::theme::overlay_shadow(t)
                .as_shape(pill, CornerRadius::same(tokens::doc::PILL_RADIUS)),
        );
        ui.painter().rect_filled(
            pill,
            CornerRadius::same(tokens::doc::PILL_RADIUS),
            rgb(t.bg_panel_alt),
        );
        let inner = pill.shrink2(Vec2::new(16.0, 6.0));
        let mut child = ui.new_child(
            egui::UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)),
        );
        let edit = child.add(
            egui::TextEdit::singleline(&mut self.conversation.composer.staged_caption)
                .id(egui::Id::unique("doc_preview_caption"))
                .frame(egui::Frame::NONE)
                .hint_text(crate::i18n::t("attach.caption_hint"))
                .desired_width(inner.width()),
        );
        let focus_key = egui::Id::unique("doc_preview_caption_focused");
        let focused_once = ctx.data(|d| d.get_temp::<bool>(focus_key).unwrap_or(false));
        if !focused_once {
            edit.request_focus();
            ctx.data_mut(|d| d.insert_temp(focus_key, true));
        }
        if edit.has_focus() {
            // The caption pill wears the accent ring while it
            // holds the keyboard, so the stage's one text
            // field states where typing lands.
            ui.painter().rect_stroke(
                pill,
                CornerRadius::same(tokens::doc::PILL_RADIUS),
                Stroke::new(1.5, rgb(t.accent)),
                egui::StrokeKind::Inside,
            );
        }
        let mut send = edit.has_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter));

        if view_once {
            let on = self.conversation.composer.staged[0].view_once;
            let tog_c = egui::pos2(row_x + pill_w + 26.0, panel.bottom() - 52.0);
            let tog = ui
                .interact(
                    egui::Rect::from_center_size(tog_c, Vec2::splat(40.0)),
                    egui::Id::unique("stage_view_once"),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(crate::i18n::t("attach.view_once"));
            stage_disc_wash(
                ui,
                "view_once",
                egui::Rect::from_center_size(tog_c, Vec2::splat(40.0)),
                &tog,
                t,
                on.then(|| rgb(t.accent)),
            );
            crate::icons::draw(
                ui.painter(),
                crate::icons::Icon::LooksOne,
                tog_c,
                22.0,
                if on { rgb(t.on_accent()) } else { rgb(t.text_secondary) },
                rgb(t.bg_chat),
            );
            if tog.clicked() {
                self.conversation.composer.staged[0].view_once = !on;
            }
        }
        if draw_doc_send_disc(ui, panel, row_x, row_w, len, t) {
            send = true;
        }
        send
    }
}

/// The caption row's send disc, badged with the file count
/// when more than one file is staged: true when clicked.
/// It answers the pointer like the call discs: the fill
/// steps on hover and press springs and the disc dips a
/// touch under a press, over the overlay shadow that
/// grounds it on the stage.
fn draw_doc_send_disc(
    ui: &mut egui::Ui,
    panel: egui::Rect,
    row_x: f32,
    row_w: f32,
    len: usize,
    t: Tokens,
) -> bool {
    let disc_c = egui::pos2(row_x + row_w - 24.0, panel.bottom() - 52.0);
    let disc = egui::Rect::from_center_size(disc_c, Vec2::splat(48.0));
    let send_resp = ui
        .interact(disc, egui::Id::unique("doc_preview_send"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    // The send disc answers the pointer like the call
    // discs: the fill steps on hover and press springs
    // and the disc dips a touch under a press, over the
    // overlay shadow that grounds it on the stage.
    let send_hov = crate::anim::hover_factor(ui, ("doc_stage_send",), send_resp.hovered());
    let send_press =
        crate::anim::press_factor(ui, ("doc_stage_send",), send_resp.is_pointer_button_down_on());
    let send_fill = if send_press > 0.001 {
        core::theme::mix(t.accent, core::theme::pressed_step(t.accent), send_press)
    } else {
        core::theme::mix(t.accent, core::theme::hover_step(t.accent), send_hov)
    };
    let send_r = 24.0 - send_press * 1.5;
    ui.painter().add(
        crate::theme::overlay_shadow(t)
            .as_shape(disc, CornerRadius::same(tokens::doc::PILL_RADIUS)),
    );
    ui.painter().circle_filled(disc_c, send_r, rgb(send_fill));
    if send_resp.has_focus() {
        ui.painter().circle_stroke(disc_c, 27.0, Stroke::new(1.5, rgb(t.accent)));
    }
    crate::icons::draw(
        ui.painter(),
        crate::icons::Icon::Send,
        disc_c,
        22.0,
        egui::Color32::WHITE,
        rgb(send_fill),
    );
    if len > 1 {
        let badge_c = egui::pos2(disc_c.x + 17.0, disc_c.y - 17.0);
        ui.painter().circle_filled(badge_c, 9.0, rgb(t.accent));
        ui.painter().circle_stroke(badge_c, 9.0, Stroke::new(2.0, rgb(t.bg_chat)));
        ui.painter().text(
            badge_c,
            egui::Align2::CENTER_CENTER,
            len.to_string(),
            crate::theme::semibold(tokens::TEXT_MICRO),
            egui::Color32::WHITE,
        );
    }
    send_resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::{doc_size_label, first_staged_item, strip_start_x};
    use crate::state::{StagedKind, StagedMedia};

    fn staged_item(kind: StagedKind, name: &str) -> StagedMedia {
        StagedMedia {
            kind,
            name: name.to_owned(),
            path: std::path::PathBuf::from(name),
            mime: String::new(),
            view_once: false,
            hd: false,
            thumb: None,
        }
    }

    /// The stage opens on the first file a staging call
    /// added, whatever its kind: files staged before the
    /// call do not count, and a call that staged nothing
    /// opens nothing.
    #[test]
    fn first_staged_item_opens_on_the_first_new_file() {
        let staged = vec![
            staged_item(StagedKind::Document, "old.pdf"),
            staged_item(StagedKind::Photo, "a.png"),
            staged_item(StagedKind::Document, "new.pdf"),
        ];
        assert_eq!(first_staged_item(&staged, 1), Some(1));
        assert_eq!(first_staged_item(&staged, 0), Some(0));
        let photos = vec![staged_item(StagedKind::Photo, "a.png")];
        assert_eq!(first_staged_item(&photos, 0), Some(0));
        assert_eq!(first_staged_item(&staged, 3), None);
    }

    /// The preview's size label follows the document
    /// bubble's format: bytes, whole KiB, then one-decimal
    /// MiB.
    #[test]
    fn doc_size_label_states_bytes_kib_and_mib() {
        assert_eq!(doc_size_label(0), "0 B");
        assert_eq!(doc_size_label(512), "512 B");
        assert_eq!(doc_size_label(24 * 1024), "24 KB");
        assert_eq!(doc_size_label(3 * 1024 * 1024 / 2), "1.5 MB");
        assert_eq!(doc_size_label(3 * 1024 * 1024 * 1024 / 2), "1.5 GB");
    }
    /// The strip centres while it fits and carousels once
    /// it outgrows the panel, keeping the selected tile in
    /// view without overshooting either edge.
    #[test]
    fn strip_carousels_when_it_outgrows_the_panel() {
        let panel = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 800.0));
        // Three tiles plus add fit: centred.
        assert_eq!(strip_start_x(panel, 240.0, 27.0), 80.0);
        // Twelve tiles (736 wide) on a 400 panel: the first
        // tile selected pins the strip to the left margin,
        // the last pins it to the right, and a middle
        // selection centres its tile.
        assert_eq!(strip_start_x(panel, 736.0, 27.0), 12.0);
        assert_eq!(strip_start_x(panel, 736.0, 709.0), 400.0 - 12.0 - 736.0);
        let start = strip_start_x(panel, 736.0, 368.0);
        assert_eq!(start + 368.0, 200.0, "selected tile centred");
    }
}

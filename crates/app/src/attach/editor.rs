//! The photo editor (section 25): the full-window stage a
//! staged photo opens into, with crop, aspect presets,
//! rotate, the HD toggle and the pen, text and sticker
//! tools . Split out of `attach.rs` so the attach flow file
//! stays under its module fence ceiling; the staged-file
//! lifecycle it edits into stays in the parent module.

use super::overlay;
use super::{discard_pasted_temp, pasted_dir, pasted_image_path_in};
use crate::state::{self, App, Notice, StagedKind, StagedMedia};
use crate::theme::{rgb, SP_2_5};
use core::theme::Tokens;
use eframe::egui::{self, Align, CornerRadius, Layout, Pos2, Sense, Stroke, Vec2};

/// Whether a staged item offers the photo editor (section
/// 25): a staged photo that is not a GIF. A GIF's animation
/// would be flattened by any edit (the image crate decodes
/// its first frame), so it is never offered; a file that
/// fails to decode is refused at open with an honest notice.
pub(crate) fn staged_photo_editable(item: &StagedMedia) -> bool {
    item.kind == StagedKind::Photo && item.mime != "image/gif"
}

/// Reframes a crop rectangle (normalized over an image of
/// the given pixel size) to the largest centred rectangle of
/// the target pixel aspect. Pure geometry, shared by the
/// aspect presets.
fn reframed_crop(image_w: u32, image_h: u32, aspect: f32) -> [f32; 4] {
    let (w, h) = (image_w as f32, image_h as f32);
    let (mut cw, mut ch) = (w, h);
    if w / h > aspect {
        cw = h * aspect;
    } else {
        ch = w / aspect;
    }
    let x0 = (w - cw) / 2.0 / w;
    let y0 = (h - ch) / 2.0 / h;
    [x0, y0, x0 + cw / w, y0 + ch / h]
}

/// Clamps a crop rectangle into the unit square with a sane
/// minimum size on each axis.
pub(crate) fn clamped_crop(mut crop: [f32; 4]) -> [f32; 4] {
    const MIN: f32 = 0.05;
    crop[0] = crop[0].clamp(0.0, 1.0 - MIN);
    crop[1] = crop[1].clamp(0.0, 1.0 - MIN);
    crop[2] = crop[2].clamp(crop[0] + MIN, 1.0);
    crop[3] = crop[3].clamp(crop[1] + MIN, 1.0);
    crop
}

/// The size the working image paints at on the editor
/// stage: fitted inside the available area keeping its
/// aspect, filling the stage on the binding axis like the
/// native full-window editor. A degenerate texture or
/// stage paints nothing.
fn editor_preview_size(tex: Vec2, avail: Vec2) -> Vec2 {
    if tex.x <= 0.0 || tex.y <= 0.0 || avail.x <= 0.0 || avail.y <= 0.0 {
        return Vec2::ZERO;
    }
    let scale = (avail.x / tex.x).min(avail.y / tex.y);
    tex * scale
}

/// The editor's current restorable state.
fn editor_snapshot(editor: &state::PhotoEditor) -> state::EditorSnapshot {
    state::EditorSnapshot {
        crop: editor.crop,
        aspect: editor.aspect,
        rotations: editor.rotations,
        elements: editor.elements.clone(),
    }
}

/// Whether Apply would change nothing: full-frame crop,
/// no overlay elements and the image back at its original
/// orientation (an aspect preset alone edits no pixels).
/// Applying then keeps the staged file byte for byte
/// instead of re-encoding it as JPEG, which would drop a
/// PNG's alpha and spend a generation of quality on an
/// edit the user never made.
fn editor_is_noop(editor: &state::PhotoEditor) -> bool {
    editor.rotations % 4 == 0
        && editor.elements.is_empty()
        && clamped_crop(editor.crop) == [0.0, 0.0, 1.0, 1.0]
}

/// The deepest the undo history grows. Every snapshot
/// clones the overlay elements (a long pen session carries
/// thousands of points), so an unbounded stack grows for
/// as long as the editor stays open; the oldest edits fall
/// off, the way native editors bound their history.
const EDITOR_UNDO_LIMIT: usize = 50;

/// Records the pre-edit state on the undo stack and
/// invalidates redo: every fresh edit (crop drag, aspect
/// change, rotate) goes through here first.
pub(crate) fn push_editor_undo(editor: &mut state::PhotoEditor) {
    let snapshot = editor_snapshot(editor);
    editor.undo.push(snapshot);
    if editor.undo.len() > EDITOR_UNDO_LIMIT {
        editor.undo.remove(0);
    }
    editor.redo.clear();
}

/// The crop rectangle after a clockwise quarter turn of
/// the image: a point (x, y) lands at (1 - y, x), so the
/// rectangle's corners transpose the same way the overlay
/// elements do. Rotating keeps the user's crop on the same
/// pixels instead of restarting from the full frame.
fn rotated_crop(crop: [f32; 4]) -> [f32; 4] {
    [1.0 - crop[3], crop[0], 1.0 - crop[1], crop[2]]
}

/// Quarter turns clockwise that take an image turned `from`
/// to one turned `to`, both modulo 4.
fn quarter_turns(from: u8, to: u8) -> u8 {
    (to + 4 - from) % 4
}

/// Restores a snapshot: crop and aspect outright, the image
/// by turning it the difference in quarter turns.
fn restore_editor_snapshot(editor: &mut state::PhotoEditor, snapshot: state::EditorSnapshot) {
    for _ in 0..quarter_turns(editor.rotations, snapshot.rotations) {
        editor.image = editor.image.rotate90();
    }
    if editor.rotations != snapshot.rotations {
        editor.texture = None;
    }
    editor.rotations = snapshot.rotations;
    editor.crop = snapshot.crop;
    editor.aspect = snapshot.aspect;
    editor.elements = snapshot.elements;
    editor.selected = None;
}

/// The editor toolbar: close and title left, HD, undo,
/// redo, rotate, cancel and apply right. Returns the
/// actions in the order (cancel, apply, rotate, undo,
/// redo, hd toggle).
fn editor_toolbar(
    ui: &mut egui::Ui,
    t: Tokens,
    can_undo: bool,
    can_redo: bool,
    hd: bool,
) -> (bool, bool, bool, bool, bool, bool) {
    let (mut cancel, mut apply, mut rotate, mut undo, mut redo, mut hd_toggle) =
        (false, false, false, false, false, false);
    // The window can narrow to 320 pt, where close, title
    // and six actions cannot share one row: below the
    // threshold the actions wrap onto their own row under
    // the title instead of clipping off the stage edge.
    let narrow = ui.available_width() < 640.0;
    ui.horizontal_wrapped(|ui| {
        if crate::widgets::icon_button(
            ui,
            t,
            crate::icons::Icon::X,
            26.0,
            &crate::i18n::t("common.close"),
            None,
        )
        .clicked()
        {
            cancel = true;
        }
        crate::widgets::dialog_title(ui, &crate::i18n::t("editor.title"));
        if narrow {
            ui.end_row();
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if crate::widgets::button(
                ui,
                t,
                &crate::i18n::t("editor.apply"),
                crate::widgets::Btn::Primary,
            )
            .clicked()
            {
                apply = true;
            }
            if crate::widgets::button(
                ui,
                t,
                &crate::i18n::t("common.cancel"),
                crate::widgets::Btn::Quiet,
            )
            .clicked()
            {
                cancel = true;
            }
            if crate::widgets::button(
                ui,
                t,
                &crate::i18n::t("editor.rotate"),
                crate::widgets::Btn::Secondary,
            )
            .clicked()
            {
                rotate = true;
            }
            if crate::widgets::button_enabled(
                ui,
                t,
                &crate::i18n::t("editor.redo"),
                crate::widgets::Btn::Quiet,
                can_redo,
            )
            .clicked()
            {
                redo = true;
            }
            if crate::widgets::button_enabled(
                ui,
                t,
                &crate::i18n::t("editor.undo"),
                crate::widgets::Btn::Quiet,
                can_undo,
            )
            .clicked()
            {
                undo = true;
            }
            // The HD toggle: native carries it in
            // the editor's top bar; the chip states the
            // staged photo's quality choice.
            if crate::widgets::chip(ui, &crate::i18n::t("editor.hd"), hd, t)
                .on_hover_text(crate::i18n::t("editor.hd_hint"))
                .clicked()
            {
                hd_toggle = true;
            }
        });
    });
    (cancel, apply, rotate, undo, redo, hd_toggle)
}

/// The aspect presets as chips under the toolbar: picking
/// one records an undo snapshot, then reframes the crop.
fn editor_aspect_row(app: &mut App, ui: &mut egui::Ui, t: Tokens) {
    // Aspect presets as chips under the
    // toolbar.
    ui.horizontal_wrapped(|ui| {
        let aspects = [
            (crate::i18n::t("editor.aspect_free"), state::CropAspect::Free),
            (crate::i18n::t("editor.aspect_original"), state::CropAspect::Original),
            ("1:1".to_owned(), state::CropAspect::Square),
            ("4:3".to_owned(), state::CropAspect::FourThree),
            ("3:4".to_owned(), state::CropAspect::ThreeFour),
            ("16:9".to_owned(), state::CropAspect::SixteenNine),
            ("9:16".to_owned(), state::CropAspect::NineSixteen),
        ];
        let current = app.conversation.photo_editor.as_ref().map(|e| e.aspect).unwrap_or_default();
        for (label, aspect) in aspects {
            if crate::widgets::chip(ui, &label, current == aspect, t).clicked() && current != aspect
            {
                if let Some(editor) = &mut app.conversation.photo_editor {
                    push_editor_undo(editor);
                    editor.aspect = aspect;
                    if let Some(ratio) = aspect
                        .ratio(editor.image.width() as f32 / editor.image.height().max(1) as f32)
                    {
                        editor.crop =
                            reframed_crop(editor.image.width(), editor.image.height(), ratio);
                    }
                }
            }
        }
    });
}

/// The sticker files the sticker tool offers: every local
/// pack's stickers, the same set the composer picker
/// offers, read once when the editor opens.
fn editor_sticker_files() -> Vec<std::path::PathBuf> {
    let root = crate::extras::feature_state_dir().join("stickers");
    let _ = stickers::ensure_default_pack(&root);
    stickers::list_packs(&root)
        .map(|packs| packs.into_iter().flat_map(|pack| pack.stickers).collect())
        .unwrap_or_default()
}

/// Places the text draft at the centre for dragging into
/// place and clears the field, so a second Add (or Enter)
/// never stamps the same words twice. A blank draft places
/// nothing and records no undo snapshot. True when placed.
fn add_text_element(editor: &mut state::PhotoEditor) -> bool {
    let text = editor.text_draft.trim().to_owned();
    if text.is_empty() {
        return false;
    }
    push_editor_undo(editor);
    editor.elements.push(state::OverlayElement::Text {
        text,
        center: [0.5, 0.5],
        color: editor.color,
        size: editor.text_size,
    });
    editor.selected = Some(editor.elements.len() - 1);
    editor.text_draft.clear();
    true
}

impl App {
    /// Opens the photo editor on the staged photo at `index`
    /// (section 25). The decoded image becomes the working
    /// image; nothing about the staged item changes until
    /// Apply.
    pub(crate) fn open_photo_editor(&mut self, index: usize) {
        let Some(item) = self.conversation.composer.staged.get(index) else { return };
        if !staged_photo_editable(item) {
            return;
        }
        let path = item.path.clone();
        let decoded = image::ImageReader::open(&path)
            .map_err(|e| e.to_string())
            .and_then(|r| r.with_guessed_format().map_err(|e| e.to_string()))
            .and_then(|r| r.decode().map_err(|e| e.to_string()));
        match decoded {
            Ok(image) => {
                self.conversation.photo_editor = Some(state::PhotoEditor {
                    staged_index: index,
                    chat_id: self
                        .conversation
                        .composer
                        .staged_chat
                        .unwrap_or(self.chatlist.selected_chat),
                    image,
                    texture: None,
                    crop: [0.0, 0.0, 1.0, 1.0],
                    aspect: state::CropAspect::Free,
                    rotations: 0,
                    undo: Vec::new(),
                    redo: Vec::new(),
                    tool: state::EditorTool::Crop,
                    elements: Vec::new(),
                    selected: None,
                    color: overlay::PALETTE[2],
                    pen_width: 0.012,
                    text_draft: String::new(),
                    text_size: 0.08,
                    sticker_files: editor_sticker_files(),
                    sticker_textures: Vec::new(),
                });
            }
            Err(_) => {
                self.shell.notice =
                    Some(Notice::error("That photo could not be opened for editing.".to_owned()));
            }
        }
    }

    /// Applies the editor's working state to the staged item:
    /// crop in pixel space, encode as JPEG, write into the
    /// pasted scratch dir (so the temp lifecycle disposes of
    /// it like any app-made file), and point the staged item
    /// at the new file. The send reads the staged path, so
    /// the edited bytes are by construction what gets sent.
    fn apply_photo_editor(&mut self, ctx: &egui::Context) {
        let Some(editor) = self.conversation.photo_editor.take() else { return };
        let valid = self.conversation.composer.staged_chat == Some(editor.chat_id)
            && self.conversation.composer.staged.get(editor.staged_index).is_some();
        if !valid {
            self.shell.notice = Some(Notice::error(
                "That photo is no longer staged, so the edit was dropped.".to_owned(),
            ));
            return;
        }
        if editor_is_noop(&editor) {
            return;
        }
        let (w, h) = (editor.image.width(), editor.image.height());
        let crop = clamped_crop(editor.crop);
        let x = (crop[0] * w as f32).round() as u32;
        let y = (crop[1] * h as f32).round() as u32;
        let cw = (((crop[2] - crop[0]) * w as f32).round() as u32).max(1).min(w - x);
        let ch = (((crop[3] - crop[1]) * h as f32).round() as u32).max(1).min(h - y);
        let cropped = editor.image.crop_imm(x, y, cw, ch);
        let cropped = overlay::composite(cropped, [x, y, cw, ch], [w, h], &editor.elements);
        let mut bytes: Vec<u8> = Vec::new();
        let encoded =
            cropped.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Jpeg);
        if encoded.is_err() {
            self.shell.notice =
                Some(Notice::error("The edited photo could not be written.".to_owned()));
            return;
        }
        let dir = pasted_dir();
        if std::fs::create_dir_all(&dir).is_err() {
            self.shell.notice =
                Some(Notice::error("The edited photo could not be written.".to_owned()));
            return;
        }
        let mut path = pasted_image_path_in(&dir);
        path.set_extension("jpg");
        if std::fs::write(&path, &bytes).is_err() {
            self.shell.notice =
                Some(Notice::error("The edited photo could not be written.".to_owned()));
            return;
        }
        let item = &mut self.conversation.composer.staged[editor.staged_index];
        let old_path = std::mem::replace(&mut item.path, path.clone());
        item.mime = "image/jpeg".to_owned();
        item.thumb = crate::media::load_thumb(ctx, &path);
        // The replaced file's life ends here when it was one
        // of ours (a pasted photo or an earlier edit); a picked
        // file on the user's disk is never touched.
        discard_pasted_temp(&old_path);
    }

    /// The photo editor surface (section 25): a
    /// full-window stage like native, not a centred modal
    /// card. Toolbar on top (close, title, HD, undo, redo,
    /// rotate, cancel, apply), the tool row under it, and
    /// the working image filling the rest of the window.
    /// Drawn from the shell's overlay pass; only Esc, the X,
    /// Cancel or Apply closes it, so a stray click never
    /// discards an in-progress edit.
    pub(crate) fn draw_photo_editor(&mut self, ctx: &egui::Context) {
        let t = self.tokens();
        let Some(editor) = &self.conversation.photo_editor else { return };
        let (can_undo, can_redo) = (!editor.undo.is_empty(), !editor.redo.is_empty());
        let hd = self
            .conversation
            .composer
            .staged
            .get(editor.staged_index)
            .map(|item| item.hd)
            .unwrap_or(false);
        let mut actions = EditorActions::default();
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            actions.cancel = true;
        }
        // Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y, the native editor
        // shortcuts; Delete removes the selected element.
        let (undo_key, redo_key, delete_key) = ctx.input(|i| {
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            (
                ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::Z),
                ctrl && (i.modifiers.shift && i.key_pressed(egui::Key::Z)
                    || i.key_pressed(egui::Key::Y)),
                i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
            )
        });
        // While the text draft holds the keyboard, Ctrl+Z
        // and friends belong to the field's own text undo,
        // not the editor's snapshot stack: one press must
        // not undo both a word and a placed element.
        let text_focused = !self.editor_text_not_focused(ctx);
        actions.undo |= undo_key && !text_focused;
        actions.redo |= redo_key && !text_focused;
        actions.delete |= delete_key && self.editor_text_not_focused(ctx);
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::unique("photo_editor"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(egui::Margin::symmetric(16, 12))
                    .show(ui, |ui| {
                        ui.set_width(screen.width() - 32.0);
                        ui.set_height(screen.height() - 24.0);
                        let (c, a, r, u, d, h) = editor_toolbar(ui, t, can_undo, can_redo, hd);
                        actions.cancel |= c;
                        actions.apply |= a;
                        actions.rotate |= r;
                        actions.undo |= u;
                        actions.redo |= d;
                        actions.hd_toggle |= h;
                        ui.add_space(SP_2_5);
                        self.editor_tool_row(ui, t);
                        ui.add_space(SP_2_5);
                        let avail = ui.available_size();
                        self.editor_preview(ui, t, avail);
                    });
            });
        self.apply_editor_actions(ctx, actions);
    }

    /// Whether the text tool's field is not capturing keys,
    /// so Delete can mean delete-element instead of
    /// delete-character.
    fn editor_text_not_focused(&self, ctx: &egui::Context) -> bool {
        ctx.memory(|m| m.focused()) != Some(egui::Id::unique("editor_text_draft"))
    }

    /// Applies one frame's editor actions: rotate (elements
    /// turn with the image), undo, redo, delete, the HD
    /// toggle on the staged item, cancel and apply.
    fn apply_editor_actions(&mut self, ctx: &egui::Context, actions: EditorActions) {
        if actions.hd_toggle {
            if let Some(editor) = &self.conversation.photo_editor {
                if let Some(item) = self.conversation.composer.staged.get_mut(editor.staged_index) {
                    item.hd = !item.hd;
                }
            }
        }
        if let Some(editor) = &mut self.conversation.photo_editor {
            if actions.rotate {
                push_editor_undo(editor);
                if editor_is_noop(&editor) {
            return;
        }
        let (w, h) = (editor.image.width(), editor.image.height());
                overlay::rotate_elements(&mut editor.elements, w, h);
                editor.image = editor.image.rotate90();
                editor.rotations = (editor.rotations + 1) % 4;
                editor.texture = None;
                // The crop turns with the image, on the same
                // pixels the elements stay on, so a framed
                // crop survives a rotate instead of silently
                // widening back to the full frame (which also
                // left a locked aspect preset describing a
                // rectangle that no longer matched it).
                editor.crop = rotated_crop(editor.crop);
            }
            if actions.undo {
                if let Some(snapshot) = editor.undo.pop() {
                    let current = editor_snapshot(editor);
                    editor.redo.push(current);
                    restore_editor_snapshot(editor, snapshot);
                }
            }
            if actions.redo {
                if let Some(snapshot) = editor.redo.pop() {
                    let current = editor_snapshot(editor);
                    editor.undo.push(current);
                    restore_editor_snapshot(editor, snapshot);
                }
            }
            if actions.delete {
                if let Some(index) = editor.selected.take() {
                    if index < editor.elements.len() {
                        push_editor_undo(editor);
                        editor.elements.remove(index);
                    }
                }
            }
        }
        if actions.cancel {
            self.conversation.photo_editor = None;
        } else if actions.apply {
            self.apply_photo_editor(ctx);
        }
    }

    /// The tool row: Crop, Pen, Text and Sticker chips, the
    /// active tool's own controls (aspect presets, colour
    /// palette and sizes, the text field, the sticker
    /// palette), and Delete for a selected element.
    fn editor_tool_row(&mut self, ui: &mut egui::Ui, t: Tokens) {
        let Some(editor) = &mut self.conversation.photo_editor else { return };
        let tool = editor.tool;
        ui.horizontal_wrapped(|ui| {
            let tools = [
                (crate::i18n::t("editor.tool_crop"), state::EditorTool::Crop),
                (crate::i18n::t("editor.tool_pen"), state::EditorTool::Pen),
                (crate::i18n::t("editor.tool_text"), state::EditorTool::Text),
                (crate::i18n::t("editor.tool_sticker"), state::EditorTool::Sticker),
            ];
            for (label, candidate) in tools {
                if crate::widgets::chip(ui, &label, tool == candidate, t).clicked() {
                    editor.tool = candidate;
                }
            }
            if editor.selected.is_some()
                && crate::widgets::button(
                    ui,
                    t,
                    &crate::i18n::t("editor.delete_element"),
                    crate::widgets::Btn::Quiet,
                )
                .clicked()
            {
                if let Some(index) = editor.selected.take() {
                    if index < editor.elements.len() {
                        push_editor_undo(editor);
                        editor.elements.remove(index);
                    }
                }
            }
        });
        ui.add_space(SP_2_5);
        match tool {
            state::EditorTool::Crop => editor_aspect_row(self, ui, t),
            state::EditorTool::Pen => self.editor_pen_row(ui, t),
            state::EditorTool::Text => self.editor_text_row(ui, t),
            state::EditorTool::Sticker => self.editor_sticker_row(ui, t),
        }
    }

    /// The colour palette swatches the pen and text rows
    /// share: the active colour is ringed in the accent.
    fn editor_palette_row(&mut self, ui: &mut egui::Ui, t: Tokens) {
        let Some(editor) = &mut self.conversation.photo_editor else { return };
        // Swatch names in palette order, so a swatch is
        // never identified by color alone.
        const COLOR_KEYS: [&str; 8] = [
            "editor.color_white",
            "editor.color_black",
            "editor.color_red",
            "editor.color_orange",
            "editor.color_yellow",
            "editor.color_green",
            "editor.color_blue",
            "editor.color_purple",
        ];
        for (index, color) in overlay::PALETTE.into_iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
            let label = crate::i18n::t(COLOR_KEYS[index]);
            let selected = editor.color == color;
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, label.clone())
            });
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label);
            ui.painter().circle_filled(
                rect.center(),
                10.0,
                egui::Color32::from_rgb(color[0], color[1], color[2]),
            );
            // A hairline keeps the white swatch visible on
            // a light surface.
            ui.painter().circle_stroke(rect.center(), 10.0, Stroke::new(1.0_f32, rgb(t.border)));
            if selected {
                ui.painter().circle_stroke(rect.center(), 12.0, Stroke::new(2.0, rgb(t.accent)));
            }
            if resp.has_focus() {
                ui.painter().circle_stroke(
                    rect.center(),
                    11.25,
                    Stroke::new(1.5_f32, rgb(t.text_primary)),
                );
            }
            if resp.clicked() {
                editor.color = color;
            }
        }
    }

    /// The pen row: colour palette and three stroke widths.
    fn editor_pen_row(&mut self, ui: &mut egui::Ui, t: Tokens) {
        ui.horizontal_wrapped(|ui| {
            self.editor_palette_row(ui, t);
            let Some(editor) = &mut self.conversation.photo_editor else { return };
            for (label, width) in [("S", 0.006_f32), ("M", 0.012), ("L", 0.024)] {
                let selected = (editor.pen_width - width).abs() < 0.0001;
                if crate::widgets::chip(ui, label, selected, t).clicked() {
                    editor.pen_width = width;
                }
            }
        });
    }

    /// The text row: colour palette, three sizes, the draft
    /// field and Add, which places the text at the centre
    /// for dragging into place.
    fn editor_text_row(&mut self, ui: &mut egui::Ui, t: Tokens) {
        ui.horizontal_wrapped(|ui| {
            self.editor_palette_row(ui, t);
            let Some(editor) = &mut self.conversation.photo_editor else { return };
            for (label, size) in [("S", 0.05_f32), ("M", 0.08), ("L", 0.13)] {
                let selected = (editor.text_size - size).abs() < 0.0001;
                if crate::widgets::chip(ui, label, selected, t).clicked() {
                    editor.text_size = size;
                }
            }
            let edit = ui.add(
                egui::TextEdit::singleline(&mut editor.text_draft)
                    .id(egui::Id::unique("editor_text_draft"))
                    .hint_text(crate::i18n::t("editor.text_hint"))
                    .desired_width(220.0),
            );
            // Enter in the field places the text, the same
            // answer the caption pill gives Enter; the field
            // keeps the keyboard for the next line.
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let add = crate::widgets::button(
                ui,
                t,
                &crate::i18n::t("editor.add_text"),
                crate::widgets::Btn::Secondary,
            )
            .clicked();
            if (add || enter) && add_text_element(editor) && enter {
                edit.request_focus();
            }
        });
    }

    /// The sticker row: the local packs' stickers as
    /// thumbnails; clicking one places it at the centre for
    /// dragging into place.
    fn editor_sticker_row(&mut self, ui: &mut egui::Ui, t: Tokens) {
        let Some(editor) = &mut self.conversation.photo_editor else { return };
        if editor.sticker_files.is_empty() {
            ui.label(crate::i18n::t("editor.no_stickers"));
            return;
        }
        let files = editor.sticker_files.clone();
        // Every local sticker is reachable: the row scrolls
        // sideways instead of silently stopping at the
        // first eighteen files of the first pack.
        egui::ScrollArea::horizontal().max_height(48.0).show(ui, |ui| {
          ui.horizontal(|ui| {
            for path in files.iter() {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        CornerRadius::same(t.radius.micro),
                        rgb(t.bg_panel_alt),
                    );
                }
                if let Some((tex_id, tex_size)) = overlay::sticker_texture(ui, editor, path) {
                    let scale = (40.0 / tex_size.x).min(40.0 / tex_size.y);
                    let thumb = egui::Rect::from_center_size(rect.center(), tex_size * scale);
                    ui.painter().image(
                        tex_id,
                        thumb,
                        egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                }
                if resp.clicked() {
                    push_editor_undo(editor);
                    editor.elements.push(state::OverlayElement::Sticker {
                        path: path.clone(),
                        center: [0.5, 0.5],
                        width: 0.3,
                    });
                    editor.selected = Some(editor.elements.len() - 1);
                }
            }
          });
        });
    }

    /// Seeds the editor with one pen stroke, one text and
    /// one sticker plus HD on, for the screenshot rig: the
    /// state the tools produce, without scripted pointer
    /// drags (pairs with --editor-tools).
    pub(crate) fn seed_editor_tools_for_qa(&mut self) {
        if let Some(item) = self.conversation.composer.staged.first_mut() {
            item.hd = true;
        }
        let Some(editor) = &mut self.conversation.photo_editor else { return };
        editor.tool = state::EditorTool::Pen;
        editor.elements = vec![
            state::OverlayElement::Stroke {
                points: vec![[0.18, 0.72], [0.38, 0.58], [0.58, 0.68], [0.8, 0.5]],
                color: overlay::PALETTE[2],
                width: 0.012,
            },
            state::OverlayElement::Text {
                text: "whatNext".to_owned(),
                center: [0.5, 0.24],
                color: overlay::PALETTE[4],
                size: 0.09,
            },
        ];
        if let Some(path) = editor.sticker_files.first().cloned() {
            editor.elements.push(state::OverlayElement::Sticker {
                path,
                center: [0.82, 0.8],
                width: 0.22,
            });
        }
    }

    /// The editor's preview: the working image fitted into
    /// the stage area left under the toolbar and centred in
    /// it, the overlay elements over it, and the active
    /// tool's interaction (crop rectangle, pen stroke, or
    /// element drag).
    fn editor_preview(&mut self, ui: &mut egui::Ui, t: Tokens, avail: Vec2) {
        let Some(editor) = &mut self.conversation.photo_editor else { return };
        if editor.texture.is_none() {
            let preview = editor.image.thumbnail(1024, 1024);
            let rgba = preview.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            editor.texture = Some(ui.ctx().load_texture(
                "photo_editor_preview",
                color,
                egui::TextureOptions::LINEAR,
            ));
        }
        let Some(tex) = &editor.texture else { return };
        let disp = editor_preview_size(tex.size_vec2(), avail);
        let (stage, _) = ui.allocate_exact_size(avail, Sense::hover());
        let rect = egui::Rect::from_center_size(stage.center(), disp);
        let resp = ui.interact(rect, egui::Id::unique("photo_editor_preview"), Sense::drag());
        ui.painter().image(
            tex.id(),
            rect,
            egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        if editor.tool == state::EditorTool::Crop {
            overlay::paint_crop_overlay(ui, t, rect, editor.crop);
        }
        overlay::paint_elements(ui, rect, editor, rgb(t.accent));
        // The stage cursor names the drag a press would
        // start for the active tool and zone.
        if resp.hovered() || resp.dragged() {
            let point = resp.interact_pointer_pos().or_else(|| resp.hover_pos()).map(|pos| {
                [
                    ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0),
                    ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0),
                ]
            });
            let over_element = point.is_some_and(|point| {
                editor.elements.iter().any(|element| overlay::element_hit(element, point))
            });
            if let Some(cursor) = overlay::editor_cursor(
                editor.tool,
                point,
                editor.crop,
                over_element,
                resp.dragged(),
            ) {
                ui.ctx().set_cursor_icon(cursor);
            }
        }
        match editor.tool {
            state::EditorTool::Crop => overlay::crop_drag(ui, &resp, rect, editor),
            state::EditorTool::Pen => overlay::pen_drag(&resp, rect, editor),
            state::EditorTool::Text | state::EditorTool::Sticker => {
                overlay::element_drag(&resp, rect, editor)
            }
        }
    }
}

/// One frame's editor actions, gathered from the toolbar
/// and the keyboard before any of them is applied.
#[derive(Default)]
struct EditorActions {
    cancel: bool,
    apply: bool,
    rotate: bool,
    undo: bool,
    redo: bool,
    delete: bool,
    hd_toggle: bool,
}

#[cfg(test)]
mod tests {
    use crate::state;
    use super::{
        add_text_element, clamped_crop, editor_is_noop, editor_snapshot, push_editor_undo, EDITOR_UNDO_LIMIT, editor_preview_size, quarter_turns, reframed_crop,
        rotated_crop,
    };

    #[test]
    fn editor_preview_fills_the_stage_on_the_binding_axis() {
        use eframe::egui::Vec2;
        // Landscape photo on a wide stage: height binds.
        let disp = editor_preview_size(Vec2::new(1024.0, 576.0), Vec2::new(1408.0, 760.0));
        assert!((disp.y - 760.0).abs() < 0.01, "height fills the stage: {disp:?}");
        assert!((disp.x / disp.y - 1024.0 / 576.0).abs() < 0.001, "aspect kept: {disp:?}");
        // Portrait photo: height binds, width follows.
        let disp = editor_preview_size(Vec2::new(576.0, 1024.0), Vec2::new(1408.0, 760.0));
        assert!((disp.y - 760.0).abs() < 0.01, "portrait fills height: {disp:?}");
        assert!(disp.x < 1408.0, "portrait stays inside the stage: {disp:?}");
        // A small photo scales up to the stage, like native.
        let disp = editor_preview_size(Vec2::new(320.0, 240.0), Vec2::new(800.0, 800.0));
        assert_eq!(disp, Vec2::new(800.0, 600.0));
        // Degenerate inputs paint nothing.
        assert_eq!(editor_preview_size(Vec2::ZERO, Vec2::new(800.0, 800.0)), Vec2::ZERO);
        assert_eq!(editor_preview_size(Vec2::new(320.0, 240.0), Vec2::ZERO), Vec2::ZERO);
    }

    /// Undo/redo restore turns the image by the clockwise
    /// difference, wrapping past a full turn.
    #[test]
    fn quarter_turns_wrap_clockwise() {
        assert_eq!(quarter_turns(0, 0), 0);
        assert_eq!(quarter_turns(0, 1), 1);
        assert_eq!(quarter_turns(1, 0), 3);
        assert_eq!(quarter_turns(3, 1), 2);
    }

    /// A crop turns with the image: four quarter turns land
    /// back on the original rectangle, and one turn maps a
    /// top-left crop to the top-right of the turned frame.
    #[test]
    fn crop_turns_with_the_image() {
        let crop = [0.1, 0.2, 0.6, 0.9];
        let once = rotated_crop(crop);
        for (got, want) in once.iter().zip([0.1, 0.1, 0.8, 0.6]) {
            assert!((got - want).abs() < 1e-6, "{once:?}");
        }
        let mut turned = crop;
        for _ in 0..4 {
            turned = rotated_crop(turned);
        }
        for (got, want) in turned.iter().zip(crop) {
            assert!((got - want).abs() < 1e-6, "{turned:?} vs {crop:?}");
        }
        assert_eq!(rotated_crop([0.0, 0.0, 1.0, 1.0]), [0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn crop_geometry_reframes_and_clamps() {
        // A 2000x1000 frame squared: full height, centred width.
        let crop = reframed_crop(2000, 1000, 1.0);
        assert_eq!(crop, [0.25, 0.0, 0.75, 1.0]);
        // A portrait frame at 16:9: full width, centred height.
        let crop = reframed_crop(1000, 2000, 16.0 / 9.0);
        assert!((crop[0]).abs() < 1e-6 && (crop[2] - 1.0).abs() < 1e-6);
        assert!((crop[3] - crop[1] - 0.28125).abs() < 1e-4, "{crop:?}");
        // Clamping pulls an out-of-frame rectangle back in.
        let crop = clamped_crop([-0.5, 0.2, 1.4, 0.9]);
        assert_eq!(crop[0], 0.0);
        assert_eq!(crop[2], 1.0);
        // And enforces the minimum size.
        let crop = clamped_crop([0.5, 0.5, 0.51, 0.9]);
        assert!(crop[2] - crop[0] >= 0.05 - 1e-6, "{crop:?}");
    }
    fn bare_editor() -> state::PhotoEditor {
        state::PhotoEditor {
            staged_index: 0,
            chat_id: 0,
            image: image::DynamicImage::new_rgb8(8, 8),
            texture: None,
            crop: [0.0, 0.0, 1.0, 1.0],
            aspect: state::CropAspect::Free,
            rotations: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            tool: state::EditorTool::Crop,
            elements: Vec::new(),
            selected: None,
            color: [255, 0, 0],
            pen_width: 0.012,
            text_draft: String::new(),
            text_size: 0.08,
            sticker_files: Vec::new(),
            sticker_textures: Vec::new(),
        }
    }

    /// Apply with no pixel edit is a no-op (the staged file
    /// is kept as is); any crop, element or net rotation
    /// makes it a real edit.
    #[test]
    fn untouched_editor_applies_as_noop() {
        let mut editor = bare_editor();
        assert!(editor_is_noop(&editor));
        editor.aspect = state::CropAspect::Square;
        assert!(editor_is_noop(&editor), "a preset alone edits no pixels");
        editor.crop = [0.1, 0.0, 1.0, 1.0];
        assert!(!editor_is_noop(&editor), "a crop is an edit");
        editor.crop = [0.0, 0.0, 1.0, 1.0];
        editor.rotations = 1;
        assert!(!editor_is_noop(&editor), "a quarter turn is an edit");
        editor.rotations = 4;
        assert!(editor_is_noop(&editor), "a full turn is back to the original");
        editor.elements.push(state::OverlayElement::Stroke {
            points: vec![[0.5, 0.5]],
            color: [255, 0, 0],
            width: 0.012,
        });
        assert!(!editor_is_noop(&editor), "an element is an edit");
    }
    /// Placing text clears the draft, so Add or Enter again
    /// cannot stamp a duplicate; a blank draft is refused
    /// without an undo snapshot.
    #[test]
    fn placing_text_clears_the_draft() {
        let mut editor = bare_editor();
        editor.text_draft = "  hello  ".to_owned();
        assert!(add_text_element(&mut editor));
        assert_eq!(editor.elements.len(), 1);
        assert!(editor.text_draft.is_empty(), "draft cleared after placing");
        assert_eq!(editor.selected, Some(0));
        assert_eq!(editor.undo.len(), 1, "one snapshot for the placement");
        assert!(!add_text_element(&mut editor), "blank draft places nothing");
        assert_eq!(editor.elements.len(), 1, "no duplicate stamp");
        assert_eq!(editor.undo.len(), 1, "no snapshot for a refused add");
        editor.text_draft = "   ".to_owned();
        assert!(!add_text_element(&mut editor), "whitespace-only is blank");
    }
    /// The undo history is bounded: past the limit the
    /// oldest snapshot falls off, and a fresh edit still
    /// invalidates redo.
    #[test]
    fn undo_history_stays_bounded() {
        let mut editor = bare_editor();
        for turn in 0..EDITOR_UNDO_LIMIT + 10 {
            editor.crop = [turn as f32 / 1000.0, 0.0, 1.0, 1.0];
            push_editor_undo(&mut editor);
        }
        assert_eq!(editor.undo.len(), EDITOR_UNDO_LIMIT);
        let oldest = editor.undo.first().expect("history kept");
        assert!(
            (oldest.crop[0] - 0.010).abs() < 1e-6,
            "the ten oldest snapshots fell off: {:?}",
            oldest.crop
        );
        editor.redo.push(editor_snapshot(&editor));
        push_editor_undo(&mut editor);
        assert!(editor.redo.is_empty(), "a fresh edit invalidates redo");
    }
}


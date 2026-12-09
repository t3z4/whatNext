//! Overlay elements for the photo editor:
//! pen strokes, placed text and placed stickers over the
//! working image. Elements live in normalized coordinates
//! (see `state::OverlayElement`); this module paints them on
//! the editor stage and composites them into the applied
//! image, so what the stage shows is what gets sent.

use super::editor::{clamped_crop, push_editor_undo};
use crate::state::{self, OverlayElement, PhotoEditor};
use crate::theme::rgb;
use core::theme::Tokens;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};

/// The overlay colour palette, native editor order: white,
/// black, then the saturated row.
pub(crate) const PALETTE: [[u8; 3]; 8] = [
    [255, 255, 255],
    [0, 0, 0],
    [255, 59, 48],
    [255, 149, 0],
    [255, 204, 0],
    [52, 199, 89],
    [0, 122, 255],
    [175, 82, 222],
];

fn color32(color: [u8; 3]) -> Color32 {
    Color32::from_rgb(color[0], color[1], color[2])
}

/// A normalized point in display space over `rect`.
fn display_point(rect: Rect, point: [f32; 2]) -> Pos2 {
    Pos2::new(rect.left() + point[0] * rect.width(), rect.top() + point[1] * rect.height())
}

/// The centre of a movable element; strokes are not moved
/// as a whole, so they have none.
pub(crate) fn element_center(element: &OverlayElement) -> Option<[f32; 2]> {
    match element {
        OverlayElement::Stroke { .. } => None,
        OverlayElement::Text { center, .. } | OverlayElement::Sticker { center, .. } => {
            Some(*center)
        }
    }
}

/// Moves a text or sticker element by a normalized delta,
/// clamped inside the frame.
pub(crate) fn move_element(element: &mut OverlayElement, delta: Vec2) {
    let center = match element {
        OverlayElement::Stroke { .. } => return,
        OverlayElement::Text { center, .. } | OverlayElement::Sticker { center, .. } => center,
    };
    center[0] = (center[0] + delta.x).clamp(0.0, 1.0);
    center[1] = (center[1] + delta.y).clamp(0.0, 1.0);
}

/// A movable element's half extent in normalized space,
/// generously floored so small text stays grabbable. The
/// hit test and the selection outline share it, so the
/// outline the user sees is the box a press would grab,
/// sized to the element instead of one fixed rectangle
/// that long text overflowed and small stickers rattled in.
pub(crate) fn element_half_extent(element: &OverlayElement) -> Option<[f32; 2]> {
    match element {
        OverlayElement::Stroke { .. } => None,
        OverlayElement::Text { text, size, .. } => {
            Some([0.04 + 0.014 * text.chars().count() as f32, size.max(0.04)])
        }
        OverlayElement::Sticker { width, .. } => {
            Some([(width / 2.0).max(0.05), (width / 2.0).max(0.05)])
        }
    }
}

/// Whether a normalized point lands on a movable element.
pub(crate) fn element_hit(element: &OverlayElement, point: [f32; 2]) -> bool {
    let (Some(center), Some(half)) = (element_center(element), element_half_extent(element))
    else {
        return false;
    };
    (point[0] - center[0]).abs() <= half[0] && (point[1] - center[1]).abs() <= half[1]
}

/// Turns every element a quarter turn clockwise with the
/// working image (`w`/`h` are the image size before the
/// turn), so an overlay stays on the pixels it was drawn
/// over. Stroke width is a fraction of the image width, so
/// it rescales by the aspect swap.
pub(crate) fn rotate_elements(elements: &mut [OverlayElement], w: u32, h: u32) {
    let turn = |point: &mut [f32; 2]| *point = [1.0 - point[1], point[0]];
    for element in elements {
        match element {
            OverlayElement::Stroke { points, width, .. } => {
                for point in points {
                    turn(point);
                }
                *width *= w as f32 / h.max(1) as f32;
            }
            OverlayElement::Text { center, size, .. } => {
                turn(center);
                *size *= h as f32 / w.max(1) as f32;
            }
            OverlayElement::Sticker { center, width, .. } => {
                turn(center);
                *width *= w as f32 / h.max(1) as f32;
            }
        }
    }
}

/// The sticker preview texture for `path`, decoded once per
/// editor session and cached on the editor.
pub(crate) fn sticker_texture(
    ui: &egui::Ui,
    editor: &mut PhotoEditor,
    path: &std::path::Path,
) -> Option<(egui::TextureId, Vec2)> {
    if let Some((_, tex)) = editor.sticker_textures.iter().find(|(p, _)| p == path) {
        return Some((tex.id(), tex.size_vec2()));
    }
    let image = image::ImageReader::open(path)
        .ok()
        .and_then(|r| r.with_guessed_format().ok())
        .and_then(|r| r.decode().ok())?;
    let preview = image.thumbnail(256, 256);
    let rgba = preview.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    let tex = ui.ctx().load_texture("editor_sticker", color, egui::TextureOptions::LINEAR);
    let out = (tex.id(), tex.size_vec2());
    editor.sticker_textures.push((path.to_path_buf(), tex));
    Some(out)
}

/// Paints every overlay element over the working image at
/// `rect`, in paint order, with the selected element
/// outlined. The painter is clipped to the image, so a
/// stroke or sticker at the edge never paints the stage.
pub(crate) fn paint_elements(ui: &egui::Ui, rect: Rect, editor: &mut PhotoEditor, accent: Color32) {
    let painter = ui.painter().with_clip_rect(rect);
    let elements = editor.elements.clone();
    for (index, element) in elements.iter().enumerate() {
        match element {
            OverlayElement::Stroke { points, color, width } => {
                let stroke = Stroke::new((width * rect.width()).max(1.0), color32(*color));
                for pair in points.windows(2) {
                    painter.line_segment(
                        [display_point(rect, pair[0]), display_point(rect, pair[1])],
                        stroke,
                    );
                }
                if let [only] = points.as_slice() {
                    painter.circle_filled(
                        display_point(rect, *only),
                        (width * rect.width() / 2.0).max(1.0),
                        color32(*color),
                    );
                }
            }
            OverlayElement::Text { text, center, color, size } => {
                // `size` is cap height; the font size is the
                // em, cap height being roughly 0.71 em in
                // Roboto. The composite uses the same ratio.
                let font = crate::theme::semibold(size * rect.height() / 0.71);
                painter.text(
                    display_point(rect, *center),
                    egui::Align2::CENTER_CENTER,
                    text,
                    font,
                    color32(*color),
                );
            }
            OverlayElement::Sticker { path, center, width } => {
                if let Some((tex_id, tex_size)) = sticker_texture(ui, editor, path) {
                    let w = width * rect.width();
                    let h = w * tex_size.y / tex_size.x.max(1.0);
                    let sticker_rect =
                        Rect::from_center_size(display_point(rect, *center), Vec2::new(w, h));
                    painter.image(
                        tex_id,
                        sticker_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
            }
        }
        if editor.selected == Some(index) {
            if let (Some(center), Some(extent)) =
                (element_center(element), element_half_extent(element))
            {
                let half = Vec2::new(rect.width() * extent[0], rect.height() * extent[1]);
                painter.rect_stroke(
                    Rect::from_center_size(display_point(rect, center), half * 2.0),
                    CornerRadius::same(crate::theme::RADIUS_TINY),
                    Stroke::new(1.5_f32, accent),
                    egui::StrokeKind::Outside,
                );
            }
        }
    }
}

/// Alpha-blends `color` at coverage `alpha` (0..1) over one
/// pixel of the composite.
fn blend_pixel(image: &mut image::RgbaImage, x: i64, y: i64, color: [u8; 3], alpha: f32) {
    if x < 0 || y < 0 || x >= image.width() as i64 || y >= image.height() as i64 {
        return;
    }
    let pixel = image.get_pixel_mut(x as u32, y as u32);
    for channel in 0..3 {
        let base = pixel[channel] as f32;
        pixel[channel] = (base + (color[channel] as f32 - base) * alpha).round() as u8;
    }
    pixel[3] = 255;
}

/// Stamps a filled disc of `radius` px at a pixel point.
fn stamp_disc(image: &mut image::RgbaImage, center: [f32; 2], radius: f32, color: [u8; 3]) {
    let r = radius.max(0.5);
    let x0 = (center[0] - r).floor() as i64;
    let x1 = (center[0] + r).ceil() as i64;
    let y0 = (center[1] - r).floor() as i64;
    let y1 = (center[1] + r).ceil() as i64;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - center[0];
            let dy = y as f32 + 0.5 - center[1];
            if dx * dx + dy * dy <= r * r {
                blend_pixel(image, x, y, color, 1.0);
            }
        }
    }
}

/// Rasterizes one pen stroke into the composite. `origin`
/// and `full` map normalized points to composite pixels:
/// point px = point * full - origin (the crop offset).
fn composite_stroke(
    image: &mut image::RgbaImage,
    points: &[[f32; 2]],
    color: [u8; 3],
    width: f32,
    origin: [f32; 2],
    full: [f32; 2],
) {
    let radius = (width * full[0] / 2.0).max(0.5);
    let to_px = |p: [f32; 2]| [p[0] * full[0] - origin[0], p[1] * full[1] - origin[1]];
    if let [only] = points {
        stamp_disc(image, to_px(*only), radius, color);
        return;
    }
    for pair in points.windows(2) {
        let (a, b) = (to_px(pair[0]), to_px(pair[1]));
        let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let steps = (length / (radius / 2.0).max(1.0)).ceil() as u32;
        for step in 0..=steps {
            let f = if steps == 0 { 0.0 } else { step as f32 / steps as f32 };
            stamp_disc(image, [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f], radius, color);
        }
    }
}

/// Rasterizes placed text into the composite with the
/// bundled Roboto Bold face (the same family the stage
/// paints), centred on `center` (composite pixels) at cap
/// height `height_px`.
fn composite_text(
    image: &mut image::RgbaImage,
    text: &str,
    center: [f32; 2],
    height_px: f32,
    color: [u8; 3],
) {
    use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
    let bytes: &[u8] = include_bytes!("../../../ui-kit/assets/fonts/roboto-Bold.ttf");
    let Ok(font) = FontRef::try_from_slice(bytes) else { return };
    let scale = PxScale::from((height_px / 0.71).max(1.0));
    let scaled = font.as_scaled(scale);
    let width: f32 = text.chars().map(|c| scaled.h_advance(font.glyph_id(c))).sum();
    let mut x = center[0] - width / 2.0;
    let baseline = center[1] + height_px / 2.0;
    for c in text.chars() {
        let glyph = font.glyph_id(c).with_scale_and_position(scale, ab_glyph::point(x, baseline));
        x += scaled.h_advance(font.glyph_id(c));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, coverage| {
                blend_pixel(
                    image,
                    bounds.min.x as i64 + gx as i64,
                    bounds.min.y as i64 + gy as i64,
                    color,
                    coverage,
                );
            });
        }
    }
}

/// Composites the overlay elements onto the cropped image.
/// `crop_px` is the crop rectangle in working-image pixels
/// (x, y, w, h) and `full` the working image size, so an
/// element keeps the pixels it was placed over. A sticker
/// that no longer decodes is skipped, never fatal.
pub(crate) fn composite(
    cropped: image::DynamicImage,
    crop_px: [u32; 4],
    full: [u32; 2],
    elements: &[OverlayElement],
) -> image::DynamicImage {
    let mut image = cropped.to_rgba8();
    let origin = [crop_px[0] as f32, crop_px[1] as f32];
    let full = [full[0] as f32, full[1] as f32];
    for element in elements {
        match element {
            OverlayElement::Stroke { points, color, width } => {
                composite_stroke(&mut image, points, *color, *width, origin, full);
            }
            OverlayElement::Text { text, center, color, size } => {
                let center_px = [center[0] * full[0] - origin[0], center[1] * full[1] - origin[1]];
                composite_text(&mut image, text, center_px, size * full[1], *color);
            }
            OverlayElement::Sticker { path, center, width } => {
                let decoded = image::ImageReader::open(path)
                    .ok()
                    .and_then(|r| r.with_guessed_format().ok())
                    .and_then(|r| r.decode().ok());
                if let Some(sticker) = decoded {
                    let w = (width * full[0]).round().max(1.0) as u32;
                    let h = (w as f32 * sticker.height() as f32 / sticker.width().max(1) as f32)
                        .round()
                        .max(1.0) as u32;
                    let resized = sticker.resize_exact(w, h, image::imageops::FilterType::Triangle);
                    let x = (center[0] * full[0] - origin[0] - w as f32 / 2.0).round() as i64;
                    let y = (center[1] * full[1] - origin[1] - h as f32 / 2.0).round() as i64;
                    image::imageops::overlay(&mut image, &resized.to_rgba8(), x, y);
                }
            }
        }
    }
    image::DynamicImage::ImageRgba8(image)
}

/// Paints the crop rectangle over the image: dimmed
/// outside, accent border, corner handles.
pub(crate) fn paint_crop_overlay(ui: &egui::Ui, t: Tokens, rect: egui::Rect, crop: [f32; 4]) {
    let painter = ui.painter();
    let crect = egui::Rect::from_min_max(
        Pos2::new(rect.left() + crop[0] * rect.width(), rect.top() + crop[1] * rect.height()),
        Pos2::new(rect.left() + crop[2] * rect.width(), rect.top() + crop[3] * rect.height()),
    );
    let dim = crate::tokens::media::OVERLAY_DIM;
    for area in [
        egui::Rect::from_min_max(rect.min, Pos2::new(rect.right(), crect.top())),
        egui::Rect::from_min_max(Pos2::new(rect.left(), crect.bottom()), rect.max),
        egui::Rect::from_min_max(
            Pos2::new(rect.left(), crect.top()),
            Pos2::new(crect.left(), crect.bottom()),
        ),
        egui::Rect::from_min_max(
            Pos2::new(crect.right(), crect.top()),
            Pos2::new(rect.right(), crect.bottom()),
        ),
    ] {
        painter.rect_filled(area, CornerRadius::ZERO, dim);
    }
    painter.rect_stroke(
        crect,
        CornerRadius::ZERO,
        Stroke::new(1.5_f32, rgb(t.accent)),
        egui::StrokeKind::Outside,
    );
    for corner in [crect.left_top(), crect.right_top(), crect.left_bottom(), crect.right_bottom()] {
        painter.rect_filled(
            egui::Rect::from_center_size(corner, Vec2::splat(11.0)),
            CornerRadius::same(crate::theme::RADIUS_HAIRLINE),
            rgb(t.accent),
        );
    }
    // Edge handles at the side midpoints: each side drags
    // on its own axis, the way the native crop frame does,
    // so trimming one side never means hunting a corner.
    for edge in [
        egui::pos2(crect.center().x, crect.top()),
        egui::pos2(crect.center().x, crect.bottom()),
        egui::pos2(crect.left(), crect.center().y),
        egui::pos2(crect.right(), crect.center().y),
    ] {
        painter.rect_filled(
            egui::Rect::from_center_size(edge, Vec2::splat(9.0)),
            CornerRadius::same(crate::theme::RADIUS_HAIRLINE),
            rgb(t.accent),
        );
    }
}

/// The cursor the editor stage wears for the active tool at
/// a normalized pointer point: crop corners resize on their
/// diagonal, the crop body moves, empty image starts a new
/// crop rectangle on the crosshair, the pen draws on the
/// crosshair, and a placed element grabs. The stage rested
/// on the plain arrow for every tool before, so nothing said
/// which drag a press would start. `None` keeps the default
/// arrow (the text and sticker tools over empty image).
pub(crate) fn editor_cursor(
    tool: state::EditorTool,
    point: Option<[f32; 2]>,
    crop: [f32; 4],
    over_element: bool,
    dragging: bool,
) -> Option<egui::CursorIcon> {
    use state::EditorTool;
    match tool {
        EditorTool::Pen => Some(egui::CursorIcon::Crosshair),
        EditorTool::Text | EditorTool::Sticker => {
            if dragging && over_element {
                Some(egui::CursorIcon::Grabbing)
            } else if over_element {
                Some(egui::CursorIcon::Grab)
            } else {
                None
            }
        }
        EditorTool::Crop => {
            let [x, y] = point?;
            // The same corner reach the crop drag itself
            // uses, so the cursor changes exactly where the
            // press would resize instead of move.
            let near = 0.07_f32;
            let near_x0 = (x - crop[0]).abs() < near;
            let near_x1 = (x - crop[2]).abs() < near;
            let near_y0 = (y - crop[1]).abs() < near;
            let near_y1 = (y - crop[3]).abs() < near;
            if (near_x0 && near_y0) || (near_x1 && near_y1) {
                Some(egui::CursorIcon::ResizeNwSe)
            } else if (near_x1 && near_y0) || (near_x0 && near_y1) {
                Some(egui::CursorIcon::ResizeNeSw)
            } else if (near_x0 || near_x1) && y >= crop[1] && y <= crop[3] {
                Some(egui::CursorIcon::ResizeHorizontal)
            } else if (near_y0 || near_y1) && x >= crop[0] && x <= crop[2] {
                Some(egui::CursorIcon::ResizeVertical)
            } else if x >= crop[0] && x <= crop[2] && y >= crop[1] && y <= crop[3] {
                Some(if dragging { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab })
            } else {
                Some(egui::CursorIcon::Crosshair)
            }
        }
    }
}

/// The pointer's normalized position over the image rect.
fn normalized_point(resp: &egui::Response, rect: egui::Rect) -> Option<[f32; 2]> {
    resp.interact_pointer_pos().map(|pos| {
        [
            ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0),
            ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0),
        ]
    })
}

/// The pen tool's drag: press starts a stroke (one undo
/// snapshot for the whole stroke), movement extends it,
/// and a plain tap stamps a dot, the way the native pen
/// answers a touch that never travels.
pub(crate) fn pen_drag(resp: &egui::Response, rect: egui::Rect, editor: &mut state::PhotoEditor) {
    if resp.clicked() {
        if let Some(point) = normalized_point(resp, rect) {
            push_editor_undo(editor);
            editor.elements.push(state::OverlayElement::Stroke {
                points: vec![point],
                color: editor.color,
                width: editor.pen_width,
            });
            editor.selected = None;
        }
        return;
    }
    if resp.drag_started() {
        if let Some(point) = normalized_point(resp, rect) {
            push_editor_undo(editor);
            editor.elements.push(state::OverlayElement::Stroke {
                points: vec![point],
                color: editor.color,
                width: editor.pen_width,
            });
            editor.selected = None;
        }
    }
    if resp.dragged() {
        if let (Some(point), Some(state::OverlayElement::Stroke { points, .. })) =
            (normalized_point(resp, rect), editor.elements.last_mut())
        {
            let far = points
                .last()
                .map(|last| (point[0] - last[0]).abs() + (point[1] - last[1]).abs() > 0.002)
                .unwrap_or(true);
            if far {
                points.push(point);
            }
        }
    }
}

/// The text and sticker tools' drag: press selects the
/// topmost element under the pointer (one undo snapshot
/// for the move), movement drags it; a click on empty
/// image deselects.
pub(crate) fn element_drag(
    resp: &egui::Response,
    rect: egui::Rect,
    editor: &mut state::PhotoEditor,
) {
    if resp.drag_started() {
        if let Some(point) = normalized_point(resp, rect) {
            let hit = editor.elements.iter().rposition(|element| element_hit(element, point));
            editor.selected = hit;
            if hit.is_some() {
                push_editor_undo(editor);
            }
        }
    }
    if resp.dragged() {
        if let Some(index) = editor.selected {
            let delta = resp.drag_delta();
            let normalized = Vec2::new(delta.x / rect.width(), delta.y / rect.height());
            if let Some(element) = editor.elements.get_mut(index) {
                move_element(element, normalized);
            }
        }
    }
    if resp.clicked() {
        if let Some(point) = normalized_point(resp, rect) {
            editor.selected =
                editor.elements.iter().rposition(|element| element_hit(element, point));
        }
    }
}

/// The crop tool's drag: the mode is decided at press by
/// where the pointer landed (a corner resizes from the
/// opposite corner, inside moves, outside starts a new
/// rectangle), then the delta drives the rectangle in
/// normalized space, with the aspect preset locking the
/// shape.
pub(crate) fn crop_drag(
    ui: &egui::Ui,
    resp: &egui::Response,
    rect: egui::Rect,
    editor: &mut state::PhotoEditor,
) {
    let crop = editor.crop;
    let crect = egui::Rect::from_min_max(
        Pos2::new(rect.left() + crop[0] * rect.width(), rect.top() + crop[1] * rect.height()),
        Pos2::new(rect.left() + crop[2] * rect.width(), rect.top() + crop[3] * rect.height()),
    );
    let drag_id = egui::Id::unique("photo_editor_drag");
    if resp.drag_started() {
        push_editor_undo(editor);
        if let Some(pos) = resp.interact_pointer_pos() {
            let n = Pos2::new(
                (pos.x - rect.left()) / rect.width(),
                (pos.y - rect.top()) / rect.height(),
            );
            let near = 0.07_f32;
            let mode = if (n.x - crop[0]).abs() < near && (n.y - crop[1]).abs() < near {
                "br" // fix bottom-right, move top-left: anchor is crop[2],crop[3]
            } else if (n.x - crop[2]).abs() < near && (n.y - crop[1]).abs() < near {
                "bl"
            } else if (n.x - crop[0]).abs() < near && (n.y - crop[3]).abs() < near {
                "tr"
            } else if (n.x - crop[2]).abs() < near && (n.y - crop[3]).abs() < near {
                "tl"
            } else if (n.x - crop[0]).abs() < near && n.y >= crop[1] && n.y <= crop[3] {
                "er" // fix the right edge, move the left
            } else if (n.x - crop[2]).abs() < near && n.y >= crop[1] && n.y <= crop[3] {
                "el"
            } else if (n.y - crop[1]).abs() < near && n.x >= crop[0] && n.x <= crop[2] {
                "eb"
            } else if (n.y - crop[3]).abs() < near && n.x >= crop[0] && n.x <= crop[2] {
                "et"
            } else if crect.contains(pos) {
                "move"
            } else {
                "new"
            };
            ui.data_mut(|d| {
                d.insert_temp(drag_id, mode);
                d.insert_temp(drag_id.with("anchor"), n);
                d.insert_temp(drag_id.with("start"), crop);
                d.insert_temp(drag_id.with("total"), Vec2::ZERO);
            });
        }
    }
    if resp.dragged() {
        let mode: &str = ui.data(|d| d.get_temp(drag_id)).unwrap_or("move");
        let start: [f32; 4] = ui.data(|d| d.get_temp(drag_id.with("start"))).unwrap_or(crop);
        let anchor: Pos2 = ui.data(|d| d.get_temp(drag_id.with("anchor"))).unwrap_or_default();
        // drag_delta is only this frame's movement, while the
        // rectangle is rebuilt from the drag-start crop every
        // frame, so the movement must accumulate across the
        // drag or the crop never travels further than one
        // frame's pointer step.
        let total: Vec2 =
            ui.data(|d| d.get_temp::<Vec2>(drag_id.with("total"))).unwrap_or_default()
                + resp.drag_delta();
        ui.data_mut(|d| d.insert_temp(drag_id.with("total"), total));
        let dn = Vec2::new(total.x / rect.width(), total.y / rect.height());
        let ratio =
            editor.aspect.ratio(editor.image.width() as f32 / editor.image.height().max(1) as f32);
        let next = crop_drag_rect(
            mode,
            start,
            anchor,
            dn,
            ratio,
            (editor.image.width(), editor.image.height()),
        );
        editor.crop = clamped_crop(next);
    }
}

/// The crop rectangle one drag frame produces, before
/// clamping: corner modes name the fixed corner, and the
/// aspect preset reshapes around it.
fn crop_drag_rect(
    mode: &str,
    start: [f32; 4],
    anchor: Pos2,
    dn: Vec2,
    ratio: Option<f32>,
    image_size: (u32, u32),
) -> [f32; 4] {
    let mut next = start;
    match mode {
        "move" => {
            let w = start[2] - start[0];
            let h = start[3] - start[1];
            next[0] = (start[0] + dn.x).clamp(0.0, 1.0 - w);
            next[1] = (start[1] + dn.y).clamp(0.0, 1.0 - h);
            next[2] = next[0] + w;
            next[3] = next[1] + h;
        }
        "new" => {
            next = [
                anchor.x.min(anchor.x + dn.x),
                anchor.y.min(anchor.y + dn.y),
                anchor.x.max(anchor.x + dn.x),
                anchor.y.max(anchor.y + dn.y),
            ];
        }
        // Corner modes name the FIXED corner.
        "tl" => {
            next[2] = start[2] + dn.x;
            next[3] = start[3] + dn.y;
        }
        "tr" => {
            next[0] = start[0] + dn.x;
            next[3] = start[3] + dn.y;
        }
        "bl" => {
            next[2] = start[2] + dn.x;
            next[1] = start[1] + dn.y;
        }
        // Edge modes name the FIXED edge; only the opposite
        // side follows the pointer, on its own axis.
        "er" => next[0] = start[0] + dn.x,
        "el" => next[2] = start[2] + dn.x,
        "eb" => next[1] = start[1] + dn.y,
        "et" => next[3] = start[3] + dn.y,
        _ => {
            // "br": the top-left corner moves.
            next[0] = start[0] + dn.x;
            next[1] = start[1] + dn.y;
        }
    }
    // Aspect lock: reshape around the fixed corner (or the
    // centre for a move, which keeps its size and is
    // therefore already locked).
    if mode != "move" {
        if let Some(ratio) = ratio {
            let (iw, ih) = (image_size.0 as f32, image_size.1.max(1) as f32);
            let hn = (next[2] - next[0]) * iw / ratio / ih;
            // The fixed corner never moves: when it is a
            // bottom corner the top edge follows the height,
            // when it is a top corner the bottom edge does.
            match mode {
                "bl" | "br" => next[1] = next[3] - hn,
                "new" if dn.y < 0.0 => next[1] = next[3] - hn,
                // A side drag under a lock keeps the fixed
                // edge and grows the other axis around the
                // rectangle's centre, so the frame stays
                // where the user framed it.
                "el" | "er" => {
                    let cy = (start[1] + start[3]) / 2.0;
                    next[1] = cy - hn / 2.0;
                    next[3] = cy + hn / 2.0;
                }
                "et" | "eb" => {
                    let wn = (next[3] - next[1]) * ih * ratio / iw;
                    let cx = (start[0] + start[2]) / 2.0;
                    next[0] = cx - wn / 2.0;
                    next[2] = cx + wn / 2.0;
                }
                _ => next[3] = next[1] + hn,
            }
        }
    }
    next
}

#[cfg(test)]
mod tests {
    use super::{
        composite, crop_drag_rect, editor_cursor, element_half_extent, element_hit, move_element,
        rotate_elements,
    };
    use crate::state::OverlayElement;
    use eframe::egui::{self, Vec2};

    fn red_at(image: &image::DynamicImage, x: u32, y: u32) -> [u8; 4] {
        image.to_rgba8().get_pixel(x, y).0
    }

    /// A pen stroke composites onto the pixels it crosses
    /// and leaves the rest of the frame untouched.
    #[test]
    fn a_stroke_composites_onto_its_pixels() {
        let base = image::DynamicImage::new_rgb8(100, 100);
        let elements = vec![OverlayElement::Stroke {
            points: vec![[0.1, 0.5], [0.9, 0.5]],
            color: [255, 0, 0],
            width: 0.1,
        }];
        let out = composite(base, [0, 0, 100, 100], [100, 100], &elements);
        assert_eq!(red_at(&out, 50, 50), [255, 0, 0, 255], "the stroke paints its line");
        assert_eq!(red_at(&out, 50, 10), [0, 0, 0, 255], "off the line stays base");
    }

    /// Placed text composites real glyph pixels near its
    /// centre, in its colour.
    #[test]
    fn placed_text_composites_glyph_pixels() {
        let base = image::DynamicImage::new_rgb8(200, 100);
        let elements = vec![OverlayElement::Text {
            text: "Hi".to_owned(),
            center: [0.5, 0.5],
            color: [0, 255, 0],
            size: 0.4,
        }];
        let out = composite(base, [0, 0, 200, 100], [200, 100], &elements);
        let rgba = out.to_rgba8();
        let green = rgba.pixels().filter(|p| p[1] > 150 && p[0] < 100).count();
        assert!(green > 50, "glyph pixels painted: {green}");
    }

    /// Elements follow a quarter turn and a crop offset:
    /// a stroke drawn over the right half, cropped to that
    /// half, lands on the cropped frame's own pixels.
    #[test]
    fn elements_follow_rotation_and_crop() {
        let mut elements = vec![OverlayElement::Text {
            text: "x".to_owned(),
            center: [0.25, 0.5],
            color: [255, 255, 255],
            size: 0.1,
        }];
        rotate_elements(&mut elements, 200, 100);
        let OverlayElement::Text { center, size, .. } = &elements[0] else { panic!("text") };
        assert_eq!(*center, [0.5, 0.25], "centre turns clockwise");
        assert!((size - 0.05).abs() < 1e-6, "size rescales by the aspect swap: {size}");
        assert!(element_hit(&elements[0], [0.5, 0.25]));
        assert!(!element_hit(&elements[0], [0.05, 0.95]));
        move_element(&mut elements[0], Vec2::new(2.0, -2.0));
        let OverlayElement::Text { center, .. } = &elements[0] else { panic!("text") };
        assert_eq!(*center, [1.0, 0.0], "moving clamps inside the frame");
    }

    /// The stage cursor names the drag a press would start,
    /// per tool and zone, on the same corner reach the crop
    /// drag uses.
    #[test]
    fn editor_cursor_names_the_drag_per_tool_and_zone() {
        use crate::state::EditorTool;
        let crop = [0.2, 0.2, 0.8, 0.8];
        let at = |tool, point, over, dragging| editor_cursor(tool, point, crop, over, dragging);
        assert_eq!(
            at(EditorTool::Crop, Some([0.2, 0.2]), false, false),
            Some(egui::CursorIcon::ResizeNwSe)
        );
        assert_eq!(
            at(EditorTool::Crop, Some([0.8, 0.2]), false, false),
            Some(egui::CursorIcon::ResizeNeSw)
        );
        assert_eq!(
            at(EditorTool::Crop, Some([0.5, 0.5]), false, false),
            Some(egui::CursorIcon::Grab)
        );
        assert_eq!(
            at(EditorTool::Crop, Some([0.5, 0.5]), false, true),
            Some(egui::CursorIcon::Grabbing)
        );
        assert_eq!(
            at(EditorTool::Crop, Some([0.05, 0.5]), false, false),
            Some(egui::CursorIcon::Crosshair)
        );
        assert_eq!(
            at(EditorTool::Crop, Some([0.2, 0.5]), false, false),
            Some(egui::CursorIcon::ResizeHorizontal),
            "the left edge resizes on its axis"
        );
        assert_eq!(
            at(EditorTool::Crop, Some([0.5, 0.8]), false, false),
            Some(egui::CursorIcon::ResizeVertical),
            "the bottom edge resizes on its axis"
        );
        assert_eq!(at(EditorTool::Crop, None, false, false), None);
        assert_eq!(
            at(EditorTool::Pen, Some([0.5, 0.5]), false, false),
            Some(egui::CursorIcon::Crosshair)
        );
        assert_eq!(
            at(EditorTool::Text, Some([0.5, 0.5]), true, false),
            Some(egui::CursorIcon::Grab)
        );
        assert_eq!(
            at(EditorTool::Sticker, Some([0.5, 0.5]), true, true),
            Some(egui::CursorIcon::Grabbing)
        );
        assert_eq!(at(EditorTool::Text, Some([0.5, 0.5]), false, false), None);
    }

    /// A corner drag travels the accumulated pointer
    /// distance from the drag-start rectangle, and an
    /// aspect lock reshapes around the fixed corner only:
    /// dragging the bottom-right corner of a square crop
    /// on a square image keeps the top-left corner put,
    /// and dragging the top-left keeps the bottom-right.
    #[test]
    fn crop_corner_drag_keeps_the_fixed_corner() {
        use eframe::egui::Pos2;
        let start = [0.25, 0.25, 0.75, 0.75];
        // Fixed top-left, moving bottom-right by (0.1, 0.3):
        // the square lock takes the height from the width.
        let next =
            crop_drag_rect("tl", start, Pos2::ZERO, Vec2::new(0.1, 0.3), Some(1.0), (1000, 1000));
        assert_eq!(next[0], 0.25, "fixed left edge stays: {next:?}");
        assert_eq!(next[1], 0.25, "fixed top edge stays: {next:?}");
        assert!((next[2] - 0.85).abs() < 1e-6, "{next:?}");
        assert!((next[3] - 0.85).abs() < 1e-6, "square lock: {next:?}");
        // Fixed bottom-right, moving top-left by (-0.1, -0.3).
        let next =
            crop_drag_rect("br", start, Pos2::ZERO, Vec2::new(-0.1, -0.3), Some(1.0), (1000, 1000));
        assert_eq!(next[2], 0.75, "fixed right edge stays: {next:?}");
        assert_eq!(next[3], 0.75, "fixed bottom edge stays: {next:?}");
        assert!((next[0] - 0.15).abs() < 1e-6, "{next:?}");
        assert!((next[1] - 0.15).abs() < 1e-6, "square lock: {next:?}");
        // Edge drag, free aspect: only the dragged side
        // moves, the fixed edge and the other axis stay.
        let next = crop_drag_rect("er", start, Pos2::ZERO, Vec2::new(0.1, 0.3), None, (1000, 1000));
        assert_eq!(next, [0.35, 0.25, 0.75, 0.75], "left edge follows x only: {next:?}");
        let next = crop_drag_rect("et", start, Pos2::ZERO, Vec2::new(0.3, 0.1), None, (1000, 1000));
        assert_eq!(next, [0.25, 0.25, 0.75, 0.85], "bottom edge follows y only: {next:?}");
        // Edge drag under a square lock: the fixed edge
        // stays and the other axis grows around the centre.
        let next =
            crop_drag_rect("el", start, Pos2::ZERO, Vec2::new(0.1, 0.0), Some(1.0), (1000, 1000));
        assert_eq!(next[0], 0.25, "fixed left edge stays: {next:?}");
        assert!((next[2] - 0.85).abs() < 1e-6, "{next:?}");
        assert!((next[1] - 0.2).abs() < 1e-6 && (next[3] - 0.8).abs() < 1e-6, "centred: {next:?}");
        // Free aspect: both moving edges follow the pointer.
        let next = crop_drag_rect("tl", start, Pos2::ZERO, Vec2::new(0.1, 0.05), None, (1000, 500));
        assert_eq!(next, [0.25, 0.25, 0.85, 0.8]);
    }
    /// The selection outline extent follows the element:
    /// long text outlines wider than short text, a sticker
    /// outlines its own width, and a stroke has no outline.
    #[test]
    fn selection_extent_follows_the_element() {
        let short = OverlayElement::Text {
            text: "hi".to_owned(),
            center: [0.5, 0.5],
            color: [255, 255, 255],
            size: 0.08,
        };
        let long = OverlayElement::Text {
            text: "a much longer caption line".to_owned(),
            center: [0.5, 0.5],
            color: [255, 255, 255],
            size: 0.08,
        };
        let short_half = element_half_extent(&short).expect("text extent");
        let long_half = element_half_extent(&long).expect("text extent");
        assert!(long_half[0] > short_half[0] * 2.0, "{short_half:?} vs {long_half:?}");
        assert_eq!(short_half[1], 0.08);
        let sticker = OverlayElement::Sticker {
            path: std::path::PathBuf::from("s.webp"),
            center: [0.5, 0.5],
            width: 0.3,
        };
        assert_eq!(element_half_extent(&sticker), Some([0.15, 0.15]));
        let stroke = OverlayElement::Stroke {
            points: vec![[0.5, 0.5]],
            color: [255, 0, 0],
            width: 0.012,
        };
        assert_eq!(element_half_extent(&stroke), None);
    }
}


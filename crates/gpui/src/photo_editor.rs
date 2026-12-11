//! The photo editor: the full-window stage a staged photo
//! opens into, with crop, aspect presets, rotate, the HD
//! toggle and the pen, text and sticker tools, ported from
//! the egui editor (`crates/app/src/attach/editor.rs` plus
//! `attach/overlay.rs`, section 25) with its geometry,
//! wording and file lifecycle intact. A GIF is never
//! offered the editor: any edit would flatten its
//! animation to the first frame. Only Escape, the close
//! control, Cancel or Apply closes the stage, so a stray
//! click never discards an in-progress edit.
//!
//! Discipline, following `media`: the caller entity owns
//! the [`PhotoEditor`] session and the staged file behind
//! it; [`render`] builds a fresh element tree from that
//! state each frame and reports one [`EditorAction`] per
//! tap or stage gesture through a plain function pointer.
//! The stage geometry is a pure function of the window
//! size and the fixed chrome heights, so the paint and
//! the pointer conversion read the same rectangle.
//!
//! The pasted-image temp lifecycle the editor's Apply
//! writes into also lives here, ported from the egui
//! attach flow: pastes and edits land as uniquely named
//! files in the data dir's `pasted` folder, are deleted
//! when their staged item leaves, and a startup sweep
//! removes what an earlier session left behind.

use std::path::{Path, PathBuf};

use gpui::{
    canvas, div, img, point, prelude::*, px, AnyElement, Context, CursorStyle, Div, FontWeight,
    ImageSource, MouseButton, ObjectFit, PathBuilder, Role, ScrollHandle, Stateful,
};

use crate::a11y;

use crate::i18n::{self, Locale};
use crate::icons::{self, Icon};
use crate::model::ChatId;
use crate::theme::{Color, Theme};

/// The overlay colour palette, native editor order: white,
/// black, then the saturated row.
pub const PALETTE: [[u8; 3]; 8] = [
    [255, 255, 255],
    [0, 0, 0],
    [255, 59, 48],
    [255, 149, 0],
    [255, 204, 0],
    [52, 199, 89],
    [0, 122, 255],
    [175, 82, 222],
];

/// Swatch names in palette order, so a swatch is never
/// identified by color alone.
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

/// The crop dim outside the frame, the egui overlay token
/// (`OVERLAY_DIM`, black at 110 alpha).
const OVERLAY_DIM: Color = Color::with_alpha(0x00_0000, 110);

/// The native standard-quality cap: the long side a photo
/// sent without HD is downscaled to (measured native
/// behaviour; HD preserves the original).
pub const STANDARD_PHOTO_MAX_SIDE: u32 = 1600;

/// The deepest the undo history grows. Every snapshot
/// clones the overlay elements (a long pen session carries
/// thousands of points), so an unbounded stack grows for
/// as long as the editor stays open; the oldest edits fall
/// off, the way native editors bound their history.
const EDITOR_UNDO_LIMIT: usize = 50;

/// The editor's aspect presets. `Free` leaves the crop
/// rectangle's corners independent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CropAspect {
    /// No constraint.
    #[default]
    Free,
    /// The frame's own aspect.
    Original,
    /// 1:1.
    Square,
    /// 4:3 landscape.
    FourThree,
    /// 3:4 portrait.
    ThreeFour,
    /// 16:9 landscape.
    SixteenNine,
    /// 9:16 portrait.
    NineSixteen,
}

impl CropAspect {
    /// The preset's width-over-height ratio, or `None` for
    /// Free. Original resolves against the working image.
    #[must_use]
    pub fn ratio(self, image_aspect: f32) -> Option<f32> {
        match self {
            Self::Free => None,
            Self::Original => Some(image_aspect),
            Self::Square => Some(1.0),
            Self::FourThree => Some(4.0 / 3.0),
            Self::ThreeFour => Some(3.0 / 4.0),
            Self::SixteenNine => Some(16.0 / 9.0),
            Self::NineSixteen => Some(9.0 / 16.0),
        }
    }
}

/// The editor's tools, in native toolbar order after crop:
/// pen, text, sticker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorTool {
    /// Crop rectangle and aspect presets.
    #[default]
    Crop,
    /// Freehand pen strokes.
    Pen,
    /// Placed text.
    Text,
    /// Placed stickers from the local packs.
    Sticker,
}

/// One overlay element over the working image. Coordinates
/// are normalized over the working image (0..1 on each
/// axis), so a rotation or crop transform is arithmetic,
/// never a re-decode.
#[derive(Debug, Clone, PartialEq)]
pub enum OverlayElement {
    /// A freehand pen stroke: polyline points, colour, and
    /// width as a fraction of the image width.
    Stroke {
        /// Polyline points, normalized.
        points: Vec<[f32; 2]>,
        /// Stroke colour, RGB.
        color: [u8; 3],
        /// Width as a fraction of the image width.
        width: f32,
    },
    /// Placed text: centre, colour, and cap height as a
    /// fraction of the image height.
    Text {
        /// The placed words.
        text: String,
        /// Centre, normalized.
        center: [f32; 2],
        /// Text colour, RGB.
        color: [u8; 3],
        /// Cap height as a fraction of the image height.
        size: f32,
    },
    /// A placed sticker image: its file, centre, and width
    /// as a fraction of the image width.
    Sticker {
        /// The sticker file.
        path: PathBuf,
        /// Centre, normalized.
        center: [f32; 2],
        /// Width as a fraction of the image width.
        width: f32,
        /// Height over width of the sticker image, so the
        /// preview paints the same rectangle the composite
        /// stamps (a portrait sticker is not squared).
        aspect: f32,
    },
}

/// One restorable editor state: the crop, the aspect
/// preset, the working image's quarter turns and the
/// overlay elements when it was taken.
#[derive(Clone)]
struct EditorSnapshot {
    crop: [f32; 4],
    aspect: CropAspect,
    rotations: u8,
    elements: Vec<OverlayElement>,
}

/// The crop drag mode decided at press by where the
/// pointer landed. Corner and edge modes name the fixed
/// corner or edge, the egui overlay's vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CropMode {
    /// Inside the frame: the whole rectangle moves.
    Move,
    /// Outside the frame: a new rectangle starts.
    New,
    /// Fixed top-left, the bottom-right corner moves.
    FixedTopLeft,
    /// Fixed top-right, the bottom-left corner moves.
    FixedTopRight,
    /// Fixed bottom-left, the top-right corner moves.
    FixedBottomLeft,
    /// Fixed bottom-right, the top-left corner moves.
    FixedBottomRight,
    /// Fixed right edge, the left edge moves.
    FixedRight,
    /// Fixed left edge, the right edge moves.
    FixedLeft,
    /// Fixed bottom edge, the top edge moves.
    FixedBottom,
    /// Fixed top edge, the bottom edge moves.
    FixedTop,
}

/// One standing stage drag: what the press started, so
/// movement answers the press's own decision.
#[derive(Debug, Clone, Copy, PartialEq)]
enum StageDrag {
    Crop { mode: CropMode, anchor: [f32; 2], start: [f32; 4], snapshot: bool },
    Pen,
    Element { last: [f32; 2], snapshot: bool },
}

/// The photo editor session: one staged photo being
/// cropped and rotated before it is sent. The working
/// image is the decoded source with rotations already
/// applied; the crop rectangle lives in normalized
/// coordinates over it. Nothing about the staged item
/// changes until Apply, the HD toggle aside, which flips
/// the staged item's own quality choice like native.
pub struct PhotoEditor {
    /// The staged item being edited, by staging id.
    pub staged_id: u64,
    /// The chat the staged item belongs to.
    pub chat_id: ChatId,
    /// The working image (rotations applied).
    image: image::DynamicImage,
    /// The working image's preview source, rebuilt
    /// whenever the image turns.
    preview: Option<ImageSource>,
    /// The crop rectangle: normalized (x0, y0, x1, y1) over
    /// the working image.
    crop: [f32; 4],
    /// The active aspect preset.
    aspect: CropAspect,
    /// Quarter turns applied to the working image so far,
    /// modulo 4: undo and redo restore a snapshot by
    /// turning the image the difference, never by
    /// re-decoding.
    rotations: u8,
    /// Snapshots taken before each edit (crop drag, aspect
    /// change, rotate), oldest first: the undo stack.
    undo: Vec<EditorSnapshot>,
    /// Snapshots undone and not yet redone or invalidated
    /// by a fresh edit: the redo stack.
    redo: Vec<EditorSnapshot>,
    /// The active editor tool.
    tool: EditorTool,
    /// Overlay elements (pen strokes, text, stickers) in
    /// normalized coordinates over the working image, in
    /// paint order. They composite into the applied JPEG.
    elements: Vec<OverlayElement>,
    /// The selected overlay element, for moving and
    /// deleting; `None` when nothing is selected.
    selected: Option<usize>,
    /// The active overlay colour (pen and text), RGB.
    color: [u8; 3],
    /// Pen width as a fraction of the image width.
    pen_width: f32,
    /// The text tool's draft, placed on Add.
    pub text_draft: String,
    /// Text height as a fraction of the image height.
    text_size: f32,
    /// Sticker files offered by the sticker tool with each
    /// image's height-over-width aspect, read once when
    /// the editor opens (the local packs, the same set
    /// the composer picker offers).
    sticker_files: Vec<(PathBuf, f32)>,
    /// The standing stage drag, while the pointer is down.
    drag: Option<StageDrag>,
    /// The pointer's normalized place over the preview,
    /// for the stage cursor; `None` in the letterbox.
    hover: Option<[f32; 2]>,
}

impl PhotoEditor {
    /// Opens a session on the decoded staged photo. The
    /// caller resolved editability (a staged photo, never
    /// a GIF) and the sticker set before decoding.
    #[must_use]
    pub fn new(
        staged_id: u64,
        chat_id: ChatId,
        image: image::DynamicImage,
        sticker_files: Vec<(PathBuf, f32)>,
    ) -> Self {
        let mut editor = Self {
            staged_id,
            chat_id,
            image,
            preview: None,
            crop: [0.0, 0.0, 1.0, 1.0],
            aspect: CropAspect::Free,
            rotations: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            tool: EditorTool::Crop,
            elements: Vec::new(),
            selected: None,
            color: PALETTE[2],
            pen_width: 0.012,
            text_draft: String::new(),
            text_size: 0.08,
            sticker_files,
            drag: None,
            hover: None,
        };
        editor.refresh_preview();
        editor
    }

    /// The working image's pixel size.
    #[must_use]
    pub fn image_size(&self) -> (u32, u32) {
        (self.image.width(), self.image.height())
    }

    /// Whether undo or redo can answer right now.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether redo can answer right now.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Rebuild the preview source from the working image:
    /// a 1024 px thumbnail encoded as PNG, the egui
    /// preview texture's shape.
    fn refresh_preview(&mut self) {
        let thumb = self.image.thumbnail(1024, 1024);
        let mut png = std::io::Cursor::new(Vec::new());
        self.preview = thumb
            .write_to(&mut png, image::ImageFormat::Png)
            .ok()
            .and_then(|()| crate::avatar::media_source(&png.into_inner()));
    }

    fn snapshot(&self) -> EditorSnapshot {
        EditorSnapshot {
            crop: self.crop,
            aspect: self.aspect,
            rotations: self.rotations,
            elements: self.elements.clone(),
        }
    }

    /// Records the pre-edit state on the undo stack and
    /// invalidates redo: every fresh edit (crop drag,
    /// aspect change, rotate) goes through here first.
    fn push_undo(&mut self) {
        let snapshot = self.snapshot();
        self.undo.push(snapshot);
        if self.undo.len() > EDITOR_UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Restores a snapshot: crop and aspect outright, the
    /// image by turning it the difference in quarter
    /// turns.
    fn restore(&mut self, snapshot: EditorSnapshot) {
        for _ in 0..quarter_turns(self.rotations, snapshot.rotations) {
            self.image = self.image.rotate90();
        }
        if self.rotations != snapshot.rotations {
            self.refresh_preview();
        }
        self.rotations = snapshot.rotations;
        self.crop = snapshot.crop;
        self.aspect = snapshot.aspect;
        self.elements = snapshot.elements;
        self.selected = None;
        self.drag = None;
    }

    /// Undo one edit, when the stack stands.
    pub fn undo(&mut self) {
        if let Some(snapshot) = self.undo.pop() {
            let current = self.snapshot();
            self.redo.push(current);
            self.restore(snapshot);
        }
    }

    /// Redo one undone edit, when the stack stands.
    pub fn redo(&mut self) {
        if let Some(snapshot) = self.redo.pop() {
            let current = self.snapshot();
            self.undo.push(current);
            self.restore(snapshot);
        }
    }

    /// Turn the working image a quarter turn clockwise:
    /// the elements and the crop turn with it, so a framed
    /// crop survives a rotate instead of silently widening
    /// back to the full frame.
    pub fn rotate(&mut self) {
        self.push_undo();
        let (w, h) = self.image_size();
        rotate_elements(&mut self.elements, w, h);
        self.image = self.image.rotate90();
        self.rotations = (self.rotations + 1) % 4;
        self.crop = rotated_crop(self.crop);
        self.refresh_preview();
    }

    /// Pick an aspect preset: records an undo snapshot,
    /// then reframes the crop. Picking the standing preset
    /// answers nothing.
    pub fn select_aspect(&mut self, aspect: CropAspect) {
        if self.aspect == aspect {
            return;
        }
        self.push_undo();
        self.aspect = aspect;
        let (w, h) = self.image_size();
        if let Some(ratio) = aspect.ratio(w as f32 / h.max(1) as f32) {
            self.crop = reframed_crop(w, h, ratio);
        }
    }

    /// Switch the active tool.
    pub fn select_tool(&mut self, tool: EditorTool) {
        self.tool = tool;
        self.drag = None;
    }

    /// Pick the overlay colour by palette index.
    pub fn select_color(&mut self, index: usize) {
        if let Some(color) = PALETTE.get(index) {
            self.color = *color;
        }
    }

    /// Set the pen width (a fraction of the image width).
    pub fn set_pen_width(&mut self, width: f32) {
        self.pen_width = width;
    }

    /// Set the text height (a fraction of the image
    /// height).
    pub fn set_text_size(&mut self, size: f32) {
        self.text_size = size;
    }

    /// Places the text draft at the centre for dragging
    /// into place and clears the field, so a second Add
    /// (or Enter) never stamps the same words twice. A
    /// blank draft places nothing and records no undo
    /// snapshot. True when placed.
    pub fn add_text(&mut self) -> bool {
        let text = self.text_draft.trim().to_owned();
        if text.is_empty() {
            return false;
        }
        self.push_undo();
        self.elements.push(OverlayElement::Text {
            text,
            center: [0.5, 0.5],
            color: self.color,
            size: self.text_size,
        });
        self.selected = Some(self.elements.len() - 1);
        self.text_draft.clear();
        true
    }

    /// Places one offered sticker at the centre for
    /// dragging into place.
    pub fn place_sticker(&mut self, index: usize) {
        let Some((path, aspect)) = self.sticker_files.get(index).cloned() else {
            return;
        };
        self.push_undo();
        self.elements.push(OverlayElement::Sticker {
            path,
            center: [0.5, 0.5],
            width: 0.3,
            aspect,
        });
        self.selected = Some(self.elements.len() - 1);
    }

    /// Delete the selected element, when one stands.
    pub fn delete_selected(&mut self) {
        if let Some(index) = self.selected.take() {
            if index < self.elements.len() {
                self.push_undo();
                self.elements.remove(index);
            }
        }
    }

    /// Whether Apply would change nothing: full-frame
    /// crop, no overlay elements and the image back at its
    /// original orientation (an aspect preset alone edits
    /// no pixels). Applying then keeps the staged file
    /// byte for byte instead of re-encoding it as JPEG,
    /// which would drop a PNG's alpha and spend a
    /// generation of quality on an edit the user never
    /// made.
    #[must_use]
    pub fn is_noop(&self) -> bool {
        self.rotations.is_multiple_of(4)
            && self.elements.is_empty()
            && clamped_crop(self.crop) == [0.0, 0.0, 1.0, 1.0]
    }

    /// The edited photo's JPEG bytes: crop in pixel space,
    /// composite the overlay elements, encode. The caller
    /// writes them into the pasted scratch dir and points
    /// the staged item at the new file, so the edited
    /// bytes are by construction what gets sent.
    pub fn render_edited(&self) -> Result<Vec<u8>, String> {
        let (w, h) = self.image_size();
        let crop = clamped_crop(self.crop);
        let x = (crop[0] * w as f32).round() as u32;
        let y = (crop[1] * h as f32).round() as u32;
        let cw = (((crop[2] - crop[0]) * w as f32).round() as u32).max(1).min(w - x);
        let ch = (((crop[3] - crop[1]) * h as f32).round() as u32).max(1).min(h - y);
        let cropped = self.image.crop_imm(x, y, cw, ch);
        let cropped = composite(cropped, [x, y, cw, ch], [w, h], &self.elements);
        let mut bytes: Vec<u8> = Vec::new();
        cropped
            .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Jpeg)
            .map_err(|error| error.to_string())?;
        Ok(bytes)
    }

    /// Seeds the editor with one pen stroke and one text,
    /// for the screenshot rig: the state the tools produce,
    /// without scripted pointer drags. The egui QA seed
    /// also places the first sticker; the shot rig's packs
    /// are empty, so no sticker element stands here.
    pub fn seed_tools_for_qa(&mut self) {
        self.tool = EditorTool::Pen;
        self.elements = vec![
            OverlayElement::Stroke {
                points: vec![[0.18, 0.72], [0.38, 0.58], [0.58, 0.68], [0.8, 0.5]],
                color: PALETTE[2],
                width: 0.012,
            },
            OverlayElement::Text {
                text: "whatNext".to_owned(),
                center: [0.5, 0.24],
                color: PALETTE[4],
                size: 0.09,
            },
        ];
    }

    /// A stage press at a normalized point: the active
    /// tool decides what the drag becomes. Crop and
    /// element presses record no undo snapshot yet: the
    /// egui stage snapshots on `drag_started`, so a plain
    /// click (selecting an element, touching the crop
    /// frame) neither dirties undo nor clears redo. The
    /// pen press is itself the dot, so it snapshots at
    /// once, the egui clicked rule.
    pub fn stage_down(&mut self, point: [f32; 2]) {
        self.hover = Some(point);
        match self.tool {
            EditorTool::Crop => {
                self.drag = Some(StageDrag::Crop {
                    mode: crop_mode_at(self.crop, point),
                    anchor: point,
                    start: self.crop,
                    snapshot: false,
                });
            }
            EditorTool::Pen => {
                self.push_undo();
                self.elements.push(OverlayElement::Stroke {
                    points: vec![point],
                    color: self.color,
                    width: self.pen_width,
                });
                self.selected = None;
                self.drag = Some(StageDrag::Pen);
            }
            EditorTool::Text | EditorTool::Sticker => {
                let aspect = self.image_aspect();
                let hit =
                    self.elements.iter().rposition(|element| element_hit(element, point, aspect));
                self.selected = hit;
                if hit.is_some() {
                    self.drag = Some(StageDrag::Element { last: point, snapshot: false });
                }
            }
        }
    }

    /// Stage movement to a normalized point, answering the
    /// press's own drag decision. The first real travel
    /// of a crop or element drag records the one undo
    /// snapshot for the whole drag, before the frame or
    /// element moves.
    pub fn stage_drag(&mut self, point: [f32; 2]) {
        self.hover = Some(point);
        match self.drag {
            Some(StageDrag::Crop { mode, anchor, start, snapshot }) => {
                let dn = [point[0] - anchor[0], point[1] - anchor[1]];
                if dn == [0.0, 0.0] {
                    return;
                }
                if !snapshot {
                    self.push_undo();
                    self.drag = Some(StageDrag::Crop { mode, anchor, start, snapshot: true });
                }
                let (w, h) = self.image_size();
                let ratio = self.aspect.ratio(w as f32 / h.max(1) as f32);
                self.crop = clamped_crop(crop_drag_rect(mode, start, anchor, dn, ratio, (w, h)));
            }
            Some(StageDrag::Pen) => {
                if let Some(OverlayElement::Stroke { points, .. }) = self.elements.last_mut() {
                    let far = points.last().is_none_or(|last| {
                        (point[0] - last[0]).abs() + (point[1] - last[1]).abs() > 0.002
                    });
                    if far {
                        points.push(point);
                    }
                }
            }
            Some(StageDrag::Element { last, snapshot }) => {
                let delta = [point[0] - last[0], point[1] - last[1]];
                if delta == [0.0, 0.0] {
                    return;
                }
                if !snapshot {
                    self.push_undo();
                }
                if let Some(index) = self.selected {
                    if let Some(element) = self.elements.get_mut(index) {
                        move_element(element, delta);
                    }
                }
                self.drag = Some(StageDrag::Element { last: point, snapshot: true });
            }
            None => {}
        }
    }

    /// The stage press ends. A pen press that never
    /// travelled already stamped its dot at the press; a
    /// click on empty image in the text and sticker tools
    /// deselected at the press, and a click that never
    /// travelled recorded no snapshot. Nothing else
    /// settles here.
    pub fn stage_up(&mut self) {
        self.drag = None;
    }

    /// The pointer moved over the stage without a press:
    /// only the cursor's zone follows it. True when the
    /// painted cursor changes, so the caller repaints
    /// then and not on every pixel of travel.
    pub fn stage_hover(&mut self, point: Option<[f32; 2]>) -> bool {
        let before = self.stage_cursor();
        self.hover = point;
        self.stage_cursor() != before
    }

    /// The working image's width over height.
    fn image_aspect(&self) -> f32 {
        let (w, h) = self.image_size();
        w as f32 / h.max(1) as f32
    }

    /// The cursor the stage wears for the active tool at
    /// the hover point, the egui `editor_cursor` rule:
    /// crop corners resize on their diagonal, crop edges
    /// on their axis, the crop body grabs (grabbing while
    /// it drags), empty image and the pen crosshair, and
    /// a placed element grabs. The letterbox and the
    /// text and sticker tools over empty image rest on
    /// the arrow.
    #[must_use]
    pub fn stage_cursor(&self) -> CursorStyle {
        let dragging = self.drag.is_some();
        match self.tool {
            EditorTool::Pen => {
                if self.hover.is_some() {
                    CursorStyle::Crosshair
                } else {
                    CursorStyle::Arrow
                }
            }
            EditorTool::Text | EditorTool::Sticker => {
                let over = self.hover.is_some_and(|point| {
                    let aspect = self.image_aspect();
                    self.elements.iter().any(|element| element_hit(element, point, aspect))
                });
                if over && dragging {
                    CursorStyle::ClosedHand
                } else if over {
                    CursorStyle::OpenHand
                } else {
                    CursorStyle::Arrow
                }
            }
            EditorTool::Crop => {
                let Some([x, y]) = self.hover else {
                    return CursorStyle::Arrow;
                };
                let crop = self.crop;
                let near = 0.07_f32;
                let near_x0 = (x - crop[0]).abs() < near;
                let near_x1 = (x - crop[2]).abs() < near;
                let near_y0 = (y - crop[1]).abs() < near;
                let near_y1 = (y - crop[3]).abs() < near;
                if (near_x0 && near_y0) || (near_x1 && near_y1) {
                    CursorStyle::ResizeUpLeftDownRight
                } else if (near_x1 && near_y0) || (near_x0 && near_y1) {
                    CursorStyle::ResizeUpRightDownLeft
                } else if (near_x0 || near_x1) && y >= crop[1] && y <= crop[3] {
                    CursorStyle::ResizeLeftRight
                } else if (near_y0 || near_y1) && x >= crop[0] && x <= crop[2] {
                    CursorStyle::ResizeUpDown
                } else if x >= crop[0] && x <= crop[2] && y >= crop[1] && y <= crop[3] {
                    if dragging {
                        CursorStyle::ClosedHand
                    } else {
                        CursorStyle::OpenHand
                    }
                } else {
                    CursorStyle::Crosshair
                }
            }
        }
    }
}

/// Reframes a crop rectangle (normalized over an image of
/// the given pixel size) to the largest centred rectangle
/// of the target pixel aspect. Pure geometry, shared by
/// the aspect presets.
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

/// Clamps a crop rectangle into the unit square with a
/// sane minimum size on each axis.
fn clamped_crop(mut crop: [f32; 4]) -> [f32; 4] {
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
/// native full-window editor. A degenerate image or stage
/// paints nothing.
fn editor_preview_size(tex: (f32, f32), avail: (f32, f32)) -> (f32, f32) {
    if tex.0 <= 0.0 || tex.1 <= 0.0 || avail.0 <= 0.0 || avail.1 <= 0.0 {
        return (0.0, 0.0);
    }
    let scale = (avail.0 / tex.0).min(avail.1 / tex.1);
    (tex.0 * scale, tex.1 * scale)
}

/// The crop rectangle after a clockwise quarter turn of
/// the image: a point (x, y) lands at (1 - y, x), so the
/// rectangle's corners transpose the same way the overlay
/// elements do.
fn rotated_crop(crop: [f32; 4]) -> [f32; 4] {
    [1.0 - crop[3], crop[0], 1.0 - crop[1], crop[2]]
}

/// Quarter turns clockwise that take an image turned
/// `from` to one turned `to`, both modulo 4.
fn quarter_turns(from: u8, to: u8) -> u8 {
    (to + 4 - from) % 4
}

/// The centre of a movable element; strokes are not moved
/// as a whole, so they have none.
fn element_center(element: &OverlayElement) -> Option<[f32; 2]> {
    match element {
        OverlayElement::Stroke { .. } => None,
        OverlayElement::Text { center, .. } | OverlayElement::Sticker { center, .. } => {
            Some(*center)
        }
    }
}

/// Moves a text or sticker element by a normalized delta,
/// clamped inside the frame.
fn move_element(element: &mut OverlayElement, delta: [f32; 2]) {
    let center = match element {
        OverlayElement::Stroke { .. } => return,
        OverlayElement::Text { center, .. } | OverlayElement::Sticker { center, .. } => center,
    };
    center[0] = (center[0] + delta[0]).clamp(0.0, 1.0);
    center[1] = (center[1] + delta[1]).clamp(0.0, 1.0);
}

/// A movable element's half extent in normalized space,
/// generously floored so small text stays grabbable. The
/// hit test and the selection outline share it, so the
/// outline the user sees is the box a press would grab,
/// sized to the element instead of one fixed rectangle
/// that long text overflowed and small stickers rattled
/// in.
fn element_half_extent(element: &OverlayElement, image_aspect: f32) -> Option<[f32; 2]> {
    match element {
        OverlayElement::Stroke { .. } => None,
        OverlayElement::Text { text, size, .. } => {
            Some([0.04 + 0.014 * text.chars().count() as f32, size.max(0.04)])
        }
        OverlayElement::Sticker { width, aspect, .. } => Some([
            (width / 2.0).max(0.05),
            // The sticker's height as a fraction of the
            // image height: its width fraction times its
            // own aspect times the image aspect, the same
            // rectangle the composite stamps.
            (width / 2.0 * aspect * image_aspect).max(0.05),
        ]),
    }
}

/// Whether a normalized point lands on a movable element.
fn element_hit(element: &OverlayElement, point: [f32; 2], image_aspect: f32) -> bool {
    let (Some(center), Some(half)) =
        (element_center(element), element_half_extent(element, image_aspect))
    else {
        return false;
    };
    (point[0] - center[0]).abs() <= half[0] && (point[1] - center[1]).abs() <= half[1]
}

/// Turns every element a quarter turn clockwise with the
/// working image (`w`/`h` are the image size before the
/// turn), so an overlay stays on the pixels it was drawn
/// over. Stroke width is a fraction of the image width,
/// so it rescales by the aspect swap.
fn rotate_elements(elements: &mut [OverlayElement], w: u32, h: u32) {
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

/// The crop drag mode a press at `point` starts: a corner
/// resizes from the opposite corner, an edge resizes on
/// its own axis, inside moves, outside starts a new
/// rectangle. The corner reach is the egui overlay's
/// 0.07 of the frame on each axis.
fn crop_mode_at(crop: [f32; 4], point: [f32; 2]) -> CropMode {
    let near = 0.07_f32;
    let near_x0 = (point[0] - crop[0]).abs() < near;
    let near_x1 = (point[0] - crop[2]).abs() < near;
    let near_y0 = (point[1] - crop[1]).abs() < near;
    let near_y1 = (point[1] - crop[3]).abs() < near;
    if near_x0 && near_y0 {
        CropMode::FixedBottomRight
    } else if near_x1 && near_y0 {
        CropMode::FixedBottomLeft
    } else if near_x0 && near_y1 {
        CropMode::FixedTopRight
    } else if near_x1 && near_y1 {
        CropMode::FixedTopLeft
    } else if near_x0 && point[1] >= crop[1] && point[1] <= crop[3] {
        CropMode::FixedRight
    } else if near_x1 && point[1] >= crop[1] && point[1] <= crop[3] {
        CropMode::FixedLeft
    } else if near_y0 && point[0] >= crop[0] && point[0] <= crop[2] {
        CropMode::FixedBottom
    } else if near_y1 && point[0] >= crop[0] && point[0] <= crop[2] {
        CropMode::FixedTop
    } else if point[0] >= crop[0]
        && point[0] <= crop[2]
        && point[1] >= crop[1]
        && point[1] <= crop[3]
    {
        CropMode::Move
    } else {
        CropMode::New
    }
}

/// The crop rectangle one drag frame produces, before
/// clamping: corner modes name the fixed corner, and the
/// aspect preset reshapes around it. `dn` is the pointer's
/// total normalized travel from the press, so the
/// rectangle is rebuilt from the drag-start crop every
/// frame and never drifts by a frame's step.
fn crop_drag_rect(
    mode: CropMode,
    start: [f32; 4],
    anchor: [f32; 2],
    dn: [f32; 2],
    ratio: Option<f32>,
    image_size: (u32, u32),
) -> [f32; 4] {
    let mut next = start;
    match mode {
        CropMode::Move => {
            let w = start[2] - start[0];
            let h = start[3] - start[1];
            next[0] = (start[0] + dn[0]).clamp(0.0, 1.0 - w);
            next[1] = (start[1] + dn[1]).clamp(0.0, 1.0 - h);
            next[2] = next[0] + w;
            next[3] = next[1] + h;
        }
        CropMode::New => {
            next = [
                anchor[0].min(anchor[0] + dn[0]),
                anchor[1].min(anchor[1] + dn[1]),
                anchor[0].max(anchor[0] + dn[0]),
                anchor[1].max(anchor[1] + dn[1]),
            ];
        }
        CropMode::FixedTopLeft => {
            next[2] = start[2] + dn[0];
            next[3] = start[3] + dn[1];
        }
        CropMode::FixedTopRight => {
            next[0] = start[0] + dn[0];
            next[3] = start[3] + dn[1];
        }
        CropMode::FixedBottomLeft => {
            next[2] = start[2] + dn[0];
            next[1] = start[1] + dn[1];
        }
        CropMode::FixedRight => next[0] = start[0] + dn[0],
        CropMode::FixedLeft => next[2] = start[2] + dn[0],
        CropMode::FixedBottom => next[1] = start[1] + dn[1],
        CropMode::FixedTop => next[3] = start[3] + dn[1],
        CropMode::FixedBottomRight => {
            next[0] = start[0] + dn[0];
            next[1] = start[1] + dn[1];
        }
    }
    // Aspect lock: reshape around the fixed corner (or the
    // centre for a move, which keeps its size and is
    // therefore already locked).
    if mode != CropMode::Move {
        if let Some(ratio) = ratio {
            let (iw, ih) = (image_size.0 as f32, image_size.1.max(1) as f32);
            let hn = (next[2] - next[0]) * iw / ratio / ih;
            // The fixed corner never moves: when it is a
            // bottom corner the top edge follows the
            // height, when it is a top corner the bottom
            // edge does.
            match mode {
                CropMode::FixedBottomLeft | CropMode::FixedBottomRight => {
                    next[1] = next[3] - hn;
                }
                CropMode::New if dn[1] < 0.0 => next[1] = next[3] - hn,
                // A side drag under a lock keeps the fixed
                // edge and grows the other axis around the
                // rectangle's centre, so the frame stays
                // where the user framed it.
                CropMode::FixedLeft | CropMode::FixedRight => {
                    let cy = (start[1] + start[3]) / 2.0;
                    next[1] = cy - hn / 2.0;
                    next[3] = cy + hn / 2.0;
                }
                CropMode::FixedTop | CropMode::FixedBottom => {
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

/// Alpha-blends `color` at coverage `alpha` (0..1) over
/// one pixel of the composite.
fn blend_pixel(image: &mut image::RgbaImage, x: i64, y: i64, color: [u8; 3], alpha: f32) {
    if x < 0 || y < 0 || x >= i64::from(image.width()) || y >= i64::from(image.height()) {
        return;
    }
    let pixel = image.get_pixel_mut(x as u32, y as u32);
    for channel in 0..3 {
        let base = f32::from(pixel[channel]);
        pixel[channel] = (base + (f32::from(color[channel]) - base) * alpha).round() as u8;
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
/// bundled Roboto Bold face (the same family the egui
/// stage paints), centred on `center` (composite pixels)
/// at cap height `height_px`.
fn composite_text(
    image: &mut image::RgbaImage,
    text: &str,
    center: [f32; 2],
    height_px: f32,
    color: [u8; 3],
) {
    use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
    let bytes: &[u8] = include_bytes!("../../ui-kit/assets/fonts/roboto-Bold.ttf");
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
                    bounds.min.x as i64 + i64::from(gx),
                    bounds.min.y as i64 + i64::from(gy),
                    color,
                    coverage,
                );
            });
        }
    }
}

/// Composites the overlay elements onto the cropped
/// image. `crop_px` is the crop rectangle in
/// working-image pixels (x, y, w, h) and `full` the
/// working image size, so an element keeps the pixels it
/// was placed over. A sticker that no longer decodes is
/// skipped, never fatal.
fn composite(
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
            OverlayElement::Sticker { path, center, width, .. } => {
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

/// Transforms photo bytes to native standard quality:
/// decode, cap the long side at
/// [`STANDARD_PHOTO_MAX_SIDE`], encode JPEG at quality
/// 80. `None` when the bytes do not decode or encode, so
/// the caller sends the original verbatim rather than
/// dropping the photo. The egui send's transform; a
/// photo sent with HD on, a GIF, a video and a document
/// never pass through here.
#[must_use]
pub fn standard_photo_bytes(bytes: &[u8]) -> Option<Vec<u8>> {
    let image = decode_image_limited(bytes)?;
    let image = if image.width().max(image.height()) > STANDARD_PHOTO_MAX_SIDE {
        image.thumbnail(STANDARD_PHOTO_MAX_SIDE, STANDARD_PHOTO_MAX_SIDE)
    } else {
        image
    };
    let mut out: Vec<u8> = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80);
    encoder.encode_image(&image).ok()?;
    Some(out)
}

/// Decodes image bytes under the egui shell's allocation
/// bound, so untrusted staged bytes cannot ask the
/// decoder for an unbounded bitmap.
fn decode_image_limited(bytes: &[u8]) -> Option<image::DynamicImage> {
    decode_pasted_image(bytes).ok()
}

/// Decodes clipboard image bytes under the same allocation
/// bound, keeping the decoder error for the paste toast.
/// The egui shell received already-decoded pixels from the
/// platform; here the clipboard hands over encoded bytes,
/// so the bound is what keeps a hostile or accidental huge
/// image from asking for an unbounded bitmap.
pub fn decode_pasted_image(bytes: &[u8]) -> Result<image::DynamicImage, String> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes));
    reader = reader.with_guessed_format().map_err(|error| error.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(|error| error.to_string())
}

/// The directory holding pasted-image temp files under
/// `data_dir`. A paste and an editor Apply are the staged
/// files the app creates itself (picked files stay where
/// the user keeps them), so they get their own directory
/// beside the databases: everything in it is app-owned
/// scratch with a lifecycle (see [`discard_pasted_temp`]).
#[must_use]
pub fn pasted_dir_in(data_dir: &Path) -> PathBuf {
    data_dir.join("pasted")
}

/// A fresh, collision-free path for one pasted image
/// inside `dir`: a timestamp alone has one-second
/// resolution, so two pastes within the same second would
/// share a path and the second paste would overwrite the
/// file the first staged item pointed at. The counter
/// follows the temp-name pattern core uses for its atomic
/// writes (a process-wide atomic counter plus the pid);
/// together with the timestamp it makes every name
/// unique, for same-second pastes, for identical pixels
/// pasted twice, and across two running instances.
#[must_use]
pub fn pasted_image_path_in(dir: &Path, now_unix: i64) -> PathBuf {
    static PASTE_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let counter = PASTE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    dir.join(format!("pasted-{now_unix}-{}-{counter}.png", std::process::id()))
}

/// Whether `path` is a pasted-image temp file this app
/// owns: anything inside the pasted dir, plus the legacy
/// location (builds before the dedicated dir wrote pastes
/// into the data dir root, beside the databases, under
/// the same `pasted-` name pattern). Picked files never
/// match: they live outside the data dir and keep their
/// own names.
fn is_pasted_temp(path: &Path, data_dir: &Path) -> bool {
    if path.parent() == Some(data_dir.join("pasted").as_path()) {
        return true;
    }
    path.parent() == Some(data_dir)
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("pasted-") && name.ends_with(".png"))
}

/// Deletes `path` when it is a pasted-image temp file,
/// and does nothing otherwise, so it is safe to call for
/// every staged item at the end of its life: unstaged in
/// the composer, sent, or dropped unsent. It must never
/// be called for an item that is still staged or whose
/// send read is still in flight.
pub fn discard_pasted_temp(path: &Path, data_dir: &Path) {
    if is_pasted_temp(path, data_dir) {
        let _ = std::fs::remove_file(path);
    }
}

/// Startup backstop for pasted-image temp files: removes
/// the ones earlier sessions left behind (staged but
/// never sent when the app closed, or a send still in
/// flight at exit). Staged state is in-memory only, so at
/// startup nothing in the pasted dir can still be staged
/// or mid-send for this process and every file there is
/// an orphan. The data dir root is swept for the legacy
/// name pattern only; the databases and settings beside
/// them are never touched.
pub fn sweep_stale_pasted_images(data_dir: &Path) {
    if let Ok(entries) = std::fs::read_dir(data_dir.join("pasted")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                let _ = std::fs::remove_file(path);
            }
        }
    }
    if let Ok(entries) = std::fs::read_dir(data_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && is_pasted_temp(&path, data_dir) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

/// Everything the editor surface can ask the caller to
/// do. State mutations the caller applies to the session
/// it owns are reported, never applied here, so render
/// stays stateless. Stage gestures carry normalized
/// points over the working image, clamped to the frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EditorAction {
    /// Close without applying (the close control or
    /// Cancel).
    Cancel,
    /// Apply the edit to the staged item.
    Apply,
    /// Turn the working image a quarter turn clockwise.
    Rotate,
    /// Undo one edit.
    Undo,
    /// Redo one undone edit.
    Redo,
    /// Flip the staged photo's HD quality choice.
    ToggleHd,
    /// Switch the active tool.
    SelectTool(EditorTool),
    /// Pick an aspect preset.
    SelectAspect(CropAspect),
    /// Pick the overlay colour by palette index.
    SelectColor(usize),
    /// Set the pen width.
    SetPenWidth(f32),
    /// Set the text height.
    SetTextSize(f32),
    /// The text draft field asks for the keyboard.
    FocusText,
    /// Place the text draft at the centre.
    AddText,
    /// Delete the selected element.
    DeleteSelected,
    /// Place one offered sticker by index.
    PlaceSticker(usize),
    /// A stage press at a normalized point.
    StageDown([f32; 2]),
    /// Stage movement to a normalized point.
    StageDrag([f32; 2]),
    /// The stage press ended.
    StageUp,
    /// The pointer hovers the stage at a normalized
    /// point, or left the preview for the letterbox.
    StageHover(Option<[f32; 2]>),
}

/// One keyboard focus stop the editor paints, in painted
/// order: the shell registry traps Tab on these while
/// the stage stands, Enter and Space dispatch `action`,
/// and the stop under the ring paints it. The settings
/// registry's shape, batch 28.
#[derive(Debug, Clone, PartialEq)]
pub struct EditorFocusStop {
    /// Stable stop id, the element's own id key.
    pub id: String,
    /// Accessible name for the registry.
    pub label: String,
    /// What Enter and Space dispatch.
    pub action: EditorAction,
}

thread_local! {
    /// Stops the editor under construction painted, in
    /// order, while the shell collects them. Rendering
    /// is single-threaded per window; the collector
    /// stands only for the one render call.
    static FOCUS_STOPS: std::cell::RefCell<Option<Vec<EditorFocusStop>>> =
        const { std::cell::RefCell::new(None) };
}

/// Run one editor render collecting the focus stops it
/// paints, in painted order, deduplicated by id.
pub fn collect_focus_stops<R>(render: impl FnOnce() -> R) -> (R, Vec<EditorFocusStop>) {
    FOCUS_STOPS.with(|cell| *cell.borrow_mut() = Some(Vec::new()));
    let rendered = render();
    let stops = FOCUS_STOPS.with(|cell| cell.borrow_mut().take().unwrap_or_default());
    (rendered, stops)
}

/// The sticker tile index one focus stop id names, when
/// it names one: Tab landing on a tile scrolls the row
/// to that index, so the ring never rests off-screen.
#[must_use]
pub fn sticker_stop_index(id: &str) -> Option<usize> {
    id.strip_prefix("photo-editor-sticker-")?.parse().ok()
}

/// One sticker tile's accessible name: its file stem,
/// the composer picker's label, falling back to the
/// tool's name for a path with no stem.
fn sticker_label(path: &Path, locale: Locale) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| i18n::t("editor.tool_sticker", locale).to_owned())
}

fn register_focus_stop(id: &str, label: &str, action: EditorAction) {
    FOCUS_STOPS.with(|cell| {
        if let Some(stops) = cell.borrow_mut().as_mut() {
            if !stops.iter().any(|standing| standing.id == id) {
                stops.push(EditorFocusStop { id: id.to_owned(), label: label.to_owned(), action });
            }
        }
    });
}

/// The stop id one editor action's control paints, so a
/// click lands the ring on the control it pressed and
/// the next Tab walks from there. Stage gestures paint
/// no stop.
#[must_use]
pub fn stop_id_for_action(action: EditorAction) -> Option<String> {
    Some(match action {
        EditorAction::Cancel => "photo-editor-cancel".to_owned(),
        EditorAction::Apply => "photo-editor-apply".to_owned(),
        EditorAction::Rotate => "photo-editor-rotate".to_owned(),
        EditorAction::Undo => "photo-editor-undo".to_owned(),
        EditorAction::Redo => "photo-editor-redo".to_owned(),
        EditorAction::ToggleHd => "photo-editor-hd".to_owned(),
        EditorAction::SelectTool(tool) => format!(
            "photo-editor-tool-{}",
            match tool {
                EditorTool::Crop => 0,
                EditorTool::Pen => 1,
                EditorTool::Text => 2,
                EditorTool::Sticker => 3,
            }
        ),
        EditorAction::SelectAspect(aspect) => format!(
            "photo-editor-aspect-{}",
            match aspect {
                CropAspect::Free => 0,
                CropAspect::Original => 1,
                CropAspect::Square => 2,
                CropAspect::FourThree => 3,
                CropAspect::ThreeFour => 4,
                CropAspect::SixteenNine => 5,
                CropAspect::NineSixteen => 6,
            }
        ),
        EditorAction::SelectColor(index) => format!("photo-editor-color-{index}"),
        EditorAction::SetPenWidth(width) => format!(
            "photo-editor-pen-width-{}",
            [0.006_f32, 0.012, 0.024]
                .iter()
                .position(|candidate| (candidate - width).abs() < 0.0001)
                .unwrap_or(1)
        ),
        EditorAction::SetTextSize(size) => format!(
            "photo-editor-text-size-{}",
            [0.05_f32, 0.08, 0.13]
                .iter()
                .position(|candidate| (candidate - size).abs() < 0.0001)
                .unwrap_or(1)
        ),
        EditorAction::FocusText => "photo-editor-text-draft".to_owned(),
        EditorAction::AddText => "photo-editor-add-text".to_owned(),
        EditorAction::DeleteSelected => "photo-editor-delete-element".to_owned(),
        EditorAction::PlaceSticker(index) => format!("photo-editor-sticker-{index}"),
        EditorAction::StageDown(_)
        | EditorAction::StageDrag(_)
        | EditorAction::StageUp
        | EditorAction::StageHover(_) => return None,
    })
}

/// The editor action sink: a plain function pointer wired
/// with `Context::listener`, the media module's shape.
pub type EditorHandler<T> = fn(&mut T, EditorAction, &mut Context<T>);

/// Editor render inputs. The caller resolves the staged
/// item's HD choice and the sticker thumbnails; the
/// session itself carries the rest.
pub struct EditorProps<'a> {
    /// Scheme tokens.
    pub theme: Theme,
    /// Interface locale.
    pub locale: Locale,
    /// The standing session.
    pub editor: &'a PhotoEditor,
    /// The staged photo's HD quality choice.
    pub hd: bool,
    /// Whether the text draft field holds the keyboard.
    pub text_focused: bool,
    /// The registry stop under the ring, when one stands
    /// on this stage: that control paints its focus ring.
    pub focused_stop: Option<&'a str>,
    /// Sticker thumbnails by file, for the sticker row
    /// and placed stickers.
    pub sticker_thumbs: &'a [(PathBuf, ImageSource)],
    /// The sticker row's scroll handle, caller-owned so
    /// Tab can scroll the ringed tile into view: the row
    /// overflows sideways past a handful of stickers, and
    /// a stop outside the viewport would ring unseen.
    pub sticker_scroll: &'a ScrollHandle,
    /// Window size in points: the stage geometry's truth.
    pub window: (f32, f32),
}

/// Stage padding, the egui frame's symmetric margin.
const PAD_X: f32 = 16.0;
const PAD_Y: f32 = 12.0;
/// One toolbar row: the egui button family's 40 pt
/// pill (`BUTTON_HEIGHT`).
const TOOLBAR_ROW_H: f32 = 40.0;
/// The tool chip row: the egui chip family's 28 pt
/// pill (`CHIP_HEIGHT`). A selected element's Delete
/// button raises its row to the button height.
const TOOL_ROW_H: f32 = 28.0;
/// One controls row of chips and swatches: the chip
/// height, the palette's 24 pt swatches inside it.
const CONTROLS_ROW_H: f32 = 28.0;
/// One text controls row: the Add button's 40 pt pill
/// is its tallest control, the draft field inside it.
const TEXT_CONTROLS_ROW_H: f32 = 40.0;
/// The sticker thumbnail row.
const STICKER_ROW_H: f32 = 48.0;

/// The painted width a label takes at the body size,
/// generously: medium 14 pt text averages well under
/// 8 pt a character, so the wrap arithmetic below
/// never undercounts a row the real flex wrap paints.
/// Overcounting only leaves air under the chrome; the
/// stage rectangle reads the same allocated heights
/// the render paints, so paint and pointer agree.
fn label_w(label: &str) -> f32 {
    label.chars().count() as f32 * 8.0
}

/// One toolbar button's painted width: its label plus
/// the horizontal padding both sides and a slack, so
/// a boundary row (the text field plus Add at 320 pt)
/// allocates the row the real wrap paints.
fn button_w(label: &str) -> f32 {
    label_w(label) + 40.0
}

/// One chip's painted width: its label plus the chip
/// padding both sides and the same slack.
fn chip_w(label: &str) -> f32 {
    label_w(label) + 28.0
}

/// Rows a flex-wrapped row of item widths paints inside
/// `avail`, gaps between items only: the same greedy
/// wrap the render's `flex_wrap` performs, so the
/// allocated chrome height matches the painted wrap at
/// every window width, the 320 pt minimum included.
fn wrap_rows(widths: &[f32], avail: f32, gap: f32) -> usize {
    let mut rows = 1_usize;
    let mut used = 0.0_f32;
    for width in widths {
        let needed = if used > 0.0 { used + gap + width } else { *width };
        if used > 0.0 && needed > avail {
            rows += 1;
            used = *width;
        } else {
            used = needed;
        }
    }
    rows
}

/// The toolbar action widths in painted order: the HD
/// chip, undo, redo, rotate, Cancel, Apply.
fn toolbar_action_widths(locale: Locale) -> [f32; 6] {
    [
        chip_w(i18n::t("editor.hd", locale)),
        button_w(i18n::t("editor.undo", locale)),
        button_w(i18n::t("editor.redo", locale)),
        button_w(i18n::t("editor.rotate", locale)),
        button_w(i18n::t("common.cancel", locale)),
        button_w(i18n::t("editor.apply", locale)),
    ]
}

/// Whether the toolbar paints on one row at this window
/// width: close, title and every action side by side.
/// Below that the actions wrap onto their own rows
/// under the title, the egui narrow rule.
fn toolbar_one_row(window_w: f32, locale: Locale) -> bool {
    let avail = (window_w - PAD_X * 2.0).max(0.0);
    let title = 26.0 + 8.0 + label_w(i18n::t("editor.title", locale)) * 1.5;
    let actions: f32 = toolbar_action_widths(locale).iter().sum::<f32>() + 8.0 * 5.0;
    title + 8.0 + actions <= avail
}

/// The chrome heights for one window width, tool and
/// locale: the toolbar, tool row and controls the
/// render paints at exactly these heights, each row
/// count read off the same item widths the flex wrap
/// lays out, so the stage rectangle below them is
/// arithmetic that matches the paint, never a guess
/// that clips a wrapped row at the minimum width.
fn chrome_heights(
    window_w: f32,
    tool: EditorTool,
    locale: Locale,
    selected: bool,
) -> (f32, f32, f32) {
    let avail = (window_w - PAD_X * 2.0).max(0.0);
    let gap = 8.0;
    let toolbar = if toolbar_one_row(window_w, locale) {
        TOOLBAR_ROW_H
    } else {
        let rows = wrap_rows(&toolbar_action_widths(locale), avail, gap);
        TOOLBAR_ROW_H + gap + rows as f32 * TOOLBAR_ROW_H + (rows - 1) as f32 * gap
    };
    let mut tool_widths: Vec<f32> =
        ["editor.tool_crop", "editor.tool_pen", "editor.tool_text", "editor.tool_sticker"]
            .iter()
            .map(|key| chip_w(i18n::t(key, locale)))
            .collect();
    if selected {
        tool_widths.push(button_w(i18n::t("editor.delete_element", locale)));
    }
    let tool_rows = wrap_rows(&tool_widths, avail, gap);
    // The Delete button beside the tool chips is a
    // toolbar-height button, so a selected element
    // raises each tool row to its height.
    let tool_row_h = if selected { TOOLBAR_ROW_H } else { TOOL_ROW_H };
    let tool_row = tool_rows as f32 * tool_row_h + (tool_rows - 1) as f32 * gap;
    let palette: Vec<f32> = vec![24.0; PALETTE.len()];
    let controls = match tool {
        EditorTool::Crop => {
            let widths: Vec<f32> = [
                chip_w(i18n::t("editor.aspect_free", locale)),
                chip_w(i18n::t("editor.aspect_original", locale)),
                chip_w("1:1"),
                chip_w("4:3"),
                chip_w("3:4"),
                chip_w("16:9"),
                chip_w("9:16"),
            ]
            .into();
            let rows = wrap_rows(&widths, avail, gap);
            rows as f32 * CONTROLS_ROW_H + (rows - 1) as f32 * gap
        }
        EditorTool::Pen => {
            let mut widths = palette;
            widths.extend(["S", "M", "L"].iter().map(|label| chip_w(label)));
            let rows = wrap_rows(&widths, avail, gap);
            rows as f32 * CONTROLS_ROW_H + (rows - 1) as f32 * gap
        }
        EditorTool::Text => {
            let mut widths = palette;
            widths.extend(["S", "M", "L"].iter().map(|label| chip_w(label)));
            widths.push(220.0);
            widths.push(button_w(i18n::t("editor.add_text", locale)));
            let rows = wrap_rows(&widths, avail, gap);
            rows as f32 * TEXT_CONTROLS_ROW_H + (rows - 1) as f32 * gap
        }
        EditorTool::Sticker => STICKER_ROW_H,
    };
    (toolbar, tool_row, controls)
}

/// The stage rectangle (x, y, w, h) inside the window:
/// the area under the toolbar and tool rows the working
/// image fits into, centred on its binding axis.
fn stage_rect(
    window: (f32, f32),
    tool: EditorTool,
    locale: Locale,
    selected: bool,
    gap: f32,
) -> [f32; 4] {
    let (toolbar, tool_row, controls) = chrome_heights(window.0, tool, locale, selected);
    // The egui stage puts SP_2_5 before the preview as
    // well as between the chrome rows: toolbar, gap,
    // tool row, gap, controls, gap, stage.
    let top = PAD_Y + toolbar + gap + tool_row + gap + controls + gap;
    [PAD_X, top, (window.0 - PAD_X * 2.0).max(0.0), (window.1 - top - PAD_Y).max(0.0)]
}

/// The preview rectangle (x, y, w, h) the working image
/// paints at inside the stage.
fn preview_rect(window: (f32, f32), editor: &PhotoEditor, locale: Locale, gap: f32) -> [f32; 4] {
    let stage = stage_rect(window, editor.tool, locale, editor.selected.is_some(), gap);
    let (iw, ih) = editor.image_size();
    let disp = editor_preview_size((iw as f32, ih as f32), (stage[2], stage[3]));
    [stage[0] + (stage[2] - disp.0) / 2.0, stage[1] + (stage[3] - disp.1) / 2.0, disp.0, disp.1]
}

/// A window point as a normalized point over the preview
/// rectangle, clamped to the frame.
fn normalized_at(rect: [f32; 4], x: f32, y: f32) -> [f32; 2] {
    [
        if rect[2] > 0.0 { ((x - rect[0]) / rect[2]).clamp(0.0, 1.0) } else { 0.0 },
        if rect[3] > 0.0 { ((y - rect[1]) / rect[3]).clamp(0.0, 1.0) } else { 0.0 },
    ]
}

/// Whether the registry's standing stop names `id`:
/// that control paints its focus ring.
fn stop_focused(props: &EditorProps<'_>, id: &str) -> bool {
    props.focused_stop == Some(id)
}

fn rgb_color(color: [u8; 3]) -> Color {
    Color::opaque((u32::from(color[0]) << 16) | (u32::from(color[1]) << 8) | u32::from(color[2]))
}

/// The hover step for a filled control, core's
/// derivation: 12 percent toward white when the fill
/// is dark, toward black when it is light, by relative
/// luminance. The egui button and chip palettes step
/// their fills exactly this way on hover.
fn hover_step(fill: Color) -> Color {
    let channel = |shift: u32| {
        let value = f32::from(((fill.hex >> shift) & 0xff) as u8) / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0);
    if luminance < 0.35 {
        fill.mix(Color::opaque(0xff_ffff), 0.12)
    } else {
        fill.mix(Color::opaque(0x00_0000), 0.12)
    }
}

/// One toolbar text button, the egui button family at
/// its 40 pt pill: Primary rests on the accent, Quiet
/// on the surface the stage paints (the app rung in
/// dark, the panel in light) with a hairline stroke,
/// Secondary on the search rung; hover steps the fill
/// one value step. Disabled rests mixed toward the
/// panel with secondary ink, answers no click and
/// leaves the focus stops, so a blocked undo looks
/// blocked; its disabled state rides the a11y node as
/// far as the pinned gpui-ce can stamp it (it has no
/// aria_disabled builder yet, so assistive technology
/// is not told, a named platform limit in PARITY).
#[allow(clippy::too_many_arguments)]
fn editor_button<T: 'static>(
    theme: Theme,
    id: &'static str,
    label: String,
    kind: ButtonKind,
    enabled: bool,
    action: EditorAction,
    focused: bool,
    cx: &mut Context<T>,
    on_action: EditorHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    if enabled {
        register_focus_stop(id, &label, action);
    }
    let (fill, hover, stroke, fg, ring) = match kind {
        ButtonKind::Primary => {
            (colors.accent, hover_step(colors.accent), None, colors.on_accent, colors.on_accent)
        }
        ButtonKind::Secondary => (
            colors.bg_search,
            hover_step(colors.bg_search),
            None,
            colors.text_primary,
            colors.accent,
        ),
        ButtonKind::Quiet => (
            if theme.is_dark() { colors.bg_app } else { colors.bg_panel },
            hover_step(colors.bg_search),
            Some(colors.hairline),
            colors.text_primary,
            colors.accent,
        ),
    };
    let (fill, fg) =
        if enabled { (fill, fg) } else { (fill.mix(colors.bg_panel, 0.55), colors.text_secondary) };
    let mut button = a11y::button(label.clone())
        .with_disabled(!enabled)
        .apply(div().id(id))
        .h(px(TOOLBAR_ROW_H))
        .px(px(theme.spacing.s4))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(fill.gpui())
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg.gpui())
        .child(label);
    if focused && enabled {
        button = button.border_1().border_color(ring.gpui());
    } else if let Some(stroke) = stroke {
        button = button.border_1().border_color(stroke.gpui());
    }
    if enabled {
        button = button.cursor_pointer().hover(move |style| style.bg(hover.gpui())).on_click(
            cx.listener(move |this, _event, _window, cx| {
                on_action(this, action, cx);
            }),
        );
    } else {
        button = button.cursor(gpui::CursorStyle::OperationNotAllowed);
    }
    button
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ButtonKind {
    Primary,
    Secondary,
    Quiet,
}

/// One selectable chip: aspect presets, tools, sizes
/// and the HD toggle share it, the egui chip family at
/// 28 pt. Selected rests on the chip-active fill with
/// accent ink; unselected is transparent over the
/// panel (the panel fill itself, the stage's ground)
/// and reads through its inset ring, which selected
/// chips carry too. Hover steps the selected fill and
/// washes the unselected one to the panel-alt rung.
#[allow(clippy::too_many_arguments)]
fn editor_chip<T: 'static>(
    theme: Theme,
    id: String,
    label: String,
    selected: bool,
    action: EditorAction,
    focused: bool,
    cx: &mut Context<T>,
    on_action: EditorHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    register_focus_stop(&id, &label, action);
    let (fill, hover, ink) = if selected {
        (colors.chip_active, hover_step(colors.chip_active), colors.accent)
    } else {
        (colors.bg_panel, colors.bg_panel_alt, colors.text_secondary)
    };
    let ring = if focused { colors.accent } else { theme.chip_ring() };
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .aria_selected(selected)
        .h(px(theme.layout.chip_h))
        .px(px(theme.spacing.s3))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(fill.gpui())
        .border_1()
        .border_color(ring.gpui())
        .text_color(ink.gpui())
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |style| style.bg(hover.gpui()))
        .child(label)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action, cx);
        }))
}

/// The colour palette swatches the pen and text rows
/// share, radio buttons in the egui palette's shape:
/// the active colour is ringed in the accent, a
/// hairline keeps the white swatch visible on a light
/// surface, and the focus ring paints inside the
/// accent ring, so a selected swatch under the ring
/// keeps both, the egui two-circle paint.
fn palette_row<T: 'static>(
    props: &EditorProps<'_>,
    cx: &mut Context<T>,
    on_action: EditorHandler<T>,
) -> Vec<AnyElement> {
    let theme = props.theme;
    let colors = theme.colors;
    PALETTE
        .iter()
        .enumerate()
        .map(|(index, color)| {
            let selected = props.editor.color == *color;
            let label = i18n::t(COLOR_KEYS[index], props.locale).to_owned();
            let stop_id = format!("photo-editor-color-{index}");
            register_focus_stop(&stop_id, &label, EditorAction::SelectColor(index));
            let focused = stop_focused(props, &stop_id);
            let mut swatch = a11y::radio(label, selected, index + 1, PALETTE.len())
                .apply(div().id(stop_id))
                .relative()
                .size(px(24.0))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(
                    div()
                        .size(px(20.0))
                        .rounded_full()
                        .bg(rgb_color(*color).gpui())
                        .border_1()
                        .border_color(colors.border.gpui()),
                );
            if selected {
                swatch = swatch.border_2().border_color(colors.accent.gpui());
            }
            if focused {
                // The egui focus circle: radius 11.25,
                // 1.5 pt, primary ink, inside the accent
                // ring at radius 12.
                let ink = colors.text_primary;
                swatch = swatch.child(
                    canvas(
                        |_bounds, _window, _cx| {},
                        move |bounds, _state, window, _cx| {
                            let center = bounds.center();
                            let mut builder = PathBuilder::stroke(px(1.5));
                            let steps = 48;
                            for step in 0..=steps {
                                let angle = step as f32 * std::f32::consts::TAU / steps as f32;
                                let at = point(
                                    center.x + px(angle.cos() * 11.25),
                                    center.y + px(angle.sin() * 11.25),
                                );
                                if step == 0 {
                                    builder.move_to(at);
                                } else {
                                    builder.line_to(at);
                                }
                            }
                            if let Ok(path) = builder.build() {
                                window.paint_path(path, ink.gpui());
                            }
                        },
                    )
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size(px(24.0)),
                );
            }
            swatch
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, EditorAction::SelectColor(index), cx);
                }))
                .into_any_element()
        })
        .collect()
}

/// The active tool's controls row: aspect presets for
/// crop, palette and widths for pen, palette, sizes, the
/// draft field and Add for text, the sticker thumbnails
/// for sticker.
fn controls_row<T: 'static>(
    props: &EditorProps<'_>,
    cx: &mut Context<T>,
    on_action: EditorHandler<T>,
) -> AnyElement {
    let theme = props.theme;
    let colors = theme.colors;
    let editor = props.editor;
    match editor.tool {
        EditorTool::Crop => {
            let aspects = [
                (i18n::t("editor.aspect_free", props.locale).to_owned(), CropAspect::Free),
                (i18n::t("editor.aspect_original", props.locale).to_owned(), CropAspect::Original),
                ("1:1".to_owned(), CropAspect::Square),
                ("4:3".to_owned(), CropAspect::FourThree),
                ("3:4".to_owned(), CropAspect::ThreeFour),
                ("16:9".to_owned(), CropAspect::SixteenNine),
                ("9:16".to_owned(), CropAspect::NineSixteen),
            ];
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(theme.spacing.s2))
                .children(aspects.into_iter().enumerate().map(|(index, (label, aspect))| {
                    editor_chip(
                        theme,
                        format!("photo-editor-aspect-{index}"),
                        label,
                        editor.aspect == aspect,
                        EditorAction::SelectAspect(aspect),
                        stop_focused(props, &format!("photo-editor-aspect-{index}")),
                        cx,
                        on_action,
                    )
                    .into_any_element()
                }))
                .into_any_element()
        }
        EditorTool::Pen => div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(theme.spacing.s2))
            .children(palette_row(props, cx, on_action))
            .children([("S", 0.006_f32), ("M", 0.012), ("L", 0.024)].into_iter().enumerate().map(
                |(index, (label, width))| {
                    editor_chip(
                        theme,
                        format!("photo-editor-pen-width-{index}"),
                        label.to_owned(),
                        (editor.pen_width - width).abs() < 0.0001,
                        EditorAction::SetPenWidth(width),
                        stop_focused(props, &format!("photo-editor-pen-width-{index}")),
                        cx,
                        on_action,
                    )
                    .into_any_element()
                },
            ))
            .into_any_element(),
        EditorTool::Text => {
            let empty = editor.text_draft.is_empty();
            // Painted order is palette, sizes, draft
            // field, Add, and the stops register in that
            // order: building the swatches and chips first
            // keeps Tab walking the row left to right
            // instead of landing on the field before the
            // controls painted ahead of it.
            let palette = palette_row(props, cx, on_action);
            let sizes: Vec<AnyElement> = [("S", 0.05_f32), ("M", 0.08), ("L", 0.13)]
                .into_iter()
                .enumerate()
                .map(|(index, (label, size))| {
                    editor_chip(
                        theme,
                        format!("photo-editor-text-size-{index}"),
                        label.to_owned(),
                        (editor.text_size - size).abs() < 0.0001,
                        EditorAction::SetTextSize(size),
                        stop_focused(props, &format!("photo-editor-text-size-{index}")),
                        cx,
                        on_action,
                    )
                    .into_any_element()
                })
                .collect();
            register_focus_stop(
                "photo-editor-text-draft",
                i18n::t("editor.text_hint", props.locale),
                EditorAction::FocusText,
            );
            let field_focused = stop_focused(props, "photo-editor-text-draft");
            let field = a11y::text_input(
                i18n::t("editor.text_hint", props.locale).to_owned(),
                editor.text_draft.clone(),
                i18n::t("editor.text_hint", props.locale).to_owned(),
            )
            .apply(div().id("photo-editor-text-draft"))
            .w(px(220.0))
            .flex_none()
            .h(px(CONTROLS_ROW_H))
            .px(px(theme.spacing.s3))
            .flex()
            .items_center()
            .rounded(px(theme.radius.small))
            .bg(colors.bg_search.gpui())
            .border_1()
            .border_color(
                if field_focused {
                    colors.focus_ring
                } else if props.text_focused {
                    colors.accent
                } else {
                    colors.border
                }
                .gpui(),
            )
            .cursor_text()
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .truncate()
                    .text_size(px(theme.type_scale.body2))
                    .text_color(
                        if empty { colors.text_secondary } else { colors.text_primary }.gpui(),
                    )
                    .child(if empty {
                        i18n::t("editor.text_hint", props.locale).to_owned()
                    } else {
                        editor.text_draft.clone()
                    }),
            )
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, EditorAction::FocusText, cx);
            }));
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(theme.spacing.s2))
                .children(palette)
                .children(sizes)
                .child(field)
                .child(editor_button(
                    theme,
                    "photo-editor-add-text",
                    i18n::t("editor.add_text", props.locale).to_owned(),
                    ButtonKind::Secondary,
                    true,
                    EditorAction::AddText,
                    stop_focused(props, "photo-editor-add-text"),
                    cx,
                    on_action,
                ))
                .into_any_element()
        }
        EditorTool::Sticker => {
            if editor.sticker_files.is_empty() {
                return div()
                    .flex()
                    .items_center()
                    .text_size(px(theme.type_scale.body2))
                    .text_color(colors.text_secondary.gpui())
                    .child(i18n::t("editor.no_stickers", props.locale))
                    .into_any_element();
            }
            // Every local sticker is reachable: the row
            // scrolls sideways instead of silently stopping
            // at the first files of the first pack.
            div()
                .id("photo-editor-sticker-row")
                .overflow_x_scroll()
                .track_scroll(props.sticker_scroll)
                .flex()
                .items_center()
                .gap(px(theme.spacing.s1))
                .children(editor.sticker_files.iter().enumerate().map(
                    |(index, (path, _aspect))| {
                        let thumb = props
                            .sticker_thumbs
                            .iter()
                            .find(|(file, _)| file == path)
                            .map(|(_, source)| source.clone());
                        let stop_id = format!("photo-editor-sticker-{index}");
                        // Tiles announce by file stem, the
                        // composer picker's label, so two
                        // stickers never announce alike.
                        let label = sticker_label(path, props.locale);
                        register_focus_stop(&stop_id, &label, EditorAction::PlaceSticker(index));
                        let tile_focused = stop_focused(props, &stop_id);
                        let mut tile = div()
                            .id(stop_id)
                            .role(Role::Button)
                            .aria_label(label)
                            .size(px(44.0))
                            .flex_none()
                            .rounded(px(theme.radius.micro))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .when(tile_focused, |tile| {
                                tile.border_1().border_color(colors.focus_ring.gpui())
                            })
                            .hover(|style| style.bg(colors.bg_panel_alt.gpui()))
                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                on_action(this, EditorAction::PlaceSticker(index), cx);
                            }));
                        if let Some(source) = thumb {
                            tile = tile.child(
                                img(source)
                                    .w(px(40.0))
                                    .h(px(40.0))
                                    .object_fit(ObjectFit::Contain)
                                    .with_loading(|| div().size(px(40.0)).into_any_element())
                                    .with_fallback(|| div().size(px(40.0)).into_any_element()),
                            );
                        }
                        tile.into_any_element()
                    },
                ))
                .into_any_element()
        }
    }
}

/// A 1.5 pt stroke painted wholly outside `rect`
/// (x, y, w, h in the parent's points), the egui
/// overlay's `StrokeKind::Outside` frame: the stroke's
/// inner edge stands on the rectangle's edge, so the
/// frame never covers the pixels it frames. GPUI
/// borders paint inside their element, so the stroke
/// rides a canvas expanded by the stroke width.
fn outside_stroke(rect: [f32; 4], radius: f32, color: Color) -> AnyElement {
    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _state, window, _cx| {
            // Centreline rectangle: inset half the stroke
            // from the expanded canvas, radius grown by
            // the same half so corners stay concentric.
            let x = f32::from(bounds.origin.x) + 0.75;
            let y = f32::from(bounds.origin.y) + 0.75;
            let w = rect[2] + 1.5;
            let h = rect[3] + 1.5;
            let r = (radius + 0.75).min(w / 2.0).min(h / 2.0).max(0.0);
            let corners = [
                (x + w - r, y + r, -std::f32::consts::FRAC_PI_2),
                (x + w - r, y + h - r, 0.0),
                (x + r, y + h - r, std::f32::consts::FRAC_PI_2),
                (x + r, y + r, std::f32::consts::PI),
            ];
            let mut builder = PathBuilder::stroke(px(1.5));
            let mut first = None;
            for (cx, cy, start) in corners {
                let steps = 8;
                for step in 0..=steps {
                    let angle = start + step as f32 * std::f32::consts::FRAC_PI_2 / steps as f32;
                    let at = point(px(cx + angle.cos() * r), px(cy + angle.sin() * r));
                    if first.is_none() {
                        builder.move_to(at);
                        first = Some(at);
                    } else {
                        builder.line_to(at);
                    }
                }
            }
            if let Some(at) = first {
                builder.line_to(at);
            }
            if let Ok(path) = builder.build() {
                window.paint_path(path, color.gpui());
            }
        },
    )
    .absolute()
    .left(px(rect[0] - 1.5))
    .top(px(rect[1] - 1.5))
    .w(px(rect[2] + 3.0))
    .h(px(rect[3] + 3.0))
    .into_any_element()
}

/// The crop frame over the preview: dimmed outside,
/// accent border, corner and edge handles. Rectangles
/// are stage-local points.
fn crop_overlay(theme: Theme, rect: [f32; 4], crop: [f32; 4]) -> Vec<AnyElement> {
    let colors = theme.colors;
    let cx0 = rect[0] + crop[0] * rect[2];
    let cy0 = rect[1] + crop[1] * rect[3];
    let cx1 = rect[0] + crop[2] * rect[2];
    let cy1 = rect[1] + crop[3] * rect[3];
    let mut parts: Vec<AnyElement> = Vec::new();
    for area in [
        [rect[0], rect[1], rect[2], cy0 - rect[1]],
        [rect[0], cy1, rect[2], rect[1] + rect[3] - cy1],
        [rect[0], cy0, cx0 - rect[0], cy1 - cy0],
        [cx1, cy0, rect[0] + rect[2] - cx1, cy1 - cy0],
    ] {
        if area[2] > 0.0 && area[3] > 0.0 {
            parts.push(
                div()
                    .absolute()
                    .left(px(area[0]))
                    .top(px(area[1]))
                    .w(px(area[2]))
                    .h(px(area[3]))
                    .bg(OVERLAY_DIM.gpui())
                    .into_any_element(),
            );
        }
    }
    parts.push(outside_stroke([cx0, cy0, cx1 - cx0, cy1 - cy0], 0.0, colors.accent));
    // Corner handles, then edge handles at the side
    // midpoints: each side drags on its own axis, the way
    // the native crop frame does.
    for (hx, hy, size) in [
        (cx0, cy0, 11.0),
        (cx1, cy0, 11.0),
        (cx0, cy1, 11.0),
        (cx1, cy1, 11.0),
        ((cx0 + cx1) / 2.0, cy0, 9.0),
        ((cx0 + cx1) / 2.0, cy1, 9.0),
        (cx0, (cy0 + cy1) / 2.0, 9.0),
        (cx1, (cy0 + cy1) / 2.0, 9.0),
    ] {
        parts.push(
            div()
                .absolute()
                .left(px(hx - size / 2.0))
                .top(px(hy - size / 2.0))
                .size(px(size))
                .rounded(px(theme.radius.hairline))
                .bg(colors.accent.gpui())
                .into_any_element(),
        );
    }
    parts
}

/// The overlay elements over the preview, in paint order,
/// with the selected element outlined, clipped to the
/// preview rectangle the way the egui painter clips to
/// the image and the composite clips to the crop: an
/// element at the edge never paints the letterbox.
/// `rect` is the stage-local preview rectangle; the
/// parts inside paint preview-local.
fn element_overlay(props: &EditorProps<'_>, rect: [f32; 4]) -> AnyElement {
    let theme = props.theme;
    let colors = theme.colors;
    let editor = props.editor;
    let mut parts: Vec<AnyElement> = Vec::new();
    // Pen strokes: one canvas over the preview, each
    // stroke a stroked path at its painted width; a lone
    // point stamps a disc.
    let strokes: Vec<(Vec<[f32; 2]>, [u8; 3], f32)> = editor
        .elements
        .iter()
        .filter_map(|element| match element {
            OverlayElement::Stroke { points, color, width } => {
                Some((points.clone(), *color, *width))
            }
            _ => None,
        })
        .collect();
    if !strokes.is_empty() {
        parts.push(
            canvas(
                |_bounds, _window, _cx| {},
                move |bounds, _state, window, _cx| {
                    let origin = bounds.origin;
                    let at = |p: [f32; 2]| {
                        point(origin.x + px(p[0] * rect[2]), origin.y + px(p[1] * rect[3]))
                    };
                    for (points, color, width) in &strokes {
                        let paint = rgb_color(*color).gpui();
                        if let [only] = points.as_slice() {
                            let radius = (width * rect[2] / 2.0).max(1.0);
                            let mut builder = PathBuilder::fill();
                            let center = at(*only);
                            let steps = 16;
                            for step in 0..=steps {
                                let angle = step as f32 * std::f32::consts::TAU / steps as f32;
                                let p = point(
                                    center.x + px(angle.cos() * radius),
                                    center.y + px(angle.sin() * radius),
                                );
                                if step == 0 {
                                    builder.move_to(p);
                                } else {
                                    builder.line_to(p);
                                }
                            }
                            if let Ok(path) = builder.build() {
                                window.paint_path(path, paint);
                            }
                            continue;
                        }
                        let mut builder = PathBuilder::stroke(px((width * rect[2]).max(1.0)));
                        for (index, p) in points.iter().enumerate() {
                            if index == 0 {
                                builder.move_to(at(*p));
                            } else {
                                builder.line_to(at(*p));
                            }
                        }
                        if let Ok(path) = builder.build() {
                            window.paint_path(path, paint);
                        }
                    }
                },
            )
            .absolute()
            .left(px(0.0))
            .top(px(0.0))
            .size_full()
            .into_any_element(),
        );
    }
    for (index, element) in editor.elements.iter().enumerate() {
        match element {
            OverlayElement::Stroke { .. } => {}
            OverlayElement::Text { text, center, color, size } => {
                // `size` is cap height; the font size is
                // the em, cap height being roughly 0.71 em
                // in Roboto. The composite uses the same
                // ratio. The preview paints semibold
                // system sans, the egui stage's own
                // preview face, while the composite stamps
                // Roboto Bold: same centre and cap height,
                // but the line width is the preview face's,
                // not the composite's (named in PARITY).
                let font = size * rect[3] / 0.71;
                // The composite stamps the whole line
                // centred on the point, however long: the
                // preview paints the same single line at
                // the same centre (a preview-wide box
                // centred on the point, no wrap, no
                // truncation), and the preview clip above
                // is the only thing that can cut it, as
                // the crop cuts the composite.
                parts.push(
                    div()
                        .absolute()
                        .left(px(center[0] * rect[2] - rect[2] / 2.0))
                        .top(px(center[1] * rect[3] - font / 2.0))
                        .w(px(rect[2]))
                        .h(px(font))
                        .flex()
                        .items_center()
                        .justify_center()
                        .whitespace_nowrap()
                        .text_size(px(font))
                        .line_height(px(font))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb_color(*color).gpui())
                        .child(text.clone())
                        .into_any_element(),
                );
            }
            OverlayElement::Sticker { path, center, width, aspect } => {
                if let Some((_, source)) =
                    props.sticker_thumbs.iter().find(|(file, _)| file == path)
                {
                    // The composite stamps width by
                    // width-times-aspect; the preview
                    // paints that rectangle, not a square
                    // the sticker is contained in.
                    let w = width * rect[2];
                    let h = w * aspect;
                    parts.push(
                        div()
                            .absolute()
                            .left(px(center[0] * rect[2] - w / 2.0))
                            .top(px(center[1] * rect[3] - h / 2.0))
                            .w(px(w))
                            .h(px(h))
                            .child(
                                img(source.clone())
                                    .w(px(w))
                                    .h(px(h))
                                    .object_fit(ObjectFit::Fill)
                                    .with_loading(move || {
                                        div().w(px(w)).h(px(h)).into_any_element()
                                    })
                                    .with_fallback(move || {
                                        div().w(px(w)).h(px(h)).into_any_element()
                                    }),
                            )
                            .into_any_element(),
                    );
                }
            }
        }
        if editor.selected == Some(index) {
            if let (Some(center), Some(extent)) =
                (element_center(element), element_half_extent(element, editor.image_aspect()))
            {
                let w = extent[0] * 2.0 * rect[2];
                let h = extent[1] * 2.0 * rect[3];
                parts.push(outside_stroke(
                    [center[0] * rect[2] - w / 2.0, center[1] * rect[3] - h / 2.0, w, h],
                    theme.radius.tiny,
                    colors.accent,
                ));
            }
        }
    }
    div()
        .absolute()
        .left(px(rect[0]))
        .top(px(rect[1]))
        .w(px(rect[2]))
        .h(px(rect[3]))
        .overflow_hidden()
        .children(parts)
        .into_any_element()
}

/// Render the photo editor as the full-window stage: the
/// toolbar (close and title left; HD, undo, redo, rotate,
/// cancel and apply right), the tool row under it, the
/// active tool's controls, and the working image filling
/// the rest of the window. The caller anchors it over
/// the whole window in the dialog layer and owns Escape.
pub fn render<T: 'static>(
    props: &EditorProps<'_>,
    cx: &mut Context<T>,
    on_action: EditorHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let editor = props.editor;
    let gap = theme.spacing.s2_5;
    let (toolbar_h, tool_row_h, controls_h) =
        chrome_heights(props.window.0, editor.tool, props.locale, editor.selected.is_some());
    let stage = stage_rect(props.window, editor.tool, props.locale, editor.selected.is_some(), gap);
    let preview = preview_rect(props.window, editor, props.locale, gap);
    // Stage-local preview rectangle for the overlays.
    let local = [preview[0] - stage[0], preview[1] - stage[1], preview[2], preview[3]];

    register_focus_stop(
        "photo-editor-close",
        i18n::t("common.close", props.locale),
        EditorAction::Cancel,
    );
    let close_focused = stop_focused(props, "photo-editor-close");
    let close = div()
        .id("photo-editor-close")
        .role(Role::Button)
        .aria_label(i18n::t("common.close", props.locale))
        .size(px(26.0))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(close_focused, |close| close.border_1().border_color(colors.focus_ring.gpui()))
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(icons::element_resting(Icon::X, icons::SIZE_CONTROL, colors.text_primary))
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, EditorAction::Cancel, cx);
        }));
    let title = div()
        .flex_none()
        .text_size(px(theme.type_scale.dialog_title))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors.text_primary.gpui())
        .child(i18n::t("editor.title", props.locale));
    // The HD toggle: native carries it in the editor's
    // top bar; the chip states the staged photo's quality
    // choice and its hint rides the accessibility
    // description.
    let hd_chip = editor_chip(
        theme,
        "photo-editor-hd".to_owned(),
        i18n::t("editor.hd", props.locale).to_owned(),
        props.hd,
        EditorAction::ToggleHd,
        stop_focused(props, "photo-editor-hd"),
        cx,
        on_action,
    )
    .aria_description(i18n::t("editor.hd_hint", props.locale));
    let actions = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap(px(theme.spacing.s2))
        .child(hd_chip)
        .child(editor_button(
            theme,
            "photo-editor-undo",
            i18n::t("editor.undo", props.locale).to_owned(),
            ButtonKind::Quiet,
            editor.can_undo(),
            EditorAction::Undo,
            stop_focused(props, "photo-editor-undo"),
            cx,
            on_action,
        ))
        .child(editor_button(
            theme,
            "photo-editor-redo",
            i18n::t("editor.redo", props.locale).to_owned(),
            ButtonKind::Quiet,
            editor.can_redo(),
            EditorAction::Redo,
            stop_focused(props, "photo-editor-redo"),
            cx,
            on_action,
        ))
        .child(editor_button(
            theme,
            "photo-editor-rotate",
            i18n::t("editor.rotate", props.locale).to_owned(),
            ButtonKind::Secondary,
            true,
            EditorAction::Rotate,
            stop_focused(props, "photo-editor-rotate"),
            cx,
            on_action,
        ))
        .child(editor_button(
            theme,
            "photo-editor-cancel",
            i18n::t("common.cancel", props.locale).to_owned(),
            ButtonKind::Quiet,
            true,
            EditorAction::Cancel,
            stop_focused(props, "photo-editor-cancel"),
            cx,
            on_action,
        ))
        .child(editor_button(
            theme,
            "photo-editor-apply",
            i18n::t("editor.apply", props.locale).to_owned(),
            ButtonKind::Primary,
            true,
            EditorAction::Apply,
            stop_focused(props, "photo-editor-apply"),
            cx,
            on_action,
        ));
    // The window can narrow to 320 pt, where close, title
    // and six actions cannot share one row: when the
    // painted widths do not fit one row the actions wrap
    // onto their own rows under the title instead of
    // clipping off the stage edge, at the height
    // `chrome_heights` allocated for that wrap.
    let toolbar = if !toolbar_one_row(props.window.0, props.locale) {
        div()
            .h(px(toolbar_h))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(theme.spacing.s2))
            .child(
                div()
                    .h(px(TOOLBAR_ROW_H))
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s2))
                    .child(close)
                    .child(title),
            )
            .child(actions)
    } else {
        div()
            .h(px(toolbar_h))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(theme.spacing.s2))
            .child(close)
            .child(title)
            .child(div().flex_1())
            .child(actions)
    };

    let tools = [
        (i18n::t("editor.tool_crop", props.locale), EditorTool::Crop),
        (i18n::t("editor.tool_pen", props.locale), EditorTool::Pen),
        (i18n::t("editor.tool_text", props.locale), EditorTool::Text),
        (i18n::t("editor.tool_sticker", props.locale), EditorTool::Sticker),
    ];
    let mut tool_row = div()
        .h(px(tool_row_h))
        .flex_none()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(theme.spacing.s2))
        .children(tools.into_iter().enumerate().map(|(index, (label, tool))| {
            editor_chip(
                theme,
                format!("photo-editor-tool-{index}"),
                label.to_owned(),
                editor.tool == tool,
                EditorAction::SelectTool(tool),
                stop_focused(props, &format!("photo-editor-tool-{index}")),
                cx,
                on_action,
            )
            .into_any_element()
        }));
    if editor.selected.is_some() {
        tool_row = tool_row.child(editor_button(
            theme,
            "photo-editor-delete-element",
            i18n::t("editor.delete_element", props.locale).to_owned(),
            ButtonKind::Quiet,
            true,
            EditorAction::DeleteSelected,
            stop_focused(props, "photo-editor-delete-element"),
            cx,
            on_action,
        ));
    }

    let image_part: AnyElement = match &editor.preview {
        Some(source) => img(source.clone())
            .w(px(local[2]))
            .h(px(local[3]))
            .object_fit(ObjectFit::Fill)
            .with_loading(move || {
                div().w(px(local[2])).h(px(local[3])).bg(colors.bg_tile.gpui()).into_any_element()
            })
            .with_fallback(move || {
                div().w(px(local[2])).h(px(local[3])).bg(colors.bg_tile.gpui()).into_any_element()
            })
            .into_any_element(),
        None => div()
            .w(px(local[2]))
            .h(px(local[3]))
            .bg(colors.bg_tile.gpui())
            .flex()
            .items_center()
            .justify_center()
            .child(icons::element_resting(Icon::Image, icons::SIZE_DISPLAY, colors.text_faint))
            .into_any_element(),
    };
    let mut stage_div = div()
        .id("photo-editor-stage")
        .relative()
        .flex_none()
        .w(px(stage[2]))
        .h(px(stage[3]))
        .overflow_hidden()
        .cursor(editor.stage_cursor())
        .child(
            div()
                .absolute()
                .left(px(local[0]))
                .top(px(local[1]))
                .w(px(local[2]))
                .h(px(local[3]))
                .child(image_part),
        );
    if editor.tool == EditorTool::Crop {
        stage_div = stage_div.children(crop_overlay(theme, local, editor.crop));
    }
    stage_div = stage_div.child(element_overlay(props, local));
    let stage_div = stage_div
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &gpui::MouseDownEvent, _window, cx| {
                // The egui stage interacts on the image
                // rect only: a press in the letterbox
                // around it starts nothing, while a drag
                // that began inside may travel out and
                // clamps (see `normalized_at`).
                let (x, y) = (f32::from(event.position.x), f32::from(event.position.y));
                if x >= preview[0]
                    && x <= preview[0] + preview[2]
                    && y >= preview[1]
                    && y <= preview[1] + preview[3]
                {
                    let at = normalized_at(preview, x, y);
                    on_action(this, EditorAction::StageDown(at), cx);
                }
                cx.stop_propagation();
            }),
        )
        .on_mouse_move(cx.listener(move |this, event: &gpui::MouseMoveEvent, _window, cx| {
            let (x, y) = (f32::from(event.position.x), f32::from(event.position.y));
            if event.pressed_button == Some(MouseButton::Left) {
                on_action(this, EditorAction::StageDrag(normalized_at(preview, x, y)), cx);
            } else {
                // Hover only names the cursor zone: inside
                // the preview the tool's cursor, in the
                // letterbox the arrow.
                let inside = x >= preview[0]
                    && x <= preview[0] + preview[2]
                    && y >= preview[1]
                    && y <= preview[1] + preview[3];
                let at = inside.then(|| normalized_at(preview, x, y));
                on_action(this, EditorAction::StageHover(at), cx);
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(move |this, _event: &gpui::MouseUpEvent, _window, cx| {
                on_action(this, EditorAction::StageUp, cx);
            }),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(move |this, _event: &gpui::MouseUpEvent, _window, cx| {
                on_action(this, EditorAction::StageUp, cx);
            }),
        );

    div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .bg(colors.bg_panel.gpui())
        .px(px(PAD_X))
        .py(px(PAD_Y))
        .flex()
        .flex_col()
        .child(toolbar)
        .child(div().h(px(gap)).flex_none())
        .child(tool_row)
        .child(div().h(px(gap)).flex_none())
        .child(
            div()
                .h(px(controls_h))
                .flex_none()
                .overflow_hidden()
                .flex()
                .items_center()
                .child(controls_row(props, cx, on_action)),
        )
        .child(div().h(px(gap)).flex_none())
        .child(stage_div)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bare_editor() -> PhotoEditor {
        PhotoEditor::new(1, ChatId(1), image::DynamicImage::new_rgb8(8, 8), Vec::new())
    }

    /// Sticker tiles announce by file stem, so two
    /// tiles never announce alike; a stemless path
    /// falls back to the tool name.
    #[test]
    fn sticker_tiles_announce_by_file_stem() {
        assert_eq!(sticker_label(Path::new("/packs/cats/wave.png"), Locale::En), "wave");
        assert_eq!(sticker_label(Path::new("/packs/cats/nod.png"), Locale::En), "nod");
        assert_eq!(sticker_label(Path::new("/"), Locale::En), "Sticker");
        assert_eq!(sticker_label(Path::new("/"), Locale::Id), "Stiker");
    }

    /// Placing a sticker and applying composites its
    /// pixels at the centre at the placed width, the
    /// seam the sticker tool and Apply share.
    #[test]
    fn placed_sticker_composites_into_the_edit() {
        let dir =
            std::env::temp_dir().join(format!("whatnext-sticker-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let sticker = dir.join("dot.png");
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            10,
            10,
            image::Rgba([255, 0, 0, 255]),
        ))
        .save(&sticker)
        .expect("save sticker");
        let mut editor = PhotoEditor::new(
            1,
            ChatId(1),
            image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
                100,
                100,
                image::Rgb([255, 255, 255]),
            )),
            vec![(sticker, 1.0)],
        );
        editor.place_sticker(0);
        assert_eq!(editor.selected, Some(0));
        assert!(!editor.is_noop());
        let bytes = editor.render_edited().expect("render");
        let decoded = image::load_from_memory(&bytes).expect("jpeg").to_rgb8();
        let center = decoded.get_pixel(50, 50);
        assert!(
            center[0] > 200 && center[1] < 80 && center[2] < 80,
            "the sticker stamps red at the centre: {center:?}"
        );
        let corner = decoded.get_pixel(2, 2);
        assert!(corner[0] > 200 && corner[1] > 200, "outside the sticker stays white");
        // Undo removes the placement whole.
        editor.undo();
        assert!(editor.elements.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The chrome anatomy is the egui family's: 40 pt
    /// toolbar buttons, 28 pt tool and controls chips,
    /// the Add button's 40 pt text row, and the stage
    /// below a 10 pt gap after the controls. Hover
    /// steps a dark fill toward white and a light fill
    /// toward black, core's derivation.
    #[test]
    fn chrome_anatomy_matches_the_egui_family() {
        assert_eq!(TOOLBAR_ROW_H, 40.0);
        assert_eq!(TOOL_ROW_H, 28.0);
        assert_eq!(CONTROLS_ROW_H, 28.0);
        assert_eq!(TEXT_CONTROLS_ROW_H, 40.0);
        let (toolbar, tool_row, controls) =
            chrome_heights(1440.0, EditorTool::Crop, Locale::En, false);
        assert_eq!((toolbar, tool_row, controls), (40.0, 28.0, 28.0));
        let stage = stage_rect((1440.0, 900.0), EditorTool::Crop, Locale::En, false, 10.0);
        assert_eq!(stage[1], PAD_Y + 40.0 + 10.0 + 28.0 + 10.0 + 28.0 + 10.0);
        let sum = |color: Color| {
            ((color.hex >> 16) & 0xff) + ((color.hex >> 8) & 0xff) + (color.hex & 0xff)
        };
        let dark = Color::opaque(0x14_4d37);
        assert_ne!(hover_step(dark), dark);
        assert!(sum(hover_step(dark)) > sum(dark), "a dark fill lightens on hover");
        // The accent itself is past the luminance
        // threshold, so Apply darkens on hover, core's
        // step for a light fill.
        let accent = Color::opaque(0x21_c063);
        assert!(sum(hover_step(accent)) < sum(accent), "the accent darkens on hover");
        let light = Color::opaque(0xff_ffff);
        assert!(sum(hover_step(light)) < sum(light), "a light fill darkens on hover");
    }

    #[test]
    fn sticker_stop_ids_name_their_tile_index() {
        assert_eq!(sticker_stop_index("photo-editor-sticker-0"), Some(0));
        assert_eq!(sticker_stop_index("photo-editor-sticker-12"), Some(12));
        assert_eq!(sticker_stop_index("photo-editor-close"), None);
        assert_eq!(sticker_stop_index("photo-editor-sticker-"), None);
    }

    #[test]
    fn editor_preview_fills_the_stage_on_the_binding_axis() {
        // Landscape photo on a wide stage: height binds.
        let disp = editor_preview_size((1024.0, 576.0), (1408.0, 760.0));
        assert!((disp.1 - 760.0).abs() < 0.01, "height fills the stage: {disp:?}");
        assert!((disp.0 / disp.1 - 1024.0 / 576.0).abs() < 0.001, "aspect kept: {disp:?}");
        // Portrait photo: height binds, width follows.
        let disp = editor_preview_size((576.0, 1024.0), (1408.0, 760.0));
        assert!((disp.1 - 760.0).abs() < 0.01, "portrait fills height: {disp:?}");
        assert!(disp.0 < 1408.0, "portrait stays inside the stage: {disp:?}");
        // A small photo scales up to the stage, like native.
        let disp = editor_preview_size((320.0, 240.0), (800.0, 800.0));
        assert_eq!(disp, (800.0, 600.0));
        // Degenerate inputs paint nothing.
        assert_eq!(editor_preview_size((0.0, 0.0), (800.0, 800.0)), (0.0, 0.0));
        assert_eq!(editor_preview_size((320.0, 240.0), (0.0, 0.0)), (0.0, 0.0));
    }

    /// Undo and redo restore turns the image by the
    /// clockwise difference, wrapping past a full turn.
    #[test]
    fn quarter_turns_wrap_clockwise() {
        assert_eq!(quarter_turns(0, 0), 0);
        assert_eq!(quarter_turns(0, 1), 1);
        assert_eq!(quarter_turns(1, 0), 3);
        assert_eq!(quarter_turns(3, 1), 2);
    }

    /// A crop turns with the image: four quarter turns
    /// land back on the original rectangle, and one turn
    /// maps a top-left crop to the top-right of the
    /// turned frame.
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

    /// Apply with no pixel edit is a no-op (the staged
    /// file is kept as is); any crop, element or net
    /// rotation makes it a real edit.
    #[test]
    fn untouched_editor_applies_as_noop() {
        let mut editor = bare_editor();
        assert!(editor.is_noop());
        editor.aspect = CropAspect::Square;
        assert!(editor.is_noop(), "a preset alone edits no pixels");
        editor.crop = [0.1, 0.0, 1.0, 1.0];
        assert!(!editor.is_noop(), "a crop is an edit");
        editor.crop = [0.0, 0.0, 1.0, 1.0];
        editor.rotations = 1;
        assert!(!editor.is_noop(), "a quarter turn is an edit");
        editor.rotations = 4;
        assert!(editor.is_noop(), "a full turn is back to the original");
        editor.elements.push(OverlayElement::Stroke {
            points: vec![[0.5, 0.5]],
            color: [255, 0, 0],
            width: 0.012,
        });
        assert!(!editor.is_noop(), "an element is an edit");
    }

    /// Placing text clears the draft, so Add or Enter
    /// again cannot stamp a duplicate; a blank draft is
    /// refused without an undo snapshot.
    #[test]
    fn placing_text_clears_the_draft() {
        let mut editor = bare_editor();
        editor.text_draft = "  hello  ".to_owned();
        assert!(editor.add_text());
        assert_eq!(editor.elements.len(), 1);
        assert!(editor.text_draft.is_empty(), "draft cleared after placing");
        assert_eq!(editor.selected, Some(0));
        assert_eq!(editor.undo.len(), 1, "one snapshot for the placement");
        assert!(!editor.add_text(), "blank draft places nothing");
        assert_eq!(editor.elements.len(), 1, "no duplicate stamp");
        assert_eq!(editor.undo.len(), 1, "no snapshot for a refused add");
        editor.text_draft = "   ".to_owned();
        assert!(!editor.add_text(), "whitespace-only is blank");
    }

    /// The undo history is bounded: past the limit the
    /// oldest snapshot falls off, and a fresh edit still
    /// invalidates redo.
    #[test]
    fn undo_history_stays_bounded() {
        let mut editor = bare_editor();
        for turn in 0..EDITOR_UNDO_LIMIT + 10 {
            editor.crop = [turn as f32 / 1000.0, 0.0, 1.0, 1.0];
            editor.push_undo();
        }
        assert_eq!(editor.undo.len(), EDITOR_UNDO_LIMIT);
        let oldest = editor.undo.first().expect("history kept");
        assert!(
            (oldest.crop[0] - 0.010).abs() < 1e-6,
            "the ten oldest snapshots fell off: {:?}",
            oldest.crop
        );
        editor.redo.push(editor.snapshot());
        editor.push_undo();
        assert!(editor.redo.is_empty(), "a fresh edit invalidates redo");
    }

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
    /// a stroke drawn over the right half, cropped to
    /// that half, lands on the cropped frame's own
    /// pixels.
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
        assert!(element_hit(&elements[0], [0.5, 0.25], 0.5));
        assert!(!element_hit(&elements[0], [0.05, 0.95], 0.5));
        move_element(&mut elements[0], [2.0, -2.0]);
        let OverlayElement::Text { center, .. } = &elements[0] else { panic!("text") };
        assert_eq!(*center, [1.0, 0.0], "moving clamps inside the frame");
    }

    /// A corner drag travels the accumulated pointer
    /// distance from the drag-start rectangle, and an
    /// aspect lock reshapes around the fixed corner only:
    /// dragging the bottom-right corner of a square crop
    /// on a square image keeps the top-left corner put,
    /// and dragging the top-left keeps the bottom-right.
    #[test]
    fn crop_corner_drag_keeps_the_fixed_corner() {
        let start = [0.25, 0.25, 0.75, 0.75];
        // Fixed top-left, moving bottom-right by (0.1, 0.3):
        // the square lock takes the height from the width.
        let next = crop_drag_rect(
            CropMode::FixedTopLeft,
            start,
            [0.0, 0.0],
            [0.1, 0.3],
            Some(1.0),
            (1000, 1000),
        );
        assert_eq!(next[0], 0.25, "fixed left edge stays: {next:?}");
        assert_eq!(next[1], 0.25, "fixed top edge stays: {next:?}");
        assert!((next[2] - 0.85).abs() < 1e-6, "{next:?}");
        assert!((next[3] - 0.85).abs() < 1e-6, "square lock: {next:?}");
        // Fixed bottom-right, moving top-left by (-0.1, -0.3).
        let next = crop_drag_rect(
            CropMode::FixedBottomRight,
            start,
            [0.0, 0.0],
            [-0.1, -0.3],
            Some(1.0),
            (1000, 1000),
        );
        assert_eq!(next[2], 0.75, "fixed right edge stays: {next:?}");
        assert_eq!(next[3], 0.75, "fixed bottom edge stays: {next:?}");
        assert!((next[0] - 0.15).abs() < 1e-6, "{next:?}");
        assert!((next[1] - 0.15).abs() < 1e-6, "square lock: {next:?}");
        // Edge drag, free aspect: only the dragged side
        // moves, the fixed edge and the other axis stay.
        let next =
            crop_drag_rect(CropMode::FixedRight, start, [0.0, 0.0], [0.1, 0.3], None, (1000, 1000));
        assert_eq!(next, [0.35, 0.25, 0.75, 0.75], "left edge follows x only: {next:?}");
        let next =
            crop_drag_rect(CropMode::FixedTop, start, [0.0, 0.0], [0.3, 0.1], None, (1000, 1000));
        assert_eq!(next, [0.25, 0.25, 0.75, 0.85], "bottom edge follows y only: {next:?}");
        // Edge drag under a square lock: the fixed edge
        // stays and the other axis grows around the centre.
        let next = crop_drag_rect(
            CropMode::FixedLeft,
            start,
            [0.0, 0.0],
            [0.1, 0.0],
            Some(1.0),
            (1000, 1000),
        );
        assert_eq!(next[0], 0.25, "fixed left edge stays: {next:?}");
        assert!((next[2] - 0.85).abs() < 1e-6, "{next:?}");
        assert!((next[1] - 0.2).abs() < 1e-6 && (next[3] - 0.8).abs() < 1e-6, "centred: {next:?}");
        // Free aspect: both moving edges follow the pointer.
        let next = crop_drag_rect(
            CropMode::FixedTopLeft,
            start,
            [0.0, 0.0],
            [0.1, 0.05],
            None,
            (1000, 500),
        );
        assert_eq!(next, [0.25, 0.25, 0.85, 0.8]);
    }

    /// The selection outline extent follows the element:
    /// long text outlines wider than short text, a sticker
    /// outlines its own width, and a stroke has no
    /// outline.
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
        let short_half = element_half_extent(&short, 1.0).expect("text extent");
        let long_half = element_half_extent(&long, 1.0).expect("text extent");
        assert!(long_half[0] > short_half[0] * 2.0, "{short_half:?} vs {long_half:?}");
        assert_eq!(short_half[1], 0.08);
        // A portrait sticker (aspect 2) on a landscape
        // image (aspect 2) outlines taller than wide: the
        // rectangle the composite stamps, not a square.
        let sticker = OverlayElement::Sticker {
            path: PathBuf::from("s.webp"),
            center: [0.5, 0.5],
            width: 0.3,
            aspect: 2.0,
        };
        assert_eq!(element_half_extent(&sticker, 2.0), Some([0.15, 0.6]));
        let stroke =
            OverlayElement::Stroke { points: vec![[0.5, 0.5]], color: [255, 0, 0], width: 0.012 };
        assert_eq!(element_half_extent(&stroke, 1.0), None);
    }

    /// The press decides the crop mode by zone, on the
    /// same corner reach the egui overlay uses.
    #[test]
    fn crop_press_names_its_drag_mode() {
        let crop = [0.2, 0.2, 0.8, 0.8];
        assert_eq!(crop_mode_at(crop, [0.2, 0.2]), CropMode::FixedBottomRight);
        assert_eq!(crop_mode_at(crop, [0.8, 0.2]), CropMode::FixedBottomLeft);
        assert_eq!(crop_mode_at(crop, [0.2, 0.5]), CropMode::FixedRight);
        assert_eq!(crop_mode_at(crop, [0.5, 0.8]), CropMode::FixedTop);
        assert_eq!(crop_mode_at(crop, [0.5, 0.5]), CropMode::Move);
        assert_eq!(crop_mode_at(crop, [0.05, 0.5]), CropMode::New);
    }

    /// A stage drag session: crop press, travel and
    /// release reshape once and record one undo snapshot;
    /// undo restores the full frame.
    #[test]
    fn stage_crop_drag_is_one_undo_step() {
        let mut editor =
            PhotoEditor::new(1, ChatId(1), image::DynamicImage::new_rgb8(100, 100), Vec::new());
        // The press lands on the top-left corner, so the
        // bottom-right corner is fixed and the top-left
        // corner follows the pointer.
        editor.stage_down([0.0, 0.0]);
        editor.stage_drag([0.5, 0.5]);
        editor.stage_up();
        assert_eq!(editor.crop, [0.5, 0.5, 1.0, 1.0]);
        assert_eq!(editor.undo.len(), 1);
        editor.undo();
        assert_eq!(editor.crop, [0.0, 0.0, 1.0, 1.0]);
        editor.redo();
        assert_eq!(editor.crop, [0.5, 0.5, 1.0, 1.0]);
    }

    /// The pen stamps a dot on a tap and extends on
    /// travel; the whole stroke is one undo step.
    #[test]
    fn pen_tap_stamps_and_drag_extends() {
        let mut editor = bare_editor();
        editor.select_tool(EditorTool::Pen);
        editor.stage_down([0.5, 0.5]);
        editor.stage_up();
        assert_eq!(editor.elements.len(), 1);
        let OverlayElement::Stroke { points, .. } = &editor.elements[0] else { panic!("stroke") };
        assert_eq!(points.len(), 1, "a tap is one dot");
        editor.stage_down([0.1, 0.1]);
        editor.stage_drag([0.3, 0.3]);
        editor.stage_drag([0.3005, 0.3005]);
        editor.stage_drag([0.6, 0.6]);
        editor.stage_up();
        let OverlayElement::Stroke { points, .. } = &editor.elements[1] else { panic!("stroke") };
        assert_eq!(points.len(), 3, "sub-threshold travel adds no point: {points:?}");
        assert_eq!(editor.undo.len(), 2, "one snapshot per stroke");
    }

    /// Standard quality caps the long side and re-encodes
    /// JPEG; undecodable bytes answer None so the caller
    /// sends the original.
    #[test]
    fn standard_quality_caps_and_reencodes() {
        let big = image::DynamicImage::new_rgb8(3200, 800);
        let mut png = std::io::Cursor::new(Vec::new());
        big.write_to(&mut png, image::ImageFormat::Png).expect("encode");
        let out = standard_photo_bytes(&png.into_inner()).expect("transforms");
        let decoded = image::load_from_memory(&out).expect("jpeg decodes");
        assert_eq!((decoded.width(), decoded.height()), (1600, 400));
        assert!(standard_photo_bytes(b"not an image").is_none());
    }

    /// A plain click never dirties undo or clears redo:
    /// touching the crop frame and selecting an element
    /// record no snapshot, the egui drag_started rule.
    /// The first real travel records exactly one.
    #[test]
    fn plain_clicks_record_no_snapshot() {
        let mut editor =
            PhotoEditor::new(1, ChatId(1), image::DynamicImage::new_rgb8(100, 100), Vec::new());
        editor.rotate();
        editor.undo();
        assert!(editor.can_redo(), "redo stands after the undo");
        // Crop click, no travel.
        editor.stage_down([0.5, 0.5]);
        editor.stage_up();
        assert!(editor.undo.is_empty(), "crop click records nothing");
        assert!(editor.can_redo(), "crop click keeps redo");
        // Element selection click, no travel.
        editor.text_draft = "hi".to_owned();
        assert!(editor.add_text());
        editor.undo();
        assert!(editor.can_redo());
        editor.select_tool(EditorTool::Text);
        editor.stage_down([0.5, 0.5]);
        editor.stage_up();
        assert!(editor.undo.is_empty(), "selection click records nothing");
        assert!(editor.can_redo(), "selection click keeps redo");
        // Real travel: one snapshot for the whole drag.
        editor.redo();
        editor.select_tool(EditorTool::Crop);
        editor.stage_down([0.0, 0.0]);
        editor.stage_drag([0.2, 0.2]);
        editor.stage_drag([0.3, 0.3]);
        editor.stage_up();
        assert_eq!(editor.undo.len(), 2, "placement plus one crop drag snapshot");
        assert!(!editor.can_redo(), "a real edit clears redo");
    }

    /// At the 320 pt minimum window every chrome row the
    /// flex wrap paints is allocated: the toolbar actions
    /// wrap to two rows under the title, the text tool's
    /// controls take four rows (palette, sizes, field,
    /// Add) so Add is never clipped, and the stage below
    /// still stands inside the window.
    #[test]
    fn chrome_at_minimum_width_allocates_every_wrapped_row() {
        for locale in [Locale::En, Locale::Id] {
            let (toolbar, tool_row, crop) = chrome_heights(320.0, EditorTool::Crop, locale, false);
            assert_eq!(
                toolbar,
                TOOLBAR_ROW_H + 8.0 + 2.0 * TOOLBAR_ROW_H + 8.0,
                "title row plus two action rows: {locale:?}"
            );
            assert!(
                tool_row >= TOOL_ROW_H,
                "tool chips allocate their wrap: {locale:?} {tool_row}"
            );
            assert_eq!(crop, 2.0 * CONTROLS_ROW_H + 8.0, "aspects wrap to two: {locale:?}");
            let (_, _, pen) = chrome_heights(320.0, EditorTool::Pen, locale, false);
            assert_eq!(pen, 2.0 * CONTROLS_ROW_H + 8.0, "palette then sizes: {locale:?}");
            let (_, _, text) = chrome_heights(320.0, EditorTool::Text, locale, false);
            assert_eq!(
                text,
                4.0 * TEXT_CONTROLS_ROW_H + 24.0,
                "palette, sizes, field and Add each get a row: {locale:?}"
            );
            let stage = stage_rect((320.0, 900.0), EditorTool::Text, locale, false, 10.0);
            assert!(stage[3] > 0.0, "stage stands below the chrome: {stage:?}");
            assert_eq!(stage[2], 288.0, "stage spans the padded width");
            // A selected element raises the tool row to
            // the Delete button's height.
            let (_, tool_row, _) = chrome_heights(320.0, EditorTool::Text, locale, true);
            assert!(tool_row >= TOOLBAR_ROW_H, "delete button fits its row: {tool_row}");
        }
        // Wide windows keep the single-row toolbar.
        assert!(toolbar_one_row(1440.0, Locale::En));
        assert!(!toolbar_one_row(320.0, Locale::En));
    }

    /// The stage cursor names the drag a press would
    /// start, per tool and zone, the egui editor_cursor
    /// table.
    #[test]
    fn stage_cursor_names_the_drag_per_tool_and_zone() {
        let mut editor =
            PhotoEditor::new(1, ChatId(1), image::DynamicImage::new_rgb8(100, 100), Vec::new());
        editor.crop = [0.2, 0.2, 0.8, 0.8];
        let at = |editor: &mut PhotoEditor, point: Option<[f32; 2]>| {
            editor.stage_hover(point);
            editor.stage_cursor()
        };
        assert_eq!(at(&mut editor, Some([0.2, 0.2])), CursorStyle::ResizeUpLeftDownRight);
        assert_eq!(at(&mut editor, Some([0.8, 0.2])), CursorStyle::ResizeUpRightDownLeft);
        assert_eq!(at(&mut editor, Some([0.2, 0.5])), CursorStyle::ResizeLeftRight);
        assert_eq!(at(&mut editor, Some([0.5, 0.8])), CursorStyle::ResizeUpDown);
        assert_eq!(at(&mut editor, Some([0.5, 0.5])), CursorStyle::OpenHand);
        assert_eq!(at(&mut editor, Some([0.05, 0.5])), CursorStyle::Crosshair);
        assert_eq!(at(&mut editor, None), CursorStyle::Arrow, "letterbox rests");
        editor.select_tool(EditorTool::Pen);
        assert_eq!(at(&mut editor, Some([0.5, 0.5])), CursorStyle::Crosshair);
        editor.text_draft = "hi".to_owned();
        assert!(editor.add_text());
        editor.select_tool(EditorTool::Text);
        assert_eq!(at(&mut editor, Some([0.5, 0.5])), CursorStyle::OpenHand);
        assert_eq!(at(&mut editor, Some([0.05, 0.05])), CursorStyle::Arrow);
        editor.stage_down([0.5, 0.5]);
        assert_eq!(editor.stage_cursor(), CursorStyle::ClosedHand, "dragging grabs");
        editor.stage_up();
    }

    /// Pasted temp names never collide within one second,
    /// and only app-owned paths are discarded or swept.
    #[test]
    fn pasted_temp_lifecycle_stays_inside_the_pasted_dir() {
        let dir = std::env::temp_dir().join(format!("whatnext-editor-test-{}", std::process::id()));
        let pasted = pasted_dir_in(&dir);
        std::fs::create_dir_all(&pasted).expect("mkdir");
        let first = pasted_image_path_in(&pasted, 1_700_000_000);
        let second = pasted_image_path_in(&pasted, 1_700_000_000);
        assert_ne!(first, second, "same-second pastes never share a path");
        std::fs::write(&first, b"x").expect("write");
        let picked = dir.join("holiday.png");
        std::fs::write(&picked, b"x").expect("write");
        let legacy = dir.join("pasted-1-2-3.png");
        std::fs::write(&legacy, b"x").expect("write");
        discard_pasted_temp(&picked, &dir);
        assert!(picked.exists(), "a picked file is never discarded");
        discard_pasted_temp(&first, &dir);
        assert!(!first.exists(), "a pasted temp is discarded");
        sweep_stale_pasted_images(&dir);
        assert!(!legacy.exists(), "the legacy root pattern is swept");
        assert!(picked.exists(), "the sweep touches nothing else");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! In-chat search state, and the photo editor state.

use super::*;

/// The in-chat search session: the WA Web strip under the
/// conversation header (query field, match count, previous
/// and next arrows, close), stepping through the open
/// chat's matches with the session staying open.
#[derive(Default)]
pub(crate) struct ChatSearch {
    /// Whether the strip is open.
    pub(crate) open: bool,
    /// The query as typed.
    pub(crate) query: String,
    /// The cache key the match list was computed for: (query,
    /// conversation length, first id, last id, content fold).
    /// A changed key recomputes the matches; an unchanged one
    /// reuses them. The fold covers body and the deleted flag,
    /// the fields the matcher reads that an in-place edit or
    /// revoke changes without moving any other key part.
    pub(crate) cache_key: (String, usize, u64, u64, u64),
    /// Matching message ids in conversation order.
    pub(crate) matches: Vec<u64>,
    /// The match the strip currently stands on, an index
    /// into `matches`: typing lands on the newest match, the
    /// arrows step it, clamped at both ends.
    pub(crate) current: Option<usize>,
    /// The query field takes focus on the next draw (armed
    /// wherever the strip opens).
    pub(crate) focus_armed: bool,
    /// The chat the session belongs to: the strip resets
    /// itself when the open chat changes (a search is a
    /// per-chat session, never carried across chats).
    pub(crate) chat_id: u64,
}

/// The photo editor's aspect presets (section 25). `Free`
/// leaves the crop rectangle's corners independent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum CropAspect {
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
    pub(crate) fn ratio(self, image_aspect: f32) -> Option<f32> {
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

/// The photo editor session (section 25): one staged photo
/// being cropped and rotated before it is sent. The working
/// image is the decoded source with rotations already
/// applied; the crop rectangle lives in normalized
/// coordinates over it.
pub(crate) struct PhotoEditor {
    /// Index of the staged item being edited (composer staged
    /// list of the chat the editor was opened from).
    pub(crate) staged_index: usize,
    /// The chat the staged item belongs to.
    pub(crate) chat_id: u64,
    /// The working image (rotations applied).
    pub(crate) image: image::DynamicImage,
    /// The working image's preview texture, rebuilt whenever
    /// the image changes (a rotation).
    pub(crate) texture: Option<egui::TextureHandle>,
    /// The crop rectangle: normalized (x0, y0, x1, y1) over
    /// the working image.
    pub(crate) crop: [f32; 4],
    /// The active aspect preset.
    pub(crate) aspect: CropAspect,
    /// Quarter turns applied to the working image so far,
    /// modulo 4: undo and redo restore a snapshot by turning
    /// the image the difference, never by re-decoding.
    pub(crate) rotations: u8,
    /// Snapshots taken before each edit (crop drag, aspect
    /// change, rotate), oldest first: the undo stack.
    pub(crate) undo: Vec<EditorSnapshot>,
    /// Snapshots undone and not yet redone or invalidated by
    /// a fresh edit: the redo stack.
    pub(crate) redo: Vec<EditorSnapshot>,
    /// The active editor tool (RIF-196 slice 2).
    pub(crate) tool: EditorTool,
    /// Overlay elements (pen strokes, text, stickers) in
    /// normalized coordinates over the working image, in
    /// paint order. They composite into the applied JPEG.
    pub(crate) elements: Vec<OverlayElement>,
    /// The selected overlay element, for moving and
    /// deleting; `None` when nothing is selected.
    pub(crate) selected: Option<usize>,
    /// The active overlay colour (pen and text), RGB.
    pub(crate) color: [u8; 3],
    /// Pen width as a fraction of the image width.
    pub(crate) pen_width: f32,
    /// The text tool's draft, placed on Add.
    pub(crate) text_draft: String,
    /// Text height as a fraction of the image height.
    pub(crate) text_size: f32,
    /// Sticker files offered by the sticker tool, read once
    /// when the editor opens (the local packs, the same set
    /// the composer picker offers).
    pub(crate) sticker_files: Vec<std::path::PathBuf>,
    /// Preview textures for sticker files, decoded lazily
    /// and cached by path for the editor session.
    pub(crate) sticker_textures: Vec<(std::path::PathBuf, egui::TextureHandle)>,
}

/// The photo editor's tools (RIF-196 slice 2), in native
/// toolbar order after crop: pen, text, sticker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum EditorTool {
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
pub(crate) enum OverlayElement {
    /// A freehand pen stroke: polyline points, colour, and
    /// width as a fraction of the image width.
    Stroke { points: Vec<[f32; 2]>, color: [u8; 3], width: f32 },
    /// Placed text: centre, colour, and cap height as a
    /// fraction of the image height.
    Text { text: String, center: [f32; 2], color: [u8; 3], size: f32 },
    /// A placed sticker image: its file, centre, and width
    /// as a fraction of the image width.
    Sticker { path: std::path::PathBuf, center: [f32; 2], width: f32 },
}

/// One restorable editor state: the crop, the aspect preset,
/// the working image's quarter turns and the overlay
/// elements when it was taken.
#[derive(Clone)]
pub(crate) struct EditorSnapshot {
    pub(crate) crop: [f32; 4],
    pub(crate) aspect: CropAspect,
    pub(crate) rotations: u8,
    pub(crate) elements: Vec<OverlayElement>,
}

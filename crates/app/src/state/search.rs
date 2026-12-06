//! Global and in-chat search state, and the photo editor state.

use super::*;

/// One global message-search result (design standard section
/// 25): a message in some chat whose visible text matched the
/// chat list's search query.
pub(crate) struct GlobalHit {
    /// The chat the message belongs to (app chat id).
    pub(crate) chat_id: u64,
    /// The message's app id, for the stream locate.
    pub(crate) msg_id: u64,
    /// The chat's display title.
    pub(crate) chat_title: String,
    /// The sender's display name (`None` for own messages).
    pub(crate) sender: Option<String>,
    /// The matched text, windowed around the match.
    pub(crate) snippet: String,
    /// The result's date line (chat-list date language).
    pub(crate) when: String,
}

/// The chat list's global message search: results are cached
/// against the exact query string and recomputed only when it
/// changes, never per frame.
#[derive(Default)]
pub(crate) struct GlobalSearch {
    /// The query the cached hits belong to.
    pub(crate) query: String,
    /// The stamp of the inputs the cached hits were
    /// computed from: the archive's content
    /// revision and the roster's lock/title fold in live
    /// mode, the per-chat message folds in demo mode. A
    /// matching query with a moved stamp recomputes.
    pub(crate) stamp: u64,
    /// The cached hits, newest first.
    pub(crate) hits: Vec<GlobalHit>,
    /// Whether more hits exist beyond the shown cap.
    pub(crate) capped: bool,
}

/// The in-chat search session (section 25): the Cari Pesan
/// panel in the conversation's dock slot, listing the open
/// chat's matches grouped by day.
#[derive(Default)]
pub(crate) struct ChatSearch {
    /// Whether the panel is open.
    pub(crate) open: bool,
    /// The query as typed.
    pub(crate) query: String,
    /// The calendar date picker is open inside the panel.
    pub(crate) cal_open: bool,
    /// The month the calendar shows (year and month; the
    /// month is 0 until the picker first opens and seeds it
    /// from the current month).
    pub(crate) cal_year: i64,
    /// See [`ChatSearch::cal_year`].
    pub(crate) cal_month: u32,
    /// The cache key the match list was computed for: (query,
    /// conversation length, first id, last id, content fold).
    /// A changed key recomputes the matches; an unchanged one
    /// reuses them. The fold covers body and the deleted flag,
    /// the fields the matcher reads that an in-place edit or
    /// revoke changes without moving any other key part.
    pub(crate) cache_key: (String, usize, u64, u64, u64),
    /// Matching message ids in conversation order.
    pub(crate) matches: Vec<u64>,
    /// The day groups the results list paints, built from
    /// `matches`: rebuilt only when the key below or the
    /// day moves, so a broad search does not regroup (and
    /// re-clone every hit's sender and text) on every
    /// frame.
    pub(crate) groups: Vec<(i64, Vec<SearchHit>)>,
    /// The (cache key, day) `groups` were built under:
    /// day ordinals are relative to the current day, so
    /// the day is part of the key.
    pub(crate) groups_key: ((String, usize, u64, u64, u64), i64),
    /// The query field takes focus on the next draw (armed
    /// wherever the panel opens).
    pub(crate) focus_armed: bool,
    /// The chat the session belongs to: the panel resets
    /// itself when the open chat changes (a search is a
    /// per-chat session, never carried across chats).
    pub(crate) chat_id: u64,
    /// The dock slot is showing this panel's content: set when
    /// the panel opens and held while the slot glides shut
    /// after `open` clears, so the closing panel renders this
    /// content (intents discarded) instead of snapping to the
    /// profile dock or blank. Cleared by the conversation
    /// draw once the slot has fully closed, or when the
    /// profile dock takes the slot.
    pub(crate) in_dock: bool,
}

/// One in-chat search hit, snapshotted out of the
/// conversation so the results list can render without
/// holding the borrow.
pub(crate) struct SearchHit {
    pub(crate) id: u64,
    /// The sender's display name in a group (None for my own
    /// messages and direct chats render no name line anyway).
    pub(crate) sender: Option<String>,
    /// The text the matcher matched on (body, media caption
    /// or document name).
    pub(crate) text: String,
    pub(crate) delivery: Option<core::model::Delivery>,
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
}

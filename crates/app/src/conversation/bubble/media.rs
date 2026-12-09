//! Media bubble geometry and painters: photo, video,
//! sticker, document, audio, view-once, carousel and album.

use super::*;
use crate::theme::rgb;
use core::model::{Message, MessageKind};
use core::theme::Tokens;
use eframe::egui::{self, Align, Color32, CornerRadius, FontId, Layout, Pos2, Rect, Vec2};

/// The most carousel cards a bubble paints, and the most
/// buttons one card paints: every card and button the payload
/// carries, up to caps that keep a hostile or malformed
/// payload from growing a bubble without bound. Cards lay
/// out two per row, the width a bubble has.
pub(super) const CAROUSEL_MAX_CARDS: usize = 10;
pub(super) const CAROUSEL_MAX_BUTTONS_PER_CARD: usize = 10;
pub(super) const CAROUSEL_CARDS_PER_ROW: usize = 2;

/// The carousel cards' uniform height: the tallest card's
/// content at the cards' fixed text width (title, body and
/// the button block), floored at the 118 px the cards have
/// always taken so short content keeps its exact geometry.
/// The heights come from real galleys: the fixed height let
/// a wrapped title paint over the body and a wrapped body
/// paint over the buttons.
pub(super) fn carousel_card_h(
    ui: &egui::Ui,
    cards: &[core::model::CarouselCard],
    text_color: Color32,
    secondary: Color32,
) -> f32 {
    let mut block_max = 0.0_f32;
    for card in cards.iter().take(CAROUSEL_MAX_CARDS) {
        block_max =
            block_max.max(carousel_block_h(card.buttons.len().min(CAROUSEL_MAX_BUTTONS_PER_CARD)));
    }
    let mut card_h = 118.0_f32;
    for card in cards.iter().take(CAROUSEL_MAX_CARDS) {
        let title_h = if card.title.is_empty() {
            0.0
        } else {
            layout_text(ui, &card.title, FontId::proportional(12.0), text_color, 134.0).size().y
        };
        let body_h = if card.body.is_empty() {
            0.0
        } else {
            layout_text(ui, &card.body, FontId::proportional(12.0), secondary, 134.0).size().y
        };
        // The body starts at the fixed +27 offset, pushed
        // down by however far the title wrapped past its
        // first line; the button block (uniform across the
        // row, anchored to the card's bottom) follows with
        // a 6 px gap and a 2 px bottom margin.
        let need = 27.0 + (title_h - 16.0).max(0.0) + body_h + 6.0 + block_max + 2.0;
        card_h = card_h.max(need);
    }
    card_h
}

/// The carousel button block's height for `n` painted
/// buttons (chips of 15 px with 2 px gaps), shared by the
/// measure helper and the paint pass.
pub(super) fn carousel_block_h(n: usize) -> f32 {
    if n == 0 {
        0.0
    } else {
        n as f32 * 15.0 + (n - 1) as f32 * 2.0
    }
}

/// The tallest a photo or video tile may stand: a tile
/// taller than this narrows instead of growing, so a portrait
/// photo keeps its own aspect instead of squashing into the
/// cap .
pub(super) const PHOTO_TILE_MAX_H: f32 = 340.0;

/// A photo or video tile's size at width `max_w`: the photo's
/// own aspect, fitted inside (`max_w`, `PHOTO_TILE_MAX_H`).
/// A portrait tile narrows (its bubble narrows with it)
/// instead of squashing into the height cap, and an ultra-wide
/// tile is an honest short strip, never lifted by a height
/// floor. With no known aspect the tile keeps the long-standing
/// 300 by 200 card proportion until the bytes land.
pub(crate) fn photo_tile_size(aspect: Option<f32>, max_w: f32) -> Vec2 {
    match aspect {
        Some(a) if a > 0.05 && a < 20.0 => {
            let mut w = max_w;
            let mut h = w / a;
            if h > PHOTO_TILE_MAX_H {
                h = PHOTO_TILE_MAX_H;
                w = h * a;
            }
            Vec2::new(w, h)
        }
        _ => Vec2::new(max_w, PHOTO_TILE_FALLBACK_H),
    }
}

/// Tile height when a photo's aspect is unknown: the
/// long-standing 300 by 200 card proportion's height.
pub(super) const PHOTO_TILE_FALLBACK_H: f32 = 200.0;

/// The play disc and duration chip a video tile paints, sized
/// to stay inside the tile. An ultra-wide frame is an honest
/// short strip (300 by 20 at a 15:1 aspect): the
/// full-size 44 px disc and the chip anchored 22 px above the
/// tile's bottom both spilled over the caption below it. The
/// controls shrink and clamp inside the strip instead; the
/// tile itself keeps its source aspect, with no height floor
/// restored. At ordinary heights the geometry is unchanged:
/// a 22 px disc radius, the control-size glyph, and a 16 px
/// chip 6 px above the tile's bottom.
pub(super) struct VideoTileControls {
    pub(super) disc_r: f32,
    pub(super) glyph: f32,
    pub(super) chip: Rect,
}

pub(super) fn video_tile_controls(tile: Rect, chip_w: f32) -> VideoTileControls {
    let disc_r = 22.0_f32.min((tile.height() / 2.0 - 2.0).max(0.0));
    let glyph = crate::icons::SIZE_CONTROL * disc_r / 22.0;
    let chip_h = 16.0_f32.min((tile.height() - 4.0).max(0.0));
    let max_offset = (tile.height() - 2.0 - chip_h).max(0.0);
    let offset = (tile.height() - 22.0).clamp(2.0_f32.min(max_offset), max_offset);
    let chip = Rect::from_min_size(
        Pos2::new(tile.left() + 6.0, tile.top() + offset),
        Vec2::new(chip_w.min((tile.width() - 12.0).max(0.0)), chip_h),
    );
    VideoTileControls { disc_r, glyph, chip }
}

/// The cover-crop UV window for painting a texture of size
/// `tex_size` into a cell of size `cell`: the texture fills
/// the cell and its overflow is cropped symmetrically, so the
/// image is never stretched out of its own proportions.
pub(super) fn cover_uv(cell: Vec2, tex_size: Vec2) -> Rect {
    let tex_aspect = tex_size.x / tex_size.y.max(1.0);
    let cell_aspect = cell.x / cell.y.max(1.0);
    if tex_aspect > cell_aspect {
        let w = cell_aspect / tex_aspect;
        let x0 = (1.0 - w) / 2.0;
        Rect::from_min_max(Pos2::new(x0, 0.0), Pos2::new(x0 + w, 1.0))
    } else {
        let h = tex_aspect / cell_aspect;
        let y0 = (1.0 - h) / 2.0;
        Rect::from_min_max(Pos2::new(0.0, y0), Pos2::new(1.0, y0 + h))
    }
}

/// A sticker's paint size: its longest side capped at 160 px
/// with its own aspect kept; a square 140 px until the sticker
/// is decoded and its aspect is known.
pub(crate) fn sticker_dims(aspect: Option<f32>) -> (f32, f32) {
    match aspect {
        Some(a) if a > 0.05 && a < 20.0 => {
            if a >= 1.0 {
                (160.0, 160.0 / a)
            } else {
                (160.0 * a, 160.0)
            }
        }
        _ => (140.0, 140.0),
    }
}

/// Media state a bubble needs from the app: the demo photo texture and
/// this message's voice playback snapshot.
#[derive(Clone, Default)]
pub(crate) struct MediaCtx {
    /// Demo photo texture id, once created.
    pub(crate) photo: Option<egui::TextureId>,
    /// This message's own photo texture id, when the photo came
    /// from disk and its pixels were decoded; wins over the demo
    /// photo.
    pub(crate) own_photo: Option<egui::TextureId>,
    /// What this message's photo tile may honestly show (real
    /// bytes, the demo fixture, or a fetch state). Decided by the
    /// app, identical for the bubble, the album grid and the
    /// viewer.
    pub(crate) photo_tile: crate::media::PhotoTile,
    /// The photo's wire thumbnail, decoded: the photo itself at
    /// preview fidelity, painted while the full bytes load.
    pub(crate) photo_thumb: Option<egui::TextureId>,
    /// Aspect ratio (width over height) of the best image this
    /// tile can show: the decoded photo when present, else its
    /// thumbnail. The tile sizes itself from it instead of a
    /// fixed card geometry. For a sticker, the sticker's own
    /// aspect once decoded.
    pub(crate) photo_aspect: Option<f32>,
    /// What this message's sticker tile may honestly show,
    /// decided by the app like `photo_tile`.
    pub(crate) sticker_tile: crate::media::PhotoTile,
    /// What this message's video tile may honestly show (its own
    /// thumbnail or the neutral tile), decided by the app.
    pub(crate) video_tile: crate::media::VideoTile,
    /// This video's decoded thumbnail texture, when its wire
    /// thumbnail bytes are here: a real frame of the video.
    pub(crate) video_thumb: Option<egui::TextureId>,
    /// Aspect ratio (width over height) of this video's
    /// thumbnail: the poster's own dimensions are the frame's,
    /// so the tile sizes itself from it exactly like a photo's
    /// (a fixed rectangle would stretch the poster into a
    /// smear for any frame that is not the card's shape).
    pub(crate) video_aspect: Option<f32>,
    /// Playback snapshot for this voice message, when a playback
    /// session is active for it (playing or paused).
    pub(crate) voice: Option<VoiceSnap>,
    /// This voice message's fetch state, when its bytes were
    /// requested but no session could start: loading, or failed
    /// (the note is honestly unavailable until retried).
    pub(crate) voice_fetch: Option<crate::state::VoiceFetchState>,
    /// This voice message is in the persisted played record:
    /// it was played before, so it wears no unplayed dot and
    /// its waveform keeps the heard fill even with no live
    /// playback session.
    pub(crate) voice_played: bool,
    /// The group sender's profile photo, when the sender is a demo
    /// persona with a bundled portrait.
    pub(crate) sender_photo: crate::widgets::AvatarPhoto,
    /// The sender-name color assigned for this conversation (the
    /// stream assigns palette colors without replacement per
    /// conversation, so adjacent senders never collide); falls
    /// back to the standalone per-name color when unset.
    pub(crate) sender_color: Option<Color32>,
    /// The quoted sender's color from the same per-conversation
    /// assignment as `sender_color`.
    pub(crate) quoted_color: Option<Color32>,
    /// The quoted message is a photo or video: the quote
    /// block carries its thumbnail at its right edge, the
    /// native media-quote anatomy. Decided by the stream,
    /// which can see the quoted message; the bubble cannot.
    pub(crate) quoted_media: bool,
    /// The quoted photo or video's own texture, when one is
    /// decoded for the stream (the photo's bytes or thumb,
    /// the video's poster thumb, the demo photo for a demo
    /// photo): painted cover-cropped into the quote block's
    /// thumbnail square through `cover_uv` with
    /// `quoted_thumb_size`, so a non-square photo is cropped,
    /// never stretched. `None` while nothing is decoded, when
    /// the thumbnail footprint paints as a plain inner-card
    /// block instead.
    pub(crate) quoted_thumb: Option<egui::TextureId>,
    /// The real size of the `quoted_thumb` texture, in
    /// pixels: the cover-crop window is computed from it.
    /// `None` exactly when `quoted_thumb` is.
    pub(crate) quoted_thumb_size: Option<Vec2>,
    /// The quoted message is a video: its thumbnail wears
    /// the small play glyph, like an album tile's.
    pub(crate) quoted_video: bool,
    /// This view-once photo was already opened (receipt state).
    pub(crate) view_once_opened: bool,
    /// This view-once message arrived on the live path, where
    /// WhatsApp does not serve view-once content to linked
    /// devices: the bubble is an unavailable placeholder (no
    /// thumbnail, no open action) instead of the openable
    /// view-once row the demo fixtures paint.
    pub(crate) view_once_unavailable: bool,
    /// A save-to-disk download of this message's media is in
    /// flight: its download chip spins instead of offering the
    /// download again.
    pub(crate) downloading: bool,
    /// This video is a GIF: it loops in the viewer and its tile
    /// wears the GIF badge.
    pub(crate) video_gif: bool,
    /// The current decoded frame of this message's GIF while
    /// it animates in place in the stream (the stream pumps
    /// the shared video player for a visible GIF and hands
    /// its frame texture here); `None` until the first frame
    /// lands, when the poster tile stands in.
    pub(crate) gif_frame: Option<egui::TextureId>,
    /// This poll's per-voter ballots as display rows (voter
    /// display name, the option indices they picked), from
    /// the session's ballot table; empty when the backend
    /// exposed no ballots for this poll.
    pub(crate) poll_voters: Vec<(String, Vec<usize>)>,
    /// Whether this poll's voter list is expanded under its
    /// View votes row.
    pub(crate) poll_votes_open: bool,
    /// This location's decoded map snapshot, when the payload
    /// embedded one.
    pub(crate) location_thumb: Option<egui::TextureId>,
    /// Aspect ratio (width over height) of `location_thumb`:
    /// the map banner cover-crops from it . `None`
    /// exactly when the thumb is.
    pub(crate) location_thumb_aspect: Option<f32>,
    /// This document's decoded preview image, when the payload
    /// embedded one.
    pub(crate) document_thumb: Option<egui::TextureId>,
    /// Aspect ratio (width over height) of `document_thumb`:
    /// the preview banner cover-crops from it, so a preview
    /// that is not the banner's shape is cropped, never
    /// stretched . `None` exactly when the thumb is.
    pub(crate) document_thumb_aspect: Option<f32>,
    /// This link preview's decoded picture, when the sender's
    /// client embedded one.
    pub(crate) preview_thumb: Option<egui::TextureId>,
    /// Aspect ratio (width over height) of `preview_thumb`,
    /// for the embed's image band and thumb . `None`
    /// exactly when the thumb is; the demo-photo fallback
    /// paints at `DEMO_PHOTO_ASPECT` instead.
    pub(crate) preview_thumb_aspect: Option<f32>,
    /// This message is view-once, for the kinds whose kind
    /// carries no view-once flag of its own (voice notes,
    /// documents, stickers): the card says so and offers no
    /// save path.
    pub(crate) view_once: bool,
    /// This message's label tags (parity P10): painted as a
    /// strip under the bubble's content. Empty for the
    /// overwhelming majority of messages.
    pub(crate) tags: Vec<crate::labels::ChatTag>,
}

/// Document card geometry, shared by the measure, paint and
/// hit-test passes: icon disc + name/size column + optional
/// download chip.
pub(super) const DOC_DISC: f32 = 38.0;
pub(super) const DOC_GAP: f32 = 10.0;
pub(super) const DOC_ROW_H: f32 = 46.0;
pub(super) const DOC_DL: f32 = 34.0;
/// Height of a document's preview banner (its own embedded
/// image, painted above the file row).
pub(super) const DOC_THUMB_H: f32 = 96.0;
/// The file card's inner padding: the file row never touches
/// the card's edges, and the card itself is inset from the
/// bubble by the bubble's own padding, so a document or audio
/// message reads as bubble plus exactly one inner card.
pub(super) const DOC_CARD_PAD_X: f32 = 8.0;
pub(super) const DOC_CARD_PAD_Y: f32 = 6.0;

/// The file card's height in the paint pass: the preview
/// banner when the payload embedded one, then the file row,
/// with the card's vertical padding around the row.
pub(super) fn doc_card_h(has_thumb: bool) -> f32 {
    let above = if has_thumb { DOC_THUMB_H + DOC_CARD_PAD_Y } else { DOC_CARD_PAD_Y };
    above + DOC_ROW_H + DOC_CARD_PAD_Y
}

/// Derived label strings the measure and paint passes both
/// need, computed once per bubble instead of once per pass:
/// every value below is a pure function of the message kind's
/// fields (and the media flags), so both passes read the same
/// bytes they used to rebuild separately. The meta text width
/// rides along: the tail's meta row used to measure it again.
pub(super) struct DerivedLabels {
    pub(super) meta_text_w: f32,
    pub(super) doc_sub: Option<String>,
    pub(super) audio_sub: Option<String>,
    pub(super) order_summary: Option<String>,
    pub(super) location_coords: Option<String>,
    pub(super) event_when: Option<String>,
    pub(super) event_tile: Option<(String, String)>,
    pub(super) poll_vote_texts: Vec<String>,
}

pub(super) fn derived_labels(
    ui: &mut egui::Ui,
    msg: &Message,
    media: &MediaCtx,
    meta_text: &str,
    small_font: FontId,
) -> DerivedLabels {
    let doc_sub = match &msg.kind {
        MessageKind::Document { size_bytes, page_count, .. } => {
            Some(doc_sub_line(*size_bytes, *page_count, media.view_once, media.view_once_opened))
        }
        _ => None,
    };
    let audio_sub = match &msg.kind {
        MessageKind::Audio { secs, size_bytes, .. } => Some(audio_sub_line(*secs, *size_bytes)),
        _ => None,
    };
    let order_summary = match &msg.kind {
        MessageKind::Order { item_count, total_amount_1000, currency, status, .. } => {
            Some(order_summary_line(*item_count, *total_amount_1000, currency, status))
        }
        _ => None,
    };
    let location_coords = match &msg.kind {
        MessageKind::Location { latitude, longitude, .. } => {
            Some(format!("{latitude:.5}, {longitude:.5}"))
        }
        _ => None,
    };
    let event_when = match &msg.kind {
        MessageKind::Event { start_time, end_time, .. } => {
            Some(crate::live::fmt_event_when(*start_time, *end_time))
        }
        _ => None,
    };
    let event_tile = match &msg.kind {
        MessageKind::Event { start_time, .. } if *start_time > 0 => {
            Some(crate::live::event_tile_parts(*start_time))
        }
        _ => None,
    };
    let poll_vote_texts: Vec<String> = match &msg.kind {
        MessageKind::Poll { options, .. } => {
            options.iter().map(|(_, votes)| format!("{votes}")).collect()
        }
        _ => Vec::new(),
    };
    DerivedLabels {
        event_tile,
        meta_text_w: measure_text(ui, meta_text, small_font),
        doc_sub,
        audio_sub,
        order_summary,
        location_coords,
        event_when,
        poll_vote_texts,
    }
}

/// A document card's sub-line: the honest size, the page count
/// when the sender's client stated one, and the view-once
/// state for a sealed document.
pub(super) fn doc_sub_line(
    size_bytes: u64,
    page_count: Option<u32>,
    view_once: bool,
    opened: bool,
) -> String {
    let mut line =
        if size_bytes > 0 { human_size(size_bytes) } else { crate::i18n::t("attach.document") };
    if let Some(pages) = page_count {
        if pages == 1 {
            line.push_str(&format!(" · {}", crate::i18n::t("message.page_one")));
        } else {
            line.push_str(&format!(
                " · {}",
                crate::i18n::tf("message.pages", "count", &pages.to_string())
            ));
        }
    }
    if view_once {
        line.push_str(&format!(
            " · {}",
            crate::i18n::t(if opened { "message.opened" } else { "view_once.label" })
        ));
    }
    line
}

/// Paints a small state badge at a tile's bottom-left corner
/// (a GIF video's badge): a dark chip with light text, the
/// way the reference paints state over media.
pub(super) fn paint_tile_badge(
    ui: &egui::Ui,
    painter: &egui::Painter,
    tile: Rect,
    label: &str,
    t: Tokens,
) {
    let g = layout_text(ui, label, FontId::proportional(10.0), rgb(t.text_primary), 80.0);
    // Clamp the chip inside the tile it rides: on an
    // ultra-wide video's short strip the fixed 20 px anchor
    // put the badge's bottom past the tile .
    let chip_h = 15.0_f32.min((tile.height() - 4.0).max(0.0));
    let max_offset = (tile.height() - 2.0 - chip_h).max(0.0);
    let offset = (tile.height() - 20.0).clamp(2.0_f32.min(max_offset), max_offset);
    let chip = Rect::from_min_size(
        Pos2::new(tile.left() + 6.0, tile.top() + offset),
        Vec2::new(g.size().x + 10.0, chip_h),
    );
    painter.rect_filled(chip, CornerRadius::same(crate::theme::RADIUS_TINY), rgb(t.bg_panel_alt));
    painter.galley(
        Pos2::new(chip.left() + 5.0, chip.top() + (chip_h - g.size().y) / 2.0),
        g,
        rgb(t.text_primary),
    );
}

/// Side of the view-once row's thumbnail square: the row is
/// as tall as its thumbnail, so a view-once message reads as
/// media even before it is opened.
pub(super) const VIEW_ONCE_THUMB: f32 = 52.0;

/// Paints a view-once photo or video row on the paths where
/// the message can still be opened (the demo fixtures): a
/// 52 px thumbnail at the left, the looks-one glyph and the
/// label at its right, and the "View once" sub-line under the
/// label until the message is opened. The thumbnail paints
/// the message's own wire thumbnail under a wash of the
/// bubble's fill: egui has no blur pass, so the frosted wash
/// is what keeps the media unreadable while still showing it
/// is there. The thumbnail slot is square, so a thumbnail
/// that is not square cover-crops into it from `tex_aspect`,
/// never stretches ; with no known aspect the full
/// window stands, as before. With no thumbnail texture at paint time the same
/// footprint paints as a plain inner-card block, so the row's
/// geometry never depends on whether the texture has landed.
/// The sealed live path never reaches this row: it paints
/// the special-message row (see `paint_view_once_special_row`).
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_view_once_row(
    ui: &egui::Ui,
    painter: &egui::Painter,
    x: f32,
    y: f32,
    inner_w: f32,
    t: Tokens,
    mine: bool,
    tex: Option<egui::TextureId>,
    tex_aspect: Option<f32>,
    label: &str,
    opened: bool,
) {
    let thumb = Rect::from_min_size(Pos2::new(x, y), Vec2::splat(VIEW_ONCE_THUMB));
    painter.rect_filled(thumb, CornerRadius::same(t.radius.micro), inner_card_fill(t, mine));
    if let Some(tex) = tex {
        let uv = tex_aspect.map_or(Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), |a| {
            cover_uv(thumb.size(), Vec2::new(a, 1.0))
        });
        crate::widgets::paint_rounded_image(
            painter,
            tex,
            thumb,
            uv,
            CornerRadius::same(t.radius.micro),
            Color32::WHITE,
        );
        let bubble = if mine { t.bubble_out } else { t.bubble_in };
        painter.rect_filled(
            thumb,
            CornerRadius::same(t.radius.micro),
            Color32::from_rgba_unmultiplied(bubble.0, bubble.1, bubble.2, 150),
        );
    }
    let icon_color = if opened { rgb(t.text_faint) } else { rgb(t.accent) };
    let center = Pos2::new(x + VIEW_ONCE_THUMB + 18.0, y + VIEW_ONCE_THUMB / 2.0);
    crate::icons::draw(
        painter,
        crate::icons::Icon::LooksOne,
        center,
        crate::icons::SIZE_CONTROL,
        icon_color,
        icon_color,
    );
    let label_color = if opened { rgb(t.text_faint) } else { rgb(t.text_primary) };
    let text_x = x + VIEW_ONCE_THUMB + 30.0;
    let g = layout_text(ui, label, FontId::proportional(15.0), label_color, inner_w - (text_x - x));
    painter.galley(Pos2::new(text_x, y + 8.0), g, label_color);
    if !opened {
        let g = layout_text(
            ui,
            &crate::i18n::t("view_once.label"),
            FontId::proportional(10.0),
            rgb(t.text_faint),
            inner_w - (text_x - x),
        );
        painter.galley(Pos2::new(text_x, y + 29.0), g, rgb(t.text_faint));
    }
}

/// The sealed view-once message's row geometry: the looks-one
/// glyph at the left and the standard sentence wrapped beside
/// it, the special-message presentation a linked device gets
/// (no thumbnail block, no open action: the content opens
/// only on the phone). Returns the row's content width and
/// height at the given wrap width, shared by the measure and
/// paint passes so they always agree.
pub(super) fn view_once_special_size(ui: &egui::Ui, sentence: &str, wrap: f32) -> (f32, f32) {
    let g = layout_text(
        ui,
        sentence,
        FontId::proportional(15.0),
        Color32::WHITE,
        (wrap - 34.0).max(40.0),
    );
    (34.0 + g.size().x, g.size().y + 6.0)
}

/// Paints the sealed view-once special row (see
/// [`view_once_special_size`]): the glyph in the accent, the
/// sentence in the primary text color, wrapped to at most
/// two lines inside the bubble at bubble widths.
pub(super) fn paint_view_once_special_row(
    ui: &egui::Ui,
    painter: &egui::Painter,
    x: f32,
    y: f32,
    inner_w: f32,
    t: Tokens,
    sentence: &str,
) {
    let accent = rgb(t.accent);
    crate::icons::draw(
        painter,
        crate::icons::Icon::LooksOne,
        Pos2::new(x + 13.0, y + 15.0),
        crate::icons::SIZE_CONTROL,
        accent,
        accent,
    );
    let color = rgb(t.text_primary);
    let g =
        layout_text(ui, sentence, FontId::proportional(15.0), color, (inner_w - 34.0).max(40.0));
    painter.galley(Pos2::new(x + 32.0, y + 3.0), g, color);
}

/// Paints the collapsed receipt of a spent view-once message
/// whose kind carries no view-once flag of its own (a voice
/// note, a sticker): the looks-one glyph and "Opened", the
/// same receipt the view-once photo and video collapse to.
pub(super) fn paint_opened_receipt(
    ui: &egui::Ui,
    painter: &egui::Painter,
    x: f32,
    y: f32,
    inner_w: f32,
    t: Tokens,
) {
    let faint = rgb(t.text_faint);
    crate::icons::draw(
        painter,
        crate::icons::Icon::LooksOne,
        Pos2::new(x + 13.0, y + 15.0),
        crate::icons::SIZE_CONTROL,
        faint,
        faint,
    );
    let g = layout_text(
        ui,
        &crate::i18n::t("message.opened"),
        FontId::proportional(15.0),
        faint,
        inner_w - 34.0,
    );
    painter.galley(Pos2::new(x + 32.0, y + 3.0), g, faint);
}

/// A document or audio card's display name: the file's own
/// name when the payload carried one, else the localized
/// kind label (`fallback_key`). The model keeps an unnamed
/// file's name empty so the label follows the interface
/// language instead of the language at conversion time.
pub(super) fn card_display_name(name: &str, fallback_key: &str) -> String {
    if name.is_empty() {
        crate::i18n::t(fallback_key)
    } else {
        name.to_owned()
    }
}

/// An audio file card's sub-line: its duration and honest
/// size. A zero duration (the protocol did not say) is left
/// out rather than stated as 0:00.
pub(super) fn audio_sub_line(secs: u32, size_bytes: u64) -> String {
    let mut parts: Vec<String> = Vec::new();
    if secs > 0 {
        parts.push(format!("{}:{:02}", secs / 60, secs % 60));
    }
    if size_bytes > 0 {
        parts.push(human_size(size_bytes));
    }
    if parts.is_empty() {
        crate::i18n::t("message.audio_file")
    } else {
        parts.join(" · ")
    }
}

/// The download chip's slot width: received documents carry one,
/// sent documents do not.
pub(super) fn doc_dl_w(mine: bool) -> f32 {
    if mine {
        0.0
    } else {
        DOC_DL + 4.0
    }
}

/// The download chip's rect for a document card with content
/// origin (x, y) and inner width `inner_w`.
pub(super) fn doc_dl_rect(x: f32, y: f32, inner_w: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(x + inner_w - DOC_DL, y + (DOC_ROW_H - DOC_DL) / 2.0),
        Vec2::splat(DOC_DL),
    )
}

/// Formats a KiB count the way the reference wireframe reads:
/// whole KB under a megabyte ("470 KB"), one decimal above
/// ("1.2 MB").
/// A byte count the way file cards state it: bytes under
/// 1 KiB (a small file is never "0 KB"), KiB below 1 MiB,
/// then MiB with one decimal.
pub(super) fn human_size(size_bytes: u64) -> String {
    if size_bytes < 1024 {
        format!("{size_bytes} B")
    } else if size_bytes < 1024 * 1024 {
        format!("{} KB", size_bytes / 1024)
    } else {
        format!("{:.1} MB", size_bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Album geometry: two columns of tiles in one card, at most four
/// tiles shown, the rest behind a "+N" overlay on the last tile.
pub(super) const ALBUM_TILE_W: f32 = 166.0;
pub(super) const ALBUM_TILE_H: f32 = 124.0;
pub(super) const ALBUM_GAP: f32 = 2.0;
pub(super) const ALBUM_MAX_TILES: usize = 4;

/// The album caption's inset from the card's left and right
/// edges: the caption block is laid out this far inside the
/// card on both sides, so a wrapped line can never run into
/// the card's edge.
pub(super) const ALBUM_CAPTION_INSET: f32 = 8.0;

/// The album grid's geometry in a stream of `avail_w`: the
/// tile size and the grid's total width. The grid obeys the
/// same cap as every other bubble (BUBBLE_SHARE of the stream
/// width, at most MAX_BUBBLE_W): at desktop widths the cap
/// never bites and the grid keeps its full size, and as the
/// stream narrows the tiles scale down keeping their aspect,
/// so the album shrinks with the window like a text bubble
/// instead of spanning the pane.
pub(super) fn album_grid(avail_w: f32) -> (Vec2, f32) {
    album_grid_capped(avail_w, (avail_w * BUBBLE_SHARE).min(MAX_BUBBLE_W))
}

/// The album grid under an explicit width cap: a channel
/// album post takes the post column's cap instead of the
/// chat bubble share, so its card matches the text posts
/// above and below it.
pub(super) fn album_grid_capped(avail_w: f32, cap: f32) -> (Vec2, f32) {
    let full_w = ALBUM_TILE_W * 2.0 + ALBUM_GAP;
    let grid_w = if cap > MAX_BUBBLE_W { cap.min(avail_w) } else { full_w.min(cap) }.max(0.0);
    let tile_w = ((grid_w - ALBUM_GAP) / 2.0).max(0.0);
    let tile_h = tile_w * ALBUM_TILE_H / ALBUM_TILE_W;
    (Vec2::new(tile_w, tile_h), grid_w)
}

/// The album caption: the first non-empty caption among the
/// items, photo or video alike, in display form. An album
/// whose only caption rides a video still shows it under the
/// grid, the way a single video bubble shows its own.
pub(super) fn album_caption(items: &[Message]) -> Option<(u64, String)> {
    items.iter().find_map(|m| match &m.kind {
        MessageKind::Image { caption, .. } | MessageKind::Video { caption, .. }
            if !caption.is_empty() =>
        {
            Some((m.id, core::bidi::display(caption)))
        }
        _ => None,
    })
}

/// The message whose meta row the album card carries: the
/// last item, so the time and ticks under the grid are the
/// newest state of the run, as on a single media bubble.
pub(super) fn album_meta_message(items: &[Message]) -> Option<&Message> {
    items.last()
}

/// Height of the meta strip under an album grid (and its
/// caption when one rides): the time and ticks row every
/// media bubble carries, so an album never reads as timeless
/// next to the single photos around it.
const ALBUM_META_H: f32 = 18.0;

/// Paints an album: consecutive photos/videos from one sender as a
/// single grid card, WhatsApp-style. Every shown tile opens its own
/// photo in the viewer; the first caption rides under the grid and
/// the last item's time and ticks close the card.
/// Reactions stay per message: the stream still draws the strips
/// for each item after the card.
#[allow(clippy::too_many_arguments)]
pub(crate) fn message_album(
    ui: &mut egui::Ui,
    items: &[Message],
    t: Tokens,
    textures: &crate::extras::TextureCache<u64>,
    video_textures: &crate::extras::TextureCache<u64>,
    demo: Option<egui::TextureId>,
    group_first: bool,
    channel_post: bool,
) -> Vec<BubbleAction> {
    let mut actions = Vec::new();
    let mine = items.first().is_some_and(|m| m.is_mine());
    let shown = items.len().min(ALBUM_MAX_TILES);
    let rows = shown.div_ceil(2);
    // The grid is capped like any other bubble and hangs on
    // the sender's side of the stream: an outgoing album hugs
    // the right, an incoming one the left, the same two-sided
    // shape the bubbles keep (see message_bubble's layout).
    let stream_w = ui.available_width();
    let (tile, grid_w) = if channel_post {
        album_grid_capped(stream_w, super::CHANNEL_POST_MAX_W)
    } else {
        album_grid(stream_w)
    };
    let grid_h = rows as f32 * tile.y + (rows.saturating_sub(1)) as f32 * ALBUM_GAP;
    let caption = album_caption(items);
    // The caption is message text: the same formatted,
    // leading-matched galley a single media caption paints,
    // so emphasis, mentions and line height agree across
    // the two surfaces.
    let caption_galley = caption.as_ref().map(|(id, c)| {
        crate::markdown::galley_leading_for(
            ui,
            *id,
            c,
            crate::theme::TEXT_BODY,
            rgb(t.text_primary),
            rgb(t.bg_panel_alt),
            rgb(t.tick_read),
            grid_w - ALBUM_CAPTION_INSET * 2.0,
            Some(crate::theme::TEXT_BODY * BODY_LEADING),
        )
    });
    let card_h = grid_h + caption_galley.as_ref().map_or(0.0, |g| g.size().y + 8.0) + ALBUM_META_H;
    let align_layout = if channel_post {
        Layout::left_to_right(Align::Min)
    } else if mine {
        Layout::right_to_left(Align::Min)
    } else {
        Layout::left_to_right(Align::Min)
    };
    let mut card = Rect::NOTHING;
    ui.with_layout(align_layout, |ui| {
        if channel_post {
            ui.add_space(((stream_w - grid_w) / 2.0).max(0.0));
        }
        let (alloc, _) = ui.allocate_exact_size(Vec2::new(grid_w, card_h), egui::Sense::hover());
        card = alloc;
    });
    let painter = ui.painter();
    let bubble_fill = if mine { t.bubble_out } else { t.bubble_in };
    let bubble_color = rgb(bubble_fill);
    // An album card is a bubble, so it wears the same thin
    // bottom edge as every other bubble, under its fill.
    painter.add(
        crate::theme::bubble_shadow(t)
            .as_shape(card, eframe::egui::CornerRadius::same(BUBBLE_RADIUS)),
    );
    painter.rect_filled(card, eframe::egui::CornerRadius::same(BUBBLE_RADIUS), bubble_color);
    // An album card is a bubble: when it opens its sender run
    // it carries the same tail, at the same corner, as a
    // single-message bubble.
    if group_first && !channel_post {
        paint_bubble_tail(painter, card, mine, bubble_color);
    }
    for (i, item) in items.iter().take(shown).enumerate() {
        let row = (i / 2) as f32;
        let col = (i % 2) as f32;
        let rect = eframe::egui::Rect::from_min_size(
            Pos2::new(
                card.left() + col * (tile.x + ALBUM_GAP),
                card.top() + row * (tile.y + ALBUM_GAP),
            ),
            tile,
        );
        // The tile's outer corners follow the bubble radius
        // where the tile meets the card's own corner; inner
        // corners take the micro step. The caption and meta
        // strip below the grid mean the bottom tiles meet no
        // card corner.
        let outer = BUBBLE_RADIUS;
        let inner = t.radius.micro;
        let tile_radius = CornerRadius {
            nw: if i == 0 { outer } else { inner },
            ne: if col == 1.0 || shown == 1 { outer } else { inner },
            se: inner,
            sw: inner,
        };
        // A video cell paints its own thumbnail or the neutral
        // placeholder: the demo photo and the photo texture cache
        // belong to photos, and a video must never borrow them.
        // A real texture paints cover-cropped from its own
        // aspect, never stretched into the cell's shape.
        let tex = if matches!(item.kind, MessageKind::Video { .. }) {
            video_textures.get(&item.id).map(|h| (h.id(), h.size_vec2()))
        } else {
            textures
                .get(&item.id)
                .map(|h| (h.id(), h.size_vec2()))
                .or_else(|| demo.map(|id| (id, Vec2::splat(1.0))))
        };
        if let Some((tex, tex_size)) = tex {
            let uv = if tex_size.x == tex_size.y {
                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0))
            } else {
                cover_uv(rect.size(), tex_size)
            };
            crate::widgets::paint_rounded_image(
                painter,
                tex,
                rect,
                uv,
                tile_radius,
                Color32::WHITE,
            );
        } else {
            painter.rect_filled(rect, tile_radius, rgb(t.bg_panel_alt));
        }
        // Videos wear the play disc; the "+N" overlay caps the grid.
        if let MessageKind::Video { .. } = &item.kind {
            let c = rect.center();
            let disc_fill = crate::tokens::media::DISC_SCRIM;
            painter.circle_filled(c, 14.0, disc_fill);
            crate::icons::draw(
                painter,
                crate::icons::Icon::Play,
                c,
                crate::icons::SIZE_ROW,
                Color32::WHITE,
                disc_fill,
            );
        }
        if i == shown - 1 && items.len() > shown {
            painter.rect_filled(rect, tile_radius, crate::tokens::media::TIME_SCRIM);
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("+{}", items.len() - shown),
                eframe::egui::FontId::proportional(19.0),
                Color32::WHITE,
            );
        }
        // No hairline between tiles: resting surfaces carry no
        // frame stroke; the 2 px grid gap separates
        // the tiles on its own.
        let resp = ui
            .interact(rect, egui::Id::unique(("album_tile", item.id)), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        // The tile wears the same hover chevron as a bubble,
        // in its own top-right corner: the corner fade and
        // glyph a single photo gets, anchored on the tile (the
        // grid's top-right tile shares the card's rounded
        // corner, the rest are square). The chevron opens this
        // item's context menu, as a secondary click on the
        // tile does too; a primary click anywhere else on the
        // tile opens the photo.
        let chev = crate::anim::hover_factor(ui, ("album_chevron", item.id), resp.hovered());
        if chev > 0.01 {
            let corner = if i == 1 || shown == 1 { f32::from(BUBBLE_RADIUS) } else { 0.0 };
            paint_chevron_fade(painter, rect, bubble_color, corner, chev);
            crate::icons::draw(
                painter,
                crate::icons::Icon::ChevronDown,
                chevron_rect(rect).center(),
                crate::icons::SIZE_ROW,
                faded(rgb(t.text_primary), chev),
                bubble_color,
            );
        }
        if resp.clicked() {
            if resp.interact_pointer_pos().is_some_and(|p| chevron_rect(rect).contains(p)) {
                actions.push(BubbleAction::ContextMenu(item.id));
            } else {
                actions.push(BubbleAction::OpenPhoto(item.id));
            }
        } else if resp.secondary_clicked() {
            actions.push(BubbleAction::ContextMenu(item.id));
        }
    }
    if let (Some((caption_id, caption_text)), Some(g)) = (&caption, &caption_galley) {
        paint_caption_galley(
            ui,
            painter,
            *caption_id,
            g,
            Pos2::new(card.left() + ALBUM_CAPTION_INSET, card.top() + grid_h + 4.0),
            caption_text,
            rgb(t.text_primary),
            &t,
        );
    }
    // The meta row: the last item's time (with its edited or
    // not-sent prefix) and delivery ticks, right-aligned in
    // the strip the card reserved, in the bubble meta row's
    // own grammar and tones.
    if let Some(meta_msg) = album_meta_message(items) {
        let small = FontId::proportional(10.0);
        let failed = meta_msg.delivery == Some(core::model::Delivery::Failed);
        let meta_text = meta_display_text(failed, meta_msg.edited, &meta_msg.time);
        let ticks = tick_count(meta_msg.delivery);
        let sending = meta_msg.delivery == Some(core::model::Delivery::Sending);
        let meta_w = measure_text(ui, &meta_text, small.clone())
            + meta_glyph_reserve(sending, ticks)
            + if meta_msg.starred { 15.0 } else { 0.0 };
        let meta_y = card.bottom() - ALBUM_META_H + 3.0;
        let meta_color = if failed { rgb(t.danger) } else { rgb(t.text_faint) };
        let mut mx = card.right() - ALBUM_CAPTION_INSET - meta_w;
        if meta_msg.starred {
            crate::icons::draw(
                painter,
                crate::icons::Icon::Star,
                Pos2::new(mx + 5.5, meta_y + 6.0),
                crate::icons::SIZE_BADGE,
                rgb(t.text_faint),
                bubble_color,
            );
            mx += 15.0;
        }
        let g = layout_text(ui, &meta_text, small, meta_color, meta_w + 4.0);
        let text_w = g.size().x;
        painter.galley(Pos2::new(mx, meta_y), g, meta_color);
        mx += text_w + 4.0;
        if ticks > 0 {
            let tick_color = if meta_msg.delivery == Some(core::model::Delivery::Read) {
                rgb(t.tick_read)
            } else {
                rgb(t.text_faint)
            };
            paint_ticks(painter, mx, meta_y + 3.0, ticks, tick_color);
        } else if sending {
            paint_clock(
                painter,
                Pos2::new(mx + clock_span() / 2.0, meta_y + 6.0),
                rgb(t.text_faint),
            );
        }
    }
    actions
}

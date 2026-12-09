//! The album card: consecutive photos and videos from one
//! sender as a single grid bubble, split out of media.rs
//! when the caption and meta row pushed that file past its
//! fence ceiling. Geometry stays in media.rs; this module
//! owns the caption choice, the meta message and the paint.

use super::media::{
    album_grid, album_grid_capped, cover_uv, ALBUM_CAPTION_INSET, ALBUM_GAP, ALBUM_MAX_TILES,
};
use super::*;
use crate::theme::rgb;
use core::model::{Message, MessageKind};
use core::theme::Tokens;
use eframe::egui::{self, Align, Color32, CornerRadius, FontId, Layout, Pos2, Rect, Vec2};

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
            // Only the top row meets the card's top corners.
            ne: if row == 0.0 && (col == 1.0 || shown == 1) { outer } else { inner },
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
                eframe::egui::FontId::proportional(crate::tokens::bubble::ALBUM_OVERFLOW_SIZE),
                Color32::WHITE,
            );
        }
        // No hairline between tiles; the 2 px gap separates them.
        let resp = ui
            .interact(rect, egui::Id::unique(("album_tile", item.id)), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let kind_key = match item.kind {
            MessageKind::Video { .. } => "profile.gallery_video",
            _ => "profile.gallery_photo",
        };
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t(kind_key))
        });
        if resp.has_focus() {
            let stroke = egui::Stroke::new(1.5, rgb(t.accent));
            painter.rect_stroke(rect.expand(2.0), tile_radius, stroke, egui::StrokeKind::Outside);
        }
        // Same hover chevron as a bubble, in the tile's own
        // top-right corner; it (or a secondary click) opens
        // the context menu, a primary click opens the photo.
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

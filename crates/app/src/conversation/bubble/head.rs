//! The head of the bubble paint pass: the group sender
//! name and the reply quote block, split out of
//! message_bubble at step 8b. The blocks are verbatim;
//! returns the y below the head.

use super::*;

pub(super) fn paint_head(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    frame: &BubbleFrame,
    media: &MediaCtx,
    x: f32,
    mut y: f32,
    inner_w: f32,
) -> f32 {
    let msg = frame.msg;
    let t = frame.t;
    let mine = frame.mine;
    let secondary = frame.secondary;
    let show_sender = frame.show_sender;
    let sender_h = frame.sender_h;
    let quote_h = frame.quote_h;
    let quote = &frame.quote;
    if let Some((label, many)) = forwarded_label(msg) {
        // The forwarded line: the forward glyph (doubled,
        // overlapping, for the many-times variant) in the
        // faintest tone, then the label in 12 px oblique in
        // the secondary tone, all inside the bubble at the
        // top of the head stack, the native placement.
        let glyph = crate::icons::SIZE_BADGE;
        let faint = rgb(t.text_faint);
        let cy = y + frame.fwd_h / 2.0 - FORWARDED_GAP / 2.0;
        let mut gx = x;
        crate::icons::draw(
            painter,
            crate::icons::Icon::Forward,
            Pos2::new(gx + glyph / 2.0, cy),
            glyph,
            faint,
            rgb(t.bubble_in),
        );
        if many {
            gx += 5.0;
            crate::icons::draw(
                painter,
                crate::icons::Icon::Forward,
                Pos2::new(gx + glyph / 2.0, cy),
                glyph,
                faint,
                rgb(t.bubble_in),
            );
        }
        let g = layout_text(ui, &label, forwarded_font(), secondary, inner_w);
        let text_y = y + (frame.fwd_h - FORWARDED_GAP - g.size().y) / 2.0;
        painter.galley(Pos2::new(gx + glyph + 4.0, text_y), g, secondary);
        y += frame.fwd_h;
    }
    if show_sender {
        let name = msg.sender.as_deref().unwrap_or("");
        let name_color = media.sender_color.unwrap_or_else(|| sender_color(name, t));
        let g = layout_text(ui, name, FontId::proportional(12.0), name_color, inner_w);
        painter.galley(Pos2::new(x, y), g, name_color);
        y += sender_h;
    }
    if let Some(q) = &quote {
        // The quote block in the shared inner-card grammar:
        // the stepped fill, a 3 px bar in the quoted sender's
        // color, their name in that color, then the quoted
        // text. Same for incoming and outgoing, DM and group.
        let qs_color = media
            .quoted_color
            .unwrap_or_else(|| sender_color(msg.quoted_sender.as_deref().unwrap_or(""), t));
        let block = Rect::from_min_size(Pos2::new(x, y), Vec2::new(inner_w, q.h));
        painter.rect_filled(block, CornerRadius::same(INNER_CARD_RADIUS), inner_card_fill(t, mine));
        painter.rect_filled(
            Rect::from_min_size(block.min, Vec2::new(3.0, block.height())),
            CornerRadius { nw: INNER_CARD_RADIUS, ne: 0, se: 0, sw: INNER_CARD_RADIUS },
            qs_color,
        );
        // The one reserve value the layout settled and
        // stored: the paint pass never recomputes it from
        // the final height, so layout and paint agree even
        // for a boundary-length media caption.
        let text_w = inner_w - QUOTE_INSET - q.thumb_reserve;
        let name_g =
            layout_text(ui, &q.name, crate::theme::semibold(INNER_TITLE_SIZE), qs_color, text_w);
        let name_h = name_g.size().y;
        painter.galley(Pos2::new(x + 10.0, y + 4.0), name_g, qs_color);
        let body_g2 =
            layout_text(ui, &q.body, FontId::proportional(INNER_BODY_SIZE), secondary, text_w);
        painter.galley(Pos2::new(x + 10.0, y + 4.0 + name_h), body_g2, secondary);
        if q.thumb {
            // A media quote's thumbnail: a square as tall as
            // the block at its right edge, the quoted photo
            // itself or the video's poster, painted over the
            // full frame the way the view-once row's
            // thumbnail paints. With no texture decoded yet
            // the footprint paints as a plain stepped block,
            // the same view-once rule, so the block's
            // geometry never depends on whether the texture
            // has landed.
            let side = q.h;
            let thumb_rect = Rect::from_min_size(
                Pos2::new(block.right() - side, block.top()),
                Vec2::splat(side),
            );
            painter.rect_filled(
                thumb_rect,
                CornerRadius { nw: 0, ne: INNER_CARD_RADIUS, se: INNER_CARD_RADIUS, sw: 0 },
                on_card_fill(t, mine),
            );
            if let Some(tex) = media.quoted_thumb {
                // Cover-cropped into the square from the
                // texture's real size, the same `cover_uv`
                // window the tile paths use: a non-square
                // photo fills the square by cropping its
                // overflow, never by stretching. A decoded
                // thumbnail always carries its size (see
                // `MediaCtx::quoted_thumb_size`: `None`
                // exactly when `quoted_thumb` is), so the
                // full-frame fallback below is unreachable;
                // it stays only as the release safety net.
                debug_assert!(
                    media.quoted_thumb_size.is_some(),
                    "a decoded quoted thumbnail always carries its size"
                );
                let uv = media
                    .quoted_thumb_size
                    .map(|size| cover_uv(thumb_rect.size(), size))
                    .unwrap_or_else(|| Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
                crate::widgets::paint_rounded_image(
                    painter,
                    tex,
                    thumb_rect,
                    uv,
                    CornerRadius { nw: 0, ne: INNER_CARD_RADIUS, se: INNER_CARD_RADIUS, sw: 0 },
                    egui::Color32::WHITE,
                );
            }
            if media.quoted_video {
                let disc_fill = crate::tokens::media::DISC_SCRIM;
                painter.circle_filled(thumb_rect.center(), 9.0, disc_fill);
                crate::icons::draw(
                    painter,
                    crate::icons::Icon::Play,
                    thumb_rect.center(),
                    crate::icons::SIZE_BADGE,
                    egui::Color32::WHITE,
                    disc_fill,
                );
            }
        }
        y += quote_h;
    }
    y
}
